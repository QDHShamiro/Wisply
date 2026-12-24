//! One row per thing that saves tokens or time: measured numbers apart from estimates.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};
use wisply_core::{Fail, ledger};

use super::transcript::claude_home;
use super::usage::{self, Count, Models, Usage};
use super::{CLAIMED, group_of, int, read_days, span, summarize};
use crate::daemon::agents::price;
use crate::daemon::memory::room;

/// `wisply bench stack`, "Memory, 201 notes": by hand against one recall (README).
const RECALL_BY_HAND: i64 = 7_289;
/// `wisply bench stack`, "Find code by name": grep against `wisply code` (README), the smallest measured gap.
const GREP: i64 = 149;
const CODE_ANSWER: i64 = 44;
const BIG_MODEL: &str = "opus";

/// (successful runs, all runs, tokens read) of one command.
fn command(days: &BTreeMap<String, ledger::Day>, name: &str) -> (i64, i64, i64) {
    days.values().filter_map(|d| d.get(name)).fold((0, 0, 0), |(ok, all, used), &[good, bad, n_ok, n_bad, _]| {
        (ok + good, all + good + bad, used + n_ok.div_euclid(4) + n_bad.div_euclid(4))
    })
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

/// (commands, tokens saved) since a date, as rtk counts them itself.
fn rtk_sum(json: &[u8], since: &str) -> Option<(i64, i64)> {
    let v: Value = serde_json::from_slice(json).ok()?;
    let days = v["daily"].as_array()?;
    Some(
        days.iter()
            .filter(|d| d["date"].as_str().is_some_and(|date| date >= since))
            .fold((0, 0), |(n, s), d| (n + int(d.get("commands")), s + int(d.get("saved_tokens")))),
    )
}

fn rtk(since: &str) -> Option<(i64, i64)> {
    let mut cmd = Command::new(rtk_bin()?);
    cmd.args(["gain", "--daily", "--format", "json"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    rtk_sum(&cmd.output().ok().filter(|o| o.status.success())?.stdout, since)
}

fn dollars(model: &str, [_, input, write, read, out]: Count) -> f64 {
    price::cost(model, input, write, read, out)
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
            json!({"model": model, "requests": c[0], "tokens": c[1] + c[2] + c[4], "cached": c[3], "usd": price::known(model).then(|| dollars(model, c))})
        })
        .collect()
}

/// What the Sonnet and Haiku requests would have cost on Opus, minus what they and the advisor did cost.
/// Models without a known price are left out: nothing is claimed for them.
fn cheaper_usd(u: &Usage) -> f64 {
    let main = per_model(&u.main);
    let small = main.iter().filter(|(m, _)| price::known(m) && !m.contains(BIG_MODEL));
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

fn rows(days: &BTreeMap<String, ledger::Day>, est: &[String], headroom: &Value, rtk: Option<(i64, i64)>) -> Vec<Value> {
    let s = summarize(days, est);
    let (runs, used, alt) = s
        .groups
        .iter()
        .filter(|(name, _)| CLAIMED.contains(name))
        .fold((0, 0, 0), |(r, u, a), (_, g)| (r + g[0], u + g[1], a + g[2]));
    let (recalled, recalls, recall_used) = command(days, "recall");
    let (found, finds, find_used) = command(days, "code");
    let mut out = vec![
        row("browser", runs, Some(used), Some(alt - used), false),
        row("headroom", int(headroom.get("squeezed")), None, Some(int(headroom.get("tokens"))), true),
    ];
    out.extend(rtk.map(|(n, saved)| row("rtk", n, None, Some(saved), true)));
    out.push(row("memory", recalls, Some(recall_used), Some((recalled * RECALL_BY_HAND - recall_used).max(0)), false));
    out.push(row("code", finds, Some(find_used), Some(found * (GREP - CODE_ANSWER)), false));
    out
}

/// Clicks and typing that worked: a screenshot agent needs one more model turn to see what each one did.
fn looks_spared(days: &BTreeMap<String, ledger::Day>) -> i64 {
    days.values().flatten().filter(|(cmd, _)| group_of(cmd) == "clicks and typing").map(|(_, v)| v[0]).sum()
}

pub fn board(home: &Path, word: &str) -> Result<Value, Fail> {
    let word = word.to_lowercase();
    let (since, title, _) = span(&word, "")?;
    let (days, est) = read_days(home, &since);
    let headroom = room::board(home, &word)?;
    let claude = claude_home();
    // Half a second each, and neither needs the other.
    let (u, rtk) = std::thread::scope(|s| {
        let rtk = s.spawn(|| rtk(&since));
        (usage::load(home, &claude, &since), rtk.join().ok().flatten())
    });
    let turn = u.turn_seconds();
    let turns = looks_spared(&days);
    let advice = per_model(&u.advisor);
    Ok(json!({
        "title": title,
        "rows": rows(&days, &est, &headroom, rtk),
        "time": turn.map(|t| json!({"turns": turns, "turn_s": t, "seconds": turns * t})),
        "advisor": {
            "on": advisor_set(&claude),
            "calls": advice.values().map(|c| c[0]).sum::<i64>(),
            "tokens": advice.values().map(|c| c[1] + c[2] + c[4]).sum::<i64>(),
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
        let v = rows(&days, &[], &json!({"squeezed": 3, "tokens": 900}), Some((5, 70)));
        let ids: Vec<&str> = v.iter().filter_map(|r| r["id"].as_str()).collect();
        assert_eq!(ids, ["browser", "headroom", "rtk", "memory", "code"]);
        assert_eq!((v[1]["saved"].as_i64(), v[2]["saved"].as_i64()), (Some(900), Some(70)));
        assert_eq!(v[3]["saved"].as_i64(), Some(RECALL_BY_HAND - 100));
        assert_eq!(v[4]["saved"].as_i64(), Some(GREP - CODE_ANSWER));
        assert!(v[0]["exact"] == false && v[1]["exact"] == true && v[3]["exact"] == false);
        assert_eq!(looks_spared(&days), 1);
        assert_eq!(rows(&days, &[], &json!({}), None).len(), 4);
    }

    #[test]
    fn rtk_days_and_model_prices_add_up() {
        let gain = br#"{"daily":[{"date":"2026-11-30","commands":9,"saved_tokens":900},{"date":"2026-12-01","commands":2,"saved_tokens":50}]}"#;
        assert_eq!(rtk_sum(gain, "2026-12-01"), Some((2, 50)));
        assert_eq!(rtk_sum(gain, ""), Some((11, 950)));
        assert_eq!(rtk_sum(b"no json", ""), None);
        let day = |model: &str, c: Count| BTreeMap::from([("d".to_string(), BTreeMap::from([(model.to_string(), c)]))]);
        let u = Usage { main: day("claude-sonnet-5-5", [1, 1_000_000, 0, 0, 0]), ..Usage::default() };
        assert!((cheaper_usd(&u) - 2.0).abs() < 1e-9);
        let unpriced = Usage { main: day("claude-fable-5-2", [1, 1_000_000, 0, 0, 0]), ..Usage::default() };
        assert!(cheaper_usd(&unpriced).abs() < 1e-9);
        assert!(model_rows(&unpriced.main)[0]["usd"].is_null());
    }
}
