//! The MCP servers of the user inside code mode: `mcp.server.tool({...})`. The tools are listed only when somebody asks,
//! and what they answer stays in the script.

pub mod find;
pub mod link;
mod show;

use std::collections::HashSet;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, TryLockError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use regex::Regex;
use serde_json::{Value, json};

use super::files;
use super::gate::{self, Gate, Rules, Tool};
use find::{Found, Places, Server, State, loose};
use link::{Link, Miss, Wait, locked};

const FOLDER: &str = "mcp-tools";
const FRESH: Duration = Duration::from_secs(24 * 60 * 60);
const FOUND: usize = 8;
const NEAR: usize = 12;
/// How many servers a search starts that were never asked for their tools.
const AT_ONCE: usize = 4;
const LEAVE: Duration = Duration::from_secs(1);

static CALLED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\bmcp(?:\.(\w+)|\[["']([^"'\]]+)["']\])(?:\.(\w+)|\[["']([^"'\]]+)["']\])\s*\("#).expect("called")
});

/// Why a call gave nothing: it failed, or the user has to say yes first.
#[derive(Debug)]
pub enum Stop {
    Fail(String),
    Halt(Gate),
}

impl From<String> for Stop {
    fn from(text: String) -> Stop {
        Stop::Fail(text)
    }
}

#[derive(Clone, Default)]
struct Tools {
    about: String,
    list: Vec<Value>,
}

#[derive(Default)]
struct Slot {
    link: Option<Arc<Link>>,
    tools: Option<Tools>,
    /// Listed by the running server and not taken from the last days.
    live: bool,
}

pub struct Fleet {
    home: PathBuf,
    cwd: PathBuf,
    yes: bool,
    rules: Rules,
    /// What `codemode_allow` holds.
    allow: Vec<String>,
    /// The allow rules of Claude Code.
    granted: Vec<String>,
    servers: Vec<Server>,
    slots: Vec<Mutex<Slot>>,
    over: AtomicBool,
}

/// `sculta`, `notion.search*` or `sculta, notion`.
pub fn allowed(text: &str) -> Vec<String> {
    text.split([',', ';', '\n']).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn listed(allow: &[String], server: &str, tool: &str) -> bool {
    allow.iter().any(|entry| {
        let (of, which) = entry.split_once('.').unwrap_or((entry, "*"));
        (of == "*" || loose(of) == loose(server)) && files::fits(which, tool)
    })
}

fn mine<'a>(tools: &'a Tools, wanted: &str) -> Option<&'a Value> {
    let exact = tools.list.iter().find(|t| show::name(t) == wanted);
    exact.or_else(|| tools.list.iter().find(|t| loose(show::name(t)) == loose(wanted)))
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1).map(str::to_lowercase).collect()
}

impl Fleet {
    pub fn new(home: &Path, places: &Places, rules: Rules, allow: Vec<String>, yes: bool) -> Fleet {
        let Found { servers, granted } = find::servers(places);
        let slots = servers.iter().map(|_| Mutex::default()).collect();
        let (home, cwd) = (home.to_path_buf(), places.cwd.clone());
        Fleet { home, cwd, yes, rules, allow, granted, servers, slots, over: AtomicBool::new(false) }
    }

    fn at(&self, name: &str) -> Result<usize, String> {
        let same = |s: &&Server| loose(&s.name) == loose(name) || loose(&s.id) == loose(name);
        let found = self.servers.iter().find(same).and_then(|s| self.servers.iter().position(|o| o.id == s.id));
        found.ok_or_else(|| {
            let all: Vec<&str> = self.servers.iter().map(|s| s.name.as_str()).collect();
            let all =
                if all.is_empty() { "none is set up".to_string() } else { format!("there are: {}", all.join(", ")) };
            format!("no MCP server is called {name}, {all}")
        })
    }

    fn cache(&self, server: &Server) -> PathBuf {
        let mut hash = DefaultHasher::new();
        format!("{:?}", server.way).hash(&mut hash);
        self.home.join(FOLDER).join(format!("{}-{:016x}.json", find::plain(&server.name, "_-"), hash.finish()))
    }

    fn kept(&self, server: &Server) -> Option<Tools> {
        let v: Value = serde_json::from_str(&fs::read_to_string(self.cache(server)).ok()?).ok()?;
        let age = SystemTime::now().duration_since(UNIX_EPOCH + Duration::from_secs(v["at"].as_u64()?)).ok()?;
        let list = v["tools"].as_array()?.clone();
        (age < FRESH).then(|| Tools { about: v["about"].as_str().unwrap_or("").to_string(), list })
    }

    fn keep(&self, server: &Server, tools: &Tools) {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let text = json!({"at": at, "about": tools.about, "tools": tools.list}).to_string();
        let _ = fs::create_dir_all(self.home.join(FOLDER)).and_then(|()| wisply_core::note(self.cache(server), text));
    }

    /// Whether the user lets this server run from here at all.
    fn open(&self, i: usize, tool: &str) -> Result<(), Stop> {
        let server = &self.servers[i];
        match &server.state {
            State::Shut(why) => Err(Stop::Fail(format!("the MCP server {} cannot be used here: {why}", server.name))),
            State::Off(why) if !self.yes && !listed(&self.allow, &server.name, tool) => Err(Stop::Halt(Gate::Ask {
                what: format!("the MCP server {}", server.name),
                risk: None,
                mark: (*why).to_string(),
            })),
            _ => Ok(()),
        }
    }

    fn judge(&self, i: usize, tool: &str, about: Option<&Value>) -> Gate {
        let server = &self.servers[i];
        let listed = listed(&self.allow, &server.name, tool);
        let notes = about.map(|t| &t["annotations"]);
        let (granted, server, id) = (self.granted.as_slice(), server.name.as_str(), server.id.as_str());
        gate::tool(&self.rules, self.yes, &Tool { server, id, tool, listed, granted, notes })
    }

    fn linked(&self, i: usize, slot: &mut Slot, wait: Wait) -> Result<Arc<Link>, String> {
        if let Some(link) = &slot.link {
            if !link.ended() {
                return Ok(link.clone());
            }
            link.close();
        }
        let server = &self.servers[i];
        let link = Link::open(&server.way, &self.cwd, wait)
            .map_err(|miss| format!("the MCP server {} did not start: {}", server.name, miss.text()))?;
        let link = Arc::new(link);
        slot.link = Some(link.clone());
        Ok(link)
    }

    fn live(&self, i: usize, slot: &mut Slot, wait: Wait) -> Result<Tools, String> {
        let server = &self.servers[i];
        let link = self.linked(i, slot, wait)?;
        let list = link.tools(wait).map_err(|m| format!("{} did not list its tools: {}", server.name, m.text()))?;
        let list = list.into_iter().filter(|t| server.offers(show::name(t))).collect();
        let tools = Tools { about: link.about.clone(), list };
        self.keep(server, &tools);
        (slot.tools, slot.live) = (Some(tools.clone()), true);
        Ok(tools)
    }

    fn tools(&self, i: usize, wait: Wait) -> Result<Tools, String> {
        let mut slot = locked(&self.slots[i]);
        if let Some(tools) = &slot.tools {
            return Ok(tools.clone());
        }
        if let Some(tools) = self.kept(&self.servers[i]) {
            slot.tools = Some(tools.clone());
            return Ok(tools);
        }
        self.live(i, &mut slot, wait)
    }

    fn tool(&self, i: usize, wanted: &str, wait: Wait) -> Result<Value, String> {
        let mut tools = self.tools(i, wait)?;
        if mine(&tools, wanted).is_none() {
            let mut slot = locked(&self.slots[i]);
            if !slot.live {
                tools = self.live(i, &mut slot, wait)?;
            }
        }
        mine(&tools, wanted).cloned().ok_or_else(|| {
            let name = &self.servers[i].name;
            let mut all: Vec<&Value> = tools.list.iter().collect();
            all.sort_by_key(|t| std::cmp::Reverse(show::score("", t, &words(wanted))));
            let all: Vec<&str> = all.into_iter().take(NEAR).map(show::name).collect();
            format!("{name} has no tool {wanted}, it has: {}", all.join(", "))
        })
    }

    fn overview(&self) -> String {
        if self.servers.is_empty() {
            return "no MCP server is set up in Claude Code, Codex, Gemini or Cursor".into();
        }
        let row = |s: &Server| {
            let known = self.kept(s).map_or(String::new(), |t| format!(", {} tools", t.list.len()));
            let state = match &s.state {
                State::On => String::new(),
                State::Off(_) if listed(&self.allow, &s.name, "*") => String::new(),
                State::Off(why) => format!(" - asks first: {why}"),
                State::Shut(why) => format!(" - not from here: {why}"),
            };
            format!("{} ({}{known}){state}", s.name, s.from)
        };
        self.servers.iter().map(row).collect::<Vec<_>>().join("\n")
    }

    fn search(&self, text: &str, wait: Wait) -> String {
        let usable = |i: usize| self.open(i, "*").is_ok();
        let fresh: Vec<usize> =
            (0..self.servers.len()).filter(|i| usable(*i) && self.kept(&self.servers[*i]).is_none()).collect();
        let mut silent = Vec::new();
        for some in fresh.chunks(AT_ONCE) {
            thread::scope(|s| {
                let asked: Vec<_> =
                    some.iter().map(|i| s.spawn(move || Some((*i, self.tools(*i, wait).err()?)))).collect();
                silent.extend(asked.into_iter().filter_map(|t| t.join().ok().flatten()));
            });
        }
        let words = words(text);
        let mut hits = Vec::new();
        for (i, server) in self.servers.iter().enumerate() {
            let known = locked(&self.slots[i]).tools.clone().or_else(|| self.kept(server));
            let asks = if usable(i) { "" } else { " (asks first)" };
            for tool in known.filter(|_| !matches!(server.state, State::Shut(_))).unwrap_or_default().list {
                let score = show::score(&server.name, &tool, &words);
                if score > 0 {
                    hits.push((score, format!("mcp.{}.{}{asks}", code_name(&server.name), show::line(&tool))));
                }
            }
        }
        hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        if hits.is_empty() {
            let why: String = silent.into_iter().map(|(_, why)| why + "\n").collect();
            return format!("no tool fits '{text}'\n{why}{}", self.overview());
        }
        let mut lines: Vec<String> = hits.into_iter().take(FOUND).map(|(_, line)| line).collect();
        if !silent.is_empty() {
            let names: Vec<&str> = silent.iter().map(|(i, _)| self.servers[*i].name.as_str()).collect();
            lines.push(format!("not searched, no answer: {}", names.join(", ")));
        }
        lines.join("\n")
    }

    fn call(&self, i: usize, tool: &Value, given: &[Value], wait: Wait) -> Result<Value, String> {
        let hint = |why: String| format!("{why}\n{}", show::signature(tool));
        let args = show::arguments(tool, given).map_err(hint)?;
        let link = {
            let mut slot = locked(&self.slots[i]);
            self.linked(i, &mut slot, wait)?
        };
        let name = show::name(tool);
        match link.ask("tools/call", json!({"name": name, "arguments": args}), wait) {
            Ok(result) => self.result(name, &result).map_err(hint),
            Err(Miss::Refused(why)) => Err(hint(why)),
            Err(Miss::Lost(why)) => {
                // The next call starts a server that has ended again.
                if link.ended() {
                    locked(&self.slots[i]).link = None;
                }
                Err(format!("{}.{name}: {why}", self.servers[i].name))
            }
        }
    }

    fn saved(&self, tool: &str, data: &str, mime: &str) -> Option<String> {
        let raw = STANDARD.decode(data.split_whitespace().collect::<String>()).ok()?;
        let end = mime.split(';').next().unwrap_or("").rsplit('/').next().unwrap_or("");
        let end = match end {
            "jpeg" => "jpg",
            "svg+xml" => "svg",
            "plain" => "txt",
            e if !e.is_empty() && e.len() < 6 && e.chars().all(|c| c.is_ascii_alphanumeric()) => e,
            _ => "bin",
        };
        let dir = self.home.join("out");
        fs::create_dir_all(&dir).ok()?;
        // Calls run side by side, so the file is taken in the same step that finds its name free.
        for n in 1..1000 {
            let name = if n == 1 { tool.to_string() } else { format!("{n}-{tool}") };
            let path = wisply_core::out_file(&dir, &name, end);
            match fs::File::create_new(&path) {
                Ok(mut file) => return file.write_all(&raw).ok().map(|()| files::shown(&path)),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// Text and data go to the script; pictures and files become paths.
    fn result(&self, tool: &str, result: &Value) -> Result<Value, String> {
        let (mut texts, mut saved) = (Vec::new(), Vec::new());
        for part in result["content"].as_array().into_iter().flatten() {
            let inner = if part["type"] == "resource" { &part["resource"] } else { part };
            let mime = inner["mimeType"].as_str().unwrap_or("");
            if let Some(data) = inner["data"].as_str().or_else(|| inner["blob"].as_str()) {
                match self.saved(tool, data, mime) {
                    Some(path) => saved.push(path),
                    None => texts.push(format!("({tool} sent a file that could not be saved)")),
                }
            } else if let Some(text) = inner["text"].as_str().or_else(|| inner["uri"].as_str()) {
                texts.push(text.to_string());
            }
        }
        let text = texts.join("\n");
        if result["isError"].as_bool() == Some(true) {
            return Err(if text.trim().is_empty() { format!("{tool} failed and gave no reason") } else { text });
        }
        let parsed = || serde_json::from_str::<Value>(&text).ok().filter(|v| v.is_object() || v.is_array());
        let data = result.get("structuredContent").filter(|v| v.is_object()).cloned().or_else(parsed);
        Ok(json!({"data": data, "text": text, "files": saved}))
    }

    /// One call from the script. The text goes back to it as JSON.
    pub fn run(&self, ask: &Value, until: Instant, stop: &AtomicBool) -> Result<(String, usize), Stop> {
        let wait = Wait { until, stop, over: &self.over };
        let text = |key: &str| ask[key].as_str().unwrap_or("");
        let told = |text: String| Ok((json!({"text": text}).to_string(), 0));
        let (server, tool) = (text("server"), text("tool"));
        if server.is_empty() {
            return told(if text("words").is_empty() { self.overview() } else { self.search(text("words"), wait) });
        }
        let i = self.at(server)?;
        self.open(i, if tool.is_empty() { "*" } else { tool })?;
        let Some(given) = ask["given"].as_array() else {
            if !tool.is_empty() {
                return told(show::full(&self.tool(i, tool, wait)?));
            }
            let tools = self.tools(i, wait)?;
            let name = &self.servers[i].name;
            let title =
                format!("{name}: {} tools, called as await mcp.{}.<tool>({{...}})", tools.list.len(), code_name(name));
            return told(show::list(&title, &tools.about, &tools.list.iter().collect::<Vec<_>>()));
        };
        let known = self.tool(i, tool, wait)?;
        match self.judge(i, show::name(&known), Some(&known)) {
            Gate::Pass => {}
            stop => return Err(Stop::Halt(stop)),
        }
        let out = self.call(i, &known, given, wait)?;
        let out = out.to_string();
        let seen = out.chars().count();
        Ok((out, seen))
    }

    /// What the code calls by name, checked before its first step runs.
    pub fn scan(&self, source: &str) -> Gate {
        for (server, tool) in called(source) {
            let Ok(i) = self.at(&server) else { continue };
            if let Err(Stop::Halt(gate)) = self.open(i, &tool) {
                return gate;
            }
            let known = self.kept(&self.servers[i]);
            let about = known.as_ref().and_then(|t| mine(t, &tool));
            let gate = self.judge(i, about.map_or(tool.as_str(), show::name), about);
            // A tool nobody listed yet is judged again when it is called, with what its server says about it.
            if matches!(gate, Gate::Block { .. }) || (about.is_some() && gate != Gate::Pass) {
                return gate;
            }
        }
        Gate::Pass
    }

    /// Starts the servers the code names, so the first call does not wait for them.
    pub fn warm(self: &Arc<Self>, source: &str, until: Instant) {
        let mut started = HashSet::new();
        for (server, tool) in called(source) {
            let Ok(i) = self.at(&server) else { continue };
            if self.open(i, &tool).is_ok() && started.insert(i) {
                let fleet = self.clone();
                thread::spawn(move || {
                    let wait = Wait { until, stop: &fleet.over, over: &fleet.over };
                    let mut slot = locked(&fleet.slots[i]);
                    let _ = fleet.linked(i, &mut slot, wait);
                });
            }
        }
    }

    pub fn close(&self) {
        self.over.store(true, Ordering::Relaxed);
        let until = Instant::now() + LEAVE;
        // One that still starts is not waited for: it ends with this program.
        let mine = |slot: &Mutex<Slot>| loop {
            match slot.try_lock() {
                Ok(mut slot) => return slot.link.take(),
                Err(TryLockError::Poisoned(slot)) => return slot.into_inner().link.take(),
                Err(TryLockError::WouldBlock) if Instant::now() >= until => return None,
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            }
        };
        thread::scope(|s| {
            for slot in &self.slots {
                s.spawn(move || mine(slot).inspect(|link| link.close()));
            }
        });
    }
}

fn called(source: &str) -> Vec<(String, String)> {
    let part = |c: &regex::Captures, a: usize, b: usize| c.get(a).or_else(|| c.get(b)).map(|m| m.as_str().to_string());
    CALLED.captures_iter(source).filter_map(|c| Some((part(&c, 1, 2)?, part(&c, 3, 4)?))).collect()
}

fn code_name(name: &str) -> String {
    let name = find::plain(name, "_");
    if name.starts_with(|c: char| c.is_ascii_digit()) { format!("_{name}") } else { name }
}

#[cfg(test)]
#[path = "servers/tests.rs"]
mod tests;
