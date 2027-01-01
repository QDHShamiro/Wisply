//! One lasting Claude process of a session: it reads messages and orders from its input and writes all it does as JSON
//! lines. It writes them to a file, not to a pipe, so a turn goes on to its end when Wisply restarts in between.

mod acp;
mod codex;
mod rpc;

pub use codex::modes as codex_modes;
pub use rpc::{mend, unfit};

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::ais::{self, Ai, Speaks};
use super::asks::Ask;
use super::board::now;
use super::book;
use super::direct::{self, uuid};
use crate::codemode::shell::kill_tree;
use crate::credits::purse;
use crate::daemon::claude::{alone, claude_exe, clean};
use crate::launch::SAME_USER;

const FLAGS: &[&str] = &[
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
    // Without it Claude leaves out what it says between two steps.
    "--thinking-display",
    "summarized",
    "--permission-prompt-tool",
    "stdio",
    // Only makes that mode choosable; which one is on stays with the user.
    "--allow-dangerously-skip-permissions",
];
/// How often the file is read while something happens, and while nothing does.
const TICK: Duration = Duration::from_millis(25);
const SLOW_TICK: Duration = Duration::from_millis(150);
const AWAKE: Duration = Duration::from_secs(5);
/// A turn that did not end by then ends with its process.
const BACK_WAIT: Duration = Duration::from_secs(5);
const HALT_WAIT: Duration = Duration::from_secs(10);
const IDLE_END: Duration = Duration::from_secs(15 * 60);
/// How often a turn on the credits is held against the limit: others may spend from it at the same time.
const PURSE_LOOK: Duration = Duration::from_secs(60);
const LOG_MAX: u64 = 4 << 20;
const WHY_MAX: usize = 300;
/// Tools that can go on in the background, so that Claude reads a waiting message meanwhile. It knows them as movable
/// only a moment after their start.
const MOVABLE: &[&str] = &["Bash", "PowerShell", "Agent", "Task"];
const MOVE_AFTER: Duration = Duration::from_secs(3);
const MOVE_AGAIN: Duration = Duration::from_secs(1);
const MOVE_TRIES: u32 = 15;
const COMPACTING: &str = "compacting";
/// Tools that make a session wake up by itself later: its process has to stay.
const LATER: &[&str] = &["CronCreate", "ScheduleWakeup"];

static NEXT: AtomicU64 = AtomicU64::new(1);

/// A running tool, and when to try next to move it to the background, if it can go there.
struct Step {
    id: String,
    /// The message it came with: the next tool of the same message waits for this one.
    batch: String,
    movable: bool,
    next: Instant,
    tries: u32,
}

#[derive(Default)]
pub struct Now {
    /// Claude has started and answers.
    ready: bool,
    working: bool,
    /// Messages written but not taken yet, with their ids.
    owed: Vec<(String, String)>,
    asks: VecDeque<Ask>,
    /// Orders that are waited for, and what Claude said to them.
    answers: HashMap<String, Option<Value>>,
    /// The words Claude writes right now, before they stand in the talk.
    text: String,
    /// Those words say where Claude stands, they are not part of its answer.
    aside: bool,
    /// The tool it is about to use, "thinking", "compacting" or "retry 2/10".
    doing: String,
    /// Claude is in the middle of a message.
    writing: bool,
    steps: Vec<Step>,
    /// The process from before Wisply started again, while it still works on its turn.
    before: u32,
    since: i64,
    halting: Option<Instant>,
    /// The user stopped the last turn.
    halted: bool,
    error: String,
    /// What helps against that error: "install", "login" or "update" of the AI program.
    fix: String,
    /// Messages Claude never took, with their ids: they go back to the user.
    lost: Vec<(String, String)>,
    tasks: HashSet<String>,
    later: bool,
    used: Option<Instant>,
    /// Changes with everything the window shows.
    pub rev: u64,
    pid: u32,
    ending: bool,
    over: bool,
}

pub struct Line {
    id: String,
    /// The AI it talks to, for the texts.
    name: String,
    out: Mutex<Option<Sender<String>>>,
    now: Mutex<Now>,
    heard: Condvar,
}

/// What another AI offers in a folder: its commands, models and modes. It starts for that, and no talk stays behind.
pub fn look(ai: &Ai, dir: &Path) -> Result<Value, Fail> {
    if ai.speaks == Speaks::Codex { codex::look(ai, dir) } else { acp::look(ai, dir) }
}

/// How much of its plan is used, from a Codex of its own.
pub fn codex_limits(ai: &Ai, dir: &Path) -> Result<Value, Fail> {
    codex::limits(ai, dir)
}

fn last_line(text: &str) -> &str {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim()
}

fn told(lines: &str) -> String {
    last_line(lines).chars().take(WHY_MAX).collect()
}

fn files(id: &str) -> (PathBuf, PathBuf) {
    let dir = wisply_proto::home().join("agents").join("direct");
    (dir.join(format!("{id}.ndjson")), dir.join(format!("{id}.err")))
}

impl Now {
    fn changed(&mut self) {
        self.rev = NEXT.fetch_add(1, Ordering::Relaxed);
    }

    fn busy(&self) -> bool {
        self.working || self.before > 0 || !self.owed.is_empty() || !self.asks.is_empty()
    }

    fn does(&mut self, what: String) {
        if self.doing != what {
            self.doing = what;
            self.changed();
        }
    }

    /// The tools that hold a waiting message up by now.
    fn movable(&mut self) -> Vec<String> {
        if self.owed.is_empty() || self.writing || self.halting.is_some() {
            return Vec::new();
        }
        let (t, mut due) = (Instant::now(), Vec::new());
        for i in 0..self.steps.len() {
            let (s, after) = (&self.steps[i], &self.steps[i + 1..]);
            let holds = after.iter().any(|a| a.batch == s.batch);
            if s.movable && !holds && s.next <= t && s.tries < MOVE_TRIES {
                due.push(s.id.clone());
                (self.steps[i].next, self.steps[i].tries) = (t + MOVE_AGAIN, self.steps[i].tries + 1);
            }
        }
        due
    }

    fn state(&self) -> &'static str {
        match () {
            () if self.over => "off",
            () if !self.asks.is_empty() => "waiting",
            () if self.halting.is_some() => "stopping",
            () if !self.busy() => "idle",
            () if self.before > 0 => "working",
            () if !self.ready => "starting",
            () => "working",
        }
    }

    /// One line Claude wrote. Gives back what the session is now called, set to or talks in, when that changed.
    fn hear(&mut self, m: &Value) -> Option<Value> {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let own = m["parent_tool_use_id"].is_null();
        match (m["type"].as_str()?, m["subtype"].as_str().unwrap_or("")) {
            ("control_response", _) => {
                let answer = &m["response"];
                self.ready = true;
                if let Some(slot) = answer["request_id"].as_str().and_then(|id| self.answers.get_mut(id)) {
                    *slot = Some(answer.clone());
                }
            }
            ("control_request", _) if m["request"]["subtype"] == "can_use_tool" => {
                self.asks.push_back(Ask::new(&text(&m["request_id"]), &m["request"]));
            }
            ("control_cancel_request", _) => self.asks.retain(|a| m["request_id"] != a.id.as_str()),
            ("system", "session_state_changed") => match m["state"].as_str() {
                Some("idle") => self.rest(),
                Some("running") if !self.working => {
                    (self.working, self.ready, self.since) = (true, true, now());
                }
                _ => return None,
            },
            ("system", "init") => return Some(json!({"sid": m["session_id"], "mode": m["permissionMode"]})),
            ("system", "status") => {
                if m["status"] == COMPACTING {
                    self.does(COMPACTING.into());
                } else if self.doing == COMPACTING {
                    self.does(String::new());
                }
                return m["permissionMode"].is_string().then(|| json!({"mode": m["permissionMode"]}));
            }
            ("system", "api_retry") => {
                self.does(format!("retry {}/{}", m["attempt"], m["max_retries"]));
                return None;
            }
            ("system", "task_started") => drop(self.tasks.insert(text(&m["task_id"]))),
            // All that run in the background by now, so that a missed end leaves nothing behind.
            ("system", "background_tasks_changed") => {
                self.tasks = m["tasks"].as_array()?.iter().map(|t| text(&t["task_id"])).collect();
            }
            ("system", "task_notification") => drop(self.tasks.remove(&text(&m["task_id"]))),
            ("command_lifecycle", _) if m["state"] != "queued" => {
                self.owed.retain(|(id, _)| m["command_uuid"] != id.as_str());
            }
            ("result", _) => {
                let why = m["errors"].as_array().into_iter().flatten().filter_map(Value::as_str);
                // After a "No" the turn ends with a line only for those who build Claude Code.
                let why: Vec<&str> = why.filter(|w| !w.starts_with("[ede_diagnostic]")).collect();
                if self.halting.is_none() && !why.is_empty() {
                    self.error = told(&why.join("\n"));
                }
                // The stopped turn is over; the next one may follow without a rest in between.
                self.halting = None;
            }
            ("assistant", _) => {
                for b in m["message"]["content"].as_array().into_iter().flatten() {
                    let Some(name) = b["name"].as_str() else { continue };
                    self.later |= LATER.contains(&name);
                    if own {
                        self.steps.push(Step {
                            id: text(&b["id"]),
                            batch: text(&m["message"]["id"]),
                            movable: MOVABLE.contains(&name) && b["input"]["run_in_background"] != true,
                            next: Instant::now() + MOVE_AFTER,
                            tries: 0,
                        });
                    }
                }
                return None;
            }
            ("user", _) if own => {
                let blocks = m["message"]["content"].as_array().into_iter().flatten();
                let done: Vec<&str> = blocks.filter_map(|b| b["tool_use_id"].as_str()).collect();
                self.steps.retain(|s| !done.contains(&s.id.as_str()));
                return None;
            }
            ("stream_event", _) if own => {
                let e = &m["event"];
                match e["type"].as_str()? {
                    "message_start" => (self.text, self.doing, self.writing) = (String::new(), String::new(), true),
                    "message_stop" => {
                        self.writing = false;
                        return None;
                    }
                    "content_block_start" => match e["content_block"]["type"].as_str()? {
                        "text" => (self.text, self.doing, self.aside) = (String::new(), String::new(), false),
                        "tool_use" => self.doing = text(&e["content_block"]["name"]),
                        _ => (self.text, self.doing, self.aside) = (String::new(), "thinking".into(), true),
                    },
                    "content_block_delta" => {
                        let words = &e["delta"][if self.aside { "thinking" } else { "text" }];
                        self.text.push_str(words.as_str()?);
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
        self.changed();
        None
    }

    /// The turn is over.
    fn rest(&mut self) {
        (self.working, self.halting, self.used) = (false, None, Some(Instant::now()));
        self.writing = false;
        self.steps.clear();
        self.asks.clear();
        self.text.clear();
        self.doing.clear();
    }

    fn quiet_for(&self) -> Duration {
        self.used.map_or(Duration::ZERO, |t| t.elapsed())
    }
}

impl Line {
    /// A line that takes messages at once, while its process still starts behind it.
    pub fn open(id: &str) -> Arc<Line> {
        Line::start(id, Line::run)
    }

    fn start(id: &str, run: impl FnOnce(&Line, Receiver<String>) -> Result<(), Fail> + Send + 'static) -> Arc<Line> {
        let (to, from) = channel();
        let line = Arc::new(Line {
            id: id.to_string(),
            name: ais::name(&book::known(id).unwrap_or_default().ai),
            out: Mutex::new(Some(to)),
            now: Mutex::new(Now { used: Some(Instant::now()), since: now(), ..Now::default() }),
            heard: Condvar::new(),
        });
        line.now().changed();
        line.order(&json!({"subtype": "initialize"}));
        let own = line.clone();
        thread::spawn(move || {
            let why = run(&own, from).err();
            own.close(why);
        });
        line
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, m: &Value) {
        if let Some(out) = self.out.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            let _ = out.send(format!("{m}\n"));
        }
        self.now().used = Some(Instant::now());
    }

    /// If Claude is there to answer something that is no work.
    pub fn open_ear(&self) -> bool {
        let n = self.now();
        n.ready && !n.over && !n.ending
    }

    /// Asks something that is no work: a session that rests counts as resting on.
    pub fn peek(&self, request: &Value, wait: Duration) -> Result<Value, Fail> {
        let used = self.now().used;
        let said = self.wait_for(request, wait);
        let mut n = self.now();
        if !n.busy() {
            n.used = used;
        }
        drop(n);
        said
    }

    fn order(&self, request: &Value) -> String {
        let id = uuid();
        self.write(&json!({"type": "control_request", "request_id": id, "request": request}));
        id
    }

    /// Gives an order and waits until Claude has done it. While it still starts, the order waits in the line instead.
    pub fn ask(&self, request: &Value, wait: Duration) -> Result<Value, Fail> {
        if !self.now().ready {
            self.order(request);
            return Ok(Value::Null);
        }
        self.wait_for(request, wait)
    }

    pub fn wait_for(&self, request: &Value, wait: Duration) -> Result<Value, Fail> {
        let id = uuid();
        self.now().answers.insert(id.clone(), None);
        self.write(&json!({"type": "control_request", "request_id": id, "request": request}));
        let still = |n: &mut Now| !n.over && n.answers.get(&id).is_some_and(Option::is_none);
        let guard = self.heard.wait_timeout_while(self.now(), wait, still);
        let answer = guard.unwrap_or_else(PoisonError::into_inner).0.answers.remove(&id).flatten();
        let answer = answer.ok_or_else(|| Fail::new(format!("{} did not answer in time", self.name)))?;
        if answer["subtype"] == "error" {
            let refused = format!("{} refused that", self.name);
            return Err(Fail::new(told(answer["error"].as_str().unwrap_or(&refused))));
        }
        Ok(answer["response"].clone())
    }

    pub fn say(&self, text: &str) -> Result<(), Fail> {
        let id = uuid();
        {
            let mut n = self.now();
            if n.over || n.ending {
                return Err(Fail::new("this session just ended: send it again"));
            }
            if let Some(ask) = n.asks.front() {
                return Err(Fail::new(format!("{} waits for {} first", self.name, ask.waits())));
            }
            if !n.busy() {
                n.since = now();
            }
            n.owed.push((id.clone(), text.to_string()));
            n.halted = false;
            (n.error, n.fix, n.lost) = (String::new(), String::new(), Vec::new());
            n.changed();
        }
        let content = json!([{"type": "text", "text": text}]);
        let message = json!({"role": "user", "content": content});
        self.write(
            &json!({"type": "user", "uuid": id, "session_id": "", "parent_tool_use_id": null, "message": message}),
        );
        Ok(())
    }

    /// Stops the turn. What waits behind it goes back to the user, like Escape does in the terminal.
    pub fn halt(&self) {
        let (starts, waiting) = {
            let mut n = self.now();
            if n.over || !n.busy() {
                return;
            }
            (n.halting, n.halted) = (Some(Instant::now()), true);
            let waiting = if n.working { std::mem::take(&mut n.owed) } else { Vec::new() };
            n.lost.clone_from(&waiting);
            n.asks.clear();
            n.changed();
            (!n.ready, waiting)
        };
        if starts {
            return self.cut();
        }
        for (id, _) in waiting {
            self.order(&json!({"subtype": "cancel_async_message", "message_uuid": id}));
        }
        self.order(&json!({"subtype": "interrupt"}));
    }

    /// Takes a message back that Claude has not read yet.
    pub fn back(&self, text: &str) -> Result<(), Fail> {
        let read = || Fail::new(format!("{} has read this message by now", self.name));
        let id = {
            let n = self.now();
            if !n.working {
                return Err(read());
            }
            n.owed.iter().rev().find(|(_, t)| t.trim() == text.trim()).map(|(id, _)| id.clone()).ok_or_else(read)?
        };
        let said = self.wait_for(&json!({"subtype": "cancel_async_message", "message_uuid": id}), BACK_WAIT)?;
        if said["cancelled"] == false {
            return Err(read());
        }
        let mut n = self.now();
        n.owed.retain(|(i, _)| *i != id);
        n.changed();
        Ok(())
    }

    pub fn answer(&self, key: &str, picked: &[usize], own: &str) -> Result<(), Fail> {
        let mut n = self.now();
        let ask = n.asks.front_mut().ok_or_else(|| Fail::new(format!("{} asks nothing right now", self.name)))?;
        if !key.is_empty() && ask.key() != key {
            return Err(Fail::new(format!("{} asks something else by now: look again", self.name)));
        }
        let after = ask.no().filter(|_| !own.trim().is_empty());
        let done = match after {
            Some(no) => ask.take(&[no], "")?,
            None => ask.take(picked, own)?,
        };
        let id = ask.id.clone();
        if done.is_some() {
            n.asks.pop_front();
        }
        n.changed();
        drop(n);
        if let Some(v) = done {
            let response = json!({"subtype": "success", "request_id": id, "response": v});
            self.write(&json!({"type": "control_response", "response": response}));
        }
        if after.is_some() {
            return self.say(own.trim());
        }
        Ok(())
    }

    pub fn question(&self) -> Option<Value> {
        self.now().asks.front().map(Ask::json)
    }

    /// Lets the process end by itself after what it still does.
    pub fn end(&self) {
        self.now().ending = true;
        self.out.lock().unwrap_or_else(PoisonError::into_inner).take();
    }

    /// What it still says does not count for the session any more.
    pub fn leave(&self) {
        self.now().ending = true;
    }

    /// Ends the process and all it started, now.
    pub fn cut(&self) {
        let pids = {
            let mut n = self.now();
            n.ending = true;
            [n.pid, n.before]
        };
        // Before its input closes: one that ends by itself first leaves behind what it started.
        pids.into_iter().filter(|p| *p > 0).for_each(kill_tree);
        self.end();
    }

    pub fn over(&self) -> bool {
        let n = self.now();
        n.over || n.ending
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn gone(&self) -> bool {
        self.now().over
    }

    pub fn busy(&self) -> bool {
        let n = self.now();
        !n.over && n.busy()
    }

    /// Nothing runs and nothing is planned: this process may end.
    pub fn idle(&self) -> Option<Duration> {
        let n = self.now();
        (n.ready && !n.busy() && n.tasks.is_empty() && !n.later && !n.ending).then(|| n.quiet_for())
    }

    pub fn pid(&self) -> u32 {
        self.now().pid
    }

    pub fn halted(&self) -> bool {
        self.now().halted
    }

    pub fn waits(&self) -> &'static str {
        self.now().asks.front().map_or("", Ask::waits)
    }

    /// What the window shows beside the talk.
    pub fn json(&self) -> Value {
        let n = self.now();
        let texts = |of: &[(String, String)]| -> Vec<String> { of.iter().map(|(_, text)| text.clone()).collect() };
        // Only what waits behind a turn can still be taken back.
        let next = if n.working && n.halting.is_none() { texts(&n.owed) } else { Vec::new() };
        json!({
            "rev": n.rev, "state": n.state(), "since": n.since, "text": n.text, "aside": n.aside, "doing": n.doing, "error": n.error,
            "fix": n.fix,
            "next": next, "lost": texts(&n.lost), "lost_key": n.lost.first().map_or("", |(id, _)| id), "tasks": n.tasks.len(),
        })
    }

    fn close(&self, why: Option<Fail>) {
        self.end();
        let mut n = self.now();
        let owed = std::mem::take(&mut n.owed);
        n.lost.extend(owed);
        match why.filter(|_| n.halting.is_none()) {
            Some(why) => n.error = why.msg,
            None => n.fix.clear(),
        }
        n.rest();
        n.before = 0;
        n.tasks.clear();
        n.over = true;
        n.changed();
        drop(n);
        self.heard.notify_all();
    }

    /// Ends the process of a turn that does not stop by itself.
    fn press(&self) {
        if self.now().halting.is_some_and(|t| t.elapsed() > HALT_WAIT) {
            let error = format!("{} did not stop by itself, so its process was ended. The talk is kept.", self.name);
            self.now().error = error;
            self.cut();
        }
    }

    fn run(&self, input: Receiver<String>) -> Result<(), Fail> {
        let k = book::get(&self.id)?;
        if !k.ai.is_empty() {
            let run = if k.ai == "codex" { codex::run } else { acp::run };
            let done = run(self, &k, input);
            // One that was ended on purpose has nothing to explain.
            return if self.now().ending { Ok(()) } else { done };
        }
        let ai = ais::of_session(&k)?;
        ai.ready()?;
        let args = direct::begin(&self.id, |before| {
            let mut n = self.now();
            if n.before != before {
                n.before = before;
                n.changed();
            }
            n.ending
        })?;
        let (log, err) = files(&self.id);
        let failed = |e: std::io::Error| Fail::new(format!("could not start Claude: {e}"));
        fs::create_dir_all(log.parent().unwrap_or(&log)).map_err(failed)?;
        File::create(&log).map_err(failed)?;
        let grows = OpenOptions::new().append(true).open(&log).map_err(failed)?;
        let mut cmd = Command::new(claude_exe());
        clean(&mut cmd).args(FLAGS).args(&args.flags).envs(ai.env).env("CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS", "1");
        if k.moved {
            cmd.env(SAME_USER.0, SAME_USER.1);
        }
        let paid = ai.id == ais::CREDITS;
        if paid {
            let (key, left) = purse::open(&wisply_proto::home()).map_err(Fail::new)?;
            cmd.env("ANTHROPIC_API_KEY", key).args(["--max-budget-usd", &format!("{left:.2}")]);
        }
        cmd.stdin(Stdio::piped()).stdout(grows).stderr(File::create(&err).map_err(failed)?);
        if args.dir.is_dir() {
            cmd.current_dir(&args.dir);
        }
        alone(&mut cmd);
        let mut child = cmd.spawn().map_err(failed)?;
        let ending = {
            let mut n = self.now();
            n.pid = child.id();
            n.ending
        };
        if ending {
            kill_tree(child.id());
        }
        // One that was left meanwhile must not name itself: the session goes on in another process.
        book::change(&self.id, |k| k.pid = if self.now().ending { k.pid } else { child.id() });
        if let Some(mut pipe) = child.stdin.take() {
            thread::spawn(move || input.iter().all(|line| pipe.write_all(line.as_bytes()).is_ok()));
        }
        let code = self.follow(&log, &mut child, paid).map_err(failed)?;
        let quiet = self.now().ending || code == Some(0);
        if quiet {
            return Ok(());
        }
        let said = told(&fs::read_to_string(&err).unwrap_or_default());
        let said = if said.is_empty() { self.now().error.clone() } else { said };
        Err(Fail::new(if said.is_empty() {
            "Claude ended by itself".to_string()
        } else {
            format!("Claude ended: {said}")
        }))
    }

    /// Reads what Claude writes until its process is gone.
    fn follow(&self, log: &PathBuf, child: &mut Child, paid: bool) -> std::io::Result<Option<i32>> {
        let mut file = OpenOptions::new().read(true).write(true).open(log)?;
        let (mut raw, mut at, mut code) = (Vec::new(), 0u64, None);
        let mut counted = Instant::now();
        loop {
            let got = file.read_to_end(&mut raw)? as u64;
            at += got;
            if let Some(end) = raw.iter().rposition(|b| *b == b'\n') {
                let rest = raw.split_off(end + 1);
                self.take(&std::mem::replace(&mut raw, rest));
            }
            if got > 0 {
                continue;
            }
            if code.is_some() {
                return Ok(code);
            }
            code = child.try_wait()?.map(|s| s.code().unwrap_or(-1));
            if code.is_some() {
                continue;
            }
            let busy = {
                let n = self.now();
                n.busy() || n.quiet_for() < AWAKE
            };
            let moves = self.now().movable();
            for id in moves {
                self.order(&json!({"subtype": "background_tasks", "tool_use_id": id}));
            }
            self.press();
            if paid && busy && counted.elapsed() > PURSE_LOOK {
                if let Err(why) = purse::open(&wisply_proto::home()) {
                    self.now().error = why;
                    self.cut();
                }
                counted = Instant::now();
            }
            if let Some(quiet) = self.idle() {
                if quiet > IDLE_END {
                    self.end();
                } else if at > LOG_MAX && raw.is_empty() && file.metadata()?.len() == at {
                    file.set_len(0)?;
                    file = OpenOptions::new().read(true).write(true).open(log)?;
                    at = 0;
                }
            }
            thread::sleep(if busy { TICK } else { SLOW_TICK });
        }
    }

    fn take(&self, raw: &[u8]) {
        for line in raw.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let Ok(m) = serde_json::from_slice::<Value>(line) else { continue };
            let foreign = m["type"] == "control_request" && m["request"]["subtype"] != "can_use_tool";
            if foreign {
                let response =
                    json!({"subtype": "error", "request_id": m["request_id"], "error": "not supported here"});
                self.write(&json!({"type": "control_response", "response": response}));
                continue;
            }
            self.took(&m);
        }
    }

    fn took(&self, m: &Value) {
        let news = {
            let mut n = self.now();
            n.hear(m).filter(|_| !n.ending)
        };
        if let Some(news) = news
            && book::learn(&self.id, &news)
        {
            self.now().changed();
        }
        self.heard.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(n: &mut Now, lines: &[&str]) {
        for l in lines {
            n.hear(&serde_json::from_str(l).unwrap());
        }
    }

    #[test]
    fn a_turn_is_followed_from_the_message_to_its_end() {
        let mut n = Now { owed: vec![("u1".into(), "hi".into())], ..Now::default() };
        assert_eq!(n.state(), "starting");
        hear(
            &mut n,
            &[
                r#"{"type":"control_response","response":{"subtype":"success","request_id":"x"}}"#,
                r#"{"type":"system","subtype":"session_state_changed","state":"running"}"#,
                r#"{"type":"command_lifecycle","command_uuid":"u1","state":"started"}"#,
                r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_start","content_block":{"type":"text"}}}"#,
                r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}"#,
                r#"{"type":"stream_event","parent_tool_use_id":"t9","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"helper"}}}"#,
                r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"lo"}}}"#,
            ],
        );
        assert!(n.state() == "working" && n.owed.is_empty() && n.text == "Hello" && !n.aside);
        hear(
            &mut n,
            &[
                r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_start","content_block":{"type":"thinking"}}}"#,
                r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Next"}}}"#,
                r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","delta":{"type":"signature_delta","signature":"x"}}}"#,
            ],
        );
        assert!(n.text == "Next" && n.aside && n.doing == "thinking");
        let rev = n.rev;
        hear(
            &mut n,
            &[
                r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"ls"}}}"#,
            ],
        );
        assert!(n.state() == "waiting" && n.rev > rev);
        hear(&mut n, &[r#"{"type":"control_cancel_request","request_id":"r1"}"#]);
        assert_eq!(n.state(), "working");
        hear(
            &mut n,
            &[
                r#"{"type":"system","subtype":"task_started","task_id":"b1"}"#,
                r#"{"type":"system","subtype":"session_state_changed","state":"idle"}"#,
            ],
        );
        assert!(n.state() == "idle" && n.text.is_empty() && n.tasks.len() == 1);
        hear(&mut n, &[r#"{"type":"system","subtype":"background_tasks_changed","tasks":[]}"#]);
        assert!(n.tasks.is_empty());
    }

    #[test]
    fn a_stop_counts_only_for_the_turn_it_was_meant_for() {
        let mut n = Now { working: true, ready: true, halting: Some(Instant::now()), ..Now::default() };
        n.owed.push(("u2".into(), "next".into()));
        hear(&mut n, &[r#"{"type":"result","subtype":"error_during_execution","errors":["aborted"]}"#]);
        assert!(n.halting.is_none() && n.error.is_empty() && n.state() == "working");
        hear(
            &mut n,
            &[r#"{"type":"result","subtype":"error_during_execution","errors":["[ede_diagnostic] result_type=user"]}"#],
        );
        assert!(n.error.is_empty());
    }

    #[test]
    fn a_long_command_makes_room_for_a_waiting_message() {
        let mut n = Now::default();
        let run = |id: &str, more: &str| {
            format!(
                r#"{{"type":"assistant","parent_tool_use_id":null,"message":{{"id":"m1","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"x"{more}}}}}]}}}}"#
            )
        };
        let done = |id: &str| {
            format!(
                r#"{{"type":"user","parent_tool_use_id":null,"message":{{"content":[{{"type":"tool_result","tool_use_id":"{id}"}}]}}}}"#
            )
        };
        hear(&mut n, &[&run("t1", ""), &run("t2", r#","run_in_background":true"#)]);
        n.steps[0].next = Instant::now();
        assert!(n.movable().is_empty(), "nobody waits");
        n.owed.push(("u1".into(), "stop".into()));
        assert!(n.movable().is_empty(), "the next tool of this message would start too early");
        hear(&mut n, &[&done("t2")]);
        assert_eq!(n.movable(), ["t1"]);
        assert!(n.movable().is_empty(), "not again at once");
        hear(&mut n, &[&done("t1")]);
        assert!(n.steps.is_empty());
    }

    #[test]
    fn waits_that_claude_reports_are_shown() {
        let mut n = Now::default();
        hear(&mut n, &[r#"{"type":"system","subtype":"api_retry","attempt":2,"max_retries":10}"#]);
        assert_eq!(n.doing, "retry 2/10");
        hear(&mut n, &[r#"{"type":"system","subtype":"status","status":"compacting"}"#]);
        assert_eq!(n.doing, "compacting");
        hear(&mut n, &[r#"{"type":"system","subtype":"status","status":null}"#]);
        assert!(n.doing.is_empty());
    }

    #[test]
    fn a_turn_from_before_a_restart_still_counts_as_work() {
        let n = Now { before: 7, ..Now::default() };
        assert!(n.busy() && n.state() == "working");
    }

    #[test]
    fn news_about_the_session_are_passed_on() {
        let mut n = Now::default();
        let init = r#"{"type":"system","subtype":"init","session_id":"s2","permissionMode":"plan"}"#;
        assert_eq!(n.hear(&serde_json::from_str(init).unwrap()), Some(json!({"sid": "s2", "mode": "plan"})));
        hear(&mut n, &[r#"{"type":"result","subtype":"error_during_execution","errors":["first","No model x"]}"#]);
        assert_eq!(n.error, "No model x");
    }
}
