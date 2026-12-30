//! `wisply scout "<question>"`: finds where and how something is done in the code in one call, so the
//! calling AI skips a chain of grep and read round trips. In order: the kept answer while its files are
//! unchanged, the code map for a one-name "where is X", else cheap helpers: Haiku twice, each reads what Wisply's own
//! search finds, a third look at the first answer, and Sonnet where that doubts it. While somebody works on code they
//! stand `ready` in the daemon. Codex searches by itself, read-only. The places and key lines are checked against the
//! files before they go back, together with the code of the first place and the lines that call it.

mod around;
mod ask;
pub(crate) mod check;
mod flash;
mod memory;
mod pair;
mod place;
pub(crate) mod ready;
mod search;
#[cfg(test)]
mod tests;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisply_core::Fail;

use check::Said;
use search::Search;

const TIMEOUT: (u64, u64, u64) = (10, 90, 300);
/// The daemon keeps an answer after the caller has it. Where it cannot, the caller waits so long for the note.
const NOTE_WAIT: (Duration, Duration) = (Duration::from_secs(30), Duration::from_millis(1500));
/// What the daemon is asked for then.
pub const KEEP: &str = "scout-keep";
const NOTE_PLACES: usize = 5;
const NOTE_CHARS: usize = 700;
const QUESTION_CHARS: usize = 400;
/// So many files of the code map stand in for an answer when no helper gave one.
const NEAR_SHOWN: usize = 8;
/// Measured over 14 days of real sessions: a burst of look-ups took 5.6 round trips, scout takes one.
pub const TRIPS_SAVED: f64 = 4.6;
/// What one look-up round trip cost on average in those sessions (Opus, cached context).
pub const TRIP_USD: f64 = 0.105;

pub const USAGE: &str = "wisply scout \"<question>\" [--dir d] [--with claude|codex] [--fresh] [--timeout 90s]
Finds where and how something is done in this code in one call: Wisply searches, two cheap helpers (Haiku; or one
Codex) pick what answers the question, Sonnet decides where they differ, and back come file:line places and the key
lines, each checked against the files, with the code of the first place (up to 40 lines) and its callers. A short
\"where is <name>\" comes from the code map without AI, and an answer is kept until one of its files changes (--fresh
asks again). At a usage limit it lists the closest names of the code map. Use it instead of a chain of grep/read
calls; read a place it names only when its code is not shown or you want to edit it. Ask in English, like the names in
the code. --dir searches in that folder alone; outside of a project it takes the one the question names.";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub question: String,
    pub dir: Option<String>,
    pub with: String,
    pub fresh: bool,
    pub timeout_s: u64,
    pub help: bool,
}

pub fn parse(args: &[String]) -> Result<Ask, String> {
    let mut ask = Ask { with: "auto".into(), timeout_s: TIMEOUT.1, ..Ask::default() };
    let mut words: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--dir" => ask.dir = Some(value("--dir")?),
            "--with" => {
                let with = value("--with")?.to_lowercase();
                if !["auto", "claude", "codex"].contains(&with.as_str()) {
                    return Err("--with is claude, codex or auto".into());
                }
                ask.with = with;
            }
            "--timeout" => {
                let secs = crate::job::duration(&value("--timeout")?).ok_or("--timeout takes a time like 90s or 2m")?;
                ask.timeout_s = secs.clamp(TIMEOUT.0, TIMEOUT.2);
            }
            "--fresh" => ask.fresh = true,
            "help" | "-h" | "--help" if words.is_empty() => ask.help = true,
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            word => words.push(word),
        }
    }
    ask.question = words.join(" ").trim().chars().take(QUESTION_CHARS).collect();
    if ask.question.is_empty() && !ask.help {
        return Err("say what to find: wisply scout \"where is the retry of the auto proxy\"".into());
    }
    Ok(ask)
}

fn usage(why: &str) -> ExitCode {
    eprintln!("{}", Fail::hint(why, "wisply scout help").text());
    ExitCode::from(2)
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

struct Run<'a> {
    home: &'a Path,
    started: Instant,
}

impl Run<'_> {
    fn ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn log(&self, by: &str, said: Option<&Said>, cost: f64, how: &str) {
        let line = json!({
            "at": now(),
            "by": by,
            "ms": self.ms(),
            "cost": cost,
            "places": said.map_or(0, |s| s.places.len()),
            "dropped": said.map_or(0, |s| s.dropped),
            "how": how,
        });
        let path = self.home.join("scout").join("log.jsonl");
        let _ = fs::create_dir_all(self.home.join("scout"));
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn secs(ms: u64) -> String {
    if ms < 10_000 { format!("{:.1} s", ms as f64 / 1000.0) } else { format!("{} s", ms / 1000) }
}

/// The note in Wisply's memory for this question, made once and replaced when the answer changes.
fn note(home: &Path, root: &Path, text: &str, old: Option<i64>, wait: Duration) -> Option<i64> {
    let mut argv = vec!["remember".to_string(), text.to_string(), "--kind".into(), "code".into()];
    if let Some(id) = old {
        argv.extend(["--replace".into(), id.to_string()]);
    }
    let (home, root) = (home.to_path_buf(), root.to_path_buf());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(crate::client::ask_as(&home, &argv, "", None, &root));
    });
    let (code, reply) = rx.recv_timeout(wait).ok()?.ok()?;
    let id = reply.split_once('#')?.1.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok();
    if code == 0 { id } else { old }
}

/// An answer for the next time somebody asks the same.
#[derive(Serialize, Deserialize)]
struct Kept {
    root: PathBuf,
    question: String,
    text: String,
    files: Vec<String>,
    note: String,
}

impl Kept {
    fn keep(&self, home: &Path, wait: Duration) {
        let old = memory::note_of(home, &self.root, &self.question);
        let id = note(home, &self.root, &self.note, old, wait);
        memory::keep(home, &self.root, &self.question, &self.text, &self.files, id, now());
    }

    /// Gives it to the daemon; nobody has to wait for the note then.
    fn hand_over(&self, home: &Path) {
        let line = serde_json::to_string(self).unwrap_or_default();
        if !crate::client::tell(home, &[KEEP, &line]) {
            self.keep(home, NOTE_WAIT.1);
        }
    }
}

/// `scout-keep <answer>` in the daemon, asked by scout only.
pub fn keep_later(home: &Path, args: &[String]) -> (i32, String) {
    let Some(kept) = args.first().and_then(|line| serde_json::from_str::<Kept>(line).ok()) else {
        return (1, format!("{KEEP} takes an answer of scout"));
    };
    let home = home.to_path_buf();
    thread::spawn(move || {
        // They all write the same file of their project.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        kept.keep(&home, NOTE_WAIT.0);
    });
    (0, String::new())
}

fn show(text: &str) -> ExitCode {
    println!("{text}");
    let _ = std::io::stdout().flush();
    ExitCode::SUCCESS
}

fn helper_footer(model: &str, ms: u64, seen: &crate::job::helper::Seen, said: &Said) -> String {
    let spent = if seen.cost > 0.0 {
        format!("${:.4}", seen.cost)
    } else {
        format!("{}k tokens", (seen.input + seen.written + seen.read + seen.output).div_ceil(1000))
    };
    let mut footer = format!("(scout: {model}, {}, {spent}, {} searches", secs(ms), seen.steps);
    if said.dropped > 0 {
        footer.push_str(&format!("; {} places or key lines dropped, they did not match the files", said.dropped));
    }
    footer.push(')');
    footer
}

/// What the code map has when no helper answered, for example at a usage limit; `None` when it has nothing either.
fn without_helper(why: &str, near: &[String], within: &str) -> Option<String> {
    let lines: Vec<String> =
        near.iter().filter(|l| l.starts_with(within)).take(NEAR_SHOWN).map(|l| format!("  {l}")).collect();
    (!lines.is_empty()).then(|| {
        format!(
            "NO ANSWER: {why}\nCLOSEST NAMES in the code map, not read by a helper, the right place may be missing:\n{}\n\
             (scout: code map, no AI; read what fits, or grep)",
            lines.join("\n")
        )
    })
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let ask = match parse(args) {
        Ok(ask) if ask.help => return show(USAGE),
        Ok(ask) => ask,
        Err(why) => return usage(&why),
    };
    let place = match place::find(home, &ask) {
        Ok(place) => place,
        Err(fail) => {
            eprintln!("{}", fail.text());
            return ExitCode::from(2);
        }
    };
    let (root, asked) = (place.root.clone(), place.asked(&ask.question));
    let show = |text: &str| show(&place.told(text));
    let run = Run { home, started: Instant::now() };
    if !ask.fresh
        && let Some(text) = memory::find(home, &root, &asked)
    {
        run.log("memory", None, 0.0, "");
        return show(&format!("{text}\n(scout: from memory, its files are unchanged; --fresh asks again)"));
    }
    let names = flash::names(&ask.question);
    if !ask.fresh && flash::plain(&ask.question, &names) {
        let map = flash::exact(home, &root, &names, flash::until());
        let inside = |said: &Said| said.places.iter().all(|p| p.path.starts_with(&place.within));
        if let Some(mut said) = flash::answer(&ask.question, &names, &map, &root).filter(inside) {
            around::add(&mut said, &ask.question, &root, Search::new(&root, &place.within).as_ref());
            run.log("flash", Some(&said), 0.0, "");
            return show(&check::render(&said, "(scout: code map, no AI)"));
        }
    }
    let hints = {
        let (home, root, question) = (home.to_path_buf(), root.clone(), ask.question.clone());
        move || {
            let until = flash::until();
            let mut map = flash::exact(&home, &root, &names, until);
            map.near = flash::near(&home, &root, &question, until);
            flash::hints(&map)
        }
    };
    let got = match ask::run(home, &place, &ask.with, &ask.question, hints, Duration::from_secs(ask.timeout_s)) {
        Ok(got) => got,
        Err(why) => {
            run.log("none", None, 0.0, &why);
            let near = flash::near(home, &root, &ask.question, flash::until());
            if let Some(text) = without_helper(&why, &near, &place.within) {
                return show(&text);
            }
            eprintln!("{}", Fail::hint(why, "search with grep and read yourself, or wisply code <name>").text());
            return ExitCode::from(1);
        }
    };
    let (mut said, search) = (got.said, got.search);
    around::add(&mut said, &ask.question, &root, search.as_ref());
    run.log(got.by, Some(&said), got.seen.cost, got.how);
    let footer = helper_footer(got.model, got.ms, &got.seen, &said);
    let body = check::render(&said, "");
    let shown = show(&check::render(&said, &footer));
    if said.whole() {
        let places = check::places_text(&said, NOTE_PLACES);
        let note = format!("Code places for \"{}\" (wisply scout): {places}", ask.question);
        let note = note.chars().take(NOTE_CHARS).collect();
        Kept { root, question: asked, text: body, files: said.files(), note }.hand_over(home);
    }
    shown
}

/// Totals of the log for `wisply tokens`: answers by source, helper cost, and the round trips they likely
/// saved.
pub fn stats(home: &Path) -> Option<String> {
    let text = fs::read_to_string(home.join("scout").join("log.jsonl")).ok()?;
    let (mut memory, mut flash, mut helper, mut failed, mut cost) = (0u64, 0u64, 0u64, 0u64, 0.0f64);
    for line in text.lines() {
        let Ok(entry) = serde_json::from_str::<Value>(line) else { continue };
        cost += entry["cost"].as_f64().unwrap_or(0.0);
        let places = entry["places"].as_u64().unwrap_or(0);
        match entry["by"].as_str().unwrap_or_default() {
            "memory" => memory += 1,
            "flash" => flash += 1,
            "none" => failed += 1,
            _ if places > 0 => helper += 1,
            _ => failed += 1,
        }
    }
    let answered = memory + flash + helper;
    if answered + failed == 0 {
        return None;
    }
    let trips = answered as f64 * TRIPS_SAVED;
    Some(format!(
        "scout: {answered} answers ({memory} from memory, {flash} from the code map, {helper} by the helper{}) for \
         ${cost:.2}; estimate ~{trips:.0} look-up round trips saved, ~${:.2} at ${TRIP_USD} each (all time)",
        if failed > 0 { format!(", {failed} without places") } else { String::new() },
        trips * TRIP_USD
    ))
}
