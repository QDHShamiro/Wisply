use std::fs;
use std::path::Path;

use serde_json::Value;

use super::render::{paint, tone};

/// Run and wait counts older than this are from a runner that stopped writing; the day's savings stay.
const STALE_AFTER: u64 = 300;
const WAIT_TONE: i64 = 60;
const CALM_TONE: i64 = 0;
/// Savings below this are not worth a place on the line.
const SAVED_SHOWN: f64 = 0.005;

pub fn field(home: &Path, now: u64) -> Option<String> {
    let text = fs::read_to_string(home.join("jobs").join("status.json")).ok()?;
    let today: String = wisply_core::local_now().chars().take(10).collect();
    part(&serde_json::from_str(&text).ok()?, now, &today)
}

fn count(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn part(v: &Value, now: u64, today: &str) -> Option<String> {
    let fresh = v.get("t").and_then(Value::as_u64).is_some_and(|t| now.saturating_sub(t) <= STALE_AFTER);
    let (running, waiting) = if fresh { (count(v, "running"), count(v, "waiting")) } else { (0, 0) };
    let saved = if v.get("day").and_then(Value::as_str) == Some(today) {
        v.get("saved_today_usd").and_then(Value::as_f64).unwrap_or(0.0)
    } else {
        0.0
    };
    let mut bits = Vec::new();
    if running > 0 {
        bits.push(format!("{running} run"));
    }
    if waiting > 0 {
        bits.push(format!("{waiting} wait"));
    }
    if saved >= SAVED_SHOWN {
        bits.push(format!("saved ${saved:.2}"));
    }
    if bits.is_empty() {
        return None;
    }
    let level = if waiting > 0 { WAIT_TONE } else { CALM_TONE };
    Some(paint(tone(level), &format!("jobs {}", bits.join(" "))))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn plain(s: &str) -> String {
        let mut out = String::new();
        let mut skip = false;
        for c in s.chars() {
            match (skip, c) {
                (_, '\u{1b}') => skip = true,
                (true, 'm') => skip = false,
                (false, c) => out.push(c),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn the_segment_shows_live_jobs_and_todays_savings_only() {
        let v = json!({"t": 1000, "day": "2026-12-14", "running": 1, "waiting": 1, "saved_today_usd": 0.214});
        assert_eq!(plain(&part(&v, 1010, "2026-12-14").unwrap()), "jobs 1 run 1 wait saved $0.21");
        assert_eq!(plain(&part(&v, 1000 + STALE_AFTER + 1, "2026-12-14").unwrap()), "jobs saved $0.21");
        assert!(part(&v, 1000 + STALE_AFTER + 1, "2026-12-15").is_none());
        assert!(part(&json!({"t": 1000, "running": 0, "waiting": 0}), 1000, "2026-12-14").is_none());
    }
}
