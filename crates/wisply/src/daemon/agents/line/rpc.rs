//! What the translators to the other AIs share: the program with JSON-RPC over its pipes, and the talk, which is
//! written down in the shape of Claude's so that one reader is enough.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::super::ais::{self, Ai};
use super::super::book::{self, Known};
use super::super::direct::uuid;
use super::super::transcript::{HALTED, talks};
use super::super::{chat, plan, secret};
use super::{IDLE_END, Line, WHY_MAX, files, last_line};
use crate::codemode::shell::kill_tree;
use crate::daemon::local::sys;

/// For the greeting, and once more for opening the talk. The first start of Kiro took 17 s.
pub const START: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(150);
const END_WAIT: Duration = Duration::from_secs(2);
const END_LOOK: Duration = Duration::from_millis(25);
const OUT_MAX: usize = 60_000;
/// How Claude writes down what a command of its own printed.
const NOTE: &str = "<local-command-stdout>";
/// The end of a turn and a line of Wisply itself are never longer.
const LAST_MAX: i64 = 4096;
/// JSON-RPC: this method does not exist.
pub const UNKNOWN: i64 = -32601;
/// How a program ends that does not know the words it was started with.
const USAGE: i32 = 2;

pub enum Event {
    /// A notice, a request, or the answer to something that was sent.
    Said(Value),
    /// What the line wants, in the words of Claude's protocol.
    Order(Value),
    /// The line wants nothing more.
    Shut,
    /// The program has ended.
    Gone,
}

/// Why a call has no result.
#[derive(Debug)]
pub enum Miss {
    Slow,
    Gone,
    Refused(i64, String),
}

/// A running program, ended with all it started when this goes away.
pub struct Peer {
    name: String,
    child: Child,
    group: Option<sys::Group>,
    out: Option<Sender<String>>,
    events: Receiver<Event>,
    /// Came during a call and waits for its turn.
    late: VecDeque<Event>,
    next: u64,
    /// Codex leaves the version of JSON-RPC out, ACP asks for it.
    version: bool,
    /// The last line that was no message.
    last: String,
    err: PathBuf,
}

impl Peer {
    /// The program of a session, after what was left over of it.
    pub fn open(line: &Line, k: &Known, input: Receiver<String>) -> Result<Peer, Fail> {
        let ai = ais::of_session(k)?;
        if ais::find(&ai).is_none() {
            return Err(line.needs("install"));
        }
        Peer::join(line, k, &ai, input)
    }

    fn join(line: &Line, k: &Known, ai: &Ai, input: Receiver<String>) -> Result<Peer, Fail> {
        // The number alone can belong to another program by now.
        if k.born > 0 && sys::started(k.pid) == Some(k.born) {
            kill_tree(k.pid);
        }
        let peer = Peer::start(ai, Path::new(&k.dir), files(&line.id).1, Some(input))?;
        let pid = peer.child.id();
        let born = sys::started(pid).unwrap_or(0);
        book::change(&line.id, |k| (k.pid, k.born) = (pid, born));
        let ending = {
            let mut n = line.now();
            n.pid = pid;
            n.ending
        };
        if ending { Err(Fail::new("stopped")) } else { Ok(peer) }
    }

    /// `err` takes what it writes to stderr. Without `input` nobody gives orders.
    pub fn start(ai: &Ai, dir: &Path, err: PathBuf, input: Option<Receiver<String>>) -> Result<Peer, Fail> {
        let failed = |e: std::io::Error| Fail::new(format!("could not start {}: {e}", ai.name));
        let mut cmd = ais::command(ai, &ai.args)?;
        fs::create_dir_all(err.parent().unwrap_or(&err)).map_err(failed)?;
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(File::create(&err).map_err(failed)?);
        if dir.is_dir() {
            cmd.current_dir(dir);
        }
        let mut child = cmd.spawn().map_err(failed)?;
        let group = sys::Group::of(&child);
        let (out, lines) = channel::<String>();
        let (said, events) = channel();
        if let Some(mut pipe) = child.stdin.take() {
            thread::spawn(move || lines.iter().all(|line| pipe.write_all(line.as_bytes()).is_ok()));
        }
        if let Some(input) = input {
            let orders = said.clone();
            thread::spawn(move || {
                let parsed = input.iter().filter_map(|line| serde_json::from_str(&line).ok());
                let _ = parsed.map(Event::Order).chain([Event::Shut]).try_for_each(|e| orders.send(e));
            });
        }
        if let Some(pipe) = child.stdout.take() {
            thread::spawn(move || {
                let (mut from, mut raw) = (BufReader::new(pipe), Vec::new());
                while from.read_until(b'\n', &mut raw).is_ok_and(|n| n > 0) {
                    let message = serde_json::from_slice(&raw).ok().filter(Value::is_object);
                    let message = message.unwrap_or_else(|| json!(String::from_utf8_lossy(&raw)));
                    if said.send(Event::Said(message)).is_err() {
                        return;
                    }
                    raw.clear();
                }
                let _ = said.send(Event::Gone);
            });
        }
        Ok(Peer {
            name: ai.name.clone(),
            child,
            group,
            out: Some(out),
            events,
            late: VecDeque::new(),
            next: 1,
            version: ai.speaks == ais::Speaks::Acp,
            last: String::new(),
            err,
        })
    }

    fn put(&self, mut m: Value) {
        if self.version {
            m["jsonrpc"] = json!("2.0");
        }
        if let Some(out) = &self.out {
            let _ = out.send(format!("{m}\n"));
        }
    }

    /// Asks without waiting: the answer comes as `Said` with the id this gives back.
    pub fn send(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        self.put(json!({"id": id, "method": method, "params": params}));
        id
    }

    pub fn tell(&self, method: &str, params: Value) {
        self.put(json!({"method": method, "params": params}));
    }

    pub fn reply(&self, id: &Value, result: Value) {
        self.put(json!({"id": id, "result": result}));
    }

    /// A request nobody here knows gets an answer at once, or the program would wait for it.
    pub fn refuse(&self, m: &Value) {
        if m["method"].is_string() && !m["id"].is_null() {
            self.put(json!({"id": m["id"], "error": {"code": UNKNOWN, "message": "not supported here"}}));
        }
    }

    /// Asks and waits. Everything else the program says meanwhile goes to `other`; orders wait.
    pub fn call(
        &mut self,
        method: &str,
        params: Value,
        wait: Duration,
        mut other: impl FnMut(&mut Peer, Value),
    ) -> Result<Value, Miss> {
        let until = Instant::now() + wait;
        let id = self.send(method, params);
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Miss::Slow);
            }
            match self.fresh(left) {
                Some(Event::Said(mut m)) if m["id"] == id && m["method"].is_null() => {
                    return match m["error"].take() {
                        Value::Null => Ok(m["result"].take()),
                        e => Err(Miss::Refused(
                            e["code"].as_i64().unwrap_or(0),
                            e["message"].as_str().unwrap_or("").into(),
                        )),
                    };
                }
                Some(Event::Said(m)) => other(self, m),
                Some(Event::Gone) => return Err(Miss::Gone),
                Some(order) => self.late.push_back(order),
                None => {}
            }
        }
    }

    /// Hears what the program says by itself, until `enough` says so or the time is over.
    pub fn listen(&mut self, wait: Duration, mut enough: impl FnMut(&mut Peer, Value) -> bool) {
        let until = Instant::now() + wait;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match self.fresh(left) {
                Some(Event::Said(m)) => {
                    if enough(self, m) {
                        return;
                    }
                }
                Some(Event::Gone) => return,
                None => {}
                Some(order) => self.late.push_back(order),
            }
        }
    }

    /// The next thing to do, if there is one soon. Meanwhile it looks after the line: what does not stop is ended, and
    /// so is what nobody needs.
    pub fn step(&mut self, line: &Line) -> Option<Event> {
        line.press();
        if line.idle().is_some_and(|quiet| quiet > IDLE_END) {
            line.end();
        }
        self.late.pop_front().or_else(|| self.fresh(TICK))
    }

    fn fresh(&mut self, wait: Duration) -> Option<Event> {
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.events.recv_timeout(left.min(TICK)) {
                Ok(Event::Said(Value::String(junk))) => {
                    if !junk.trim().is_empty() {
                        self.last = junk;
                    }
                }
                Ok(event) => return Some(event),
                Err(RecvTimeoutError::Disconnected) => return Some(Event::Gone),
                // One it started can keep the pipe open.
                Err(RecvTimeoutError::Timeout) if self.gone() => return Some(Event::Gone),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if left.is_zero() {
                return None;
            }
        }
    }

    fn gone(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// The last thing it said beside its messages. It ends up in the talk, so no key and no mail stays in it.
    fn last(&self) -> String {
        let err = clean(&chat::plain(&String::from_utf8_lossy(&fs::read(&self.err).unwrap_or_default())));
        let last = if err.is_empty() { clean(&chat::plain(&self.last)) } else { err };
        last.trim_end_matches('.').to_string()
    }

    /// Why it did not start, in words.
    pub fn unready(&self, miss: Miss, wait: Duration) -> Fail {
        let (name, last) = (&self.name, self.last());
        let ended = match miss {
            Miss::Refused(_, why) => {
                return Fail::new(format!("{name} did not start: {}", clean(&why)));
            }
            Miss::Slow => format!("{name} did not start within {} seconds", wait.as_secs()),
            Miss::Gone if last.is_empty() => format!("{name} ended by itself"),
            Miss::Gone => format!("{name} ended"),
        };
        Fail::new(if last.is_empty() { ended } else { format!("{ended}: {last}") })
    }

    /// Lets it end by itself for a moment, so that it can put its things in order.
    pub fn close(mut self) {
        self.out = None;
        self.leaves();
    }

    /// Waits a moment for its end, and gives back how it ended.
    fn leaves(&mut self) -> Option<i32> {
        let until = Instant::now() + END_WAIT;
        while !self.gone() && Instant::now() < until {
            thread::sleep(END_LOOK);
        }
        self.child.try_wait().ok().flatten()?.code()
    }

    /// If it ended because it is too old for what was asked of it: it did not know the word, or took it for a message
    /// and looked for a terminal.
    pub fn misused(&mut self) -> bool {
        self.leaves() == Some(USAGE) || self.last().contains("not a terminal")
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        if !self.gone() {
            kill_tree(self.child.id());
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if let Some(group) = &self.group {
            group.end();
        }
    }
}

/// The last line of what a program said, without a key or a mail in it.
pub fn clean(text: &str) -> String {
    secret::scrub(last_line(text), WHY_MAX)
}

pub fn unfit(name: &str, fix: &str) -> Fail {
    Fail::new(match fix {
        "install" => format!("{name} is not installed."),
        "login" => format!("{name} is not signed in."),
        _ => format!("This version of {name} cannot be used from here."),
    })
}

impl Line {
    /// What has to be done before this AI can work: `install`, `login` or `update`. The window has a button for it.
    pub fn needs(&self, fix: &str) -> Fail {
        self.now().fix = fix.to_string();
        unfit(&self.name, fix)
    }

    /// The answer to an order. The one to `initialize` makes the line ready.
    pub fn done(&self, order: &Value, result: Result<Value, &str>) {
        let id = &order["request_id"];
        let response = match result {
            Ok(v) => json!({"subtype": "success", "request_id": id, "response": v}),
            Err(why) => json!({"subtype": "error", "request_id": id, "error": why}),
        };
        self.took(&json!({"type": "control_response", "response": response}));
    }

    /// Asks the user. The answer comes as an order, see `answer_of`.
    pub fn asks(&self, id: &Value, tool: &str, input: &Value, options: &Value) {
        let request = json!({"subtype": "can_use_tool", "tool_name": tool, "input": input, "options": options});
        self.took(&json!({"type": "control_request", "request_id": id.to_string(), "request": request}));
    }

    /// The question is settled, no matter how.
    pub fn unask(&self, id: &Value) {
        self.took(&json!({"type": "control_cancel_request", "request_id": id.to_string()}));
    }
}

/// The id and the words of a message in an order.
pub fn message_of(order: &Value) -> Option<(&str, &str)> {
    if order["type"] != "user" {
        return None;
    }
    Some((order["uuid"].as_str()?, order["message"]["content"][0]["text"].as_str()?))
}

/// The id of the request `asks` was called with, and what the user chose.
pub fn answer_of(order: &Value) -> Option<(Value, &Value)> {
    if order["type"] != "control_response" {
        return None;
    }
    let r = &order["response"];
    Some((serde_json::from_str(r["request_id"].as_str()?).ok()?, &r["response"]))
}

fn stamp() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, s) = (t.as_secs() / 86_400, t.as_secs() % 86_400);
    let (y, m, d) = plan::civil(i64::try_from(days).unwrap_or(0));
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", s / 3600, s / 60 % 60, s % 60, t.subsec_millis())
}

fn file_of(k: &Known) -> PathBuf {
    talks().join(format!("{}.jsonl", k.sid))
}

fn put_in(file: &Path, mut m: Value) -> std::io::Result<()> {
    m["timestamp"] = json!(stamp());
    let mut file = OpenOptions::new().create(true).append(true).open(file)?;
    file.write_all(format!("{m}\n").as_bytes())
}

fn note(text: &str) -> Value {
    json!({"type": "user", "message": {"content": format!("{NOTE}{text}</local-command-stdout>")}})
}

fn turn_end(ms: u64) -> Value {
    json!({"type": "system", "subtype": "turn_duration", "durationMs": ms})
}

/// Closes a talk whose turn broke off because Wisply ended.
pub fn mend(k: &Known) {
    let file = file_of(k);
    let mut end = String::new();
    let read = File::open(&file).and_then(|mut f| {
        let len = i64::try_from(f.metadata()?.len()).unwrap_or(0);
        f.seek(SeekFrom::End(-len.min(LAST_MAX)))?;
        let mut raw = Vec::new();
        f.read_to_end(&mut raw)?;
        end = String::from_utf8_lossy(&raw).into_owned();
        Ok(())
    });
    if read.is_err() || end.is_empty() {
        return;
    }
    // A note can stand in the middle of a turn as well as between two.
    let noted = |m: &Value| m["message"]["content"].as_str().is_some_and(|c| c.starts_with(NOTE));
    let last = end.lines().rev().map(|l| serde_json::from_str::<Value>(l).unwrap_or_default()).find(|m| !noted(m));
    if last.is_none_or(|m| m["subtype"] == "turn_duration") {
        return;
    }
    if !end.ends_with('\n') {
        let _ = OpenOptions::new().append(true).open(&file).and_then(|mut f| f.write_all(b"\n"));
    }
    let why = format!("Wisply was started again while {} worked here. Write to go on.", ais::name(&k.ai));
    let _ = put_in(&file, note(&why)).and_then(|()| put_in(&file, turn_end(0)));
}

/// How a turn ended.
pub enum End {
    Done,
    Stopped,
    Broke(String),
}

/// The talk of a session: what goes into its file, and what the window shows before it stands there.
pub struct Talk<'a> {
    line: &'a Line,
    file: PathBuf,
    pub model: String,
    /// The words that come right now, and if they are said aside, not as the answer.
    text: String,
    aside: bool,
    /// Tools without a result so far.
    tools: Vec<String>,
    since: Option<Instant>,
}

impl<'a> Talk<'a> {
    pub fn new(line: &'a Line, k: &Known) -> Talk<'a> {
        let _ = fs::create_dir_all(talks());
        Talk {
            line,
            file: file_of(k),
            model: k.model.clone(),
            text: String::new(),
            aside: false,
            tools: Vec::new(),
            since: None,
        }
    }

    fn put(&self, m: Value) {
        if let Err(e) = put_in(&self.file, m) {
            let mut n = self.line.now();
            n.error = format!("the talk could not be written down: {e}");
            n.changed();
        }
    }

    fn live(&self, event: &Value) {
        self.line.took(&json!({"type": "stream_event", "event": event}));
    }

    fn user(&self, content: Value) {
        self.put(json!({"type": "user", "message": {"content": content}}));
    }

    /// No `usage` goes with it: an unknown model would get a price.
    fn block(&self, block: Value) {
        let message = json!({"id": uuid(), "model": self.model, "content": [block]});
        self.put(json!({"type": "assistant", "message": message}));
    }

    /// If a turn runs.
    pub fn on(&self) -> bool {
        self.since.is_some()
    }

    /// The AI has this message now. The first one begins the turn.
    pub fn read(&mut self, id: &str, text: &str) {
        self.flush();
        self.user(json!(text));
        if self.since.is_none() {
            self.since = Some(Instant::now());
            book::change(&self.line.id, |k| k.talked = true);
            self.line.took(&json!({"type": "system", "subtype": "session_state_changed", "state": "running"}));
        }
        // After the line above, or it would look idle in between.
        self.line.took(&json!({"type": "command_lifecycle", "command_uuid": id, "state": "started"}));
    }

    /// More words, said `aside` when they are thoughts.
    pub fn says(&mut self, words: &str, aside: bool) {
        if words.is_empty() {
            return;
        }
        if self.text.is_empty() || self.aside != aside {
            self.flush();
            self.aside = aside;
            self.live(&json!({"type": "content_block_start", "content_block": {"type": self.kind()}}));
        }
        self.text.push_str(words);
        self.live(&json!({"type": "content_block_delta", "delta": {self.kind(): words}}));
    }

    fn kind(&self) -> &'static str {
        if self.aside { "thinking" } else { "text" }
    }

    /// The whole of a paragraph, in place of the words that came so far.
    pub fn whole(&mut self, text: &str, aside: bool) {
        (self.text, self.aside) = (text.to_string(), aside);
        self.flush();
    }

    /// A paragraph is complete.
    pub fn flush(&mut self) {
        let text = std::mem::take(&mut self.text);
        if !text.trim().is_empty() {
            self.block(json!({"type": self.kind(), self.kind(): text}));
        }
    }

    /// It is about to use this tool; the talk gets it with `tool`, once it is clear what it does.
    pub fn doing(&mut self, tool: &str) {
        self.flush();
        self.live(&json!({"type": "content_block_start", "content_block": {"type": "tool_use", "name": tool}}));
    }

    /// `name` and `input` as Claude has them, so that the window knows words and icons for it.
    pub fn tool(&mut self, id: &str, name: &str, input: &Value) {
        self.doing(name);
        self.block(json!({"type": "tool_use", "id": id, "name": name, "input": input}));
        self.tools.push(id.to_string());
    }

    pub fn result(&mut self, id: &str, out: &str, bad: bool) {
        let Some(at) = self.tools.iter().position(|t| t == id) else { return };
        self.tools.remove(at);
        let out = chat::cut(out, OUT_MAX);
        self.user(json!([{"type": "tool_result", "tool_use_id": id, "content": out, "is_error": bad}]));
        if self.tools.is_empty() && self.text.is_empty() {
            self.live(&json!({"type": "message_start"}));
        }
    }

    /// A line of Wisply itself.
    pub fn note(&mut self, text: &str) {
        self.flush();
        self.put(note(text));
    }

    /// Its steps, each `{"name", "about", "state": "pending" | "in_progress" | "completed"}`.
    pub fn plan(&mut self, steps: &Value) {
        let _ = wisply_core::save(self.file.with_extension("plan.json"), steps.to_string());
        let steps = steps.as_array().into_iter().flatten();
        let todos: Vec<Value> = steps.map(|s| json!({"content": s["name"], "status": s["state"]})).collect();
        // The window reads the plan again when it sees this tool.
        let id = uuid();
        self.tool(&id, "TodoWrite", &json!({"todos": todos}));
        self.result(&id, "", false);
    }

    pub fn end(&mut self, how: &End) {
        self.flush();
        while let Some(id) = self.tools.first().cloned() {
            self.result(&id, "", !matches!(how, End::Done));
        }
        match how {
            End::Done => {}
            End::Stopped => self.user(json!(format!("{HALTED} by user]"))),
            End::Broke(why) => {
                let message = json!({"id": uuid(), "content": [{"type": "text", "text": why}]});
                self.put(json!({"type": "assistant", "isApiErrorMessage": true, "message": message}));
            }
        }
        let ms = self.since.take().map_or(0, |t| t.elapsed().as_millis() as u64);
        self.put(turn_end(ms));
        self.line.took(&json!({"type": "system", "subtype": "session_state_changed", "state": "idle"}));
    }

    /// After `Shut` or `Gone`. A turn that broke off is never sent again by itself, or its commands could run twice.
    pub fn over(&mut self, peer: Peer) {
        if self.on() {
            let stopped = self.line.now().ending;
            let last = Some(peer.last()).filter(|l| !l.is_empty()).map_or(String::new(), |l| format!(": {l}"));
            let why = format!("{} ended while it worked{last}. Write to go on.", peer.name);
            self.end(&if stopped { End::Stopped } else { End::Broke(why) });
        }
        peer.close();
    }
}

#[cfg(test)]
mod tests;
