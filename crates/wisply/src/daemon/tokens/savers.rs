//! One row per thing that saves tokens or time: measured numbers apart from estimates.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use wisply_core::ledger::{Day, Ledger};
use wisply_core::{Fail, local_day};

use super::transcript::claude_home;
use super::usage::{self, Count, Models, Usage};
use super::{CLAIMED, group_of, int, read_days, span, summarize};
use crate::daemon::agents::price::{self, Tokens};
use crate::daemon::memory::room;
use crate::daemon::memory::smart::epoch;

/// `wisply bench stack`, "Memory, 201 notes": by hand against one recall (README).
const RECALL_BY_HAND: i64 = 7_289;
/// `wisply bench stack`, "Find code by name": grep against `wisply code` (README), the smallest measured gap.
const GREP: i64 = 149;
const CODE_ANSWER: i64 = 44;
const BIG_MODEL: &str = "opus";

/// Everything that saves tokens, in the order of the rows and of the numbers of a day.
const SAVERS: [&str; 5] = ["browser", "headroom", "rtk", "memory", "code"];
/// day on the user's clock -> tokens each of the `SAVERS` saved
type Saved = BTreeMap<String, [i64; SAVERS.len()]>;

/// (successful runs, all runs, tokens read) of one command.
fn command(days: &BTreeMap<String, Day>, name: &str) -> (i64, i64, i64) {
    days.values().map(|d| of_day(d, name)).fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2))
}

fn of_day(day: &Day, name: &str) -> (i64, i64, i64) {
    day.get(name)
        .map_or((0, 0, 0), |&[good, bad, n_ok, n_bad, ..]| (good, good + bad, n_ok.div_euclid(4) + n_bad.div_euclid(4)))
}

fn by_memory(recalled: i64, used: i64) -> i64 {
    (recalled * RECALL_BY_HAND - used).max(0)
}

/// What each day brought. Headroom and rtk cut what is left after the others, so nothing counts twice.
fn per_day(all: &Ledger, headroom: &Value, rtk: &[Cut]) -> Saved {
    let mut out = Saved::new();
    for (day, [_, saved]) in &summarize(all).days {
        out.entry(day.clone()).or_default()[0] = *saved;
    }
    for d in headroom["days"].as_array().into_iter().flatten() {
        if let Some(day) = d["name"].as_str() {
            out.entry(day.into()).or_default()[1] += int(d.get("tokens"));
        }
    }
    for cut in rtk {
        out.entry(cut.day.clone()).or_default()[2] += cut.saved;
    }
    for (day, cmds) in &all.days {
        let (recalled, _, used) = of_day(cmds, "recall");
        let slot = out.entry(day.clone()).or_default();
        slot[3] = by_memory(recalled, used);
        slot[4] = of_day(cmds, "code").0 * (GREP - CODE_ANSWER);
    }
    out
}

fn rtk_bin() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "rtk.exe" } else { "rtk" };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::home_dir().unwrap_or_default();
    std::env::split_paths(&path)
        .chain([home.join(".headroom").join("bin"), home.join(".cargo").join("bin")])
        .map(|dir| dir.join(exe))
        .find(|p| p.is_file())
}

/// What rtk cut on one day.
struct Cut {
    day: String,
    commands: i64,
    saved: i64,
}

/// The days of rtk, as it counts them itself.
fn cuts(json: &[u8]) -> Option<Vec<Cut>> {
    let v: Value = serde_json::from_slice(json).ok()?;
    let one = |d: &Value| {
        Some(Cut {
            day: d["date"].as_str()?.into(),
            commands: int(d.get("commands")),
            saved: int(d.get("saved_tokens")),
        })
    };
    Some(v["daily"].as_array()?.iter().filter_map(one).collect())
}

fn rtk() -> Option<Vec<Cut>> {
    let mut cmd = Command::new(rtk_bin()?);
    cmd.args(["gain", "--daily", "--format", "json"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cuts(&cmd.output().ok().filter(|o| o.status.success())?.stdout)
}

fn dollars(model: &str, [_, input, write, read, out, hour]: Count) -> f64 {
    price::cost(model, Tokens { input, write, hour, read, out })
}

fn per_model(models: &Models) -> BTreeMap<&str, Count> {
    let mut out: BTreeMap<&str, Count> = BTreeMap::new();
    for (model, c) in models.values().flatten() {
        let slot = out.entry(model).or_default();
        for (a, b) in slot.iter_mut().zip(c) {
            *a += b;
        }
    }
    out
}

fn model_rows(models: &Models) -> Vec<Value> {
    per_model(models)
        .into_iter()
        .map(|(model, c)| {
            json!({"model": model, "requests": c[0], "tokens": fresh(&c), "cached": c[3], "usd": price::rate(model).map(|_| dollars(model, c))})
        })
        .collect()
}

/// What the Sonnet and Haiku requests would have cost on Opus, minus what they and the advisor did cost.
/// Models without a known price are left out: nothing is claimed for them.
fn cheaper_usd(u: &Usage) -> f64 {
    let main = per_model(&u.main);
    let input = |model: &str| price::rate(model).map(|rate| rate.input);
    let small = main.iter().filter(|(m, _)| input(m).is_some_and(|dollars| Some(dollars) < input(BIG_MODEL)));
    let spared: f64 = small.map(|(m, c)| dollars(BIG_MODEL, *c) - dollars(m, *c)).sum();
    let advice: f64 = per_model(&u.advisor).iter().map(|(m, c)| dollars(m, *c)).sum();
    spared - advice
}

fn advisor_set(claude: &Path) -> Option<String> {
    let raw = fs::read(claude.join("settings.json")).ok()?;
    let v: Value = serde_json::from_slice(&raw).ok()?;
    v["advisorModel"].as_str().filter(|m| !m.is_empty()).map(str::to_string)
}

fn row(id: &str, runs: i64, used: Option<i64>, saved: Option<i64>, exact: bool) -> Value {
    json!({"id": id, "runs": runs, "used": used, "saved": saved, "exact": exact})
}

/// Only the days of the span, and how often Headroom cut something in them.
fn squeezed(headroom: &Value, since: &str) -> i64 {
    let days = headroom["days"].as_array().into_iter().flatten();
    days.filter(|d| d["name"].as_str().is_some_and(|day| day >= since)).map(|d| int(d.get("n"))).sum()
}

fn rows(all: &Ledger, saved: &Saved, squeezed: i64, rtk: Option<i64>) -> Vec<Value> {
    let sums = saved.values().fold([0; SAVERS.len()], |mut sums, day| {
        sums.iter_mut().zip(day).for_each(|(a, b)| *a += b);
        sums
    });
    let s = summarize(all);
    let (runs, used) =
        s.groups.iter().filter(|(name, _)| CLAIMED.contains(name)).fold((0, 0), |(r, u), (_, g)| (r + g[0], u + g[1]));
    let (_, recalls, recall_used) = command(&all.days, "recall");
    let (_, finds, find_used) = command(&all.days, "code");
    let ran = [
        Some((runs, Some(used), false)),
        Some((squeezed, None, true)),
        rtk.map(|n| (n, None, true)),
        Some((recalls, Some(recall_used), false)),
        Some((finds, Some(find_used), false)),
    ];
    let named = SAVERS.iter().zip(sums).zip(ran);
    named
        .filter_map(|((id, saved), ran)| ran.map(|(runs, used, exact)| row(id, runs, used, Some(saved), exact)))
        .collect()
}

/// Fresh tokens of a model: what it read for the first time and what it wrote, without what came from the cache.
fn fresh(c: &Count) -> i64 {
    c[1] + c[2] + c[4]
}

/// One entry per day with what all Claude chats used and what each saver kept away from them.
fn day_rows(saved: &Saved, chats: &Models) -> Vec<Value> {
    let days: BTreeSet<&String> = saved.keys().chain(chats.keys()).collect();
    days.into_iter()
        .map(|day| {
            let used: i64 = chats.get(day).into_iter().flat_map(BTreeMap::values).map(fresh).sum();
            json!({"date": day, "used": used, "saved": saved.get(day).copied().unwrap_or_default()})
        })
        .collect()
}

/// Dollars per million input tokens over the models of the span, each as much as it read. Models without a known price
/// are left out, and so is that a token in a chat is read again with every answer: the real saving is higher.
fn input_price(models: &Models) -> Option<f64> {
    let priced = per_model(models).into_iter().filter_map(|(m, c)| Some((price::rate(m)?.input, (c[1] + c[2]) as f64)));
    let (cost, tokens) = priced.fold((0.0, 0.0), |(cost, all), (rate, n)| (cost + rate * n, all + n));
    (tokens > 0.0).then_some(cost / tokens)
}

/// Clicks and typing that worked: a screenshot agent needs one more model turn to see what each one did.
fn looks_spared(days: &BTreeMap<String, Day>) -> i64 {
    days.values().flatten().filter(|(cmd, _)| group_of(cmd) == "clicks and typing").map(|(_, v)| v[0]).sum()
}

pub fn board(home: &Path, word: &str) -> Result<Value, Fail> {
    let word = word.to_lowercase();
    let (since, title, _) = span(&word, "")?;
    let mut all = read_days(home, "");
    let claude = claude_home();
    // Half a second each, and none needs the others.
    let (u, rtk, headroom) = std::thread::scope(|s| {
        let rtk = s.spawn(rtk);
        let headroom = s.spawn(|| room::board(home, "all"));
        (usage::load(home, &claude, &since), rtk.join().ok().flatten(), headroom.join())
    });
    let headroom = headroom.map_err(|_| Fail::new("the log of Headroom could not be read"))??;
    let mut saved = per_day(&all, &headroom, rtk.as_deref().unwrap_or_default());
    saved.retain(|day, _| *day >= since);
    all.days.retain(|day, _| *day >= since);
    let cut = rtk.map(|days| days.iter().filter(|c| c.day >= since).map(|c| c.commands).sum());
    let turn = u.turn_seconds();
    let turns = looks_spared(&all.days);
    let advice = per_model(&u.advisor);
    Ok(json!({
        "title": title,
        "rows": rows(&all, &saved, squeezed(&headroom, &since), cut),
        "savers": SAVERS,
        "days": day_rows(&saved, &u.main),
        "today": local_day(epoch() as i64),
        "price": input_price(&u.main),
        "time": turn.map(|t| json!({"turns": turns, "turn_s": t, "seconds": turns * t})),
        "advisor": {
            "on": advisor_set(&claude),
            "calls": advice.values().map(|c| c[0]).sum::<i64>(),
            "tokens": advice.values().map(fresh).sum::<i64>(),
        },
        "models": model_rows(&u.main),
        "cheaper_usd": cheaper_usd(&u),
        "bases": {"recall": RECALL_BY_HAND, "grep": GREP, "code": CODE_ANSWER},
    }))
}

#[cfg(test)]
mod tests {
    use super::super::days_of;
    use super::*;

    #[test]
    fn measured_rows_and_estimates_stay_apart() {
        let log = [
            json!({"t": "2026-12-01 10:00:00", "cmd": "open", "ok": true, "n": 4000}),
            json!({"t": "2026-12-01 10:00:01", "cmd": "click", "ok": true, "n": 40}),
            json!({"t": "2026-12-01 10:00:02", "cmd": "recall", "ok": true, "n": 400}),
            json!({"t": "2026-12-01 10:00:03", "cmd": "code", "ok": true, "n": 400}),
        ];
        let days = days_of(&log);
        let headroom = json!({"days": [{"name": "2026-11-30", "n": 9, "tokens": 5}, {"name": "2026-12-01", "n": 3, "tokens": 900}]});
        let rtk = [Cut { day: "2026-12-01".into(), commands: 5, saved: 70 }];
        let mut saved = per_day(&days, &headroom, &rtk);
        assert_eq!(saved["2026-11-30"], [0, 5, 0, 0, 0]);
        saved.retain(|day, _| day.as_str() >= "2026-12-01");
        let v = rows(&days, &saved, squeezed(&headroom, "2026-12-01"), Some(5));
        assert_eq!((v[1]["runs"].as_i64(), v[2]["runs"].as_i64()), (Some(3), Some(5)));
        assert_eq!(v[0]["saved"].as_i64(), Some(saved["2026-12-01"][0]));
        let ids: Vec<&str> = v.iter().filter_map(|r| r["id"].as_str()).collect();
        assert_eq!(ids, ["browser", "headroom", "rtk", "memory", "code"]);
        assert_eq!((v[1]["saved"].as_i64(), v[2]["saved"].as_i64()), (Some(900), Some(70)));
        assert_eq!(v[3]["saved"].as_i64(), Some(RECALL_BY_HAND - 100));
        assert_eq!(v[4]["saved"].as_i64(), Some(GREP - CODE_ANSWER));
        assert!(v[0]["exact"] == false && v[1]["exact"] == true && v[3]["exact"] == false);
        assert_eq!(looks_spared(&days.days), 1);
        assert_eq!(rows(&days, &saved, 0, None).len(), 4);
    }

    #[test]
    fn a_day_has_what_the_chats_used_and_what_was_saved() {
        let day = |model: &str, c: Count| BTreeMap::from([(model.to_string(), c)]);
        let chats = Models::from([
            ("2026-12-01".into(), day("claude-opus-5-6", [2, 10, 90, 5_000, 20, 90])),
            ("2026-12-03".into(), day("claude-sonnet-5-6", [1, 300, 0, 0, 1, 0])),
        ]);
        let saved = Saved::from([("2026-12-02".into(), [1, 2, 3, 4, 5]), ("2026-12-01".into(), [7, 0, 0, 0, 0])]);
        let rows = day_rows(&saved, &chats);
        let used: Vec<(&str, i64)> = rows.iter().map(|r| (r["date"].as_str().unwrap(), int(r.get("used")))).collect();
        assert_eq!(used, [("2026-12-01", 120), ("2026-12-02", 0), ("2026-12-03", 301)]);
        assert_eq!((&rows[1]["saved"], &rows[2]["saved"]), (&json!([1, 2, 3, 4, 5]), &json!([0, 0, 0, 0, 0])));
        assert!((input_price(&chats).unwrap() - 2.5).abs() < 1e-9);
        assert_eq!(input_price(&Models::from([("d".into(), day("claude-next", [1, 9, 0, 0, 0, 0]))])), None);
    }

    #[test]
    fn rtk_days_and_model_prices_add_up() {
        let gain = br#"{"daily":[{"date":"2026-11-30","commands":9,"saved_tokens":900},{"date":"2026-12-01","commands":2,"saved_tokens":50}]}"#;
        let days = cuts(gain).unwrap();
        assert_eq!((days[0].day.as_str(), days[0].commands, days[1].saved), ("2026-11-30", 9, 50));
        assert!(cuts(b"no json").is_none());
        let day = |model: &str, c: Count| BTreeMap::from([("d".to_string(), BTreeMap::from([(model.to_string(), c)]))]);
        let u = Usage { main: day("claude-sonnet-5-5", [1, 1_000_000, 0, 0, 0, 0]), ..Usage::default() };
        assert!((cheaper_usd(&u) - 2.0).abs() < 1e-9);
        let dearer = Usage { main: day("claude-fable-5-2", [1, 1_000_000, 0, 0, 0, 0]), ..Usage::default() };
        assert!(cheaper_usd(&dearer).abs() < 1e-9 && model_rows(&dearer.main)[0]["usd"] == 8.0);
        let unpriced = Usage { main: day("claude-next", [1, 1_000_000, 0, 0, 0, 0]), ..Usage::default() };
        assert!(cheaper_usd(&unpriced).abs() < 1e-9);
        assert!(model_rows(&unpriced.main)[0]["usd"].is_null());
    }
}
