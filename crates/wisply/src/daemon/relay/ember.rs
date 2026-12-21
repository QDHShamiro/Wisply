//! Ember: the big local model behind the relay's `local` provider.
//!
//! With `ember_server` and `ember_model` set, Wisply starts that llama-server on the port of `fallback_local_url`
//! the first time a request wants the local model, and only when enough RAM is free. It stops again after
//! `ember_idle_min` minutes without a request, or as soon as a game runs (unless `wisply fallback local` allowed it),
//! so the model never takes RAM and GPU from a game. Without those two keys nothing changes: a server of the user's own
//! on that port is used as before.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use super::super::config;
use super::super::local::{plan::Prio, state as local_state, sys};
use super::providers::{DEFAULT_LOCAL_CTX, DEFAULT_LOCAL_URL};
use super::state;

/// The `/model` entry that sends a whole Claude Code session to the local model.
pub const MODEL: &str = "ember";
const LOAD_WAIT: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_millis(500);
const WATCH: Duration = Duration::from_secs(20);
const HEALTH_WAIT: Duration = Duration::from_secs(2);
const DEFAULT_IDLE_MIN: u64 = 15;
const DEFAULT_RAM_MB: u64 = 20_000;
const LOG_TAIL: usize = 400;
const DEFAULT_TOOL_CHARS: usize = 1_500;
/// The tools Ember gets besides the ones the chat already used: Claude Code's coding tools.
pub const DEFAULT_TOOLS: &str =
    "Bash,Read,Edit,Write,Glob,Grep,NotebookEdit,WebFetch,WebSearch,Skill,TodoWrite,AskUserQuestion,TaskStop";

/// The "Plus" checklist on top of Claude Code's system prompt: the habits that keep a small model from guessing.
pub const PLUS: &str = "Work like a careful senior engineer:\n\
1. Think first: read the code that matters before you change it, then say your plan in two or three short lines.\n\
2. Fix the cause, not the symptom. Make the smallest change that does it. Never change a test to make it pass.\n\
3. After every change, check it for real: build, run the tests, or look at the result. Never say it works without that proof.\n\
4. When the same check fails twice, stop: list what you know, find the cause, then make the next try.\n\
5. Before you finish, take a second look: reread the request and your change, and fix what is missing or wrong.\n\
6. Answer short, result first.";

struct Server {
    pid: u32,
    used: Instant,
    flights: u32,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
static START: Mutex<()> = Mutex::new(());
static WATCHING: AtomicBool = AtomicBool::new(false);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `http://127.0.0.1:9930/v1/chat/completions` -> `http://127.0.0.1:9930`.
pub fn base_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest.split('/').next().filter(|h| !h.is_empty())?;
    Some(format!("{}://{host}", url.split_once("://")?.0))
}

fn port_of(base: &str) -> Option<u16> {
    base.rsplit_once(':')?.1.parse().ok()
}

/// Splits `ember_args` on spaces; double quotes keep a value with spaces together.
pub fn split_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                any = false;
            }
            c => word.push(c),
        }
    }
    if any || !word.is_empty() {
        out.push(word);
    }
    out
}

fn number(cfg: &Map<String, Value>, key: &str, fallback: u64) -> u64 {
    cfg.get(key)
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
        .filter(|n| *n > 0)
        .unwrap_or(fallback)
}

pub fn local_url(cfg: &Map<String, Value>) -> String {
    let url = config::text(cfg, "fallback_local_url");
    if url.trim().is_empty() { DEFAULT_LOCAL_URL.to_string() } else { url.trim().to_string() }
}

fn healthy(base: &str) -> bool {
    let url = format!("{base}/health");
    ureq::get(&url).config().timeout_global(Some(HEALTH_WAIT)).build().call().is_ok_and(|r| r.status() == 200)
}

/// Both keys set: Wisply runs the local server itself.
pub fn managed(cfg: &Map<String, Value>) -> bool {
    !config::text(cfg, "ember_server").trim().is_empty() && !config::text(cfg, "ember_model").trim().is_empty()
}

/// The Plus checklist goes on top of the system prompt of requests the local model answers.
pub fn plus(req: &Value) -> Value {
    let mut out = req.clone();
    let system = match req.get("system") {
        Some(Value::Array(blocks)) => {
            let mut blocks = blocks.clone();
            blocks.push(serde_json::json!({"type": "text", "text": PLUS}));
            Value::Array(blocks)
        }
        Some(Value::String(text)) if !text.trim().is_empty() => Value::String(format!("{text}\n\n{PLUS}")),
        _ => Value::String(PLUS.to_string()),
    };
    if let Some(map) = out.as_object_mut() {
        map.insert("system".into(), system);
    }
    out
}

/// Claude Code sends every tool it has, all MCP tools too: up to 120k tokens, more than the local model holds and
/// minutes of reading before the first word. Ember keeps the tools in `ember_tools` (`*` at the end of an entry matches
/// a prefix, `*` alone keeps all) and every tool the chat already used or found, and cuts long descriptions at a
/// paragraph. The same tools always give the same text, so llama-server reuses the read prompt on the next turn.
pub fn slim(req: &Value, cfg: &Map<String, Value>) -> Value {
    let Some(tools) = req["tools"].as_array() else { return req.clone() };
    let keep: Vec<String> = config::text(cfg, "ember_tools").split(',').map(|k| k.trim().to_string()).collect();
    let max = cfg.get("ember_tool_chars").and_then(Value::as_u64).map_or(DEFAULT_TOOL_CHARS, |n| n as usize);
    let used = used_tools(req);
    let kept = tools
        .iter()
        .filter(|t| wanted(t["name"].as_str().unwrap_or(""), &used, &keep))
        .map(|t| short_tool(t, max))
        .collect();
    let mut out = req.clone();
    out["tools"] = Value::Array(kept);
    out
}

/// Tools the chat called, found with ToolSearch or forces with `tool_choice`: dropping them would break the chat.
fn used_tools(req: &Value) -> HashSet<String> {
    let mut used: HashSet<String> = req["tool_choice"]["name"].as_str().map(str::to_string).into_iter().collect();
    let blocks = req["messages"].as_array().into_iter().flatten().filter_map(|m| m["content"].as_array()).flatten();
    for block in blocks {
        if block["type"] == "tool_use" {
            used.extend(block["name"].as_str().map(str::to_string));
        }
        for part in block["content"].as_array().into_iter().flatten().filter(|p| p["type"] == "tool_reference") {
            used.extend(part["tool_name"].as_str().map(str::to_string));
        }
    }
    used
}

fn wanted(name: &str, used: &HashSet<String>, keep: &[String]) -> bool {
    used.contains(name)
        || keep.iter().any(|k| match k.strip_suffix('*') {
            Some(prefix) => name.starts_with(prefix),
            None => k == name,
        })
}

fn short_tool(tool: &Value, max: usize) -> Value {
    let mut out = tool.clone();
    if let Some(text) = tool["description"].as_str().filter(|t| t.chars().count() > max) {
        out["description"] = Value::String(cut(text, max));
    }
    out
}

/// The first `max` characters, ended at the last paragraph break in their second half.
fn cut(text: &str, max: usize) -> String {
    let end = text.char_indices().nth(max).map_or(text.len(), |(i, _)| i);
    let head = &text[..end];
    let at = head.rfind("\n\n").filter(|i| *i >= end / 2).unwrap_or(end);
    format!("{}\n...", head[..at].trim_end())
}

/// The reasoning effort for the model's chat template (`reasoning_effort`, as Qwen's templates take it).
/// `ember_effort` "auto" follows Claude Code: thinking off -> off, low -> low, medium and high -> high, more -> xhigh.
/// Empty sends nothing, any other value is sent as it is.
pub fn effort(cfg: &Map<String, Value>, req: &Value) -> Option<String> {
    let set = config::text(cfg, "ember_effort").trim().to_ascii_lowercase();
    match set.as_str() {
        "" => None,
        "auto" => Some(follow(req).to_string()),
        fixed => Some(fixed.to_string()),
    }
}

/// What the chat template gets: Qwen4 reads `reasoning_effort`, Qwen3.x only `enable_thinking`. Both are sent and
/// always agree, so thinking off is off on every model (Qwen4 refuses the two when they disagree).
pub fn template_kwargs(effort: &str) -> Value {
    serde_json::json!({"reasoning_effort": effort, "enable_thinking": effort != "off"})
}

fn follow(req: &Value) -> &'static str {
    if matches!(req["thinking"]["type"].as_str(), None | Some("disabled")) {
        return "off";
    }
    match req["output_config"]["effort"].as_str().unwrap_or("medium") {
        "low" => "low",
        "medium" | "high" => "high",
        _ => "xhigh",
    }
}

/// llama-server takes the model's full window (a million tokens for Qwen4) unless told: that is more RAM than the PC has.
fn with_ctx(mut args: Vec<String>, ctx: u64) -> Vec<String> {
    if !args.iter().any(|a| a == "-c" || a == "--ctx-size" || a.starts_with("--ctx-size=")) {
        args.extend(["-c".to_string(), ctx.to_string()]);
    }
    args
}

fn log_file(home: &Path) -> PathBuf {
    local_state::dir(home).join("ember.log")
}

fn log_tail(home: &Path) -> String {
    let text = std::fs::read_to_string(log_file(home)).unwrap_or_default();
    let start = text.len().saturating_sub(LOG_TAIL);
    let start = (start..text.len()).find(|i| text.is_char_boundary(*i)).unwrap_or(text.len());
    text[start..].split_whitespace().collect::<Vec<_>>().join(" ")
}

/// While this file exists the status line shows "Ember loading".
pub fn loading_mark(home: &Path) -> PathBuf {
    local_state::dir(home).join("ember.loading")
}

/// The loading mark for as long as the server loads, gone on every way out.
struct Loading(PathBuf);

impl Loading {
    fn mark(home: &Path) -> Loading {
        let path = loading_mark(home);
        let _ = std::fs::create_dir_all(local_state::dir(home));
        let _ = std::fs::write(&path, "");
        Loading(path)
    }
}

impl Drop for Loading {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn ours_alive() -> Option<u32> {
    lock(&SERVER).as_ref().map(|s| s.pid).filter(|pid| sys::alive(*pid))
}

/// Makes sure the local server answers. `Ok` also when Wisply does not manage it (then the relay just tries the URL).
pub fn ensure(home: &Path) -> Result<(), String> {
    let cfg = config::load(home);
    let Some(base) = base_of(&local_url(&cfg)) else { return Ok(()) };
    if healthy(&base) {
        touch();
        return Ok(());
    }
    if !managed(&cfg) {
        return Ok(());
    }
    let _gate = lock(&START);
    if healthy(&base) {
        touch();
        return Ok(());
    }
    let pid = match ours_alive() {
        Some(pid) => pid,
        None => start(home, &cfg, &base)?,
    };
    let _loading = Loading::mark(home);
    let until = Instant::now() + LOAD_WAIT;
    while Instant::now() < until {
        if healthy(&base) {
            touch();
            return Ok(());
        }
        if !sys::alive(pid) {
            *lock(&SERVER) = None;
            return Err(format!("the local model stopped while loading: {}", log_tail(home)));
        }
        thread::sleep(POLL);
    }
    Err(format!("the local model did not get ready in {} s", LOAD_WAIT.as_secs()))
}

fn start(home: &Path, cfg: &Map<String, Value>, base: &str) -> Result<u32, String> {
    let need = number(cfg, "ember_ram_mb", DEFAULT_RAM_MB);
    let free = sys::free_mb();
    if free > 0 && free < need {
        return Err(format!(
            "only {:.1} GB RAM free, Ember needs {:.1} GB (close something or lower ember_ram_mb)",
            free as f64 / 1024.0,
            need as f64 / 1024.0
        ));
    }
    let exe = PathBuf::from(config::text(cfg, "ember_server").trim());
    let model = config::text(cfg, "ember_model").trim().to_string();
    let port = port_of(base).ok_or_else(|| format!("no port in {base}"))?;
    let mut args = vec![
        "-m".to_string(),
        model,
        "--host".into(),
        "127.0.0.1".into(),
        "--port".into(),
        port.to_string(),
        "--no-webui".into(),
    ];
    args.extend(split_args(&config::text(cfg, "ember_args")));
    let ctx = cfg.get("fallback_local_ctx").and_then(Value::as_u64).filter(|n| *n > 0).unwrap_or(DEFAULT_LOCAL_CTX);
    let args = with_ctx(args, ctx);
    let dir = exe.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let _ = std::fs::create_dir_all(local_state::dir(home));
    let _ = std::fs::write(log_file(home), "");
    let pid = sys::spawn(&exe, &args, &dir, &log_file(home), Prio::Low)
        .ok_or_else(|| format!("cannot start {}", exe.display()))?;
    *lock(&SERVER) = Some(Server { pid, used: Instant::now(), flights: 0 });
    watch(home);
    Ok(pid)
}

fn touch() {
    if let Some(s) = lock(&SERVER).as_mut() {
        s.used = Instant::now();
    }
}

/// A request is on its way to the local model: the server must not be stopped under it.
pub fn begin() {
    if let Some(s) = lock(&SERVER).as_mut() {
        s.flights += 1;
        s.used = Instant::now();
    }
}

pub fn end() {
    if let Some(s) = lock(&SERVER).as_mut() {
        s.flights = s.flights.saturating_sub(1);
        s.used = Instant::now();
    }
}

#[cfg(not(test))]
fn gaming() -> bool {
    !super::super::game::running().is_empty()
}

#[cfg(test)]
fn gaming() -> bool {
    false
}

/// Whether a running server should stop now: idle too long, or a game runs that was not allowed.
fn should_stop(idle: Duration, idle_max: Duration, flights: u32, game: bool, allowed: bool) -> bool {
    flights == 0 && (idle >= idle_max || (game && !allowed))
}

fn watch(home: &Path) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let home = home.to_path_buf();
    let spawned = thread::Builder::new().name("ember-watch".into()).spawn(move || {
        loop {
            thread::sleep(WATCH);
            let idle_max = Duration::from_secs(number(&config::load(&home), "ember_idle_min", DEFAULT_IDLE_MIN) * 60);
            let mut slot = lock(&SERVER);
            let Some(s) = slot.as_ref() else { break };
            if !sys::alive(s.pid) {
                *slot = None;
                break;
            }
            if should_stop(s.used.elapsed(), idle_max, s.flights, gaming(), state::local_ok()) {
                sys::kill(s.pid);
                *slot = None;
                break;
            }
        }
        WATCHING.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        WATCHING.store(false, Ordering::SeqCst);
    }
}

/// Stops the server Wisply started, if one runs. Returns whether one was stopped.
pub fn stop() -> bool {
    let mut slot = lock(&SERVER);
    let Some(s) = slot.take() else { return false };
    sys::kill(s.pid);
    true
}

pub fn status(home: &Path) -> String {
    let cfg = config::load(home);
    let entry = if config::on(&cfg, "ember") { "/model entry on" } else { "/model entry off" };
    if !managed(&cfg) {
        return if config::on(&cfg, "ember") {
            format!(
                "ember: uses the server at {} (set ember_server and ember_model to let Wisply start it); {entry}",
                local_url(&cfg)
            )
        } else {
            "ember: off (set ember_server and ember_model, then wisply config ember on)".to_string()
        };
    }
    match lock(&SERVER).as_ref().filter(|s| sys::alive(s.pid)) {
        Some(s) => format!(
            "ember: running (pid {}), idle {} min, {} request(s) open; {entry}",
            s.pid,
            s.used.elapsed().as_secs() / 60,
            s.flights
        ),
        None => format!("ember: stopped, starts on the next request; {entry}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_base_and_port_come_from_the_chat_url() {
        let base = base_of("http://127.0.0.1:9930/v1/chat/completions").unwrap();
        assert_eq!(base, "http://127.0.0.1:9930");
        assert_eq!(port_of(&base), Some(9930));
        assert_eq!(base_of("nonsense"), None);
    }

    #[test]
    fn args_split_on_spaces_and_keep_quoted_parts() {
        let a = split_args(r#"-c 65536  --ple "E:/my models/engram.gguf" -ot per_layer_token_embd=CPU"#);
        assert_eq!(a, ["-c", "65536", "--ple", "E:/my models/engram.gguf", "-ot", "per_layer_token_embd=CPU"]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn plus_lands_on_every_kind_of_system_prompt() {
        let blocks = plus(&json!({"system": [{"type": "text", "text": "cc"}]}));
        assert_eq!(blocks["system"].as_array().unwrap().len(), 2);
        assert_eq!(blocks["system"][1]["text"], PLUS);
        let text = plus(&json!({"system": "be brief"}));
        assert!(
            text["system"].as_str().unwrap().starts_with("be brief\n\n")
                && text["system"].as_str().unwrap().ends_with(PLUS)
        );
        assert_eq!(plus(&json!({"messages": []}))["system"], PLUS);
    }

    #[test]
    fn the_server_stops_when_idle_or_a_game_runs_but_never_mid_request() {
        let min = Duration::from_secs(60);
        assert!(should_stop(min * 16, min * 15, 0, false, false));
        assert!(!should_stop(min * 2, min * 15, 0, false, false));
        assert!(should_stop(Duration::ZERO, min * 15, 0, true, false), "a game stops it at once");
        assert!(!should_stop(Duration::ZERO, min * 15, 0, true, true), "unless the game was allowed");
        assert!(!should_stop(min * 99, min * 15, 1, true, false), "never under an open request");
    }

    #[test]
    fn slim_keeps_core_and_used_tools_and_cuts_long_descriptions() {
        let tool = |name: &str, desc: &str| json!({"name": name, "description": desc, "input_schema": {}});
        let long = format!("{}\n\n{}", "a".repeat(80), "b".repeat(60));
        let req = json!({
            "tools": [tool("Bash", &long), tool("Read", "r"), tool("mcp__x__used", "u"), tool("mcp__x__found", "f"),
                      tool("mcp__y__other", "o"), tool("CronCreate", "c"), tool("mcp__k__one", "k")],
            "messages": [
                {"role": "assistant", "content": [{"type": "tool_use", "id": "1", "name": "mcp__x__used", "input": {}}]},
                {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "1",
                    "content": [{"type": "tool_reference", "tool_name": "mcp__x__found"}]}]}
            ]
        });
        let cfg: Map<String, Value> =
            [("ember_tools".to_string(), json!("Bash, Read, mcp__k__*")), ("ember_tool_chars".to_string(), json!(100))]
                .into_iter()
                .collect();
        let out = slim(&req, &cfg);
        let names: Vec<&str> = out["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Bash", "Read", "mcp__x__used", "mcp__x__found", "mcp__k__one"]);
        assert_eq!(out["tools"][0]["description"], format!("{}\n...", "a".repeat(80)), "cut at the paragraph");
        assert_eq!(slim(&req, &cfg), out, "the same request gives the same text, so the prompt cache hits");
        let all: Map<String, Value> = [("ember_tools".to_string(), json!("*"))].into_iter().collect();
        assert_eq!(slim(&req, &all)["tools"].as_array().unwrap().len(), 7);
    }

    #[test]
    fn a_cut_without_a_paragraph_ends_at_the_limit_even_inside_umlauts() {
        assert_eq!(cut(&"ä".repeat(10), 4), "ääää\n...");
    }

    #[test]
    fn the_effort_follows_claude_code_unless_set() {
        let cfg = |v: &str| -> Map<String, Value> { [("ember_effort".to_string(), json!(v))].into_iter().collect() };
        let req =
            |thinking: &str, effort: &str| json!({"thinking": {"type": thinking}, "output_config": {"effort": effort}});
        assert_eq!(effort(&cfg("auto"), &req("adaptive", "medium")).as_deref(), Some("high"));
        assert_eq!(effort(&cfg("auto"), &req("adaptive", "low")).as_deref(), Some("low"));
        assert_eq!(effort(&cfg("auto"), &req("enabled", "high")).as_deref(), Some("high"));
        assert_eq!(effort(&cfg("auto"), &req("adaptive", "max")).as_deref(), Some("xhigh"));
        assert_eq!(effort(&cfg("auto"), &json!({})).as_deref(), Some("off"), "no thinking asked");
        assert_eq!(effort(&cfg("HIGH"), &json!({})).as_deref(), Some("high"));
        assert_eq!(effort(&cfg(""), &req("adaptive", "high")), None);
    }

    #[test]
    fn thinking_off_reaches_qwen3_templates_too() {
        assert_eq!(template_kwargs("off"), json!({"reasoning_effort": "off", "enable_thinking": false}));
        assert_eq!(template_kwargs("high"), json!({"reasoning_effort": "high", "enable_thinking": true}));
    }

    #[test]
    fn the_window_is_set_unless_the_args_have_one() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(with_ctx(args(&["-m", "x"]), 65_536), args(&["-m", "x", "-c", "65536"]));
        assert_eq!(with_ctx(args(&["--ctx-size", "32768"]), 65_536), args(&["--ctx-size", "32768"]));
    }

    #[test]
    fn without_server_and_model_wisply_does_not_manage_it() {
        let cfg = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect();
        assert!(!managed(&cfg(&[("ember_server", "x.exe")])));
        assert!(managed(&cfg(&[("ember_server", "x.exe"), ("ember_model", "m.gguf")])));
    }
}
