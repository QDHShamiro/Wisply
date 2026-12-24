//! How much of the weekly plan limit is used. Claude Code tells the status line with every draw, the status line notes it
//! here: no login is read and nothing goes over the network.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const FILE: &str = "plan-week.json";

#[derive(Debug, PartialEq)]
pub struct Week {
    pub percent: f64,
    /// Unix seconds, 0 when Claude Code did not say
    pub resets: i64,
}

fn file(home: &Path) -> PathBuf {
    home.join("statusline").join(FILE)
}

fn week_in(input: &Value) -> Option<Week> {
    let week = input.pointer("/rate_limits/seven_day")?;
    let percent = week.get("used_percentage")?.as_f64().filter(|p| p.is_finite() && *p >= 0.0)?;
    Some(Week { percent, resets: week.get("resets_at").and_then(Value::as_i64).unwrap_or(0) })
}

fn stored(home: &Path) -> Option<Week> {
    let v: Value = serde_json::from_str(&fs::read_to_string(file(home)).ok()?).ok()?;
    Some(Week { percent: v["percent"].as_f64()?, resets: v["resets"].as_i64()? })
}

/// Keeps the figure of a status line input, and writes only when it changed.
pub fn note(home: &Path, input: &Value) {
    let Some(week) = week_in(input) else { return };
    if stored(home).as_ref() == Some(&week) {
        return;
    }
    let path = file(home);
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let _ = path.parent().map(fs::create_dir_all);
    let _ = fs::write(&tmp, json!({"percent": week.percent, "resets": week.resets}).to_string())
        .and_then(|()| fs::rename(&tmp, &path));
}

/// The last figure, none when it was never told or its week is over.
pub fn week(home: &Path, now: i64) -> Option<Week> {
    stored(home).filter(|w| w.resets == 0 || w.resets > now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(percent: f64, resets: i64) -> Value {
        json!({"rate_limits": {"seven_day": {"used_percentage": percent, "resets_at": resets}}})
    }

    #[test]
    fn the_last_figure_is_kept_until_its_week_ends() {
        let home = std::env::temp_dir().join(format!("credits-plan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(week(&home, 100), None);
        note(&home, &told(40.0, 500));
        note(&home, &json!({"model": "a line without limits"}));
        note(&home, &told(-3.0, 900));
        assert_eq!(week(&home, 100), Some(Week { percent: 40.0, resets: 500 }));
        note(&home, &told(41.5, 500));
        assert_eq!(week(&home, 499).unwrap().percent, 41.5);
        assert_eq!(week(&home, 500), None, "a new week began, the old figure says nothing about it");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_broken_file_is_no_figure() {
        let home = std::env::temp_dir().join(format!("credits-plan-bad-{}", std::process::id()));
        let _ = fs::create_dir_all(home.join("statusline"));
        fs::write(file(&home), "{").unwrap();
        assert_eq!(week(&home, 0), None);
        let _ = fs::remove_dir_all(&home);
    }
}
