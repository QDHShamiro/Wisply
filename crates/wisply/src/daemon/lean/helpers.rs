use std::collections::BTreeSet;

use serde_json::json;

use super::model::weighted_median;
use super::plan::{Facts, Group, THIN, enough, recent, share, tokens};
use super::scan::Session;
use super::state::Change;
use super::{names, short};

pub const HELPERS: &str = "helpers";
const OPTIONAL: [(&str, &str); 4] = [
    ("web-fetch", "a helper that reads web pages, wisply research stays"),
    ("claude-code-guide", "a helper for questions about Claude Code"),
    ("Plan", "a helper that writes plans, plan mode stays"),
    ("statusline-setup", "/statusline"),
];

struct Kind {
    name: &'static str,
    needs: &'static str,
    chars: u64,
}

fn rule(name: &str) -> String {
    format!("Agent({name})")
}

fn off(name: &str) -> Change {
    let rule = rule(name);
    Change {
        group: HELPERS,
        path: vec!["permissions".to_string(), "deny[]".to_string(), rule.clone()],
        after: json!(rule),
        why: "never started in 14 days".to_string(),
    }
}

fn idle(f: &Facts, chats: &[&Session]) -> Vec<Kind> {
    let size = |s: &&Session, name: &str| (s.kind_chars.get(name).copied().unwrap_or(0), s.reqs.len());
    let unused = |name: &str| f.sessions.iter().all(|s| !s.kinds_used.contains_key(name));
    let known = |name: &str| enough(f.sessions.iter().filter(|s| s.kind_chars.contains_key(name)), f.now);
    OPTIONAL
        .into_iter()
        .filter(|(name, _)| unused(name) && known(name))
        .filter_map(|(name, needs)| {
            let chars = weighted_median(chats.iter().map(|s| size(s, name)).collect()).filter(|chars| *chars > 0)?;
            Some(Kind { name, needs, chars })
        })
        .collect()
}

pub fn helpers(f: &Facts) -> Group {
    let group = Group::new(HELPERS);
    let chats: Vec<&Session> = recent(f.sessions).into_iter().filter(|s| !s.kind_chars.is_empty()).collect();
    let listed: BTreeSet<&String> = chats.iter().flat_map(|s| s.kind_chars.keys()).collect();
    if listed.is_empty() {
        return group.say("no list of helpers seen in your recent sessions");
    }
    let mut group = group.say(format!("{} kinds of helpers in the list", listed.len()));
    if !f.enough {
        return group.say(THIN);
    }
    let idle = idle(f, &chats);
    if idle.is_empty() {
        return group.say("none of them can go");
    }
    let list: Vec<String> = idle.iter().map(|k| format!("{} ({})", k.name, k.needs)).collect();
    let saved = tokens(idle.iter().map(|k| k.chars).sum());
    group
        .lines
        .push(format!("never started in 14 days: {}", names(&list.iter().map(String::as_str).collect::<Vec<_>>())));
    group.lines.push(format!(
        "off for them saves about {} tokens per request ({} of the cost)",
        short(saved),
        share(f, saved)
    ));
    group.changes = idle.iter().map(|k| off(k.name)).collect();
    group
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::Map;

    use super::super::plan::tests::{busy, facts};
    use super::*;

    fn with(sizes: &[(&str, u64)], used: &[(&str, u64)]) -> Vec<Session> {
        let map = |list: &[(&str, u64)]| list.iter().map(|(n, c)| ((*n).to_string(), *c)).collect::<BTreeMap<_, _>>();
        busy("git-flow", "iris")
            .into_iter()
            .map(|s| Session { kind_chars: map(sizes), kinds_used: map(used), ..s })
            .collect()
    }

    const SIZES: [(&str, u64); 5] =
        [("Explore", 500), ("Plan", 440), ("my-own", 900), ("statusline-setup", 120), ("web-fetch", 2_400)];

    #[test]
    fn unused_built_in_helpers_go_and_own_or_used_ones_stay() {
        let sessions = with(&SIZES, &[("Plan", 1)]);
        let group = helpers(&facts(&sessions, &Map::new()));
        assert_eq!(group.lines[0], "5 kinds of helpers in the list");
        assert_eq!(
            group.lines[1],
            "never started in 14 days: web-fetch (a helper that reads web pages, wisply research stays), statusline-setup (/statusline)"
        );
        assert!(group.lines[2].starts_with("off for them saves about 630 tokens per request ("), "{}", group.lines[2]);
        let paths: Vec<String> = group.changes.iter().map(|c| c.path.join(".")).collect();
        assert_eq!(paths, ["permissions.deny[].Agent(web-fetch)", "permissions.deny[].Agent(statusline-setup)"]);
        assert_eq!(group.changes[0].after, json!("Agent(web-fetch)"));
    }

    #[test]
    fn a_new_kind_or_a_short_history_changes_nothing() {
        let mut sessions = with(&SIZES[..1], &[]);
        for s in sessions.iter_mut().skip(8) {
            s.kind_chars.insert("web-fetch".to_string(), 2_400);
        }
        assert_eq!(helpers(&facts(&sessions, &Map::new())).lines[1], "none of them can go");
        let young = helpers(&facts(&with(&SIZES, &[])[8..], &Map::new()));
        assert!(young.changes.is_empty() && young.lines[1] == THIN, "{:?}", young.lines);
        assert_eq!(helpers(&facts(&[], &Map::new())).lines, ["no list of helpers seen in your recent sessions"]);
    }
}
