//! Does the AI get better with Wisply? A score per week from the user's own chats: 100 is the first week with enough
//! work in it, higher is better. It may fall, and a new model moves it as well.

mod scan;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::super::Daemon;
use super::super::game::{self, behind};
use scan::Week;

const FIRST: Duration = Duration::from_secs(10 * 60);
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// An open page counts again after this many seconds.
const STALE_S: u64 = 10 * 60;
/// A week with less says nothing.
const SESSIONS_MIN: u64 = 3;
const CALLS_MIN: u64 = 100;
/// One number may at most double or halve its part, so that none of them decides alone.
const MOST: f64 = 2.0;
const PER: f64 = 100.0;

static COUNTING: AtomicBool = AtomicBool::new(false);

pub fn epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

struct Free;

impl Drop for Free {
    fn drop(&mut self) {
        COUNTING.store(false, Ordering::Release);
    }
}

fn count(home: &Path) {
    if COUNTING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _free = Free;
    scan::refresh(home, &wisply_proto::user_dir(), epoch());
}

/// Counts now and then without the page, because the AI apps delete old chats.
pub fn start(home: PathBuf) {
    let _ = thread::Builder::new().name("smart".into()).spawn(move || {
        behind();
        thread::sleep(FIRST);
        loop {
            if game::running().is_empty() {
                count(&home);
            }
            thread::sleep(EVERY);
        }
    });
}

fn enough(w: &Week) -> bool {
    w.sessions >= SESSIONS_MIN && w.calls >= CALLS_MIN
}

fn rate(n: u64, w: &Week) -> f64 {
    n as f64 * PER / w.calls.max(1) as f64
}

/// How many times better `now` is than `then`; one more on both sides keeps a week without any from being endless.
fn better(then: (u64, &Week), now: (u64, &Week)) -> f64 {
    (rate(then.0 + 1, then.1) / rate(now.0 + 1, now.1)).clamp(1.0 / MOST, MOST)
}

fn score(base: &Week, now: &Week) -> f64 {
    let mut parts = vec![better((base.errors, base), (now.errors, now)), better((base.again, base), (now.again, now))];
    if base.tokens > 0 && now.tokens > 0 {
        parts.push(better((base.tokens, base), (now.tokens, now)));
    }
    if base.looks + now.looks > 0 {
        parts.push(1.0 / better((base.looks, base), (now.looks, now)));
    }
    PER * parts.iter().product::<f64>().powf(1.0 / parts.len() as f64)
}

fn app(id: &str, weeks: &std::collections::BTreeMap<String, Week>) -> Option<Value> {
    let full: Vec<(&String, &Week)> = weeks.iter().filter(|(_, w)| enough(w)).collect();
    let base = full.first()?.1;
    let rows: Vec<Value> = full
        .iter()
        .map(|(day, w)| {
            json!({
                "week": day, "score": score(base, w).round(), "sessions": w.sessions, "calls": w.calls,
                "errors": rate(w.errors, w), "again": rate(w.again, w), "tokens": w.tokens / w.calls.max(1),
                "looks": rate(w.looks, w),
            })
        })
        .collect();
    Some(json!({"id": id, "calls": full.iter().map(|(_, w)| w.calls).sum::<u64>(), "weeks": rows}))
}

pub fn board(d: &Daemon) -> Value {
    let (weeks, at) = scan::load(&d.home);
    let now = epoch();
    if now.saturating_sub(at) > STALE_S && !COUNTING.load(Ordering::Acquire) {
        let home = d.home.clone();
        let _ = thread::Builder::new().name("smart-now".into()).spawn(move || {
            if !game::playing().is_empty() {
                behind();
            }
            count(&home);
        });
    }
    let mut apps: Vec<Value> = weeks.iter().filter_map(|(id, w)| app(id, w)).collect();
    apps.sort_by_key(|a| std::cmp::Reverse(a["calls"].as_u64()));
    json!({"apps": apps, "at": at, "now": now, "counting": now.saturating_sub(at) > STALE_S})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week(calls: u64, errors: u64, again: u64, tokens: u64, looks: u64) -> Week {
        Week { sessions: 9, calls, errors, again, tokens, looks }
    }

    #[test]
    fn the_first_week_is_100_and_better_numbers_are_more() {
        let base = week(1000, 99, 49, 1_000_000, 9);
        assert_eq!(score(&base, &base).round(), 100.0);
        let good = week(1000, 49, 24, 500_000, 19);
        assert_eq!(score(&base, &good).round(), 200.0);
        let bad = week(1000, 199, 99, 2_000_000, 4);
        assert_eq!(score(&base, &bad).round(), 50.0);
        let one = week(1000, 0, 49, 1_000_000, 9);
        assert_eq!(score(&base, &one).round(), 119.0, "one number alone cannot carry the score");
        assert_eq!(score(&week(100, 1, 0, 0, 0), &week(100, 1, 0, 0, 0)).round(), 100.0);
    }

    #[test]
    fn thin_weeks_are_left_out() {
        let thin = Week { sessions: 1, calls: 500, ..Week::default() };
        let weeks = [("2026-11-16".to_string(), thin), ("2026-11-23".to_string(), week(200, 4, 1, 900, 1))].into();
        let v = app("claude", &weeks).unwrap();
        assert_eq!(v["weeks"].as_array().unwrap().len(), 1);
        assert_eq!((&v["weeks"][0]["week"], &v["weeks"][0]["score"]), (&json!("2026-11-23"), &json!(100.0)));
        assert_eq!(v["weeks"][0]["errors"], 2.0);
        assert!(app("codex", &std::collections::BTreeMap::new()).is_none());
    }
}
