//! The setup check in the window and once a day. It runs as a program of its own: it reads a lot, and the daemon stays
//! quick meanwhile.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Call, Fail};

use super::super::super::local::plan::Prio;
use super::super::super::local::sys;
use super::super::super::memory::smart::epoch;
use super::super::super::{Daemon, agents, config, game};
use super::points::{self, Act};
use super::{WORD, leave, shown, store};

const USAGE: &str = "board setup [check | fix <key|all> | leave <key> | ask <key> | undo <key>]";
const SWITCH: &str = "setup_check";
const LOG: &str = "setup-check.log";
const FIRST: Duration = Duration::from_secs(10 * 60);
const TICK: Duration = Duration::from_secs(10 * 60);
const DAY_S: u64 = 20 * 3600;
/// Nobody works for so long; after some days without such a moment a short one has to do.
const QUIET_S: u64 = 10 * 60;
const LATE_S: u64 = 3 * 24 * 3600;
const LATE_QUIET_S: u64 = 60;
/// A slow line may take its time to load ffmpeg.
const LONGEST: Duration = Duration::from_secs(20 * 60);
const POLL: Duration = Duration::from_millis(200);

#[derive(Default)]
struct State {
    running: bool,
    why: String,
}

static STATE: Mutex<State> = Mutex::new(State { running: false, why: String::new() });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the state back to rest, also when the run panics.
struct Ending;

impl Drop for Ending {
    fn drop(&mut self) {
        state().running = false;
    }
}

/// The reasons a run gave, without the lines about how to use it.
fn reasons(log: &str) -> String {
    log.lines().filter_map(|l| l.strip_prefix("err: ")).collect::<Vec<_>>().join("; ")
}

fn wait(home: &Path, args: &[&str], prio: Prio) -> Result<(), String> {
    let log = home.join(LOG);
    let _ = fs::remove_file(&log);
    let exe = std::env::current_exe().map_err(|e| format!("cannot find Wisply itself ({e})"))?;
    let words: Vec<String> = ["doctor", WORD].iter().chain(args).map(|w| (*w).to_string()).collect();
    let pid = sys::spawn(&exe, &words, home, &log, prio).ok_or("the check did not start")?;
    let started = Instant::now();
    while sys::alive(pid) {
        if started.elapsed() > LONGEST {
            sys::kill(pid);
            return Err("the check took longer than 20 minutes and was stopped".to_string());
        }
        thread::sleep(POLL);
    }
    let said = reasons(&fs::read_to_string(&log).unwrap_or_default());
    if said.is_empty() { Ok(()) } else { Err(said) }
}

/// Runs one check at a time. False: one is running already.
fn run(home: &Path, args: &[&str], prio: Prio) -> bool {
    {
        let mut s = state();
        if s.running {
            return false;
        }
        *s = State { running: true, ..State::default() };
    }
    let _ending = Ending;
    let why = wait(home, args, prio).err().unwrap_or_default();
    state().why = why;
    true
}

fn launch(home: &Path, args: Vec<String>) -> Result<(), Fail> {
    let home = home.to_path_buf();
    let work = move || {
        run(&home, &args.iter().map(String::as_str).collect::<Vec<_>>(), Prio::Low);
    };
    let started = thread::Builder::new().name("setup-check".into()).spawn(work);
    started.map(|_| ()).map_err(|e| Fail::new(format!("the check did not start ({e})")))
}

/// Whether the check runs now. One that broke off leaves no time behind, so the try itself counts for the day.
fn turn(last: u64, tried: &mut u64, now: u64, quiet: impl Fn(u64) -> bool) -> bool {
    let go = due(last.max(*tried), now, quiet);
    if go {
        *tried = now;
    }
    go
}

/// Whether it is time: a day later, and a moment in which nobody is held up.
fn due(at: u64, now: u64, quiet: impl Fn(u64) -> bool) -> bool {
    let age = now.saturating_sub(at);
    age >= DAY_S && quiet(if at > 0 && age >= LATE_S { LATE_QUIET_S } else { QUIET_S })
}

/// Tells the user once about every new question.
fn tell(home: &Path) {
    let kept = store::load(home);
    let open: std::collections::BTreeSet<String> = points::items(&kept.result)
        .into_iter()
        .filter(|i| i.open(&kept.no) && i.act != Act::Safe)
        .map(|i| i.key)
        .collect();
    if open.iter().any(|key| !kept.told.contains(key)) {
        let title = format!("Your setup has {} of 100 points", kept.result["points"]);
        let things =
            if open.len() == 1 { "One thing needs".to_string() } else { format!("{} things need", open.len()) };
        agents::remind(home, &title, &format!("{things} your yes. Open Wisply to see it."));
    }
    let _ = store::change(home, |k| k.told = open);
}

/// Once a day. Only for the Wisply of this user: a second one for a test would change the same AI apps.
pub fn start(d: &Arc<Daemon>) {
    if !wisply_proto::is_default_home(&d.home) {
        return;
    }
    let d = Arc::clone(d);
    let watch = move || {
        game::behind();
        thread::sleep(FIRST);
        let mut tried = 0;
        loop {
            let on = config::on(&config::load(&d.home), SWITCH);
            let quiet = |s| d.free_for(s) && game::running().is_empty();
            if on && turn(store::load(&d.home).at, &mut tried, epoch(), quiet) {
                run(&d.home, &["--fix"], Prio::Idle);
                tell(&d.home);
            }
            thread::sleep(TICK);
        }
    };
    let _ = thread::Builder::new().name("setup-daily".into()).spawn(watch);
}

pub fn board(d: &Daemon, c: &Call) -> Result<Value, Fail> {
    let key = || c.pos.get(2).cloned().ok_or_else(|| Fail::hint("which one?", USAGE));
    let word = c.pos.get(1).map(String::as_str);
    let changes = matches!(word, Some("fix" | "leave" | "ask" | "undo"));
    if changes && state().running {
        return Err(Fail::new("a check is running, try again when it is done"));
    }
    match word {
        None => {}
        Some("check") => launch(&d.home, vec!["--fix".into()])?,
        Some("fix") => launch(&d.home, vec!["yes".into(), key()?])?,
        Some("undo") => launch(&d.home, vec!["undo".into(), key()?])?,
        Some(what @ ("leave" | "ask")) => leave(&d.home, &key()?, what == "leave").map_err(Fail::new)?,
        Some(other) => return Err(Fail::hint(format!("unknown word '{other}'"), USAGE)),
    }
    let mut out = shown(&d.home);
    let s = state();
    out["running"] = json!(s.running || matches!(word, Some("check" | "fix" | "undo")));
    out["why"] = json!(s.why);
    out["on"] = json!(config::on(&config::load(&d.home), SWITCH));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_is_due_after_a_day_in_a_quiet_moment() {
        let now = 100 * DAY_S;
        assert!(due(0, now, |s| s == QUIET_S), "the first one waits for a quiet moment too");
        assert!(!due(now - DAY_S + 60, now, |_| true) && due(now - DAY_S, now, |s| s == QUIET_S));
        assert!(!due(now - DAY_S, now, |s| s < QUIET_S));
        assert!(due(now - LATE_S, now, |s| s == LATE_QUIET_S), "late: a minute is enough");
    }

    #[test]
    fn a_check_that_broke_off_waits_for_the_next_day() {
        let (now, mut tried) = (100 * DAY_S, 0);
        assert!(!turn(0, &mut tried, now, |_| false) && tried == 0, "no try while the PC is in use");
        assert!(turn(0, &mut tried, now, |_| true));
        assert!(!turn(0, &mut tried, now + 60, |_| true), "it noted no time, and still not again at once");
        assert!(turn(0, &mut tried, now + DAY_S, |_| true));
    }

    #[test]
    fn only_reasons_are_shown_from_the_log() {
        assert_eq!(reasons("done x\nerr: a: no\nsetup: 90 of 100\nerr: b: full\n"), "a: no; b: full");
        assert_eq!(reasons("setup: 100 of 100"), "");
    }
}
