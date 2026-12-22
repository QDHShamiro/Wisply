use std::collections::BTreeSet;

use serde_json::json;

use super::model::weighted_median;
use super::plan::{Facts, Group, THIN, enough, recent, share, tokens};
use super::scan::Session;
use super::state::Change;
use super::{names, short};

pub const TOOLS: &str = "tools";
const MIN_CHARS: u64 = 1_000;
const BASH: &str = "Bash";
const POWERSHELL: &str = "PowerShell";
/// Claude Code sends the text of every tool with every request. These can go without breaking normal work;
/// the second word is what stops working without them.
const OPTIONAL: [(&str, &str); 17] = [
    (POWERSHELL, "commands in PowerShell, Bash stays"),
    ("Workflow", "dynamic workflows"),
    ("ScheduleWakeup", "/loop without an interval"),
    ("EnterWorktree", "git worktrees"),
    ("ExitWorktree", "git worktrees"),
    ("SendUserFile", "files to the Claude app"),
    ("ReadNotifications", "MCP events, Remote Control"),
    ("ListAgents", "messages to other sessions"),
    ("ReportFindings", "/code-review"),
    ("RemoteTrigger", "/schedule"),
    ("PushNotification", "desktop and phone notes"),
    ("NotebookEdit", "Jupyter notebooks"),
    ("MarkChapter", "chapter marks"),
    ("Artifact", "pages on claude.ai"),
    ("ArtifactComments", "pages on claude.ai"),
    ("ArtifactData", "pages on claude.ai"),
    ("LSP", "language servers"),
];

struct Tool<'a> {
    name: &'a str,
    chars: u64,
    calls: u64,
    /// In the lists for long enough to call it idle.
    known: bool,
}

fn needs(name: &str) -> Option<&'static str> {
    OPTIONAL.iter().find(|(tool, _)| *tool == name).map(|(_, needs)| *needs)
}

fn calls(sessions: &[Session], name: &str) -> u64 {
    sessions.iter().filter_map(|s| s.tools_used.get(name)).sum()
}

fn listed<'a>(f: &Facts<'a>) -> Vec<Tool<'a>> {
    let chats: Vec<&Session> = recent(f.sessions).into_iter().filter(|s| !s.tool_chars.is_empty()).collect();
    let every: BTreeSet<&String> = chats.iter().flat_map(|s| s.tool_chars.keys()).collect();
    let size = |s: &&Session, name: &str| (s.tool_chars.get(name).copied().unwrap_or(0), s.reqs.len());
    let mut found: Vec<Tool> = every
        .into_iter()
        .filter_map(|name| {
            let chars = weighted_median(chats.iter().map(|s| size(s, name)).collect()).filter(|chars| *chars > 0)?;
            let with = f.sessions.iter().filter(|s| s.tool_chars.contains_key(name));
            Some(Tool { name, chars, calls: calls(f.sessions, name), known: enough(with, f.now) })
        })
        .collect();
    found.sort_by(|a, b| b.chars.cmp(&a.chars).then(a.name.cmp(b.name)));
    found
}

fn off(name: &str) -> Change {
    let (path, after) = if name == POWERSHELL {
        (vec!["env", "CLAUDE_CODE_USE_POWERSHELL_TOOL"], json!("0"))
    } else {
        (vec!["permissions", "deny[]", name], json!(name))
    };
    let path = path.into_iter().map(str::to_string).collect();
    Change { group: TOOLS, path, after, why: "never called in 14 days".to_string() }
}

pub fn tools(f: &Facts) -> Group {
    let group = Group::new(TOOLS);
    let all = listed(f);
    if all.is_empty() {
        return group.say("no tool list seen in your recent sessions");
    }
    let sum = |list: &[&Tool]| tokens(list.iter().map(|t| t.chars).sum());
    let total = sum(&all.iter().collect::<Vec<_>>());
    let mut group = group.say(format!("{} built-in tools, about {} tokens in every request", all.len(), short(total)));
    if !f.enough {
        return group.say(THIN);
    }
    let bash = all.iter().any(|t| t.name == BASH);
    let optional = |t: &&Tool| t.chars >= MIN_CHARS && needs(t.name).is_some() && (t.name != POWERSHELL || bash);
    let (idle, used): (Vec<&Tool>, Vec<&Tool>) =
        all.iter().filter(optional).filter(|t| t.known || t.calls > 0).partition(|t| t.calls == 0);
    if !idle.is_empty() {
        let list: Vec<String> =
            idle.iter().map(|t| format!("{} ({})", t.name, needs(t.name).unwrap_or_default())).collect();
        let saved = sum(&idle);
        group
            .lines
            .push(format!("never called in 14 days: {}", names(&list.iter().map(String::as_str).collect::<Vec<_>>())));
        group.lines.push(format!(
            "off for them saves about {} tokens per request ({} of the cost)",
            short(saved),
            share(f, saved)
        ));
    }
    if !used.is_empty() {
        let list: Vec<String> = used
            .iter()
            .map(|t| {
                let s = if t.calls == 1 { "" } else { "s" };
                format!("{} {} tokens, {} call{s}", t.name, short(tokens(t.chars)), short(t.calls))
            })
            .collect();
        group.lines.push(format!("optional but used: {}", list.join("; ")));
    }
    if group.lines.len() == 1 {
        group.lines.push("none of them can go".to_string());
    }
    group.changes = idle.iter().map(|t| off(t.name)).collect();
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
            .map(|s| Session { tool_chars: map(sizes), tools_used: map(used), ..s })
            .collect()
    }

    const SIZES: [(&str, u64); 6] = [
        ("Bash", 6_400),
        ("ListAgents", 3_400),
        ("NotebookEdit", 900),
        ("Odd", 5_000),
        ("PowerShell", 19_600),
        ("Workflow", 9_300),
    ];

    #[test]
    fn optional_tools_nobody_called_go_and_the_used_ones_are_named() {
        let sessions = with(&SIZES, &[("Bash", 40), ("ListAgents", 2)]);
        let group = tools(&facts(&sessions, &Map::new()));
        assert_eq!(group.lines[0], "6 built-in tools, about 11k tokens in every request");
        assert_eq!(
            group.lines[1],
            "never called in 14 days: PowerShell (commands in PowerShell, Bash stays), Workflow (dynamic workflows)"
        );
        assert!(group.lines[2].starts_with("off for them saves about 7.2k tokens per request ("), "{}", group.lines[2]);
        assert_eq!(group.lines[3], "optional but used: ListAgents 850 tokens, 24 calls");
        let paths: Vec<String> = group.changes.iter().map(|c| c.path.join(".")).collect();
        assert_eq!(paths, ["env.CLAUDE_CODE_USE_POWERSHELL_TOOL", "permissions.deny[].Workflow"]);
        assert_eq!((&group.changes[0].after, &group.changes[1].after), (&json!("0"), &json!("Workflow")));
    }

    #[test]
    fn a_new_tool_a_short_history_or_the_only_shell_stay() {
        let mut sessions = with(&SIZES[..4], &[("Bash", 1)]);
        for s in sessions.iter_mut().skip(8) {
            s.tool_chars.insert("Workflow".to_string(), 9_300);
        }
        let group = tools(&facts(&sessions, &Map::new()));
        assert_eq!(group.changes.iter().map(|c| c.path[2].as_str()).collect::<Vec<_>>(), ["ListAgents"]);
        let young = tools(&facts(&sessions[8..], &Map::new()));
        assert!(young.changes.is_empty() && young.lines[1] == THIN, "{:?}", young.lines);
        let alone = with(&SIZES[4..5], &[]);
        assert_eq!(tools(&facts(&alone, &Map::new())).lines[1], "none of them can go");
        assert_eq!(tools(&facts(&[], &Map::new())).lines, ["no tool list seen in your recent sessions"]);
    }

    #[test]
    fn scripts_do_not_show_the_tools_of_the_chats_but_their_calls_count() {
        let mut sessions = with(&SIZES[..2], &[("Bash", 1)]);
        let mut script = with(&SIZES, &[("ListAgents", 1)]);
        script.iter_mut().for_each(|s| s.headless = true);
        sessions.extend(script);
        let group = tools(&facts(&sessions, &Map::new()));
        assert!(group.lines[0].starts_with("2 built-in tools"), "{}", group.lines[0]);
        assert!(group.changes.is_empty(), "{:?}", group.changes);
        assert_eq!(group.lines[1], "optional but used: ListAgents 850 tokens, 12 calls");
    }
}
