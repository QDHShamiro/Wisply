//! Claude in a terminal window of the user, started by `wisply claude`. The process that waits beside it writes down here
//! with which account Claude runs. An order that lies here makes it end Claude and go on with the talk in another account.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use wisply_core::{Fail, local_parts};

use super::ais::{self, Ai};
use super::board::{now, row_of, safe_id};
use super::book;
use super::direct::{self, Holder};
use super::limit::{Guard, reset_utc};
use super::model::Row;
use super::setup::known_level;
use super::switch;
use super::transcript::{Stats, path_of, stats_of};
use crate::daemon::local::sys;

/// What a talk that the limit stopped is told when it goes on.
pub const RESUME_TEXT: &str = "continue";
const DIR: &str = "seats";
const CLAUDE: &str = "claude";
/// Enough of a talk to find the mode it was in.
const TAIL: u64 = 512 * 1024;
const MODE_LINE: &str = r#""type":"permission-mode""#;
const IN_TERMINAL: &str = "the credits do not pay for Claude Code in a terminal, only for the chat of the window";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seat {
    /// The process beside Claude, and when it began.
    pub pid: u32,
    pub born: u64,
    /// Claude itself.
    pub child: u32,
    /// "" for the main login.
    pub account: String,
    /// When this Claude began, in milliseconds.
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Order {
    /// The Claude it is meant for: another one has begun anew by then.
    pub child: u32,
    /// The id of the account, `claude` for the main login.
    pub to: String,
    pub sid: String,
    pub dir: String,
    pub effort: String,
    /// The permission mode the talk was in.
    pub mode: String,
    /// The limit stopped it in the middle of its work.
    pub go_on: bool,
}

/// What a Claude in a terminal starts with.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub id: String,
    /// The account that would have been used, if that one is at its limit.
    pub instead: String,
    pub signin: bool,
}

pub fn millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn place(home: &Path) -> PathBuf {
    home.join("agents").join(DIR)
}

fn file(home: &Path, pid: u32, end: &str) -> PathBuf {
    place(home).join(format!("{pid}.{end}"))
}

/// For the process beside Claude: says that it sits there.
pub fn sit(home: &Path, child: u32, account: &str) {
    let pid = std::process::id();
    let born = sys::started(pid).unwrap_or(0);
    let seat = Seat { pid, born, child, account: account.to_string(), at: millis() };
    let _ = fs::create_dir_all(place(home));
    let _ = fs::remove_file(file(home, pid, "go"));
    let _ = wisply_core::save(file(home, pid, "json"), json!(seat).to_string());
}

pub fn leave(home: &Path) {
    let pid = std::process::id();
    let _ = fs::remove_file(file(home, pid, "json"));
    let _ = fs::remove_file(file(home, pid, "go"));
}

/// The order for this process, once.
pub fn order(home: &Path, child: u32) -> Option<Order> {
    let file = file(home, std::process::id(), "go");
    let text = fs::read_to_string(&file).ok()?;
    let _ = fs::remove_file(&file);
    serde_json::from_str::<Order>(&text).ok().filter(|o| o.child == child && safe_id(&o.sid))
}

/// Who sits in a terminal right now. What a crash left behind is taken away.
fn all(home: &Path) -> Vec<Seat> {
    let files = fs::read_dir(place(home)).into_iter().flatten().flatten().map(|f| f.path());
    let seat = |path: PathBuf| {
        let seat: Seat = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
        let there = sys::alive(seat.pid) && sys::started(seat.pid).is_none_or(|at| seat.born == 0 || at == seat.born);
        if !there {
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(path.with_extension("go"));
        }
        there.then_some(seat)
    };
    files.filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(seat).collect()
}

/// Who sits where, with the talk that is open there.
fn taken(home: &Path) -> Vec<(Seat, Holder)> {
    let seats = all(home);
    if seats.is_empty() {
        return Vec::new();
    }
    let mut held = direct::holders();
    let mut of = |seat: Seat| held.iter().position(|h| h.pid == seat.child).map(|i| (seat, held.swap_remove(i)));
    seats.into_iter().filter_map(&mut of).collect()
}

/// If this talk is open in a terminal that can change its account.
pub fn sits(home: &Path, sid: &str) -> bool {
    taken(home).iter().any(|(_, h)| h.sid == sid)
}

/// Writes the accounts into the list of Claude Code, which knows none.
pub fn mark(home: &Path, rows: &mut [Value]) {
    let seats = all(home);
    for seat in seats.iter().filter(|s| !s.account.is_empty()) {
        if let Some(r) = rows.iter_mut().find(|r| r["pid"] == seat.child) {
            r["account"] = json!(seat.account);
        }
    }
}

/// The session of a seat, if the limit of its account stopped it. What the account before said does not count.
fn stopped(seat: &Seat, h: &Holder, stats: &Stats, now: i64) -> Option<Row> {
    let until = reset_utc(stats.limit.as_deref()?, local_parts((stats.ended_ms / 1000) as f64));
    if h.busy || stats.ended_ms <= seat.at || until.is_none_or(|at| at <= now) {
        return None;
    }
    let name = if h.name.is_empty() { super::model::last_folder(&h.dir) } else { h.name.clone() };
    let line = json!({"name": name, "cwd": h.dir, "account": seat.account, "status": "idle", "kind": "interactive"});
    Some(row_of(&line, &h.sid, &h.sid, stats, now))
}

/// The permission mode at the end of a talk.
fn mode_in(text: &str) -> String {
    let line = text.lines().rev().find(|l| l.contains(MODE_LINE));
    let v: Value = line.and_then(|l| serde_json::from_str(l).ok()).unwrap_or_default();
    v["permissionMode"].as_str().unwrap_or("").to_string()
}

fn mode_of(sid: &str) -> String {
    let read = || -> Option<String> {
        let mut file = fs::File::open(path_of(sid)?).ok()?;
        let len = file.metadata().ok()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw).ok()?;
        Some(mode_in(&String::from_utf8_lossy(&raw)))
    };
    read().unwrap_or_default()
}

fn send(home: &Path, seat: &Seat, h: &Holder, to: &Ai, go_on: bool) -> Result<(), Fail> {
    to.ready()?;
    let effort = stats_of(&h.sid).effort;
    let order = Order {
        child: seat.child,
        to: to.id.clone(),
        sid: h.sid.clone(),
        dir: h.dir.clone(),
        effort: if known_level(&effort) { effort } else { String::new() },
        mode: mode_of(&h.sid),
        go_on,
    };
    wisply_core::save(file(home, seat.pid, "go"), json!(order).to_string())
        .map_err(|e| Fail::new(format!("the terminal cannot be told ({e})")))?;
    // Back in the window it goes on with that account too.
    if let Some(id) = book::id_of(&h.sid) {
        book::change(&id, |k| (k.account, k.moved) = (to.account().to_string(), true));
    }
    Ok(())
}

/// Another account for a session in a terminal, as the user picked it. Nothing when this is no such session.
pub fn change(home: &Path, who: &str, to: &str) -> Option<Result<(), Fail>> {
    let (seat, h) = taken(home).into_iter().find(|(_, h)| h.sid == who || (!h.name.is_empty() && h.name == who))?;
    let run = || {
        let ai = ais::get(to)?;
        if ai.of != CLAUDE || ai.id == ais::CREDITS {
            return Err(Fail::new(if ai.of == CLAUDE {
                IN_TERMINAL.to_string()
            } else {
                format!("{} is no account of Claude: start a new session with it.", ai.name)
            }));
        }
        if ai.account() == seat.account {
            return Ok(());
        }
        if h.busy || h.behind {
            return Err(Fail::new("Claude still works: change the account once it is done or stopped"));
        }
        if ais::state(&ai, false)["state"] == "signin" {
            return Err(Fail::new(format!("{} is not signed in: do that on the page of the AI programs.", ai.name)));
        }
        let stats = stats_of(&h.sid);
        send(home, &seat, &h, &ai, stopped(&seat, &h, &stats, now()).is_some())
    };
    Some(run())
}

/// What happened in a terminal: the talk, a title and a text.
pub struct News {
    pub sid: String,
    pub kind: &'static str,
    pub title: String,
    pub body: String,
}

/// Looks at the sessions in terminals. One at the limit of its account goes on with another one, if the user wants that.
/// `told` keeps for which limit it was said that this did not work.
pub fn watch(home: &Path, mode: &str, playing: bool, guard: &mut Guard, told: &mut BTreeMap<String, i64>) -> Vec<News> {
    let (at, mut news) = (now(), Vec::new());
    for (seat, h) in taken(home) {
        let Some(row) = stopped(&seat, &h, &stats_of(&h.sid), at) else { continue };
        let until = row.reset_at.unwrap_or(0);
        let full = guard.full.entry(seat.account.clone()).or_default();
        *full = (*full).max(until);
        // What still runs behind it would end with the change.
        if mode != "auto" || playing || h.behind || file(home, seat.pid, "go").exists() {
            continue;
        }
        let Some(to) = switch::offer(home, &row, guard, at).filter(|o| o.used.is_some()) else { continue };
        let name = &row.name;
        let (kind, title, body) = match ais::get(&to.id).and_then(|ai| send(home, &seat, &h, &ai, true)) {
            Ok(()) => ("resumed", "account changed".into(), format!("{name} continues with {}", to.name)),
            Err(e) => ("limit", format!("{name} is at its limit"), e.msg),
        };
        if kind == "resumed" || told.insert(h.sid.clone(), until) != Some(until) {
            news.push(News { sid: h.sid.clone(), kind, title, body });
        }
    }
    news
}

fn by_word(word: &str) -> Result<Ai, Fail> {
    let low = word.to_lowercase();
    let mine: Vec<Ai> = ais::all().into_iter().filter(|a| a.of == CLAUDE && a.id != ais::CREDITS).collect();
    if let Some(ai) = mine.iter().find(|a| a.id == low || ais::account_name(a.account()).to_lowercase() == low) {
        return Ok(ai.clone());
    }
    if low == ais::CREDITS {
        return Err(Fail::new(IN_TERMINAL));
    }
    let ids: Vec<&str> = mine.iter().map(|a| a.id.as_str()).collect();
    Err(Fail::hint(
        format!("no Claude account '{word}', there is: {}", ids.join(", ")),
        "wisply agents ai account claude --name=\"Work\" adds one",
    ))
}

/// With which account a Claude in a terminal starts: the one that is asked for, else the usual one, or another one if that
/// has nothing left.
pub fn choose(home: &Path, cfg: &Map<String, Value>, want: &str, guard: &Guard) -> Result<Choice, Fail> {
    let signin = |ai: &Ai| ais::state(ai, false)["state"] == "signin";
    if !want.is_empty() {
        let ai = by_word(want)?;
        return Ok(Choice { signin: signin(&ai), id: ai.id, instead: String::new() });
    }
    let ai = by_word(&ais::chosen()).or_else(|_| ais::get(CLAUDE))?;
    let other = (switch::mode(cfg) == "auto").then(|| switch::instead(home, ai.account(), guard, now())).flatten();
    Ok(match other {
        Some(to) => Choice { id: to.id, instead: ai.name, signin: false },
        None => Choice { signin: !ai.account().is_empty() && signin(&ai), id: ai.id, instead: String::new() },
    })
}

/// Has the folder of this account ready and makes `cmd` use it. Says its name and the id it is known by, "" for the main
/// login.
pub fn dress(cmd: &mut Command, id: &str) -> Result<(String, String), Fail> {
    let ai = ais::get(id)?;
    ai.ready()?;
    cmd.envs(ai.env.iter().cloned());
    Ok((ai.name.clone(), ai.account().to_string()))
}

/// For `agents seat`, which the process beside Claude asks before it starts.
pub fn run(home: &Path, want: &str) -> Result<String, Fail> {
    let choice = choose(home, &crate::daemon::config::load(home), want, &Guard::load(home))?;
    Ok(json!(choice).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(sid: &str, busy: bool) -> Holder {
        let mut held = Holder::default();
        (held.sid, held.dir, held.busy) = (sid.into(), "C:/work/shop".into(), busy);
        held
    }

    fn limit(ended_ms: i64) -> Stats {
        let limit = Some("You've hit your session limit · resets 11:59pm".to_string());
        Stats { limit, ended_ms, model: "claude-opus-5-6".into(), ..Stats::default() }
    }

    #[test]
    fn only_a_limit_of_the_account_it_has_now_stops_a_terminal() {
        let at = now();
        let seat = Seat { account: "work".into(), at: (at - 60) * 1000, ..Seat::default() };
        // Close to midnight the time would be the one of the next day, which is fine as well.
        let row = stopped(&seat, &held("s1", false), &limit((at - 5) * 1000), at).unwrap();
        assert_eq!((row.id.as_str(), row.account.as_str(), row.name.as_str()), ("s1", "work", "shop"));
        assert!(row.reset_at > Some(at) && !row.background);
        assert!(stopped(&seat, &held("s1", true), &limit((at - 5) * 1000), at).is_none(), "it works again");
        assert!(stopped(&seat, &held("s1", false), &limit((at - 90) * 1000), at).is_none(), "the account before");
        assert!(stopped(&seat, &held("s1", false), &Stats { limit: None, ..limit(at * 1000) }, at).is_none());
    }

    #[test]
    fn the_last_mode_of_a_talk_counts() {
        let talk = concat!(
            r#"{"type":"permission-mode","permissionMode":"plan","sessionId":"a"}"#,
            "\n",
            r#"{"type":"user","message":{"content":"hi"}}"#,
            "\n",
            r#"{"type":"permission-mode","permissionMode":"acceptEdits","sessionId":"a"}"#,
            "\n",
            r#"{"type":"assistant"}"#,
            "\n"
        );
        assert_eq!((mode_in(talk).as_str(), mode_in("{}\nx").as_str()), ("acceptEdits", ""));
    }

    #[test]
    fn a_seat_gets_its_order_once_and_only_for_its_own_claude() {
        let home = std::env::temp_dir().join(format!("wisply-seat-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        sit(&home, 77, "work");
        assert_eq!(all(&home).iter().map(|s| (s.child, s.account.as_str())).collect::<Vec<_>>(), [(77, "work")]);
        let mut rows = [json!({"pid": 77}), json!({"pid": 78})];
        mark(&home, &mut rows);
        assert_eq!((rows[0]["account"].as_str(), rows[1]["account"].as_str()), (Some("work"), None));
        let go = Order { child: 77, to: CLAUDE.into(), sid: "a-1".into(), ..Order::default() };
        let put = |o: &Order| wisply_core::save(file(&home, std::process::id(), "go"), json!(o).to_string()).unwrap();
        put(&go);
        assert_eq!((order(&home, 77), order(&home, 77)), (Some(go.clone()), None));
        put(&go);
        assert_eq!(order(&home, 78), None, "another Claude began in between");
        put(&Order { sid: "../x".into(), ..go });
        assert_eq!(order(&home, 77), None);
        leave(&home);
        assert!(all(&home).is_empty());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_seat_of_a_process_that_is_gone_is_taken_away() {
        let home = std::env::temp_dir().join(format!("wisply-seat-gone-{}", std::process::id()));
        fs::create_dir_all(place(&home)).unwrap();
        let old = file(&home, 1, "json");
        let born = sys::started(std::process::id()).map_or(1, |at| at + 1);
        fs::write(&old, json!(Seat { pid: std::process::id(), born, ..Seat::default() }).to_string()).unwrap();
        assert!(all(&home).is_empty() == sys::started(std::process::id()).is_some());
        let _ = fs::remove_dir_all(&home);
    }
}
