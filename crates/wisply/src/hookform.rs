use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const SHIPPED: &str = "hooks.shell.json";
const LIVE: &str = "hooks.json";
pub const KEEP_SHELL: &str = "shell-only";
const HEALER: &str = "SessionStart";
const CALL: &str = "\"$L\" ";
const FIRST_WITH_ARGS: [u32; 3] = [2, 1, 139];

pub fn claude_dir() -> PathBuf {
    env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| wisply_proto::user_dir().join(".claude"))
}

/// Reads `AI_AGENT` as Claude Code sets it, for example `claude-code_2-1-354_harness`.
pub fn knows_args(agent: &str) -> bool {
    let version = agent.strip_prefix("claude-code_").and_then(|rest| rest.split('_').next()).unwrap_or("");
    let parts: Vec<u32> = version.split('-').map_while(|n| n.parse().ok()).collect();
    parts.len() == FIRST_WITH_ARGS.len() && parts[..] >= FIRST_WITH_ARGS[..]
}

/// The part of the first line that brings the shell form back when the program is gone. It runs beside the start.
fn healer(line: &str) -> Option<Value> {
    let heal = line.split("; ").find(|part| part.contains("mv -f"))?;
    Some(json!({ "type": "command", "command": heal, "timeout": 20, "async": true }))
}

fn without_shell(shipped: &str, exe: &str) -> Option<String> {
    let mut all: Value = serde_json::from_str(shipped).ok()?;
    let mut changed = false;
    for (event, groups) in all.get_mut("hooks")?.as_object_mut()? {
        for hooks in groups.as_array_mut()?.iter_mut().filter_map(|g| g.get_mut("hooks")?.as_array_mut()) {
            let mut heal = None;
            for hook in hooks.iter_mut() {
                let line = hook["command"].as_str().unwrap_or("").to_string();
                let Some((_, words)) = line.rsplit_once(CALL) else { continue };
                hook["args"] = words.split_whitespace().collect();
                hook["command"] = json!(exe);
                changed = true;
                heal = heal.or_else(|| healer(&line).filter(|_| event == HEALER));
            }
            hooks.extend(heal);
        }
    }
    changed.then(|| serde_json::to_string_pretty(&all).ok()).flatten().map(|text| text + "\n")
}

fn inside(dir: &Path, root: &Path) -> bool {
    matches!((fs::canonicalize(dir), fs::canonicalize(root)), (Ok(dir), Ok(root)) if root.starts_with(&dir))
}

/// Points the hooks of an installed plugin straight at `exe`; the shipped file stays next to it.
pub fn direct(claude: &Path, root: &Path, exe: &Path) -> bool {
    let dir = root.join("hooks");
    if !inside(claude, root) || dir.join(KEEP_SHELL).exists() {
        return false;
    }
    let exe = exe.to_string_lossy().replace('\\', "/");
    let Ok(live) = fs::read_to_string(dir.join(LIVE)) else { return false };
    let text = match without_shell(&live, &exe) {
        Some(text) if wisply_core::save(dir.join(SHIPPED), &live).is_ok() => Some(text),
        Some(_) => None,
        None => fs::read_to_string(dir.join(SHIPPED)).ok().and_then(|shipped| without_shell(&shipped, &exe)),
    };
    text.is_some_and(|text| text != live && wisply_core::save(dir.join(LIVE), text).is_ok())
}

pub fn restore(root: &Path) -> bool {
    let dir = root.join("hooks");
    fs::rename(dir.join(SHIPPED), dir.join(LIVE)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOOKS: &str = include_str!("../../../hooks/hooks.json");
    const PICK: &str = concat!(
        r#"L="${WISPLY_HOME:-$HOME/.wisply}/bin/${WISPLY_CLIENT:-wisply.exe}"; "#,
        r#"[ -f "$L" ] || L="${CLAUDE_PLUGIN_ROOT}/bin/${WISPLY_CLIENT:-wisply.exe}"; "#
    );
    const RUN: &str = r#"[ -f "$L" ] || exit 0; "$L" "#;

    fn entries(text: &str) -> Vec<(String, Value)> {
        let all: Value = serde_json::from_str(text).unwrap();
        let events = all["hooks"].as_object().unwrap().iter();
        events
            .flat_map(|(event, groups)| {
                let hooks = groups.as_array().unwrap().iter().flat_map(|g| g["hooks"].as_array().unwrap());
                hooks.map(move |hook| (event.clone(), hook.clone()))
            })
            .collect()
    }

    #[test]
    fn no_hook_waits_for_a_shell() {
        let (shipped, mut live) = (entries(HOOKS), entries(&without_shell(HOOKS, "C:/w/wisply.exe").unwrap()));
        let shell: Vec<(String, Value)> = live.extract_if(.., |(_, hook)| hook.get("args").is_none()).collect();
        let [(event, heal)] = &shell[..] else { panic!("one hook heals: {shell:?}") };
        assert_eq!((event.as_str(), &heal["async"]), (HEALER, &json!(true)));
        let line = heal["command"].as_str().unwrap();
        assert!(line.starts_with("[ -f \"$WISPLY_BIN/") && line.ends_with(" 2>/dev/null"), "{line}");
        assert_eq!(shipped.len(), live.len());
        for ((event, before), (_, after)) in shipped.iter().zip(&live) {
            let line = before["command"].as_str().unwrap();
            let words = line.strip_prefix(PICK).unwrap_or_else(|| panic!("{event} has another shell line: {line}"));
            let words = words.strip_prefix(&format!("{}; ", heal["command"].as_str().unwrap())).unwrap_or(words);
            let words = words.find(RUN).map_or(words, |at| &words[at..]);
            let words: Vec<&str> = words.strip_prefix(RUN).unwrap().split(' ').collect();
            assert!(words.iter().all(|w| w.chars().all(|c| c.is_ascii_lowercase() || c == '-')), "{event}: {words:?}");
            assert_eq!((&after["command"], &after["args"]), (&json!("C:/w/wisply.exe"), &json!(words)), "{event}");
            for key in ["timeout", "async", "onFailure"] {
                assert_eq!(before.get(key), after.get(key), "{event} {key}");
            }
        }
        assert!(live.iter().any(|(event, hook)| event == "PreToolUse" && hook["onFailure"] == "continue"));
    }

    /// The plugin of someone who has no program yet: the first session offers the setup, the next ones say nothing.
    #[test]
    fn a_plugin_without_a_program_offers_the_setup_once() {
        let dir = env::temp_dir().join(format!("wisply-hookoffer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("plugin/hooks")).unwrap();
        let all = entries(HOOKS);
        let line = all.iter().find(|(event, _)| event == HEALER).unwrap().1["command"].as_str().unwrap();
        let start = |by: &str| {
            let out =
                std::process::Command::new(if cfg!(windows) { "C:/Program Files/Git/bin/bash.exe" } else { "sh" })
                    .args(["-c", line])
                    .env("WISPLY_HOME", dir.join("home").to_string_lossy().replace('\\', "/"))
                    .env("CLAUDE_PLUGIN_ROOT", dir.join("plugin").to_string_lossy().replace('\\', "/"))
                    .env("CLAUDE_CODE_ENTRYPOINT", by)
                    .env_remove("WISPLY_BIN")
                    .env_remove("WISPLY_CLIENT")
                    .output();
            let out = out.ok()?;
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        // No Git Bash here: Claude Code cannot run this line either.
        let Some(quiet) = start("sdk-cli") else { return };
        assert_eq!(quiet, "", "a program has nobody to ask");
        let said = start("cli").unwrap();
        assert!(said.contains("AskUserQuestion") && said.contains("plugin/commands/setup.md"), "{said}");
        assert_eq!(start("cli").unwrap(), "");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_installed_plugin_is_switched_and_switched_back() {
        let claude = env::temp_dir().join(format!("wisply-hookform-{}", std::process::id()));
        let _ = fs::remove_dir_all(&claude);
        let root = claude.join("plugins");
        let file = |name: &str| root.join("hooks").join(name);
        let live = || fs::read_to_string(file(LIVE)).unwrap();
        fs::create_dir_all(root.join("hooks")).unwrap();
        fs::write(file(LIVE), HOOKS).unwrap();
        let (one, two) = (Path::new(r"C:\a\wisply.exe"), Path::new("/b/wisply"));
        assert!(!direct(&root.join("hooks"), &root, one), "a folder outside of Claude's own is left alone");
        assert!(!restore(&root));
        assert!(direct(&claude, &root, one));
        assert_eq!(live(), without_shell(HOOKS, "C:/a/wisply.exe").unwrap());
        assert!(!direct(&claude, &root, one));
        assert!(direct(&claude, &root, two));
        assert_eq!(live(), without_shell(HOOKS, "/b/wisply").unwrap());
        assert!(restore(&root));
        assert_eq!(live(), HOOKS);
        assert!(!restore(&root));
        fs::write(file(SHIPPED), "left over from an older copy").unwrap();
        assert!(direct(&claude, &root, one));
        assert_eq!(fs::read_to_string(file(SHIPPED)).unwrap(), HOOKS);
        assert!(restore(&root));
        fs::write(file(KEEP_SHELL), "").unwrap();
        assert!(!direct(&claude, &root, one));
        assert_eq!(live(), HOOKS);
        fs::remove_dir_all(&claude).unwrap();
    }

    #[test]
    fn only_a_claude_code_with_args_gets_the_direct_form() {
        for agent in ["claude-code_2-1-139_harness", "claude-code_2-1-354_agent", "claude-code_3-0-0"] {
            assert!(knows_args(agent), "{agent}");
        }
        for agent in
            ["", "claude-code_2-1-138_harness", "claude-code_2-1", "claude-code_x-1-1", "codex_9-9-9", "2-1-354"]
        {
            assert!(!knows_args(agent), "{agent}");
        }
    }
}
