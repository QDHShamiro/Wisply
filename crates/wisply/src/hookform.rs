use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const SHIPPED: &str = "hooks.shell.json";
const LIVE: &str = "hooks.json";
pub const KEEP_SHELL: &str = "shell-only";
const HEAL: &str = "heal.cmd";
const HEALER: &str = "SessionEnd";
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

/// Brings the shell form back when the program is gone. It runs when a chat ends: at the start it held Claude up, on
/// Windows by 0.2 to 1.7 s, because the line needs Git Bash there. So Windows gets a script for its own cmd.
fn healer(shipped: &Value, dir: &Path) -> Option<Value> {
    let found = if cfg!(windows) {
        json!({ "command": "cmd.exe", "args": ["/d", "/c", dir.join(HEAL).to_string_lossy()] })
    } else {
        let line = shipped.pointer("/hooks/SessionStart/0/hooks/0/command")?.as_str()?;
        json!({ "command": line.split("; ").find(|part| part.contains("mv -f"))? })
    };
    let mut hook = json!({ "type": "command", "timeout": 5 });
    hook.as_object_mut()?.extend(found.as_object()?.clone());
    Some(hook)
}

/// What cmd runs: the same test and the same move as in the shell line. Only ASCII, the folders come from cmd itself.
const HEAL_CMD: &str = concat!(
    "@if not defined WISPLY_CLIENT set WISPLY_CLIENT=wisply.exe\r\n",
    "@if exist \"%WISPLY_BIN%\\%WISPLY_CLIENT%\" exit /b 0\r\n",
    "@move /y \"%~dp0hooks.shell.json\" \"%~dp0hooks.json\" >nul 2>nul\r\n",
    "@exit /b 0\r\n"
);

fn without_shell(shipped: &str, exe: &str, dir: &Path) -> Option<String> {
    let mut all: Value = serde_json::from_str(shipped).ok()?;
    let heal = healer(&all, dir);
    let mut changed = false;
    for (event, groups) in all.get_mut("hooks")?.as_object_mut()? {
        for hooks in groups.as_array_mut()?.iter_mut().filter_map(|g| g.get_mut("hooks")?.as_array_mut()) {
            for hook in hooks.iter_mut() {
                let line = hook["command"].as_str().unwrap_or("").to_string();
                let Some((_, words)) = line.rsplit_once(CALL) else { continue };
                hook["args"] = words.split_whitespace().collect();
                hook["command"] = json!(exe);
                changed = true;
            }
            hooks.extend(heal.clone().filter(|_| event == HEALER));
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
    let text = match without_shell(&live, &exe, &dir) {
        Some(text) if wisply_core::save(dir.join(SHIPPED), &live).is_ok() => Some(text),
        Some(_) => None,
        None => fs::read_to_string(dir.join(SHIPPED)).ok().and_then(|shipped| without_shell(&shipped, &exe, &dir)),
    };
    if cfg!(windows) && wisply_core::save(dir.join(HEAL), HEAL_CMD).is_err() {
        return false;
    }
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
        let dir = Path::new("/w/hooks");
        let (shipped, mut live) = (entries(HOOKS), entries(&without_shell(HOOKS, "C:/w/wisply.exe", dir).unwrap()));
        let heals: Vec<(String, Value)> =
            live.extract_if(.., |(_, hook)| hook["command"] != "C:/w/wisply.exe").collect();
        let [(event, heal)] = &heals[..] else { panic!("one hook heals: {heals:?}") };
        assert_eq!((event.as_str(), &heal["timeout"]), (HEALER, &json!(5)), "a chat never waits for it at its start");
        let first = shipped[0].1["command"].as_str().unwrap();
        let line = first.split("; ").find(|part| part.contains("mv -f")).unwrap();
        assert!(line.starts_with("[ -f \"$WISPLY_BIN/") && line.ends_with(" 2>/dev/null"), "{line}");
        if cfg!(windows) {
            let script = dir.join(HEAL);
            assert_eq!(heal["args"], json!(["/d", "/c", script.to_string_lossy()]));
        } else {
            assert_eq!(heal["command"], line);
        }
        assert_eq!(shipped.len(), live.len());
        for ((event, before), (_, after)) in shipped.iter().zip(&live) {
            let all = before["command"].as_str().unwrap();
            let words = all.strip_prefix(PICK).unwrap_or_else(|| panic!("{event} has another shell line: {all}"));
            let words = words.strip_prefix(&format!("{line}; ")).unwrap_or(words);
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

    /// Runs the hook as Claude Code does, without a shell, once with the program there and once without it.
    #[test]
    fn the_shell_form_comes_back_only_when_the_program_is_gone() {
        let claude = env::temp_dir().join(format!("wisply hook heal {}", std::process::id()));
        let _ = fs::remove_dir_all(&claude);
        let (root, bin) = (claude.join("plug in"), claude.join("bin"));
        let live = root.join("hooks").join(LIVE);
        fs::create_dir_all(root.join("hooks")).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::write(&live, HOOKS).unwrap();
        fs::write(bin.join("wisply.exe"), "").unwrap();
        assert!(direct(&claude, &root, &bin.join("wisply.exe")));
        let switched = fs::read_to_string(&live).unwrap();
        let (_, heal) = entries(&switched).into_iter().rfind(|(event, _)| event == HEALER).unwrap();
        let run = || {
            let command = heal["command"].as_str().unwrap();
            let mut cmd = match heal["args"].as_array() {
                Some(args) => {
                    let mut cmd = std::process::Command::new(command);
                    cmd.args(args.iter().filter_map(Value::as_str));
                    cmd
                }
                None => {
                    let mut cmd = std::process::Command::new("sh");
                    cmd.args(["-c", command]);
                    cmd
                }
            };
            cmd.env("CLAUDE_PLUGIN_ROOT", &root).env("WISPLY_BIN", &bin).env_remove("WISPLY_CLIENT");
            assert!(cmd.status().unwrap().code().is_some());
            fs::read_to_string(&live).unwrap()
        };
        assert_eq!(run(), switched, "the program is there");
        fs::remove_file(bin.join("wisply.exe")).unwrap();
        assert_eq!(run(), HOOKS, "the program is gone");
        fs::remove_dir_all(&claude).unwrap();
    }

    /// The plugin of someone who has no program yet: the first session offers the setup, the next ones say nothing.
    #[test]
    fn a_plugin_without_a_program_offers_the_setup_once() {
        let dir = env::temp_dir().join(format!("wisply-hookoffer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("plugin/hooks")).unwrap();
        let all = entries(HOOKS);
        let line = all.iter().find(|(event, _)| event == "SessionStart").unwrap().1["command"].as_str().unwrap();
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
        assert_eq!(live(), without_shell(HOOKS, "C:/a/wisply.exe", &root.join("hooks")).unwrap());
        assert!(!direct(&claude, &root, one));
        assert!(direct(&claude, &root, two));
        assert_eq!(live(), without_shell(HOOKS, "/b/wisply", &root.join("hooks")).unwrap());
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
