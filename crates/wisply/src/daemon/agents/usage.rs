//! How much of what the plans allow is used. The programs say it themselves, without a turn: Claude Code over a line
//! that is open anyway or a short start of its own, Codex the same way. In between counts what a status line leaves.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Fail, save};

use super::ais;
use super::board::now;
use super::direct;
use super::line;
use super::transcript::{claude_home, millis};
use crate::daemon::claude::claude_answer;

/// Where a status line leaves what Claude Code told it about the plan: the one of Wisply, or another one.
const TOLD: &str = "statusline/limits.json";
const TOLD_FRESH_S: u64 = 60;
const TOLD_ELSEWHERE: &str = "usage-limits.json";
const FILE: &str = "usage.json";
const CLAUDE: &str = "claude";
const CODEX: &str = "codex";
/// A question over an open line costs nothing, a start of the program some seconds of work for the PC.
const BY_LINE: Duration = Duration::from_secs(60);
const BY_START: Duration = Duration::from_secs(300);
const CODEX_START: Duration = Duration::from_secs(900);
/// The user wants to know it now.
const BY_HAND: Duration = Duration::from_secs(5);
const LINE_WAIT: Duration = Duration::from_secs(15);
const START_WAIT: Duration = Duration::from_secs(30);
/// Two answers about the same window differ by seconds.
const SAME_S: i64 = 600;
const DAY_MINS: i64 = 1440;

type Held = BTreeMap<String, Value>;
static HELD: Mutex<Option<Held>> = Mutex::new(None);
static ASKED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);
static ASKING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read(file: &Path) -> Option<Value> {
    serde_json::from_str(fs::read_to_string(file).ok()?.trim_start_matches('\u{feff}')).ok()
}

fn file(home: &Path) -> PathBuf {
    home.join("agents").join(FILE)
}

fn held<R>(home: &Path, f: impl FnOnce(&mut Held) -> R) -> R {
    let load = || read(&file(home)).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    f(locked(&HELD).get_or_insert_with(load))
}

fn part(key: &str, name: &str, used: &Value, reset: Option<i64>) -> Option<Value> {
    let used = used.as_f64()?.clamp(0.0, 100.0).round();
    Some(json!({"key": key, "name": name, "used": used, "reset": reset?}))
}

fn secs(stamp: &Value) -> Option<i64> {
    stamp.as_str().map(|s| millis(s) / 1000).filter(|s| *s > 0)
}

/// The answer of Claude Code to `get_usage`.
fn of_claude(v: &Value) -> Vec<Value> {
    let limits = &v["rate_limits"];
    let whole = |key: &str, of: &str| part(key, "", &limits[of]["utilization"], secs(&limits[of]["resets_at"]));
    let models = limits["limits"].as_array().into_iter().flatten().filter_map(|l| {
        let name = l["scope"]["model"]["display_name"].as_str()?;
        part(&format!("model {name}"), name, &l["percent"], secs(&l["resets_at"]))
    });
    [whole("day", "five_hour"), whole("week", "seven_day")].into_iter().flatten().chain(models).collect()
}

/// What a status line got from Claude Code.
fn of_line(v: &Value) -> Vec<Value> {
    let whole = |key: &str, of: &str| {
        let l = &v["rate_limits"][of];
        part(key, "", &l["used_percentage"], l["resets_at"].as_i64())
    };
    [whole("day", "five_hour"), whole("week", "seven_day")].into_iter().flatten().collect()
}

/// The limits of Codex, each with the length of its window.
fn of_codex(v: &Value) -> Vec<Value> {
    let one = |key: &str| {
        let l = &v[key];
        let mins = l["windowDurationMins"].as_i64().unwrap_or(0);
        let name = if mins < DAY_MINS { format!("{} h", mins / 60) } else { format!("{} d", mins / DAY_MINS) };
        part(key, if mins > 0 { &name } else { "" }, &l["usedPercent"], l["resetsAt"].as_i64())
    };
    [one("primary"), one("secondary")].into_iter().flatten().collect()
}

/// A session that rests keeps telling the number of its last answer, so within one window the use never goes down.
fn at_least(mut told: Vec<Value>, before: &Value) -> Vec<Value> {
    for new in &mut told {
        let same = |old: &&Value| {
            let gap = old["reset"].as_i64().zip(new["reset"].as_i64()).map(|(a, b)| (a - b).abs());
            old["key"] == new["key"] && gap.is_some_and(|g| g < SAME_S)
        };
        let old = before.as_array().into_iter().flatten().find(same);
        if let Some(old) = old.filter(|o| o["used"].as_f64() > new["used"].as_f64()) {
            new["used"] = old["used"].clone();
        }
    }
    told
}

/// What an AI said itself, which counts more than anything known before.
fn keep(home: &Path, ai: &str, parts: Vec<Value>) {
    if parts.is_empty() {
        return;
    }
    held(home, |h| {
        h.insert(ai.into(), json!({"at": now(), "parts": parts}));
        let _ = fs::create_dir_all(home.join("agents"));
        let _ = save(file(home), json!(h).to_string());
    });
}

/// A running Codex tells it by itself.
pub fn codex_said(limits: &Value) {
    if limits["limitId"].as_str().is_none_or(|id| id == CODEX) {
        keep(&wisply_proto::home(), CODEX, of_codex(limits));
    }
}

fn ask_claude(home: &Path) -> Result<Vec<Value>, Fail> {
    let want = json!({"subtype": "get_usage", "skip_behaviors": true});
    if let Some(said) = direct::peek(&want, LINE_WAIT) {
        return said.map(|v| of_claude(&v));
    }
    let args = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
    ];
    let order = |id: &str, request: &Value| json!({"type": "control_request", "request_id": id, "request": request});
    let lines = format!("{}\n{}", order("1", &json!({"subtype": "initialize"})), order("2", &want));
    let said = claude_answer(&args, home, &lines, START_WAIT, |v| v["response"]["request_id"] == "2")?;
    Ok(of_claude(&said["response"]["response"]))
}

fn ask(home: &Path, ai: &str) -> Result<Vec<Value>, Fail> {
    if ai == CLAUDE { ask_claude(home) } else { Ok(of_codex(&line::codex_limits(home)?["rateLimits"])) }
}

/// Asks in the background when what is known is old enough.
fn renew(home: &Path, ai: &str, by_hand: bool) {
    let pause = match ai {
        _ if by_hand => BY_HAND,
        CLAUDE if direct::peeks() => BY_LINE,
        CLAUDE => BY_START,
        _ => CODEX_START,
    };
    if locked(&ASKED).get(ai).is_some_and(|t| t.elapsed() < pause) || !locked(&ASKING).insert(ai.into()) {
        return;
    }
    let (home, ai) = (home.to_path_buf(), ai.to_string());
    thread::spawn(move || {
        if let Ok(parts) = ask(&home, &ai) {
            keep(&home, &ai, parts);
        }
        locked(&ASKED).insert(ai.clone(), Instant::now());
        locked(&ASKING).remove(&ai);
    });
}

/// What is known of the plans of these AIs, as "claude,codex". A newer answer is on its way when it is time for one.
pub fn plans(home: &Path, ais: &str, by_hand: bool) -> Value {
    let mut all = Vec::new();
    for ai in [CLAUDE, CODEX].into_iter().filter(|ai| ais.split(',').any(|a| a == *ai)) {
        if ai == CODEX && !ais::get(CODEX).is_ok_and(|c| ais::find(&c).is_some()) {
            continue;
        }
        renew(home, ai, by_hand);
        let mut v = held(home, |h| h.get(ai).cloned()).unwrap_or(Value::Null);
        if ai == CLAUDE {
            let left = [home.join(TOLD), claude_home().join(TOLD_ELSEWHERE)];
            let newest = left.iter().filter_map(|f| read(f)).max_by_key(|v| v["at"].as_i64()).unwrap_or(Value::Null);
            v = newer(v, &newest);
        }
        let until = now();
        let parts = v["parts"].as_array().into_iter().flatten().filter(|p| p["reset"].as_i64() > Some(until));
        let asking = locked(&ASKING).contains(ai);
        all.push(json!({"ai": ai, "name": ais::name(ai), "at": v["at"], "asking": asking, "parts": parts.collect::<Vec<_>>()}));
    }
    json!(all)
}

/// What is known, or what a status line said after that. It knows nothing of single models: those stay.
fn newer(known: Value, told: &Value) -> Value {
    if told["at"].as_i64() <= known["at"].as_i64() {
        return known;
    }
    let mut parts = at_least(of_line(told), &known["parts"]);
    let more = known["parts"].as_array().into_iter().flatten();
    let more: Vec<Value> = more.filter(|k| !parts.iter().any(|p| p["key"] == k["key"])).cloned().collect();
    parts.extend(more);
    json!({"at": told["at"], "parts": parts})
}

/// Keeps what the status line was told about the plan, for the window.
pub fn keep_plan(home: &Path, input: &Value, now: u64) {
    let file = home.join(TOLD);
    let told = &input["rate_limits"];
    let known =
        |v: Value| v["rate_limits"] == *told && now.saturating_sub(v["at"].as_u64().unwrap_or(0)) < TOLD_FRESH_S;
    if told.is_object() && !read(&file).is_some_and(known) {
        let _ = file.parent().map(fs::create_dir_all);
        let _ = save(&file, json!({"at": now, "rate_limits": told}).to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week(used: f64, reset: i64) -> Value {
        json!({"key": "week", "name": "", "used": used, "reset": reset})
    }

    #[test]
    fn the_answers_of_both_programs_are_read() {
        let v = json!({"rate_limits": {
            "five_hour": null,
            "seven_day": {"utilization": 30.6, "resets_at": "2026-12-28T18:00:00+00:00"},
            "limits": [
                {"kind": "weekly_all", "percent": 31, "resets_at": "2026-12-28T18:00:00+00:00", "scope": null},
                {"kind": "weekly_scoped", "percent": 4, "resets_at": "2026-12-28T18:00:00+00:00", "scope": {"model": {"display_name": "Fable"}}},
            ],
        }});
        let fable = json!({"key": "model Fable", "name": "Fable", "used": 4.0, "reset": 1_798_480_800});
        assert_eq!(of_claude(&v), [week(31.0, 1_798_480_800), fable]);
        assert!(of_claude(&json!({"rate_limits": null})).is_empty());
        let v = json!({"primary": {"usedPercent": 46, "windowDurationMins": 43200, "resetsAt": 9}, "secondary": null});
        assert_eq!(of_codex(&v), [json!({"key": "primary", "name": "30 d", "used": 46.0, "reset": 9})]);
        let v = json!({"primary": {"usedPercent": 1, "windowDurationMins": 300, "resetsAt": 9}});
        assert_eq!(of_codex(&v)[0]["name"], "5 h");
    }

    #[test]
    fn a_status_line_is_kept_and_only_counts_when_newer() {
        let home = std::env::temp_dir().join(format!("wisply-usage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let limits =
            json!({"five_hour": {"used_percentage": 34.4, "resets_at": 200}, "seven_day": {"used_percentage": 88}});
        keep_plan(&home, &json!({"rate_limits": limits}), 100);
        keep_plan(&home, &json!({"model": {}}), 101);
        let told = read(&home.join(TOLD)).unwrap();
        assert_eq!(of_line(&told), [json!({"key": "day", "name": "", "used": 34.0, "reset": 200})]);
        fs::remove_dir_all(home).unwrap();

        let told = |at: i64, used: f64| json!({"at": at, "rate_limits": {"seven_day": {"used_percentage": used, "resets_at": 9000}}});
        let fable = json!({"key": "model Fable", "name": "Fable", "used": 4.0, "reset": 9000});
        let known = json!({"at": 50, "parts": [week(20.0, 9001), fable]});
        assert_eq!(newer(known.clone(), &told(50, 99.0)), known);
        assert_eq!(newer(known.clone(), &told(51, 18.0))["parts"], json!([week(20.0, 9000), fable]));
        assert_eq!(newer(known.clone(), &told(51, 21.0))["parts"][0]["used"], 21.0);
        assert_eq!(newer(Value::Null, &told(51, 1.0)), json!({"at": 51, "parts": [week(1.0, 9000)]}));
        assert_eq!(newer(known.clone(), &Value::Null), known);
    }

    #[test]
    fn a_new_window_starts_low() {
        assert_eq!(at_least(vec![week(1.0, 90_000)], &json!([week(97.0, 9000)]))[0]["used"], 1.0);
        assert_eq!(at_least(vec![week(1.0, 9000)], &Value::Null)[0]["used"], 1.0);
    }
}
