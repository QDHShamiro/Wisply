//! Which MCP servers the user has set up: in Claude Code (this folder, this project, everywhere, plugins), Codex, Gemini
//! and Cursor. Nothing in here starts one.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::super::files;

static VAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\{(?:env:)?([A-Za-z_][A-Za-z0-9_]*)(?::-([^}]*))?\}").expect("var"));
const OWN: [&str; 2] = ["wisply", "lighting"];
const OFF_HERE: &str = "it is turned off in Claude Code for this folder";
const UNSEEN: &str = "this project brings it and the user has not approved it yet (/mcp in Claude Code)";
const DENIED: &str = "the user's settings forbid it (deniedMcpServers)";
const UNLISTED: &str = "it is not on the list of allowed servers (allowedMcpServers)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    Program { command: String, args: Vec<String>, env: Vec<(String, String)> },
    Web { url: String, headers: Vec<(String, String)> },
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    On,
    /// Turned off by the user, so it takes their ok.
    Off(&'static str),
    /// Never runs from here, for this reason.
    Shut(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    /// How the rules of Claude Code call it: `mcp__<id>__<tool>`.
    pub id: String,
    pub from: &'static str,
    pub way: Way,
    pub state: State,
    only: Option<Vec<String>>,
    without: Vec<String>,
}

impl Server {
    pub fn offers(&self, tool: &str) -> bool {
        self.only.as_ref().is_none_or(|only| only.iter().any(|t| t == tool)) && !self.without.iter().any(|t| t == tool)
    }
}

/// The files that say what is set up.
pub struct Places {
    pub claude: PathBuf,
    pub state: PathBuf,
    pub managed: PathBuf,
    pub others: PathBuf,
    pub cwd: PathBuf,
}

impl Places {
    pub fn real(cwd: &Path) -> Places {
        let home = files::user_home().unwrap_or_default();
        let own = env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
        Places {
            state: own.as_ref().unwrap_or(&home).join(".claude.json"),
            claude: own.unwrap_or_else(|| home.join(".claude")),
            managed: managed(),
            others: home,
            cwd: cwd.to_path_buf(),
        }
    }
}

/// The settings a company puts on its PCs.
pub fn managed() -> PathBuf {
    PathBuf::from(if cfg!(windows) {
        "C:/Program Files/ClaudeCode/managed-settings.json"
    } else if cfg!(target_os = "macos") {
        "/Library/Application Support/ClaudeCode/managed-settings.json"
    } else {
        "/etc/claude-code/managed-settings.json"
    })
}

/// A name without the letters that code and rules cannot hold.
pub fn plain(name: &str, keep: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || keep.contains(c) { c } else { '_' }).collect()
}

/// `Roblox_Studio`, `roblox-studio` and `robloxStudio` mean the same.
pub fn loose(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn json(path: &Path) -> Value {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), str::to_string)
}

fn filled(text: &str, root: &str) -> Result<String, String> {
    let mut missing = None;
    let out = VAR.replace_all(text, |c: &regex::Captures| {
        let name = &c[1];
        if name == "CLAUDE_PLUGIN_ROOT" && !root.is_empty() {
            return root.to_string();
        }
        env::var(name)
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| c.get(2).map(|m| m.as_str().to_string()))
            .unwrap_or_else(|| {
                missing = Some(name.to_string());
                String::new()
            })
    });
    let out = out.into_owned();
    missing.map_or(Ok(out), |name| Err(format!("it needs the environment variable {name}, which is not set here")))
}

fn pairs(v: &Value, root: &str) -> Result<Vec<(String, String)>, String> {
    v.as_object().into_iter().flatten().map(|(k, v)| Ok((k.clone(), filled(&text(v), root)?))).collect()
}

fn way(spec: &Value, root: &str) -> Result<Way, String> {
    let direct = |why: &str| Err(format!("{why}, so call its tools directly, without code mode"));
    if let Some(command) = spec["command"].as_str() {
        let args = list(&spec["args"]).iter().map(|a| filled(a, root)).collect::<Result<_, _>>()?;
        return Ok(Way::Program { command: filled(command, root)?, args, env: pairs(&spec["env"], root)? });
    }
    let Some(url) = ["httpUrl", "url", "serverUrl"].iter().find_map(|k| spec[*k].as_str()) else {
        return direct("only the AI program itself can reach it");
    };
    if matches!(spec["type"].as_str(), Some("sse" | "ws" | "sse-ide" | "ws-ide")) {
        return direct("it speaks an older way than HTTP");
    }
    if spec.get("headersHelper").is_some() {
        return direct("it gets its sign-in from a program of its own");
    }
    let url = filled(url, root)?;
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("its address is no web address".into());
    }
    let mut headers = pairs(&spec["headers"], root)?;
    headers.extend(pairs(&spec["http_headers"], root)?);
    let named = |key: &str| env::var(key).map_err(|_| format!("it needs the environment variable {key}"));
    for (name, key) in spec["env_http_headers"].as_object().into_iter().flatten() {
        headers.push((name.clone(), named(&text(key))?));
    }
    if let Some(key) = spec["bearer_token_env_var"].as_str() {
        headers.push(("Authorization".into(), format!("Bearer {}", named(key)?)));
    }
    Ok(Way::Web { url, headers })
}

fn itself(name: &str, spec: &Value) -> bool {
    let command = spec["command"].as_str().unwrap_or("").to_lowercase().replace('\\', "/");
    let file = command.rsplit('/').next().unwrap_or("");
    let file = file.strip_suffix(".exe").unwrap_or(file);
    OWN.contains(&name.to_lowercase().as_str()) || OWN.contains(&file) || command.contains("wisply_client")
}

/// What `deniedMcpServers` and `allowedMcpServers` hold: a name, a command or an address.
fn names(entry: &Value, server: &Server) -> bool {
    if let Some(name) = entry["serverName"].as_str() {
        return name.eq_ignore_ascii_case(&server.name);
    }
    match &server.way {
        Way::Program { command, args, .. } => {
            let want = list(&entry["serverCommand"]);
            want.split_first().is_some_and(|(first, rest)| first == command && rest == args.as_slice())
        }
        Way::Web { url, .. } => entry["serverUrl"].as_str().is_some_and(|p| files::fits(p, url)),
        Way::None => false,
    }
}

#[derive(Default)]
struct Settings {
    denied: Vec<Value>,
    allowed: Option<Vec<Value>>,
    plugins: BTreeMap<String, bool>,
    approved: HashSet<String>,
    all: bool,
    refused: HashSet<String>,
    off: HashSet<String>,
    granted: Vec<String>,
}

impl Settings {
    fn take(&mut self, v: &Value, approves: bool) {
        self.denied.extend(v["deniedMcpServers"].as_array().into_iter().flatten().cloned());
        for (name, on) in v["enabledPlugins"].as_object().into_iter().flatten() {
            self.plugins.insert(name.clone(), on.as_bool() == Some(true));
        }
        self.refused.extend(list(&v["disabledMcpjsonServers"]));
        if approves {
            self.granted.extend(list(&v["permissions"]["allow"]).into_iter().filter(|r| r.starts_with("mcp__")));
            self.approved.extend(list(&v["enabledMcpjsonServers"]));
            self.all |= v["enableAllProjectMcpServers"].as_bool() == Some(true);
        }
    }
}

fn upwards(cwd: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in cwd.ancestors() {
        out.push(dir.to_path_buf());
        if dir.join(".git").exists() {
            break;
        }
    }
    out
}

pub struct Found {
    pub servers: Vec<Server>,
    /// The allow rules for tools of servers.
    pub granted: Vec<String>,
}

struct Search {
    settings: Settings,
    found: Vec<Server>,
}

impl Search {
    /// The first one with a name wins: the places are asked from near to far.
    fn add(&mut self, from: &'static str, servers: &Value, root: &str, plugin: Option<&str>) {
        for (name, spec) in servers.as_object().into_iter().flatten() {
            let known = self.found.iter().any(|s| loose(&s.name) == loose(name));
            if known || loose(name).is_empty() || !spec.is_object() || itself(name, spec) {
                continue;
            }
            let (way, state) = match way(spec, root) {
                Ok(way) => (way, State::On),
                Err(why) => (Way::None, State::Shut(why)),
            };
            let id = plugin.map_or(name.clone(), |p| format!("plugin_{p}_{name}"));
            let only = ["includeTools", "enabled_tools"].iter().find_map(|k| spec.get(*k)).map(list);
            let mut without = list(&spec["excludeTools"]);
            without.extend(list(&spec["disabled_tools"]));
            let mut server = Server { name: name.clone(), id: plain(&id, "_-"), from, way, state, only, without };
            let listed = plugin.map_or(name.clone(), |p| format!("plugin:{p}:{name}"));
            if self.settings.off.contains(&listed) && server.state == State::On {
                server.state = State::Off(OFF_HERE);
            }
            if spec["enabled"].as_bool() == Some(false) && server.state == State::On {
                server.state = State::Off("it is turned off in Codex");
            }
            let denied = self.settings.denied.iter().any(|entry| names(entry, &server));
            let unlisted = self.settings.allowed.as_ref().is_some_and(|l| !l.iter().any(|entry| names(entry, &server)));
            if denied || unlisted {
                server.state = State::Shut(if denied { DENIED } else { UNLISTED }.to_string());
            }
            self.found.push(server);
        }
    }

    fn project(&mut self, file: &Path) {
        let before = self.found.len();
        self.add("this project", &json(file)["mcpServers"], "", None);
        for server in &mut self.found[before..] {
            if self.settings.refused.contains(&server.name) {
                server.state = State::Off(OFF_HERE);
            } else if server.state == State::On && !self.settings.all && !self.settings.approved.contains(&server.name)
            {
                server.state = State::Shut(UNSEEN.into());
            }
        }
    }

    fn plugins(&mut self, claude: &Path) {
        let installed = json(&claude.join("plugins").join("installed_plugins.json"));
        let plugins = installed.get("plugins").unwrap_or(&installed);
        for (key, places) in plugins.as_object().into_iter().flatten() {
            if self.settings.plugins.get(key) != Some(&true) {
                continue;
            }
            let name = key.split('@').next().unwrap_or(key).to_string();
            for root in places.as_array().into_iter().flatten().filter_map(|p| p["installPath"].as_str()) {
                let dir = Path::new(root);
                let bare = |v: Value| if v["mcpServers"].is_object() { v["mcpServers"].clone() } else { v };
                self.add("a plugin", &bare(json(&dir.join(".mcp.json"))), root, Some(&name));
                match &json(&dir.join(".claude-plugin").join("plugin.json"))["mcpServers"] {
                    Value::String(file) => self.add("a plugin", &bare(json(&dir.join(file))), root, Some(&name)),
                    own => self.add("a plugin", own, root, Some(&name)),
                }
            }
        }
    }
}

fn codex(path: &Path) -> Value {
    let doc = std::fs::read_to_string(path).ok().and_then(|t| t.parse::<toml::Value>().ok());
    doc.and_then(|d| serde_json::to_value(d.get("mcp_servers")?).ok()).unwrap_or_default()
}

pub fn servers(p: &Places) -> Found {
    let dirs = upwards(&p.cwd);
    let state = json(&p.state);
    let same = |a: &Path, b: &str| files::shown(a).trim_end_matches('/').eq_ignore_ascii_case(b.trim_end_matches('/'));
    let none = Map::new();
    let projects = state["projects"].as_object().unwrap_or(&none);
    let here = dirs.iter().find_map(|dir| projects.iter().find(|(key, _)| same(dir, &key.replace('\\', "/"))));
    let here = here.map_or(Value::Null, |(_, v)| v.clone());
    let trusted = here["hasTrustDialogAccepted"].as_bool() == Some(true);

    let mut settings = Settings { off: list(&here["disabledMcpServers"]).into_iter().collect(), ..Settings::default() };
    settings.take(&here, true);
    settings.take(&json(&p.claude.join("settings.json")), true);
    for dir in dirs.iter().rev().filter(|d| d.join(".claude") != p.claude) {
        settings.take(&json(&dir.join(".claude").join("settings.json")), false);
        settings.take(&json(&dir.join(".claude").join("settings.local.json")), trusted);
    }
    let company = json(&p.managed);
    settings.take(&company, true);
    settings.allowed = company["allowedMcpServers"].as_array().cloned();

    let mut search = Search { settings, found: Vec::new() };
    search.add("Claude Code, this folder", &here["mcpServers"], "", None);
    for dir in &dirs {
        search.project(&dir.join(".mcp.json"));
    }
    search.add("Claude Code", &state["mcpServers"], "", None);
    search.plugins(&p.claude);
    search.add("Codex", &codex(&p.others.join(".codex").join("config.toml")), "", None);
    search.add("Gemini", &json(&p.others.join(".gemini").join("settings.json"))["mcpServers"], "", None);
    search.add("Cursor", &json(&p.others.join(".cursor").join("mcp.json"))["mcpServers"], "", None);
    Found { servers: search.found, granted: search.settings.granted }
}
