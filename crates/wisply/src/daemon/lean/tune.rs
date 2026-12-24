use serde_json::{Value, json};

use super::model::{MARGIN, OUT, effective_window, five_minute, minus, percent, window_advice};
use super::plan::{Facts, Group, THIN};
use super::scan::{self, DAY, EFFORTS, FAMILIES, NO_EFFORT, OTHER, Req};
use super::state::Change;
use super::{names, pct};
use crate::setup::compact::short as window;

pub const EFFORT: &str = "effort";
pub const COMPACT: &str = "compact";
pub const CACHE: &str = "cache";
const CACHE_KEY: &str = "promptCacheTtl";
const CACHE_ENV: [&str; 2] = ["CLAUDE_CODE_PROMPT_CACHE_TTL", "FORCE_PROMPT_CACHING_5M"];
const FIVE: &str = "5m";
const MIN_CACHE: f64 = 1.0;
const CAPS: [(&str, &str); 1] = [("sonnet", "medium")];
const RECENT_DAYS: u64 = 7;
const MIN_REQS: usize = 100;
const MIN_RATIO: f64 = 0.5;
const SAME: f64 = 0.5;
const MODEL_SETTINGS: &str = "modelSettings";
const LEVEL: &str = "effortLevel";
const KEY: &str = "autoCompactWindow";
const ENV: &str = "env";
const HIGH: u64 = 200_000;
const HIGHER: u64 = 400_000;
const ENV_KEY: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";

fn family_reqs<'a>(f: &'a Facts, family: usize) -> impl Iterator<Item = &'a Req> {
    f.sessions.iter().flat_map(|s| &s.reqs).filter(move |r| r.family == family && r.effort != NO_EFFORT)
}

fn configured(f: &Facts, model: &str) -> Option<usize> {
    let own = f.settings.get(MODEL_SETTINGS).and_then(|m| m.get(model)).and_then(|m| m.get(LEVEL));
    let level = own.or_else(|| f.settings.get(LEVEL)).and_then(Value::as_str)?;
    Some(scan::effort(level)).filter(|e| *e != NO_EFFORT)
}

fn thinking_saving(f: &Facts, family: usize, cap: usize) -> Option<f64> {
    let at: Vec<u64> = family_reqs(f, family).filter(|r| r.effort == cap).map(|r| r.think).collect();
    let above: Vec<u64> = family_reqs(f, family).filter(|r| r.effort > cap).map(|r| r.think).collect();
    let spent: u64 = above.iter().sum();
    if at.len() < MIN_REQS || above.len() < MIN_REQS || spent == 0 {
        return None;
    }
    let mean = |v: &[u64]| v.iter().sum::<u64>() as f64 / v.len() as f64;
    let ratio = (mean(&at) / mean(&above)).clamp(MIN_RATIO, 1.0);
    let mut saved = [0.0; OTHER + 1];
    saved[family] = spent as f64 * (1.0 - ratio) * OUT;
    Some(percent(&saved, &f.total))
}

fn cap_of(family: usize) -> Option<(usize, &'static str)> {
    let (_, cap_name) = CAPS.iter().find(|(capped, _)| *capped == FAMILIES[family])?;
    Some((scan::effort(cap_name), cap_name))
}

fn held(f: &Facts, family: usize, set: Option<usize>, top: usize) -> Option<String> {
    let (cap, cap_name) = cap_of(family)?;
    let level = set.filter(|s| *s <= cap && top > cap)?;
    let saving = thinking_saving(f, family, cap)
        .map_or_else(String::new, |p| format!(", {cap_name} there would save about {} of the cost", pct(p)));
    Some(format!(
        "{} is set to {} and still runs above {cap_name}: the session picks it with /effort{saving}",
        FAMILIES[family], EFFORTS[level]
    ))
}

fn cap_change(f: &Facts, family: usize, model: &str, set: Option<usize>, top: usize) -> Option<(Change, String)> {
    let name = FAMILIES[family];
    let (cap, cap_name) = cap_of(family)?;
    if set.unwrap_or(top) <= cap {
        return None;
    }
    let saving = thinking_saving(f, family, cap)
        .map_or_else(|| "saving not measurable yet".to_string(), |p| format!("saves about {} of the cost", pct(p)));
    let change = Change {
        group: EFFORT,
        path: vec![MODEL_SETTINGS.to_string(), model.to_string(), LEVEL.to_string()],
        after: json!(cap_name),
        why: format!("{name} runs above {cap_name}"),
    };
    Some((change, format!("{name} down to {cap_name}: {saving}; a /effort in the session still wins")))
}

pub fn effort(f: &Facts) -> Group {
    let mut group = Group::new(EFFORT);
    let since = f.now.saturating_sub(RECENT_DAYS * DAY);
    for (family, name) in FAMILIES.iter().enumerate() {
        let mut counts = [0usize; NO_EFFORT];
        for r in family_reqs(f, family).filter(|r| r.t >= since) {
            counts[r.effort] += 1;
        }
        let all: usize = counts.iter().sum();
        let Some((top, hits)) = counts.iter().copied().enumerate().max_by_key(|(_, n)| *n).filter(|_| all > 0) else {
            continue;
        };
        let Some(model) = f.sessions.iter().rev().find_map(|s| s.models.get(*name)) else { continue };
        let set = configured(f, model);
        let mut line = format!(
            "{name}: {} % {} in the last 7 days, setting: {}",
            hits * 100 / all,
            EFFORTS[top],
            set.map_or("none", |e| EFFORTS[e])
        );
        if set.is_some_and(|s| s != top) {
            line.push_str(" (sessions do not follow it: /effort or another setting wins)");
        }
        group.lines.push(line);
        if let Some((change, line)) = cap_change(f, family, model, set, top).filter(|_| f.enough) {
            group.changes.push(change);
            group.lines.push(line);
        } else if let Some(line) = held(f, family, set, top).filter(|_| f.enough) {
            group.lines.push(line);
        }
    }
    if group.lines.is_empty() {
        group.lines.push("no effort seen in the last 7 days".to_string());
    } else if group.changes.is_empty() {
        group.lines.push("nothing to lower: only sonnet above medium is capped".to_string());
    }
    group
}

fn as_window(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn signed(change: f64) -> String {
    if change.abs() < SAME { "same".to_string() } else { format!("{change:+.0} %") }
}

fn window_change(f: &Facts, to: u64) -> Change {
    let (path, after) = match f.settings.get(ENV).and_then(|e| e.get(ENV_KEY)) {
        Some(Value::String(_)) => (vec![ENV, ENV_KEY], json!(to.to_string())),
        Some(_) => (vec![ENV, ENV_KEY], json!(to)),
        None => (vec![KEY], json!(to)),
    };
    Change {
        group: COMPACT,
        path: path.into_iter().map(str::to_string).collect(),
        after,
        why: "cheaper in a replay of your sessions".to_string(),
    }
}

fn own_windows(f: &Facts) -> Option<String> {
    if f.settings.get(ENV).and_then(|e| e.get(ENV_KEY)).is_some() {
        return None;
    }
    let models = f.settings.get(MODEL_SETTINGS)?.as_object()?;
    let list: Vec<&str> = models.iter().filter(|(_, v)| v.get(KEY).is_some()).map(|(name, _)| name.as_str()).collect();
    (!list.is_empty())
        .then(|| format!("modelSettings has its own window for {}, which wins for that model", names(&list)))
}

fn long_share(f: &Facts) -> String {
    let all = f.sessions.iter().flat_map(|s| &s.reqs);
    let above =
        |limit: u64| all.clone().filter(|r| r.ctx > limit).count() as f64 * 100.0 / all.clone().count().max(1) as f64;
    format!("requests above 200k context: {}, above 400k: {}", pct(above(HIGH)), pct(above(HIGHER)))
}

pub fn compact(f: &Facts) -> Group {
    replay(f).say(long_share(f))
}

fn replay(f: &Facts) -> Group {
    let env = f.settings.get(ENV).and_then(|e| e.get(ENV_KEY)).and_then(as_window);
    let set = env.or_else(|| f.settings.get(KEY).and_then(as_window));
    let seen = effective_window(f.sessions);
    let label = match (seen, set) {
        (Some(w), _) => {
            format!("window about {} (compactions start near {})", window(w as i64), window((w - MARGIN) as i64))
        }
        (None, Some(w)) => format!("window set to {}, no auto-compaction seen in 14 days", window(w as i64)),
        (None, None) => "no window set, no auto-compaction seen in 14 days".to_string(),
    };
    let mut group = Group::new(COMPACT).say(label);
    if !f.enough {
        return group.say(THIN);
    }
    let advice = window_advice(f.sessions, seen.or(set));
    if !advice.trusted {
        return group.say(format!(
            "no advice: a replay gives {} compactions, your sessions had {}",
            advice.replay, advice.real
        ));
    }
    let rows: Vec<String> =
        advice.rows.iter().map(|(w, saving)| format!("{} {}", window(*w as i64), signed(-saving))).collect();
    if !rows.is_empty() {
        group.lines.push(format!("cost in a replay of your sessions: {}", rows.join(", ")));
    }
    match advice.best {
        Some((to, saving)) => {
            group.lines.push(format!(
                "{} would save about {} of the cost (it compacts at another point, quality can differ)",
                window(to as i64),
                pct(saving)
            ));
            group.changes.push(window_change(f, to));
        }
        None => group.lines.push("the current window is already the cheapest".to_string()),
    }
    group.lines.extend(own_windows(f));
    group
}

/// A write for five minutes costs less than one for an hour, a pause in between costs the context again. Which is
/// cheaper depends on the pauses, so only the sessions themselves can tell.
pub fn cache(f: &Facts) -> Group {
    let mut group = Group::new(CACHE);
    let (w5, w1h) = f.sessions.iter().flat_map(|s| &s.reqs).fold((0, 0), |(a, b), r| (a + r.w5, b + r.w1h));
    if w5 + w1h == 0 {
        return group.say("no cache writes seen in 14 days");
    }
    if w5 > w1h {
        return group.say("writes use the 5 minute cache");
    }
    let change = percent(&minus(&five_minute(f.sessions), &f.total), &f.total);
    let word = if change >= 0.0 { "more" } else { "less" };
    group =
        group.say(format!("writes use the 1 hour cache; the 5 minute cache would cost {} {word}", pct(change.abs())));
    let env = f.settings.get(ENV);
    if f.settings.get(CACHE_KEY).and_then(Value::as_str) == Some(FIVE) {
        return group.say("promptCacheTtl is 5m by now, new sessions use it");
    }
    if let Some(key) = CACHE_ENV.iter().find(|key| env.and_then(|e| e.get(**key)).is_some()) {
        return group.say(format!("{key} in env decides"));
    }
    if f.enough && change <= -MIN_CACHE {
        group.changes.push(Change {
            group: CACHE,
            path: vec![CACHE_KEY.to_string()],
            after: json!(FIVE),
            why: format!("saves about {} of the cost with your pauses", pct(-change)),
        });
    }
    group
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::super::plan::tests::{NOW, busy, facts};
    use super::super::scan::{Compaction, Session};
    use super::*;

    fn settings(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap()
    }

    fn sonnet(high: usize, medium: usize) -> Vec<Session> {
        let mut sessions = busy("git-flow", "iris");
        for (i, s) in sessions.iter_mut().enumerate() {
            s.models.insert("sonnet".to_string(), "claude-sonnet-5-5".to_string());
            let mut add = |count: usize, effort: usize, think: u64| {
                for _ in 0..count {
                    s.reqs.push(Req {
                        t: NOW - 60,
                        ctx: 1_000,
                        read: 1_000,
                        out: think,
                        think,
                        family: 1,
                        effort,
                        ..Req::default()
                    });
                }
            };
            if i == 0 {
                add(high, 2, 400);
                add(medium, 1, 100);
            }
        }
        sessions
    }

    #[test]
    fn sonnet_above_medium_is_capped_and_never_raised() {
        let sessions = sonnet(150, 120);
        let high = settings(r#"{"modelSettings":{"claude-sonnet-5-5":{"effortLevel":"high"}}}"#);
        let group = effort(&facts(&sessions, &high));
        assert_eq!(group.changes.len(), 1);
        assert_eq!(group.changes[0].path, ["modelSettings", "claude-sonnet-5-5", "effortLevel"]);
        assert_eq!(group.changes[0].after, json!("medium"));
        assert_eq!(group.lines[0], "sonnet: 55 % high in the last 7 days, setting: high");
        assert!(group.lines[1].starts_with("sonnet down to medium: saves about "), "{}", group.lines[1]);
        let low = settings(r#"{"effortLevel":"xhigh","modelSettings":{"claude-sonnet-5-5":{"effortLevel":"low"}}}"#);
        let kept = effort(&facts(&sessions, &low));
        assert!(kept.changes.is_empty());
        assert_eq!(
            kept.lines[0],
            "sonnet: 55 % high in the last 7 days, setting: low (sessions do not follow it: /effort or another setting wins)"
        );
        let held = "sonnet is set to low and still runs above medium: the session picks it with /effort, medium there would save about ";
        assert!(kept.lines[1].starts_with(held) && kept.lines[1].ends_with(" of the cost"), "{}", kept.lines[1]);
        assert_eq!(kept.lines[2], "nothing to lower: only sonnet above medium is capped");
        let unset = settings("{}");
        assert_eq!(effort(&facts(&sessions, &unset)).changes.len(), 1);
        assert!(effort(&facts(&sonnet(10, 200), &unset)).changes.is_empty());
        let few = effort(&facts(&sonnet(30, 5), &high));
        assert!(few.lines[1].contains("saving not measurable yet"));
    }

    #[test]
    fn other_models_are_reported_and_left_alone() {
        let mut sessions = busy("git-flow", "iris");
        for s in &mut sessions {
            s.models.insert("opus".to_string(), "claude-opus-5-5".to_string());
            s.reqs.iter_mut().for_each(|r| r.effort = 3);
        }
        let map = settings(r#"{"modelSettings":{"claude-opus-5-5":{"effortLevel":"xhigh"}}}"#);
        let group = effort(&facts(&sessions, &map));
        assert!(group.changes.is_empty());
        assert_eq!(
            group.lines,
            [
                "opus: 100 % xhigh in the last 7 days, setting: xhigh",
                "nothing to lower: only sonnet above medium is capped"
            ]
        );
    }

    fn long_sessions() -> Vec<Session> {
        let mut sessions = busy("git-flow", "iris");
        for s in &mut sessions {
            let start = s.reqs[0].t;
            s.reqs = (0..150u64)
                .map(|i| Req {
                    t: start + i * 30,
                    ctx: 20_000 + i * 3_000,
                    read: 17_000 + i * 3_000,
                    w1h: 3_000,
                    family: 0,
                    effort: 5,
                    ..Req::default()
                })
                .collect();
        }
        sessions
    }

    #[test]
    fn a_cheaper_window_is_written_where_the_window_lives() {
        let sessions = long_sessions();
        let env = settings(r#"{"env":{"CLAUDE_CODE_AUTO_COMPACT_WINDOW":"600000"}}"#);
        let group = compact(&facts(&sessions, &env));
        assert_eq!(group.lines[0], "window set to 600k, no auto-compaction seen in 14 days");
        assert_eq!(group.changes.len(), 1, "{:?}", group.lines);
        assert_eq!(group.changes[0].path, ["env", "CLAUDE_CODE_AUTO_COMPACT_WINDOW"]);
        assert_eq!(group.changes[0].after, json!("300000"));
        assert_eq!(group.lines[1], "cost in a replay of your sessions: 300k -22 %, 400k -17 %");
        let plain = settings(r#"{"modelSettings":{"claude-opus-5-5":{"autoCompactWindow":900000}}}"#);
        let top = compact(&facts(&sessions, &plain));
        assert_eq!(top.lines[0], "no window set, no auto-compaction seen in 14 days");
        assert_eq!(top.changes[0].path, ["autoCompactWindow"]);
        assert_eq!(top.changes[0].after, json!(200_000));
        let [.., own, share] = top.lines.as_slice() else { panic!("{:?}", top.lines) };
        assert!(own.starts_with("modelSettings has its own window for claude-opus-5-5"), "{own}");
        assert!(share.starts_with("requests above 200k context: ") && share.contains(", above 400k: "), "{share}");
    }

    #[test]
    fn a_replay_that_does_not_match_gives_no_advice() {
        let mut sessions = long_sessions();
        for s in &mut sessions {
            s.compactions = vec![Compaction {
                auto: true,
                pre: 168_000,
                ctx: 80_000,
                read: 20_000,
                summary: 4_500,
                ..Compaction::default()
            }];
        }
        let map = settings("{}");
        let group = compact(&facts(&sessions, &map));
        assert!(group.changes.is_empty());
        assert_eq!(group.lines[0], "window about 200k (compactions start near 168k)");
        assert_eq!(group.lines[1], "no advice: a replay gives 48 compactions, your sessions had 12");
    }

    #[test]
    fn the_shorter_cache_is_offered_when_the_pauses_allow_it() {
        let mut sessions = busy("git-flow", "iris");
        let map = settings("{}");
        let group = cache(&facts(&sessions, &map));
        let line = &group.lines[0];
        assert!(line.starts_with("writes use the 1 hour cache; the 5 minute cache would cost "), "{line}");
        assert!(line.ends_with("less"), "{line}");
        assert_eq!(
            (group.changes[0].path.as_slice(), &group.changes[0].after),
            (&["promptCacheTtl".to_string()][..], &json!("5m"))
        );
        for (set, said) in [
            (r#"{"promptCacheTtl":"5m"}"#, "promptCacheTtl is 5m by now, new sessions use it"),
            (r#"{"env":{"CLAUDE_CODE_PROMPT_CACHE_TTL":"1h"}}"#, "CLAUDE_CODE_PROMPT_CACHE_TTL in env decides"),
        ] {
            let map = settings(set);
            let group = cache(&facts(&sessions, &map));
            assert!(group.changes.is_empty() && group.lines[1] == said, "{:?}", group.lines);
        }
        for s in &mut sessions {
            let start = s.reqs[0].t;
            let paused =
                |i: u64| Req { t: start + i * 1_200, ctx: 101_000, read: 100_000, w1h: 1_000, ..Req::default() };
            s.reqs.extend((1..6).map(paused));
        }
        let group = cache(&facts(&sessions, &map));
        assert!(group.changes.is_empty() && group.lines[0].ends_with("more"), "{:?}", group.lines);
        assert_eq!(cache(&facts(&[], &map)).lines, ["no cache writes seen in 14 days"]);
    }
}
