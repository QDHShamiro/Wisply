use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Map, Value, json};

use super::claude_env;

pub const COMMAND: &str = "one-time-model.md";
const EVENTS: [&str; 4] = ["PreModelSwitch", "PostModelSwitch", "UserPromptSubmit", "SessionEnd"];
const OURS: &str = "setup --models hook";
const LOCKED: &str = "Locked on Sonnet. Type /one-time-model, then /model.";
const FREE: &str = "once";
const FREE_MAX: usize = 20;
const INPUT_MAX: u64 = 8 << 20;

pub fn client(exe: &Path) -> String {
    let name = if cfg!(windows) { "wisply.exe" } else { "wisply" };
    exe.with_file_name(name).to_string_lossy().replace('\\', "/")
}

pub fn command_file(client: &str) -> String {
    format!(
        "---\n\
         description: Pick another model for this session only (Wisply keeps new sessions on Sonnet)\n\
         disable-model-invocation: true\n\
         allowed-tools: Bash(\"{client}\" setup --models once:*)\n\
         ---\n\n\
         !`\"{client}\" setup --models once ${{CLAUDE_SESSION_ID}}`\n\n\
         Repeat the line above to the user in their language. Do nothing else.\n"
    )
}

fn is_ours(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| c.ends_with(OURS))
}

fn has_ours(group: &Value) -> bool {
    group["hooks"].as_array().is_some_and(|hooks| hooks.iter().any(is_ours))
}

pub fn present(map: &Map<String, Value>) -> bool {
    EVENTS.iter().all(|event| {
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

pub fn add_hooks(map: &mut Map<String, Value>, client: &str) -> Result<(), String> {
    remove_hooks(map);
    let bad = || "hooks in the settings file are not shaped like Claude Code hooks, left alone".to_string();
    let events = map.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(bad)?;
    for event in EVENTS {
        let groups = events.entry(event).or_insert_with(|| json!([])).as_array_mut().ok_or_else(bad)?;
        let command = format!("\"{client}\" {OURS}");
        groups.push(json!({"hooks": [{"type": "command", "command": command, "timeout": 10}]}));
    }
    Ok(())
}

pub fn free(state_file: &Path, session: &str) -> Result<String, String> {
    if !state_file.is_file() {
        return Ok("models = off, /model is free anyway".into());
    }
    if session.is_empty() || !session.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("needs the session id: type /one-time-model inside Claude Code".into());
    }
    let mut state = claude_env::load(state_file)?;
    let mut freed = state.get(FREE).and_then(Value::as_array).cloned().unwrap_or_default();
    freed.retain(|id| id.as_str() != Some(session));
    freed.push(json!(session));
    let extra = freed.len().saturating_sub(FREE_MAX);
    freed.drain(..extra);
    state.insert(FREE.into(), Value::Array(freed));
    claude_env::save(state_file, state)?;
    Ok("this session is unlocked: type /model and pick one. new sessions start on Sonnet again".into())
}

pub fn on_event(file: &Path, state_file: &Path, event: &Value) -> Result<Option<String>, String> {
    if !state_file.is_file() {
        return Ok(None);
    }
    if event["hook_event_name"] == "PreModelSwitch" {
        if event["to_model"].as_str().is_some_and(|to| to.contains("sonnet")) {
            return Ok(None);
        }
        let state = claude_env::load(state_file)?;
        let freed = state.get(FREE).and_then(Value::as_array);
        if freed.is_some_and(|ids| ids.contains(&event["session_id"])) {
            return Ok(None);
        }
        return Ok(Some(LOCKED.into()));
    }
    let mut map = claude_env::load(file)?;
    if map.get("model").and_then(Value::as_str) != Some("sonnet") {
        map.insert("model".into(), json!("sonnet"));
        claude_env::save(file, map)?;
    }
    Ok(None)
}

pub fn hook(file: &Path, state_file: &Path) -> ExitCode {
    let mut input = Vec::new();
    if std::io::stdin().take(INPUT_MAX).read_to_end(&mut input).is_err() {
        return ExitCode::SUCCESS;
    }
    let Ok(event) = serde_json::from_slice::<Value>(&input) else { return ExitCode::SUCCESS };
    if let Ok(Some(why)) = on_event(file, state_file, &event) {
        println!("{}", blocked(&why));
    }
    ExitCode::SUCCESS
}

fn blocked(why: &str) -> Value {
    json!({"decision": "block", "reason": why})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn scratch(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("lt-lock-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (dir.join("settings.json"), dir.join("state.json"), dir)
    }

    fn switch(to: &str, session: &str) -> Value {
        json!({"hook_event_name": "PreModelSwitch", "to_model": to, "session_id": session})
    }

    #[test]
    fn only_a_freed_session_leaves_sonnet() {
        let (file, state, dir) = scratch("free");
        let blocked = |event: &Value| on_event(&file, &state, event).unwrap().is_some();
        assert!(!blocked(&switch("claude-opus-5-5", "a")));
        assert!(free(&state, "a").unwrap().starts_with("models = off"));
        fs::write(&state, "{}").unwrap();
        assert!(blocked(&switch("claude-opus-5-5", "a")));
        assert!(!blocked(&switch("claude-sonnet-5-5", "a")));
        assert!(free(&state, "a").unwrap().starts_with("this session is unlocked"));
        assert!(!blocked(&switch("claude-opus-5-5", "a")));
        assert!(blocked(&switch("claude-opus-5-5", "b")));
        assert!(free(&state, "${CLAUDE_SESSION_ID}").is_err() && free(&state, "").is_err());
        for n in 0..FREE_MAX {
            free(&state, &format!("s{n}")).unwrap();
        }
        assert!(blocked(&switch("claude-opus-5-5", "a")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_block_is_one_clean_line() {
        assert_eq!(blocked(LOCKED).to_string(), format!(r#"{{"decision":"block","reason":"{LOCKED}"}}"#));
        assert!(LOCKED.len() < 60 && LOCKED.lines().count() == 1);
    }

    #[test]
    fn a_saved_default_goes_back_to_sonnet() {
        let (file, state, dir) = scratch("back");
        fs::write(&file, r#"{"model":"opus","z":1}"#).unwrap();
        fs::write(&state, "{}").unwrap();
        on_event(&file, &state, &json!({"hook_event_name": "UserPromptSubmit"})).unwrap();
        let map = claude_env::load(&file).unwrap();
        assert_eq!((&map["model"], &map["z"]), (&json!("sonnet"), &json!(1)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hooks_come_and_go_next_to_other_hooks() {
        let own = json!({"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": "mine"}]}]}});
        let mut map = own.as_object().unwrap().clone();
        add_hooks(&mut map, "C:/x/wisply.exe").unwrap();
        add_hooks(&mut map, "C:/y/wisply.exe").unwrap();
        assert!(present(&map));
        assert_eq!(map["hooks"]["UserPromptSubmit"].as_array().unwrap().len(), 2);
        assert_eq!(map["hooks"]["PreModelSwitch"].as_array().unwrap().len(), 1);
        remove_hooks(&mut map);
        assert_eq!(Value::Object(map), own);
        let mut empty = Map::new();
        add_hooks(&mut empty, "wisply").unwrap();
        remove_hooks(&mut empty);
        assert!(empty.is_empty());
    }
}
