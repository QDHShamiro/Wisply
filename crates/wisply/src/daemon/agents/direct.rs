//! Sessions of the window without a terminal in between: each has one lasting process of its AI that takes messages and
//! orders right away, like T3 Code does it. `direct.json` knows them, since Claude Code only lists its own background
//! sessions. A session moves to a background one and back for what only the screen of Claude Code can do.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::board::{ULTRA, claude_list, flag_value, launch, now};
use super::book::{Known, NAME_MAX, add, book, change, get, has, id_of, known, label};
use super::crew::{self, Member};
use super::line::{self, Line};
use super::model::Row;
use super::setup::{self, Want};
use super::source::hash_of;
use super::transcript::{claude_home, path_of};
use super::{ais, menu, seat};
use crate::call::text::random_hex;
use crate::codemode::shell::kill_tree;
use crate::credits::purse;
use crate::daemon::claude::claude_out;
use crate::daemon::config;
use crate::daemon::local::sys;

pub const FIRST_NAME: usize = 48;
const ORDER_WAIT: Duration = Duration::from_secs(15);
const TITLE_WAIT: Duration = Duration::from_secs(60);
/// Idle processes that stay ready beside the newest one.
const IDLE_MAX: usize = 2;
/// How long the process that had the talk before may take to end.
const FREE_WAIT: Duration = Duration::from_secs(600);
const FREE_LOOK: Duration = Duration::from_millis(100);
#[cfg_attr(not(windows), allow(dead_code))]
const END_WAIT: Duration = Duration::from_secs(4);
/// How long a turn may take to stop before its process is ended.
const STOP_WAIT: Duration = Duration::from_millis(1500);
const STOP_LOOK: Duration = Duration::from_millis(25);
#[cfg_attr(not(windows), allow(dead_code))]
const IN_TERMINAL: &str = "Claude still works: the terminal opens once it is done or stopped";
const NO_CREDITS: &str = "The credits do not pay for Claude Code in a terminal, only for the chat here.";
pub const IN_WINDOW: &str = "this session is open in a terminal window: write there, or close it";

static LINES: LazyLock<Mutex<HashMap<String, Arc<Line>>>> = LazyLock::new(Mutex::default);

pub fn uuid() -> String {
    let h = random_hex(32);
    format!("{}-{}-4{}-a{}-{}", &h[..8], &h[8..12], &h[13..16], &h[17..20], &h[20..])
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn on(home: &Path) -> bool {
    config::on(&config::load(home), "agents_direct")
}

fn line_of(id: &str) -> Option<Arc<Line>> {
    held(&LINES).get(id).cloned()
}

/// A line of Claude that can answer something beside its work.
fn ear(account: &str) -> Option<Arc<Line>> {
    let lines: Vec<_> = held(&LINES).iter().map(|(id, l)| (id.clone(), l.clone())).collect();
    let claude = |id: &str| known(id).map_or(account.is_empty(), |k| k.ai.is_empty() && k.account == account);
    lines.into_iter().find(|(id, l)| l.open_ear() && claude(id)).map(|(_, l)| l)
}

pub fn peeks(account: &str) -> bool {
    ear(account).is_some()
}

/// Asks a Claude that runs anyway. Nothing when none does.
pub fn peek(account: &str, request: &Value, wait: Duration) -> Option<Result<Value, Fail>> {
    ear(account).map(|l| l.peek(request, wait))
}

/// If a process runs with this account.
pub fn uses(account: &str) -> bool {
    let lines: Vec<_> = held(&LINES).iter().filter(|(_, l)| !l.over()).map(|(id, _)| id.clone()).collect();
    lines.iter().any(|id| known(id).is_some_and(|k| k.account == account))
}

/// The lines of the other AIs.
fn others() -> Vec<(String, Arc<Line>)> {
    let lines: Vec<_> = held(&LINES).iter().map(|(id, l)| (id.clone(), l.clone())).collect();
    lines.into_iter().filter(|(id, _)| known(id).is_some_and(|k| !k.ai.is_empty())).collect()
}

/// If another AI is at work: unlike Claude it cannot go on without Wisply.
pub fn works() -> bool {
    others().iter().any(|(_, l)| l.busy())
}

/// Changes when another AI starts, stops or asks: no file of Claude Code tells that.
pub fn mark() -> u64 {
    others().iter().fold(0, |sum, (id, l)| sum.wrapping_add(hash_of((id, l.busy(), l.waits()))))
}

/// The sessions that run here: if one works, and what it waits for. Not the ones the user stopped.
pub fn turns() -> BTreeMap<String, (bool, &'static str)> {
    let lines: Vec<_> = held(&LINES).iter().map(|(id, l)| (id.clone(), l.clone())).collect();
    lines.into_iter().filter(|(_, l)| !l.halted()).map(|(id, l)| (id, (l.busy(), l.waits()))).collect()
}

/// After a start of Wisply: ends what the other AIs left running, which nobody can talk to any more, and says so in
/// the talks that broke off.
pub fn sweep() {
    for k in book(|b| b.values().filter(|k| !k.ai.is_empty()).cloned().collect::<Vec<_>>()) {
        leftover(&k).into_iter().for_each(kill_tree);
        line::mend(&k);
    }
}

/// Only Claude Code has this.
pub fn only_claude(ai: &str) -> Result<(), Fail> {
    if ai.is_empty() { Ok(()) } else { Err(Fail::new(format!("{} cannot do this here.", ais::name(ai)))) }
}

fn going(id: &str) -> Option<Arc<Line>> {
    line_of(id).filter(|l| !l.over())
}

/// The line of a session: the one it has, or a new one. The oldest idle ones give their memory back.
fn line(id: &str) -> Arc<Line> {
    let mut lines = held(&LINES);
    if let Some(l) = lines.get(id).filter(|l| !l.over()) {
        return l.clone();
    }
    let mut idle: Vec<(Duration, Arc<Line>)> = lines.values().filter_map(|l| Some((l.idle()?, l.clone()))).collect();
    idle.sort_by_key(|(quiet, _)| *quiet);
    idle.iter().skip(IDLE_MAX).for_each(|(_, l)| l.end());
    let line = Line::open(id);
    lines.insert(id.to_string(), line.clone());
    line
}

/// A running Claude process with a talk open, as Claude Code writes it down.
#[derive(Default)]
pub struct Holder {
    pub sid: String,
    pub pid: u32,
    pub name: String,
    pub dir: String,
    background: bool,
    pub busy: bool,
    /// It rests, but a command it started still runs.
    pub behind: bool,
    pub waits: String,
    watched: bool,
}

pub fn holders() -> Vec<Holder> {
    let files = fs::read_dir(claude_home().join("sessions")).into_iter().flatten().flatten();
    let read = files.filter_map(|f| serde_json::from_str::<Value>(&fs::read_to_string(f.path()).ok()?).ok());
    read.filter_map(|v| {
        let pid = u32::try_from(v["pid"].as_u64()?).ok()?;
        // A file left behind by a crash can name a number that belongs to another program by now.
        let noted = v["procStart"].as_str().and_then(|s| s.parse::<u64>().ok());
        if cfg!(windows) && sys::started(pid).zip(noted).is_some_and(|(is, was)| is != was) {
            return None;
        }
        Some(Holder {
            sid: v["sessionId"].as_str()?.to_string(),
            pid,
            background: v["kind"] == "bg",
            name: v["name"].as_str().unwrap_or("").to_string(),
            dir: v["cwd"].as_str().unwrap_or("").to_string(),
            busy: v["status"] == "busy",
            behind: v["status"] == "shell",
            waits: v["waitingFor"].as_str().unwrap_or("").to_string(),
            watched: v["unwatched"] != true,
        })
    })
    .filter(|h| sys::alive(h.pid))
    .collect()
}

/// The talks a background process of Claude Code has open while it does nothing.
pub fn idle() -> HashSet<String> {
    holders().into_iter().filter(|h| h.background && !h.busy && h.waits.is_empty()).map(|h| h.sid).collect()
}

fn holder(sid: &str) -> Option<Holder> {
    holders().into_iter().find(|h| h.sid == sid)
}

/// If someone said something in this talk: only then Claude can go on with it.
fn talked(sid: &str) -> bool {
    let Some(file) = path_of(sid).and_then(|p| fs::File::open(p).ok()) else { return false };
    let said = |l: &String| l.contains(r#""type":"user""#) || l.contains(r#""type":"assistant""#);
    BufReader::new(file).lines().map_while(Result::ok).any(|l| said(&l))
}

pub struct Start {
    pub flags: Vec<String>,
    pub dir: PathBuf,
}

fn flags(k: &Known, talked: bool) -> Vec<String> {
    let mut flags: Vec<&str> = match (talked, k.from.as_str()) {
        (true, _) => vec!["--resume", &k.sid],
        (false, "") => vec!["--session-id", &k.sid],
        (false, from) => vec!["--resume", from, "--fork-session", "--session-id", &k.sid],
    };
    for (flag, value) in [("--model", &k.model), ("--effort", &k.effort), ("--permission-mode", &k.mode)] {
        if let Some(v) = flag_value(value) {
            flags.extend([flag, v]);
        }
    }
    if k.ultra && !k.more.iter().any(|f| f == "--settings") {
        flags.extend(["--settings", ULTRA]);
    }
    if !k.name.is_empty() {
        flags.extend(["--name", &k.name]);
    }
    flags.extend(k.more.iter().map(String::as_str));
    flags.into_iter().map(String::from).collect()
}

/// The flags of a new session in a terminal.
pub fn start_flags(want: &Want, name: &str) -> Vec<String> {
    let new = Known {
        sid: uuid(),
        name: label(name, NAME_MAX),
        model: want.model.to_string(),
        effort: want.effort.to_string(),
        mode: want.mode.to_string(),
        ultra: want.ultra == "on",
        ..Known::default()
    };
    flags(&new, false)
}

/// Waits until nothing else has the talk open, then says how to start the process for it. A background session that
/// rests with this talk is ended for that. `ended` hears which process from before a restart still works on its turn,
/// and tells if nobody wants the new one any more.
pub fn begin(id: &str, ended: impl Fn(u32) -> bool) -> Result<Start, Fail> {
    let t0 = Instant::now();
    let (mut k, mut stopped) = (get(id)?, false);
    while let Some(h) = holder(&k.sid) {
        if !h.background && h.pid != k.pid {
            return Err(Fail::new(IN_WINDOW));
        }
        let works = h.busy && h.pid == k.pid;
        if ended(if works { h.pid } else { 0 }) {
            return Err(Fail::new("stopped"));
        }
        if h.background && !h.busy && !stopped {
            stopped = true;
            claude_out(&["stop", id])?;
            continue;
        }
        if t0.elapsed() > FREE_WAIT && !works {
            return Err(Fail::new("another Claude still works in this session"));
        }
        thread::sleep(FREE_LOOK);
    }
    ended(0);
    let talked = talked(&k.sid);
    if !talked && path_of(&k.sid).is_some() {
        // Claude takes a used id only for a talk that has a message.
        k.sid = uuid();
        change(id, |b| b.sid.clone_from(&k.sid));
    }
    Ok(Start { flags: flags(&k, talked), dir: PathBuf::from(&k.dir) })
}

/// A new session: its id, at once. The AI, "" for Claude, starts behind it, with the account, "" for the main login.
pub fn open(ai: &str, account: &str, dir: &Path, name: &str, want: &Want, text: &str) -> Result<String, Fail> {
    let sid = uuid();
    let known = Known {
        sid,
        name: label(name, NAME_MAX),
        ai: ai.to_string(),
        account: account.to_string(),
        ..known_as(dir, want)
    };
    let id = add(known);
    line(&id);
    if !text.is_empty() {
        say(&id, text)?;
    }
    Ok(id)
}

fn known_as(dir: &Path, want: &Want) -> Known {
    Known {
        dir: dir.display().to_string(),
        model: want.model.to_string(),
        effort: want.effort.to_string(),
        mode: want.mode.to_string(),
        ultra: want.ultra == "on",
        started: now(),
        ..Known::default()
    }
}

/// A session that knows the same talk and goes its own way from here.
pub fn fork(row: &Row) -> String {
    let set = now_set(&row.id);
    let word = |key: &str| set[key].as_str().unwrap_or("").to_string();
    let name = format!("{} (branch)", row.name.trim_end_matches(" (branch)"));
    add(Known {
        sid: uuid(),
        account: known(&row.id).map(|k| k.account).unwrap_or_default(),
        moved: known(&row.id).is_some_and(|k| k.moved),
        more: known(&row.id).map_or_else(|| setup::other_flags(&row.id), |k| k.more),
        from: row.sid.clone(),
        name: label(&name, NAME_MAX),
        dir: row.dir.clone(),
        model: word("model"),
        effort: word("effort"),
        mode: word("mode"),
        ultra: row.ultracode,
        started: now(),
        ..Known::default()
    })
}

/// Takes a background session of Claude Code over, when it rests and nobody looks at it in a terminal.
pub fn adopt(row: &Row) -> bool {
    if has(&row.id) {
        return true;
    }
    let job = setup::job(&row.id);
    let open = |key: &str| job["inFlight"][key].as_u64().unwrap_or(0) > 0;
    let held = holder(&row.sid);
    let taken = held.as_ref().is_some_and(|h| h.busy || h.watched || !h.background || !h.waits.is_empty());
    if taken || open("tasks") || open("queued") || !Path::new(&row.dir).is_dir() {
        return false;
    }
    let set = setup::now_set(&row.id);
    let word = |key: &str| set[key].as_str().unwrap_or("").to_string();
    let known = Known {
        sid: row.sid.clone(),
        dir: row.dir.clone(),
        name: row.name.clone(),
        model: word("model"),
        effort: word("effort"),
        mode: word("mode"),
        ultra: row.ultracode,
        started: now(),
        more: setup::other_flags(&row.id),
        ..Known::default()
    };
    book(|b| b.insert(row.id.clone(), known));
    line(&row.id);
    true
}

/// Has the process ready before the message comes.
pub fn warm(id: &str) {
    if get(id).is_ok_and(|k| !in_window(&k)) {
        line(id);
    }
}

/// If the user went on with it in a terminal window of their own.
fn in_window(k: &Known) -> bool {
    k.ai.is_empty() && holder(&k.sid).is_some_and(|h| !h.background && h.pid != k.pid)
}

pub fn busy(id: &str) -> bool {
    going(id).is_some_and(|l| l.busy())
}

pub fn say(id: &str, text: &str) -> Result<(), Fail> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Fail::new("empty text"));
    }
    if let Some(name) = text.strip_prefix("/rename ") {
        change(id, |k| k.name = label(name, NAME_MAX));
        return Ok(());
    }
    let k = get(id)?;
    if in_window(&k) {
        return Err(Fail::new(IN_WINDOW));
    }
    if clears(text) {
        afresh(id);
        return Ok(());
    }
    if k.account == ais::CREDITS {
        purse::open(&wisply_proto::home()).map_err(Fail::new)?;
    }
    let l = line(id);
    l.say(text)?;
    if k.name.is_empty() && !text.starts_with('/') {
        change(id, |k| k.name = label(text, FIRST_NAME));
        if !k.ai.is_empty() {
            return Ok(());
        }
        let (id, text) = (id.to_string(), text.to_string());
        thread::spawn(move || title(&id, &l, &text));
    }
    Ok(())
}

/// If this empties the talk.
pub fn clears(text: &str) -> bool {
    matches!(text.trim(), "/clear" | "/new" | "/reset")
}

/// The session goes on at once with an empty talk and a process of its own; the one before ends behind it.
fn afresh(id: &str) {
    let old = held(&LINES).remove(id);
    let sid = known(id).map(|k| k.sid).unwrap_or_default();
    match &old {
        Some(l) => l.leave(),
        None => drop(halt(id)),
    }
    change(id, |k| {
        k.sid = uuid();
        (k.from, k.talk) = (String::new(), String::new());
        (k.pid, k.born, k.used, k.talked) = (0, 0, 0, false);
    });
    if let Some(l) = old {
        let id = id.to_string();
        thread::spawn(move || {
            close(&l);
            // One that was just taken over from the background may not have been ended for it yet.
            if holder(&sid).is_some_and(|h| h.background) {
                claude_out(&["stop", &id]).ok();
            }
        });
    }
    line(id);
}

/// Claude names the session by its first message, unless the user was faster.
fn title(id: &str, line: &Line, text: &str) {
    let first = label(text, FIRST_NAME);
    let ask = json!({"subtype": "generate_session_title", "description": text, "persist": true});
    let Ok(answer) = line.wait_for(&ask, TITLE_WAIT) else { return };
    if let Some(name) = answer["title"].as_str().filter(|t| !t.is_empty()) {
        change(id, |k| {
            if k.name == first {
                k.name = label(name, NAME_MAX);
            }
        });
    }
}

/// Changes a running session within milliseconds; one that rests starts with it the next time.
pub fn set(id: &str, want: &Want) -> Result<Value, Fail> {
    let k = get(id)?;
    if let Some(l) = going(id) {
        let level = |v: &str| json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": v}});
        let ultra = json!({"ultracode": if want.ultra == "on" { json!(true) } else { Value::Null }});
        let none = Want::default;
        let orders = [
            (
                Want { model: want.model, ..none() },
                want.model,
                k.model.as_str(),
                json!({"subtype": "set_model", "model": want.model}),
            ),
            (Want { effort: want.effort, ..none() }, want.effort, k.effort.as_str(), level(want.effort)),
            (
                Want { ultra: want.ultra, ..none() },
                want.ultra,
                "",
                json!({"subtype": "apply_flag_settings", "settings": ultra}),
            ),
            (
                Want { mode: want.mode, ..none() },
                want.mode,
                k.mode.as_str(),
                json!({"subtype": "set_permission_mode", "mode": want.mode}),
            ),
        ];
        for (one, value, old, order) in orders {
            if !value.is_empty() && value != old {
                l.ask(&order, ORDER_WAIT)?;
                // One by one: when the next is refused, this one counts already.
                note(id, &one);
            }
        }
    }
    note(id, want);
    Ok(now_set(id))
}

fn note(id: &str, want: &Want) {
    change(id, |k| {
        for (slot, value) in [(&mut k.model, want.model), (&mut k.effort, want.effort), (&mut k.mode, want.mode)] {
            if !value.is_empty() {
                *slot = value.to_string();
            }
        }
        if !want.ultra.is_empty() {
            k.ultra = want.ultra == "on";
        }
    });
}

/// What a session is set to, no matter which way it runs.
pub fn now_set(id: &str) -> Value {
    known(id).map_or_else(
        || setup::now_set(id),
        |k| json!({"model": k.model, "effort": k.effort, "mode": k.mode, "ultracode": k.ultra}),
    )
}

/// Stops the turn. Returns at once: the state of the session tells when it is over.
pub fn halt(id: &str) -> Result<(), Fail> {
    match going(id) {
        Some(l) => l.halt(),
        // Left over from before Wisply started again: nothing listens there any more.
        None => leftover(&get(id)?).into_iter().for_each(kill_tree),
    }
    Ok(())
}

/// Takes a waiting message back.
pub fn back(id: &str, text: &str) -> Result<(), Fail> {
    going(id).ok_or_else(|| Fail::new("this session has ended"))?.back(text)
}

fn leftover(k: &Known) -> Option<u32> {
    if !k.ai.is_empty() {
        // The number alone can belong to another program by now.
        return (k.born > 0 && sys::started(k.pid) == Some(k.born)).then_some(k.pid);
    }
    holder(&k.sid).filter(|h| h.pid == k.pid).map(|h| h.pid)
}

pub fn answer(id: &str, key: &str, picked: &[usize], own: &str) -> Result<(), Fail> {
    let nothing = || Fail::new(format!("{} asks nothing right now", ais::name(&known(id).unwrap_or_default().ai)));
    going(id).ok_or_else(nothing)?.answer(key, picked, own)
}

pub fn question(id: &str) -> Value {
    going(id).and_then(|l| l.question()).unwrap_or_else(|| json!({"text": "", "options": [], "needs": "", "waits": ""}))
}

fn close(l: &Line) {
    // An answer that is cut off is only kept if the turn stops first.
    l.halt();
    let t0 = Instant::now();
    while l.busy() && t0.elapsed() < STOP_WAIT {
        thread::sleep(STOP_LOOK);
    }
    l.cut();
}

/// Ends the process of a session. The session stays and goes on with the next message.
pub fn end(id: &str) {
    match going(id) {
        Some(l) => close(&l),
        None => drop(halt(id)),
    }
}

/// What the window shows of the turn that runs now; its `rev` changes with every bit of it.
pub fn live(sid: &str) -> Option<Value> {
    let id = id_of(sid)?;
    Some(line_of(&id).map_or_else(|| json!({"rev": 0, "state": "off"}), |l| l.json()))
}

pub fn last_words(id: &str) -> String {
    line_of(id).map(|l| l.json()["text"].as_str().unwrap_or("").to_string()).unwrap_or_default()
}

/// If this needs the screen of Claude Code: a line for the shell, or a command that opens a screen.
pub fn needs_screen(text: &str) -> bool {
    let command = text.trim().strip_prefix('/').map(|t| t.split_whitespace().next().unwrap_or(""));
    text.trim_start().starts_with('!') || command.is_some_and(|c| c != "rename" && menu::on_screen(c))
}

/// Another login for a session that rests: the talk stays, the next message starts Claude with that account.
pub fn account(id: &str, to: &str) -> Result<(), Fail> {
    let k = get(id)?;
    only_claude(&k.ai)?;
    let ai = ais::get(to)?;
    if ai.speaks != ais::Speaks::Claude {
        return Err(Fail::new(format!("{} is no account of Claude: start a new session with it.", ai.name)));
    }
    if ai.account() == k.account {
        return Ok(());
    }
    if in_window(&k) {
        return Err(Fail::new(IN_WINDOW));
    }
    if ai.id == ais::CREDITS {
        purse::open(&wisply_proto::home()).map_err(Fail::new)?;
    } else if ais::state(&ai, false)["state"] == "signin" {
        return Err(Fail::new(format!("{} is not signed in: do that on the page of the AI programs.", ai.name)));
    }
    ai.ready()?;
    hand_over(id, &k, "Claude still works: change the account once it is done or stopped")?;
    change(id, |k| (k.account, k.moved) = (ai.account().to_string(), true));
    Ok(())
}

/// If something it started still runs behind its turns: that would end with its process.
pub fn tasks(id: &str) -> bool {
    going(id).is_some_and(|l| l.json()["tasks"].as_u64() > Some(0))
}

/// Ends the process of a resting session, so that another one can go on with the talk.
fn hand_over(id: &str, k: &Known, busy: &str) -> Result<(), Fail> {
    if going(id).map_or_else(|| leftover(k).is_some(), |l| l.busy()) {
        return Err(Fail::new(busy));
    }
    if let Some(l) = line_of(id) {
        l.end();
        let t0 = Instant::now();
        while !l.gone() && t0.elapsed() < END_WAIT {
            thread::sleep(FREE_LOOK / 4);
        }
        if !l.gone() {
            l.cut();
        }
    }
    Ok(())
}

/// The screen of Claude Code for a session with an account of its own: the flags it starts with and the account. The
/// background sessions of Claude Code only know the main login, so this one ends with its terminal.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn to_terminal(id: &str) -> Option<Result<(Vec<String>, ais::Ai), Fail>> {
    let k = known(id).filter(|k| k.ai.is_empty() && !k.account.is_empty())?;
    if k.account == ais::CREDITS {
        return Some(Err(Fail::new(NO_CREDITS)));
    }
    let ready = || {
        let ai = ais::of_session(&k)?;
        ai.ready()?;
        hand_over(id, &k, IN_TERMINAL)?;
        Ok((flags(&k, talked(&k.sid)), ai))
    };
    Some(ready())
}

/// Gives a resting session to a terminal window of the user: the flags Claude starts with there, and its account.
pub fn to_window(id: &str) -> Result<(Vec<String>, String, Known), Fail> {
    let k = get(id)?;
    only_claude(&k.ai)?;
    if k.account == ais::CREDITS {
        return Err(Fail::new(NO_CREDITS));
    }
    if in_window(&k) {
        return Err(Fail::new(IN_WINDOW));
    }
    let ai = ais::of_session(&k)?;
    hand_over(id, &k, IN_TERMINAL)?;
    Ok((flags(&k, talked(&k.sid)), ai.id, k))
}

/// Moves a resting session to a background one of Claude Code, which has a terminal: its id there.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn to_background(id: &str) -> Result<String, Fail> {
    let k = get(id)?;
    only_claude(&k.ai)?;
    if !k.account.is_empty() {
        return Err(Fail::new("Only a session with the main login can move to the background."));
    }
    hand_over(id, &k, IN_TERMINAL)?;
    let talked = talked(&k.sid);
    let want = Want { model: &k.model, effort: &k.effort, mode: &k.mode, ultra: if k.ultra { "on" } else { "" } };
    let mut more: Vec<&str> = match (talked, k.from.as_str()) {
        (true, _) => vec!["--resume", &k.sid],
        (false, "") => vec![],
        (false, from) => vec!["--resume", from, "--fork-session"],
    };
    more.extend(k.more.iter().map(String::as_str));
    let new = launch(&k.name, Path::new(&k.dir), "", &want, &more)?;
    book(|b| b.remove(id));
    if new != id {
        // Claude Code goes on in a copy: the one before would stand in the list a second time.
        crew::change(&wisply_proto::home(), |c| {
            let own = c.entry(id.to_string()).or_default();
            let moved = std::mem::replace(own, Member { hidden: true, ..own.clone() });
            c.insert(new.clone(), moved);
        })?;
    }
    let _ = claude_list();
    Ok(new)
}

/// Puts these sessions into the list of Claude Code, which does not know them or takes them for terminal windows.
pub fn merge(list: Value) -> Value {
    let known = book(|b| b.clone());
    let Value::Array(mut rows) = list else { return list };
    seat::mark(&wisply_proto::home(), &mut rows);
    if known.is_empty() {
        return Value::Array(rows);
    }
    let held = holders();
    for (id, k) in &known {
        let mut line = going(id);
        let own = line.as_ref().map_or(k.pid, |l| l.pid());
        let other = held.iter().find(|h| h.sid == k.sid && h.pid != own);
        // Someone went on with it elsewhere. While it is taken over from there, or at work here, it stays here.
        if other.is_some() && line.as_ref().is_none_or(|l| l.idle().is_some()) {
            line.take().inspect(|l| l.end());
            if other.is_some_and(|h| h.background) {
                book(|b| b.remove(id));
                continue;
            }
        }
        let other = held.iter().find(|h| h.sid == k.sid && line.is_none());
        rows.retain(|r| r["sessionId"] != k.sid.as_str() && r["id"] != id.as_str());
        rows.push(row(id, k, line.as_deref(), other));
    }
    Value::Array(rows)
}

fn row(id: &str, k: &Known, line: Option<&Line>, other: Option<&Holder>) -> Value {
    let busy = line.is_some_and(Line::busy) || other.is_some_and(|h| h.busy);
    let window = other.is_some_and(|h| h.pid != k.pid);
    let waits: &str = line.map_or_else(|| other.map_or("", |h| h.waits.as_str()), |l| l.waits());
    let state = match (busy, waits) {
        (_, w) if !w.is_empty() => "blocked",
        (true, _) => "working",
        _ => "done",
    };
    let mut v = json!({
        "id": id, "sessionId": k.sid, "name": k.name, "cwd": k.dir, "ultracode": k.ultra,
        "kind": if window { "interactive" } else { "background" },
        "startedAt": k.started * 1000, "status": if busy { "busy" } else { "idle" }, "state": state,
    });
    if !waits.is_empty() {
        v["waitingFor"] = json!(waits);
    }
    if let Some(pid) = line.map(Line::pid).filter(|p| *p > 0) {
        v["pid"] = json!(pid);
    }
    if !k.account.is_empty() {
        v["account"] = json!(k.account);
    }
    // Claude's talk says these itself.
    if !k.ai.is_empty() {
        for (key, value) in [("ai", &k.ai), ("model", &k.model), ("effort", &k.effort)] {
            v[key] = json!(value);
        }
        v["context"] = json!(k.used);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::agents::board::safe_id;

    #[test]
    fn ids_look_like_those_of_claude() {
        let id = uuid();
        let parts: Vec<usize> = id.split('-').map(str::len).collect();
        assert!(parts == [8, 4, 4, 4, 12] && safe_id(&id) && id != uuid());
    }

    #[test]
    fn a_process_starts_with_what_was_chosen() {
        let k = Known {
            sid: "s1".into(),
            model: "haiku".into(),
            mode: "plan".into(),
            name: "A b".into(),
            ..Known::default()
        };
        assert_eq!(flags(&k, false).join(" "), "--session-id s1 --model haiku --permission-mode plan --name A b");
        assert!(flags(&k, true).starts_with(&["--resume".into(), "s1".into()]));
        let branch = Known { sid: "s2".into(), from: "s1".into(), ultra: true, ..Known::default() };
        assert_eq!(flags(&branch, false)[..5].join(" "), "--resume s1 --fork-session --session-id s2");
        assert_eq!(flags(&branch, false)[5], "--settings");
    }

    #[test]
    fn only_screens_and_shell_lines_leave_the_direct_way() {
        for text in ["!ls", "/permissions", "/resume abc"] {
            assert!(needs_screen(text), "{text}");
        }
        for text in ["hello", "/compact", "/clear", "/rename x", "a /permissions b"] {
            assert!(!needs_screen(text), "{text}");
        }
        assert!(clears(" /clear ") && !clears("/clear all") && !clears("clear"));
    }

    #[test]
    fn a_session_is_a_row_like_those_of_claude() {
        let k = Known { sid: "s1".into(), pid: 7, started: 5, ..Known::default() };
        let v = row("a1", &k, None, None);
        assert_eq!(
            (v["state"].as_str(), v["kind"].as_str(), v["startedAt"].as_i64()),
            (Some("done"), Some("background"), Some(5000))
        );
        let window = Holder { sid: "s1".into(), pid: 9, busy: true, ..Holder::default() };
        let v = row("a1", &k, None, Some(&window));
        assert!(v["kind"] == "interactive" && v["state"] == "working");
    }
}
