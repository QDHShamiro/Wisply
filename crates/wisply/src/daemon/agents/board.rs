use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Fail, local_parts};

use super::book;
use super::direct;
use super::limit::reset_utc;
use super::model::{Row, Status, last_folder, status_of};
use super::secret::scrub;
use super::setup::{Want, starts_ultra, told_ultra};
use super::source::{Source, hash_of};
use super::transcript::{Stats, claude_home, stats_all};
use crate::daemon::claude::{claude_exe, claude_in, claude_out, log_tail, started_id};

const FRESH: Duration = Duration::from_secs(4);
/// Enough to know in which folders the sessions work.
const KNOWN: Duration = Duration::from_secs(60);
/// Sessions at a keyboard change without a sign in the files that are watched.
const LIST_AGE: Duration = Duration::from_secs(12);
const LOOK: Duration = Duration::from_millis(15);
/// How long the first list may take before the window gets what is known without it.
const FIRST: Duration = Duration::from_secs(2);
const LINE_MAX: usize = 140;
const NAME_MAX: usize = 60;
const TAIL_LINE_MAX: usize = 200;
const TEXT_MAX: usize = 4000;
pub const ULTRA: &str = r#"{"ultracode":true}"#;

#[derive(Default)]
struct List {
    mark: Option<u64>,
    at: Option<Instant>,
    raw: Value,
}

/// What Claude Code gave the last time it answered, and when and why it did not since then.
#[derive(Default)]
struct Last {
    raw: Option<Value>,
    failed: Option<(Instant, String)>,
}

struct Snap {
    at: Instant,
    rows: Vec<Row>,
}

static SNAP: Mutex<Option<Snap>> = Mutex::new(None);
static ASKING: AtomicBool = AtomicBool::new(false);
/// The list as Claude Code gave it, asked again only when its files changed.
static LIST: Mutex<Option<List>> = Mutex::new(None);
static LAST: Mutex<Last> = Mutex::new(Last { raw: None, failed: None });
/// Held while Claude Code is asked: that takes seconds, and the list it gave before stays readable.
static SOURCE: Mutex<Option<Source>> = Mutex::new(None);
static BEHIND: AtomicBool = AtomicBool::new(false);
/// The last rows with a number for what they were made from: hiding secrets in 200 names and texts is the costly part.
static MADE: Mutex<Option<HashMap<String, (u64, Row)>>> = Mutex::new(None);

pub fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn secs(ms: Option<f64>) -> i64 {
    ms.map_or(0, |m| (m / 1000.0) as i64)
}

pub fn row_of(r: &Value, id: &str, sid: &str, stats: &Stats, now: i64) -> Row {
    let word = |key: &str| r[key].as_str().unwrap_or("").to_string();
    let ai = word("ai");
    // Another AI has neither the prices nor the limits of Claude: with one, the guard would start a session of Claude.
    let other = (!ai.is_empty()).then(|| Stats {
        tokens: 0,
        cost: 0.0,
        limit: None,
        context: r["context"].as_i64().unwrap_or(0),
        effort: word("effort"),
        ..stats.clone()
    });
    let stats = other.as_ref().unwrap_or(stats);
    // Claude Code keeps the word "working" after the user stopped a turn, until the next message.
    let halted = stats.halted && r["status"] == "idle";
    let state = if halted { "done" } else { r["state"].as_str().unwrap_or("") };
    let working = state == "working" || (state.is_empty() && r["status"] == "busy");
    let limit = stats.limit.as_deref().filter(|_| !working);
    let status = status_of(state, r["status"].as_str(), limit.is_some());
    let waited = r["waitingFor"].as_str().filter(|w| !w.is_empty());
    let said = match (status, waited) {
        (Status::Waiting, Some("input needed")) => "asks you something".to_string(),
        (Status::Waiting, Some(w)) => format!("waiting for {w}"),
        _ => stats.last_text.clone(),
    };
    let cwd = r["cwd"].as_str().unwrap_or("");
    let started = secs(r["startedAt"].as_f64());
    // Turned on inside a session, ultracode ends with its process; then only the flags of its start count.
    let (ultra, ultra_at) = told_ultra(id).filter(|t| t.1 > stats.ultra.1).unwrap_or(stats.ultra);
    let told = r["pid"].is_u64() && ultra_at / 1000 >= started;
    let since = if stats.ended_ms > 0 { stats.ended_ms / 1000 } else { started };
    // "resets 7pm" is meant from the day it was written, not from today.
    let written = if stats.ended_ms > 0 { since } else { now };
    Row {
        id: id.to_string(),
        sid: sid.to_string(),
        name: scrub(r["name"].as_str().unwrap_or(""), NAME_MAX),
        dir: cwd.to_string(),
        dir_short: scrub(&last_folder(cwd), NAME_MAX),
        background: r["kind"] == "background",
        status,
        since,
        last_line: scrub(&said, LINE_MAX),
        tokens: stats.tokens,
        cost: stats.cost,
        context: stats.context,
        model: if ai.is_empty() { stats.model.trim_start_matches("claude-").to_string() } else { word("model") },
        effort: stats.effort.clone(),
        ultracode: r["ultracode"].as_bool().unwrap_or_else(|| if told { ultra } else { starts_ultra(id) }),
        reset_at: limit.and_then(|t| reset_utc(t, local_parts(written as f64))),
        ai,
        account: word("account"),
    }
}

pub fn rows_from(list: &Value, now: i64) -> Vec<Row> {
    let sid = |r: &Value| r["sessionId"].as_str().unwrap_or("").to_string();
    let with_id = |r: &Value| Some((r["id"].as_str().filter(|i| safe_id(i))?.to_string(), sid(r)));
    rows_of(list, now, with_id)
}

/// Also the sessions in terminal windows: they have no id of their own, so their talk's id names them.
pub fn rows_all(list: &Value, now: i64) -> Vec<Row> {
    let sid = |r: &Value| r["sessionId"].as_str().unwrap_or("").to_string();
    rows_of(list, now, |r| {
        Some((r["id"].as_str().map_or_else(|| sid(r), String::from), sid(r))).filter(|k| safe_id(&k.0))
    })
}

fn rows_of(list: &Value, now: i64, key: impl Fn(&Value) -> Option<(String, String)>) -> Vec<Row> {
    let keyed: Vec<(&Value, (String, String))> =
        list.as_array().into_iter().flatten().filter_map(|r| Some((r, key(r)?))).collect();
    let entries: Vec<(&Value, &str, &str)> =
        keyed.iter().map(|(r, (id, sid))| (*r, id.as_str(), sid.as_str())).collect();
    let stats = stats_all(&entries.iter().map(|e| e.2).collect::<Vec<_>>());
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    let mut old = made.take().unwrap_or_default();
    let mut rows = Vec::with_capacity(entries.len());
    for ((r, id, sid), stats) in entries.into_iter().zip(&stats) {
        let from = hash_of((r.to_string(), stats.seen, told_ultra(id)));
        // A limit is told as a clock time, so what it means depends on now.
        let row = match old.remove(id) {
            Some((f, row)) if f == from && row.status != Status::Limit => row,
            _ => row_of(r, id, sid, stats, now),
        };
        rows.push((from, row));
    }
    *made = Some(rows.iter().map(|(from, row)| (row.id.clone(), (*from, row.clone()))).collect());
    let mut rows: Vec<Row> = rows.into_iter().map(|(_, row)| row).collect();
    rows.sort_by_key(|r| (rank(r.status), -r.since));
    rows
}

fn rank(s: Status) -> u8 {
    match s {
        Status::Waiting => 0,
        Status::Limit => 1,
        Status::Error => 2,
        Status::Running => 3,
        Status::Done => 4,
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn last() -> MutexGuard<'static, Last> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ask_claude() -> Result<Value, Fail> {
    let list = |raw: String| serde_json::from_str(&raw).ok().filter(Value::is_array);
    let asked = claude_out(&["agents", "--json", "--all"])
        .and_then(|raw| list(raw).ok_or_else(|| Fail::new("claude agents gave no JSON")));
    match &asked {
        Ok(raw) => *last() = Last { raw: Some(raw.clone()), failed: None },
        Err(e) => last().failed = Some((Instant::now(), e.msg.clone())),
    }
    asked
}

/// Why Claude Code gave no list the last time it was asked. Nothing when it is not installed: then there is none.
pub fn trouble() -> Option<String> {
    let why = last().failed.as_ref().map(|f| f.1.clone())?;
    claude_exe().is_file().then_some(why)
}

/// The sessions that are there without Claude Code, if one of them belongs to another AI.
fn others() -> Option<Value> {
    let list = direct::merge(json!([]));
    list.as_array()?.iter().any(|r| r["ai"].is_string()).then_some(list)
}

pub fn fetch() -> Result<Vec<Row>, Fail> {
    let list = match ask_claude() {
        Ok(raw) => direct::merge(raw),
        Err(e) => {
            let others = others().ok_or(e)?;
            let held = last().raw.clone();
            held.map_or(others, direct::merge)
        }
    };
    Ok(rows_from(&list, now()))
}

/// The rows without asking Claude Code: right about the sessions that run here, the rest as it was the last time.
pub fn near_rows() -> Vec<Row> {
    let raw = last().raw.clone().unwrap_or_else(|| json!([]));
    rows_from(&direct::merge(raw), now())
}

/// The rows for a reader that cannot be told that those of Claude are old: then there are none.
pub fn sure_rows(force: bool) -> Result<Vec<Row>, Fail> {
    let rows = snapshot(force)?;
    trouble().map_or(Ok(rows), |why| Err(Fail::new(why)))
}

/// The list as it stands now, asked again when something changed.
fn fresh_list() -> Result<Value, Fail> {
    let mut source = SOURCE.lock().unwrap_or_else(PoisonError::into_inner);
    let mark = source.get_or_insert_default().mark(&claude_home());
    let list = || LIST.lock().unwrap_or_else(PoisonError::into_inner);
    let still = |l: &&List| mark.is_some() && mark == l.mark && l.at.is_some_and(|at| at.elapsed() <= LIST_AGE);
    if let Some(raw) = list().as_ref().filter(still).map(|l| l.raw.clone()) {
        return Ok(raw);
    }
    let raw = ask_claude()?;
    *list() = Some(List { mark, at: Some(Instant::now()), raw: raw.clone() });
    Ok(raw)
}

pub fn claude_list() -> Result<Value, Fail> {
    fresh_list().map(direct::merge)
}

/// The list for doing something with a session: never an old one, it could be wrong about what a session waits for.
pub fn sure_list() -> Result<Value, Fail> {
    claude_list().or_else(|e| others().ok_or(e))
}

pub struct Held {
    pub list: Value,
    /// A new one is on its way.
    pub more: bool,
    /// Claude Code has not answered yet: its sessions are missing here.
    pub partial: bool,
}

/// The list at once, as it stood the last time: Claude Code needs seconds for a new one.
pub fn held_list() -> Held {
    let held = || {
        let list = LIST.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|l| l.raw.clone());
        list.or_else(|| last().raw.clone())
    };
    let known = held().is_some();
    let failed = last().failed.as_ref().is_some_and(|f| f.0.elapsed() < LIST_AGE);
    let asks = !failed && !BEHIND.swap(true, Ordering::AcqRel);
    if asks {
        thread::spawn(|| {
            let _ = fresh_list();
            BEHIND.store(false, Ordering::Release);
        });
    }
    let wait = match (known, asks) {
        (false, _) => FIRST,
        // Mostly nothing changed, and that is known within milliseconds.
        (true, true) => LOOK,
        _ => Duration::ZERO,
    };
    let t0 = Instant::now();
    while BEHIND.load(Ordering::Acquire) && t0.elapsed() < wait {
        thread::sleep(LOOK);
    }
    let more = BEHIND.load(Ordering::Acquire);
    let raw = held();
    Held { partial: more && raw.is_none(), list: direct::merge(raw.unwrap_or_else(|| json!([]))), more }
}

pub fn snapshot(force: bool) -> Result<Vec<Row>, Fail> {
    {
        let guard = SNAP.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(s) = guard.as_ref().filter(|s| !force && s.at.elapsed() < FRESH) {
            return Ok(s.rows.clone());
        }
    }
    let rows = fetch()?;
    *SNAP.lock().unwrap_or_else(PoisonError::into_inner) = Some(Snap { at: Instant::now(), rows: rows.clone() });
    Ok(rows)
}

/// The rows of the last look without waiting: asking Claude Code takes seconds on a busy PC. Old ones are asked for again
/// in the background, once at a time.
pub fn known() -> Vec<Row> {
    let (rows, old) = {
        let guard = SNAP.lock().unwrap_or_else(PoisonError::into_inner);
        guard.as_ref().map_or((Vec::new(), true), |s| (s.rows.clone(), s.at.elapsed() >= KNOWN))
    };
    if old && !ASKING.swap(true, Ordering::AcqRel) {
        thread::spawn(|| {
            let _ = snapshot(true);
            ASKING.store(false, Ordering::Release);
        });
    }
    rows
}

pub fn tail(row: &Row) -> Vec<String> {
    if book::has(&row.id) {
        return vec![row.last_line.clone()];
    }
    let raw = claude_out(&["logs", &row.id]).unwrap_or_default();
    log_tail(&raw, &row.id).lines().map(|l| scrub(l, TAIL_LINE_MAX)).filter(|l| !l.is_empty()).collect()
}

fn prompt_of(text: &str) -> Result<String, Fail> {
    let clean: String = text.chars().filter(|c| !c.is_control() || *c == '\n').take(TEXT_MAX).collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return Err(Fail::new("empty text"));
    }
    Ok(if clean.starts_with('-') { format!(" {clean}") } else { clean.to_string() })
}

pub fn resume(row_sid: &str, dir: &str, text: &str) -> Result<(), Fail> {
    if !safe_id(row_sid) {
        return Err(Fail::new("bad session id"));
    }
    let prompt = prompt_of(text)?;
    if let Some(id) = book::id_of(row_sid) {
        return direct::say(&id, prompt.trim());
    }
    claude_in(&["--bg", "--resume", row_sid, &prompt], Some(Path::new(dir))).map(|_| ())
}

pub fn flag_value(text: &str) -> Option<&str> {
    Some(text).filter(|t| {
        !t.is_empty() && !t.starts_with('-') && t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._[]".contains(&b))
    })
}

pub fn start_fresh(name: &str, dir: &str, text: &str, model: &str, effort: &str) -> Result<(), Fail> {
    launch(name, Path::new(dir), &prompt_of(text)?, &Want { model, effort, ..Want::default() }, &[]).map(|_| ())
}

/// Claude Code asks this once for each folder, and only on its own screen.
const UNTRUSTED: &str = "Claude Code has not been allowed to open this folder yet: run claude in it once and say yes, then the terminal works here too";

/// A new background session: its id. Without a prompt it waits for one, without a name Claude picks one.
pub fn launch(name: &str, dir: &Path, prompt: &str, want: &Want, more: &[&str]) -> Result<String, Fail> {
    let label: String = name.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    let mut args = vec!["--bg"];
    args.extend(more);
    if !label.is_empty() {
        args.extend(["--name", label.as_str()]);
    }
    for (flag, value) in [("--model", want.model), ("--effort", want.effort), ("--permission-mode", want.mode)] {
        if let Some(v) = flag_value(value) {
            args.extend([flag, v]);
        }
    }
    if want.ultra == "on" {
        args.extend(["--settings", ULTRA]);
    }
    if !prompt.is_empty() {
        args.push(prompt);
    }
    let out = claude_in(&args, Some(dir))
        .map_err(|f| if f.msg.contains("not trusted") { Fail::new(UNTRUSTED) } else { f })?;
    started_id(&out).ok_or_else(|| Fail::new(format!("Claude did not start: {}", out.trim())))
}

pub fn stop(id: &str) -> Result<(), Fail> {
    if !safe_id(id) {
        return Err(Fail::new("bad session id"));
    }
    if book::has(id) {
        direct::end(id);
        return Ok(());
    }
    claude_out(&["stop", id]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_plain_model_and_effort_words_become_flags() {
        assert_eq!(flag_value("claude-sonnet-5-5"), Some("claude-sonnet-5-5"));
        assert_eq!(flag_value("high"), Some("high"));
        assert_eq!(flag_value(""), None);
        assert_eq!(flag_value("x; rm"), None);
        assert_eq!(flag_value("--model"), None);
    }

    #[test]
    fn rows_come_from_the_claude_list_and_hide_the_full_path() {
        let list = json!([
            {"id": "aa11", "sessionId": "no-such-session", "cwd": "C:\\work\\proj", "kind": "background",
             "startedAt": 1_730_000_000_000_i64, "name": "build it", "state": "working", "status": "busy"},
            {"id": "bb22", "sessionId": "", "cwd": "/x/y", "kind": "background", "startedAt": 1_730_000_100_000_i64,
             "name": "ask me", "state": "blocked", "waitingFor": "Bash"},
            {"id": "bad id!", "sessionId": "", "cwd": "", "kind": "background", "startedAt": 1, "name": "x", "state": "done"}
        ]);
        let rows = rows_from(&list, 1_730_001_000);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].id.as_str(), rows[0].status), ("bb22", Status::Waiting));
        assert_eq!(rows[0].last_line, "waiting for Bash");
        assert_eq!((rows[1].dir_short.as_str(), rows[1].status), ("proj", Status::Running));
        assert_eq!(rows[1].since, 1_730_000_000);
        let wire = rows[1].json().to_string();
        assert!(!wire.contains("work") && !wire.contains("sessionId") && !wire.contains("no-such"), "{wire}");
    }

    #[test]
    fn a_turn_the_user_stopped_is_not_shown_as_work() {
        let row = |status: &str, halted| {
            let r = json!({"cwd": "/x/y", "kind": "background", "state": "working", "status": status});
            row_of(&r, "a", "b", &Stats { halted, ..Stats::default() }, 0).status
        };
        assert_eq!(row("idle", true), Status::Done);
        assert_eq!(row("busy", true), Status::Running);
        assert_eq!(row("idle", false), Status::Running);
    }

    const TALK: &str = r#"{"type":"user","timestamp":"2026-11-02T01:00:00.000Z","message":{"content":"hi there"}}
{"type":"assistant","timestamp":"2026-11-02T01:00:01.000Z","message":{"id":"m1","model":"gpt-x","content":[{"type":"text","text":"hello"}]}}
{"type":"system","subtype":"turn_duration","durationMs":4289,"timestamp":"2026-11-02T01:00:02.000Z"}
{"type":"assistant","timestamp":"2026-11-02T01:00:03.000Z","isApiErrorMessage":true,"message":{"content":[{"type":"text","text":"You've hit your usage limit, resets 3pm"}]}}
"#;
    const CLAUDE_TALK: &str = r#"{"type":"assistant","timestamp":"2026-11-02T00:59:00.000Z","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"output_tokens":50},"content":[{"type":"text","text":"building"}]}}
"#;
    /// Both sessions are old; the one of Claude was written down before there were others.
    const KNOWN: &str = r#"{
        "c0de0001": {"sid": "c0de0001-talk", "dir": "/x/proj", "name": "with codex", "model": "claude-like", "effort": "high",
            "started": 5, "ai": "codex", "used": 1234, "talked": true},
        "c0de0002": {"sid": "c0de0002-talk", "dir": "/x/proj", "started": 5, "ai": "kiro"},
        "aa110001": {"sid": "aa110001-talk", "dir": "/x/proj", "name": "with claude", "model": "", "effort": "", "mode": "",
            "ultra": false, "started": 5, "pid": 0, "from": "", "more": []}}"#;

    fn put(file: std::path::PathBuf, text: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// The home, the folder of Claude and the PATH hold for a whole process, so this one gets its own.
    #[test]
    fn other_ais_show_with_and_without_claude() {
        let dir = std::env::temp_dir().join(format!("wisply-agents-ais-{}", std::process::id()));
        put(dir.join("agents/direct.json"), KNOWN);
        put(dir.join("agents/talks/c0de0001-talk.jsonl"), TALK);
        put(dir.join("agents/talks/c0de0001-talk.plan.json"), r#"[{"name":"one","about":"","state":"pending"}]"#);
        put(dir.join("claude/projects/p/aa110001-talk.jsonl"), CLAUDE_TALK);
        let name = format!("{}::in_its_own_home", module_path!().split_once("::").unwrap().1);
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args([name.as_str(), "--exact", "--ignored", "--nocapture"]);
        cmd.env("WISPLY_HOME", &dir).env("CLAUDE_CONFIG_DIR", dir.join("claude"));
        cmd.env("APPDATA", dir.join("app")).env("PATH", dir.join("nothing"));
        crate::daemon::claude::alone(&mut cmd);
        let out = cmd.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "started by the test above"]
    fn in_its_own_home() {
        use super::super::live;
        let home = wisply_proto::home();
        if !home.join("agents/talks/c0de0001-talk.jsonl").is_file() {
            return;
        }
        let ask = |words: &str| {
            let argv: Vec<String> = format!("agents {words}").split(' ').map(String::from).collect();
            let (code, out) = live::run(&live::Ask { home: &home, argv: &argv, cwd: "", sid: "", body: None });
            assert_eq!(code, 0, "{words}: {out}");
            serde_json::from_str::<Value>(&out).unwrap()
        };
        let list = || ask("sessions --all");
        let of = |list: &Value, id: &str| list["rows"].as_array().unwrap().iter().find(|r| r["id"] == id).cloned();

        // A busy computer may need longer than the first look waits: ask again, like the window does.
        let t0 = Instant::now();
        let mut all = list();
        while all["more"] == true && t0.elapsed() < Duration::from_secs(60) {
            thread::sleep(LOOK);
            all = list();
        }
        assert!(all["more"] == false && all["partial"] == false && all["warn"].is_null(), "{all}");
        let codex = of(&all, "c0de0001").unwrap();
        for (key, want) in [
            ("ai", json!("codex")),
            ("ai_name", json!("Codex")),
            ("model", json!("claude-like")),
            ("effort", json!("high")),
            ("context", json!(1234)),
            ("tokens", json!(0)),
            ("status", json!("done")),
            ("last_line", json!("hello")),
            ("can", json!({"term": false, "window": false, "fork": false, "ultra": false, "under": false})),
        ] {
            assert_eq!(codex[key], want, "{key}");
        }
        assert!(codex["reset_at"].is_null() && of(&all, "c0de0002").is_none(), "{all}");
        let claude = of(&all, "aa110001").unwrap();
        for (key, want) in [
            ("ai", json!("claude")),
            ("ai_name", json!("Claude")),
            ("model", json!("sonnet-5-5")),
            ("context", json!(1110)),
            ("tokens", json!(160)),
            ("can", json!({"term": true, "window": cfg!(windows), "fork": true, "ultra": true, "under": true})),
        ] {
            assert_eq!(claude[key], want, "{key}");
        }
        let kinds: Vec<Value> =
            ask("read c0de0001-talk")["items"].as_array().unwrap().iter().map(|i| i["k"].clone()).collect();
        assert_eq!(kinds, ["you", "ai", "turn", "bad"]);
        assert_eq!(ask("tasks c0de0001-talk")[0]["name"], "one");
        assert_eq!(fetch().unwrap().len(), 2);

        #[cfg(windows)]
        with_a_claude(&home, &list, &of);
    }

    /// First one that needs its time, then one that fails, then none.
    #[cfg(windows)]
    fn with_a_claude(home: &Path, list: &dyn Fn() -> Value, of: &dyn Fn(&Value, &str) -> Option<Value>) {
        let file = home.join("app/npm/claude.cmd");
        let slow = "@echo off\r\n%SystemRoot%\\System32\\ping.exe -n 9 127.0.0.1 >nul\r\n\
            echo [{\"id\":\"bb220001\",\"sessionId\":\"bb220001-talk\",\"kind\":\"background\",\"state\":\"done\"}]\r\n";
        put(file.clone(), slow);
        *last() = Last::default();
        let t0 = Instant::now();
        let first = list();
        assert!(first["more"] == true && first["partial"] == true && t0.elapsed() < FIRST * 4, "{first}");
        assert!(of(&first, "c0de0001").is_some() && of(&first, "bb220001").is_none());
        while BEHIND.load(Ordering::Acquire) {
            thread::sleep(LOOK);
        }
        let full = list();
        assert!(full["partial"] == false && of(&full, "bb220001").is_some(), "{full}");
        while BEHIND.load(Ordering::Acquire) {
            thread::sleep(LOOK);
        }

        put(file.clone(), "@echo out of order 1>&2\r\n@exit /b 1\r\n");
        assert!(fetch().unwrap().iter().any(|r| r.id == "bb220001"));
        assert!(sure_rows(true).unwrap_err().msg.contains("out of order"));
        assert!(sure_list().unwrap().as_array().unwrap().iter().all(|r| r["id"] != "bb220001"));
        let old = list();
        assert!(old["warn"].as_str().unwrap().contains("out of order") && of(&old, "bb220001").is_some(), "{old}");

        // Without another AI it is told like before.
        let all = book::book(|b| {
            let all = b.clone();
            b.retain(|_, k| k.ai.is_empty());
            all
        });
        assert!(fetch().is_err() && sure_list().is_err());
        book::book(|b| *b = all);

        std::fs::remove_file(file).unwrap();
        assert!(ask_claude().is_err() && trouble().is_none() && list()["warn"].is_null());
        assert_eq!(sure_rows(true).unwrap().iter().filter(|r| !r.ai.is_empty()).count(), 1);
    }

    #[test]
    fn ids_are_checked_before_they_reach_a_command_line() {
        for bad in ["", "a b", "a;b", "../x", "a\"b", &"x".repeat(65)] {
            assert!(!safe_id(bad), "{bad}");
        }
        assert!(safe_id("ab12-CD"));
        assert!(resume("a b", "", "hi").is_err() && resume("ab12", "", "  ").is_err());
        assert!(stop("a;b").is_err());
    }
}
