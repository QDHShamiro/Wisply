//! Wisply Auto in the Claude settings: the entry "Wisply Auto" in `/model` and the base URL that sends Claude Code
//! through the local Weiche. Both are ours only while the base URL is exactly `url`; a base URL of the user's own is
//! handed back to the caller so the Weiche can pass its requests on to it.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::claude_env;

pub const MODEL: &str = "wisply-auto";
/// The entry for Ember: the whole session on the local model behind the relay.
pub const EMBER: &str = "ember";
const BASE: &str = "ANTHROPIC_BASE_URL";

fn entry() -> Value {
    json!({
        "model": MODEL,
        "label": "Wisply Auto",
        "description": "Wisply picks Haiku, Sonnet or Opus and the effort (low to xhigh, never max) for each task",
        "behavesAs": "sonnet"
    })
}

fn ember_entry() -> Value {
    json!({
        "model": EMBER,
        "label": "Ember",
        "description": "Your own model on this PC: free and private, no Claude usage, slower; Wisply starts and stops it",
        "behavesAs": "sonnet"
    })
}

fn ours(model: Option<&str>) -> bool {
    matches!(model, Some(MODEL | EMBER))
}

fn is_entry(v: &Value) -> bool {
    ours(v["model"].as_str())
}

/// Claude Code compacts the chat before it outgrows the local model's window.
fn set_window(map: &mut Map<String, Value>, window: Option<u64>) {
    let settings = map.entry("modelSettings").or_insert_with(|| json!({}));
    let Value::Object(settings) = settings else { return };
    match window {
        Some(w) => {
            let own = settings.entry(EMBER).or_insert_with(|| json!({}));
            if let Value::Object(own) = own {
                own.insert("autoCompactWindow".into(), json!(w));
            }
        }
        None => {
            settings.shift_remove(EMBER);
        }
    }
    if settings.is_empty() {
        map.shift_remove("modelSettings");
    }
}

fn list<'a>(map: &'a mut Map<String, Value>, key: &str) -> Option<&'a mut Vec<Value>> {
    match map.get_mut(key) {
        Some(Value::Array(a)) => Some(a),
        _ => None,
    }
}

/// Takes our entries out of the lists but leaves the lists themselves, so adding them again keeps the file's order.
fn forget(map: &mut Map<String, Value>) {
    if let Some(options) = map.get_mut("modelPicker").and_then(|p| p.get_mut("options")).and_then(Value::as_array_mut) {
        options.retain(|o| !is_entry(o));
    }
    if let Some(allowed) = list(map, "availableModels") {
        allowed.retain(|m| !ours(m.as_str()));
    }
}

fn drop_entry(map: &mut Map<String, Value>) {
    forget(map);
    if let Some(Value::Object(picker)) = map.get_mut("modelPicker")
        && picker.get("options").and_then(Value::as_array).is_some_and(Vec::is_empty)
    {
        picker.shift_remove("options");
    }
    if map.get("modelPicker").and_then(Value::as_object).is_some_and(Map::is_empty) {
        map.shift_remove("modelPicker");
    }
}

/// Sets the base URL and, when `picker` is true, the `/model` entry (otherwise an old entry goes). `ember` is the
/// window of the local model when the entry "Ember" is wanted. Returns whether the file changed and the base
/// URL of the user's own that was there before, if any.
pub fn on(file: &Path, url: &str, picker: bool, ember: Option<u64>) -> Result<(bool, Option<String>), String> {
    if !file.parent().is_some_and(Path::is_dir) {
        return Ok((false, None));
    }
    let mut map = claude_env::load(file)?;
    let before = map.clone();
    let env = map.entry("env").or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(env) = env else { return Err(format!("env in {} is not an object, left alone", file.display())) };
    let own = env.get(BASE).and_then(Value::as_str).filter(|v| !v.is_empty() && *v != url).map(String::from);
    env.insert(BASE.into(), Value::String(url.into()));
    if picker || ember.is_some() {
        forget(&mut map);
        let shown = map.entry("modelPicker").or_insert_with(|| json!({}));
        let Value::Object(shown) = shown else {
            return Err(format!("modelPicker in {} is not an object", file.display()));
        };
        let options = shown.entry("options").or_insert_with(|| json!([]));
        let wanted: Vec<Value> = [picker.then(entry), ember.map(|_| ember_entry())].into_iter().flatten().collect();
        if let Value::Array(options) = options {
            options.extend(wanted.iter().cloned());
        }
        if let Some(allowed) = list(&mut map, "availableModels") {
            allowed.extend(wanted.iter().filter_map(|e| e["model"].as_str()).map(|m| Value::String(m.into())));
        }
    } else {
        drop_entry(&mut map);
    }
    set_window(&mut map, ember);
    let changed = map != before;
    if changed {
        claude_env::save(file, map)?;
    }
    Ok((changed, own))
}

/// Takes the base URL and the entry out again; `restore` is the user's own base URL from before, if there was one.
pub fn off(file: &Path, url: &str, restore: &str) -> Result<bool, String> {
    if !file.is_file() {
        return Ok(false);
    }
    let mut map = claude_env::load(file)?;
    let before = map.clone();
    if let Some(Value::Object(env)) = map.get_mut("env")
        && env.get(BASE).and_then(Value::as_str) == Some(url)
    {
        if restore.is_empty() {
            env.shift_remove(BASE);
        } else {
            env.insert(BASE.into(), Value::String(restore.into()));
        }
    }
    drop_entry(&mut map);
    if map.get("modelSettings").and_then(|s| s.get(EMBER)).is_some() {
        set_window(&mut map, None);
    }
    if map.get("env").and_then(Value::as_object).is_some_and(Map::is_empty) {
        map.shift_remove("env");
    }
    let changed = map != before;
    if changed {
        claude_env::save(file, map)?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const URL: &str = "http://127.0.0.1:47851";

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("lt-autoset-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("settings.json")
    }

    #[test]
    fn on_adds_the_entry_and_the_url_and_off_gives_the_file_back() {
        let file = scratch("roundtrip");
        let start = json!({"model": "opus", "availableModels": ["opus"], "env": {"A": "1"},
            "modelPicker": {"options": [{"model": "mine", "label": "Mine"}]}});
        fs::write(&file, start.to_string()).unwrap();
        assert_eq!(on(&file, URL, true, None).unwrap(), (true, None));
        assert_eq!(on(&file, URL, true, None).unwrap(), (false, None), "second run changes nothing");
        let map = claude_env::load(&file).unwrap();
        assert_eq!(map["env"][BASE], URL);
        assert_eq!(map["modelPicker"]["options"].as_array().unwrap().len(), 2);
        assert_eq!(map["availableModels"], json!(["opus", MODEL]));
        assert!(off(&file, URL, "").unwrap());
        assert_eq!(Value::Object(claude_env::load(&file).unwrap()), start);
        let _ = fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn without_the_picker_only_the_base_url_is_set() {
        let file = scratch("nopicker");
        fs::write(&file, "{}").unwrap();
        assert!(on(&file, URL, false, None).unwrap().0);
        let map = claude_env::load(&file).unwrap();
        assert_eq!(map["env"][BASE], URL);
        assert!(map.get("modelPicker").is_none());
        assert!(on(&file, URL, true, None).unwrap().0);
        assert!(on(&file, URL, false, None).unwrap().0, "the entry goes again");
        assert!(claude_env::load(&file).unwrap().get("modelPicker").is_none());
        let _ = fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn a_base_url_of_the_users_own_is_reported_and_comes_back() {
        let file = scratch("own");
        fs::write(&file, json!({"env": {BASE: "https://proxy.example"}}).to_string()).unwrap();
        assert_eq!(on(&file, URL, true, None).unwrap(), (true, Some("https://proxy.example".into())));
        assert!(off(&file, URL, "https://proxy.example").unwrap());
        assert_eq!(claude_env::load(&file).unwrap()["env"][BASE], "https://proxy.example");
        let _ = fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn the_ember_entry_comes_with_its_window_and_goes_again() {
        let file = scratch("ember");
        let start =
            json!({"availableModels": ["opus"], "modelSettings": {"claude-opus-5-5": {"effortLevel": "xhigh"}}});
        fs::write(&file, start.to_string()).unwrap();
        assert!(on(&file, URL, true, Some(57_344)).unwrap().0);
        assert!(!on(&file, URL, true, Some(57_344)).unwrap().0, "second run changes nothing");
        let map = claude_env::load(&file).unwrap();
        let models: Vec<&str> =
            map["modelPicker"]["options"].as_array().unwrap().iter().filter_map(|o| o["model"].as_str()).collect();
        assert_eq!(models, [MODEL, EMBER]);
        assert_eq!(map["availableModels"], json!(["opus", MODEL, EMBER]));
        assert_eq!(map["modelSettings"][EMBER]["autoCompactWindow"], 57_344);
        assert!(on(&file, URL, true, None).unwrap().0, "ember off takes its entry and window away");
        let map = claude_env::load(&file).unwrap();
        assert_eq!(map["modelPicker"]["options"].as_array().unwrap().len(), 1);
        assert!(map["modelSettings"].get(EMBER).is_none());
        assert!(off(&file, URL, "").unwrap());
        assert_eq!(Value::Object(claude_env::load(&file).unwrap()), start);
        let _ = fs::remove_dir_all(file.parent().unwrap());
    }

    #[test]
    fn off_leaves_a_foreign_base_url_alone() {
        let file = scratch("foreign");
        fs::write(&file, json!({"env": {BASE: "https://proxy.example"}}).to_string()).unwrap();
        assert!(!off(&file, URL, "").unwrap());
        let _ = fs::remove_dir_all(file.parent().unwrap());
    }
}
