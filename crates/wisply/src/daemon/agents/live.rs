//! Sessions under control: the Sessions page of the window, and the agents one session starts for its work.
//! These commands run on the thread of their caller, never in a lane: opening a session takes seconds, waiting minutes.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Call, Fail, parse};

use super::ais;
use super::board::{claude_list, held_list, launch, now, resume, rows_all, safe_id, stop, sure_list, trouble};
use super::book;
use super::chat;
use super::cmd;
use super::crew::{self, Crew, Member};
use super::direct;
use super::helpers;
use super::keep;
use super::line;
use super::menu;
use super::model::{Row, Status};
use super::prompt;
use super::seat;
use super::setup::{self, Want};
use super::switch;
#[cfg(windows)]
use super::term;
use super::transcript;
use super::usage;
use super::work;
use crate::daemon::claude::{Tab, claude_out, log_tail};
use crate::daemon::config;
#[cfg(windows)]
use crate::daemon::go::dictate;
#[cfg(windows)]
use crate::daemon::local::speech;

const VERBS: &[&str] = &[
    "sessions", "read", "question", "pick", "break", "back", "open", "term", "keys", "size", "close", "say", "stop",
    "start", "wait", "screen", "yes", "ask", "hide", "reopen", "set", "setup", "commands", "files", "keep", "picture",
    "tasks", "changes", "fork", "warm", "cool", "ai", "hear", "seat", "window",
];
/// The window asks these again and again; they must not make the daemon look busy.
const POLLED: &[&str] = &["sessions", "read", "term", "warm", "cool", "hear"];
/// Sessions that ended longer ago only show when the window asks for all.
const RECENT_S: i64 = 3 * 24 * 3600;
const MAX_AGENTS: usize = 3;
const WAIT_S: u64 = 600;
const WAIT_LOOK: Duration = Duration::from_secs(2);
const CAME_BACK: Duration = Duration::from_millis(2500);
#[cfg_attr(not(windows), allow(dead_code))]
const TERM_WAIT: Duration = Duration::from_secs(8);
const READ_WAIT: Duration = Duration::from_secs(8);
/// The longest break between two looks of the window at the session it shows.
const READ_GAP: Duration = Duration::from_secs(3);
/// The session the window shows, and when it last asked for it.
static SEEN: Mutex<Option<(String, Instant)>> = Mutex::new(None);
const READ_LOOK: Duration = Duration::from_millis(40);
/// How often a talk without a file is looked for.
const FILE_LOOK: u32 = 8;
const PROMPT_MAX: usize = 8000;
/// How long Claude may take to stop what it asked for.
const REFUSED: Duration = Duration::from_secs(10);
const REFUSED_LOOK: Duration = Duration::from_millis(200);
/// How Claude Code calls it when one of its own screens is open, not a question.
const DIALOG: &str = "dialog open";
const PANEL: &str = "panel: this command opened a screen of its own in the terminal of the session";
const START_LINE: &str = "wisply agents start <name> --model haiku --effort low --file task.md";

pub struct Ask<'a> {
    pub home: &'a Path,
    pub argv: &'a [String],
    pub cwd: &'a str,
    pub sid: &'a str,
    pub body: Option<&'a str>,
}

fn verb(argv: &[String]) -> Option<&str> {
    let verb = argv.get(1)?.as_str();
    (argv[0].eq_ignore_ascii_case("agents") && VERBS.contains(&verb)).then_some(verb)
}

pub fn takes(argv: &[String]) -> bool {
    verb(argv).is_some()
}

pub fn polled(argv: &[String]) -> bool {
    verb(argv).is_some_and(|v| POLLED.contains(&v))
}

struct Session {
    row: Row,
    /// What Claude waits for on its screen, like "permission prompt".
    waits: String,
    own: Member,
}

fn sessions(crew: &Crew) -> Result<Vec<Session>, Fail> {
    Ok(known(crew, &sure_list()?))
}

/// For what counts the agents of a session: without the list of Claude Code there would seem to be none.
fn all_sessions(crew: &Crew) -> Result<Vec<Session>, Fail> {
    Ok(known(crew, &claude_list()?))
}

fn known(crew: &Crew, list: &Value) -> Vec<Session> {
    let waits = |row: &Row| {
        let mine = |r: &&Value| r["id"] == row.id.as_str() || (!row.background && r["sessionId"] == row.sid.as_str());
        let found = list.as_array().into_iter().flatten().find(mine);
        found.and_then(|r| r["waitingFor"].as_str()).unwrap_or("").to_string()
    };
    once_each(rows_all(list, now()))
        .into_iter()
        .map(|row| {
            let own = crew.get(&row.id).cloned().unwrap_or_default();
            Session { waits: waits(&row), own, row }
        })
        .collect()
}

/// An ended background session that goes on in a terminal window is in the list twice: the window counts.
fn once_each(rows: Vec<Row>) -> Vec<Row> {
    let windows: Vec<String> = rows.iter().filter(|r| !r.background).map(|r| r.sid.clone()).collect();
    let ended = |r: &Row| r.background && !matches!(r.status, Status::Running | Status::Waiting);
    rows.into_iter().filter(|r| !(ended(r) && windows.contains(&r.sid))).collect()
}

impl Session {
    fn agent(&self) -> bool {
        !self.own.parent.is_empty()
    }

    fn busy(&self) -> bool {
        !self.waits.is_empty() || matches!(self.row.status, Status::Running | Status::Waiting)
    }

    fn word(&self) -> &'static str {
        if self.waits.is_empty() { self.row.status.word() } else { Status::Waiting.word() }
    }

    fn json(&self, all: &[Session]) -> Value {
        let mut v = self.row.json();
        // After /clear the session talks under a new id, but it is still called by the first one.
        let first = self.own.parent.get(..8).unwrap_or(&self.own.parent);
        let by = |same: &dyn Fn(&&Session) -> bool| all.iter().filter(|_| self.agent()).find(same);
        let parent = by(&|s| s.row.sid == self.own.parent).or_else(|| by(&|s| s.row.id == first));
        v["status"] = json!(self.word());
        v["sid"] = json!(self.row.sid);
        v["background"] = json!(self.row.background);
        v["dir"] = json!(self.row.dir);
        v["waits"] = json!(self.waits);
        v["context"] = json!(self.row.context);
        v["agent"] = json!(self.agent());
        v["parent"] = json!(parent.map_or("", |p| p.row.id.as_str()));
        v["ultracode"] = json!(self.row.ultracode);
        v["hidden"] = json!(self.own.hidden && !self.busy());
        // What only Claude Code has.
        let claude = self.row.ai.is_empty();
        let term = claude && self.row.account != ais::CREDITS;
        v["can"] =
            json!({"term": term, "window": term && cfg!(windows), "fork": claude, "ultra": claude, "under": claude});
        v
    }
}

/// What the window lists: the sessions of the last days with the `pinned` ones, or every one.
fn shown(all: &[Session], every: bool, pinned: &str, plans: &Value) -> Value {
    let at = now();
    let pinned: Vec<&str> = pinned.split(',').filter(|p| !p.is_empty()).collect();
    let kept = |s: &Session| pinned.contains(&s.row.id.as_str()) || pinned.contains(&s.row.sid.as_str());
    let recent = |s: &&Session| every || s.busy() || kept(s) || at - s.row.since < RECENT_S;
    let rows = all.iter().filter(recent).map(|s| {
        let mut v = s.json(all);
        v["helpers"] = json!(if s.row.ai.is_empty() { helpers::of(&s.row.sid, s.busy()) } else { Vec::new() });
        v
    });
    let rows: Vec<Value> = rows.collect();
    let version = env!("CARGO_PKG_VERSION");
    json!({"older": all.len() - rows.len(), "rows": rows, "now": at, "writes": cfg!(windows), "plans": plans, "version": version})
}

/// Something is not in the list. When Claude Code gave none, that may be the reason.
fn lost(what: &str, hint: &str) -> Fail {
    Fail::hint(trouble().map_or_else(|| what.to_string(), |why| format!("{what} ({why})")), hint)
}

/// A session by its id, else an agent of the caller by name, else the only session with that name.
fn find<'a>(all: &'a [Session], who: &str, sid: &str) -> Result<&'a Session, Fail> {
    if let Some(s) = all.iter().find(|s| s.row.id == who) {
        return Ok(s);
    }
    let newest = |mine: &dyn Fn(&&Session) -> bool| all.iter().filter(mine).max_by_key(|s| s.row.since);
    if let Some(s) = newest(&|s| s.agent() && s.own.name == who && s.own.parent == sid) {
        return Ok(s);
    }
    let mut named = all.iter().filter(|s| s.own.name == who || s.row.name == who);
    match (named.next(), named.next()) {
        (Some(s), None) => Ok(s),
        (Some(_), Some(_)) => Err(Fail::hint(format!("more than one session is called '{who}'"), "wisply agents")),
        _ => Err(lost(&format!("no session '{who}'"), "wisply agents")),
    }
}

/// The talk of a session or of one of its helpers.
fn path_of(sid: &str) -> Option<PathBuf> {
    if helpers::is(sid) { helpers::path(sid) } else { transcript::path_of(sid) }
}

fn writable(s: &Session) -> Result<(), Fail> {
    if s.row.background {
        return Ok(());
    }
    Err(Fail::new("this session runs in a terminal window of its own: write there"))
}

#[cfg(windows)]
fn write(s: &Session, text: &str) -> Result<bool, Fail> {
    term::say(&s.row.id, &s.row.sid, &s.row.dir, text, !s.busy())
}

#[cfg(not(windows))]
fn write(s: &Session, text: &str) -> Result<bool, Fail> {
    if s.busy() {
        return Err(Fail::new("Claude still works in this session: wait until it is done"));
    }
    resume(&s.row.sid, &s.row.dir, text).map(|()| false)
}

#[cfg(windows)]
fn press(s: &Session, keys: &[&str]) -> Result<(), Fail> {
    writable(s)?;
    term::press(&s.row.id, &s.row.dir, keys)
}

#[cfg(not(windows))]
fn press(_: &Session, _: &[&str]) -> Result<(), Fail> {
    Err(crate::daemon::route::later("answering a running Claude session on this system (use claude attach <id>)"))
}

fn say(s: &Session, text: &str) -> Result<bool, Fail> {
    writable(s)?;
    if !s.waits.is_empty() {
        return Err(Fail::new(format!("Claude waits for an answer first ({})", s.waits)));
    }
    write(s, text)
}

/// A reply from the phone or `agents say`, to a session known as a row.
pub fn reply(home: &Path, row: &Row, text: &str) -> Result<(), Fail> {
    if !cfg!(windows) {
        return resume(&row.sid, &row.dir, text);
    }
    if book::has(&row.id) {
        if old_way(home, &row.id, text) {
            return by_screen(&row.id, text).map(|_| ());
        }
        return direct::say(&row.id, text);
    }
    let crew = crew::load(home);
    let all = sessions(&crew)?;
    say(find(&all, &row.id, "")?, text).map(|_| ())
}

fn question(s: &Session) -> Value {
    if s.row.background {
        return prompt::read(&s.row.id, &s.row.sid, &s.waits);
    }
    json!({"text": "", "options": [], "needs": "", "waits": s.waits})
}

/// What a session asks right now, in the shape the window gets it.
pub fn asked(row: &Row) -> Value {
    match (book::has(&row.id), row.background) {
        (true, _) => direct::question(&row.id),
        (_, true) => prompt::read(&row.id, &row.sid, ""),
        _ => Value::Null,
    }
}

/// If the user looks at this session: the window is in front and shows it.
pub fn seen(sid: &str) -> bool {
    let shown = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let open = shown.as_ref().is_some_and(|(s, at)| s == sid && at.elapsed() < READ_WAIT + READ_GAP);
    #[cfg(windows)]
    return open && crate::daemon::game::front() == "wisply-ui.exe";
    #[cfg(not(windows))]
    open
}

/// The talk, or what is new since `--from`, with what Claude does right now on the direct way. `--wait` answers once one
/// of them has changed.
fn read(c: &Call, sid: &str) -> Result<String, Fail> {
    if !safe_id(sid) {
        return Err(Fail::new("bad session id"));
    }
    let number = |key: &str| c.val(key).and_then(|v| v.parse::<u64>().ok());
    let (mut path, mut live) = (path_of(sid), direct::live(sid));
    if let Some(from) = number("from").filter(|_| c.on("wait")) {
        let until = Instant::now() + READ_WAIT;
        let same = |live: &Option<Value>| live.as_ref().and_then(|l| l["rev"].as_u64()) == number("rev");
        for look in 1.. {
            let grown = path.as_ref().is_some_and(|p| chat::grown(p, from));
            if grown || !same(&live) || Instant::now() > until {
                break;
            }
            thread::sleep(READ_LOOK);
            if path.is_none() && look % FILE_LOOK == 0 {
                path = path_of(sid);
            }
            live = direct::live(sid);
        }
    }
    let found = path.as_ref().and_then(|path| match number("from") {
        Some(from) => chat::after(path, from),
        None => chat::before(path, number("before")),
    });
    // A talk that could not be read once goes on from the same place the next time.
    let mut v = match (found, number("from")) {
        (Some(v), _) => v,
        (None, Some(from)) => json!({"items": [], "to": from}),
        (None, None) if path.is_some() => return Err(Fail::new("could not read this talk")),
        (None, None) => json!({"items": [], "from": 0, "to": 0}),
    };
    if path.is_none() {
        // A branch gets its copy of the talk with its first message.
        let job = setup::job(sid.get(..8).unwrap_or(sid));
        v["branch"] = json!(book::branch(sid) || job["copiedFromSessionId"].is_string());
    }
    if let Some(items) = v["items"].as_array_mut() {
        items.retain(|i| i["k"] != chat::SETTING);
    }
    v["live"] = json!(live);
    Ok(v.to_string())
}

fn folder(ask: &Ask, c: &Call) -> Result<PathBuf, Fail> {
    let dir = c.val("dir").filter(|d| !d.is_empty()).unwrap_or(ask.cwd);
    let dir = Path::new(ask.cwd).join(dir);
    if dir.is_dir() { Ok(dir) } else { Err(Fail::new(format!("no folder {}", dir.display()))) }
}

fn prompt_arg(text: &str) -> String {
    let text = text.trim();
    if text.starts_with('-') { format!(" {text}") } else { text.to_string() }
}

/// `ai` is "" for Claude. Another one says itself which words it knows.
fn wanted<'a>(c: &'a Call, ai: &str) -> Result<Want<'a>, Fail> {
    let val = |key: &str| c.val(key).unwrap_or("");
    let mut want = Want { model: val("model"), effort: val("effort"), mode: val("mode"), ultra: val("ultracode") };
    if !ai.is_empty() {
        if want.ultra == "on" {
            direct::only_claude(ai)?;
        }
        want.ultra = "";
        let modes = if ai == "codex" { line::codex_modes() } else { menu::modes(ai) };
        if !want.mode.is_empty() && !modes.is_empty() && !modes.iter().any(|m| m == want.mode) {
            let what = format!("{} has no mode '{}'", ais::name(ai), want.mode);
            return Err(Fail::hint(what, format!("--mode {}", modes.join(", "))));
        }
        return Ok(want);
    }
    if !want.effort.is_empty() && !setup::known_level(want.effort) {
        return Err(Fail::hint(format!("no effort '{}'", want.effort), "--effort low, medium, high, xhigh or max"));
    }
    if !want.mode.is_empty() && !setup::known_mode(want.mode) {
        return Err(Fail::hint(
            format!("no mode '{}'", want.mode),
            "--mode default, acceptEdits, plan, auto or bypassPermissions",
        ));
    }
    if !matches!(want.ultra, "" | "on" | "off") {
        return Err(Fail::hint(format!("no ultracode '{}'", want.ultra), "--ultracode on or off"));
    }
    Ok(want)
}

const NO_ACCOUNT: &str = "the account only changes in a session that rests and runs in Wisply itself";

/// Changes the model, the effort, the mode or ultracode of one session; the defaults of the user stay as they are.
fn set(s: &Session, c: &Call) -> Result<String, Fail> {
    if c.val("account").is_some() {
        return Err(Fail::new(NO_ACCOUNT));
    }
    let want = wanted(c, "")?;
    if [want.model, want.effort, want.mode, want.ultra].iter().all(|w| w.is_empty()) {
        return Err(Fail::hint("set what?", "wisply agents set <name> --model sonnet --effort high --mode plan"));
    }
    writable(s)?;
    if !s.waits.is_empty() {
        return Err(Fail::new(format!("Claude waits for an answer first ({})", s.waits)));
    }
    #[cfg(not(windows))]
    return Err(crate::daemon::route::later(
        "changing a running Claude session on this system (use claude attach <id>)",
    ));
    #[cfg(windows)]
    {
        let before = setup::now_set(&s.row.id);
        setup::set(&s.row.id, &s.row.sid, &s.row.dir, &want)?;
        Ok(setup::written(&s.row.id, &before, &want).to_string())
    }
}

/// What is not said comes from the settings of the AI.
fn fill<'a>(want: &mut Want<'a>, set: &'a ais::Set) {
    for (slot, usual) in [(&mut want.model, &set.model), (&mut want.effort, &set.effort), (&mut want.mode, &set.mode)] {
        if slot.is_empty() {
            *slot = usual;
        }
    }
}

/// A new session from the window; `--under=<id>` makes it an agent of that one. Without `--ai` it is the AI for new
/// sessions, and what is not said comes from its settings.
fn open(ask: &Ask, c: &Call) -> Result<String, Fail> {
    let dir = folder(ask, c)?;
    let said = c.pos[1..].join(" ");
    let text = ask.body.unwrap_or(&said).trim();
    let under = c.val("under").filter(|u| !u.is_empty());
    let ai = match c.val("ai").filter(|a| !a.is_empty()) {
        Some(ai) => ais::get(ai)?,
        None if under.is_some() => ais::get(&under.and_then(book::known).unwrap_or_default().account)?,
        None => ais::get(&ais::chosen())?,
    };
    let (set, account) = (ais::set_of(&ai.id), ai.account());
    let ai = if ai.speaks == ais::Speaks::Claude { "" } else { &ai.of };
    let (name, mut want) = (c.val("name").unwrap_or(""), wanted(c, ai)?);
    fill(&mut want, &set);
    if !ai.is_empty() {
        if under.is_some() {
            direct::only_claude(ai)?;
        }
        // Kiro could not write files in a folder whose path ended with a separator.
        let dir: PathBuf = dir.components().collect();
        return direct::open(ai, account, &dir, name, &want, text).map(|id| json!({"id": id}).to_string());
    }
    let parent = match under {
        Some(id) => {
            let crew = crew::load(ask.home);
            let all = sessions(&crew)?;
            Some(find(&all, id, "")?.row.sid.clone())
        }
        None => None,
    };
    // A background session of Claude Code only knows the main login.
    let id = if !account.is_empty() || direct::on(ask.home) && !direct::needs_screen(text) {
        direct::open("", account, &dir, name, &want, text)?
    } else {
        if text.chars().count() > PROMPT_MAX {
            return Err(Fail::new(format!("too long: {PROMPT_MAX} letters at most, put the rest in a file")));
        }
        launch(name, &dir, &prompt_arg(text), &want, &[])?
    };
    if let Some(parent) = parent {
        let own = Member { parent, name: name.to_string(), ..Member::default() };
        crew::change(ask.home, |c| drop(c.insert(id.clone(), own)))?;
    }
    Ok(json!({"id": id}).to_string())
}

/// A second session that knows the same talk and goes its own way from here; the first one stays as it is.
fn fork(home: &Path, s: &Session) -> Result<String, Fail> {
    direct::only_claude(&s.row.ai)?;
    if !safe_id(&s.row.sid) || path_of(&s.row.sid).is_none() {
        return Err(Fail::new("nothing was said in this session yet"));
    }
    if direct::on(home) || !s.row.account.is_empty() {
        return Ok(json!({"id": direct::fork(&s.row)}).to_string());
    }
    let now = direct::now_set(&s.row.id);
    let set = |key: &str| now[key].as_str().unwrap_or("");
    let ultra = if s.row.ultracode { "on" } else { "" };
    let want = Want { model: set("model"), effort: set("effort"), mode: set("mode"), ultra };
    let name = format!("{} (branch)", s.row.name.trim_end_matches(" (branch)"));
    let id = launch(&name, Path::new(&s.row.dir), "", &want, &["--resume", &s.row.sid, "--fork-session"])?;
    Ok(json!({"id": id}).to_string())
}

fn cap(c: &Call) -> Result<usize, Fail> {
    match c.val("max") {
        None => Ok(MAX_AGENTS),
        Some("unlimited") => Ok(usize::MAX),
        Some(n) => n.parse().map_err(|_| Fail::hint(format!("--max {n} is no number"), "--max 5 or --max unlimited")),
    }
}

fn start(ask: &Ask, c: &Call) -> Result<String, Fail> {
    let name = c.pos.get(1).ok_or_else(|| Fail::hint("which name?", START_LINE))?;
    crew::name_ok(name)?;
    let task = match c.val("file") {
        Some(file) => std::fs::read_to_string(Path::new(ask.cwd).join(file))
            .map_err(|e| Fail::new(format!("could not read {file}: {e}")))?,
        None => c.pos[2..].join(" "),
    };
    if task.trim().is_empty() {
        return Err(Fail::hint("an agent needs a task", START_LINE));
    }
    if !safe_id(ask.sid) || ask.sid == wisply_proto::WINDOW_SID {
        return Err(Fail::new("agents belong to a Claude session: run this inside one"));
    }
    let max = cap(c)?;
    let dir = folder(ask, c)?;
    let crew = crew::load(ask.home);
    let all = all_sessions(&crew)?;
    if all.iter().any(|s| s.agent() && s.row.sid == ask.sid) {
        return Err(Fail::new("an agent starts no agents: do it yourself or say so in your answer"));
    }
    let going: Vec<&str> =
        all.iter().filter(|s| s.own.parent == ask.sid && s.busy()).map(|s| s.own.name.as_str()).collect();
    if going.contains(&name.as_str()) {
        return Err(Fail::new(format!("an agent '{name}' already works for you")));
    }
    if going.len() >= max {
        return Err(Fail::hint(
            format!("{} agents work already ({})", going.len(), going.join(", ")),
            "wisply agents wait, or --max 5 when the user said so",
        ));
    }
    let (work, prompt) = crew::prepare(ask.home, ask.sid, name, &task)?;
    let told = std::fs::read_to_string(&prompt).unwrap_or_default();
    let first = if told.chars().count() <= PROMPT_MAX {
        prompt_arg(&told)
    } else {
        format!("Read {} and do exactly what it says.", prompt.display())
    };
    let id = launch(name, &dir, &first, &wanted(c, "")?, &["--add-dir", &work.display().to_string()])?;
    let own = Member {
        parent: ask.sid.to_string(),
        name: name.clone(),
        folder: work.display().to_string(),
        ..Member::default()
    };
    crew::change(ask.home, |c| drop(c.insert(id.clone(), own)))?;
    Ok(format!(
        "started agent {name} ({id}), its answer goes to {}: wisply agents wait {name}",
        work.join("RESULT.md").display()
    ))
}

fn mine<'a>(all: &'a [Session], names: &[String], sid: &str) -> Result<Vec<&'a Session>, Fail> {
    if !names.is_empty() {
        return names.iter().map(|n| find(all, n, sid)).collect();
    }
    let own: Vec<&Session> = all.iter().filter(|s| s.agent() && s.own.parent == sid && !s.own.hidden).collect();
    if own.is_empty() { Err(lost("no agents here", START_LINE)) } else { Ok(own) }
}

fn seconds(text: Option<&str>) -> u64 {
    let Some(text) = text else { return WAIT_S };
    let (number, unit) = text.split_at(text.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len());
    number.parse::<u64>().map_or(WAIT_S, |n| n * if unit == "m" { 60 } else { 1 })
}

fn report(s: &Session) -> String {
    let name = if s.own.name.is_empty() { &s.row.name } else { &s.own.name };
    if !s.waits.is_empty() {
        let q = if book::has(&s.row.id) { direct::question(&s.row.id) } else { question(s) };
        let options = q["options"].as_array().into_iter().flatten().enumerate();
        let options: Vec<String> = options.map(|(i, o)| format!("  {}. {}", i + 1, o.as_str().unwrap_or(""))).collect();
        return format!(
            "{name} waits for an answer: {}\n{}\n{}\nanswer: wisply agents yes {name} (option 1) | wisply agents pick {name} {}",
            s.waits,
            q["text"].as_str().unwrap_or(""),
            options.join("\n"),
            if q["many"] == true { "1,3 (all that apply)" } else { "<n>" }
        );
    }
    if s.busy() {
        return format!("{name} still works: {}", s.row.last_line);
    }
    match s.own.result() {
        Some(text) => format!("{name} is done:\n{text}"),
        None => format!("{name} is {} without a new RESULT.md, its last words:\n{}", s.word(), last_words(s)),
    }
}

fn last_words(s: &Session) -> String {
    let talk = path_of(&s.row.sid).and_then(|p| chat::before(&p, None)).unwrap_or_default();
    let said = talk["items"].as_array().into_iter().flatten().rev().find(|i| i["k"] == "ai");
    said.and_then(|i| i["text"].as_str()).unwrap_or(&s.row.last_line).to_string()
}

/// Until every agent is through, or one needs an answer.
fn wait(ask: &Ask, c: &Call) -> Result<String, Fail> {
    let limit = seconds(c.val("timeout"));
    let until = Instant::now() + Duration::from_secs(limit);
    loop {
        let crew = crew::load(ask.home);
        let all = if c.pos.len() > 1 { sessions(&crew)? } else { all_sessions(&crew)? };
        let own = mine(&all, &c.pos[1..], ask.sid)?;
        let asks: Vec<&&Session> = own.iter().filter(|s| !s.waits.is_empty()).collect();
        if !asks.is_empty() {
            return Ok(asks.iter().map(|s| report(s)).collect::<Vec<_>>().join("\n\n"));
        }
        if own.iter().all(|s| !s.busy()) {
            return Ok(own.iter().map(|s| report(s)).collect::<Vec<_>>().join("\n\n"));
        }
        if Instant::now() > until {
            let said = own.iter().map(|s| report(s)).collect::<Vec<_>>().join("\n");
            return Err(Fail::said(format!("not all agents are done after {limit} s\n{said}")));
        }
        thread::sleep(WAIT_LOOK);
    }
}

fn hide(ask: &Ask, c: &Call, hidden: bool) -> Result<String, Fail> {
    let crew = crew::load(ask.home);
    let all = if c.on("done") { all_sessions(&crew)? } else { sessions(&crew)? };
    let window = ask.sid == wisply_proto::WINDOW_SID;
    let picked: Vec<&Session> = if c.on("done") {
        let mine = |s: &&Session| s.agent() && (window || s.own.parent == ask.sid);
        all.iter().filter(mine).filter(|s| !s.busy() && !s.own.hidden).collect()
    } else {
        if c.pos.len() < 2 {
            return Err(Fail::hint("which one?", "wisply agents hide <name> | --done"));
        }
        mine(&all, &c.pos[1..], ask.sid)?
    };
    if let Some(s) = picked.iter().find(|s| hidden && s.busy()) {
        return Err(Fail::new(format!("'{}' still works: stop it first", s.row.name)));
    }
    let ids: Vec<String> = picked.iter().map(|s| s.row.id.clone()).collect();
    crew::change(ask.home, |c| ids.iter().for_each(|id| c.entry(id.clone()).or_default().hidden = hidden))?;
    Ok(format!("{} {}", if hidden { "hidden:" } else { "back:" }, ids.len()))
}

fn stop_all(ask: &Ask, c: &Call) -> Result<String, Fail> {
    let crew = crew::load(ask.home);
    let all = sessions(&crew)?;
    let ids: Vec<String> = c.pos[1..]
        .iter()
        .flat_map(|a| a.split(','))
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(|w| find(&all, w, ask.sid).map_or_else(|_| w.to_string(), |s| s.row.id.clone()))
        .collect();
    #[cfg(windows)]
    ids.iter().for_each(|id| term::close(id));
    cmd::stop_ids(ask.home, &ids)
}

#[cfg(windows)]
fn size(c: &Call) -> (i16, i16) {
    let edge = |v: &str, max: i16| v.parse::<i16>().ok().map(|n| n.clamp(10, max));
    let pair = c.val("size").and_then(|s| s.split_once('x')).and_then(|(w, h)| Some((edge(w, 400)?, edge(h, 200)?)));
    pair.unwrap_or(term::SIZE)
}

/// `ai-login-kiro`, `ai-install-` or `ai-update-`: a terminal that runs the line Wisply knows for that. The window only
/// ever sends this id, never a line.
#[cfg(windows)]
fn ai_term(id: &str, size: (i16, i16)) -> Option<Result<String, Fail>> {
    let (what, ai) = id.strip_prefix("ai-")?.split_once('-')?;
    if let Some(id) = term::installs(ai) {
        return Some(Ok(json!({"out": "", "to": 0, "id": id}).to_string()));
    }
    let open = |ai: ais::Ai| {
        ai.ready()?;
        term::open_line(id, &ais::line(&ai, what)?, size, if what == "update" { &[][..] } else { &ai.env })
    };
    Some(ais::get(ai).and_then(open).map(|_| json!({"out": "", "to": 0, "id": id}).to_string()))
}

/// The terminal in the window: without `--from` a new one, then what it prints from there on.
#[cfg(windows)]
fn terminal(ask: &Ask, c: &Call, s: &str, id: &str) -> Result<String, Fail> {
    let dir = |id: &str| -> Result<String, Fail> {
        let all = sessions(&Crew::new())?;
        let found = find(&all, id, "")?;
        writable(found)?;
        Ok(found.row.dir.clone())
    };
    match s {
        "term" => match c.val("from").and_then(|f| f.parse().ok()) {
            Some(from) => {
                let term = term::shown(id).ok_or_else(|| Fail::new("this terminal is closed"))?;
                let (out, to, ended) = term.read(from, TERM_WAIT);
                Ok(json!({"out": out, "to": to, "ended": ended}).to_string())
            }
            None => {
                if let Some(opened) = ai_term(id, size(c)) {
                    return opened;
                }
                if let Some(own) = direct::to_terminal(id) {
                    let (flags, ai) = own?;
                    let dir = book::get(id)?.dir;
                    term::open_own(id, &flags, &dir, size(c), &ai.env)?;
                    return Ok(json!({"out": "", "to": 0, "id": id}).to_string());
                }
                let new = if book::has(id) { direct::to_background(id)? } else { id.to_string() };
                let id = new.as_str();
                term::open(id, &dir(id)?, size(c), true).map(|_| json!({"out": "", "to": 0, "id": id}).to_string())
            }
        },
        "size" => {
            term::shown(id).inspect(|t| t.resize(size(c)));
            Ok("ok".into())
        }
        "close" => {
            let ai = id.strip_prefix("ai-").and_then(|i| i.split_once('-')).map_or("", |(_, ai)| ai);
            if term::installs(ai).is_some_and(|i| i == id) {
                return Ok("goes on".into());
            }
            if c.on("panel")
                && book::known(id).is_none_or(|k| k.account.is_empty())
                && let Ok(all) = sessions(&Crew::new())
                && let Ok(s) = find(&all, id, "")
                && s.waits == DIALOG
            {
                term::leave(id, &s.row.dir)?;
            }
            term::close(id);
            Ok("ok".into())
        }
        _ => {
            let term = term::shown(id).ok_or_else(|| Fail::new("this terminal is closed"))?;
            term.write(ask.body.unwrap_or("").as_bytes()).map(|()| "ok".into())
        }
    }
}

#[cfg(not(windows))]
fn terminal(_: &Ask, _: &Call, _: &str, _: &str) -> Result<String, Fail> {
    Err(crate::daemon::route::later("a Claude terminal in the window on this system (use claude attach <id>)"))
}

fn answer(ask: &Ask, s: &Session, n: &str) -> Result<String, Fail> {
    if s.waits.is_empty() {
        return Err(Fail::new("Claude asks nothing right now"));
    }
    writable(s)?;
    let own = ask.body.unwrap_or("").trim();
    let picked: Result<Vec<usize>, _> = n.split(',').map(|n| n.trim().parse()).collect();
    let picked = picked.ok().filter(|p| p.iter().all(|n| (1..=9).contains(n)));
    if picked.is_none() && own.is_empty() {
        return Err(Fail::hint("which choice?", "wisply agents pick <name> 1 (or 1,3 where several are allowed)"));
    }
    let picked = picked.unwrap_or_default();
    if !own.is_empty() && prompt::own_at(&question(s)["options"]).is_none() {
        refuse(s)?;
        let argv = ["agents", "say", &s.row.id].map(String::from);
        return act(&Ask { argv: &argv, ..*ask });
    }
    press_answer(s, &picked, own).map(|()| format!("answered {n}"))
}

#[cfg(windows)]
fn press_answer(s: &Session, picked: &[usize], own: &str) -> Result<(), Fail> {
    prompt::answer(&s.row.id, &s.row.dir, picked, own)
}

#[cfg(not(windows))]
fn press_answer(s: &Session, _: &[usize], _: &str) -> Result<(), Fail> {
    press(s, &[])
}

/// A session in a terminal window of its own, or without an id a new one there.
fn window(ask: &Ask, c: &Call, id: &str) -> Result<String, Fail> {
    let open = |tab: Tab| window_with(ask.home, &tab).map(|()| "opened".to_string());
    if id.is_empty() {
        let dir = folder(ask, c)?;
        let ai = ais::get(c.val("ai").filter(|a| !a.is_empty()).unwrap_or(&ais::chosen()))?;
        let (set, name) = (ais::set_of(&ai.id), c.val("name").unwrap_or(""));
        let mut want = wanted(c, "")?;
        fill(&mut want, &set);
        if ai.speaks != ais::Speaks::Claude || ai.id == ais::CREDITS {
            return Err(Fail::new(format!("{} does not run in a terminal of Wisply", ai.name)));
        }
        let (mut args, text) = (direct::start_flags(&want, name), ask.body.unwrap_or("").trim());
        if text.chars().count() > PROMPT_MAX {
            return Err(Fail::new(format!("too long: {PROMPT_MAX} letters at most, put the rest in a file")));
        }
        if !text.is_empty() {
            args.push(prompt_arg(text));
        }
        return open(Tab { dir: &dir, name, args: &args, account: &ai.id, moved: false });
    }
    if book::has(id) {
        let (args, account, k) = direct::to_window(id)?;
        return open(Tab { dir: Path::new(&k.dir), name: &k.name, args: &args, account: &account, moved: k.moved });
    }
    let all = sessions(&Crew::new())?;
    let s = find(&all, id, "")?;
    if !s.row.background {
        return Err(Fail::new(direct::IN_WINDOW));
    }
    #[cfg(windows)]
    term::close(&s.row.id);
    let args = ["attach".to_string(), s.row.id.clone()];
    open(Tab { dir: Path::new(&s.row.dir), name: &s.row.name, args: &args, account: "", moved: false })
}

#[cfg(windows)]
fn window_with(home: &Path, tab: &Tab) -> Result<(), Fail> {
    crate::daemon::claude::window(home, tab)
}

#[cfg(not(windows))]
fn window_with(_: &Path, _: &Tab) -> Result<(), Fail> {
    Err(Fail::hint("Wisply opens no terminal window on this system", "type there: wisply claude --resume"))
}

/// Says no to what Claude asks and waits until the session takes a message again.
fn refuse(s: &Session) -> Result<(), Fail> {
    #[cfg(windows)]
    if s.waits == DIALOG {
        term::leave(&s.row.id, &s.row.dir)?;
        term::close(&s.row.id);
    } else {
        prompt::refuse(&s.row.id, &s.row.dir)?;
    }
    #[cfg(not(windows))]
    press(s, &["\x1b"])?;
    let until = Instant::now() + REFUSED;
    while Instant::now() < until {
        let list = claude_list()?;
        let mine = list.as_array().into_iter().flatten().find(|r| r["id"] == s.row.id.as_str());
        if mine.is_none_or(|r| r["waitingFor"].is_null() && r["status"] != "busy") {
            return Ok(());
        }
        thread::sleep(REFUSED_LOOK);
    }
    Err(Fail::new("Claude still waits for its answer: pick one of the choices"))
}

/// What is to be said: the body of the call, else its words.
fn said(ask: &Ask, c: &Call) -> String {
    ask.body.filter(|b| !b.trim().is_empty()).map_or_else(|| c.pos.get(2..).unwrap_or_default().join(" "), String::from)
}

#[cfg(windows)]
fn no_terminal(id: &str) -> bool {
    term::shown(id).is_none()
}

#[cfg(not(windows))]
fn no_terminal(_: &str) -> bool {
    true
}

fn ai_of(id: &str) -> String {
    book::known(id).unwrap_or_default().ai
}

/// The same for a session on the direct way. Nothing for a verb that is the same for all.
fn act_direct(ask: &Ask, c: &Call, verb: &str, id: &str) -> Option<Result<String, Fail>> {
    Some(match verb {
        "question" => Ok(direct::question(id).to_string()),
        "pick" | "yes" => {
            let n = if verb == "yes" { "1" } else { c.pos.get(2).map_or("", String::as_str) };
            let own = ask.body.unwrap_or("");
            let picked: Result<Vec<usize>, _> = n.split(',').map(|n| n.trim().parse()).collect();
            match picked {
                Err(_) if own.trim().is_empty() => Err(Fail::new("there is no such choice")),
                picked => direct::answer(id, c.val("key").unwrap_or(""), &picked.unwrap_or_default(), own)
                    .map(|()| "answered".into()),
            }
        }
        "set" => c
            .val("account")
            .map_or(Ok(()), |to| direct::account(id, to))
            .and_then(|()| wanted(c, &ai_of(id)))
            .and_then(|want| direct::set(id, &want))
            .map(|v| v.to_string()),
        "break" => direct::halt(id).map(|()| "stopping".into()),
        "back" => direct::back(id, ask.body.unwrap_or("")).map(|()| "taken back".into()),
        "warm" => {
            if direct::on(ask.home) || !ai_of(id).is_empty() {
                direct::warm(id);
            }
            Ok("ok".into())
        }
        "say" => {
            let text = said(ask, c);
            if old_way(ask.home, id, &text) {
                return Some(by_screen(id, &text));
            }
            direct::say(id, &text).map(|()| if direct::clears(&text) { "cleared" } else { "sent" }.into())
        }
        "screen" => Ok(direct::last_words(id)),
        _ => return None,
    })
}

/// If this text goes over a terminal: only the screen understands it, or the user has turned the direct way off.
fn old_way(home: &Path, id: &str, text: &str) -> bool {
    ai_of(id).is_empty() && (direct::needs_screen(text) || (!direct::on(home) && !direct::busy(id)))
}

/// Sends what goes over the screen of Claude Code: the session moves there first.
#[cfg(windows)]
fn by_screen(id: &str, text: &str) -> Result<String, Fail> {
    let id = direct::to_background(id)?;
    let all = sessions(&Crew::new())?;
    let s = find(&all, &id, "")?;
    say(s, text).map(|panel| if panel { PANEL } else { "sent" }.into())
}

#[cfg(not(windows))]
fn by_screen(_: &str, _: &str) -> Result<String, Fail> {
    Err(crate::daemon::route::later("a command with a screen of its own on this system (use claude attach <id>)"))
}

#[cfg(windows)]
fn hear(home: &Path, c: &Call, verb: &str) -> Result<String, Fail> {
    let number = |at: usize| c.pos.get(at).and_then(|n| n.parse().ok()).unwrap_or(0);
    match verb {
        "start" => {
            dictate::start(home).map(|v| v.to_string()).map_err(|e| Fail::hint(e, "wisply local get --only asr"))
        }
        "next" => Ok(dictate::next(number(2), number(3)).to_string()),
        "ready" => Ok(speech::now(home, crate::daemon::talk_lang()).to_string()),
        "get" => speech::want(home, crate::daemon::talk_lang()).map(|v| v.to_string()).map_err(Fail::new),
        "stop" | "drop" => {
            dictate::stop(number(2), verb == "drop");
            Ok("ok".into())
        }
        _ => Err(Fail::hint("what about the microphone?", "wisply agents hear start | next <id> <rev> | stop <id>")),
    }
}

#[cfg(not(windows))]
fn hear(_: &Path, _: &Call, _: &str) -> Result<String, Fail> {
    Err(crate::daemon::route::later("speech into the input on this system"))
}

fn act(ask: &Ask) -> Result<String, Fail> {
    let c = parse(ask.argv);
    let verb = c.pos.first().map_or("", String::as_str);
    let who = c.pos.get(1).map_or("", String::as_str);
    match verb {
        "read" => {
            if ask.sid == wisply_proto::WINDOW_SID && c.on("wait") {
                *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = Some((who.to_string(), Instant::now()));
            }
            return read(&c, who);
        }
        "close" if book::has(who) => return Ok("ok".into()),
        "term" | "keys" | "size" | "close" => return terminal(ask, &c, verb, who),
        "open" => return open(ask, &c),
        "start" => return start(ask, &c),
        "wait" => return wait(ask, &c),
        "hide" => return hide(ask, &c, true),
        "reopen" => return hide(ask, &c, false),
        "stop" if c.pos.len() == 2 && book::has(who) => {
            direct::end(who);
            return Ok("stopped".into());
        }
        "stop" => return stop_all(ask, &c),
        "setup" if safe_id(who) => return Ok(direct::now_set(who).to_string()),
        "commands" => {
            let (dir, fresh) = (folder(ask, &c)?, c.on("fresh"));
            let ai = ais::get(c.val("ai").unwrap_or(""))?;
            return match ai.id.as_str() {
                // What Claude offers is the same for every account.
                _ if ai.speaks == ais::Speaks::Claude => Ok(menu::commands(ask.home, &dir, fresh).to_string()),
                ai => menu::offered(ai, &dir, fresh).map(|v| v.to_string()),
            };
        }
        "files" => return Ok(menu::files(&folder(ask, &c)?, &c.pos[1..].join(" ")).to_string()),
        "hear" => return hear(ask.home, &c, who),
        "cool" => {
            #[cfg(windows)]
            term::cool(who);
            return Ok("ok".into());
        }
        "ai" => return ais::run(&c),
        "seat" => return seat::run(ask.home, who),
        "window" => return window(ask, &c, who),
        "keep" => return keep::save(ask.home, who, ask.body.unwrap_or("")),
        "tasks" => return Ok(work::tasks(who).to_string()),
        "changes" => {
            return match c.pos.get(2) {
                Some(path) => work::patch(c.val("root").unwrap_or(""), path),
                None => Ok(work::changes(who, &folder(ask, &c)?.display().to_string()).to_string()),
            };
        }
        "picture" => {
            let Some(place) = c.val("at") else { return keep::picture(Path::new(who), c.on("full")) };
            let found = path_of(who).and_then(|talk| chat::picture(&talk, place));
            return found.ok_or_else(|| Fail::new("this picture is gone"));
        }
        _ => {}
    }
    if verb == "set"
        && let Some(to) = c.val("account")
        && let Some(done) = seat::change(ask.home, who, to)
    {
        return done.map(|()| json!({"account": to}).to_string());
    }
    #[cfg(windows)]
    // Only the user types there, from the window or the phone: another session is no reason to write in their name.
    if ask.sid == wisply_proto::WINDOW_SID && matches!(verb, "say" | "break") {
        let text = said(ask, &c);
        if let Some(done) = seat::say(ask.home, who, (verb == "say").then_some(text.as_str())) {
            return done.map(|()| if verb == "say" { "sent" } else { "stopping" }.into());
        }
    }
    if book::has(who)
        && let Some(done) = act_direct(ask, &c, verb, who)
    {
        return done;
    }
    let crew = crew::load(ask.home);
    if verb == "sessions" {
        let held = held_list();
        let all = known(&crew, &held.list);
        let mut v = shown(
            &all,
            c.on("all"),
            c.val("pinned").unwrap_or(""),
            &usage::plans(ask.home, c.val("usage").unwrap_or(""), c.on("now")),
        );
        let rows: Vec<Row> = all.into_iter().map(|s| s.row).filter(|r| r.status == Status::Limit).collect();
        switch::mark(ask.home, &config::load(ask.home), &rows, &mut v["rows"], now());
        seat::reach(ask.home, &mut v["rows"]);
        (v["more"], v["partial"]) = (json!(held.more), json!(held.partial));
        if let Some(why) = trouble() {
            v["warn"] = json!(why);
        }
        return Ok(v.to_string());
    }
    if who.is_empty() {
        return Err(Fail::hint("which session?", "wisply agents"));
    }
    let held = held_list().list;
    if verb == "question"
        && let Some(s) = known(&crew, &held).iter().find(|s| s.row.id == who && !s.waits.is_empty())
    {
        return Ok(question(s).to_string());
    }
    let moves = matches!(verb, "say" | "warm" | "set") && direct::on(ask.home) && !direct::needs_screen(&said(ask, &c));
    let taken = |s: &Session| {
        let rests = s.row.background && !s.agent() && s.waits.is_empty() && s.row.status != Status::Running;
        rests && no_terminal(&s.row.id) && direct::adopt(&s.row)
    };
    // The held list is enough here: `adopt` looks itself what the session does right now.
    if moves
        && known(&crew, &held).iter().any(|s| s.row.id == who && taken(s))
        && let Some(done) = act_direct(ask, &c, verb, who)
    {
        return done;
    }
    // Never the held list: what a session waits for decides if a key may be pressed.
    let all = sessions(&crew)?;
    let s = find(&all, who, ask.sid)?;
    if (book::has(&s.row.id) || (moves && taken(s)))
        && let Some(done) = act_direct(ask, &c, verb, &s.row.id)
    {
        return done;
    }
    // An empty talk has no question left, and a text goes past a screen that a command opened.
    if verb == "say" && !s.waits.is_empty() && (s.waits == DIALOG || direct::clears(&said(ask, &c))) {
        writable(s)?;
        refuse(s)?;
        return act(ask);
    }
    match verb {
        "question" => Ok(question(s).to_string()),
        "pick" => answer(ask, s, c.pos.get(2).map_or("", String::as_str)),
        "yes" => answer(ask, s, "1"),
        "set" => set(s, &c),
        "fork" => fork(ask.home, s),
        "break" => press(s, &["\x1b"]).map(|()| "stopped the turn".into()),
        #[cfg(windows)]
        "screen" if term::shown(&s.row.id).is_some() => {
            Ok(term::shown(&s.row.id).map_or(String::new(), |t| t.screen()))
        }
        "screen" if s.row.background => Ok(log_tail(&claude_out(&["logs", &s.row.id])?, &s.row.id)),
        "warm" if !s.row.background => Ok("ok".into()),
        #[cfg(windows)]
        "warm" => term::warm(&s.row.id, &s.row.dir).map(|()| "ok".into()),
        #[cfg(not(windows))]
        "warm" => Ok("ok".into()),
        "screen" => Err(Fail::new("this session runs in a terminal window of its own: look there")),
        _ => {
            let asked = now();
            let panel = say(s, &said(ask, &c))?;
            if s.agent() {
                crew::change(ask.home, |c| c.entry(s.row.id.clone()).or_default().asked = asked)?;
            }
            Ok(if panel { PANEL } else { "sent" }.into())
        }
    }
}

pub fn run(ask: &Ask) -> (i32, String) {
    match act(ask) {
        Ok(out) => (0, out),
        Err(e) => (1, e.text()),
    }
}

/// Ends a session from outside this file, with the terminal held on it.
pub fn end(id: &str) -> Result<(), Fail> {
    if book::has(id) {
        direct::end(id);
        return Ok(());
    }
    #[cfg(windows)]
    term::close(id);
    stop(id)?;
    let id = id.to_string();
    thread::spawn(move || stay_ended(&id));
    Ok(())
}

/// A terminal elsewhere that was just opening the session starts it again, up to four seconds later.
fn stay_ended(id: &str) {
    for _ in 0..2 {
        thread::sleep(CAME_BACK);
        #[cfg(windows)]
        if term::shown(id).is_some() {
            return;
        }
        if claude_list().is_ok_and(|l| alive(&l, id)) {
            let _ = stop(id);
        }
    }
}

fn alive(list: &Value, id: &str) -> bool {
    list.as_array().into_iter().flatten().any(|s| s["id"] == id && s["pid"].is_u64())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split(' ').map(String::from).collect()
    }

    fn session(id: &str, sid: &str, status: Status, own: Member) -> Session {
        let row = Row {
            id: id.into(),
            sid: sid.into(),
            ai: String::new(),
            account: String::new(),
            name: format!("name {id}"),
            dir: String::new(),
            dir_short: String::new(),
            background: true,
            status,
            since: 1,
            last_line: "last".into(),
            tokens: 0,
            cost: 0.0,
            context: 0,
            model: String::new(),
            effort: String::new(),
            ultracode: false,
            reset_at: None,
        };
        Session { row, waits: String::new(), own }
    }

    #[test]
    fn only_the_new_commands_leave_the_lane() {
        assert!(takes(&args("agents wait lint")) && takes(&args("AGENTS say aa11")));
        for old in ["agents", "agents --json", "agents tidy", "agents show aa11", "job wait x"] {
            assert!(!takes(&args(old)), "{old}");
        }
        assert!(polled(&args("agents read x")) && !polled(&args("agents wait x")));
    }

    #[test]
    fn an_ended_session_that_goes_on_in_a_window_shows_once() {
        let row = |id: &str, sid: &str, background, status| Row {
            background,
            ..session(id, sid, status, Member::default()).row
        };
        let rows = vec![
            row("b1", "one", true, Status::Error),
            row("one", "one", false, Status::Running),
            row("b2", "two", true, Status::Running),
            row("two", "two", false, Status::Done),
            row("b3", "three", true, Status::Done),
        ];
        let ids: Vec<String> = once_each(rows).into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["one", "b2", "two", "b3"]);
    }

    #[test]
    fn agents_are_found_by_name_and_shown_under_their_session() {
        let own = |parent: &str, name: &str, hidden| Member {
            parent: parent.into(),
            name: name.into(),
            hidden,
            ..Member::default()
        };
        let all = [
            session("p1", "talk-1", Status::Done, Member::default()),
            session("p2", "talk-2", Status::Done, Member::default()),
            session("a1", "x", Status::Running, own("talk-1", "lint", true)),
            session("a2", "y", Status::Done, own("talk-2", "lint", true)),
        ];
        assert_eq!(find(&all, "lint", "talk-2").ok().map(|s| s.row.id.as_str()), Some("a2"));
        assert_eq!(find(&all, "a1", "talk-2").ok().map(|s| s.row.id.as_str()), Some("a1"));
        assert!(find(&all, "lint", "other").is_err() && find(&all, "nope", "talk-1").is_err());
        let v = all[2].json(&all);
        assert!(v["parent"] == "p1" && v["hidden"] == false && v["agent"] == true);
        let v = shown(&all, false, "", &json!({}));
        assert!(
            v["older"] == 3 && v["rows"][0]["id"] == "a1" && shown(&all, true, "", &json!({}))["rows"][3]["sid"] == "y"
        );
        let v = shown(&all, false, "p2,talk-1,gone", &json!({}));
        assert!(v["older"] == 1 && v["rows"][0]["id"] == "p1" && v["rows"][1]["id"] == "p2");
        assert!(all[3].json(&all)["hidden"] == true && all[0].json(&all)["agent"] == false);
        assert!(mine(&all, &[], "talk-2").is_err() && mine(&all, &[], "talk-3").is_err());
    }

    #[test]
    fn answers_and_times_are_checked() {
        let list = json!([{"id": "a", "pid": 7}, {"id": "b"}, {"sessionId": "c", "pid": 8}]);
        assert!(alive(&list, "a") && !alive(&list, "b") && !alive(&list, "c"));
        let mut s = session("a1", "x", Status::Waiting, Member::default());
        let ask = Ask { home: Path::new(""), argv: &[], cwd: "", sid: "", body: None };
        assert!(answer(&ask, &s, "1").is_err());
        s.waits = "permission prompt".into();
        for bad in ["", "0", "12", "y", "1,", "1,x"] {
            assert!(answer(&ask, &s, bad).is_err(), "{bad}");
        }
        assert!(say(&s, "hi").is_err());
        assert_eq!((seconds(None), seconds(Some("90")), seconds(Some("5m")), seconds(Some("30s"))), (600, 90, 300, 30));
        assert_eq!(cap(&parse(&args("agents start x --max unlimited"))).unwrap(), usize::MAX);
        assert!(cap(&parse(&args("agents start x --max many"))).is_err());
    }
}
