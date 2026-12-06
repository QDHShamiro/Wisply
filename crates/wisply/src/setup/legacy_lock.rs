//! The Sonnet lock is gone: `/model` and `/effort` are free. Some installs still carry its hooks and its
//! `/one-time-model` command (they were written by `wisply config models on` of the unreleased 4.2 line and ran
//! `wisply setup --models hook`). `clean` takes them out; until then the old hook line answers with nothing.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Map, Value};

use super::claude_env;

const COMMAND: &str = "one-time-model.md";
const EVENTS: [&str; 4] = ["PreModelSwitch", "PostModelSwitch", "UserPromptSubmit", "SessionEnd"];
const OURS: &str = "setup --models hook";
const MARK: &str = "setup --models once";

fn is_ours(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| c.ends_with(OURS))
}

fn has_ours(group: &Value) -> bool {
    group["hooks"].as_array().is_some_and(|hooks| hooks.iter().any(is_ours))
}

pub fn present(map: &Map<String, Value>) -> bool {
    EVENTS.iter().any(|event| {
        map.get("hooks").and_then(|h| h[*event].as_array()).is_some_and(|groups| groups.iter().any(has_ours))
    })
}

pub fn remove_hooks(map: &mut Map<String, Value>) {
    let Some(Value::Object(events)) = map.get_mut("hooks") else { return };
    let mut touched = false;
    for event in EVENTS {
        let Some(Value::Array(groups)) = events.get_mut(event) else { continue };
        if !groups.iter().any(has_ours) {
            continue;
        }
        touched = true;
        groups.retain_mut(|group| {
            if !has_ours(group) {
                return true;
            }
            let Some(Value::Array(hooks)) = group.get_mut("hooks") else { return true };
            hooks.retain(|hook| !is_ours(hook));
            !hooks.is_empty()
        });
        if groups.is_empty() {
            events.shift_remove(event);
        }
    }
    if touched && events.is_empty() {
        map.shift_remove("hooks");
    }
}

/// The old hook line still in a settings file: it must do nothing and never block.
pub fn hook() -> ExitCode {
    ExitCode::SUCCESS
}

/// Removes the lock hooks from `file` and the `/one-time-model` command next to it, when Wisply wrote it.
/// Returns whether anything changed.
pub fn clean(file: &Path) -> Result<bool, String> {
    let mut changed = false;
    if file.is_file() {
        let mut map = claude_env::load(file)?;
        if present(&map) {
            remove_hooks(&mut map);
            claude_env::save(file, map)?;
            changed = true;
        }
    }
    let command = file.parent().map(|d| d.join("commands").join(COMMAND)).unwrap_or_default();
    if fs::read_to_string(&command).is_ok_and(|body| body.contains(MARK)) {
        fs::remove_file(&command).map_err(|e| format!("cannot remove {}: {e}", command.display()))?;
        changed = true;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lt-legacy-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("commands")).unwrap();
        dir
    }

    fn locked() -> Value {
        let ours = |c: &str| json!([{"hooks": [{"type": "command", "command": c, "timeout": 10}]}]);
        json!({"model": "opus", "hooks": {
            "PreModelSwitch": ours("\"C:/x/wisply.exe\" setup --models hook"),
            "UserPromptSubmit": [
                {"hooks": [{"type": "command", "command": "mine"}]},
                {"hooks": [{"type": "command", "command": "\"C:/x/wisply.exe\" setup --models hook"}]}
            ]
        }})
    }

    #[test]
    fn the_old_lock_goes_and_other_hooks_stay() {
        let dir = scratch("clean");
        let file = dir.join("settings.json");
        fs::write(&file, locked().to_string()).unwrap();
        fs::write(dir.join("commands/one-time-model.md"), "!`wisply setup --models once x`").unwrap();
        assert!(clean(&file).unwrap());
        let map = claude_env::load(&file).unwrap();
        assert!(!present(&map) && map["model"] == "opus");
        assert_eq!(map["hooks"]["UserPromptSubmit"], json!([{"hooks": [{"type": "command", "command": "mine"}]}]));
        assert!(map["hooks"].get("PreModelSwitch").is_none());
        assert!(!dir.join("commands/one-time-model.md").exists());
        assert!(!clean(&file).unwrap(), "second run changes nothing");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_command_of_your_own_is_left_alone() {
        let dir = scratch("own");
        let file = dir.join("settings.json");
        fs::write(&file, "{}").unwrap();
        fs::write(dir.join("commands/one-time-model.md"), "my own text").unwrap();
        assert!(!clean(&file).unwrap());
        assert!(dir.join("commands/one-time-model.md").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_settings_file_is_fine() {
        let dir = scratch("none");
        assert!(!clean(&dir.join("settings.json")).unwrap());
        let _ = fs::remove_dir_all(&dir);
    }
}
