use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use super::model::{Units, load_units, percent, weighted_median};
use super::scan::{DAY, Listed, Session};
use super::state::Change;
use super::{names, pct, short};

pub const SKILLS: &str = "skills";
pub const CONNECTORS: &str = "connectors";
pub const THIN: &str = "not enough history yet for idle checks (10 sessions over 5 days)";
const NAME_ONLY: &str = "name-only";
const ON: &str = "on";
const OVERRIDES: &str = "skillOverrides";
const WEB_OFF: &str = "disableClaudeAiConnectors";
const WEB_PREFIX: &str = "claude_ai_";
const PLUGINS: &str = "enabledPlugins";
const MIN_SESSIONS: usize = 10;
const MIN_SPAN_DAYS: u64 = 5;
const RECENT_REQUESTS: usize = 1_000;
const BARE: u64 = 3;
const BUDGET: &str = "skillListingBudgetFraction";
/// Claude Code gives the list a hundredth of the model's window, three characters a token: 6,000 with 200k, so a longer
/// list belongs to a window of a million. When it is full, the skills used least keep only their name.
const SMALL_LIST: u64 = 6_000;
/// A thousandth of a window of a million tokens, in characters.
const STEP: u64 = 3_000;
const LEAST_STEPS: u64 = 3;

pub struct Facts<'a> {
    pub sessions: &'a [Session],
    pub settings: &'a Map<String, Value>,
    pub now: u64,
    pub total: Units,
    pub enough: bool,
    pub spare_memory: bool,
}

pub struct Group {
    pub name: &'static str,
    pub lines: Vec<String>,
    pub changes: Vec<Change>,
}

impl Group {
    pub fn new(name: &'static str) -> Self {
        Group { name, lines: Vec::new(), changes: Vec::new() }
    }

    pub fn say(mut self, line: impl Into<String>) -> Self {
        self.lines.push(line.into());
        self
    }
}

pub fn tokens(chars: u64) -> u64 {
    chars.div_ceil(4)
}

pub fn enough<'a>(sessions: impl IntoIterator<Item = &'a Session>, now: u64) -> bool {
    let starts: Vec<u64> = sessions.into_iter().map(|s| s.reqs.first().map_or(0, |r| r.t)).collect();
    let first = starts.iter().filter(|t| **t > 0).min();
    starts.len() >= MIN_SESSIONS && first.is_some_and(|t| now.saturating_sub(*t) >= MIN_SPAN_DAYS * DAY)
}

pub fn share(f: &Facts, load_tokens: u64) -> String {
    pct(percent(&load_units(f.sessions, load_tokens as f64), &f.total))
}

fn tail(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn uses(name: &str, sessions: &[Session]) -> u64 {
    let hit = |key: &str| key == name || tail(key) == name || key == tail(name);
    sessions.iter().flat_map(|s| &s.skills_used).filter(|(key, _)| hit(key)).map(|(_, n)| *n).sum()
}

/// The newest chats show today's set-up. Scripts (`claude -p`) often run with another one, so they
/// only count when there is nothing else.
pub fn recent(sessions: &[Session]) -> Vec<&Session> {
    let scripts_only = sessions.iter().all(|s| s.headless);
    let mut held = 0;
    let newest = sessions.iter().rev().filter(|s| scripts_only || !s.headless);
    let mut found: Vec<&Session> = newest
        .take_while(|s| {
            let room = held < RECENT_REQUESTS;
            held += s.reqs.len();
            room
        })
        .collect();
    found.reverse();
    found
}

pub fn usual_listing(sessions: &[Session]) -> &[Listed] {
    let recent = recent(sessions);
    let weight = |len: usize| recent.iter().filter(|s| s.listing.len() == len).map(|s| s.reqs.len()).sum::<usize>();
    let usual = recent.iter().filter(|s| !s.listing.is_empty()).max_by_key(|s| weight(s.listing.len()));
    usual.map_or(&[], |s| s.listing.as_slice())
}

/// The skills that have been in the list for long enough to call them idle. A new one gets its time first.
fn known<'a>(f: &Facts<'a>) -> BTreeSet<&'a str> {
    let mut with: BTreeMap<&str, Vec<&Session>> = BTreeMap::new();
    for s in f.sessions {
        s.listing.iter().for_each(|l| with.entry(&l.name).or_default().push(s));
    }
    with.into_iter().filter(|(_, sessions)| enough(sessions.iter().copied(), f.now)).map(|(name, _)| name).collect()
}

struct Idle<'a> {
    own: Vec<(&'a str, u64)>,
    plugins: BTreeMap<&'a str, (usize, usize, u64)>,
}

fn idle<'a>(f: &Facts, listing: &'a [Listed]) -> Idle<'a> {
    let overrides = f.settings.get(OVERRIDES).and_then(Value::as_object);
    let set = |name: &str| overrides.and_then(|o| o.get(name)).and_then(Value::as_str).is_some_and(|m| m != ON);
    let known = known(f);
    let mut found = Idle { own: Vec::new(), plugins: BTreeMap::new() };
    for l in listing {
        let saved = l.chars.saturating_sub(l.name.chars().count() as u64 + BARE);
        let unused = l.described && known.contains(l.name.as_str()) && uses(&l.name, f.sessions) == 0;
        match l.name.split_once(':') {
            Some((plugin, _)) => {
                let slot = found.plugins.entry(plugin).or_default();
                slot.0 += 1;
                if unused {
                    slot.1 += 1;
                    slot.2 += saved;
                }
            }
            None if unused && !set(&l.name) => found.own.push((&l.name, saved)),
            None => {}
        }
    }
    found.own.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    found
}

/// `remotion` -> `remotion@its-marketplace`, the name the plugin commands want.
fn full_name(f: &Facts, plugin: &str) -> String {
    let enabled = f.settings.get(PLUGINS).and_then(Value::as_object);
    let key = enabled.and_then(|all| all.keys().find(|key| key.split('@').next() == Some(plugin)));
    key.map_or(plugin, String::as_str).to_string()
}

/// The descriptions of plugin skills cannot be switched off one by one, but a smaller budget for the whole list drops
/// those of the skills used least. `chars` is the list without the idle skills of the user, `idle` what plugins waste.
fn budget(f: &Facts, chars: u64, idle: u64) -> Option<(Change, String)> {
    if chars <= SMALL_LIST || f.settings.contains_key(BUDGET) {
        return None;
    }
    let steps = chars.saturating_sub(idle).div_ceil(STEP).max(LEAST_STEPS);
    let saved = chars.saturating_sub(steps * STEP);
    if saved < STEP {
        return None;
    }
    let (fraction, saved) = (steps as f64 / 1_000.0, tokens(saved));
    let line = format!(
        "{BUDGET} {fraction} (default 0.01) leaves those skills their name, saves about {} tokens per session ({} of the cost)",
        short(saved),
        share(f, saved)
    );
    let why = "the skills used least keep only their name in the list".to_string();
    Some((Change { group: SKILLS, path: vec![BUDGET.to_string()], after: json!(fraction), why }, line))
}

pub fn skills(f: &Facts) -> Group {
    let group = Group::new(SKILLS);
    let listing = usual_listing(f.sessions);
    if listing.is_empty() {
        return group.say("no skill list seen in the last 14 days");
    }
    let chars: u64 = listing.iter().map(|l| l.chars).sum();
    let mut group =
        group.say(format!("{} listed, about {} tokens in every session", listing.len(), short(tokens(chars))));
    if !f.enough {
        return group.say(THIN);
    }
    let Idle { own, plugins } = idle(f, listing);
    if own.is_empty() {
        group.lines.push("no idle skill of your own still carries a description".to_string());
    } else {
        let saved = tokens(own.iter().map(|(_, c)| c).sum());
        let list: Vec<&str> = own.iter().map(|(n, _)| *n).collect();
        group.lines.push(format!("{} idle for 14 days with a description: {}", own.len(), names(&list)));
        group.lines.push(format!(
            "name only for them saves about {} tokens per session ({} of the cost)",
            short(saved),
            share(f, saved)
        ));
    }
    let kept = chars.saturating_sub(own.iter().map(|(_, c)| c).sum());
    let smaller = budget(f, kept, plugins.values().map(|slot| slot.2).sum());
    for (plugin, (count, unused, chars)) in plugins.iter().filter(|(_, slot)| slot.1 > 0) {
        let way = if unused == count {
            format!("all of it off: claude plugin disable {}", full_name(f, plugin))
        } else {
            "one by one they are locked, the whole plugin can go: /plugin".to_string()
        };
        let saved = short(tokens(*chars));
        group.lines.push(format!("plugin {plugin}: {unused} of {count} skills idle, about {saved} tokens ({way})"));
    }
    group.changes = own
        .iter()
        .map(|(name, _)| Change {
            group: SKILLS,
            path: vec![OVERRIDES.to_string(), (*name).to_string()],
            after: json!(NAME_ONLY),
            why: "idle for 14 days, stays callable".to_string(),
        })
        .collect();
    if let Some((change, line)) = smaller {
        group.changes.push(change);
        group.lines.push(line);
    }
    group
}

pub fn connectors(f: &Facts) -> Group {
    let group = Group::new(CONNECTORS);
    let recent = recent(f.sessions);
    let known: BTreeSet<&String> = recent.iter().flat_map(|s| s.server_chars.keys()).collect();
    let present: Vec<(&str, u64)> = known
        .into_iter()
        .filter_map(|name| {
            let size = |s: &Session| (s.server_chars.get(name).copied().unwrap_or(0), s.reqs.len());
            weighted_median(recent.iter().copied().map(size).collect()).filter(|m| *m > 0).map(|m| (name.as_str(), m))
        })
        .collect();
    if present.is_empty() {
        return group.say("no MCP server in your recent sessions");
    }
    let chars: u64 = present.iter().map(|(_, c)| c).sum();
    let mut group =
        group.say(format!("{} servers loaded, about {} tokens in every session", present.len(), short(tokens(chars))));
    if !f.enough {
        return group.say(THIN);
    }
    let used = |name: &str| f.sessions.iter().any(|s| s.servers_used.contains_key(name));
    let known = |name: &str| enough(f.sessions.iter().filter(|s| s.server_chars.contains_key(name)), f.now);
    let idle = |name: &str| known(name) && !used(name);
    let web: Vec<&(&str, u64)> = present.iter().filter(|(n, _)| n.starts_with(WEB_PREFIX)).collect();
    let web_idle = !web.is_empty() && web.iter().all(|(n, _)| idle(n));
    let off = f.settings.get(WEB_OFF).and_then(Value::as_bool) == Some(true);
    if web_idle && !off {
        let saved = tokens(web.iter().map(|(_, c)| c).sum());
        let list: Vec<&str> = web.iter().map(|(n, _)| *n).collect();
        group.lines.push(format!(
            "claude.ai connectors idle for 14 days ({}): off saves about {} tokens per session ({} of the cost)",
            names(&list),
            short(saved),
            share(f, saved)
        ));
        group.changes.push(Change {
            group: CONNECTORS,
            path: vec![WEB_OFF.to_string()],
            after: json!(true),
            why: "no claude.ai connector used for 14 days".to_string(),
        });
    }
    let other: Vec<&(&str, u64)> =
        present.iter().filter(|(n, _)| idle(n) && !(web_idle && n.starts_with(WEB_PREFIX))).collect();
    if !other.is_empty() {
        let list: Vec<&str> = other.iter().map(|(n, _)| *n).collect();
        let saved = tokens(other.iter().map(|(_, c)| c).sum());
        group.lines.push(format!(
            "idle for 14 days: {} (about {} tokens): turn off with /mcp",
            names(&list),
            short(saved)
        ));
    }
    if group.lines.len() == 1 {
        group.lines.push("all of them were used or are new".to_string());
    }
    group
}

#[cfg(test)]
pub mod tests {
    use super::super::model::measured;
    use super::super::model::tests::req;
    use super::*;

    pub const NOW: u64 = 1_796_479_025;

    pub fn busy(skill_used: &str, server_used: &str) -> Vec<Session> {
        let listing = vec![
            Listed { name: "loop".into(), chars: 107, described: true },
            Listed { name: "git-flow".into(), chars: 411, described: true },
            Listed { name: "init".into(), chars: 7, described: false },
            Listed { name: "old".into(), chars: 206, described: true },
            Listed { name: "remotion:remotion-maps".into(), chars: 65, described: true },
            Listed { name: "remotion:remotion-docs".into(), chars: 25, described: false },
        ];
        (0..12)
            .map(|i| Session {
                secs: NOW - (12 - i) * DAY / 2,
                reqs: vec![
                    req(NOW - (12 - i) * DAY / 2, 0, 50_000, 0),
                    req(NOW - (12 - i) * DAY / 2 + 60, 50_000, 1_000, 0),
                ],
                listing: listing.clone(),
                skills_used: BTreeMap::from([(skill_used.to_string(), 1)]),
                servers_used: BTreeMap::from([(server_used.to_string(), 2)]),
                server_chars: BTreeMap::from([
                    ("claude_ai_Gmail".to_string(), 400),
                    ("claude_ai_Drive".to_string(), 800),
                    ("iris".to_string(), 120),
                    ("plugin_wisply_wisply".to_string(), 40),
                ]),
                ..Session::default()
            })
            .collect()
    }

    pub fn facts<'a>(sessions: &'a [Session], settings: &'a Map<String, Value>) -> Facts<'a> {
        let (total, enough) = (measured(sessions), enough(sessions, NOW));
        Facts { sessions, settings, now: NOW, total, enough, spare_memory: false }
    }

    fn settings(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn idle_own_skills_go_name_only_and_plugin_skills_are_only_reported() {
        let sessions = busy("git-flow", "iris");
        let map = settings(r#"{"skillOverrides":{"old":"name-only","x":"off"}}"#);
        let group = skills(&facts(&sessions, &map));
        assert_eq!(group.changes.len(), 1);
        assert_eq!(group.changes[0].path, ["skillOverrides", "loop"]);
        assert_eq!(group.changes[0].after, json!("name-only"));
        assert_eq!(group.lines[0], "6 listed, about 206 tokens in every session");
        assert_eq!(group.lines[1], "1 idle for 14 days with a description: loop");
        assert!(
            group.lines[2].starts_with("name only for them saves about 25 tokens per session ("),
            "{}",
            group.lines[2]
        );
        assert_eq!(
            group.lines[3],
            "plugin remotion: 1 of 2 skills idle, about 10 tokens (one by one they are locked, the whole plugin can go: /plugin)"
        );
        let free = settings("{}");
        let both = skills(&facts(&sessions, &free));
        let named: Vec<&str> = both.changes.iter().map(|c| c.path[1].as_str()).collect();
        assert_eq!(named, ["old", "loop"]);
        let mut whole = busy("git-flow", "iris");
        whole.iter_mut().for_each(|s| s.listing.truncate(5));
        let map = settings(r#"{"enabledPlugins":{"remotion-x@a":true,"remotion@remotion-dev":true}}"#);
        assert_eq!(
            skills(&facts(&whole, &map)).lines[3],
            "plugin remotion: 1 of 1 skills idle, about 10 tokens (all of it off: claude plugin disable remotion@remotion-dev)"
        );
        let typed = busy("remotion-maps", "iris");
        assert!(skills(&facts(&typed, &free)).lines.iter().all(|l| !l.starts_with("plugin")));
    }

    #[test]
    fn what_is_new_gets_its_time_before_it_counts_as_idle() {
        let mut sessions = busy("git-flow", "iris");
        for s in &mut sessions[..4] {
            s.listing.retain(|l| l.name != "loop" && l.name != "remotion:remotion-maps");
            s.server_chars.remove("claude_ai_Drive");
        }
        let map = settings("{}");
        let group = skills(&facts(&sessions, &map));
        let named: Vec<&str> = group.changes.iter().map(|c| c.path[1].as_str()).collect();
        assert_eq!(named, ["old"]);
        assert!(group.lines.iter().all(|l| !l.starts_with("plugin")), "{:?}", group.lines);
        let group = connectors(&facts(&sessions, &map));
        assert!(group.changes.is_empty(), "one new connector keeps all of them on");
        assert!(group.lines[0].starts_with("4 servers") && !group.lines[1].contains("Drive"), "{:?}", group.lines);
    }

    #[test]
    fn a_long_list_of_idle_plugin_skills_gets_a_smaller_budget() {
        let mut sessions = busy("git-flow", "iris");
        let big = |name: &str| Listed { name: name.into(), chars: 9_000, described: true };
        sessions.iter_mut().for_each(|s| s.listing.extend([big("big:a"), big("big:b")]));
        let group = skills(&facts(&sessions, &settings("{}")));
        let last = group.changes.last().unwrap();
        assert_eq!((last.path.as_slice(), &last.after), (&[BUDGET.to_string()][..], &json!(0.003)));
        let line = group.lines.last().unwrap();
        assert!(line.contains(" 0.003 (default 0.01)") && line.contains("saves about 2.4k tokens"), "{line}");
        let set = settings(r#"{"skillListingBudgetFraction":0.02}"#);
        assert!(skills(&facts(&sessions, &set)).changes.iter().all(|c| c.path[0] == "skillOverrides"));
        sessions.iter_mut().for_each(|s| {
            s.skills_used.insert("big:a".into(), 1);
            s.skills_used.insert("big:b".into(), 1);
        });
        assert!(skills(&facts(&sessions, &settings("{}"))).changes.iter().all(|c| c.path[0] == "skillOverrides"));
    }

    #[test]
    fn young_histories_and_odd_listings_change_nothing() {
        let few = &busy("git-flow", "iris")[..4];
        let map = settings("{}");
        let group = skills(&facts(few, &map));
        assert!(group.changes.is_empty());
        assert_eq!(group.lines[1], THIN);
        assert!(connectors(&facts(few, &map)).changes.is_empty());
        let mut sessions = busy("git-flow", "iris");
        sessions[11].listing.truncate(1);
        assert_eq!(usual_listing(&sessions).len(), 6);
        assert!(skills(&facts(&[], &map)).lines[0].starts_with("no skill list"));
    }

    #[test]
    fn a_few_one_shot_sessions_with_another_setup_do_not_change_the_picture() {
        let mut sessions = busy("git-flow", "iris");
        let probe = Session {
            secs: NOW,
            reqs: vec![req(NOW, 0, 9_000, 0)],
            listing: vec![Listed { name: "loop".into(), chars: 107, described: true }],
            server_chars: BTreeMap::from([("claude_ai_Figma".to_string(), 900)]),
            ..Session::default()
        };
        sessions.extend(vec![probe; 11]);
        assert_eq!(usual_listing(&sessions).len(), 6);
        let map = settings("{}");
        let group = connectors(&facts(&sessions, &map));
        assert_eq!(group.lines[0], "4 servers loaded, about 340 tokens in every session");
        assert!(group.lines.iter().all(|line| !line.contains("Figma")), "{:?}", group.lines);
        let mut script = sessions[22].clone();
        script.headless = true;
        script.reqs = vec![req(NOW, 0, 9_000, 0); 1_200];
        sessions.push(script);
        assert_eq!(usual_listing(&sessions).len(), 6);
        sessions.iter_mut().for_each(|s| s.headless = true);
        assert_eq!(usual_listing(&sessions).len(), 1);
    }

    #[test]
    fn idle_web_connectors_are_switched_off_and_other_servers_get_a_hint() {
        let sessions = busy("git-flow", "plugin_wisply_wisply");
        let map = settings("{}");
        let group = connectors(&facts(&sessions, &map));
        assert_eq!(group.lines[0], "4 servers loaded, about 340 tokens in every session");
        assert!(group.lines[1].starts_with(
            "claude.ai connectors idle for 14 days (claude_ai_Drive, claude_ai_Gmail): off saves about 300 tokens"
        ));
        assert_eq!(group.lines[2], "idle for 14 days: iris (about 30 tokens): turn off with /mcp");
        assert_eq!(group.changes.len(), 1);
        assert_eq!(group.changes[0].path, ["disableClaudeAiConnectors"]);
        assert_eq!(group.changes[0].after, json!(true));
        let off = settings(r#"{"disableClaudeAiConnectors":true}"#);
        assert!(connectors(&facts(&sessions, &off)).changes.is_empty());
        let used = busy("git-flow", "claude_ai_Gmail");
        let partly = connectors(&facts(&used, &map));
        assert!(partly.changes.is_empty());
        assert_eq!(
            partly.lines[1],
            "idle for 14 days: claude_ai_Drive, iris, plugin_wisply_wisply (about 240 tokens): turn off with /mcp"
        );
        let none: Vec<Session> =
            busy("a", "b").into_iter().map(|s| Session { server_chars: BTreeMap::new(), ..s }).collect();
        assert_eq!(connectors(&facts(&none, &map)).lines, ["no MCP server in your recent sessions"]);
    }
}
