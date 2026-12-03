use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Map, Value, json};

use super::{claude_env, model_lock};

const SETTINGS: [(&str, &str); 2] = [("model", "sonnet"), ("advisorModel", "opus")];
const BEFORE: &str = "wisply-models.json";
const FORCE: &str = "CLAUDE_CODE_SUBAGENT_MODEL_FORCE";
const NO_ADVISOR: &str = "CLAUDE_CODE_DISABLE_ADVISOR_TOOL";
const MAIN_ENV: &str = "ANTHROPIC_MODEL";
const OVERRIDES: [(&str, &str); 3] = [
    (FORCE, "puts every subagent on one model, so opus-hard cannot use Opus"),
    (NO_ADVISOR, "switches the advisor off"),
    (MAIN_ENV, "beats the model setting"),
];

const EXPLORE: &str = "---
name: Explore
description: Fast read-only search of files and code. Use it to find where something is, to list files or to collect facts before building.
model: haiku
tools: Read, Grep, Glob, Bash
---

You search, you never change anything: no edits, no installs, no git writes.
Answer with the finding first, then file:line for each fact. Say plainly what you did not find.
";

const HARD: &str = "---
name: opus-hard
description: Hard tasks that need the strongest model. Use proactively for a bug that survived one real fix attempt, an unclear root cause, threading or data loss, security work, architecture decisions and large refactors. Not for routine features.
model: opus
---

You take over a hard task from a Sonnet session.
Find the cause before you change code, make the change yourself, prove it with a build or a test.
Report what you changed, how you checked it and what is still open.
";

fn client() -> String {
    model_lock::client(&std::env::current_exe().unwrap_or_default())
}

fn files() -> [(&'static str, &'static str, String); 3] {
    [
        ("agents", "Explore.md", EXPLORE.to_string()),
        ("agents", "opus-hard.md", HARD.to_string()),
        ("commands", model_lock::COMMAND, model_lock::command_file(&client())),
    ]
}

fn folder(file: &Path) -> PathBuf {
    file.parent().map(Path::to_path_buf).unwrap_or_default()
}

fn text(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).unwrap_or("not set")
}

fn write(path: &Path, data: &str) -> Result<(), String> {
    wisply_core::save(path, data).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn remove(path: &Path) -> Result<(), String> {
    fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", path.display()))
}

fn warnings(map: &Map<String, Value>) -> Vec<String> {
    let mut lines = Vec::new();
    let denied = map.get("permissions").and_then(|p| p.get("deny")).and_then(Value::as_array);
    if denied.is_some_and(|rules| rules.iter().filter_map(Value::as_str).any(|r| r == "Agent" || r == "Task")) {
        lines.push(
            "note: permissions.deny in the same file blocks the Agent tool: Haiku cannot search and opus-hard              cannot start, only the advisor works. remove \"Agent\" there to use them"
                .to_string(),
        );
    }
    let Some(env) = map.get("env") else { return lines };
    lines.extend(
        OVERRIDES
            .iter()
            .filter(|(key, _)| env.get(key).is_some())
            .map(|(key, what)| format!("note: env {key} in the same file {what}")),
    );
    lines
}

fn on(file: &Path) -> Result<String, String> {
    let dir = folder(file);
    if !dir.is_dir() {
        return Err(format!("{} has no folder, is Claude Code installed?", file.display()));
    }
    let mut map = claude_env::load(file)?;
    let state_file = dir.join(BEFORE);
    let mut state = claude_env::load(&state_file)?;
    if !state.contains_key("settings") {
        let before: Map<String, Value> =
            SETTINGS.iter().map(|(k, _)| ((*k).into(), map.get(*k).cloned().unwrap_or(Value::Null))).collect();
        state.insert("settings".into(), Value::Object(before));
    }
    let mut written = state.get("agents").and_then(Value::as_object).cloned().unwrap_or_default();
    let mut lines = Vec::new();
    let mut plan = Vec::new();
    for (folder, name, body) in files() {
        let path = dir.join(folder).join(name);
        let ours = match fs::read_to_string(&path) {
            Ok(now) => now == body || written.get(name).and_then(Value::as_str) == Some(now.as_str()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        if ours {
            written.insert(name.into(), json!(body));
            plan.push((path, body));
        } else {
            lines.push(format!("kept your own {}, Wisply did not touch it", path.display()));
        }
    }
    state.insert("agents".into(), Value::Object(written));
    model_lock::add_hooks(&mut map, &client())?;
    claude_env::save(&state_file, state)?;
    for (path, body) in plan {
        write(&path, &body)?;
    }
    for (key, value) in SETTINGS {
        map.insert(key.into(), json!(value));
    }
    let notes = warnings(&map);
    claude_env::save(file, map)?;
    lines.insert(
        0,
        format!(
            "models = on in {}: Sonnet codes, Opus advises, Haiku searches, hard tasks go to the opus-hard agent\n\
             /model is locked to Sonnet, /one-time-model unlocks one session. undo: wisply config models off",
            file.display()
        ),
    );
    lines.extend(notes);
    Ok(lines.join("\n"))
}

fn off(file: &Path) -> Result<String, String> {
    let dir = folder(file);
    let state_file = dir.join(BEFORE);
    if !state_file.is_file() {
        return Ok("models = off already, nothing changed".into());
    }
    let state = claude_env::load(&state_file)?;
    let mut map = claude_env::load(file)?;
    let mut lines = vec!["models = off, your settings from before are back".to_string()];
    for (key, ours) in SETTINGS {
        if map.get(key).and_then(Value::as_str) != Some(ours) {
            lines.push(format!("kept {key} = {}, it changed since", text(map.get(key))));
            continue;
        }
        match state.get("settings").and_then(|s| s.get(key)) {
            Some(Value::Null) | None => {
                map.shift_remove(key);
            }
            Some(before) => {
                map.insert(key.into(), before.clone());
            }
        }
    }
    model_lock::remove_hooks(&mut map);
    claude_env::save(file, map)?;
    for (folder, name, _) in files() {
        let Some(body) = state.get("agents").and_then(|a| a.get(name)).and_then(Value::as_str) else { continue };
        let path = dir.join(folder).join(name);
        match fs::read_to_string(&path) {
            Ok(now) if now == body => remove(&path)?,
            Ok(_) => lines.push(format!("kept {}, you edited it", path.display())),
            Err(_) => {}
        }
    }
    remove(&state_file)?;
    Ok(lines.join("\n"))
}

fn status(file: &Path) -> Result<String, String> {
    let map = claude_env::load(file)?;
    let dir = folder(file);
    if !dir.join(BEFORE).is_file() {
        return Ok(format!(
            "models = off (model {}, advisor {}). turn on: wisply config models on",
            text(map.get("model")),
            text(map.get("advisorModel"))
        ));
    }
    let mut changed: Vec<String> = SETTINGS
        .iter()
        .filter(|(k, v)| map.get(*k).and_then(Value::as_str) != Some(*v))
        .map(|(k, _)| format!("{k} is {} now", text(map.get(*k))))
        .collect();
    for (folder, name, _) in files() {
        if !dir.join(folder).join(name).is_file() {
            changed.push(format!("{folder}/{name} is missing"));
        }
    }
    if !model_lock::present(&map) {
        changed.push("the model lock hooks are missing".to_string());
    }
    let mut lines = vec![if changed.is_empty() {
        "models = on (Sonnet codes and is locked, Opus advises, Haiku searches, Opus takes hard tasks)
         /one-time-model unlocks /model for one session"
            .to_string()
    } else {
        format!("models = partly on: {}. set it again: wisply config models on", changed.join(", "))
    }];
    lines.extend(warnings(&map));
    Ok(lines.join("\n"))
}

pub fn hook(file: &Path) -> ExitCode {
    model_lock::hook(file, &folder(file).join(BEFORE))
}

pub fn command(file: &Path, args: &[String]) -> Result<String, String> {
    match args.first().map(|a| a.to_lowercase()).as_deref() {
        None => status(file),
        Some("on") => on(file),
        Some("off") => off(file),
        Some("once") => model_lock::free(&folder(file).join(BEFORE), args.get(1).map_or("", String::as_str)),
        Some(other) => Err(format!("'{other}' is not on or off, use wisply config models on")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lt-models-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(file: &Path, word: &str) -> String {
        command(file, &[word.into()]).unwrap()
    }

    #[test]
    fn on_then_off_brings_back_what_was_there() {
        let dir = scratch("round");
        let file = dir.join("settings.json");
        fs::write(&file, r#"{"model":"opus","env":{"A":"1"},"z":1}"#).unwrap();
        assert!(command(&file, &[]).unwrap().starts_with("models = off (model opus, advisor not set)"));
        assert!(run(&file, "on").starts_with("models = on"));
        assert!(run(&file, "on").starts_with("models = on"));
        let map = claude_env::load(&file).unwrap();
        assert_eq!(
            (&map["model"], &map["advisorModel"], &map["env"]["A"]),
            (&json!("sonnet"), &json!("opus"), &json!("1"))
        );
        assert!(!map["env"].as_object().unwrap().contains_key(FORCE));
        assert!(model_lock::present(&map) && dir.join("commands/one-time-model.md").is_file());
        assert!(fs::read_to_string(dir.join("agents/Explore.md")).unwrap().contains("model: haiku"));
        assert!(fs::read_to_string(dir.join("agents/opus-hard.md")).unwrap().contains("model: opus"));
        assert!(command(&file, &[]).unwrap().starts_with("models = on"));
        run(&file, "off");
        let map = claude_env::load(&file).unwrap();
        assert_eq!(map["model"], "opus");
        assert!(!map.contains_key("advisorModel"));
        assert_eq!(map["z"], 1);
        assert!(!dir.join("agents/Explore.md").exists() && !dir.join("agents/opus-hard.md").exists());
        assert!(!dir.join("commands/one-time-model.md").exists() && !map.contains_key("hooks"));
        assert!(!dir.join(BEFORE).exists());
        assert!(run(&file, "off").contains("nothing changed"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn own_files_and_later_changes_are_never_overwritten() {
        let dir = scratch("own");
        let file = dir.join("settings.json");
        fs::create_dir_all(dir.join("agents")).unwrap();
        fs::write(dir.join("agents/Explore.md"), "mine").unwrap();
        fs::write(&file, format!(r#"{{"env":{{"{FORCE}":"1"}}}}"#)).unwrap();
        let said = run(&file, "on");
        assert!(said.contains("kept your own") && said.contains(FORCE), "{said}");
        let mut map = claude_env::load(&file).unwrap();
        map.insert("model".into(), json!("haiku"));
        claude_env::save(&file, map).unwrap();
        fs::write(dir.join("agents/opus-hard.md"), "edited").unwrap();
        assert!(command(&file, &[]).unwrap().contains("partly on: model is haiku now"));
        let said = run(&file, "off");
        assert!(said.contains("kept model = haiku") && said.contains("you edited it"), "{said}");
        assert_eq!(fs::read_to_string(dir.join("agents/Explore.md")).unwrap(), "mine");
        assert_eq!(fs::read_to_string(dir.join("agents/opus-hard.md")).unwrap(), "edited");
        assert!(!claude_env::load(&file).unwrap().contains_key("advisorModel"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_blocked_agent_tool_is_said_and_left_alone() {
        let dir = scratch("deny");
        let file = dir.join("settings.json");
        fs::write(&file, r#"{"permissions":{"deny":["Artifact","Agent"]}}"#).unwrap();
        assert!(run(&file, "on").contains("blocks the Agent tool"));
        assert!(command(&file, &[]).unwrap().contains("blocks the Agent tool"));
        assert_eq!(claude_env::load(&file).unwrap()["permissions"]["deny"], json!(["Artifact", "Agent"]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_file_or_word_changes_nothing() {
        let dir = scratch("broken");
        let file = dir.join("settings.json");
        fs::write(&file, "[1]").unwrap();
        assert!(command(&file, &["on".into()]).is_err());
        assert!(!dir.join("agents").exists() && !dir.join(BEFORE).exists());
        assert!(command(&file, &["maybe".into()]).is_err());
        assert!(command(&dir.join("nope").join("settings.json"), &["on".into()]).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
