use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::place::copy_skill;

pub const NAMES: &[&str] = &[
    "antigravity",
    "bionic",
    "claude-desktop",
    "cline",
    "codex",
    "cursor",
    "gemini",
    "lmstudio",
    "roo",
    "vscode",
    "windsurf",
    "zed",
];

fn app_data(home: &Path) -> PathBuf {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData").join("Roaming"))
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"))
    }
}

pub fn config_file(name: &str) -> Option<PathBuf> {
    let home = wisply_proto::user_dir();
    let app = app_data(&home);
    let vsext = app.join("Code").join("User").join("globalStorage");
    let zed = if cfg!(windows) {
        app.join("Zed")
    } else if cfg!(target_os = "macos") {
        home.join(".config").join("zed")
    } else {
        app.join("zed")
    };
    Some(match name {
        "antigravity" => home.join(".gemini").join("config").join("mcp_config.json"),
        "claude-desktop" => app.join("Claude").join("claude_desktop_config.json"),
        "cline" => vsext.join("saoudrizwan.claude-dev").join("settings").join("cline_mcp_settings.json"),
        "codex" => home.join(".codex").join("config.toml"),
        "cursor" => home.join(".cursor").join("mcp.json"),
        "gemini" => home.join(".gemini").join("settings.json"),
        "lmstudio" | "bionic" => home.join(".lmstudio").join("mcp.json"),
        "roo" => vsext.join("rooveterinaryinc.roo-cline").join("settings").join("mcp_settings.json"),
        "vscode" => app.join("Code").join("User").join("mcp.json"),
        "windsurf" => home.join(".codeium").join("windsurf").join("mcp_config.json"),
        "zed" => zed.join("settings.json"),
        _ => return None,
    })
}

fn on_path(name: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    let suffixes: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::split_paths(&path).any(|dir| suffixes.iter().any(|s| dir.join(format!("{name}{s}")).is_file()))
}

/// The folder (or program) that shows an AI app is installed, so setup adds Wisply only where it is used.
fn present(name: &str) -> bool {
    let home = wisply_proto::user_dir();
    let Some(file) = config_file(name) else { return false };
    let dir = |p: &Path| p.is_dir();
    match name {
        "antigravity" => dir(&home.join(".gemini").join("antigravity")),
        "gemini" => file.is_file() || on_path("gemini"),
        "codex" => dir(&home.join(".codex")) || on_path("codex"),
        "cline" | "roo" => file.parent().and_then(Path::parent).is_some_and(dir),
        "bionic" => false,
        // Zed's settings.json often has comments that merge_json cannot keep; then it stays `wisply install zed`.
        "zed" => {
            file.parent().is_some_and(dir)
                && fs::read_to_string(&file).map_or(true, |t| serde_json::from_str::<Value>(&t).is_ok())
        }
        _ => file.parent().is_some_and(dir),
    }
}

/// The AI apps on this computer that setup adds the Wisply MCP server to (bionic shares LM Studio's file).
pub fn found() -> Vec<&'static str> {
    NAMES.iter().copied().filter(|n| present(n)).collect()
}

/// How an AI app stands to Wisply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    In,
    /// Its entry starts a program that is gone.
    Dead,
    Out,
    /// Its settings cannot be read, so nobody can say.
    Unread,
}

fn servers_key(name: &str) -> &'static str {
    match name {
        "vscode" => "servers",
        "zed" => "context_servers",
        _ => "mcpServers",
    }
}

fn link_of(name: &str, text: &str) -> Link {
    if text.trim().is_empty() {
        return Link::Out;
    }
    let command = if name == "codex" {
        let Ok(all) = text.parse::<toml::Table>() else { return Link::Unread };
        let entry = all.get("mcp_servers").and_then(|s| s.get("wisply"));
        entry.map(|e| e.get("command").and_then(toml::Value::as_str).unwrap_or("").to_string())
    } else {
        let Ok(all) = serde_json::from_str::<Value>(text) else { return Link::Unread };
        let entry = all.get(servers_key(name)).and_then(|s| s.get("wisply"));
        entry.map(|e| e.get("command").and_then(Value::as_str).unwrap_or("").to_string())
    };
    match command {
        None => Link::Out,
        Some(exe) if Path::new(&exe).is_absolute() && !Path::new(&exe).is_file() => Link::Dead,
        Some(_) => Link::In,
    }
}

pub fn link(name: &str) -> Link {
    let text = config_file(name).and_then(|file| fs::read_to_string(file).ok()).unwrap_or_default();
    match link_of(name, &text) {
        // The Wisply plugin for Codex brings the tools as well.
        Link::Out if name == "codex" && !crate::update::codex_markets(&text).is_empty() => Link::In,
        link => link,
    }
}

/// Every file `install` writes for an app, so setup can copy them first.
pub fn files(name: &str) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = config_file(name).into_iter().collect();
    if name == "antigravity" {
        list.push(wisply_proto::user_dir().join(".gemini").join("antigravity").join("mcp_config.json"));
    }
    list
}

/// An entry from the time Wisply was called Lighting: same program, so the app would load the tools twice.
fn old_lighting(entry: &Value) -> bool {
    entry.get("command").and_then(Value::as_str).is_some_and(|c| c.to_lowercase().contains("lighting"))
}

fn entry(exe: &Path) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("command".into(), json!(exe.display().to_string()));
    m.insert("args".into(), json!(["mcp"]));
    m
}

fn eol_of(path: &Path) -> &'static str {
    if fs::read(path).is_ok_and(|b| b.windows(2).any(|w| w == b"\r\n")) { "\r\n" } else { "\n" }
}

pub fn merge_json(path: &Path, key: &str, value: Map<String, Value>) -> io::Result<()> {
    let mut data = match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => json!({}),
        Ok(text) => serde_json::from_str::<Value>(&text).ok().filter(Value::is_object).ok_or_else(|| {
            io::Error::other(format!("{} is not valid JSON, fix it or add the server by hand", path.display()))
        })?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e),
    };
    if !data[key].is_object() {
        data[key] = json!({});
    }
    data[key]["wisply"] = Value::Object(value);
    if let Some(servers) = data[key].as_object_mut()
        && servers.get("lighting").is_some_and(old_lighting)
    {
        servers.remove("lighting");
    }
    let eol = eol_of(path);
    let text = serde_json::to_string_pretty(&data).map_err(io::Error::other)?.replace('\n', eol);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    wisply_core::save(path, text)
}

pub fn merge_toml(path: &Path, exe: &Path) -> io::Result<()> {
    let exe = exe.display().to_string().replace('\\', "\\\\");
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let eol = eol_of(path);
    let mut blocks: Vec<Vec<&str>> = vec![Vec::new()];
    for line in text.lines() {
        if line.starts_with('[') {
            blocks.push(Vec::new());
        }
        if let Some(block) = blocks.last_mut() {
            block.push(line);
        }
    }
    let table = |b: &[&str], name: &str| {
        b.first().is_some_and(|h| {
            let h = h.trim_end();
            h == format!("[mcp_servers.{name}]") || h.starts_with(&format!("[mcp_servers.{name}."))
        })
    };
    let lighting = blocks.iter().any(|b| {
        b.first().is_some_and(|h| h.trim_end() == "[mcp_servers.lighting]")
            && b[1..].iter().any(|l| l.trim_start().starts_with("command") && l.to_lowercase().contains("lighting"))
    });
    let kept: Vec<&str> = blocks
        .iter()
        .filter(|b| !table(b, "wisply") && !(lighting && table(b, "lighting")))
        .flat_map(|b| b.iter().copied())
        .collect();
    let rest = kept.join("\n").trim_end().to_string();
    let block = format!("[mcp_servers.wisply]\ncommand = \"{exe}\"\nargs = [\"mcp\"]\n");
    let out = if rest.is_empty() { block } else { format!("{rest}\n\n{block}") };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    wisply_core::save(path, out.replace('\n', eol))
}

fn gemini_skills(home: &Path) -> [PathBuf; 4] {
    let g = home.join(".gemini");
    [
        g.join("skills").join("wisply"),
        g.join("antigravity").join("global_skills").join("wisply"),
        g.join("antigravity").join("skills").join("wisply"),
        g.join("antigravity-cli").join("skills").join("wisply"),
    ]
}

pub fn refresh_skills(root: Option<&Path>) {
    let home = wisply_proto::user_dir();
    let bionic = home.join(".lmstudio").join("skills").join("wisply");
    for dst in std::iter::once(bionic).chain(gemini_skills(&home)) {
        if dst.exists() {
            let _ = copy_skill(root, &dst);
        }
    }
}

pub fn install(name: &str, exe: &Path, root: Option<&Path>) -> io::Result<()> {
    let home = wisply_proto::user_dir();
    let path = config_file(name).ok_or_else(|| {
        io::Error::other(format!("unknown AI app '{name}' -> try: wisply install <{}>", NAMES.join("|")))
    })?;
    let base = entry(exe);
    match name {
        "codex" => merge_toml(&path, exe),
        "cline" => {
            let mut e = base;
            e.insert("disabled".into(), json!(false));
            merge_json(&path, "mcpServers", e)
        }
        "vscode" => {
            let mut e = base;
            e.insert("type".into(), json!("stdio"));
            merge_json(&path, "servers", e)
        }
        "zed" => {
            let mut e = base;
            e.insert("source".into(), json!("custom"));
            merge_json(&path, "context_servers", e)
        }
        "lmstudio" | "bionic" => {
            merge_json(&path, "mcpServers", base)?;
            copy_skill(root, &home.join(".lmstudio").join("skills").join("wisply"))
        }
        "antigravity" => {
            merge_json(&path, "mcpServers", base.clone())?;
            let old = home.join(".gemini").join("antigravity").join("mcp_config.json");
            if old.exists() {
                merge_json(&old, "mcpServers", base)?;
            }
            let [first, rest @ ..] = gemini_skills(&home);
            copy_skill(root, &first)?;
            for p in rest.iter().filter(|p| p.parent().and_then(Path::parent).is_some_and(Path::exists)) {
                copy_skill(root, p)?;
            }
            Ok(())
        }
        _ => merge_json(&path, "mcpServers", base),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_in_out_or_starts_a_program_that_is_gone() {
        let here = std::env::current_exe().unwrap().display().to_string();
        let entry = |key: &str, exe: &str| json!({key: {"wisply": {"command": exe}}}).to_string();
        let gone = if cfg!(windows) { r"C:\gone\wisply.exe" } else { "/gone/wisply" };
        assert_eq!(link_of("cursor", &entry("mcpServers", &here)), Link::In);
        assert_eq!(link_of("cursor", &entry("mcpServers", "wisply")), Link::In);
        assert_eq!(link_of("vscode", &entry("servers", gone)), Link::Dead);
        assert_eq!(link_of("zed", &entry("mcpServers", &here)), Link::Out);
        assert_eq!((link_of("cursor", ""), link_of("cursor", "{oops")), (Link::Out, Link::Unread));
        let toml = |exe: &str| format!("[mcp_servers.wisply]\ncommand = '{exe}'\n");
        assert_eq!(link_of("codex", &toml(&here)), Link::In);
        assert_eq!(link_of("codex", &toml(gone)), Link::Dead);
        assert_eq!(link_of("codex", "model = 'x'\n"), Link::Out);
    }

    #[test]
    fn mcp_entries_merge_into_existing_files_and_keep_line_endings() {
        let dir = std::env::temp_dir().join(format!("lt-agents-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let exe = Path::new(r"C:\x\wisply.exe");
        let json_file = dir.join("mcp.json");
        fs::write(&json_file, "{\r\n  \"theme\": \"dark\",\r\n  \"mcpServers\": {\"other\": {}}\r\n}").unwrap();
        merge_json(&json_file, "mcpServers", entry(exe)).unwrap();
        let text = fs::read_to_string(&json_file).unwrap();
        assert!(text.contains("\r\n") && !text.replace("\r\n", "").contains('\n'));
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["other"], json!({}));
        assert_eq!(v["mcpServers"]["wisply"]["args"], json!(["mcp"]));
        fs::write(&json_file, "{oops").unwrap();
        assert!(merge_json(&json_file, "mcpServers", entry(exe)).unwrap_err().to_string().contains("not valid JSON"));
        let toml = dir.join("config.toml");
        fs::write(&toml, "model = \"x\"\n\n[mcp_servers.wisply]\ncommand = \"old\"\nargs = []\n\n[other]\na = 1\n")
            .unwrap();
        merge_toml(&toml, exe).unwrap();
        merge_toml(&toml, exe).unwrap();
        let text = fs::read_to_string(&toml).unwrap();
        assert_eq!(text.matches("[mcp_servers.wisply]").count(), 1);
        assert!(
            text.contains("[other]\na = 1")
                && !text.contains("\"old\"")
                && text.contains(r#"command = "C:\\x\\wisply.exe""#)
        );
        let old = "[mcp_servers.lighting]\ncommand = 'C:/u/.lighting/bin/lighting.exe'\nargs = [\"mcp\"]\n\n\
                   [mcp_servers.lighting.env]\nA = '1'\n\n[mcp_servers.node]\ncommand = 'node'\n";
        fs::write(&toml, old).unwrap();
        merge_toml(&toml, exe).unwrap();
        let text = fs::read_to_string(&toml).unwrap();
        assert!(!text.contains("lighting") && text.contains("[mcp_servers.node]\ncommand = 'node'"), "{text}");
        assert!(text.contains("[mcp_servers.wisply]"), "{text}");
        let named = "[mcp_servers.lighting]\ncommand = 'other.exe'\n";
        fs::write(&toml, named).unwrap();
        merge_toml(&toml, exe).unwrap();
        assert!(fs::read_to_string(&toml).unwrap().contains("command = 'other.exe'"));
        fs::write(&json_file, r#"{"mcpServers":{"lighting":{"command":"C:/u/.lighting/bin/lighting.exe"},"x":{}}}"#)
            .unwrap();
        merge_json(&json_file, "mcpServers", entry(exe)).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&json_file).unwrap()).unwrap();
        assert!(v["mcpServers"]["lighting"].is_null() && v["mcpServers"]["x"].is_object());
        assert!(!found().contains(&"bionic") && found().iter().all(|n| NAMES.contains(n)));
        assert!(config_file("nope").is_none() && NAMES.iter().all(|n| config_file(n).is_some()));
        let _ = fs::remove_dir_all(&dir);
    }
}
