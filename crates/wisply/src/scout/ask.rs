//! One run of the cheap helper. On Haiku it has no tools: Wisply searches the code (`search`) and sends the
//! functions that hit, the helper names what else it wants to see and then the places. It is one that stood `ready` in
//! the daemon, or it starts now. Codex, and Haiku where there is nothing to search or the talk ends without an answer,
//! search by themselves, read-only.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::check::{self, Said};
use super::flash;
use super::pair::{self, Pair};
use super::place::Place;
use super::ready::{self, Role};
use super::search::{Found, LINES_MAX, Search};
use crate::codemode::shell;
use crate::job::helper::{self, Seen};

pub(super) const CHEAP: &str = "haiku";
const BUDGET_USD: &str = "0.3";
const TOOLS: &str = "Read,Glob,Grep";
const POLL: Duration = Duration::from_millis(100);
const DRAIN: Duration = Duration::from_secs(3);
const ERR_BYTES: u64 = 16 * 1024;
const ERR_CHARS: usize = 300;
/// How often the helper may ask to see more code before it has to answer.
const LOOKS: u32 = 3;
/// So many places the code map finds are shown as code: at first, and for each time the helper asks it again.
const MAP_CODE: (usize, usize) = (8, 3);
/// Files whose names the first turn gets, and how long it waits for them.
const NAMED_FILES: usize = 12;
const NAMES_WAIT: Duration = Duration::from_millis(600);
/// A second look that takes longer is not waited for.
const CHECK_WAIT: Duration = Duration::from_secs(8);

/// A helper without tools starts with this alone, so one that is ready can do any of the work.
const NEUTRAL: &str = "You work for a program that searches code for another AI. The first message gives you your \
rules and your task. You have no tools.";
/// The rules for a helper that talks with `search`: this, how it starts, when it answers, and the rest; the answer shape
/// is what `check::verify` reads.
const SCOUT: &str = "You are a code scout: another AI asked a question about a code base, you name the exact \
places that answer it. You have no tools. A search engine works for you and shows code as \"== path:start-end\" \
with numbered lines.";
const WORDS_FIRST: &str = "First you get the question and say it in other words, so the search finds more. The next \
message has the question, the files, the first hits of a plain word search, the functions that hold the words you \
expect in the code, and what a code map finds closest in meaning: the code of its best places and the names of more. \
All of it can be wrong or incomplete; a name or a file that fits the question is worth a look.";
/// The rules for the second look at an answer; `doubt` reads its verdict.
const CHECK: &str = "Another AI asked a question about a code base and a quick helper answered it. You see the \
question, the answer and the code of its places. Quick helpers often take a place that is only near: the opposite \
case, the caller, a neighbour, one part, another kind of thing with a similar name, or code that sets up what the \
question asks about instead of doing it.
Read the question word by word: which thing, which action, which condition does it ask for? Then look whether the code \
shown does exactly that.
Reply with two lines, nothing else:
ASKED: <what exactly is asked for, at most 12 words>
VERDICT: FITS or DOUBT, then at most 10 words why";
/// What the check hears besides, when the question asks for several things.
const CHECK_PARTS: &str = "The question asks for several things. FITS when the code shown holds a place for each of \
them, even if one function has only one; otherwise DOUBT, and name what has no place yet.";
/// Two helpers share a question that asks for several things: each is sure of one end of it. With one description for
/// all of them the search found the first thing and missed the second.
pub(super) const ENDS: [&str; 2] = ["first", "last"];
/// What `Talked::again` asks for after a doubt; the helper still knows all it has seen.
const AGAIN: &str = "Another helper answered the same question, and a check read both answers. Look for what has no \
place yet with LOOK: and several lines at once, or answer when you know it. Your answer has the same format and names \
the place of each thing the question asks for, up to 6 places, also those of the other helper that fit.";
/// So often it may ask to see more code then.
const LOOKS_AGAIN: u32 = 2;
/// Another look costs a second, and a wrong answer is found by the check.
const SOON: &str = "Most of the time the code that answers the question is already shown: then answer at once, a check \
follows. Only when no shown function does what is asked, reply with LOOK:";
const TALK: &str = "and 4 to 12 lines, nothing else, each line one of
- a short case-insensitive regex for text the code itself would contain: function names, constants, error texts, \
config keys the way a programmer of this project would write them, several variants, the most telling first, no \
everyday words
- path:start-end to see these lines
- file: path to see what a file or folder holds
- ask: what the code does, in other words than the question (the code map finds it by meaning)
Ask for everything you may need at once; at most 3 times.

Answer in exactly this format, short, nothing before or after it:
ANSWER: <one sentence with the real values, max 25 words>
PLACES:
<file>:<start>-<end>  <what is there, max 6 words>
KEY LINES: <line>, <line>
MISSING: none

<file> is the end of its path, folder and name: memory/code.rs. 1 to 3 places, the whole range for a function, first the \
one that does what is asked. When the question asks when, how often, from what limit or on what condition something \
happens, the first place is the one that decides, before the function that does the work. KEY LINES are 1 to 4 line \
numbers of the first place that prove the answer.

Only lines you saw; a wrong place is worse than a missing one. Look for every part of the question that has no \
place yet before you answer. MISSING is only for a part you looked for and did not find; function bodies, callers or \
details you did not read are not missing. Most answers end with MISSING: none.";

/// The rules for the helper that searches by itself.
pub const RULES: &str = "You are a code scout. Another AI asked a question about the code in the current folder. \
Find the exact places fast and answer with as little text as possible.

Rules:
- At most 3 search turns, then answer. Turn 1: at least 4 different searches at once as parallel tool calls (Grep \
with several word variants, Glob for file names). Later turns: all useful calls at once, up to 8 (more Greps, Read \
of the most likely line ranges).
- Code map hints, when given, are names that matched the question; check them, they can be wrong or incomplete.
- Read only line ranges (offset and limit), never whole big files.
- Precision over completeness: a wrong place is worse than a missing one. Never guess a line number; report only \
lines you saw.
- Paths relative to the current folder, forward slashes.
- Never change anything; only read.
- The asker gets the code of the first place and its callers. For one function give its whole range.
- When the question asks when, how often, from what limit or on what condition something happens, the first place is \
the one that decides (the check, often in the caller), before the function that does the work. The line with that \
check and the line that sets the limit's value are key lines.
- MISSING is only for a part of the question that has no place in your answer. Function bodies, callers or \
details you did not read are not missing. Most answers end with MISSING: none.

Answer in exactly this format and nothing else:
ANSWER: <1-2 sentences that answer the question>
PLACES:
<path>:<start>-<end>  <what is there, max 12 words>
(max 6 places, most important first)
KEY LINES:
<path>:<line>: <the exact code line>
(max 8 lines)
MISSING: none";

/// How one run ended.
pub struct Got {
    pub by: &'static str,
    /// The helpers that answered, for the last line of the reply.
    pub model: &'static str,
    /// How it was settled; it stands in the log.
    pub how: &'static str,
    pub said: Said,
    pub seen: Seen,
    pub ms: u64,
    /// What Wisply searched with, when it did.
    pub search: Option<Search>,
}

/// The first message of a talk: the question and all Wisply found for it without a model.
fn opening(question: &str, names: &str, hits: &str, written: &str, map: &str) -> String {
    let part = |head: &str, text: &str| if text.is_empty() { String::new() } else { format!("\n\n{head}:\n{text}") };
    let (names, written) = (part("Files", names), part("Functions with the words you expect", written));
    format!("Question: {question}{names}\n\nFirst hits:\n{hits}{written}{}", part("Code map", map))
}

/// The names of the closest files without their lines, `src/cache.rs: load, Store.save`.
fn names_of(found: &[String], within: &str) -> String {
    let here = found.iter().filter(|line| line.starts_with(within)).take(NAMED_FILES);
    let bare = |line: &String| {
        let (path, names) = line.split_once(':')?;
        let names = names.split(", ").map(|name| name.trim_start_matches(|c: char| c.is_ascii_digit()).trim());
        Some(format!("{path}: {}", names.collect::<Vec<_>>().join(", ")))
    };
    here.filter_map(bare).collect::<Vec<_>>().join("\n")
}

/// The first turn: the question in the words of a programmer. The code map compares meanings, and the comment and the
/// name of a function say what it does in other words than somebody who asks for it. The words of its code find what
/// has neither. All of them depend on what the project is and how it names things.
fn in_other_words(question: &str, languages: &str, intro: &str, names: &str, end: &str) -> String {
    let part = |head: &str, text: &str| if text.is_empty() { String::new() } else { format!("{head}{text}") };
    let languages = part("\nLanguages: ", languages);
    let intro = part("\nThe project: ", intro);
    let names = part("\n\nNames a first search found, maybe not the right ones:\n", names);
    format!(
        "Question: {question}{languages}{intro}{names}\n\nThe code comes with the next message. For the search, reply with these \
         four lines in English and nothing else:\nDOC: <the comment a programmer would write above the function that \
         does it, plain words, max 12 words>\nNAMES: <6 names a programmer could have given this function, short ones \
         too, snake_case, separated by spaces>\nCODE: <6 words, calls or literals that must stand in the code of that \
         function, as written there, separated by spaces>\nPARTS: <in how many different functions the answer stands: 1 \
         for one thing, more when the question asks for several things; a digit>\nWhen it asks for several things, the \
         other three lines are only about the {end} of them."
    )
}

/// What a helper hears besides, when the question asks for several things.
fn share_of(end: &str) -> String {
    format!(
        "The question asks for several things. Make sure of the {end} one: another helper looks for the rest. Of the \
         others name a place only where their code is already shown; up to 6 places. MISSING is only about the {end} one."
    )
}

/// Between two things a question asks for.
const JOINTS: [&str; 7] = [", ", "; ", ": ", "? ", " and ", " und ", " plus "];

/// The question asks for several things, as its words and the helper that read it say.
fn several(question: &str, reply: &str) -> bool {
    let count = line_of(reply, "PARTS:").and_then(|said| said.chars().find_map(|c| c.to_digit(10)));
    count.is_some_and(|n| n > 1) && JOINTS.iter().any(|joint| question.contains(joint))
}

/// What stands behind `mark` in that reply.
fn line_of<'a>(reply: &'a str, mark: &str) -> Option<&'a str> {
    let after = |line: &'a str| {
        let (before, words) = line.split_once(mark)?;
        (!before.contains(char::is_alphanumeric)).then_some(words)
    };
    reply.lines().find_map(after)
}

/// The comment and the names of that reply, each a question for the code map.
fn other_words(reply: &str) -> Vec<String> {
    let bare = |words: &str| {
        let words = words.replace(|c: char| !c.is_alphanumeric(), " ");
        words.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let said = ["DOC:", "NAMES:"].iter().filter_map(|mark| line_of(reply, mark));
    said.map(bare).filter(|words| !words.is_empty()).collect()
}

/// What the code map found below the folder the question is about, with some of its code.
fn mapped(search: &mut Search, mut answers: Vec<Vec<String>>, within: &str, code: usize) -> String {
    answers.iter_mut().for_each(|found| found.retain(|line| line.starts_with(within)));
    search.mapped(&answers, code)
}

/// The words of a line that asks the code map.
pub(super) fn in_words(line: &str) -> Option<&str> {
    let (kind, words) = line.trim_start_matches([' ', '-', '*', '`']).split_once(':')?;
    let words = words.trim_matches([' ', '`', '"']);
    (kind.eq_ignore_ascii_case("ask") && !words.is_empty()).then_some(words)
}

/// What the helper asked for: the code map answers what is said in words, the search the rest.
fn look(search: &mut Search, lines: &[&str], within: &str, map: impl Fn(&str) -> Vec<String>) -> String {
    search.turn();
    let mut out: Vec<String> = Vec::new();
    for words in lines.iter().filter_map(|l| in_words(l)) {
        out.push(mapped(search, vec![map(words)], within, MAP_CODE.1));
    }
    let rest: Vec<&str> = lines.iter().copied().filter(|l| in_words(l).is_none()).collect();
    if !rest.is_empty() {
        out.push(search.look(&rest));
    }
    out.retain(|text| !text.is_empty());
    if out.is_empty() { "No hits.".into() } else { out.join("\n\n") }
}

/// The code map hints, as they follow the question.
fn hint_text(hints: &[String]) -> String {
    if hints.is_empty() { String::new() } else { format!("\n\nCode map hints:\n{}", hints.join("\n")) }
}

/// Writes the question at once, so the helper never gives up on its input, and then what comes over the
/// channel. The helper starts to work when the sender is gone.
pub(super) fn feed<W: Write + Send + 'static>(mut pipe: W, question: String) -> mpsc::Sender<String> {
    let (tell, told) = mpsc::channel::<String>();
    thread::spawn(move || {
        for part in std::iter::once(question).chain(told) {
            if pipe.write_all(part.as_bytes()).and_then(|()| pipe.flush()).is_err() {
                return;
            }
        }
    });
    tell
}

/// What a helper without tools does; Wisply shows it the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Says the question in other words first, then finds the places.
    Words,
    /// Says whether an answer fits its question.
    Check,
}

impl Way {
    fn role(self) -> Role {
        match self {
            Self::Words => Role::Talk,
            Self::Check => Role::Check,
        }
    }

    /// Its first message: the rules and what it starts with.
    fn opens(self, text: &str) -> String {
        let (first, when) = match self {
            Self::Words => (WORDS_FIRST, SOON),
            Self::Check => return format!("{CHECK}\n\n{text}"),
        };
        format!("{SCOUT}\n\n{first}\n{when} {TALK}\n\n{text}")
    }
}

fn claude(exe: &Path, model: &str) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(["-p", "--model", model, "--effort", "low", "--output-format", "stream-json", "--verbose"])
        .args(["--strict-mcp-config", "--no-session-persistence", "--permission-mode", "dontAsk"])
        .args(["--max-budget-usd", BUDGET_USD]);
    helper::clean_env(&mut cmd, "scout");
    cmd.env("WISPLY_SCOUT", "1");
    cmd
}

/// A helper without tools. It runs outside of the project, so it loads nothing but its rules.
pub(super) fn talker(home: &Path, exe: &Path, model: &str) -> Command {
    let mut cmd = claude(exe, model);
    cmd.args(["--input-format", "stream-json", "--setting-sources", "", "--tools", "", "--system-prompt", NEUTRAL]);
    cmd.env("MAX_THINKING_TOKENS", "0").env_remove("CLAUDE_CODE_EFFORT_LEVEL");
    let own = home.join("scout");
    if std::fs::create_dir_all(&own).is_ok() {
        cmd.current_dir(own);
    }
    cmd
}

/// A helper that searches by itself.
fn searcher(by: &str, exe: &Path, root: &Path) -> Command {
    if by != "codex" {
        let mut cmd = claude(exe, CHEAP);
        cmd.args(["--setting-sources", "project", "--tools", TOOLS, "--allowedTools", TOOLS])
            .args(["--system-prompt", RULES])
            .current_dir(root);
        return cmd;
    }
    let mut cmd = Command::new(exe);
    cmd.args(["exec", "--json", "--skip-git-repo-check", "--ephemeral", "-s", "read-only"])
        .args(["-c", "model_reasoning_effort=\"low\"", "-C"])
        .arg(root)
        .arg("-")
        .current_dir(root);
    helper::clean_env(&mut cmd, "scout");
    cmd.env("WISPLY_SCOUT", "1");
    cmd
}

fn last_line(text: &str) -> String {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().chars().take(ERR_CHARS).collect()
}

/// A running helper that anybody may stop.
struct Body {
    runs: Runs,
    stopped: Once,
}

enum Runs {
    Here(Mutex<Child>),
    /// In the daemon, by its number there.
    Ready(PathBuf, u64),
}

impl Body {
    fn new(runs: Runs) -> Arc<Self> {
        Arc::new(Self { runs, stopped: Once::new() })
    }

    /// Ends it when it runs here. The number of one in the daemon, which has to be told.
    fn let_go(&self) -> Option<u64> {
        let mut there = None;
        self.stopped.call_once(|| match &self.runs {
            Runs::Here(child) => {
                let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
                if cfg!(unix) {
                    shell::kill_tree(child.id());
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            Runs::Ready(_, id) => there = Some(*id),
        });
        there
    }

    fn stop(&self) {
        if let (Some(id), Runs::Ready(home, _)) = (self.let_go(), &self.runs) {
            ready::give_back(home, &[id]);
        }
    }
}

struct Live {
    body: Arc<Body>,
    input: Option<mpsc::Sender<String>>,
    seen: Arc<Mutex<Seen>>,
    err: Arc<Mutex<String>>,
    /// Every finished reply of the helper.
    told: mpsc::Receiver<String>,
    /// One message from each reader once its pipe is closed.
    done: mpsc::Receiver<()>,
}

fn reader<R: Read + Send + 'static>(pipe: Option<R>, sent: mpsc::Sender<()>, work: impl FnOnce(R) + Send + 'static) {
    thread::spawn(move || {
        if let Some(pipe) = pipe {
            work(pipe);
        }
        let _ = sent.send(());
    });
}

/// Takes one event of the helper; the reply when it is one.
fn heard(seen: &Mutex<Seen>, event: &Value) -> Option<String> {
    let mut seen = seen.lock().ok()?;
    helper::read_event(&mut seen, event);
    (event["type"] == "result").then(|| seen.answer.clone())
}

/// Starts a helper that gets `first` at once.
fn launch(mut cmd: Command, first: String) -> Result<Live, String> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    crate::v2::hide(&mut cmd);
    let exe = cmd.get_program().to_string_lossy().into_owned();
    let mut child = cmd.spawn().map_err(|e| format!("could not start {exe} ({e})"))?;
    let input = child.stdin.take().map(|pipe| feed(pipe, first));
    let (seen, err) = (Arc::new(Mutex::new(Seen::default())), Arc::new(Mutex::new(String::new())));
    let (sent, done) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel::<String>();
    let to = Arc::clone(&seen);
    reader(child.stdout.take(), sent.clone(), move |out| {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(reply) = heard(&to, &event) {
                let _ = tell.send(reply);
            }
        }
    });
    let to = Arc::clone(&err);
    reader(child.stderr.take(), sent, move |pipe| {
        let mut text = String::new();
        let _ = pipe.take(ERR_BYTES).read_to_string(&mut text);
        if let Ok(mut e) = to.lock() {
            *e = text;
        }
    });
    Ok(Live { body: Body::new(Runs::Here(Mutex::new(child))), input, seen, err, told, done })
}

/// A helper that stood ready in the daemon.
fn from_daemon(home: &Path, id: u64) -> Live {
    let (seen, err) = (Arc::new(Mutex::new(Seen::default())), Arc::new(Mutex::new(String::new())));
    let (input, lines) = mpsc::channel::<String>();
    let (tell, told) = mpsc::channel::<String>();
    let (sent, done) = mpsc::channel::<()>();
    let (home_there, seen_there, err_there) = (home.to_path_buf(), Arc::clone(&seen), Arc::clone(&err));
    thread::spawn(move || {
        for line in lines {
            match ready::say(&home_there, id, &line) {
                Ok(event) => {
                    if let Some(reply) = heard(&seen_there, &event) {
                        let _ = tell.send(reply);
                    }
                }
                Err(why) => {
                    if let Ok(mut e) = err_there.lock() {
                        *e = why;
                    }
                    break;
                }
            }
        }
        let _ = sent.send(());
    });
    let body = Body::new(Runs::Ready(home.to_path_buf(), id));
    Live { body, input: Some(input), seen, err, told, done }
}

/// A helper without tools for this question.
fn start(quest: &Quest, way: Way) -> Result<Live, String> {
    let live = match ready::take(&quest.home, way.role()) {
        Some(id) => from_daemon(&quest.home, id),
        None => launch(talker(&quest.home, &quest.exe, CHEAP), String::new())?,
    };
    quest.joined(&live);
    Ok(live)
}

fn wait(child: &Mutex<Child>, deadline: Instant) -> &'static str {
    loop {
        let state = child.lock().unwrap_or_else(PoisonError::into_inner).try_wait();
        match state {
            Ok(Some(_)) => return "answered",
            Err(_) => return "error",
            Ok(None) if Instant::now() >= deadline => return "time",
            Ok(None) => thread::sleep(POLL),
        }
    }
}

/// What the helper wants to see before it answers; nothing when its reply is the answer.
fn asked(reply: &str) -> Option<Vec<&str>> {
    let (_, lines) = reply.split_once("LOOK:").filter(|_| !reply.contains("PLACES"))?;
    Some(lines.lines().filter(|l| !l.trim().is_empty()).take(LINES_MAX).collect())
}

/// A message to the helper as one line of its input.
fn message(text: &str) -> String {
    format!("{}\n", json!({"type": "user", "message": {"role": "user", "content": text}}))
}

/// The next reply of the helper, or why there is none.
fn reply(told: &mpsc::Receiver<String>, until: Instant) -> Result<String, &'static str> {
    told.recv_timeout(until.saturating_duration_since(Instant::now())).map_err(|e| match e {
        mpsc::RecvTimeoutError::Timeout => "time",
        mpsc::RecvTimeoutError::Disconnected => "ended",
    })
}

/// Shows the helper what it asks for, at most `looks` times, until its reply is the answer; says how many searches that
/// took.
fn talk(
    look: &mut impl FnMut(&[&str]) -> String,
    input: &mpsc::Sender<String>,
    told: &mpsc::Receiver<String>,
    until: Instant,
    looks: u32,
) -> Result<u32, &'static str> {
    let mut searches = 1;
    for round in 1..=looks + 1 {
        let reply = reply(told, until)?;
        let Some(lines) = asked(&reply) else { return Ok(searches) };
        searches += u32::try_from(lines.len()).unwrap_or(0);
        let now = if round >= looks { "\n\nAnswer now." } else { "" };
        let _ = input.send(message(&format!("{}{now}", look(&lines))));
    }
    Err("lost")
}

/// One question. What every helper needs for it is looked up once: the closest names, the files, and what the words of
/// the question hit.
pub(super) struct Quest {
    pub home: PathBuf,
    pub place: Place,
    pub exe: PathBuf,
    pub question: String,
    pub until: Instant,
    hints: Hints,
    near: OnceLock<Vec<String>>,
    search: OnceLock<Option<Search>>,
    hits: OnceLock<Found>,
    team: Mutex<Team>,
}

type Hints = Box<dyn Fn() -> Vec<String> + Send + Sync>;

/// Every helper that works or worked on a question.
#[derive(Default)]
struct Team {
    all: Vec<(Arc<Body>, Arc<Mutex<Seen>>)>,
    over: bool,
}

fn sum(mut all: Seen, one: &Seen) -> Seen {
    all.steps += one.steps;
    all.turns += one.turns;
    all.cost += one.cost;
    all.input += one.input;
    all.written += one.written;
    all.read += one.read;
    all.output += one.output;
    all
}

impl Quest {
    fn joined(&self, live: &Live) {
        let mut team = self.team.lock().unwrap_or_else(PoisonError::into_inner);
        team.all.push((Arc::clone(&live.body), Arc::clone(&live.seen)));
        if team.over {
            live.body.stop();
        }
    }

    /// The answer is there: stops who still works, and says what all of them took.
    pub fn end(&self) -> Seen {
        let mut team = self.team.lock().unwrap_or_else(PoisonError::into_inner);
        team.over = true;
        let ready: Vec<u64> = team.all.iter().filter_map(|(body, _)| body.let_go()).collect();
        ready::give_back(&self.home, &ready);
        let seen = |one: &Mutex<Seen>| one.lock().map(|seen| seen.clone()).unwrap_or_default();
        team.all.iter().fold(Seen::default(), |all, (_, one)| sum(all, &seen(one)))
    }

    fn near(&self) -> Vec<String> {
        self.near.get_or_init(&self.hints).clone()
    }

    /// The search as it is before it has shown anything.
    pub fn search(&self) -> Option<Search> {
        self.search.get_or_init(|| Search::new(&self.place.root, &self.place.within)).clone()
    }

    fn hits(&self) -> &Found {
        self.hits.get_or_init(|| self.search().map(|search| search.find(&self.question)).unwrap_or_default())
    }

    /// What the code map finds for other words.
    fn near_to(&self, words: &str) -> Vec<String> {
        flash::near(&self.home, &self.place.root, words, flash::until())
    }
}

/// The answer of a helper that talked.
pub(super) struct Talked {
    pub answer: String,
    pub search: Search,
    /// The question asks for several things.
    pub several: bool,
    /// It waits for more until the question ends.
    live: Live,
}

impl Talked {
    /// Lets the same helper mend its answer after a check doubted it; nothing when it has no better one. It keeps all it
    /// has seen, so this costs less than a helper that starts from nothing.
    pub fn again(&mut self, quest: &Quest, other: &str, doubt: &str) -> Option<String> {
        let input = self.live.input.take()?;
        let part = |head: &str, text: &str| if text.is_empty() { String::new() } else { format!("\n\n{head}\n{text}") };
        let (other, doubt) = (part("The other helper said:", other.trim()), part("The check says:", doubt));
        let _ = input.send(message(&format!("{AGAIN}{other}{doubt}")));
        let search = &mut self.search;
        let mut look = |lines: &[&str]| look(search, lines, &quest.place.within, |w| quest.near_to(w));
        let told = talk(&mut look, &input, &self.live.told, quest.until, LOOKS_AGAIN);
        let before = self.live.seen.lock().map_or(0, |seen| seen.steps);
        let answer = finish(&self.live, told).ok().flatten()?;
        if let Ok(mut seen) = self.live.seen.lock() {
            seen.steps += before;
        }
        Some(answer)
    }
}

/// Lets a helper without tools find the places. First it says the question in other words, while the search and the
/// code map look for its own. `Ok(None)` when it gave no answer that way and should search by itself.
pub(super) fn converse(quest: &Quest, end: &str) -> Result<Option<Talked>, String> {
    let place = &quest.place;
    // It may take a moment to start, and the files are listed meanwhile.
    let mut live = start(quest, Way::Words)?;
    let (Some(mut search), Some(input)) = (quest.search(), live.input.take()) else {
        live.body.stop();
        return Ok(None);
    };
    let (tell, early) = mpsc::channel();
    let first = thread::scope(|s| {
        s.spawn(|| quest.hits());
        let first = s.spawn(move || {
            let found = quest.near();
            let _ = tell.send(found.clone());
            found
        });
        let names = names_of(&early.recv_timeout(NAMES_WAIT).unwrap_or_default(), &place.within);
        let ask = in_other_words(&quest.question, &search.languages(), &search.intro(), &names, end);
        let _ = input.send(message(&Way::Words.opens(&ask)));
        first.join().unwrap_or_default()
    });
    let mut parts = false;
    let told = reply(&live.told, quest.until).and_then(|said| {
        let by = flash::until_after(&first);
        let mut near = vec![first];
        let written = thread::scope(|s| {
            let near_to = |words: String| s.spawn(move || flash::near(&quest.home, &place.root, &words, by));
            let asked: Vec<_> = other_words(&said).into_iter().map(near_to).collect();
            let written = search.find_written(line_of(&said, "CODE:").unwrap_or_default());
            near.extend(asked.into_iter().map(|found| found.join().unwrap_or_default()));
            written
        });
        let known = near.iter().flatten().any(|line| line.starts_with(&place.within));
        let hits = search.first(quest.hits(), known);
        let map = mapped(&mut search, near, &place.within, MAP_CODE.0);
        let written = search.written(&written);
        parts = several(&quest.question, &said);
        let mut all = opening(&quest.question, &search.names(), &hits, &written, &map);
        if parts {
            all = format!("{all}\n\n{}", share_of(end));
        }
        let _ = input.send(message(&all));
        talk(
            &mut |lines| look(&mut search, lines, &place.within, |w| quest.near_to(w)),
            &input,
            &live.told,
            quest.until,
            LOOKS,
        )
    });
    let answer = finish(&live, told)?;
    live.input = Some(input);
    Ok(answer.map(|answer| Talked { answer, search, several: parts, live }))
}

/// What the second look says about an answer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Fits,
    Doubt(String),
    /// It did not say, or not in time.
    Open,
}

impl Verdict {
    pub fn why(self) -> Option<String> {
        if let Self::Doubt(why) = self { Some(why) } else { None }
    }
}

/// A second look at an answer, by a helper of its own.
pub(super) struct Check {
    live: Live,
    asked: bool,
}

impl Check {
    /// Nothing when it does not start; the answers count without it then.
    pub fn start(quest: &Quest) -> Option<Self> {
        start(quest, Way::Check).ok().map(|live| Self { live, asked: false })
    }

    /// `several`: the question asks for more than one thing.
    pub fn ask(&mut self, question: &str, answer: &str, code: &str, several: bool, until: Instant) -> Verdict {
        let answer = answer.split("KEY LINES").next().unwrap_or(answer).trim_end_matches(['*', '#', ' ', '\n']);
        let parts = if several { format!("\n\n{CHECK_PARTS}") } else { String::new() };
        let text = format!("Question: {question}\n\nThe helper said:\n{answer}\n\nCode of its places:\n{code}{parts}");
        let text = if self.asked { text } else { Way::Check.opens(&text) };
        self.asked = true;
        let Some(input) = &self.live.input else { return Verdict::Open };
        let _ = input.send(message(&text));
        let Ok(said) = reply(&self.live.told, until.min(Instant::now() + CHECK_WAIT)) else {
            // A late verdict would be taken for the one of the next answer.
            self.live.input = None;
            return Verdict::Open;
        };
        verdict(&said)
    }
}

fn verdict(reply: &str) -> Verdict {
    let Some(line) = line_of(reply, "VERDICT:") else { return Verdict::Open };
    let line = line.trim_start_matches(['*', ' ']);
    if line.starts_with("FITS") {
        return Verdict::Fits;
    }
    let Some(why) = line.strip_prefix("DOUBT") else { return Verdict::Open };
    Verdict::Doubt(why.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '`').trim().to_string())
}

/// The answer of a helper that talked; nothing when it lost itself in searches. It ends with the question.
fn finish(live: &Live, told: Result<u32, &'static str>) -> Result<Option<String>, String> {
    let mut seen = live.seen.lock().unwrap_or_else(PoisonError::into_inner);
    match told {
        Err("time") => Err("the claude helper ran out of time".into()),
        Err("ended") => {
            drop(seen);
            let _ = live.done.recv_timeout(DRAIN);
            let said = live.err.lock().map(|e| last_line(&e)).unwrap_or_default();
            Err(format!("the claude helper ended without an answer: {said}"))
        }
        Err(_) => Ok(None),
        Ok(_) if !seen.error.is_empty() => Err(format!("the claude helper failed: {}", last_line(&seen.answer))),
        Ok(searches) => {
            seen.steps = searches;
            Ok(Some(seen.answer.clone()))
        }
    }
}

/// Asks the helper about the code in `place` and waits at most `limit`; an error says why there is no answer.
pub fn run(
    home: &Path,
    place: &Place,
    with: &str,
    question: &str,
    hints: impl Fn() -> Vec<String> + Send + Sync + 'static,
    limit: Duration,
) -> Result<Got, String> {
    let (by, exe) = helper::app(with)?;
    let (started, question) = (Instant::now(), question.trim());
    let ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let quest = Arc::new(Quest {
        home: home.to_path_buf(),
        place: place.clone(),
        exe,
        question: question.to_string(),
        until: started + limit,
        hints: Box::new(hints),
        near: OnceLock::new(),
        search: OnceLock::new(),
        hits: OnceLock::new(),
        team: Mutex::default(),
    });
    if by == "claude" {
        let found = pair::run(&quest);
        let seen = quest.end();
        if let Some(Pair { said, search, how }) = found? {
            return Ok(Got { by, model: CHEAP, how, said, seen, ms: ms(), search: Some(search) });
        }
    }
    let only = if place.within.is_empty() { String::new() } else { format!("\nSearch only in {}", place.within) };
    let cmd = searcher(by, &quest.exe, &place.root);
    let seen = by_itself(by, cmd, &format!("{question}{only}"), || quest.near(), quest.until)?;
    let search = Search::new(&place.root, &place.within);
    let said = check::verify(&seen.answer, &place.root, search.as_ref());
    let model = if by == "codex" { "codex" } else { CHEAP };
    Ok(Got { by, model, how: "alone", said, seen, ms: ms(), search })
}

/// The helper with tools of its own. It starts up while `hints` asks the code map.
fn by_itself(
    by: &str,
    cmd: Command,
    question: &str,
    hints: impl FnOnce() -> Vec<String>,
    until: Instant,
) -> Result<Seen, String> {
    let rules = if by == "codex" { format!("{RULES}\n\n") } else { String::new() };
    let mut live = launch(cmd, format!("{rules}Question: {question}"))?;
    if let Some(input) = live.input.take() {
        let _ = input.send(hint_text(&hints()));
    }
    let Runs::Here(child) = &live.body.runs else { return Err(format!("the {by} helper runs elsewhere")) };
    let end = wait(child, until);
    let code = {
        let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
        if end != "answered" {
            shell::kill_tree(child.id());
        }
        child.wait().ok().and_then(|s| s.code()).unwrap_or(1)
    };
    for _ in 0..2 {
        let _ = live.done.recv_timeout(DRAIN);
    }
    let seen = live.seen.lock().map(|s| s.clone()).unwrap_or_default();
    match end {
        "time" => Err(format!("the {by} helper ran out of time")),
        "error" => Err(format!("could not wait for the {by} helper")),
        _ if seen.answer.trim().is_empty() => {
            let said = live.err.lock().map(|e| last_line(&e)).unwrap_or_default();
            let why = if seen.error.is_empty() { said } else { seen.error.clone() };
            Err(format!("the {by} helper ended without an answer (exit {code}): {why}"))
        }
        _ => Ok(seen),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verdict_doubts_or_not() {
        let said = |line: &str| verdict(&format!("ASKED: how it stays open\nVERDICT: {line}"));
        assert_eq!(said("DOUBT, it says when it closes"), Verdict::Doubt("it says when it closes".into()));
        assert_eq!(said("**DOUBT** - `keep` is not shown"), Verdict::Doubt("`keep` is not shown".into()));
        assert_eq!(said("**FITS**, no doubt"), Verdict::Fits);
        assert_eq!(verdict("It fits."), Verdict::Open, "without a verdict the two answers count");
    }

    #[test]
    fn a_question_with_several_things_is_known_by_its_words_and_the_helper() {
        let ask = "where does the window show token usage and intelligence";
        assert!(several(ask, "DOC: x\nNAMES: a b\nCODE: c\nPARTS: 2"));
        assert!(several(ask, "**PARTS:** 3 functions"));
        assert!(!several(ask, "DOC: x\nPARTS: 1") && !several(ask, "DOC: x\nNAMES: two"), "one thing, or nothing said");
        assert!(!several("where is the limit of a retry", "PARTS: 2"), "nothing in it joins two things");
    }

    #[test]
    fn the_first_message_brings_the_rules() {
        let words = Way::Words.opens("Question: q");
        assert!(
            words.starts_with("You are a code scout") && words.ends_with("MISSING: none.\n\nQuestion: q"),
            "{words}"
        );
        assert!(words.contains("reply with LOOK: and 4 to 12 lines") && words.contains("say it in other words"));
        assert!(Way::Check.opens("q").ends_with("at most 10 words why\n\nq"));
    }

    #[test]
    fn the_code_map_stands_in_the_first_message() {
        let full = opening("q", "src/ 1", "none", "a.rs:1-2  fn a", "the map");
        let told = "First hits:\nnone\n\nFunctions with the words you expect:\na.rs:1-2  fn a\n\nCode map:\nthe map";
        assert!(full.ends_with(told), "{full}");
        assert_eq!(opening("q", "src/ 1", "none", "", ""), "Question: q\n\nFiles:\nsrc/ 1\n\nFirst hits:\nnone");
        assert_eq!(opening("q", "", "none", "", ""), "Question: q\n\nFirst hits:\nnone");
    }

    #[test]
    fn the_question_in_other_words_asks_the_map_too() {
        let said = "**DOC:** Drops answers nobody asked for, after days.\n- NAMES: `drop_old`, sweepCache expire\nCODE: \
                    retain( KEEP_DAYS";
        assert_eq!(other_words(said), ["Drops answers nobody asked for after days", "drop old sweepCache expire"]);
        assert_eq!(line_of(said, "CODE:"), Some(" retain( KEEP_DAYS"));
        assert!(other_words("LOOK:\nsweep\nThe DOC: is missing\nNAMES:").is_empty());
        let found = ["src/view.rs:12 load, 40 Store.save", "web/app.js:3 cut"].map(String::from);
        assert_eq!(names_of(&found, "src/"), "src/view.rs: load, Store.save");
        let full = in_other_words("q", "rust, go", "Keeps apps open.", &names_of(&found, ""), "last");
        let told = "Question: q\nLanguages: rust, go\nThe project: Keeps apps open.\n\nNames a first search found, maybe \
                    not the right ones:\nsrc/view.rs: load, Store.save\nweb/app.js: cut\n\nThe code";
        assert!(full.starts_with(told), "{full}");
        assert!(full.ends_with("are only about the last of them.") && share_of("last").contains("about the last one"));
        assert!(in_other_words("q", "", "", "", "first").starts_with("Question: q\n\nThe code"));
    }

    #[test]
    fn only_what_the_map_finds_below_the_folder_is_told() {
        let root = std::env::temp_dir().join(format!("wisply-ask-map-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/view.rs"), "pub fn cut_view() -> usize {\n    let most = 40;\n    most\n}\n")
            .unwrap();
        let found = ["src/view.rs:1 cut_view", "web/app.js:3 cut"].map(String::from).to_vec();
        let mut search = Search::new(&root, "").unwrap();
        assert_eq!(mapped(&mut search, vec![found.clone()], "docs/", 2), "");
        let all = look(&mut search, &["ask: how long a view may be", "ask: again"], "src/", |_| found.clone());
        assert!(all.contains("let most = 40;") && all.contains("src/view.rs\n  1 cut_view"), "{all}");
        assert!(!all.contains("web/app.js"), "{all}");
        assert_eq!(all.matches("let most = 40;").count(), 1, "code comes once: {all}");
        assert_eq!(look(&mut search, &["ask: nothing"], "docs/", |_| Vec::new()), "No hits.");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_reply_that_asks_for_code_is_told_from_an_answer() {
        assert_eq!(asked("LOOK:\nfn check\n\nsrc/a.rs:1-9\n"), Some(vec!["fn check", "src/a.rs:1-9"]));
        assert_eq!(asked("I need more.\nLOOK: fn check"), Some(vec![" fn check"]));
        assert_eq!(asked("ANSWER: x\nPLACES:\na.rs:1\nMISSING: LOOK: is unknown"), None);
        assert_eq!(asked("ANSWER: there is none"), None);
    }

    #[test]
    fn the_talk_shows_code_until_the_answer_and_not_for_ever() {
        let until = Instant::now() + Duration::from_secs(5);
        let (tell, told) = mpsc::channel();
        let (input, sent) = mpsc::channel();
        let looks = std::cell::RefCell::new(Vec::new());
        let mut look = |lines: &[&str]| {
            looks.borrow_mut().push(lines.len());
            "== a.rs:1-2".to_string()
        };
        for reply in ["LOOK:\na\nb", "LOOK:\nc", "ANSWER: x\nPLACES:\na.rs:1"] {
            tell.send(reply.to_string()).unwrap();
        }
        assert_eq!(talk(&mut look, &input, &told, until, LOOKS), Ok(4));
        assert!(sent.try_iter().all(|m| m.ends_with("}\n") && !m.contains("Answer now.")));
        for _ in 0..9 {
            tell.send("LOOK:\na".into()).unwrap();
        }
        assert_eq!(talk(&mut look, &input, &told, until, LOOKS), Err("lost"));
        let last: Vec<bool> = sent.try_iter().map(|m| m.contains("Answer now.")).collect();
        assert_eq!(last, [false, false, true, true]);
        assert_eq!(*looks.borrow(), [2, 1, 1, 1, 1, 1]);
        drop(tell);
        while told.try_recv().is_ok() {}
        assert_eq!(talk(&mut look, &input, &told, until, LOOKS), Err("ended"));
    }
}
