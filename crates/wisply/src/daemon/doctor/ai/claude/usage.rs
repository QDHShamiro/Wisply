use std::collections::BTreeSet;

use serde_json::Value;

use super::{Env, Level, Row, clean_name, names_line, read_json, row};

fn count(map: Option<&Value>, key: &str) -> u64 {
    map.and_then(|m| m.get(key)).and_then(|e| e.get("usageCount")).and_then(Value::as_u64).unwrap_or(0)
}

/// Plugins without a single use since they were installed; what their skills cost is said by `wisply lean`.
pub fn rows(env: &Env) -> Vec<Row> {
    let config = read_json(&env.config).unwrap_or(Value::Null);
    let mut enabled: BTreeSet<String> = BTreeSet::new();
    for file in env.settings() {
        let Some(settings) = read_json(&file) else { continue };
        for (key, value) in settings.get("enabledPlugins").and_then(Value::as_object).into_iter().flatten() {
            if value.as_bool() == Some(true) {
                enabled.insert(key.clone());
            } else {
                enabled.remove(key);
            }
        }
    }
    let usage = config.get("pluginUsage");
    let idle: Vec<String> = enabled.iter().filter(|k| clean_name(k) && count(usage, k) == 0).cloned().collect();
    if idle.is_empty() {
        return vec![row(Level::Ok, "plugins", format!("{} enabled plugins, none at zero uses", enabled.len()), "")];
    }
    vec![row(
        Level::Warn,
        "plugins",
        format!(
            "{} of {} enabled plugins at 0 uses since install: {} (passive plugins never count, check before removing)",
            idle.len(),
            enabled.len(),
            names_line(&idle)
        ),
        "set \"enabledPlugins\": {\"<name>@<marketplace>\": false} in ~/.claude/settings.json or run /plugin",
    )]
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn plugins_nobody_used_are_named() {
        let root = std::env::temp_dir().join(format!("lt-cd-usage-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (claude, cwd) = (root.join("claude"), root.join("proj"));
        fs::create_dir_all(&claude).unwrap();
        fs::write(claude.join("settings.json"), r#"{"enabledPlugins":{"a@m":true,"b@m":true,"c@m":false}}"#).unwrap();
        let config = serde_json::json!({"pluginUsage": {"a@m": {"usageCount": 7}, "b@m": {"usageCount": 0}}});
        fs::write(root.join(".claude.json"), config.to_string()).unwrap();
        let found = rows(&Env { user: root.clone(), claude, config: root.join(".claude.json"), cwd });
        assert!(found.len() == 1 && found[0].text.starts_with("1 of 2 enabled plugins at 0 uses since install: b@m ("));
        fs::remove_dir_all(&root).unwrap();
    }
}
