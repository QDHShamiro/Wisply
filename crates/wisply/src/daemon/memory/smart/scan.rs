//! What the user's own chats show per week: tool calls, errors, errors that came again, tokens and looks into the
//! memory. Chats of scripts are left out. Each app keeps its own weeks, because they count differently.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};
use wisply_memory::rows;

use crate::daemon::doctor::ai::grade::{Tally, signature};
use crate::daemon::doctor::ai::sessions;

const FILE: &str = "smart-weeks.json";
const VERSION: u64 = 1;
const CLAUDE: &str = "claude";
/// The first rows of a chat tell whether a script started it.
const HEAD: u64 = 256 * 1024;
const SCRIPTS: [&str; 3] = ["\"entrypoint\":\"sdk-", "\"originator\":\"codex_exec\"", "\"source\":\"exec\""];
const TIME_KEY: &str = "\"timestamp\":\"";
const REQUEST_KEY: &str = "\"requestId\":\"";
const TOOL_USE: &str = "\"type\":\"tool_use\"";
const IS_ERROR: &str = "\"is_error\":true";
const USAGE_KEY: &str = "\"usage\":{";
const USAGE_PARTS: [&str; 4] =
    ["\"input_tokens\":", "\"cache_creation_input_tokens\":", "\"cache_read_input_tokens\":", "\"output_tokens\":"];
const LOOKS: [&str; 2] = ["wisply recall", "\"command\":\"recall "];
const DAY_S: u64 = 86_400;

/// One week of one app, over all its chats.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    pub sessions: u64,
    pub calls: u64,
    pub errors: u64,
    /// Errors that had come before in the same week.
    pub again: u64,
    pub tokens: u64,
    pub looks: u64,
}

impl Week {
    fn json(&self) -> Value {
        json!([self.sessions, self.calls, self.errors, self.again, self.tokens, self.looks])
    }

    fn from(v: &Value) -> Option<Week> {
        let n = |i: usize| v.get(i)?.as_u64();
        Some(Week { sessions: n(0)?, calls: n(1)?, errors: n(2)?, again: n(3)?, tokens: n(4)?, looks: n(5)? })
    }
}

/// A chat's part of a week, with its errors by a number that stands for their text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
    calls: u64,
    errors: u64,
    tokens: u64,
    looks: u64,
    fails: BTreeMap<String, u64>,
}

type Parts = BTreeMap<String, Part>;
pub type Weeks = BTreeMap<String, BTreeMap<String, Week>>;

/// The Monday of the week a day of the calendar is in, as `2026-12-21`.
pub fn monday(days: i64) -> String {
    let start = days - (days + 3).rem_euclid(7);
    let z = start + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{:02}", doy - (153 * mp + 2) / 5 + 1)
}

fn day_number(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    let y = y - i64::from(m <= 2);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let yoe = y.rem_euclid(400);
    Some(y.div_euclid(400) * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

fn week_of(row: &str) -> Option<String> {
    let at = row.find(TIME_KEY)? + TIME_KEY.len();
    day_number(row.get(at..at + 10)?).map(monday)
}

/// FNV-1a: the same error has the same number on every start, and its text is not stored.
fn number_of(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

fn usage(row: &str) -> u64 {
    let Some(at) = row.find(USAGE_KEY) else { return 0 };
    let digits = |from: &str| from.bytes().take_while(u8::is_ascii_digit).fold(0, |n, b| n * 10 + u64::from(b - b'0'));
    USAGE_PARTS.iter().filter_map(|key| row[at..].find(key).map(|i| digits(&row[at + i + key.len()..]))).sum()
}

fn failed(row: &str, part: &mut Part) {
    let Ok(entry) = serde_json::from_str::<Value>(row) else { return };
    if entry["toolDenialKind"].as_str().is_some_and(|k| !k.is_empty()) {
        return;
    }
    for block in entry["message"]["content"].as_array().into_iter().flatten().filter(|b| b["is_error"] == true) {
        let text = match &block["content"] {
            Value::String(s) => s.clone(),
            Value::Array(all) => all.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
            _ => String::new(),
        };
        part.errors += 1;
        let sig = signature(&text);
        if !sig.is_empty() {
            *part.fails.entry(number_of(&sig)).or_default() += 1;
        }
    }
}

fn by_script(path: &Path) -> bool {
    let Some(file) = sessions::open(path) else { return true };
    let mut head = Vec::new();
    let _ = file.take(HEAD).read_to_end(&mut head);
    let head = String::from_utf8_lossy(&head);
    SCRIPTS.iter().any(|s| head.contains(s))
}

fn claude(path: &Path) -> Parts {
    let mut parts = Parts::new();
    let Ok(file) = File::open(path) else { return parts };
    let mut requests: HashMap<String, u64> = HashMap::new();
    rows(file, |row| {
        let answer = row.contains("\"type\":\"assistant\"");
        let error = !answer && row.contains(IS_ERROR) && row.contains("\"type\":\"user\"");
        if !answer && !error {
            return;
        }
        let Some(week) = week_of(row) else { return };
        let part = parts.entry(week).or_default();
        if error {
            return failed(row, part);
        }
        let calls = row.matches(TOOL_USE).count() as u64;
        part.calls += calls;
        part.looks += u64::from(calls > 0 && LOOKS.iter().any(|l| row.contains(l)));
        // A reply stands in several rows; its tokens count once.
        if let Some(at) = row.find(REQUEST_KEY) {
            let id = row[at + REQUEST_KEY.len()..].split('"').next().unwrap_or("");
            let (seen, now) = (requests.entry(id.to_string()).or_default(), usage(row));
            part.tokens += now.saturating_sub(*seen);
            *seen = now.max(*seen);
        }
    });
    parts
}

fn whole(tally: &Tally, week: String) -> Parts {
    let part = Part {
        calls: tally.calls as u64,
        errors: tally.errors as u64,
        tokens: tally.tokens,
        looks: 0,
        fails: tally.fails.iter().map(|(sig, n)| (number_of(sig), *n as u64)).collect(),
    };
    if tally.sessions == 0 { Parts::new() } else { Parts::from([(week, part)]) }
}

fn part_json(p: &Part) -> Value {
    json!([p.calls, p.errors, p.tokens, p.looks, p.fails])
}

fn part_from(v: &Value) -> Option<Part> {
    let n = |i: usize| v.get(i)?.as_u64();
    let fails = v.get(4)?.as_object()?.iter().filter_map(|(k, n)| Some((k.clone(), n.as_u64()?))).collect();
    Some(Part { calls: n(0)?, errors: n(1)?, tokens: n(2)?, looks: n(3)?, fails })
}

fn parts_from(v: &Value) -> Option<Parts> {
    v.as_object()?.iter().map(|(week, p)| Some((week.clone(), part_from(p)?))).collect()
}

fn claude_files(user: &Path) -> Vec<PathBuf> {
    let dirs = fs::read_dir(user.join(".claude").join("projects")).into_iter().flatten().flatten();
    dirs.flat_map(|d| fs::read_dir(d.path()).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect()
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs(), meta.len()))
}

fn stored(home: &Path) -> Value {
    let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
    serde_json::from_str::<Value>(&text).ok().filter(|v| v["version"] == VERSION).unwrap_or(Value::Null)
}

fn weeks_of(v: &Value) -> Weeks {
    let apps = v["weeks"].as_object().into_iter().flatten();
    apps.map(|(app, weeks)| {
        let weeks = weeks.as_object().into_iter().flatten();
        (app.clone(), weeks.filter_map(|(day, w)| Some((day.clone(), Week::from(w)?))).collect())
    })
    .collect()
}

/// The stored weeks and when they were counted (0: never).
pub fn load(home: &Path) -> (Weeks, u64) {
    let v = stored(home);
    (weeks_of(&v), v["at"].as_u64().unwrap_or(0))
}

/// Puts the parts of one app's chats together.
fn sum<'a>(chats: impl Iterator<Item = &'a Parts>) -> BTreeMap<String, Week> {
    let (mut out, mut fails) = (BTreeMap::<String, Week>::new(), BTreeMap::<&String, BTreeMap<&String, u64>>::new());
    for (day, p) in chats.flatten() {
        let w = out.entry(day.clone()).or_default();
        w.sessions += 1;
        w.calls += p.calls;
        w.errors += p.errors;
        w.tokens += p.tokens;
        w.looks += p.looks;
        for (sig, n) in &p.fails {
            *fails.entry(day).or_default().entry(sig).or_default() += n;
        }
    }
    for (day, sigs) in fails {
        if let Some(w) = out.get_mut(day) {
            w.again = sigs.values().map(|n| n - 1).sum();
        }
    }
    out
}

/// Counts what is new and stores the weeks. A week never shrinks: Claude Code deletes old chats, their week stays.
pub fn refresh(home: &Path, user: &Path, now: u64) {
    let old = stored(home);
    let mut weeks = weeks_of(&old);
    let mut chats: BTreeMap<&str, Vec<Parts>> = BTreeMap::new();
    let mut files = serde_json::Map::new();
    let claude_ones = claude_files(user).into_iter().map(|p| (CLAUDE, p));
    for (app, path) in claude_ones.chain(sessions::all_files(user)) {
        let Some((secs, len)) = stamp(&path) else { continue };
        let key = path.to_string_lossy().into_owned();
        let known = &old["files"][&key];
        let same = known["stamp"] == json!([secs, len]);
        let parts = same.then(|| parts_from(&known["weeks"])).flatten().unwrap_or_else(|| {
            if by_script(&path) {
                Parts::new()
            } else if app == CLAUDE {
                claude(&path)
            } else {
                whole(&sessions::tally(app, &path), monday((secs / DAY_S) as i64))
            }
        });
        let kept: serde_json::Map<String, Value> = parts.iter().map(|(w, p)| (w.clone(), part_json(p))).collect();
        files.insert(key, json!({"stamp": [secs, len], "weeks": kept}));
        chats.entry(app).or_default().push(parts);
    }
    for (app, parts) in &chats {
        let slot = weeks.entry((*app).to_string()).or_default();
        for (day, week) in sum(parts.iter()) {
            if slot.get(&day).is_none_or(|had| week.calls >= had.calls) {
                slot.insert(day, week);
            }
        }
    }
    let all: Value = weeks
        .iter()
        .map(|(app, w)| (app.clone(), w.iter().map(|(d, w)| (d.clone(), w.json())).collect::<Value>()))
        .collect();
    let _ = wisply_core::save(
        home.join(FILE),
        json!({"version": VERSION, "at": now, "weeks": all, "files": files}).to_string(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_starts_on_monday() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2026-12-23T19:00").map(monday).as_deref(), Some("2026-12-21"));
        assert_eq!(day_number("2026-12-21").map(monday).as_deref(), Some("2026-12-21"));
        assert_eq!(day_number("2027-01-03").map(monday).as_deref(), Some("2026-12-28"));
        assert_eq!(day_number("2024-02-29").map(monday).as_deref(), Some("2024-02-26"));
        assert_eq!(day_number("nothing at all"), None);
    }

    fn answer(day: &str, id: &str, command: &str) -> String {
        format!(
            r#"{{"type":"assistant","entrypoint":"cli","requestId":"{id}","timestamp":"{day}T10:00:00Z","message":{{"content":[{{"type":"tool_use","name":"Bash","input":{{"command":"{command}"}}}}],"usage":{{"input_tokens":10,"cache_read_input_tokens":90,"output_tokens":5}}}}}}"#
        )
    }

    fn error(day: &str, text: &str) -> String {
        format!(
            r#"{{"type":"user","timestamp":"{day}T10:01:00Z","message":{{"content":[{{"type":"tool_result","is_error":true,"content":"{text}"}}]}}}}"#
        )
    }

    #[test]
    fn chats_are_split_by_week_and_stay_after_their_file_is_gone() {
        let base = std::env::temp_dir().join(format!("wisply-smart-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (home, chats) = (base.join("home"), base.join(".claude/projects/p"));
        fs::create_dir_all(&chats).unwrap();
        fs::create_dir_all(&home).unwrap();
        let own = [
            answer("2026-12-18", "a", "ls"),
            error("2026-12-18", "no tab t1"),
            error("2026-12-18", "no tab t2"),
            answer("2026-12-22", "b", "wisply recall port"),
            answer("2026-12-22", "b", "ls"),
        ];
        fs::write(chats.join("own.jsonl"), own.join("\n")).unwrap();
        fs::write(chats.join("script.jsonl"), answer("2026-12-22", "c", "ls").replace("\"cli\"", "\"sdk-cli\""))
            .unwrap();
        refresh(&home, &base, 50);
        let before = Week { sessions: 1, calls: 1, errors: 2, again: 1, tokens: 105, looks: 0 };
        let now = Week { sessions: 1, calls: 2, errors: 0, again: 0, tokens: 105, looks: 1 };
        let want = BTreeMap::from([("2026-12-14".to_string(), before), ("2026-12-21".to_string(), now)]);
        let (weeks, at) = load(&home);
        assert_eq!((&weeks["claude"], at), (&want, 50));
        refresh(&home, &base, 60);
        assert_eq!(load(&home).0["claude"], want, "the stored counts give the same weeks");
        fs::remove_file(chats.join("own.jsonl")).unwrap();
        refresh(&home, &base, 70);
        assert_eq!(load(&home).0["claude"], want);
        let _ = fs::remove_dir_all(&base);
    }
}
