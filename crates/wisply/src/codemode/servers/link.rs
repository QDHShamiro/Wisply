//! The connection to an MCP server: a program that speaks over its pipes, or an address on the web.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig};

use super::find::Way;
use crate::daemon::local::sys;

const VERSION: &str = "2025-06-18";
const TICK: Duration = Duration::from_millis(100);
/// `npx` and `uvx` load the program when it runs for the first time.
const START: Duration = Duration::from_secs(60);
const LIST: Duration = Duration::from_secs(30);
const PAGES: usize = 50;
const END: Duration = Duration::from_millis(300);
const BODY_MAX: u64 = 64 << 20;
const WHY_MAX: usize = 300;
/// JSON-RPC: this method does not exist.
const UNKNOWN: i64 = -32601;
const SIGN_IN: &str = "it wants a sign-in, and Wisply never uses the one of Claude Code -> try: call its tools directly, without code mode";

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        // Keys in the headers must not travel to another address.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(concat!("wisply/", env!("CARGO_PKG_VERSION")))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

pub fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long an answer may take, and what ends the waiting before.
#[derive(Clone, Copy)]
pub struct Wait<'a> {
    pub until: Instant,
    pub stop: &'a AtomicBool,
    pub over: &'a AtomicBool,
}

impl Wait<'_> {
    fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    fn ended(&self) -> bool {
        self.left().is_zero() || self.stop.load(Ordering::Relaxed) || self.over.load(Ordering::Relaxed)
    }

    fn at_most(self, time: Duration) -> Self {
        Self { until: self.until.min(Instant::now() + time), ..self }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Miss {
    /// The server says no.
    Refused(String),
    /// No answer came.
    Lost(String),
}

impl Miss {
    pub fn text(self) -> String {
        match self {
            Miss::Refused(text) | Miss::Lost(text) => text,
        }
    }
}

fn short(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    line.chars().take(WHY_MAX).collect()
}

fn answer(m: &Value) -> Result<Value, Miss> {
    match m.get("error").filter(|e| !e.is_null()) {
        Some(e) => Err(Miss::Refused(e["message"].as_str().map_or_else(|| e.to_string(), str::to_string))),
        None => Ok(m.get("result").cloned().unwrap_or_default()),
    }
}

fn id_of(m: &Value) -> Option<u64> {
    let id = m.get("id")?;
    id.as_u64().or_else(|| id.as_str()?.parse().ok())
}

fn each(m: Value) -> Vec<Value> {
    match m {
        Value::Array(many) => many,
        one => vec![one],
    }
}

/// Who waits for which answer. Nothing once the program has ended.
type Waiting = Arc<Mutex<Option<HashMap<u64, Sender<Value>>>>>;
type Input = Arc<Mutex<Option<ChildStdin>>>;

struct Pipe {
    child: Mutex<Child>,
    group: Option<sys::Group>,
    input: Input,
    waiting: Waiting,
    said: Arc<Mutex<String>>,
}

fn put(input: &Input, m: &Value) -> bool {
    let line = format!("{m}\n");
    locked(input).as_mut().is_some_and(|pipe| pipe.write_all(line.as_bytes()).and_then(|()| pipe.flush()).is_ok())
}

/// An answer goes to who waits for it; a question of the server is answered with what this side can do: nothing.
fn heard(m: &Value, waiting: &Waiting, input: &Input) {
    let Some(method) = m.get("method").and_then(Value::as_str) else {
        let waits = id_of(m).and_then(|id| locked(waiting).as_mut()?.remove(&id));
        if let Some(to) = waits {
            let _ = to.send(m.clone());
        }
        return;
    };
    if let Some(id) = m.get("id") {
        let mut reply = json!({"jsonrpc": "2.0", "id": id});
        if method == "ping" {
            reply["result"] = json!({});
        } else {
            reply["error"] = json!({"code": UNKNOWN, "message": "not offered here"});
        }
        put(input, &reply);
    }
}

impl Pipe {
    fn start(command: &str, args: &[String], env: &[(String, String)], cwd: &Path) -> Result<Pipe, Miss> {
        let mut cmd = Command::new(crate::pipe::which(command));
        cmd.args(args).envs(env.iter().map(|(k, v)| (k, v))).current_dir(cwd);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        crate::hidden::hide(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| Miss::Lost(format!("could not start {command} ({e})")))?;
        let group = sys::Group::of(&child);
        let input: Input = Arc::new(Mutex::new(child.stdin.take()));
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        let said = Arc::new(Mutex::new(String::new()));
        if let Some(out) = child.stdout.take() {
            let (waiting, input) = (waiting.clone(), input.clone());
            thread::spawn(move || {
                let (mut from, mut raw) = (BufReader::new(out), Vec::new());
                while from.read_until(b'\n', &mut raw).is_ok_and(|n| n > 0) {
                    let messages = serde_json::from_slice::<Value>(&raw).map(each).unwrap_or_default();
                    messages.iter().filter(|m| m.is_object()).for_each(|m| heard(m, &waiting, &input));
                    raw.clear();
                }
                *locked(&waiting) = None;
            });
        }
        if let Some(err) = child.stderr.take() {
            let said = said.clone();
            thread::spawn(move || {
                let (mut from, mut raw) = (BufReader::new(err), Vec::new());
                while from.read_until(b'\n', &mut raw).is_ok_and(|n| n > 0) {
                    let line = short(&String::from_utf8_lossy(&raw));
                    if !line.is_empty() {
                        *locked(&said) = line;
                    }
                    raw.clear();
                }
            });
        }
        Ok(Pipe { child: Mutex::new(child), group, input, waiting, said })
    }

    fn gone(&self) -> Miss {
        let said = locked(&self.said).clone();
        Miss::Lost(if said.is_empty() {
            "the server has ended".into()
        } else {
            format!("the server has ended: {said}")
        })
    }

    fn ask(&self, id: u64, m: &Value, wait: Wait) -> Result<Value, Miss> {
        let (tx, rx) = channel();
        let open = locked(&self.waiting).as_mut().map(|w| w.insert(id, tx)).is_some();
        if !open || !put(&self.input, m) {
            return Err(self.gone());
        }
        loop {
            match rx.recv_timeout(TICK.min(wait.left())) {
                Ok(m) => return answer(&m),
                Err(RecvTimeoutError::Disconnected) => return Err(self.gone()),
                Err(RecvTimeoutError::Timeout) if wait.ended() => {
                    if let Some(waiting) = locked(&self.waiting).as_mut() {
                        waiting.remove(&id);
                    }
                    let gone = json!({"requestId": id, "reason": "timeout"});
                    put(&self.input, &json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": gone}));
                    return Err(Miss::Lost("no answer in time".into()));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// A server ends when nobody writes to it any more; what does not is stopped with all it started.
    fn close(&self) {
        drop(locked(&self.input).take());
        let mut child = locked(&self.child);
        let until = Instant::now() + END;
        while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(10));
        }
        match &self.group {
            Some(group) => group.end(),
            None if matches!(child.try_wait(), Ok(None)) => super::super::shell::kill_tree(child.id()),
            None => {}
        }
        let _ = child.wait();
    }
}

struct Web {
    url: String,
    headers: Vec<(String, String)>,
    session: Mutex<Option<String>>,
    version: Mutex<Option<String>>,
}

/// The messages of an event stream, one after the other.
fn events(from: impl BufRead, mut take: impl FnMut(&str) -> bool) -> std::io::Result<()> {
    let mut data = String::new();
    for line in from.lines() {
        let line = line?;
        if let Some(more) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(more.strip_prefix(' ').unwrap_or(more));
        } else if line.is_empty() && !data.is_empty() && take(&std::mem::take(&mut data)) {
            return Ok(());
        }
    }
    if !data.is_empty() {
        take(&data);
    }
    Ok(())
}

fn with_id(text: &str, id: u64) -> Option<Value> {
    each(serde_json::from_str(text).ok()?).into_iter().find(|m| m.get("method").is_none() && id_of(m) == Some(id))
}

impl Web {
    fn send(&self, id: Option<u64>, m: &Value, wait: Wait) -> Result<Value, Miss> {
        let lost = |e: String| Miss::Lost(format!("no answer from {} ({e})", self.url));
        let mut ask = AGENT
            .post(&self.url)
            .config()
            .timeout_global(Some(wait.left().max(TICK)))
            .build()
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        for (name, value) in &self.headers {
            ask = ask.header(name, value);
        }
        if let Some(session) = locked(&self.session).as_deref() {
            ask = ask.header("Mcp-Session-Id", session);
        }
        if let Some(version) = locked(&self.version).as_deref() {
            ask = ask.header("MCP-Protocol-Version", version);
        }
        let mut got = ask.send(m.to_string()).map_err(|e| lost(e.to_string()))?;
        let header = |name: &str| got.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let (status, kind, session) = (got.status().as_u16(), header("content-type"), header("mcp-session-id"));
        if !session.is_empty() {
            *locked(&self.session) = Some(session);
        }
        let Some(id) = id else { return Ok(Value::Null) };
        let body = got.body_mut().with_config().limit(BODY_MAX);
        match status {
            200..300 => {}
            401 | 403 => return Err(Miss::Lost(SIGN_IN.into())),
            _ => {
                let text = body.read_to_string().unwrap_or_default();
                let said = with_id(&text, id).map(|m| answer(&m));
                return Err(match said {
                    Some(Err(refused)) => refused,
                    _ => Miss::Lost(format!("{} answered {status} {}", self.url, short(&text)).trim_end().to_string()),
                });
            }
        }
        let mut found = None;
        if kind.starts_with("text/event-stream") {
            let read = events(BufReader::new(body.reader()), |text| {
                found = with_id(text, id);
                found.is_some() || wait.ended()
            });
            if let (None, Err(e)) = (&found, read) {
                return Err(lost(e.to_string()));
            }
        } else {
            found = with_id(&body.read_to_string().map_err(|e| lost(e.to_string()))?, id);
        }
        answer(&found.ok_or_else(|| lost("the answer is missing".into()))?)
    }
}

enum Kind {
    Pipe(Pipe),
    Web(Web),
}

pub struct Link {
    kind: Kind,
    next: AtomicU64,
    /// What the server says about itself.
    pub about: String,
}

impl Link {
    pub fn open(way: &Way, cwd: &Path, wait: Wait) -> Result<Link, Miss> {
        let kind = match way {
            Way::Program { command, args, env } => Kind::Pipe(Pipe::start(command, args, env, cwd)?),
            Way::Web { url, headers } => Kind::Web(Web {
                url: url.clone(),
                headers: headers.clone(),
                session: Mutex::default(),
                version: Mutex::default(),
            }),
            Way::None => return Err(Miss::Lost("it cannot be reached from here".into())),
        };
        let mut link = Link { kind, next: AtomicU64::new(0), about: String::new() };
        let me = json!({"name": "wisply", "version": env!("CARGO_PKG_VERSION")});
        let hello = json!({"protocolVersion": VERSION, "capabilities": {}, "clientInfo": me});
        let hello = match link.ask("initialize", hello, wait.at_most(START)) {
            Ok(hello) => hello,
            Err(miss) => {
                link.close();
                return Err(miss);
            }
        };
        if let Kind::Web(web) = &link.kind {
            *locked(&web.version) = hello["protocolVersion"].as_str().map(str::to_string);
        }
        link.about = hello["instructions"].as_str().unwrap_or("").trim().to_string();
        let ready = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        match &link.kind {
            Kind::Pipe(pipe) => {
                put(&pipe.input, &ready);
            }
            Kind::Web(web) => {
                web.send(None, &ready, wait.at_most(LIST))?;
            }
        }
        Ok(link)
    }

    pub fn ask(&self, method: &str, params: Value, wait: Wait) -> Result<Value, Miss> {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let m = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        match &self.kind {
            Kind::Pipe(pipe) => pipe.ask(id, &m, wait),
            Kind::Web(web) => web.send(Some(id), &m, wait),
        }
    }

    pub fn tools(&self, wait: Wait) -> Result<Vec<Value>, Miss> {
        let (mut out, mut params) = (Vec::new(), json!({}));
        for _ in 0..PAGES {
            let page = self.ask("tools/list", params, wait.at_most(LIST))?;
            out.extend(page["tools"].as_array().into_iter().flatten().cloned());
            match page["nextCursor"].as_str().filter(|c| !c.is_empty()) {
                Some(next) => params = json!({"cursor": next}),
                None => break,
            }
        }
        Ok(out)
    }

    pub fn ended(&self) -> bool {
        matches!(&self.kind, Kind::Pipe(pipe) if locked(&pipe.waiting).is_none())
    }

    pub fn close(&self) {
        if let Kind::Pipe(pipe) = &self.kind {
            pipe.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_stream_is_read_message_by_message() {
        let raw = "event: message\ndata: {\"id\":1}\n\n: ping\n\ndata: {\"id\":\ndata: 2}\n\ndata: {\"id\":3}\n\n";
        let mut seen = Vec::new();
        events(raw.as_bytes(), |text| {
            seen.push(text.to_string());
            seen.len() == 2
        })
        .unwrap();
        assert_eq!(seen, ["{\"id\":1}", "{\"id\":\n2}"]);
        assert_eq!(with_id("[{\"id\":7,\"method\":\"ping\"},{\"id\":\"7\",\"result\":1}]", 7).unwrap()["result"], 1);
        assert!(with_id("{\"id\":8,\"result\":1}", 7).is_none());
    }

    #[test]
    fn an_error_of_the_server_is_told_from_a_result() {
        assert_eq!(answer(&json!({"id": 1, "result": {"a": 1}})), Ok(json!({"a": 1})));
        let bad = json!({"id": 1, "error": {"code": -32602, "message": "Unknown tool: x"}});
        assert_eq!(answer(&bad), Err(Miss::Refused("Unknown tool: x".into())));
    }
}
