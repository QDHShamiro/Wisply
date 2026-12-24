//! The plan usage as Claude Code last told the status line, kept for parts that must not run the plan dry.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value, json};

const FILE: &str = "plan-usage.json";
/// The same numbers are written again only after this many seconds.
const AGAIN_S: u64 = 60;
const WINDOWS: [&str; 2] = ["five_hour", "seven_day"];
/// A chat whose transcript grew this lately has heard from the plan just now.
const LIVE: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    /// The fuller one of the two windows, in percent.
    pub pct: f64,
    /// Seconds since Claude Code told it.
    pub age: u64,
}

/// The weekly window.
#[derive(Debug, PartialEq)]
pub struct Week {
    pub percent: f64,
    /// Unix seconds, 0 when Claude Code did not say
    pub resets: i64,
}

fn path(home: &Path) -> PathBuf {
    home.join(FILE)
}

fn stored(home: &Path) -> Value {
    fs::read_to_string(path(home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// True when this chat talked to Claude a moment ago. One that rests still tells what it heard hours ago.
fn live(input: &Value) -> bool {
    let Some(file) = input["transcript_path"].as_str() else { return true };
    let when = fs::metadata(file).and_then(|m| m.modified()).ok();
    when.is_some_and(|t| SystemTime::now().duration_since(t).map_or(true, |age| age < LIVE))
}

/// What is known of the windows after this chat told its figures. Within one window the use only grows, so a lower
/// figure is an old one, unless the chat is live: then the plan itself has changed.
fn merged(old: &Value, told: &Map<String, Value>, live: bool, now: u64) -> Map<String, Value> {
    let resets = |w: &Value| w["resets_at"].as_f64().unwrap_or(0.0);
    let minute = |w: &Value| (resets(w) / 60.0).round();
    let used = |w: &Value| w["used_percentage"].as_f64().unwrap_or(0.0);
    let running = |w: &Value| resets(w) > now as f64;
    let mut all: Map<String, Value> = old
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, w)| running(w))
        .map(|(k, w)| (k.clone(), w.clone()))
        .collect();
    for (name, new) in told {
        let stale = all.get(name).is_some_and(|w| !live && (minute(new), used(new)) < (minute(w), used(w)));
        if !stale {
            all.insert(name.clone(), new.clone());
        }
    }
    all
}

pub(super) fn keep(home: &Path, input: &Value, now: u64) {
    let told = input.get("rate_limits").and_then(Value::as_object);
    let Some(told) = told.filter(|l| WINDOWS.iter().any(|w| l.contains_key(*w))) else { return };
    let old = stored(home);
    let live = live(input);
    let limits = Value::Object(merged(&old["limits"], told, live, now));
    let same = old["limits"] == limits;
    let fresh = old["at"].as_u64().is_some_and(|at| now.saturating_sub(at) < AGAIN_S);
    if !(same && (fresh || !live)) {
        let _ = wisply_core::note(path(home), json!({"at": now, "limits": limits}).to_string());
    }
}

/// The weekly window, none when it was never told or is over.
pub fn week(home: &Path, now: i64) -> Option<Week> {
    let v = stored(home);
    let w = v["limits"].get(WINDOWS[1])?;
    let percent = w["used_percentage"].as_f64().filter(|p| p.is_finite() && *p >= 0.0)?;
    let week = Week { percent, resets: w["resets_at"].as_f64().unwrap_or(0.0) as i64 };
    (week.resets == 0 || week.resets > now).then_some(week)
}

fn away(s: u64) -> String {
    match (s / 86_400, s / 3600 % 24, s / 60 % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

/// Every window with its percentage and when it starts again, none when Claude Code never told it.
pub fn line(home: &Path, now: u64) -> Option<String> {
    let v = stored(home);
    let part = |(key, name): (&str, &str)| {
        let w = v["limits"].get(key)?;
        let (pct, at) = (w["used_percentage"].as_f64()?, w["resets_at"].as_f64().unwrap_or(0.0) as u64);
        Some(match at {
            0 => format!("{name} {pct:.0} % used"),
            at if at <= now => format!("{name} 0 % used, just started again"),
            at => format!("{name} {pct:.0} % used, starts again in {}", away(at - now)),
        })
    };
    let parts: Vec<String> = WINDOWS.into_iter().zip(["5 hours", "week"]).filter_map(part).collect();
    let age = away(now.saturating_sub(v["at"].as_u64()?));
    (!parts.is_empty()).then(|| format!("plan | {} | told by Claude Code {age} ago", parts.join(" | ")))
}

/// None when Claude Code never told it. A window that has started again since counts as empty.
pub fn usage(home: &Path, now: u64) -> Option<Usage> {
    let v = stored(home);
    let part = |name: &str| {
        let w = v["limits"].get(name)?;
        let over = w["resets_at"].as_f64().is_some_and(|at| at <= now as f64);
        let pct = w["used_percentage"].as_f64()?;
        Some(if over { 0.0 } else { pct })
    };
    let pct = WINDOWS.iter().filter_map(|w| part(w)).reduce(f64::max)?;
    Some(Usage { pct, age: now.saturating_sub(v["at"].as_u64()?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fuller_window_counts_until_it_starts_again() {
        let home = std::env::temp_dir().join(format!("wisply-plan-usage-{}", std::process::id()));
        let _ = fs::create_dir_all(&home);
        assert_eq!(usage(&home, 100), None);
        keep(&home, &json!({"model": {}}), 100);
        assert_eq!(usage(&home, 100), None);
        let input = json!({"rate_limits": {
            "five_hour": {"used_percentage": 91.5, "resets_at": 500},
            "seven_day": {"used_percentage": 40, "resets_at": 9000}}});
        keep(&home, &input, 100);
        assert_eq!(usage(&home, 130), Some(Usage { pct: 91.5, age: 30 }));
        assert_eq!(usage(&home, 600).map(|u| u.pct), Some(40.0));
        assert_eq!(
            line(&home, 400).unwrap(),
            "plan | 5 hours 92 % used, starts again in 1 min | week 40 % used, starts again in 2 h 23 min | told by \
             Claude Code 5 min ago"
        );
        assert!(line(&home, 600).unwrap().contains("5 hours 0 % used, just started again"));
        assert_eq!(line(&home.join("none"), 600), None);
        assert_eq!(away(200_000), "2 d 7 h");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_resting_chat_does_not_bring_back_an_old_figure() {
        let home = std::env::temp_dir().join(format!("wisply-plan-rest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let (busy, resting) = (home.join("busy.jsonl"), home.join("resting.jsonl"));
        fs::write(&busy, "{}").unwrap();
        fs::write(&resting, "{}").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options().write(true).open(&resting).unwrap().set_modified(old).unwrap();
        let told = |chat: &Path, pct: f64, resets: u64| json!({"transcript_path": chat, "rate_limits": {"seven_day": {"used_percentage": pct, "resets_at": resets}}});
        let at = |now: u64| (week(&home, now as i64).unwrap().percent, stored(&home)["at"].as_u64().unwrap());
        keep(&home, &told(&busy, 23.0, 900), 100);
        keep(&home, &told(&resting, 19.0, 900), 110);
        keep(&home, &told(&resting, 23.0, 900), 300);
        assert_eq!(at(300), (23.0, 100), "nothing new, nothing written");
        keep(&home, &told(&resting, 80.0, 90), 310);
        assert_eq!(at(310), (23.0, 100), "a window that is long over");
        keep(&home, &told(&busy, 12.0, 900), 320);
        assert_eq!(at(320), (12.0, 320), "a bigger plan");
        keep(&home, &told(&resting, 1.0, 2000), 330);
        assert_eq!(at(330), (1.0, 330), "the next window");
        assert_eq!(week(&home, 2000), None, "a new week began, the old figure says nothing about it");
        let both = json!({"rate_limits": {"five_hour": {"used_percentage": 50, "resets_at": 1500}}});
        keep(&home, &both, 400);
        assert_eq!(usage(&home, 400).map(|u| u.pct), Some(50.0));
        assert_eq!(at(400).0, 1.0, "a window that was not told again stays");
        fs::write(path(&home), "{").unwrap();
        assert_eq!(week(&home, 0), None);
        let _ = fs::remove_dir_all(&home);
    }
}
