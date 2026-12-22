use super::{Env, Level, Row, read_json, row};

const KEY: &str = "autoCompactWindow";
const ENV_KEY: &str = "CLAUDE_CODE_AUTO_COMPACT_WINDOW";

fn set_window(env: &Env) -> Option<String> {
    let mut seen = Vec::new();
    // In the home folder the user's file and the project's file are the same one.
    let mut files = env.settings().to_vec();
    files.dedup();
    for file in files {
        let Some(v) = read_json(&file) else { continue };
        let place = file.display();
        if let Some(w) = v.get(KEY) {
            seen.push(format!("{KEY} {w} in {place}"));
        }
        if let Some(w) = v.get("env").and_then(|e| e.get(ENV_KEY)) {
            seen.push(format!("env {ENV_KEY} {w} in {place}"));
        }
    }
    (!seen.is_empty()).then(|| seen.join(", "))
}

/// Every place that sets a compact window, because one of them silently wins over the others.
pub fn rows(env: &Env) -> Vec<Row> {
    set_window(env).map(|set| row(Level::Ok, "compact window", format!("set: {set}"), "")).into_iter().collect()
}
