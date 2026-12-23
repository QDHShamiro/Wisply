//! What Wisply up to 6 wrote into the Claude settings: the base URL of its relay and the entry "Wisply Auto" in `/model`.

use std::path::Path;

use serde_json::{Map, Value};

use super::{BASE, MODEL};
use crate::setup::claude_env;

pub fn points_at(file: &Path, url: &str) -> bool {
    claude_env::load(file).is_ok_and(|map| {
        map.get("env").and_then(|e| e.get(BASE)).and_then(Value::as_str).is_some_and(|v| v.trim_end_matches('/') == url)
    })
}

fn drop_entry(map: &mut Map<String, Value>) {
    if let Some(options) = map.get_mut("modelPicker").and_then(|p| p.get_mut("options")).and_then(Value::as_array_mut) {
        options.retain(|o| o["model"].as_str() != Some(MODEL));
    }
    if let Some(allowed) = map.get_mut("availableModels").and_then(Value::as_array_mut) {
        allowed.retain(|m| m.as_str() != Some(MODEL));
    }
    if let Some(Value::Object(picker)) = map.get_mut("modelPicker")
        && picker.get("options").and_then(Value::as_array).is_some_and(Vec::is_empty)
    {
        picker.shift_remove("options");
    }
    if map.get("modelPicker").and_then(Value::as_object).is_some_and(Map::is_empty) {
        map.shift_remove("modelPicker");
    }
}

/// Takes the base URL, the entry and a default model `wisply-auto` out; `restore` is the user's own base URL from
/// before Wisply Auto, if there was one.
pub fn off(file: &Path, url: &str, restore: &str) -> Result<bool, String> {
    if !file.is_file() {
        return Ok(false);
    }
    let mut map = claude_env::load(file)?;
    let before = map.clone();
    if let Some(Value::Object(env)) = map.get_mut("env")
        && env.get(BASE).and_then(Value::as_str).is_some_and(|v| v.trim_end_matches('/') == url)
    {
        if restore.is_empty() {
            env.shift_remove(BASE);
        } else {
            env.insert(BASE.into(), Value::String(restore.into()));
        }
    }
    drop_entry(&mut map);
    if map.get("model").and_then(Value::as_str).is_some_and(|m| m.trim().eq_ignore_ascii_case(MODEL)) {
        map.shift_remove("model");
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
    use std::fs;

    use serde_json::json;

    use super::*;

    const URL: &str = "http://127.0.0.1:47851";

    fn left(tag: &str, before: Value, restore: &str) -> (bool, Value) {
        let dir = std::env::temp_dir().join(format!("wisply-partset-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        fs::write(&file, before.to_string()).unwrap();
        let changed = off(&file, URL, restore).unwrap();
        assert!(!points_at(&file, URL));
        let after = Value::Object(claude_env::load(&file).unwrap());
        let _ = fs::remove_dir_all(&dir);
        (changed, after)
    }

    #[test]
    fn everything_of_wisply_auto_goes_and_the_rest_stays() {
        let before = json!({"model": "wisply-auto", "availableModels": ["opus", MODEL], "env": {"A": "1", BASE: URL},
            "modelPicker": {"options": [{"model": "mine", "label": "Mine"}, {"model": MODEL, "label": "Wisply Auto"}]}});
        let after = json!({"availableModels": ["opus"], "env": {"A": "1"},
            "modelPicker": {"options": [{"model": "mine", "label": "Mine"}]}});
        assert_eq!(left("all", before, ""), (true, after));
        assert_eq!(left("slash", json!({"env": {BASE: format!("{URL}/")}}), ""), (true, json!({})));
    }

    #[test]
    fn a_base_url_of_the_users_own_comes_back() {
        let own = json!({"env": {BASE: "https://proxy.example"}});
        assert_eq!(left("own", json!({"env": {BASE: URL}}), "https://proxy.example"), (true, own.clone()));
        assert_eq!(left("foreign", own.clone(), ""), (false, own));
        assert_eq!(left("model", json!({"model": "opus"}), ""), (false, json!({"model": "opus"})));
    }
}
