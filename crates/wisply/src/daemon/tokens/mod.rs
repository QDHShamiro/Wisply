mod claude;
mod import;
mod num;
mod savers;
pub(in crate::daemon) mod transcript;
mod usage;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use wisply_core::{Call, Fail, local_now};

use super::{Daemon, Out, brain, media, routines};
use num::{commas, date_of, day_no, pyround, short, weekday};
use wisply_core::ledger::{self, Ledger};

const DAYS: i64 = 30;
/// Screenshot + page text of a GitHub repository, the middle of five (docs/numbers.md).
const PAGE: i64 = 4_090;
pub(in crate::daemon) const SCREENSHOT: i64 = 2_350;
const VIDEO: i64 = 14_100;
pub(in crate::daemon) const IMAGE: &[(&str, i64)] = &[("shot", 700), ("frames", 518)];
const BAR: f64 = 24.0;
const WEEKS: usize = 12;
const DAILY_MAX: usize = 14;
const DAY_BARS: usize = 31;
const MONTHS: usize = 24;
const TOP: usize = 5;
const SAVERS_WAIT: Duration = Duration::from_secs(300);

const GROUPS: &[(&str, &[&str])] = &[
    (
        "look at pages and apps",
        &["open", "snap", "back", "forward", "reload", "tab", "search", "shot", "frames", "inbox", "unread"],
    ),
    (
        "clicks and typing",
        &[
            "click", "type", "press", "fill", "select", "check", "scroll", "hover", "drag", "dismiss", "focus",
            "upload", "launch", "wait", "expect", "reply", "dialog",
        ],
    ),
    ("sequences and routines", &["do", "run"]),
    ("page text and data", &["text", "read", "table", "fetch", "js", "net", "console", "listen", "watch", "clip"]),
    (
        "memory and code",
        &[
            "recall", "remember", "forget", "pins", "group", "todo", "bug", "list", "wiki", "memory", "code",
            "refactor", "db", "hook", "heard", "grep", "squeeze",
        ],
    ),
];
const CLAIMED: &[&str] = &["look at pages and apps", "clicks and typing", "sequences and routines"];
const SKIP: &[&str] = &[
    "selftest",
    "bench",
    "demo",
    "ext-reload",
    "done",
    "ping",
    "status",
    "log",
    "tokens",
    "suggest",
    "version",
    "help",
    "access-prompt",
    "stop",
    "autoload",
];
const OTHER: &str = "other";
const SCRIPT: &str = "codemode";

fn group_of(cmd: &str) -> &'static str {
    GROUPS.iter().find(|(_, cmds)| cmds.contains(&cmd)).map_or(OTHER, |(name, _)| name)
}

fn without(cmd: &str) -> Option<i64> {
    match cmd {
        "open" => Some(PAGE),
        "frames" => Some(VIDEO),
        _ => CLAIMED.contains(&group_of(cmd)).then_some(SCREENSHOT),
    }
}

fn int(v: Option<&Value>) -> i64 {
    v.and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0)
}

/// Every logged day: the ledger (days whose log rows were rotated away) plus both log files.
fn read_days(home: &Path, since: &str) -> Ledger {
    ledger::fold_pending(home);
    let mut all = ledger::load(home);
    for name in ["log.old.jsonl", "log.jsonl"] {
        if let Ok(raw) = fs::read(home.join(name)) {
            ledger::fold_text(&mut all, &String::from_utf8_lossy(&raw));
        }
    }
    all.days.retain(|d, _| d.as_str() >= since);
    all
}

#[cfg(test)]
fn days_of(rows: &[Value]) -> Ledger {
    let mut all = Ledger::default();
    for r in rows {
        ledger::add_row(&mut all.days, r);
    }
    all
}

#[derive(Default)]
struct Sum {
    groups: Vec<(&'static str, [i64; 3])>,
    cmds: BTreeMap<String, [i64; 3]>,
    days: BTreeMap<String, [i64; 2]>,
    trim: i64,
    trim_from: Option<String>,
    /// What scripts read and kept to themselves.
    kept: i64,
    /// Runs that were steps of a script.
    steps: i64,
    runs: i64,
    first: Option<String>,
    est: Vec<String>,
    /// The days whose numbers are only about right.
    about: Vec<String>,
}

fn summarize(all: &Ledger) -> Sum {
    let mut s =
        Sum { groups: GROUPS.iter().map(|(n, _)| *n).chain([OTHER]).map(|n| (n, [0; 3])).collect(), ..Sum::default() };
    for (day, cmds) in &all.days {
        for (cmd, &[ok, fail, n_ok, n_fail, cut, steps]) in cmds {
            if SKIP.contains(&cmd.as_str()) || ok + fail == 0 {
                continue;
            }
            let image = IMAGE.iter().find(|(c, _)| c == cmd).map_or(0, |(_, n)| *n);
            let used_ok = n_ok.div_euclid(4) + image * (ok - steps);
            let used_fail = n_fail.div_euclid(4);
            let used = used_ok + used_fail;
            let alt = without(cmd).map_or(used_ok, |b| (b * ok).max(used_ok)) + used_fail;
            let group = group_of(cmd);
            if let Some((_, g)) = s.groups.iter_mut().find(|(n, _)| *n == group) {
                *g = [g[0] + ok + fail, g[1] + used, g[2] + alt];
            }
            let c = s.cmds.entry(cmd.clone()).or_default();
            *c = [c[0] + ok + fail, c[1] + used, c[2] + alt];
            let d = s.days.entry(day.clone()).or_default();
            *d = [d[0] + used, d[1] + alt - used];
            s.runs += ok + fail;
            s.steps += steps;
            s.first.get_or_insert_with(|| day.clone());
            if cmd == SCRIPT {
                s.kept += cut.div_euclid(4);
            } else if cut > 0 {
                s.trim += cut.div_euclid(4);
                s.trim_from.get_or_insert_with(|| day.clone());
            }
        }
    }
    s.est = all.est.iter().filter(|d| s.days.contains_key(*d)).cloned().collect();
    s.about = s.days.keys().filter(|d| all.about(d)).cloned().collect();
    s
}

fn ranked(s: &Sum) -> Vec<(i64, &String)> {
    let mut best: Vec<(i64, &String)> =
        s.cmds.iter().filter(|(_, v)| v[2] > v[1]).map(|(c, v)| (v[2] - v[1], c)).collect();
    best.sort_by(|a, b| b.cmp(a));
    best
}

/// Honest note when the asked span starts before the first logged day.
fn gap(s: &Sum, since: &str) -> Option<String> {
    let first = s.first.as_deref()?;
    let mut parts = Vec::new();
    if !since.is_empty() && first > since {
        parts.push(format!("data starts {first}, nothing was logged before"));
    }
    if let (Some(a), Some(b)) = (s.est.first(), s.est.last()) {
        parts.push(format!("{a} to {b} rebuilt from Claude chats (estimate)"));
    }
    if let Some(last) = s.about.iter().rfind(|d| !s.est.contains(d)) {
        parts.push(format!("about right up to {last}: until then the log did not say what only a script read"));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Day,
    Week,
    Month,
}

impl By {
    fn word(self) -> &'static str {
        match self {
            By::Day => "day",
            By::Week => "week",
            By::Month => "month",
        }
    }
}

fn buckets(days: &BTreeMap<String, [i64; 2]>, by: By) -> Vec<(i64, i64, i64)> {
    let mut out: BTreeMap<i64, [i64; 2]> = BTreeMap::new();
    for (day, [used, saved]) in days {
        let Some(d) = day_no(day) else { continue };
        let key = match by {
            By::Day => d,
            By::Week => d - weekday(d),
            By::Month => day.get(..7).and_then(|m| day_no(&format!("{m}-01"))).unwrap_or(d),
        };
        let b = out.entry(key).or_default();
        *b = [b[0] + used, b[1] + saved];
    }
    let keep = match by {
        By::Day => DAY_BARS,
        By::Week => WEEKS,
        By::Month => MONTHS,
    };
    let skip = out.len().saturating_sub(keep);
    out.into_iter().skip(skip).map(|(k, [u, v])| (k, u, v)).collect()
}

fn extras(home: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    let all = routines::load_all(home);
    let field = |r: &Value, k: &str| int(r["stats"].get(k));
    let (runs, saved): (i64, i64) = all.iter().fold((0, 0), |(a, b), r| (a + field(r, "runs"), b + field(r, "saved")));
    if runs > 0 {
        lines.push(format!(
            "routines: {runs} runs, ~{} tokens saved against doing their steps by hand (all time)",
            short(saved as f64)
        ));
    }
    let st = brain::stats(home);
    let pruned = int(st.get("pruned"));
    if pruned > 0 {
        lines.push(format!(
            "brain filter: hid ~{} tokens of controls you never use, on {pruned} snaps (all time)",
            short(int(st.get("chars")).div_euclid(4) as f64)
        ));
    }
    lines.extend(crate::scout::stats(home));
    lines
}

fn row(name: &str, runs: &str, used: &str, alt: &str, saved: &str) -> String {
    format!("{name:<24} {runs:>6} {used:>8} {alt:>17} {saved:>8}")
}

fn report(home: &Path, s: &Sum, title: &str, by: By, since: &str, cmds: bool) -> String {
    if s.runs == 0 {
        return format!("{title}: no Wisply commands logged");
    }
    let mut out = vec![format!("{title}: {} commands", commas(s.runs))];
    out.extend(gap(s, since).map(|g| format!("note: {g}")));
    out.extend([String::new(), row("", "runs", "used", "without Wisply", "saved")]);
    let mut total = [0i64; 3];
    for (name, [runs, used, alt]) in &s.groups {
        if *runs == 0 {
            continue;
        }
        total = [total[0] + runs, total[1] + used, total[2] + alt];
        let claim = CLAIMED.contains(name) && alt > used;
        let pick = |v: String| if claim { v } else { "-".into() };
        let pct = if claim { format!("  {}%", (100 * (alt - used)).div_euclid(*alt)) } else { String::new() };
        out.push(
            row(
                name,
                &commas(*runs),
                &short(*used as f64),
                &pick(short(*alt as f64)),
                &pick(short((alt - used) as f64)),
            ) + &pct,
        );
    }
    let saved = total[2] - total[1];
    out.push(
        row("total", &commas(total[0]), &short(total[1] as f64), &short(total[2] as f64), &short(saved as f64))
            + &format!("  {}%", (100 * saved).div_euclid(total[2].max(1))),
    );
    let rows = buckets(&s.days, by);
    let top = rows.iter().map(|r| r.2).chain([1]).max().unwrap_or(1);
    out.push(String::new());
    out.push(format!("{:<10} {:>8} {:>8}", by.word(), "used", "saved"));
    for (k, u, v) in rows {
        let bars = pyround(BAR * v as f64 / top as f64).max(i64::from(v != 0));
        let bar = "█".repeat(usize::try_from(bars).unwrap_or(0));
        let date = date_of(k);
        let label = if by == By::Month { &date[..7] } else { &date[5..] };
        out.push(format!("{label:<10} {:>8} {:>8}  {bar}", short(u as f64), short(v as f64)));
    }
    let best = ranked(s);
    if cmds {
        out.push(String::new());
        out.push(row("command", "runs", "used", "without Wisply", "saved"));
        let mut all: Vec<(&String, &[i64; 3])> = s.cmds.iter().collect();
        all.sort_by_key(|(c, v)| (-(v[2] - v[1]), -v[1], (*c).clone()));
        for (c, [runs, used, alt]) in all {
            let claim = alt > used;
            let pick = |v: i64| if claim { short(v as f64) } else { "-".into() };
            out.push(row(c, &commas(*runs), &short(*used as f64), &pick(*alt), &pick(alt - used)));
        }
    } else if !best.is_empty() {
        let shown: Vec<String> = best.iter().take(TOP).map(|(v, c)| format!("{c} {}", short(*v as f64))).collect();
        out.push(String::new());
        out.push(format!("most saved: {} (every command: wisply tokens --cmds)", shown.join(", ")));
    }
    out.extend(extras(home));
    if s.kept > 0 {
        out.push(format!(
            "scripts: {} steps ran inside code mode, ~{} tokens they read never reached your agent",
            commas(s.steps),
            short(s.kept as f64)
        ));
    }
    if s.trim > 0 {
        out.push(format!(
            "exact: Wisply cut ~{} tokens from its own answers since {} (long answers to a file, app deltas, brain filter, code outlines, squeeze, grep)",
            short(s.trim as f64),
            s.trim_from.as_deref().and_then(|d| d.get(5..)).unwrap_or("")
        ));
    }
    out.push(String::new());
    out.push(
        "used = what your agent read from Wisply (characters / 4, images as measured), not what its scripts read."
            .into(),
    );
    out.push(format!(
        "without Wisply = the same steps by a screenshot agent, measured (README, The numbers): ~{} tokens",
        commas(PAGE)
    ));
    out.push(format!(
        "to open a page (screenshot + page text), ~{} per other look or action (one screenshot), ~{} per",
        commas(SCREENSHOT),
        commas(VIDEO)
    ));
    out.push("video. Page text, memory and code count only as used, nothing is claimed for them.".into());
    out.join("\n")
}

const HINT: &str = "wisply tokens | wisply tokens 7 | wisply tokens today | wisply tokens all [day|week|month] [--cmds] | wisply tokens import | wisply tokens claude";

/// The days asked for, grouped as asked: without a grouping, short spans go by day and long ones by week.
fn span(word: &str, group: &str) -> Result<(String, String, By), Fail> {
    let (since, title, auto) = range(word)?;
    let by = match group {
        "" => auto,
        "day" => By::Day,
        "week" => By::Week,
        "month" => By::Month,
        _ => return Err(Fail::hint("grouped how?", HINT)),
    };
    Ok((since, title, by))
}

fn range(word: &str) -> Result<(String, String, By), Fail> {
    let today_s = local_now()[..10].to_string();
    let today = day_no(&today_s).unwrap_or(0);
    match word {
        "all" => Ok((String::new(), "Wisply tokens, since the start".to_string(), By::Week)),
        "today" => Ok((today_s, "Wisply tokens, today".to_string(), By::Day)),
        w if w.bytes().all(|b| b.is_ascii_digit()) && w.parse::<i64>().is_ok_and(|n| n > 0) => {
            let n: i64 = w.parse().unwrap_or(1);
            let first = date_of(today - n + 1);
            let title = format!("Wisply tokens, last {w} days ({} to {})", &first[5..], &date_of(today)[5..]);
            Ok((first, title, if n <= DAILY_MAX as i64 { By::Day } else { By::Week }))
        }
        _ => Err(Fail::hint("which days?", HINT)),
    }
}

fn data(home: &Path, s: &Sum, title: &str, by: By, since: &str) -> Value {
    let groups: Vec<Value> = s
        .groups
        .iter()
        .filter(|(_, [runs, ..])| *runs > 0)
        .map(|(name, [runs, used, alt])| {
            let claim = CLAIMED.contains(name) && alt > used;
            json!({"name": name, "runs": runs, "used": used, "without": claim.then_some(*alt), "saved": claim.then_some(alt - used)})
        })
        .collect();
    let (used, without) = s.groups.iter().fold((0, 0), |(u, a), (_, g)| (u + g[1], a + g[2]));
    let series: Vec<Value> =
        buckets(&s.days, by).into_iter().map(|(k, u, v)| json!({"date": date_of(k), "used": u, "saved": v})).collect();
    let best = s.days.iter().max_by_key(|(_, [_, saved])| *saved).filter(|(_, [_, saved])| *saved > 0);
    let top: Vec<Value> = ranked(s).iter().take(TOP).map(|(v, c)| json!({"cmd": c, "saved": v})).collect();
    let mut cmds: Vec<(&String, &[i64; 3])> = s.cmds.iter().collect();
    cmds.sort_by_key(|(c, v)| (-(v[2] - v[1]), -v[1], (*c).clone()));
    let cmds: Vec<Value> = cmds
        .into_iter()
        .map(|(c, [runs, used, alt])| {
            let claim = alt > used;
            json!({"cmd": c, "runs": runs, "used": used, "without": claim.then_some(*alt), "saved": claim.then_some(alt - used)})
        })
        .collect();
    let all = routines::load_all(home);
    let field = |r: &Value, k: &str| int(r["stats"].get(k));
    let (runs, saved): (i64, i64) = all.iter().fold((0, 0), |(a, b), r| (a + field(r, "runs"), b + field(r, "saved")));
    let st = brain::stats(home);
    let pruned = int(st.get("pruned"));
    json!({
        "title": title,
        "by": by.word(),
        "runs": s.runs,
        "used": used,
        "without": without,
        "saved": without - used,
        "groups": groups,
        "series": series,
        "top": top,
        "cmds": cmds,
        "first": s.first,
        "gap": gap(s, since),
        "about": s.about.last(),
        "best": best.map(|(day, [_, saved])| json!({"date": day, "saved": saved, "about": s.about.contains(day)})),
        "scripts": (s.steps > 0).then(|| json!({"steps": s.steps, "kept": s.kept})),
        "routines": (runs > 0).then(|| json!({"runs": runs, "saved": saved})),
        "brain": (pruned > 0).then(|| json!({"snaps": pruned, "saved": int(st.get("chars")).div_euclid(4)})),
        "trimmed": (s.trim > 0).then(|| json!({"tokens": s.trim, "since": s.trim_from})),
        "page": PAGE,
        "screenshot": SCREENSHOT,
        "video": VIDEO,
    })
}

pub fn board(d: &Daemon, word: &str, group: &str) -> Result<Value, Fail> {
    let (since, title, by) = span(&word.to_lowercase(), &group.to_lowercase())?;
    Ok(data(&d.home, &summarize(&read_days(&d.home, &since)), &title, by, &since))
}

/// What each saver brought, beside the queue: it reads the chats of the span, and the first time that takes long.
pub fn savers_board(d: &Daemon, c: &Call) -> Out {
    let (home, word) = (d.home.clone(), c.pos.get(1).cloned().unwrap_or_else(|| "7".into()));
    let work = move || savers::board(&home, &word).map(|v| v.to_string());
    Out::Wait(media::background("counting the chats", SAVERS_WAIT, "ask for fewer days", work, |_, _, text| Ok(text)))
}

pub fn run(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let cmds = c.on("cmds");
    let word = c.pos.first().map(|w| w.to_lowercase()).filter(|w| !w.is_empty()).unwrap_or_else(|| DAYS.to_string());
    if word == "claude" {
        return claude::run(&d.home, &c.pos[1..]);
    }
    if word == "limits" {
        return crate::statusline::limits::line(&d.home, super::memory::smart::epoch()).ok_or_else(|| {
            Fail::hint("Claude Code has not told the plan limits yet", "wisply statusline on, then ask again")
        });
    }
    if word == "import" {
        return Ok(import::run(&d.home));
    }
    let group = c.pos.get(1).map(|w| w.to_lowercase()).unwrap_or_default();
    let (since, title, by) = span(&word, &group)?;
    Ok(report(&d.home, &summarize(&read_days(&d.home, &since)), &title, by, &since, cmds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wisply_tokens_are_summed_like_2x() {
        let rows = [
            json!({"t": "2026-10-28 10:00:00", "cmd": "open", "ok": true, "n": 4000}),
            json!({"t": "2026-10-28 10:00:01", "cmd": "click", "ok": true, "n": 40, "c": 400}),
            json!({"t": "2026-10-29 10:00:00", "cmd": "shot", "ok": true, "n": 8}),
            json!({"t": "2026-10-29 10:00:00", "cmd": "click", "ok": false, "n": 80}),
            json!({"t": "2026-10-29 10:00:00", "cmd": "recall", "ok": true, "n": 400}),
            json!({"t": "2026-10-29 10:00:00", "cmd": "status", "ok": true, "n": 400}),
            json!({"t": "2026-10-30 10:00:00", "cmd": "snap", "ok": true, "n": 40, "x": 1}),
        ];
        let s = summarize(&days_of(&rows));
        assert_eq!(s.runs, 5);
        assert_eq!(s.groups[0], ("look at pages and apps", [2, 1000 + 702, PAGE + SCREENSHOT]));
        assert_eq!(s.groups[1], ("clicks and typing", [2, 10 + 20, SCREENSHOT + 20]));
        assert_eq!(s.groups[4], ("memory and code", [1, 100, 100]));
        assert_eq!((s.trim, s.trim_from.as_deref()), (100, Some("2026-10-28")));
        assert_eq!(s.days["2026-10-28"], [1010, PAGE - 1000 + SCREENSHOT - 10]);
        let weeks = buckets(&s.days, By::Week);
        assert_eq!(weeks.len(), 1);
        assert_eq!(date_of(weeks[0].0), "2026-10-26");
    }

    #[test]
    fn the_window_gets_the_same_numbers_as_json() {
        let rows = [
            json!({"t": "2026-10-28 10:00:00", "cmd": "open", "ok": true, "n": 4000}),
            json!({"t": "2026-10-29 10:00:00", "cmd": "recall", "ok": true, "n": 400}),
        ];
        let home = std::env::temp_dir().join(format!("wisply-tokens-{}", std::process::id()));
        let v = data(&home, &summarize(&days_of(&rows)), "t", By::Day, "");
        assert_eq!(
            (v["runs"].as_i64(), v["used"].as_i64(), v["saved"].as_i64()),
            (Some(2), Some(1100), Some(PAGE - 1000))
        );
        assert_eq!(v["groups"][0]["saved"].as_i64(), Some(PAGE - 1000));
        assert!(v["groups"][1]["saved"].is_null() && v["groups"][1]["used"].as_i64() == Some(100));
        assert_eq!(v["series"].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn days_group_by_the_chosen_step() {
        let first = day_no("2026-10-20").unwrap();
        let days: BTreeMap<String, [i64; 2]> = (0..30).map(|i| (date_of(first + i), [1, 2])).collect();
        assert_eq!(buckets(&days, By::Day).len(), 30);
        assert_eq!(buckets(&days, By::Week).len(), 5);
        let months: Vec<(String, i64, i64)> =
            buckets(&days, By::Month).into_iter().map(|(k, u, v)| (date_of(k), u, v)).collect();
        assert_eq!(months, [("2026-10-01".to_string(), 12, 24), ("2026-11-01".to_string(), 18, 36)]);
        assert_eq!(span("30", "").unwrap().2, By::Week);
        assert_eq!(span("30", "day").unwrap().2, By::Day);
        assert!(span("30", "year").is_err());
    }

    #[test]
    fn what_only_a_script_read_is_not_used() {
        let rows = [
            json!({"t": "2026-12-28 10:00:00", "cmd": "open", "ok": true, "n": 4000, "in": 1}),
            json!({"t": "2026-12-28 10:00:01", "cmd": "shot", "ok": true, "n": 8, "in": 1}),
            json!({"t": "2026-12-28 10:00:02", "cmd": "js", "ok": true, "n": 40_000, "in": 1}),
            json!({"t": "2026-12-28 10:00:03", "cmd": "codemode", "ok": true, "n": 400, "c": 44_000, "in": 0}),
        ];
        let s = summarize(&days_of(&rows));
        assert_eq!(s.groups[0], ("look at pages and apps", [2, 0, PAGE + SCREENSHOT]));
        assert_eq!(s.groups[3], ("page text and data", [1, 0, 0]), "nothing is claimed for text only a script read");
        assert_eq!(s.groups[5], (OTHER, [1, 100, 100]));
        assert_eq!((s.runs, s.steps, s.kept, s.trim), (4, 3, 11_000, 0));
    }

    #[test]
    fn window_calls_are_not_model_tokens() {
        let rows = [
            json!({"t": "2026-10-31 01:05:02", "cmd": "board", "ok": true, "n": 42240, "sid": wisply_proto::WINDOW_SID}),
            json!({"t": "2026-10-31 01:05:03", "cmd": "todo", "ok": true, "n": 400, "sid": wisply_proto::WINDOW_SID}),
            json!({"t": "2026-10-31 01:05:04", "cmd": "todo", "ok": true, "n": 400, "sid": "a-session"}),
            json!({"t": "2026-10-31 01:05:05", "cmd": "board", "ok": true, "n": 20_375_279, "sid": "a-session"}),
        ];
        let s = summarize(&days_of(&rows));
        assert_eq!(s.runs, 1);
        assert_eq!(s.groups[4], ("memory and code", [1, 100, 100]));
        assert_eq!(s.groups[5], (OTHER, [0, 0, 0]));
    }
}
