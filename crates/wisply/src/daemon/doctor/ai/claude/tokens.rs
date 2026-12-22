use super::tokens_files::{self as files, tokens};
use super::tokens_scan::{TokenScan, WINDOW_DAYS};
use super::{Env, Level, Row, names_line, row};
use crate::daemon::lean;

const NAME: &str = "tokens";

fn lean_rows(env: &Env) -> Vec<Row> {
    let env =
        Env { user: env.user.clone(), claude: env.claude.clone(), config: env.config.clone(), cwd: env.cwd.clone() };
    let said = lean::advice(env, &wisply_proto::home()).into_iter();
    said.map(|a| row(if a.fix.is_empty() { Level::Ok } else { Level::Warn }, a.about, a.text, a.fix)).collect()
}

fn hook_rows(env: &Env, scan: &TokenScan) -> Vec<Row> {
    let mut rows = Vec::new();
    for (tag, kind) in files::legacy_leftovers(env) {
        let seen = scan.legacy_runs.get(&tag);
        let measured = seen.map_or(String::new(), |(runs, chars)| {
            format!(", {runs} runs in {WINDOW_DAYS} days printed ~{} tokens", lean::short(tokens(*chars) as u64))
        });
        rows.push(row(
            Level::Warn,
            NAME,
            format!("leftover {tag} {kind} still configured{measured}"),
            "remove that entry from the hooks or enabledPlugins block in ~/.claude/settings.json (no change made)",
        ));
    }
    rows
}

fn command_row(env: &Env) -> Option<Row> {
    let mut open = files::open_commands(env);
    open.sort_by(|a, b| b.description.cmp(&a.description).then_with(|| a.name.cmp(&b.name)));
    let size: usize = open.iter().map(|c| tokens(c.name.chars().count() + c.description + 4)).sum();
    let names: Vec<String> = open.iter().map(|c| c.name.clone()).collect();
    (!open.is_empty()).then(|| {
        row(
            Level::Warn,
            NAME,
            format!(
                "{} Wisply slash commands without disable-model-invocation, ~{} tokens per request: {}",
                open.len(),
                lean::short(size as u64),
                names_line(&names)
            ),
            "add disable-model-invocation: true to the frontmatter of commands you only run by hand (no change made)",
        )
    })
}

pub fn rows(env: &Env, scan: &TokenScan) -> Vec<Row> {
    let mut rows = lean_rows(env);
    rows.extend(hook_rows(env, scan));
    rows.extend(command_row(env));
    rows
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::tokens_scan::scan_with;
    use super::*;

    fn world(tag: &str) -> Env {
        let root = std::env::temp_dir().join(format!("wp-tok-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let claude = root.join("claude");
        fs::create_dir_all(claude.join("projects/p")).unwrap();
        fs::create_dir_all(root.join("proj/.claude-plugin")).unwrap();
        fs::create_dir_all(root.join("proj/commands")).unwrap();
        Env { user: root.clone(), claude, config: root.join(".claude.json"), cwd: root.join("proj") }
    }

    fn all(rows: &[Row]) -> String {
        rows.iter().map(|r| format!("{} {} | {}\n", r.name, r.text, r.fix)).collect()
    }

    #[test]
    fn old_hooks_and_open_commands_are_named_with_numbers() {
        let env = world("all");
        let hooks =
            r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"node claude-mem/start.js"}]}]}}"#;
        fs::write(env.claude.join("settings.json"), hooks).unwrap();
        fs::write(env.cwd.join("commands/hand.md"), "---\ndescription: by hand\n---\nrun\n").unwrap();
        fs::write(env.cwd.join("commands/safe.md"), "---\ndescription: x\ndisable-model-invocation: true\n---\n")
            .unwrap();
        let ran = r#"{"type":"attachment","attachment":{"type":"hook_success","command":"node claude-mem/start.js","stdout":"12345678"}}"#;
        fs::write(env.claude.join("projects/p/s.jsonl"), ran).unwrap();
        let found = scan_with(&env, Some(&env.user));
        let mut rows = hook_rows(&env, &found);
        rows.extend(command_row(&env));
        let text = all(&rows);
        let hook = "leftover claude-mem hook still configured, 1 runs in 14 days printed ~2 tokens";
        assert!(rows.len() == 2 && text.contains(hook), "{text}");
        assert!(text.contains("1 Wisply slash commands without disable-model-invocation, ~4 tokens per request: hand"));
        fs::remove_dir_all(env.user).unwrap();
    }

    #[test]
    fn two_hundred_transcripts_scan_fast() {
        let env = world("speed");
        let line = r#"{"type":"user","message":{"content":"filler line that is long enough to look like a real transcript entry"}}"#;
        let call = r#"{"type":"assistant","requestId":"r","message":{"content":[{"type":"tool_use","id":"a","name":"Skill","input":{"skill":"s"}}]}}"#;
        let body = format!("{}\n{call}\n", vec![line; 600].join("\n"));
        for n in 0..200 {
            fs::write(env.claude.join(format!("projects/p/s{n}.jsonl")), &body).unwrap();
        }
        let cold = scan_with(&env, Some(&env.user));
        let start = std::time::Instant::now();
        let found = scan_with(&env, Some(&env.user));
        let took = start.elapsed();
        assert_eq!((cold.weeks[0].calls, found.weeks[0].calls, found.weeks[0].sessions), (200, 200, 200));
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
        fs::remove_dir_all(env.user).unwrap();
    }
}
