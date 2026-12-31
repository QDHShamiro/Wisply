//! What the user's own chats show per week: tool calls, mistakes, mistakes that came again, what the user asked for and
//! how often they had to stop the AI. Chats of scripts are left out. Each app keeps its own weeks, because they count differently.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};
use wisply_core::{local_day, stamp_secs};
use wisply_memory::rows;

use crate::daemon::doctor::ai::grade::{Tally, signature};
use crate::daemon::doctor::ai::sessions;

use super::mistake::mistake;

const FILE: &str = "smart-weeks.json";
/// Counted with other rules: no measure any more, but its chats may be gone, so it is not thrown away.
const OLD_FILE: &str = "smart-weeks.old.json";
/// The mistakes made most often. A file of its own, because every session reads it when it starts.
const OFTEN_FILE: &str = "smart-often.json";
/// 3: only real mistakes count, one is known for a week, days are the user's, and stops by the user count.
const VERSION: u64 = 3;
const CLAUDE: &str = "claude";
/// The first rows of a chat tell whether a script started it.
const HEAD: u64 = 256 * 1024;
const SCRIPTS: [&str; 3] = ["\"entrypoint\":\"sdk-", "\"originator\":\"codex_exec\"", "\"source\":\"exec\""];
const TIME_KEY: &str = "\"timestamp\":\"";
const TOOL_USE: &str = "\"type\":\"tool_use\"";
const IS_ERROR: &str = "\"is_error\":true";
const TOOL_RESULT: &str = "\"type\":\"tool_result\"";
/// What Claude Code writes down when the user stops an answer or a step.
const STOPPED: &str = "[Request interrupted by user";
/// Texts in the place of the user that a program wrote.
const BY_PROGRAM: [&str; 4] = ["<", "Caveat:", "This session is being continued", "Another Claude session sent"];
/// An error is known when the same one came in the days before. A fixed span, so that a week that just began and a
/// quiet one are measured like a full one.
const KNOWN_DAYS: i64 = 7;
/// How often a mistake has to come in seven days to be told, and how many are.
const OFTEN_MIN: u64 = 3;
const OFTEN_MAX: usize = 8;
/// A text needs so many readable words to tell something.
const OFTEN_WORDS: usize = 3;

/// One week of one app, over all its chats.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    pub sessions: u64,
    pub calls: u64,
    pub errors: u64,
    /// Mistakes that had come in the seven days before.
    pub again: u64,
    /// What the user asked for.
    pub asked: u64,
    /// How often the user stopped the AI.
    pub stops: u64,
}

impl Week {
    fn json(&self) -> Value {
        json!([self.sessions, self.calls, self.errors, self.again, self.asked, self.stops])
    }

    fn from(v: &Value) -> Option<Week> {
        let n = |i: usize| v.get(i)?.as_u64();
        Some(Week { sessions: n(0)?, calls: n(1)?, errors: n(2)?, again: n(3)?, asked: n(4)?, stops: n(5)? })
    }
}

/// A chat's part of a week, with its errors by a number that stands for their text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Part {
    calls: u64,
    errors: u64,
    asked: u64,
    stops: u64,
    /// error -> day -> how often
    fails: BTreeMap<String, BTreeMap<i64, u64>>,
}

type Parts = BTreeMap<String, Part>;
pub type Weeks = BTreeMap<String, BTreeMap<String, Week>>;
/// The number of an error -> its first words
type Texts = BTreeMap<String, String>;

/// A mistake and how often it came in the last seven days and in the seven before.
#[derive(Clone, Debug, PartialEq)]
pub struct Often {
    pub text: String,
    pub now: u64,
    pub before: u64,
}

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

/// The week a moment is in, on the user's clock.
pub fn week_at(utc: i64) -> String {
    day_number(&local_day(utc)).map(monday).unwrap_or_default()
}

/// The day of a row on the user's clock.
fn day_of(row: &str) -> Option<i64> {
    let at = row.find(TIME_KEY)? + TIME_KEY.len();
    day_number(&local_day(stamp_secs(row.get(at..at + 19)?)?))
}

/// FNV-1a: the same error has the same number on every start.
fn number_of(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{hash:016x}")
}

/// Counts what the user wrote themselves: a wish, or that they stopped the AI.
fn said(row: &str, part: &mut Part) {
    let Ok(entry) = serde_json::from_str::<Value>(row) else { return };
    let kind = entry["origin"]["kind"].as_str().unwrap_or("human");
    if entry["isMeta"] == true || entry["isCompactSummary"] == true || kind != "human" {
        return;
    }
    let content = &entry["message"]["content"];
    let blocks = content.as_array().into_iter().flatten().filter_map(|b| b["text"].as_str());
    let Some(text) = content.as_str().into_iter().chain(blocks).map(str::trim).find(|t| !t.is_empty()) else { return };
    if text.starts_with(STOPPED) {
        part.stops += 1;
    } else if !BY_PROGRAM.iter().any(|p| text.starts_with(p)) {
        part.asked += 1;
    }
}

fn failed(row: &str, day: i64, part: &mut Part, texts: &mut Texts) {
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
        let Some(line) = mistake(&text) else { continue };
        part.errors += 1;
        let sig = signature(&line);
        if !sig.is_empty() {
            let number = number_of(&sig);
            *part.fails.entry(number.clone()).or_default().entry(day).or_default() += 1;
            texts.insert(number, sig);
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

fn claude(path: &Path, texts: &mut Texts) -> Parts {
    let mut parts = Parts::new();
    let Ok(file) = File::open(path) else { return parts };
    rows(file, |row| {
        let answer = row.contains("\"type\":\"assistant\"");
        let user = !answer && row.contains("\"type\":\"user\"");
        let result = user && row.contains(TOOL_RESULT);
        if !answer && !user || result && !row.contains(IS_ERROR) {
            return;
        }
        let Some(day) = day_of(row) else { return };
        let part = parts.entry(monday(day)).or_default();
        if result {
            failed(row, day, part, texts);
        } else if user {
            said(row, part);
        } else {
            part.calls += row.matches(TOOL_USE).count() as u64;
        }
    });
    parts
}

fn whole(tally: &Tally, day: i64) -> Parts {
    let part = Part {
        calls: tally.calls as u64,
        errors: tally.errors as u64,
        fails: tally.fails.iter().map(|(sig, n)| (number_of(sig), BTreeMap::from([(day, *n as u64)]))).collect(),
        ..Part::default()
    };
    if tally.sessions == 0 { Parts::new() } else { Parts::from([(monday(day), part)]) }
}

fn part_json(p: &Part) -> Value {
    json!([p.calls, p.errors, p.asked, p.stops, p.fails])
}

fn part_from(v: &Value) -> Option<Part> {
    let n = |i: usize| v.get(i)?.as_u64();
    let days = |v: &Value| -> Option<BTreeMap<i64, u64>> {
        v.as_object()?.iter().map(|(day, n)| Some((day.parse().ok()?, n.as_u64()?))).collect()
    };
    let fails = v.get(4)?.as_object()?.iter().filter_map(|(k, d)| Some((k.clone(), days(d)?))).collect();
    Some(Part { calls: n(0)?, errors: n(1)?, asked: n(2)?, stops: n(3)?, fails })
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
    let v = serde_json::from_str::<Value>(&text).unwrap_or(Value::Null);
    if v["version"] == VERSION {
        return v;
    }
    Value::Null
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

/// How often an error came that was known from the days before, per week. `days`: day -> how often.
fn known_again(days: &BTreeMap<i64, u64>) -> BTreeMap<String, u64> {
    let mut out = BTreeMap::new();
    let mut last: Option<i64> = None;
    for (day, n) in days {
        let new = last.is_none_or(|before| day - before > KNOWN_DAYS);
        *out.entry(monday(*day)).or_default() += n - u64::from(new);
        last = Some(*day);
    }
    out
}

/// The part of an error text that a reader understands: without a half sentence at its end.
fn readable(sig: &str) -> Option<String> {
    let whole = sig.split_whitespace().take(OFTEN_WORDS).count() == OFTEN_WORDS;
    let plain = sig.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count() >= OFTEN_WORDS;
    let end =
        sig.match_indices(". ").map(|(at, _)| at + 1).find(|at| sig[..*at].split_whitespace().count() >= OFTEN_WORDS);
    (whole && plain).then(|| sig[..end.unwrap_or(sig.len())].trim_end_matches([' ', '?', '(']).to_string())
}

/// The mistakes that came most often in the seven days up to `today`.
fn often<'a>(chats: impl Iterator<Item = &'a Parts>, texts: &Texts, today: i64) -> Vec<Often> {
    let mut count = BTreeMap::<&String, [u64; 2]>::new();
    for (number, days) in chats.flat_map(BTreeMap::values).flat_map(|p| &p.fails) {
        for (day, n) in days {
            let age = usize::try_from((today - day).max(0) / KNOWN_DAYS).unwrap_or(usize::MAX);
            if let Some(slot) = count.entry(number).or_default().get_mut(age) {
                *slot += n;
            }
        }
    }
    let mut all: Vec<Often> = count
        .into_iter()
        .filter(|(_, [now, _])| *now >= OFTEN_MIN)
        .filter_map(|(number, [now, before])| Some(Often { text: readable(texts.get(number)?)?, now, before }))
        .collect();
    all.sort_by(|a, b| b.now.cmp(&a.now).then_with(|| a.text.cmp(&b.text)));
    all.truncate(OFTEN_MAX);
    all
}

/// What `often` found when it was counted last.
pub fn told_often(home: &Path) -> Vec<Often> {
    let text = fs::read_to_string(home.join(OFTEN_FILE)).unwrap_or_default();
    let rows: Vec<(String, u64, u64)> = serde_json::from_str(&text).unwrap_or_default();
    rows.into_iter().map(|(text, now, before)| Often { text, now, before }).collect()
}

/// Puts the parts of one app's chats together.
fn sum<'a>(chats: impl Iterator<Item = &'a Parts>) -> BTreeMap<String, Week> {
    let (mut out, mut fails) = (BTreeMap::<String, Week>::new(), BTreeMap::<&String, BTreeMap<i64, u64>>::new());
    for (day, p) in chats.flatten() {
        let w = out.entry(day.clone()).or_default();
        w.sessions += 1;
        w.calls += p.calls;
        w.errors += p.errors;
        w.asked += p.asked;
        w.stops += p.stops;
        for (sig, days) in &p.fails {
            for (day, n) in days {
                *fails.entry(sig).or_default().entry(*day).or_default() += n;
            }
        }
    }
    for (week, n) in fails.values().flat_map(known_again) {
        if let Some(w) = out.get_mut(&week) {
            w.again += n;
        }
    }
    out
}

/// Counts what is new and stores the weeks. A week never shrinks: Claude Code deletes old chats, their week stays.
pub fn refresh(home: &Path, user: &Path, now: u64) {
    let old = stored(home);
    if old.is_null() && home.join(FILE).is_file() {
        let _ = fs::copy(home.join(FILE), home.join(OLD_FILE));
    }
    let mut weeks = weeks_of(&old);
    let mut texts: Texts = serde_json::from_value(old["texts"].clone()).unwrap_or_default();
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
                claude(&path, &mut texts)
            } else {
                whole(&sessions::tally(app, &path), day_number(&local_day(secs as i64)).unwrap_or(0))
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
    let today = day_number(&local_day(now as i64)).unwrap_or(0);
    let all_parts = || chats.values().flatten();
    // Only what can still be told: the text of an older error is not kept.
    let young = |p: &'_ Part| {
        let fresh = p.fails.iter().filter(|(_, days)| days.keys().any(|day| today - day < 2 * KNOWN_DAYS));
        fresh.map(|(number, _)| number.clone()).collect::<Vec<_>>()
    };
    let keep: BTreeSet<String> = all_parts().flat_map(BTreeMap::values).flat_map(young).collect();
    texts.retain(|number, _| keep.contains(number));
    let often: Vec<_> = often(all_parts(), &texts, today).into_iter().map(|o| (o.text, o.now, o.before)).collect();
    let _ = wisply_core::save(home.join(OFTEN_FILE), json!(often).to_string());
    let _ = wisply_core::save(
        home.join(FILE),
        json!({"version": VERSION, "at": now, "weeks": all, "files": files, "texts": texts}).to_string(),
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

    #[test]
    fn an_error_is_known_for_seven_days_whatever_week_it_is() {
        let day = |date| day_number(date).unwrap();
        // Sunday, then Monday of the next week, twice the same day, and once more much later.
        let days = BTreeMap::from([(day("2026-12-20"), 1), (day("2026-12-21"), 2), (day("2027-01-05"), 3)]);
        let want = [("2026-12-14", 0), ("2026-12-21", 2), ("2027-01-04", 2)];
        assert_eq!(known_again(&days), want.map(|(week, n)| (week.to_string(), n)).into());
    }

    #[test]
    fn weeks_counted_with_other_rules_are_put_aside() {
        let base = std::env::temp_dir().join(format!("wisply-smart-old-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (home, chats) = (base.join("home"), base.join(".claude/projects/p"));
        fs::create_dir_all(&chats).unwrap();
        fs::create_dir_all(&home).unwrap();
        let old = r#"{"version": 1, "at": 5, "weeks": {"claude": {"2026-12-14": [4, 500, 9, 8, 7000, 1]}}}"#;
        fs::write(home.join(FILE), old).unwrap();
        fs::write(chats.join("own.jsonl"), answer("2026-12-22")).unwrap();
        assert!(load(&home).0.is_empty());
        refresh(&home, &base, 50);
        let want = BTreeMap::from([("2026-12-21".to_string(), Week { sessions: 1, calls: 1, ..Week::default() })]);
        assert_eq!(load(&home).0["claude"], want);
        assert_eq!(fs::read_to_string(home.join(OLD_FILE)).unwrap(), old);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn the_most_frequent_mistakes_are_told_in_words() {
        let today = day_number("2026-12-28").unwrap();
        let sigs =
            ["File does not exist. Note: your", "? ? # total", "TypeError: ? object is not", "once is not often"];
        let texts: Texts = sigs.iter().map(|s| (number_of(s), (*s).to_string())).collect();
        let fails = |days: [&[(i64, u64)]; 4]| {
            let ages = |d: &[(i64, u64)]| d.iter().map(|(age, n)| (today - age, *n)).collect();
            sigs.iter().zip(days).map(|(s, d)| (number_of(s), ages(d))).collect()
        };
        let one =
            Part { fails: fails([&[(0, 2), (6, 1), (7, 5)], &[(0, 90)], &[(1, 4)], &[(2, 1)]]), ..Part::default() };
        let two = Part { fails: fails([&[(3, 2), (20, 9)], &[], &[], &[]]), ..Part::default() };
        let chats = [Parts::from([("2026-12-28".to_string(), one)]), Parts::from([("2026-12-21".to_string(), two)])];
        let told = |text: &str, now, before| Often { text: text.into(), now, before };
        let want = [told("File does not exist.", 5, 5), told("TypeError: ? object is not", 4, 0)];
        assert_eq!(often(chats.iter(), &texts, today), want);
    }

    fn answer(day: &str) -> String {
        format!(
            r#"{{"type":"assistant","entrypoint":"cli","timestamp":"{day}T10:00:00Z","message":{{"content":[{{"type":"tool_use","name":"Bash","input":{{"command":"ls"}}}}]}}}}"#
        )
    }

    fn user(day: &str, more: &str, content: &str) -> String {
        format!(r#"{{"type":"user"{more},"timestamp":"{day}T10:02:00Z","message":{{"content":{content}}}}}"#)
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
            user("2026-12-18", "", r#""build it""#),
            answer("2026-12-18"),
            error("2026-12-18", "no tab t1"),
            error("2026-12-18", "no tab t2"),
            error("2026-12-18", "Exit code 1\\nonly a list"),
            user("2026-12-22", "", r#"[{"type":"text","text":"[Request interrupted by user for tool use]"}]"#),
            user("2026-12-22", "", r#"[{"type":"image"},{"type":"text","text":"like this"}]"#),
            user("2026-12-22", r#","isMeta":true"#, r#""a rule""#),
            user("2026-12-22", r#","origin":{"kind":"task-notification"}"#, r#""done""#),
            user("2026-12-22", "", r#""<command-name>/clear</command-name>""#),
            user("2026-12-22", "", r#"[{"type":"tool_result","content":"fine"}]"#),
            answer("2026-12-22"),
            answer("2026-12-22"),
        ];
        fs::write(chats.join("own.jsonl"), own.join("\n")).unwrap();
        fs::write(chats.join("script.jsonl"), answer("2026-12-22").replace("\"cli\"", "\"sdk-cli\"")).unwrap();
        refresh(&home, &base, 50);
        let before = Week { sessions: 1, calls: 1, errors: 2, again: 1, asked: 1, ..Week::default() };
        let now = Week { sessions: 1, calls: 2, asked: 1, stops: 1, ..Week::default() };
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
