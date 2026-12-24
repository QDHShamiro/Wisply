//! The plan usage as Claude Code last told the status line, kept for parts that must not run the plan dry.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const FILE: &str = "plan-usage.json";
/// The same numbers are written again only after this many seconds.
const AGAIN_S: u64 = 60;
const WINDOWS: [&str; 2] = ["five_hour", "seven_day"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    /// The fuller one of the two windows, in percent.
    pub pct: f64,
    /// Seconds since Claude Code told it.
    pub age: u64,
}

fn path(home: &Path) -> PathBuf {
    home.join(FILE)
}

fn stored(home: &Path) -> Value {
    fs::read_to_string(path(home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

pub(super) fn keep(home: &Path, input: &Value, now: u64) {
    let Some(limits) = input.get("rate_limits").filter(|l| WINDOWS.iter().any(|w| l.get(*w).is_some())) else { return };
    let old = stored(home);
    let fresh = old["at"].as_u64().is_some_and(|at| now.saturating_sub(at) < AGAIN_S);
    if !(fresh && &old["limits"] == limits) {
        let _ = wisply_core::save(path(home), json!({"at": now, "limits": limits}).to_string());
    }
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
        let _ = fs::remove_dir_all(&home);
    }
}
