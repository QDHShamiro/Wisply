use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{backup, claude_env};

/// Tools that do what Wisply does; every one of them puts its own tools into each request.
const SAME: [(&str, &str); 7] = [
    ("playwright", "browser"),
    ("puppeteer", "browser"),
    ("browsermcp", "browser"),
    ("browser-use", "browser"),
    ("claude-mem", "memory"),
    ("server-memory", "memory"),
    ("windows-mcp", "desktop"),
];
const ALL: &str = "all";
const PLUGINS: &str = "enabledPlugins";
const DENIED: &str = "deniedMcpServers";
const SERVER_NAME: &str = "serverName";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Double {
    pub name: String,
    pub does: &'static str,
    /// A plugin of Claude Code; otherwise an MCP server.
    plugin: bool,
}

impl Double {
    pub fn shown(&self) -> String {
        format!("{} ({})", self.name, self.does)
    }

    /// The name as one word for the command line.
    pub fn word(&self) -> String {
        if self.name.contains(char::is_whitespace) { format!("\"{}\"", self.name) } else { self.name.clone() }
    }
}

fn does(text: &str) -> Option<&'static str> {
    let text = text.to_lowercase();
    SAME.iter().find(|(word, _)| text.contains(word)).map(|(_, does)| *does)
}

fn server_text(name: &str, server: &Value) -> String {
    let one = |key: &str| server.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let args = server.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    [name.to_string(), one("command"), one("url")]
        .into_iter()
        .chain(args.map(str::to_string))
        .collect::<Vec<_>>()
        .join(" ")
}

fn denied(settings: &Map<String, Value>) -> BTreeSet<&str> {
    let list = settings.get(DENIED).and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|d| d.get(SERVER_NAME)?.as_str()).collect()
}

fn scan(settings: &Map<String, Value>, claude: &Value) -> Vec<Double> {
    let off = denied(settings);
    let on = settings.get(PLUGINS).and_then(Value::as_object).into_iter().flatten().filter(|(_, v)| **v == json!(true));
    let plugins = on.filter_map(|(key, _)| {
        let does = does(key.split('@').next().unwrap_or(key))?;
        Some(Double { name: key.clone(), does, plugin: true })
    });
    let projects = claude.get("projects").and_then(Value::as_object).into_iter().flatten().map(|(_, p)| p);
    let servers = std::iter::once(claude)
        .chain(projects)
        .filter_map(|v| v.get("mcpServers")?.as_object())
        .flatten()
        .filter(|(name, _)| !off.contains(name.as_str()))
        .filter_map(|(name, server)| {
            Some(Double { name: name.clone(), does: does(&server_text(name, server))?, plugin: false })
        });
    plugins.chain(servers).collect::<BTreeSet<_>>().into_iter().collect()
}

/// `.claude.json` holds the MCP servers: in the config folder if one is set, else in the home folder.
fn claude_json(settings: &Path) -> PathBuf {
    let dir = settings.parent().unwrap_or(Path::new(""));
    let own = std::env::var_os("CLAUDE_CONFIG_DIR").is_some_and(|v| !v.is_empty());
    if own { dir } else { dir.parent().unwrap_or(dir) }.join(".claude.json")
}

pub fn found() -> Vec<Double> {
    let file = claude_env::settings_file();
    let settings = claude_env::load(&file).unwrap_or_default();
    let text = fs::read_to_string(claude_json(&file)).unwrap_or_default();
    scan(&settings, &serde_json::from_str(&text).unwrap_or_default())
}

fn switch_off(settings: &mut Map<String, Value>, one: &Double) -> Result<(), String> {
    let odd = |key: &str| format!("{key} in the Claude settings has an unknown form, left alone");
    if one.plugin {
        let plugins = settings.get_mut(PLUGINS).and_then(Value::as_object_mut).ok_or_else(|| odd(PLUGINS))?;
        plugins.insert(one.name.clone(), json!(false));
    } else {
        let list = settings.entry(DENIED).or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| odd(DENIED))?;
        list.push(json!({ SERVER_NAME: one.name }));
    }
    Ok(())
}

fn pick<'a>(found: &'a [Double], word: &str) -> Result<&'a Double, String> {
    let short = |d: &Double| d.name.split('@').next().unwrap_or(&d.name).eq_ignore_ascii_case(word);
    found.iter().find(|d| d.name.eq_ignore_ascii_case(word) || short(d)).ok_or_else(|| {
        let names: Vec<&str> = found.iter().map(|d| d.name.as_str()).collect();
        format!("'{word}' is none of them -> one of: {}", names.join(", "))
    })
}

/// Switches off the tools with these names, `all` of them too, and returns their full names.
pub fn switch(words: &[String]) -> Result<Vec<String>, String> {
    let found = found();
    let picked = if words.iter().any(|w| w == ALL) {
        found.iter().collect()
    } else {
        words.iter().map(|word| pick(&found, word)).collect::<Result<BTreeSet<_>, _>>()?
    };
    let file = claude_env::settings_file();
    let mut settings = claude_env::load(&file)?;
    for one in &picked {
        switch_off(&mut settings, one)?;
    }
    claude_env::save(&file, settings)?;
    Ok(picked.into_iter().map(|d| d.name.clone()).collect())
}

/// `wisply setup --off [names]`: without a name it only lists them.
pub fn command(home: &Path, words: &[String]) -> Result<String, String> {
    let found = found();
    if found.is_empty() {
        return Ok("no other tool here does the same as Wisply".to_string());
    }
    if words.is_empty() {
        let list: Vec<String> = found.iter().map(|d| format!("  {}", d.shown())).collect();
        return Ok(format!(
            "these do the same as Wisply and cost tokens in every request:\n{}\noff: wisply setup --off <names>",
            list.join("\n")
        ));
    }
    let mut snap = backup::Snapshot::take([claude_env::settings_file()]);
    let names = switch(words)?;
    snap.keep(home, &[])?;
    Ok(format!("off from the next session on: {} (back: {})", names.join(", "), backup::UNDO))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> Map<String, Value> {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn plugins_and_servers_with_the_same_job_are_found_once() {
        let mine = settings(
            r#"{"enabledPlugins":{"playwright@official":true,"claude-mem@thedotmack":false,"wisply@wisply":true},
                "deniedMcpServers":[{"serverName":"old-browser"}]}"#,
        );
        let claude = json!({
            "mcpServers": {
                "pw": {"command": "npx", "args": ["-y", "@playwright/mcp@latest"]},
                "old-browser": {"command": "npx", "args": ["@browsermcp/mcp"]},
                "sculta": {"command": "sculta"}
            },
            "projects": {
                "a": {"mcpServers": {"notes": {"command": "npx", "args": ["@modelcontextprotocol/server-memory"]}}},
                "b": {"mcpServers": {"notes": {"command": "npx", "args": ["@modelcontextprotocol/server-memory"]}}}
            }
        });
        let shown: Vec<String> = scan(&mine, &claude).iter().map(Double::shown).collect();
        assert_eq!(shown, ["notes (memory)", "playwright@official (browser)", "pw (browser)"]);
        assert!(scan(&Map::new(), &Value::Null).is_empty());
    }

    #[test]
    fn switching_off_touches_only_the_picked_one() {
        let mut mine = settings(r#"{"model":"opus","enabledPlugins":{"playwright@official":true,"other@x":true}}"#);
        let claude = json!({"mcpServers": {"My Browser": {"url": "http://x/puppeteer"}}});
        let found = scan(&mine, &claude);
        assert_eq!(found[0].word(), "\"My Browser\"");
        switch_off(&mut mine, pick(&found, "Playwright").unwrap()).unwrap();
        switch_off(&mut mine, pick(&found, "my browser").unwrap()).unwrap();
        let want = r#"{"model":"opus","enabledPlugins":{"playwright@official":false,"other@x":true},"deniedMcpServers":[{"serverName":"My Browser"}]}"#;
        assert_eq!(mine, settings(want));
        assert!(scan(&mine, &claude).is_empty());
        assert!(pick(&found, "sculta").unwrap_err().ends_with("one of: My Browser, playwright@official"));
    }
}
