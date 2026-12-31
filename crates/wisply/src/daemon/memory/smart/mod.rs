//! Does the AI get better with Wisply? A score per week from the user's own chats: 100 is the first week with enough
//! work in it, higher is better. It may fall, and a new model moves it as well. A week with little work in it, or one
//! that still runs, is pulled towards 100: it can not win or lose by chance alone. Only what went wrong counts: mistakes,
//! mistakes that came again, and how often the user had to stop the AI. Using Wisply more is no merit of its own.

mod mistake;
mod scan;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::super::Daemon;
use super::super::game::{self, behind};
use super::coach;
use mistake::advice;
use scan::{Often, Week};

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
/// So many calls and wishes at the rate of the first week are added to each week before they are compared.
const STEADY: f64 = 300.0;
const STEADY_ASKED: f64 = 100.0;
/// So many of the most frequent mistakes are told to the AI at the start, each only if it came this often in a week.
const TOLD_MAX: usize = 3;
const TOLD_MIN: u64 = 5;
const RULES: &str = "Rules from your most frequent mistakes of the last 7 days:";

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

/// How often per hundred.
fn rate(n: u64, of: u64) -> f64 {
    n as f64 * PER / of.max(1) as f64
}

/// How many times better `now` is than `then`, each as how often in how many. Half a case more in the first week keeps
/// a week without any from being endless. The other week gets the same share, not another half case: in a hundred calls
/// that alone would look like more mistakes.
fn better(then: (u64, u64), now: (u64, u64), steady: f64) -> f64 {
    let calls = then.1.max(1) as f64;
    let more = 0.5 / calls;
    let usual = then.0 as f64 / calls + more;
    let now = (now.0 as f64 + more * now.1 as f64 + steady * usual) / (now.1 as f64 + steady);
    (usual / now).clamp(1.0 / MOST, MOST)
}

fn score(base: &Week, now: &Week) -> f64 {
    let mut parts = vec![
        better((base.errors, base.calls), (now.errors, now.calls), STEADY),
        better((base.again, base.calls), (now.again, now.calls), STEADY),
    ];
    if base.asked > 0 && now.asked > 0 {
        parts.push(better((base.stops, base.asked), (now.stops, now.asked), STEADY_ASKED));
    }
    PER * parts.iter().product::<f64>().powf(1.0 / parts.len() as f64)
}

fn app(id: &str, weeks: &BTreeMap<String, Week>, this_week: &str) -> Option<Value> {
    let full: Vec<(&String, &Week)> = weeks.iter().filter(|(_, w)| enough(w)).collect();
    let base = full.first()?.1;
    let rows: Vec<Value> = full
        .iter()
        .map(|(day, w)| {
            json!({
                "week": day, "score": score(base, w).round(), "sessions": w.sessions, "calls": w.calls,
                "errors": rate(w.errors, w.calls), "again": rate(w.again, w.calls),
                "stops": (w.asked > 0).then(|| rate(w.stops, w.asked)), "asked": w.asked, "running": *day == this_week,
            })
        })
        .collect();
    Some(json!({"id": id, "calls": full.iter().map(|(_, w)| w.calls).sum::<u64>(), "weeks": rows}))
}

/// The most frequent mistakes that have an advice, each advice once.
fn told(all: &[Often]) -> Vec<(&Often, &'static str)> {
    let mut out: Vec<(&Often, &'static str)> = Vec::new();
    for (o, help) in all.iter().filter(|o| o.now >= TOLD_MIN).filter_map(|o| Some((o, advice(&o.text)?))) {
        if out.iter().all(|(_, had)| *had != help) {
            out.push((o, help));
        }
    }
    out.truncate(TOLD_MAX);
    out
}

/// What to do instead of the most frequent mistakes, for the start of a session.
pub fn mistakes_line(home: &Path) -> Option<String> {
    let all = scan::told_often(home);
    let rule = |(o, help): (&Often, &str)| format!("{help} ({} {}x)", o.text.trim_end_matches('.'), o.now);
    let rules: Vec<String> = told(&all).into_iter().map(rule).collect();
    (!rules.is_empty()).then(|| format!("{RULES} {}.", rules.join("; ")))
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
    let this_week = scan::week_at(now as i64);
    let mut apps: Vec<Value> = weeks.iter().filter_map(|(id, w)| app(id, w, &this_week)).collect();
    apps.sort_by_key(|a| std::cmp::Reverse(a["calls"].as_u64()));
    let all = scan::told_often(&d.home);
    let heard = if coach::on(&d.home) { told(&all) } else { Vec::new() };
    let row = |o: &Often| {
        let told = heard.iter().any(|(h, _)| *h == o);
        json!({"text": o.text, "now": o.now, "before": o.before, "help": advice(&o.text), "told": told})
    };
    let often: Vec<Value> = all.iter().map(row).collect();
    json!({"apps": apps, "often": often, "at": at, "now": now, "counting": now.saturating_sub(at) > STALE_S})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn week(calls: u64, errors: u64, again: u64, asked: u64, stops: u64) -> Week {
        Week { sessions: 9, calls, errors, again, asked, stops }
    }

    #[test]
    fn the_first_week_is_100_and_fewer_mistakes_are_more() {
        let base = week(10_000, 990, 490, 1_000, 200);
        assert_eq!(score(&base, &base).round(), 100.0);
        let good = score(&base, &week(10_000, 490, 240, 1_000, 95));
        assert!((180.0..=200.0).contains(&good), "{good}");
        let bad = score(&base, &week(10_000, 1990, 990, 1_000, 410));
        assert!((50.0..=56.0).contains(&bad), "{bad}");
        let one = score(&base, &week(10_000, 0, 490, 1_000, 200));
        assert_eq!(one.round(), 126.0, "one number alone cannot carry the score");
        assert_eq!(score(&week(100, 1, 0, 0, 0), &week(100, 1, 0, 0, 0)).round(), 100.0);
    }

    #[test]
    fn a_short_week_with_the_same_rates_scores_like_a_long_one() {
        let base = week(10_000, 500, 200, 1_000, 100);
        for calls in [100, 400, 2_000] {
            let same = week(calls, calls / 20, calls / 50, calls / 10, calls / 100);
            assert!((score(&base, &same) - 100.0).abs() < 2.0, "{calls}: {}", score(&base, &same));
        }
        // By chance no error at all in a hundred calls is not twice as good.
        assert!(score(&base, &week(100, 0, 0, 10, 0)) < 125.0);
    }

    #[test]
    fn a_week_tells_its_numbers_per_hundred() {
        let weeks = [
            ("2026-12-14".to_string(), week(5_000, 500, 400, 0, 0)),
            ("2026-12-21".to_string(), week(5_000, 250, 100, 500, 50)),
        ];
        let v = app("claude", &weeks.into(), "2026-12-21").unwrap();
        assert_eq!((&v["weeks"][0]["score"], &v["weeks"][0]["stops"]), (&json!(100.0), &Value::Null));
        assert_eq!((&v["weeks"][1]["errors"], &v["weeks"][1]["stops"]), (&json!(5.0), &json!(10.0)));
        assert!(v["weeks"][1]["running"] == true && v["weeks"][1]["score"].as_f64().unwrap() > 150.0);
    }

    #[test]
    fn only_mistakes_with_an_advice_are_told_and_each_advice_once() {
        let often = |text: &str, now| Often { text: text.into(), now, before: 0 };
        let all = [
            often("File does not exist.", 69),
            often("Error: Lock file is already being held", 25),
            often("UnicodeEncodeError: ? codec", 24),
            often("UnicodeDecodeError: ? codec", 9),
            often("File has not been read yet.", 4),
        ];
        let told: Vec<_> = told(&all).into_iter().map(|(o, _)| o.now).collect();
        assert_eq!(told, [69, 24]);
    }

    #[test]
    fn thin_weeks_are_left_out() {
        let thin = Week { sessions: 1, calls: 500, ..Week::default() };
        let weeks = [("2026-11-16".to_string(), thin), ("2026-11-23".to_string(), week(200, 4, 1, 20, 1))].into();
        let v = app("claude", &weeks, "").unwrap();
        assert_eq!(v["weeks"].as_array().unwrap().len(), 1);
        assert_eq!((&v["weeks"][0]["week"], &v["weeks"][0]["score"]), (&json!("2026-11-23"), &json!(100.0)));
        assert_eq!(v["weeks"][0]["errors"], 2.0);
        assert!(app("codex", &BTreeMap::new(), "").is_none());
    }
}
