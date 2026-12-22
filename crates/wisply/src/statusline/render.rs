use serde_json::Value;

use super::config::Config;
use super::git::Sync;
use super::github::{Checks, Pr, State};
use crate::daemon::price;
use crate::progress::paint::cells;

const ESC: char = '\u{1b}';
const GREY: u8 = 245;
const DIM: u8 = 238;
const GREEN: u8 = 70;
const AMBER: u8 = 136;
const RED: u8 = 160;
const BLUE: u8 = 33;
const WARM_AT: i64 = 60;
const HOT_AT: i64 = 85;
const KILO: f64 = 1000.0;
const CENT: f64 = 0.01;
const DAY: i64 = 86_400;
const HOUR: i64 = 3600;
const MINUTE: i64 = 60;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Git {
    pub branch: String,
    pub repo: Option<String>,
    pub sync: Option<Sync>,
    pub pr: Option<Pr>,
}

pub(super) fn paint(code: u8, text: &str) -> String {
    format!("{ESC}[38;5;{code}m{text}{ESC}[0m")
}

pub(super) fn tone(pct: i64) -> u8 {
    if pct < WARM_AT {
        GREEN
    } else if pct < HOT_AT {
        AMBER
    } else {
        RED
    }
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn percent(v: &Value) -> Option<i64> {
    Some((number(v.get("used_percentage")?)?.round() as i64).clamp(0, 100))
}

fn text<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let leaf = path.iter().try_fold(v, |node, key| node.get(*key))?;
    leaf.as_str().filter(|s| !s.is_empty())
}

fn branch_part(git: &Git, cfg: &Config) -> String {
    let mut out = paint(BLUE, &git.branch);
    let Some(sync) = git.sync.filter(|_| cfg.shown("sync")) else { return out };
    if sync.dirty {
        out.push_str(&paint(AMBER, "*"));
    }
    let (up, down) = if cfg.ascii { ("+", "-") } else { ("\u{2191}", "\u{2193}") };
    if sync.ahead > 0 {
        out.push(' ');
        out.push_str(&paint(GREY, &format!("{up}{}", sync.ahead)));
    }
    if sync.behind > 0 {
        out.push(' ');
        out.push_str(&paint(GREY, &format!("{down}{}", sync.behind)));
    }
    out
}

/// An open pull request with checks says its state by the mark behind it.
fn github_part(pr: Pr, cfg: &Config) -> String {
    let word = match (pr.state, pr.checks) {
        (State::Open, Checks::None) => " open".to_string(),
        (State::Open, _) => String::new(),
        (state, _) => format!(" {}", state.word()),
    };
    let mut out = paint(GREY, &format!("#{}{word}", pr.number));
    let (mark, color) = match (pr.checks, cfg.ascii) {
        (Checks::Pass, false) => ("\u{2713}", GREEN),
        (Checks::Pass, true) => ("ok", GREEN),
        (Checks::Fail, false) => ("\u{2717}", RED),
        (Checks::Fail, true) => ("x", RED),
        (Checks::Pending, false) => ("\u{2026}", AMBER),
        (Checks::Pending, true) => ("...", AMBER),
        (Checks::None, _) => return out,
    };
    out.push(' ');
    out.push_str(&paint(color, mark));
    out
}

fn context_part(input: &Value, cfg: &Config) -> Option<String> {
    let pct = percent(input.get("context_window")?)?;
    let color = tone(pct);
    let filled = usize::try_from((pct + 5) / 10).unwrap_or(0);
    let mut out = format!("{} {}", cells(filled, color, cfg.ascii), paint(color, &format!("{pct}%")));
    if let Some(tokens) = context_tokens(input).filter(|_| cfg.shown("tokens")) {
        out.push(' ');
        out.push_str(&paint(GREY, &rounded(tokens)));
    }
    Some(out)
}

fn rounded(tokens: u64) -> String {
    if (tokens as f64) < KILO { tokens.to_string() } else { format!("{:.0}k", tokens as f64 / KILO) }
}

/// Tokens of the last request and its answer: what the next request reads again.
fn context_tokens(input: &Value) -> Option<u64> {
    let usage = input.get("context_window")?.get("current_usage")?;
    let keys = ["input_tokens", "output_tokens", "cache_creation_input_tokens", "cache_read_input_tokens"];
    Some(keys.iter().map(|k| usage.get(*k).and_then(Value::as_u64).unwrap_or(0)).sum())
}

fn money(dollars: f64) -> String {
    if dollars < CENT { "<$0.01".to_string() } else { format!("${dollars:.2}") }
}

fn gone_cold(cache: &Value, now: u64) -> bool {
    let expired = cache.get("expires_at").and_then(number).is_some_and(|at| at <= now as f64);
    let said = |key: &str, want: bool| cache.get(key).and_then(Value::as_bool) == Some(want);
    expired || (said("warm", false) && said("caching_observed", true))
}

/// The context part of the next request at API list prices; a model without a price shows nothing.
fn price_part(input: &Value, now: u64) -> Option<String> {
    let rate = price::input_rate(text(input, &["model", "id"])?)?;
    let tokens = context_tokens(input).filter(|t| *t > 0)?;
    let cache = input.get("prompt_cache").unwrap_or(&Value::Null);
    if !gone_cold(cache, now) {
        return Some(paint(GREY, &format!("{}/step", money(price::warm(tokens, rate)))));
    }
    let again = cache.get("recache_tokens_if_cold").and_then(Value::as_u64).filter(|t| *t > 0).unwrap_or(tokens);
    let hour = text(cache, &["ttl"]) == Some("1h");
    Some(paint(RED, &format!("cold {}", money(price::recache(again, rate, hour)))))
}

fn resets(limit: &Value, now: u64, weekly: bool) -> Option<String> {
    let at = number(limit.get("resets_at")?)? as i64;
    let left = at - now as i64;
    if left <= 0 {
        return None;
    }
    let span = if weekly {
        format!("{}d{}h", left / DAY, (left % DAY) / HOUR)
    } else {
        format!("{}h{}m", left / HOUR, (left % HOUR) / MINUTE)
    };
    Some(paint(GREY, &format!("resets {span}")))
}

fn limit_part(limit: &Value, now: u64, weekly: bool) -> Option<String> {
    let used = percent(limit)?;
    let mut out = paint(GREY, if weekly { "week " } else { "5h " });
    out.push_str(&paint(tone(used), &format!("{used}%")));
    if let Some(reset) = resets(limit, now, weekly) {
        out.push(' ');
        out.push_str(&reset);
    }
    Some(out)
}

struct Ctx<'a> {
    input: &'a Value,
    git: Option<&'a Git>,
    now: u64,
    cfg: &'a Config,
}

type Part = fn(&Ctx) -> Option<String>;

fn repo_part(c: &Ctx) -> Option<String> {
    Some(paint(GREY, c.git?.repo.as_deref()?))
}

fn branch_slot(c: &Ctx) -> Option<String> {
    Some(branch_part(c.git?, c.cfg))
}

fn github_slot(c: &Ctx) -> Option<String> {
    Some(github_part(c.git?.pr?, c.cfg))
}

fn short_model(id: &str) -> &str {
    [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")]
        .into_iter()
        .find(|(k, _)| id.contains(k))
        .map_or(id, |(_, n)| n)
}

const AUTO_HERE: &str = "Wisply Auto is paused in this Remote Control session: /model sonnet or /wisply:rc off";

fn model_part(c: &Ctx) -> Option<String> {
    let arrow = if c.cfg.ascii { ">" } else { "\u{2192}" };
    if let Some(auto) = c.input.get("wisply_auto") {
        if auto["direct"] == true {
            if auto["picked"] == true {
                return Some(paint(RED, AUTO_HERE));
            }
            let name = text(c.input, &["model", "display_name"]).or_else(|| text(c.input, &["model", "id"]))?;
            return Some(paint(GREY, &format!("RC{arrow}{name}")));
        }
        let shown = match text(auto, &["model"]) {
            Some(id) => format!("Auto{arrow}{}", short_model(id)),
            None => "Wisply Auto".into(),
        };
        return Some(paint(GREY, &shown));
    }
    Some(paint(GREY, text(c.input, &["model", "display_name"])?))
}

fn effort_part(c: &Ctx) -> Option<String> {
    if let Some(auto) = c.input.get("wisply_auto") {
        if auto["direct"] == true && auto["picked"] == true {
            return None;
        }
        if auto["direct"] == true {
            return Some(paint(AMBER, text(c.input, &["effort", "level"])?));
        }
        return Some(paint(AMBER, text(auto, &["model"]).and_then(|_| text(auto, &["effort"]))?));
    }
    Some(paint(AMBER, text(c.input, &["effort", "level"])?))
}

/// The model with its effort: `Opus high`. An effort without the model says what it is.
fn model_slot(c: &Ctx) -> Option<String> {
    let model = model_part(c).filter(|_| c.cfg.shown("model"));
    let effort = effort_part(c).filter(|_| c.cfg.shown("effort"));
    match (model, effort) {
        (Some(model), Some(effort)) => Some(format!("{model} {effort}")),
        (None, Some(effort)) => Some(format!("{} {effort}", paint(GREY, "effort"))),
        (model, None) => model,
    }
}

fn context_slot(c: &Ctx) -> Option<String> {
    if let Some(shown) = context_part(c.input, c.cfg).filter(|_| c.cfg.shown("context")) {
        return Some(shown);
    }
    let tokens = context_tokens(c.input).filter(|_| c.cfg.shown("tokens"))?;
    Some(paint(GREY, &format!("{} tokens", rounded(tokens))))
}

fn price_slot(c: &Ctx) -> Option<String> {
    price_part(c.input, c.now)
}

fn five_hour_part(c: &Ctx) -> Option<String> {
    limit_part(c.input.get("rate_limits")?.get("five_hour")?, c.now, false)
}

fn week_part(c: &Ctx) -> Option<String> {
    limit_part(c.input.get("rate_limits")?.get("seven_day")?, c.now, true)
}

/// The parts in their order and the segments each of them belongs to: it is drawn when one of them is on.
const PARTS: [(&[&str], Part); 8] = [
    (&["repo"], repo_part),
    (&["branch"], branch_slot),
    (&["github"], github_slot),
    (&["model", "effort"], model_slot),
    (&["context", "tokens"], context_slot),
    (&["price"], price_slot),
    (&["limit5h"], five_hour_part),
    (&["limitweek"], week_part),
];

fn gap(ascii: bool) -> String {
    format!(" {} ", paint(GREY, if ascii { "|" } else { "\u{b7}" }))
}

pub fn with_extra(line: String, extra: Option<String>, ascii: bool) -> String {
    match extra {
        Some(e) if line.is_empty() => e,
        Some(e) => format!("{line}{}{e}", gap(ascii)),
        None => line,
    }
}

pub fn with_task(line: String, task: Option<String>, clock: Option<String>, ascii: bool) -> String {
    let under: Vec<String> = task.into_iter().chain(clock).collect();
    let under = under.join(&format!(" {} ", paint(DIM, if ascii { "-" } else { "\u{b7}" })));
    match (line.is_empty(), under.is_empty()) {
        (_, true) => line,
        (true, false) => under,
        (false, false) => format!("{line}\n{under}"),
    }
}

pub fn line(input: &Value, git: Option<&Git>, now: u64, cfg: &Config) -> String {
    let ctx = Ctx { input, git, now, cfg };
    let on = |names: &[&str]| names.iter().any(|name| cfg.shown(name));
    let parts: Vec<String> = PARTS.iter().filter(|(names, _)| on(names)).filter_map(|(_, make)| make(&ctx)).collect();
    parts.join(&gap(cfg.ascii))
}

#[cfg(test)]
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for c in s.chars() {
        if c == ESC {
            skipping = true;
        } else if skipping {
            skipping = c != 'm';
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn sample() -> Value {
        json!({
            "model": {"display_name": "Opus"},
            "effort": {"level": "high"},
            "context_window": {"used_percentage": 42.4, "current_usage": {
                "input_tokens": 1000, "output_tokens": 200,
                "cache_creation_input_tokens": 3000, "cache_read_input_tokens": 30000}},
            "rate_limits": {
                "five_hour": {"used_percentage": 12.2, "resets_at": NOW + 3 * 3600 + 10 * 60},
                "seven_day": {"used_percentage": 40, "resets_at": NOW + 2 * 86_400 + 4 * 3600}}
        })
    }

    fn git() -> Git {
        Git {
            branch: "feat/x".into(),
            repo: Some("o/r".into()),
            sync: Some(Sync { dirty: true, ahead: 2, behind: 1 }),
            pr: Some(Pr { number: 41, state: State::Open, checks: Checks::Pass }),
        }
    }

    #[test]
    fn the_full_line_says_every_number_once() {
        let out = line(&sample(), Some(&git()), NOW, &Config::defaults());
        assert_eq!(
            plain(&out),
            "feat/x* \u{2191}2 \u{2193}1 \u{b7} #41 \u{2713} \u{b7} Opus high \u{b7} \u{2501}\u{2501}\u{2501}\u{2501}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500} 42% 34k \u{b7} 5h 12% resets 3h10m \u{b7} week 40% resets 2d4h"
        );
    }

    #[test]
    fn wisply_auto_shows_the_model_and_effort_it_chose() {
        let mut cfg = Config::defaults();
        for part in ["context", "tokens", "limit5h", "limitweek"] {
            cfg.set(part, false).unwrap();
        }
        let mut input = sample();
        input["wisply_auto"] = json!({"model": "claude-opus-5-5", "effort": "xhigh"});
        assert_eq!(plain(&line(&input, None, NOW, &cfg)), "Auto\u{2192}Opus xhigh");
        input["wisply_auto"] = json!({"model": "claude-haiku-5-5", "effort": null});
        assert_eq!(plain(&line(&input, None, NOW, &cfg)), "Auto\u{2192}Haiku");
        input["wisply_auto"] = json!({});
        assert_eq!(plain(&line(&input, None, NOW, &cfg)), "Wisply Auto");
        input["wisply_auto"] = json!({"direct": true, "picked": true});
        assert_eq!(plain(&line(&input, None, NOW, &cfg)), AUTO_HERE);
        input["wisply_auto"] = json!({"direct": true, "picked": false});
        assert_eq!(plain(&line(&input, None, NOW, &cfg)), "RC\u{2192}Opus high");
    }

    #[test]
    fn segments_switch_off_and_ascii_replaces_the_glyphs() {
        let mut cfg = Config::defaults();
        cfg.set("repo", true).unwrap();
        cfg.set("tokens", false).unwrap();
        cfg.set("limitweek", false).unwrap();
        cfg.set("limit5h", false).unwrap();
        cfg.set("context", false).unwrap();
        cfg.set("ascii", true).unwrap();
        let out = plain(&line(&sample(), Some(&git()), NOW, &cfg));
        assert_eq!(out, "o/r | feat/x* +2 -1 | #41 ok | Opus high");
        cfg.set("sync", false).unwrap();
        cfg.set("github", false).unwrap();
        assert_eq!(plain(&line(&sample(), Some(&git()), NOW, &cfg)), "o/r | feat/x | Opus high");
        cfg.set("model", false).unwrap();
        assert_eq!(plain(&line(&sample(), Some(&git()), NOW, &cfg)), "o/r | feat/x | effort high");
    }

    #[test]
    fn missing_data_leaves_segments_out_and_never_fails() {
        let cfg = Config::defaults();
        assert_eq!(line(&Value::Null, None, NOW, &cfg), "");
        assert_eq!(plain(&line(&json!({"model": {"display_name": "Test"}}), None, NOW, &cfg)), "Test");
        let odd = json!({"context_window": {"used_percentage": -5}, "rate_limits": {"five_hour": {"used_percentage": "250"}}});
        let out = plain(&line(&odd, None, NOW, &cfg));
        assert_eq!(out, "\u{2500}".repeat(10) + " 0% \u{b7} 5h 100%");
        let bare = Git { branch: "main".into(), ..Git::default() };
        assert_eq!(plain(&line(&Value::Null, Some(&bare), NOW, &cfg)), "main");
        let expired = json!({"rate_limits": {"five_hour": {"used_percentage": 10, "resets_at": NOW - 5}}});
        assert_eq!(plain(&line(&expired, None, NOW, &cfg)), "5h 10%");
    }

    fn priced(model: &str, cache: Value) -> String {
        let input = json!({"model": {"id": model}, "prompt_cache": cache,
            "context_window": {"current_usage": {"input_tokens": 1000, "cache_read_input_tokens": 157_000}}});
        let mut cfg = Config::defaults();
        cfg.set("tokens", false).unwrap();
        plain(&line(&input, None, NOW, &cfg))
    }

    #[test]
    fn the_price_of_the_next_step_follows_the_cache() {
        let opus = "claude-opus-5-5";
        let warm = json!({"warm": true, "caching_observed": true, "ttl": "1h", "expires_at": NOW + 60});
        assert_eq!(priced(opus, warm), "$0.08/step");
        assert_eq!(priced(opus, Value::Null), "$0.08/step");
        assert_eq!(priced(opus, json!({"ttl": "1h", "expires_at": NOW - 1})), "cold $1.58");
        let flagged = json!({"warm": false, "caching_observed": true, "ttl": "5m", "recache_tokens_if_cold": 200_000});
        assert_eq!(priced(opus, flagged), "cold $1.25");
        assert_eq!(priced(opus, json!({"warm": false, "caching_observed": false})), "$0.08/step");
        assert_eq!(priced("claude-fable-5-2", Value::Null), "");
        let small = json!({"model": {"id": opus}, "context_window": {"current_usage": {"input_tokens": 900}}});
        assert_eq!(plain(&line(&small, None, NOW, &Config::defaults())), "900 tokens \u{b7} <$0.01/step");
    }

    #[test]
    fn colors_follow_the_thresholds() {
        assert_eq!(
            (tone(0), tone(59), tone(60), tone(84), tone(85), tone(100)),
            (GREEN, GREEN, AMBER, AMBER, RED, RED)
        );
        let small = json!({"context_window": {"current_usage": {"input_tokens": 999}}});
        assert_eq!(plain(&line(&small, None, NOW, &Config::defaults())), "999 tokens");
        let round = json!({"context_window": {"current_usage": {"input_tokens": 34_000}}});
        assert_eq!(plain(&line(&round, None, NOW, &Config::defaults())), "34k tokens");
        let draft = Pr { number: 5, state: State::Draft, checks: Checks::Pending };
        assert_eq!(plain(&github_part(draft, &Config::defaults())), "#5 draft \u{2026}");
    }
}
