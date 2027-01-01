use std::collections::{BTreeMap, HashSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};
use wisply_core::local_parts;

use super::board::{self, now, resume, start_fresh, stop};
use super::book;
use super::crew;
use super::direct;
use super::events::{emit, show};
use super::limit::{Change, Guard};
use super::live;
use super::model::{Row, Status};
use super::plain;
use super::quiet;
use super::rotate;
use super::seat::{self, RESUME_TEXT};
use super::source::Source;
use super::switch;
use super::transcript::claude_home;
use crate::daemon::config;
use crate::daemon::pc;

const POLL: Duration = Duration::from_secs(15);
/// How long a session has to stay done until it is told.
const HOLD: Duration = Duration::from_secs(4);
const PEEK: Duration = Duration::from_secs(1);
const OFF_POLL: Duration = Duration::from_secs(30);
const BOARD_STALE_S: i64 = 120;
const BOARD_AGAIN_S: i64 = 60;
/// A full look even when no file changed, for a session whose program died without writing it down.
const FULL: Duration = Duration::from_secs(180);
/// The same while no session works and none waits for its limit to end: starting Claude Code would bring nothing new.
const CALM: Duration = Duration::from_secs(900);

#[derive(Debug, PartialEq)]
pub struct Note {
    pub kind: &'static str,
    pub id: Option<String>,
    pub title: String,
    pub body: String,
}

fn clock(at: i64) -> String {
    let [_, _, _, h, m, _] = local_parts(at as f64);
    format!("{h:02}:{m:02}")
}

pub fn notes_for(changes: &[Change], rows: &[Row]) -> Vec<Note> {
    let mut notes = Vec::new();
    let mut limited: Vec<&Row> = Vec::new();
    for c in changes {
        let Some(row) = rows.iter().find(|r| r.id == c.id) else { continue };
        let name = called(row);
        match (c.old, c.new) {
            (Some(Status::Running), Status::Done) => {
                notes.push(Note {
                    kind: "done",
                    id: Some(row.id.clone()),
                    title: format!("{name} is done"),
                    body: row.last_line.clone(),
                });
            }
            (Some(Status::Running), Status::Error) | (None, Status::Error) => {
                notes.push(Note {
                    kind: "done",
                    id: Some(row.id.clone()),
                    title: format!("{name} failed"),
                    body: row.last_line.clone(),
                });
            }
            (_, Status::Waiting) => {
                notes.push(Note {
                    kind: "waiting",
                    id: Some(row.id.clone()),
                    title: format!("{name} is waiting"),
                    body: row.last_line.clone(),
                });
            }
            (_, Status::Limit) => limited.push(row),
            _ => {}
        }
    }
    match limited.as_slice() {
        [] => {}
        [one] => notes.push(Note {
            kind: "limit",
            id: Some(one.id.clone()),
            title: "usage limit reached".into(),
            body: one
                .reset_at
                .map_or_else(|| one.name.clone(), |at| format!("{} resumes after {}", one.name, clock(at))),
        }),
        many => {
            let at = many.iter().filter_map(|r| r.reset_at).max();
            notes.push(Note {
                kind: "limit",
                id: None,
                title: "usage limit reached".into(),
                body: format!(
                    "{} sessions stopped{}",
                    many.len(),
                    at.map_or_else(String::new, |a| format!(", back after {}", clock(a)))
                ),
            });
        }
    }
    notes
}

/// What a message on this PC says about it.
fn called(row: &Row) -> &str {
    if row.name.is_empty() { &row.dir_short } else { &row.name }
}

/// A session that asks: what it wants, in the words it uses.
fn wants(row: &Row, ask: &Value) -> (String, String) {
    let (name, text) = (called(row), ask["text"].as_str().unwrap_or("").trim());
    let line = text.lines().map(|l| l.trim_start_matches(['#', ' '])).find(|l| !l.is_empty()).unwrap_or("");
    match ask["kind"].as_str() {
        Some("question") => (format!("{name} has a question"), line.to_string()),
        Some("plan") => (format!("{name} has a plan for you"), line.to_string()),
        Some("tool") => {
            let tool = ask["title"].as_str().unwrap_or("");
            let sep = if tool.is_empty() || line.is_empty() { "" } else { ": " };
            (format!("{name} needs your OK"), format!("{tool}{sep}{line}"))
        }
        _ => (format!("{name} is waiting for you"), if line.is_empty() { row.last_line.clone() } else { line.into() }),
    }
}

fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "")
}

/// Several at once become one message, which opens the list.
fn one(mut said: Vec<(String, String, String)>) -> Option<(String, String, String)> {
    if said.len() < 2 {
        return said.pop();
    }
    let names: Vec<String> = said.into_iter().map(|(title, ..)| title).collect();
    Some((format!("{} sessions have news", names.len()), names.join(", "), "agents".into()))
}

/// Windows shows no message at all, or none from Wisply.
#[cfg(windows)]
pub fn muted() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::HSTRING;

    let off = |key: &str, name: &str| {
        let (key, name) =
            (HSTRING::from(format!(r"Software\Microsoft\Windows\CurrentVersion\{key}")), HSTRING::from(name));
        let (mut value, mut size) = (1u32, 4u32);
        let into = Some((&raw mut value).cast());
        let got =
            unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_DWORD, None, into, Some(&raw mut size)) };
        got.is_ok() && value == 0
    };
    off("PushNotifications", "ToastEnabled")
        || off(&format!(r"Notifications\Settings\{}", wisply_pc::notify::APP), "Enabled")
}

#[cfg(not(windows))]
pub fn muted() -> bool {
    false
}

fn log_line(home: &Path, text: &str) {
    let dir = home.join("agents");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join("guard.log")) {
        let _ = writeln!(f, "{} {text}", wisply_core::local_now());
    }
}

/// Decides when the list of sessions is asked for again, and keeps the last one until then.
#[derive(Default)]
pub struct Gate {
    source: Source,
    mark: Option<u64>,
    settle: bool,
    full: Option<Instant>,
    rows: Vec<Row>,
    board: (String, i64),
    ended: HashSet<String>,
    /// Done since the last look: the next message may already be on its way, so they are told after one more.
    held: Vec<Note>,
    /// The limit each session in a terminal was told about.
    told: BTreeMap<String, i64>,
}

impl Gate {
    /// After a change the next look is a full one too: the transcript can be written later than the state.
    fn due(&mut self, mark: Option<u64>, now: Instant) -> bool {
        let changed = mark.is_none() || mark != self.mark;
        let busy = self.rows.iter().any(|r| matches!(r.status, Status::Running | Status::Limit));
        let old = self.full.is_none_or(|t| now.duration_since(t) >= if busy { FULL } else { CALM });
        let due = changed || old || self.settle;
        self.settle = changed;
        self.mark = mark;
        due
    }

    /// The notes to tell now, out of the ones held back and the new ones.
    fn ripe(&mut self, notes: Vec<Note>) -> Vec<Note> {
        let still = |n: &Note| {
            let row = self.rows.iter().find(|r| Some(&r.id) == n.id.as_ref());
            row.is_some_and(|r| matches!(r.status, Status::Done | Status::Error))
        };
        let mut out: Vec<Note> = std::mem::take(&mut self.held).into_iter().filter(still).collect();
        let (later, now): (Vec<_>, Vec<_>) = notes.into_iter().partition(|n| n.kind == "done");
        self.held = later;
        out.extend(now);
        out
    }

    fn look(&mut self, fetch: impl FnOnce() -> Option<Vec<Row>>) -> bool {
        let mark = self.source.mark(&claude_home()).map(|m| m.wrapping_add(direct::mark()));
        let now = Instant::now();
        if self.due(mark, now) {
            self.full = None;
            let Some(rows) = fetch() else { return false };
            (self.rows, self.full) = (rows, Some(now));
        }
        true
    }
}

fn write_board(home: &Path, rows: &[Row], guard: &Guard, at: i64, last: &mut (String, i64)) {
    let count = |s: Status| rows.iter().filter(|r| r.status == s).count();
    let reset = if guard.hit() && guard.reset_at() > 0 { clock(guard.reset_at()) } else { String::new() };
    let mut body = serde_json::json!({
        "running": count(Status::Running),
        "waiting": count(Status::Waiting),
        "limit": count(Status::Limit),
        "reset": reset,
    });
    let said = body.to_string();
    if said == last.0 && at - last.1 < BOARD_AGAIN_S {
        return;
    }
    *last = (said, at);
    body["t"] = at.into();
    let dir = home.join("agents");
    let _ = std::fs::create_dir_all(&dir);
    let _ = wisply_core::save(dir.join("board.json"), body.to_string());
}

pub fn status_line(home: &Path) -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(home.join("agents").join("board.json")).ok()?).ok()?;
    if now() - v["t"].as_i64()? > BOARD_STALE_S {
        return None;
    }
    let n = |k: &str| v[k].as_i64().unwrap_or(0);
    Some(format!("agents | {} running | {} waiting | {} limit", n("running"), n("waiting"), n("limit")))
}

fn flag(cfg: &Map<String, Value>, key: &str) -> bool {
    config::on(cfg, key)
}

/// Tells the user on this PC, unless they look at that session or play. Nothing about the agents of a session: their
/// news is for the one that started them.
fn tell(home: &Path, notes: &[Note], rows: &[Row]) {
    #[cfg(windows)]
    if notes.is_empty() || crate::daemon::game::in_front() {
        return;
    }
    let crew = crew::load(home);
    let news = notes.iter().filter_map(|n| {
        let Some(id) = &n.id else { return Some((n.title.clone(), n.body.clone(), "agents".into())) };
        let row = rows.iter().find(|r| &r.id == id)?;
        if crew.get(id).is_some_and(|m| m.hidden || !m.parent.is_empty()) || live::seen(&row.sid) {
            return None;
        }
        let (title, body) =
            if n.kind == "waiting" { wants(row, &live::asked(row)) } else { (n.title.clone(), row.last_line.clone()) };
        Some((title, body, format!("agents/{id}")))
    });
    if let Some((title, body, page)) = one(news.collect()) {
        show(&plain(&title), &plain(&body), Some(&page));
    }
}

type Turns = BTreeMap<String, (bool, &'static str)>;

/// The sessions that worked a moment ago and now rest or ask.
fn stopped(old: &Turns, new: &Turns) -> Vec<String> {
    let rests = |t: &(bool, &str)| !t.0 || !t.1.is_empty();
    let news = new.iter().filter(|(id, t)| rests(t) && old.get(*id).is_some_and(|o| o.0 && o != *t));
    news.map(|(id, _)| id.clone()).collect()
}

/// The sessions that run in Wisply itself say within a second what they do. Asking Claude Code for its list takes
/// seconds, and a short turn is over before that.
#[derive(Default)]
struct Near {
    turns: Turns,
    held: Vec<(Instant, Note)>,
}

impl Near {
    /// What to tell now. A turn that ended is told once the session stays at rest.
    fn news(&mut self, turns: Turns, now: Instant, rows: impl FnOnce() -> Vec<Row>) -> (Vec<Note>, Vec<Row>) {
        let ids = stopped(&self.turns, &turns);
        self.turns = turns;
        self.held.retain(|(_, n)| n.id.as_ref().and_then(|id| self.turns.get(id)).is_some_and(|t| !t.0));
        if ids.is_empty() && !self.held.iter().any(|h| now.duration_since(h.0) >= HOLD) {
            return (Vec::new(), Vec::new());
        }
        let rows = rows();
        let status = |id: &String| rows.iter().find(|r| &r.id == id).map(|r| r.status);
        let changes = ids.into_iter().filter_map(|id| {
            let new = status(&id).filter(|s| matches!(s, Status::Done | Status::Error | Status::Waiting))?;
            Some(Change { id, old: Some(Status::Running), new })
        });
        let fresh = notes_for(&changes.collect::<Vec<_>>(), &rows);
        let (later, mut out): (Vec<_>, Vec<_>) = fresh.into_iter().partition(|n| n.kind == "done");
        self.held.extend(later.into_iter().map(|n| (now, n)));
        let (ripe, held): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.held).into_iter().partition(|h| now.duration_since(h.0) >= HOLD);
        self.held = held;
        out.extend(ripe.into_iter().map(|h| h.1));
        (out, rows)
    }
}

fn near(home: &Path) {
    let mut near = Near::default();
    loop {
        thread::sleep(PEEK);
        let (notes, rows) = near.news(direct::turns(), Instant::now(), board::near_rows);
        if !notes.is_empty() {
            let cfg = config::load(home);
            if flag(&cfg, "agents") && flag(&cfg, "agents_notify") {
                tell(home, &notes, &rows);
            }
        }
    }
}

pub fn tick(home: &Path, guard: &mut Guard, gate: &mut Gate) {
    let cfg = config::load(home);
    seats(home, &cfg, guard, &mut gate.told);
    // An old list would tell the guard that a session went away or stays at its limit.
    if !gate.look(|| board::snapshot(true).ok().filter(|_| board::trouble().is_none())) {
        return;
    }
    let at = now();
    let rows = &gate.rows;
    write_board(home, rows, guard, at, &mut gate.board);
    let before = (guard.full.clone(), guard.waiting.clone(), guard.last.clone());
    let changes = guard.observe(rows, at);
    let toast = flag(&cfg, "agents_notify");
    let mut notes = notes_for(&changes, rows);
    let playing = pc::facts(home).playing;
    let mode = switch::mode(&cfg);
    if mode == "ask" {
        offer(home, &mut notes, rows, guard, at);
    }
    for n in &notes {
        emit(home, n.kind, n.id.as_deref(), &n.title, &n.body, false);
    }
    let here = |n: &Note| n.kind != "limit" && n.id.as_ref().is_some_and(|id| book::has(id));
    let ripe = gate.ripe(notes.into_iter().filter(|n| !here(n)).collect());
    if toast {
        tell(home, &ripe, &gate.rows);
    }
    let rows = &gate.rows;
    let mut due = Vec::new();
    if flag(&cfg, "agents_resume") {
        due = guard.due(at, playing);
    }
    if mode == "auto" && !playing {
        go_on(home, rows, guard, at, toast);
    }
    if (guard.full.clone(), guard.waiting.clone(), guard.last.clone()) != before || !due.is_empty() {
        guard.save(home);
    }
    for w in due {
        let name = rows.iter().find(|r| r.id == w.id).map_or("session", |r| r.name.as_str());
        let fresh = rotate::plan(&cfg, &w.sid, RESUME_TEXT).and_then(|p| {
            start_fresh(&rotate::name(name), &w.dir, &p.prompt, &p.model, &p.effort).ok().map(|()| p.context)
        });
        if let Some(context) = fresh {
            let _ = stop(&w.id);
            log_line(home, &format!("rotated {} ({}k tokens) into a fresh session", w.id, context / 1000));
            emit(
                home,
                "resumed",
                Some(&w.id),
                "session rotated",
                &format!("{name} continues fresh with a handoff instead of {}k tokens of context", context / 1000),
                toast,
            );
            continue;
        }
        match resume(&w.sid, &w.dir, RESUME_TEXT) {
            Ok(()) => {
                log_line(home, &format!("resumed {}", w.id));
                emit(
                    home,
                    "resumed",
                    Some(&w.id),
                    "session resumed",
                    &format!("{name} continues after the limit"),
                    toast,
                );
            }
            Err(e) => log_line(home, &format!("resume {} failed: {}", w.id, e.msg)),
        }
    }
    end_quiet(home, &cfg, gate, at);
}

/// Claude in a terminal says itself what it does, so this needs no list of Claude Code.
fn seats(home: &Path, cfg: &Map<String, Value>, guard: &mut Guard, told: &mut BTreeMap<String, i64>) {
    let (full, toast) = (guard.full.clone(), flag(cfg, "agents_notify"));
    for n in seat::watch(home, switch::mode(cfg), pc::facts(home).playing, guard, told) {
        log_line(home, &format!("terminal {}: {}, {}", n.sid, n.title, n.body));
        emit(home, n.kind, None, &n.title, &n.body, toast);
    }
    if guard.full != full {
        guard.save(home);
    }
}

/// The message about a limit asks right away if the session should go on with another account.
fn offer(home: &Path, notes: &mut [Note], rows: &[Row], guard: &Guard, at: i64) {
    for n in notes.iter_mut().filter(|n| n.kind == "limit") {
        let row = n.id.as_ref().and_then(|id| rows.iter().find(|r| &r.id == id));
        if let Some((row, to)) = row.and_then(|r| Some((r, switch::offer(home, r, guard, at)?))) {
            n.title = format!("{} is at its limit: go on with {}?", called(row), to.name);
        }
    }
}

/// Sessions at their limit go on with another account that is known to have room. Each is tried once per limit.
fn go_on(home: &Path, rows: &[Row], guard: &mut Guard, at: i64, toast: bool) {
    for i in 0..guard.waiting.len() {
        let w = guard.waiting[i].clone();
        let Some(row) = rows.iter().find(|r| r.id == w.id).filter(|_| !w.resumed && !w.tried) else { continue };
        // What still runs behind it would end with the change.
        if !book::has(&w.id) || direct::tasks(&w.id) {
            continue;
        }
        let Some(to) = switch::offer(home, row, guard, at).filter(|o| o.used.is_some()) else { continue };
        guard.waiting[i].tried = true;
        match direct::account(&w.id, &to.id).and_then(|()| resume(&w.sid, &w.dir, RESUME_TEXT)) {
            Ok(()) => {
                guard.waiting[i].resumed = true;
                log_line(home, &format!("{} goes on with account {}", w.id, to.id));
                let said = format!("{} continues with {}", called(row), to.name);
                emit(home, "resumed", Some(&w.id), "account changed", &said, toast);
            }
            Err(e) => log_line(home, &format!("account of {} not changed: {}", w.id, e.msg)),
        }
    }
}

/// One session per look, so a long list never starts a pile of programs at once, and none during a game.
fn end_quiet(home: &Path, cfg: &Map<String, Value>, gate: &mut Gate, at: i64) {
    let days = quiet::days(cfg);
    let agents = crew::load(home).into_iter().filter(|(_, m)| !m.parent.is_empty()).map(|(id, _)| id);
    let mut known = quiet::Known { idle: direct::idle(), agents: agents.collect(), ..Default::default() };
    if quiet::overdue(&gate.rows, at, days, &known, &gate.ended).is_none() || pc::facts(home).playing {
        return;
    }
    let Some(pins) = quiet::pinned(&claude_home()) else { return };
    known.pins = pins;
    let Some(row) = quiet::overdue(&gate.rows, at, days, &known, &gate.ended) else { return };
    let name = if row.name.is_empty() { &row.dir_short } else { &row.name };
    let said = match stop(&row.id) {
        Ok(()) => format!(
            "ended {} ({name}), quiet for {} days: claude attach {} brings it back",
            row.id,
            (at - row.since) / 86_400,
            row.id
        ),
        Err(e) => format!("ending {} failed: {}", row.id, e.msg),
    };
    log_line(home, &said);
    let id = row.id.clone();
    gate.ended.insert(id);
}

pub fn start(home: PathBuf) {
    let own = home.clone();
    let _ = thread::Builder::new().name("agent-news".into()).spawn(move || near(&own));
    let _ = thread::Builder::new().name("agents".into()).spawn(move || {
        let mut guard = Guard::load(&home);
        let mut gate = Gate::default();
        loop {
            let cfg = config::load(&home);
            plain::keep(&home, &cfg);
            if !flag(&cfg, "agents") {
                thread::sleep(OFF_POLL);
                continue;
            }
            if panic::catch_unwind(AssertUnwindSafe(|| tick(&home, &mut guard, &mut gate))).is_err() {
                eprintln!("wisply agents: a check failed, see the panic above");
            }
            thread::sleep(if gate.held.is_empty() { POLL } else { HOLD });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::agents::api::fake::row;

    fn change(id: &str, old: Option<Status>, new: Status) -> Change {
        Change { id: id.into(), old, new }
    }

    #[test]
    fn finishing_waiting_and_limits_become_short_notes() {
        let mut a = row("a", Status::Done);
        a.last_line = "all green".into();
        let b = row("b", Status::Waiting);
        let c = row("c", Status::Limit);
        let d = row("d", Status::Limit);
        let rows = vec![a, b, c, d];
        let changes = vec![
            change("a", Some(Status::Running), Status::Done),
            change("b", Some(Status::Running), Status::Waiting),
            change("c", Some(Status::Running), Status::Limit),
            change("d", None, Status::Limit),
        ];
        let notes = notes_for(&changes, &rows);
        let kinds: Vec<&str> = notes.iter().map(|n| n.kind).collect();
        assert_eq!(kinds, ["done", "waiting", "limit"]);
        assert_eq!(notes[0].body, "all green");
        assert!(notes[2].id.is_none() && notes[2].body.starts_with("2 sessions stopped"), "{:?}", notes[2]);
    }

    #[test]
    fn the_list_is_asked_for_on_a_change_once_after_it_and_every_few_minutes() {
        let (mut g, t) = (Gate { rows: vec![row("a", Status::Running)], ..Gate::default() }, Instant::now());
        let mut due = |mark, s| {
            let due = g.due(mark, t + Duration::from_secs(s));
            if due {
                g.full = Some(t + Duration::from_secs(s));
            }
            due
        };
        let looks: Vec<bool> =
            [(1, 0), (1, 15), (1, 30), (1, 45), (2, 60), (2, 75), (2, 90), (2, 240), (2, 255), (2, 270)]
                .into_iter()
                .map(|(m, s)| due(Some(m), s))
                .collect();
        assert_eq!(looks, [true, true, false, false, true, true, false, false, true, false]);
        assert!(due(None, 285) && due(None, 300), "without the files every look is a full one");
        let mut calm = Gate { rows: vec![row("a", Status::Done), row("b", Status::Waiting)], ..Gate::default() };
        (calm.mark, calm.full) = (Some(1), Some(t));
        let looks = [255, 885, 900].map(|s| calm.due(Some(1), t + Duration::from_secs(s)));
        assert_eq!(looks, [false, false, true], "nothing works, so nothing can die");
    }

    #[test]
    fn a_session_is_told_done_only_if_it_stays_so_and_several_become_one() {
        let done = |id: &str| notes_for(&[change(id, Some(Status::Running), Status::Done)], &[row(id, Status::Done)]);
        let mut g = Gate { rows: vec![row("a", Status::Done), row("b", Status::Done)], ..Gate::default() };
        assert!(g.ripe(done("a").into_iter().chain(done("b")).collect()).is_empty() && g.held.len() == 2);
        g.rows[1].status = Status::Running;
        let told = g.ripe(Vec::new());
        assert_eq!(told.iter().filter_map(|n| n.id.as_deref()).collect::<Vec<_>>(), ["a"], "b went on");
        assert!(g.ripe(Vec::new()).is_empty(), "told once");
        let said = |t: &str| (t.to_string(), String::new(), format!("agents/{t}"));
        assert_eq!(one(vec![]), None);
        assert_eq!(one(vec![said("a")]), Some(said("a")));
        let both = one(vec![said("a is done"), said("b has a question")]).unwrap();
        assert_eq!(both, ("2 sessions have news".into(), "a is done, b has a question".into(), "agents".into()));
    }

    #[test]
    fn a_session_that_runs_here_is_told_at_once_and_once() {
        let t = |all: &[(&str, bool, &'static str)]| -> Turns {
            all.iter().map(|(id, busy, w)| (id.to_string(), (*busy, *w))).collect()
        };
        let t0 = Instant::now();
        let mut near = Near::default();
        let mut says = |turns: &[(&str, bool, &'static str)], s: u64, status: Status| -> Vec<&'static str> {
            let rows = || {
                let mut r = row("a", status);
                r.last_line = "ok".into();
                vec![r]
            };
            near.news(t(turns), t0 + Duration::from_secs(s), rows).0.iter().map(|n| n.kind).collect()
        };
        assert!(says(&[("a", false, "")], 0, Status::Done).is_empty(), "opened, not done");
        assert!(says(&[("a", true, "")], 1, Status::Running).is_empty());
        assert_eq!(says(&[("a", true, "a question")], 2, Status::Waiting), ["waiting"]);
        assert!(says(&[("a", true, "a question")], 3, Status::Waiting).is_empty(), "told once");
        assert!(says(&[("a", false, "")], 4, Status::Done).is_empty(), "held back first");
        assert_eq!(says(&[("a", false, "")], 8, Status::Done), ["done"]);
        assert!(says(&[("a", false, "")], 20, Status::Done).is_empty());
        says(&[("a", true, "")], 21, Status::Running);
        says(&[("a", false, "")], 22, Status::Done);
        assert!(says(&[("a", true, "")], 24, Status::Running).is_empty());
        assert!(says(&[("a", true, "")], 30, Status::Running).is_empty(), "it went on");
        assert!(
            says(&[], 31, Status::Done).is_empty() && says(&[], 40, Status::Done).is_empty(),
            "stopped by the user"
        );
    }

    #[test]
    fn a_message_says_what_the_session_wants() {
        assert_eq!(plain("**Context:** add `a.txt`"), "Context: add a.txt");
        let mut r = row("a", Status::Waiting);
        (r.name, r.last_line) = ("site".into(), "last words".into());
        let says = |v: Value| wants(&r, &v);
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let q = serde_json::json!({"kind": "question", "text": "Blue or green?"});
        assert_eq!(says(q), pair("site has a question", "Blue or green?"));
        let plan = serde_json::json!({"kind": "plan", "text": "\n# New login\nsteps"});
        assert_eq!(says(plan), pair("site has a plan for you", "New login"));
        let tool = serde_json::json!({"kind": "tool", "title": "Bash", "text": "npm test"});
        assert_eq!(says(tool), pair("site needs your OK", "Bash: npm test"));
        assert_eq!(says(Value::Null), pair("site is waiting for you", "last words"));
    }

    #[test]
    fn quiet_changes_make_no_note() {
        let rows = vec![row("a", Status::Done), row("b", Status::Running), row("c", Status::Done)];
        let changes = vec![
            change("a", Some(Status::Waiting), Status::Done),
            change("b", None, Status::Running),
            change("c", None, Status::Done),
            change("gone", Some(Status::Running), Status::Done),
        ];
        assert!(notes_for(&changes, &rows).is_empty());
        let single = notes_for(&[change("a", Some(Status::Running), Status::Limit)], &[row("a", Status::Limit)]);
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].id.as_deref(), Some("a"));
    }
}
