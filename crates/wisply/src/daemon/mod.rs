pub(crate) mod agents;
pub use go::talk_lang;

pub fn phone_ask(home: &std::path::Path, question: &str) {
    agents::note_ask(home, question);
}
mod aside;
mod brain;
mod channels;
mod check;
pub(crate) mod claude;
pub(crate) mod config;
mod ctx;
mod db;
mod desk;
mod docs;
mod doctor;
mod ext;
mod flow;
pub(crate) mod game;
mod go;
mod grep;
mod hosts;
mod hotkey;
mod lane;
pub(crate) mod lean;
pub mod local;
pub(crate) mod media;
pub(crate) mod memory;
mod news;
pub(crate) mod parting;
mod pc;
mod phone;
mod proof;
mod record;
mod refactor;
mod relay;
mod repeat;
mod research;
mod route;
mod routines;
mod secure;
mod servers;
mod skillsync;
mod slop;
mod squeeze;
mod system;
mod think;
mod tokens;
mod web;
mod words;

use std::any::Any;
use std::backtrace::Backtrace;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::panic;
use std::path::PathBuf;
use std::process::{self, ExitCode};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use wisply_core::{Fail, Lane, Log, local_now};
use wisply_proto::{Incoming, Link, Listener, Reply};

use ctx::{Contexts, Ctx};
use hosts::Hosts;

pub const MARKER: &str = "v3";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FIRST_MESSAGE: Duration = Duration::from_secs(10);
const STOPPED: &str = "stopped (Ctrl+Alt+End or wisply abort)";
/// How long `stop` waits for the command that runs, and then for its end. A command that hangs is when `stop` counts.
const STOP_WAIT: Duration = Duration::from_secs(5);
const STOP_END: Duration = Duration::from_secs(2);
const ABORTED: &str = "stopped the running and queued commands";
const LANES: [Lane; 4] = [Lane::Main, Lane::Memory, Lane::Code, Lane::Hook];
const UPDATE_IDLE: u64 = 300;
const UPDATE_CALM: u64 = 10;

fn secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub type Prompts = Vec<(f64, Vec<String>)>;

pub struct Daemon {
    pub home: PathBuf,
    pub pid: u32,
    pub started: Instant,
    pub abort: AtomicBool,
    pub hosts: Hosts,
    pub seen: Mutex<HashSet<String>>,
    pub prompts: Mutex<HashMap<String, Prompts>>,
    token: String,
    log: Log,
    next_id: AtomicU64,
    generation: AtomicU64,
    last_cmd: AtomicU64,
    busy: AtomicUsize,
}

struct Busy<'a>(&'a Daemon);

impl<'a> Busy<'a> {
    fn new(d: &'a Daemon) -> Self {
        d.busy.fetch_add(1, Ordering::Relaxed);
        d.last_cmd.store(secs(), Ordering::Relaxed);
        Busy(d)
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.last_cmd.store(secs(), Ordering::Relaxed);
        self.0.busy.fetch_sub(1, Ordering::Relaxed);
    }
}

pub enum Out {
    Text(String),
    Stop(String),
    Wait(Pending),
}

type Poll = Box<dyn FnMut(&Daemon, &mut Ctx, bool) -> Result<Option<String>, Fail> + Send>;

pub struct Pending {
    due: Instant,
    deadline: Instant,
    interval: Duration,
    slowest: Duration,
    poll: Poll,
}

impl Pending {
    pub fn new(
        timeout: Duration,
        interval: Duration,
        poll: impl FnMut(&Daemon, &mut Ctx, bool) -> Result<Option<String>, Fail> + Send + 'static,
    ) -> Pending {
        Pending::soon(timeout, interval, interval, poll)
    }

    /// Asks after `first`, then at doubled distances up to `slowest`: a quick answer is not held back.
    pub fn soon(
        timeout: Duration,
        first: Duration,
        slowest: Duration,
        poll: impl FnMut(&Daemon, &mut Ctx, bool) -> Result<Option<String>, Fail> + Send + 'static,
    ) -> Pending {
        let now = Instant::now();
        Pending { due: now + first, deadline: now + timeout, interval: first, slowest, poll: Box::new(poll) }
    }

    fn again(&mut self) {
        self.interval = (self.interval * 2).min(self.slowest);
        self.due = Instant::now() + self.interval;
    }

    pub fn settle(mut self, d: &Daemon, ctx: &mut Ctx) -> Result<String, Fail> {
        loop {
            let now = Instant::now();
            if now < self.due {
                thread::sleep(self.due - now);
            }
            let last = Instant::now() >= self.deadline;
            match (self.poll)(d, ctx, last)? {
                Some(text) => return Ok(text),
                None if last => return Err(Fail::new("did not finish in time")),
                None => self.again(),
            }
        }
    }

    fn said_after(wait: Duration, text: String) -> Pending {
        Pending::new(wait, wait, move |_, _, last| if last { Err(Fail::said(text.clone())) } else { Ok(None) })
    }
}

pub struct Req {
    pub argv: Vec<String>,
    pub sid: String,
    pub cut: usize,
    pub used: Option<Vec<String>>,
    step: bool,
    secret: Option<String>,
    cwd: String,
    id: String,
    generation: u64,
    recv: Instant,
    started: Instant,
    reply: SyncSender<Res>,
}

struct Res {
    code: i32,
    out: String,
    image: String,
    stop: bool,
}

impl Res {
    fn new(code: i32, out: impl Into<String>) -> Res {
        Res { code, out: out.into(), image: String::new(), stop: false }
    }
}

enum Work {
    Job(Box<Req>),
    Wake,
}

enum Msg {
    Cmd(Incoming, bool),
    Hello(Map<String, Value>),
}

pub(crate) use agents::{price, scrub};
pub use check::LOG as SELFTEST_LOG;
pub(crate) use claude::{claude_exe, clean as clean_claude_env};
pub use config::{load as load_config, on as config_on};
pub(crate) use doctor::install as net;
pub use doctor::run as doctor;
pub use lean::run as lean;
pub(crate) use media::tools::run_cmd;
#[cfg(windows)]
pub use media::tools::{ffmpeg, run as run_tool, which};
#[cfg(windows)]
pub use media::{multipart, spoken, whisper_service};
pub use memory::bench::run as memory_bench;
#[cfg(windows)]
pub use memory::chat::api_key;
pub use routines::{PRACTICE_ROUNDS, script_check, script_code, script_like, script_piece, script_project};
pub(crate) use routines::{argv_of as step_argv, step_line, transient};
pub use squeeze::{MAX_BYTES as SQUEEZE_MAX_BYTES, USAGE as SQUEEZE_USAGE};
pub(crate) use system::help as help_for;
pub use web::{browser_exe, installed_browsers, no_screen};

pub fn may_serve() -> bool {
    let home = wisply_proto::home();
    !wisply_proto::is_default_home(&home) || home.join(MARKER).is_file()
}

pub fn serve() -> ExitCode {
    let home = wisply_proto::home();
    if let Err(e) = fs::create_dir_all(&home) {
        eprintln!("wisply daemon: cannot use {} ({e})", home.display());
        return ExitCode::FAILURE;
    }
    let mut listener = match Listener::bind(&home) {
        Ok(listener) => listener,
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wisply daemon: cannot listen ({e})");
            return ExitCode::FAILURE;
        }
    };
    let token = match wisply_proto::make_key(&home) {
        Ok(token) => token,
        Err(e) => {
            eprintln!("wisply daemon: cannot make the key in {} ({e})", home.display());
            return ExitCode::FAILURE;
        }
    };
    let _ = fs::write(home.join(MARKER), VERSION);
    let pid = process::id();
    let _ = fs::write(home.join("daemon.pid"), pid.to_string());
    eprintln!("wisply daemon started {VERSION} {} pid {pid}", local_now());
    panic::set_hook(Box::new(|info| {
        let thread = thread::current();
        let name = thread.name().unwrap_or("?");
        eprintln!("{} panic in {name}: {info}\n{}", local_now(), Backtrace::force_capture());
    }));
    for dir in [home.clone(), home.join("pc"), home.join("think")] {
        wisply_core::sweep(&dir);
    }
    let mut sessions = Contexts::default();
    let hosts = Hosts::default();
    hosts.set_epochs(sessions.load(&home));
    let d = Arc::new(Daemon {
        log: Log::new(&home),
        home,
        pid,
        started: Instant::now(),
        abort: AtomicBool::new(false),
        hosts,
        seen: Mutex::new(HashSet::new()),
        prompts: Mutex::new(HashMap::new()),
        token,
        next_id: AtomicU64::new(0),
        generation: AtomicU64::new(0),
        last_cmd: AtomicU64::new(secs()),
        busy: AtomicUsize::new(0),
    });
    memory::index::start(d.home.clone());
    routines::start_shipped(d.home.clone());
    pc::start(d.home.clone());
    local::start(d.home.clone());
    go::start(d.home.clone());
    agents::start(d.home.clone());
    parting::start(d.home.clone());
    relay::start(&d);
    web::rest_windowless(&d);
    servers::start(d.home.clone());
    crate::archive::start(d.home.clone(), || !game::running().is_empty());
    skillsync::start(d.home.clone());
    memory::smart::start(d.home.clone());
    doctor::score::start(&d);
    start_update(&d);
    aside::start(&d);
    let mut sessions = Some(sessions);
    let mut senders = Vec::with_capacity(LANES.len());
    for lane in LANES {
        let (tx, rx) = mpsc::channel();
        let d = Arc::clone(&d);
        let main = lane == Lane::Main;
        let ctxs = if main { sessions.take().unwrap_or_default() } else { Contexts::side() };
        let name = format!("{lane:?}").to_lowercase();
        if thread::Builder::new().name(name).spawn(move || lane::work(&d, &rx, ctxs, main)).is_err() {
            eprintln!("wisply daemon: cannot start the {lane:?} lane");
            return ExitCode::FAILURE;
        }
        senders.push(tx);
    }
    let lanes: Arc<[Sender<Work>]> = senders.into();
    {
        let (d, lanes) = (Arc::clone(&d), Arc::clone(&lanes));
        hotkey::start(move || d.abort_all(&lanes));
    }
    loop {
        match listener.accept() {
            Ok(link) => {
                let (d, lanes) = (Arc::clone(&d), Arc::clone(&lanes));
                let _ = thread::Builder::new().name("conn".into()).spawn(move || handle(&d, link, &lanes));
            }
            Err(_) => thread::sleep(Duration::from_millis(20)),
        }
    }
}

fn leave() -> ! {
    media::tools::end_helpers();
    crate::scout::ready::end();
    process::exit(0)
}

fn start_update(d: &Arc<Daemon>) {
    let (quiet, calm) = (Arc::clone(d), Arc::clone(d));
    let gate = crate::update::Gate {
        game: Box::new(|| !game::running().is_empty()),
        idle: Box::new(move || quiet.free_for(UPDATE_IDLE) && !agents::works()),
        free: Box::new(move || calm.free_for(UPDATE_CALM) && !agents::works()),
    };
    crate::update::start(d.home.clone(), gate);
}

fn handle(d: &Daemon, link: Link, lanes: &[Sender<Work>]) {
    let Ok(raw) = link.recv_within(FIRST_MESSAGE) else { return };
    let (msg, fast) = match decode(&raw) {
        Some(Msg::Cmd(msg, fast)) => (msg, fast),
        Some(Msg::Hello(mut hello)) => {
            let token = hello.remove("token");
            if wisply_proto::same_token(token.as_ref().and_then(Value::as_str).unwrap_or(""), &d.token) {
                d.hosts.serve(&d.home, link, hello);
            }
            return;
        }
        None => return,
    };
    if !wisply_proto::same_token(&msg.token, &d.token) {
        return;
    }
    let name = msg.argv.first().map(|a| a.to_lowercase()).unwrap_or_default();
    // Not a command of anyone: it comes every few seconds and must not keep the daemon looking busy.
    if name == "statusline" && fast {
        let line = crate::statusline::drawn(&d.home, &msg.argv[1..]);
        let reply = Reply { code: i32::from(line.is_none()), image: String::new(), out: line.unwrap_or_default() };
        let _ = link.send(&reply.encode());
        return;
    }
    // The hook that waits for an answer from the phone, for hours if need be: it does not keep the daemon busy either.
    if name == "hook" && fast && msg.argv.get(1).is_some_and(|w| w.starts_with("permission-")) {
        let line = agents::permit(&d.home, &msg.argv[1..]);
        let reply = Reply { code: i32::from(line.is_none()), image: String::new(), out: line.unwrap_or_default() };
        let _ = link.send(&reply.encode());
        return;
    }
    let live =
        agents::live::Ask { home: &d.home, argv: &msg.argv, cwd: &msg.cwd, sid: &msg.sid, body: msg.secret.as_deref() };
    if agents::live::polled(live.argv) {
        let (code, out) = agents::live::run(&live);
        let _ = link.send(&Reply { code, image: String::new(), out }.encode());
        return;
    }
    let _busy = Busy::new(d);
    let res = if agents::live::takes(live.argv) {
        let (code, out) = agents::live::run(&live);
        Res::new(code, out)
    } else if name == "abort" {
        d.abort_all(lanes);
        Res::new(0, ABORTED)
    } else if name == "local-url" {
        let (code, out) = local::url_line(&d.home, &msg.argv[1..]);
        Res::new(code, out)
    } else if name == "helper" {
        let (code, out) = crate::scout::ready::serve(&d.home, &msg.argv[1..]);
        Res::new(code, out)
    } else if name == crate::scout::KEEP {
        let (code, out) = crate::scout::keep_later(&d.home, &msg.argv[1..]);
        Res::new(code, out)
    } else {
        let (reply, answer) = mpsc::sync_channel(1);
        let now = Instant::now();
        let req = Req {
            argv: msg.argv,
            sid: msg.sid,
            cut: 0,
            used: None,
            step: msg.step,
            secret: msg.secret,
            cwd: msg.cwd,
            id: format!("{}.{}", d.pid, d.next_id.fetch_add(1, Ordering::Relaxed) + 1),
            generation: d.generation(),
            recv: now,
            started: now,
            reply,
        };
        let lane = LANES.iter().position(|l| *l == wisply_core::lane(&name)).unwrap_or(0);
        if lanes[lane].send(Work::Job(Box::new(req))).is_err() {
            Res::new(1, "err: the wisply daemon is stopping")
        } else if name == "stop" {
            answer.recv_timeout(STOP_WAIT).unwrap_or_else(|_| {
                d.abort_all(lanes);
                let _ = answer.recv_timeout(STOP_END);
                Res { stop: true, ..Res::new(0, "wisply daemon stopped (with the command that still ran)") }
            })
        } else {
            answer.recv().unwrap_or_else(|_| Res::new(1, "err: the command ended without an answer, see daemon.log"))
        }
    };
    let bytes = if fast {
        Reply { code: res.code, image: res.image, out: res.out }.encode()
    } else {
        let mut v = json!({"out": res.out, "code": res.code});
        if !res.image.is_empty() {
            v["image"] = json!(res.image);
        }
        v.to_string().into_bytes()
    };
    if res.stop {
        crate::headless::rest(&d.home);
        d.release();
    }
    let _ = link.send(&bytes);
    drop(link);
    if res.stop {
        leave();
    }
}

fn decode(raw: &[u8]) -> Option<Msg> {
    if let Some(msg) = Incoming::decode(raw) {
        return Some(Msg::Cmd(msg, true));
    }
    let v: Value = serde_json::from_slice(raw).ok()?;
    if v.get("type").and_then(Value::as_str) == Some("hello") {
        return match v {
            Value::Object(hello) => Some(Msg::Hello(hello)),
            _ => None,
        };
    }
    let text = |key: &str| v.get(key).and_then(Value::as_str).map(String::from);
    let argv = v.get("argv")?.as_array()?.iter().map(|a| a.as_str().map(String::from)).collect::<Option<Vec<_>>>()?;
    let msg = Incoming {
        token: text("token")?,
        cwd: text("cwd").unwrap_or_default(),
        sid: text("sid").unwrap_or_default(),
        secret: text("secret"),
        step: false,
        argv,
    };
    Some(Msg::Cmd(msg, false))
}

impl Daemon {
    pub fn idle_for(&self, quiet: u64) -> bool {
        secs().saturating_sub(self.last_cmd.load(Ordering::Relaxed)) >= quiet
    }

    pub fn free_for(&self, quiet: u64) -> bool {
        self.busy.load(Ordering::Relaxed) == 0 && self.idle_for(quiet)
    }

    pub fn prompts_of(&self, sid: &str) -> Prompts {
        self.prompts.lock().unwrap_or_else(|e| e.into_inner()).get(sid).cloned().unwrap_or_default()
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    fn abort_all(&self, lanes: &[Sender<Work>]) {
        self.abort.store(true, Ordering::SeqCst);
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.hosts.abort();
        for lane in lanes {
            let _ = lane.send(Work::Wake);
        }
    }

    fn release(&self) {
        let _ = fs::remove_file(self.home.join("daemon.pid"));
        if cfg!(not(windows)) {
            let _ = fs::remove_file(wisply_proto::address(&self.home));
        }
    }
}

fn panic_text(panic: &(dyn Any + Send)) -> String {
    let text = match (panic.downcast_ref::<&str>(), panic.downcast_ref::<String>()) {
        (Some(s), _) => (*s).to_string(),
        (_, Some(s)) => s.clone(),
        _ => "unknown".into(),
    };
    text.chars().take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_wire_formats_are_read() {
        let Some(Msg::Cmd(msg, fast)) = decode(b"L2\0ab\0C:/x\0s1\0-\0ping") else { panic!("no L2") };
        assert!(fast && msg.argv == ["ping"] && msg.sid == "s1" && msg.cwd == "C:/x");
        let raw = br#"{"token":"ab","argv":["recall","x"],"sid":"s2","secret":"k"}"#;
        let Some(Msg::Cmd(msg, fast)) = decode(raw) else { panic!("no json") };
        assert!(!fast && msg.argv == ["recall", "x"] && msg.secret.as_deref() == Some("k") && msg.cwd.is_empty());
        let Some(Msg::Hello(hello)) = decode(br#"{"type":"hello","token":"ab","brand":"Brave"}"#) else {
            panic!("no hello")
        };
        assert_eq!(hello.get("brand"), Some(&json!("Brave")));
        assert!(decode(br#"{"argv":["ping"]}"#).is_none());
        assert!(decode(br#"{"token":"ab","argv":[1]}"#).is_none());
        assert!(decode(b"garbage").is_none());
    }

    #[test]
    fn panics_are_named() {
        let caught = panic::catch_unwind(|| panic!("boom {}", 7)).unwrap_err();
        assert_eq!(panic_text(&*caught), "boom 7");
        let caught = panic::catch_unwind(|| panic!("static")).unwrap_err();
        assert_eq!(panic_text(&*caught), "static");
    }
}
