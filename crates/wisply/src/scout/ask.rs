//! One run of the cheap helper. On Haiku it has no tools: Wisply searches the code (`search`) and sends the
//! functions that hit, the helper names what else it wants to see and then the places. Codex, and Haiku where
//! there is nothing to search or the talk ends without an answer, search by themselves, read-only.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::check::{self, Said};
use super::flash;
use super::pair::{self, Pair};
use super::place::Place;
use super::search::{Found, LINES_MAX, Search, by_name};
use crate::codemode::shell;
use crate::job::helper::{self, Seen};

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

/// The rules for a helper that talks with `search`: this, how it starts, and the rest; the answer shape is what
/// `check::verify` reads.
const SCOUT: &str = "You are a code scout: another AI asked a question about a code base, you name the exact \
places that answer it. You have no tools. A search engine works for you and shows code as \"== path:start-end\" \
with numbered lines.";
const WORDS_FIRST: &str = "First you get the question and say it in other words, so the search finds more. The next \
message has the question, the files, the first hits of a plain word search, the functions that hold the words you \
expect in the code, and what a code map finds closest in meaning: the code of its best places and the names of more. \
All of it can be wrong or incomplete; a name or a file that fits the question is worth a look.";
const ANSWERS_FIRST: &str = "You get the question, the names of what a plain word search and a code map find for it, \
and the answers of two helpers that saw the code of this and more, with the code of their places. They differ, one of them guessed, or a \
check doubts them: either can be right, and both can be wrong or have read the question in another way than it is \
meant. Decide by the code, not by them; a name or a file that fits the question better than their places is worth a \
look.";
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
const TALK: &str =
    "When the code that decides the answer is in front of you, answer. Otherwise reply with LOOK: and 4 to 12 lines, \
nothing else, each line one of
- a short case-insensitive regex for text the code itself would contain: function names, constants, error texts, \
config keys the way a programmer of this project would write them, several variants, the most telling first, no \
everyday words
- path:start-end to see these lines
- file: path to see what a file or folder holds
- ask: what the code does, in other words than the question (the code map finds it by meaning)
Ask for everything you may need at once; at most 3 times.

Answer in exactly this format:
ANSWER: <1-2 sentences that answer the question with the real values>
PLACES:
<path>:<start>-<end>  <what is there, max 10 words>
(1 to 5 places, whole range for a function. When the question asks when, how often, from what limit or on what \
condition something happens, the first place is the one that decides, before the function that does the work)
KEY LINES:
<path>:<line>
(the 1 to 6 lines that prove the answer, numbers only)
MISSING: none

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
    pub model: String,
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
fn in_other_words(question: &str, languages: &str, intro: &str, names: &str) -> String {
    let part = |head: &str, text: &str| if text.is_empty() { String::new() } else { format!("{head}{text}") };
    let languages = part("\nLanguages: ", languages);
    let intro = part("\nThe project: ", intro);
    let names = part("\n\nNames a first search found, maybe not the right ones:\n", names);
    format!(
        "Question: {question}{languages}{intro}{names}\n\nThe code comes with the next message. For the search, reply with these \
         three lines in English and nothing else:\nDOC: <the comment a programmer would write above the function that \
         does it, plain words, max 12 words>\nNAMES: <6 names a programmer could have given this function, short ones \
         too, snake_case, separated by spaces>\nCODE: <6 words, calls or literals that must stand in the code of that \
         function, as written there, separated by spaces>"
    )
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

/// How the helper works: it talks with `search`, or it has tools to search with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Talks with Wisply's search and has no tools; the model it runs on.
    Talk(&'static str),
    /// The same, but it starts with two answers instead of the question in other words.
    Judge(&'static str),
    /// Says whether an answer fits its question, in one reply.
    Check(&'static str),
    Tools,
    Codex,
}

impl Way {
    fn by(self) -> &'static str {
        if self == Self::Codex { "codex" } else { "claude" }
    }

    /// The model and its rules, for one that has no tools.
    fn talks(self) -> Option<(&'static str, String)> {
        match self {
            Self::Talk(model) => Some((model, format!("{SCOUT}\n\n{WORDS_FIRST}\n{TALK}"))),
            Self::Judge(model) => Some((model, format!("{SCOUT}\n\n{ANSWERS_FIRST}\n{TALK}"))),
            Self::Check(model) => Some((model, CHECK.to_string())),
            Self::Tools | Self::Codex => None,
        }
    }
}

fn command(way: Way, exe: &Path, root: &Path) -> Command {
    let mut cmd = Command::new(exe);
    if way == Way::Codex {
        cmd.args(["exec", "--json", "--skip-git-repo-check", "--ephemeral", "-s", "read-only"])
            .args(["-c", "model_reasoning_effort=\"low\"", "-C"])
            .arg(root)
            .arg("-");
        return cmd;
    }
    let talks = way.talks();
    let model = talks.as_ref().map_or("haiku", |(model, _)| *model);
    cmd.args(["-p", "--model", model, "--effort", "low", "--output-format", "stream-json", "--verbose"])
        .args(["--strict-mcp-config", "--no-session-persistence", "--permission-mode", "dontAsk"])
        .args(["--max-budget-usd", BUDGET_USD]);
    if let Some((_, rules)) = talks {
        cmd.args(["--input-format", "stream-json", "--setting-sources", "", "--tools", "", "--system-prompt"]);
        cmd.arg(rules);
        cmd.env("MAX_THINKING_TOKENS", "0").env_remove("CLAUDE_CODE_EFFORT_LEVEL");
    } else {
        cmd.args(["--setting-sources", "project", "--tools", TOOLS, "--allowedTools", TOOLS])
            .args(["--system-prompt", RULES]);
    }
    cmd
}

fn last_line(text: &str) -> String {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().chars().take(ERR_CHARS).collect()
}

struct Live {
    child: Child,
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

/// Starts the helper; one that talks runs outside of the project, so it loads nothing but its rules.
fn start(home: &Path, root: &Path, way: Way, exe: &Path, first: String) -> Result<Live, String> {
    let mut cmd = command(way, exe, root);
    helper::clean_env(home, &mut cmd, "scout");
    cmd.env("WISPLY_SCOUT", "1");
    let own = home.join("scout");
    let talks = way.talks().is_some() && std::fs::create_dir_all(&own).is_ok();
    cmd.current_dir(if talks { &own } else { root })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    crate::v2::hide(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("could not start {} ({e})", exe.display()))?;
    let input = child.stdin.take().map(|pipe| feed(pipe, first));
    let (seen, err) = (Arc::new(Mutex::new(Seen::default())), Arc::new(Mutex::new(String::new())));
    let (sent, done) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel::<String>();
    let to = Arc::clone(&seen);
    reader(child.stdout.take(), sent.clone(), move |out| {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let (Ok(event), Ok(mut seen)) = (serde_json::from_str::<Value>(&line), to.lock()) {
                helper::read_event(&mut seen, &event);
                if event["type"] == "result" {
                    let _ = tell.send(seen.answer.clone());
                }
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
    Ok(Live { child, input, seen, err, told, done })
}

fn wait(child: &mut Child, deadline: Instant) -> &'static str {
    loop {
        match child.try_wait() {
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

/// Shows the helper what it asks for until its reply is the answer; says how many searches that took.
fn talk(
    look: &mut impl FnMut(&[&str]) -> String,
    input: &mpsc::Sender<String>,
    told: &mpsc::Receiver<String>,
    until: Instant,
) -> Result<u32, &'static str> {
    let mut searches = 1;
    for round in 1..=LOOKS + 1 {
        let reply = reply(told, until)?;
        let Some(lines) = asked(&reply) else { return Ok(searches) };
        searches += u32::try_from(lines.len()).unwrap_or(0);
        let now = if round >= LOOKS { "\n\nAnswer now." } else { "" };
        let _ = input.send(message(&format!("{}{now}", look(&lines))));
    }
    Err("lost")
}

/// One question. What every helper needs for it is looked up once: the closest names, the files, and what the words of
/// the question hit.
pub(super) struct Quest<'a> {
    pub home: &'a Path,
    pub place: &'a Place,
    pub exe: &'a Path,
    pub question: &'a str,
    pub until: Instant,
    hints: &'a (dyn Fn() -> Vec<String> + Sync),
    near: OnceLock<Vec<String>>,
    search: OnceLock<Option<Search>>,
    hits: OnceLock<Found>,
}

impl Quest<'_> {
    fn near(&self) -> Vec<String> {
        self.near.get_or_init(self.hints).clone()
    }

    /// The search as it is before it has shown anything.
    pub fn search(&self) -> Option<Search> {
        self.search.get_or_init(|| Search::new(&self.place.root, &self.place.within)).clone()
    }

    fn hits(&self) -> &Found {
        self.hits.get_or_init(|| self.search().map(|search| search.find(self.question)).unwrap_or_default())
    }

    /// What the code map finds for other words.
    fn near_to(&self, words: &str) -> Vec<String> {
        flash::near(self.home, &self.place.root, words, flash::until())
    }
}

/// The answer of a helper that talked.
pub(super) struct Talked {
    pub seen: Seen,
    pub search: Search,
    /// The question and all Wisply found before the helper asked for anything, by name.
    pub brief: String,
}

/// The helper without tools; it says the question in other words while the search and the code map look. `Ok(None)`
/// when it gave no answer that way and should search by itself.
pub(super) fn converse(quest: &Quest, model: &'static str) -> Result<Option<Talked>, String> {
    let place = quest.place;
    // It takes a moment to start, and the files are listed meanwhile.
    let mut live = start(quest.home, &place.root, Way::Talk(model), quest.exe, String::new())?;
    let (Some(mut search), Some(input)) = (quest.search(), live.input.take()) else {
        stop(&mut live.child);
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
        // The helper is still starting, so this wait costs nothing.
        let names = names_of(&early.recv_timeout(NAMES_WAIT).unwrap_or_default(), &place.within);
        let _ = input.send(message(&in_other_words(quest.question, &search.languages(), &search.intro(), &names)));
        first.join().unwrap_or_default()
    });
    let mut brief = String::new();
    let told = reply(&live.told, quest.until).and_then(|said| {
        let by = flash::until_after(&first);
        let mut near = vec![first];
        let written = thread::scope(|s| {
            let near_to = |words: String| s.spawn(move || flash::near(quest.home, &place.root, &words, by));
            let asked: Vec<_> = other_words(&said).into_iter().map(near_to).collect();
            let written = search.find_written(line_of(&said, "CODE:").unwrap_or_default());
            near.extend(asked.into_iter().map(|found| found.join().unwrap_or_default()));
            written
        });
        let known = near.iter().flatten().any(|line| line.starts_with(&place.within));
        let hits = search.first(quest.hits(), known);
        let map = mapped(&mut search, near, &place.within, MAP_CODE.0);
        let written = search.written(&written);
        let _ = input.send(message(&opening(quest.question, &search.names(), &hits, &written, &map)));
        brief = opening(quest.question, "", &by_name(&hits), &written, &by_name(&map));
        talk(
            &mut |lines| look(&mut search, lines, &place.within, |w| quest.near_to(w)),
            &input,
            &live.told,
            quest.until,
        )
    });
    Ok(finish(live, told)?.map(|seen| Talked { seen, search, brief }))
}

/// The stronger helper. `told` is all it needs to know, `search` has shown what stands there, so it can answer at once
/// or ask for more.
pub(super) fn judge(
    quest: &Quest,
    model: &'static str,
    told: &str,
    mut search: Search,
) -> Result<Option<(Seen, Search)>, String> {
    let place = quest.place;
    let mut live = start(quest.home, &place.root, Way::Judge(model), quest.exe, message(told))?;
    let Some(input) = live.input.take() else {
        stop(&mut live.child);
        return Ok(None);
    };
    let mut look = |lines: &[&str]| look(&mut search, lines, &place.within, |w| quest.near_to(w));
    let said = talk(&mut look, &input, &live.told, quest.until);
    Ok(finish(live, said)?.map(|seen| (seen, search)))
}

/// A second look at the first answer, by a helper that starts while the others still work.
pub(super) struct Check(Live);

impl Check {
    /// Nothing when it does not start; the answer counts without it then.
    pub fn start(quest: &Quest, model: &'static str) -> Option<Self> {
        start(quest.home, &quest.place.root, Way::Check(model), quest.exe, String::new()).ok().map(Self)
    }

    pub fn ask(&self, question: &str, answer: &str, code: &str) {
        let answer = answer.split("KEY LINES").next().unwrap_or(answer).trim_end_matches(['*', '#', ' ', '\n']);
        let text = format!("Question: {question}\n\nThe helper said:\n{answer}\n\nCode of its places:\n{code}");
        if let Some(input) = &self.0.input {
            let _ = input.send(message(&text));
        }
    }

    /// Why the answer may be wrong, when it says so, and what the look cost.
    pub fn doubt(self, until: Instant) -> (Option<String>, Seen) {
        let until = until.min(Instant::now() + CHECK_WAIT);
        let said = reply(&self.0.told, until);
        let seen = finish(self.0, said.map(|_| 0)).ok().flatten().unwrap_or_default();
        (doubt(&seen.answer), seen)
    }

    /// Ends it when nobody needs its word any more; what it cost until then.
    pub fn drop_it(self) -> Seen {
        finish(self.0, Ok(0)).ok().flatten().unwrap_or_default()
    }
}

/// The reason in a verdict that doubts.
fn doubt(reply: &str) -> Option<String> {
    let verdict = line_of(reply, "VERDICT:")?.trim_start_matches(['*', ' ']);
    let why = verdict.strip_prefix("DOUBT")?;
    Some(why.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '`').trim().to_string())
}

/// Ends a helper that talked and gives its answer; nothing when it lost itself in searches.
fn finish(mut live: Live, told: Result<u32, &'static str>) -> Result<Option<Seen>, String> {
    // It waits for the next message now, so it is stopped before it starts to tidy up.
    stop(&mut live.child);
    let mut seen = live.seen.lock().map(|s| s.clone()).unwrap_or_default();
    match told {
        Err("time") => Err("the claude helper ran out of time".into()),
        Err("ended") => {
            let _ = live.done.recv_timeout(DRAIN);
            let said = live.err.lock().map(|e| last_line(&e)).unwrap_or_default();
            Err(format!("the claude helper ended without an answer: {said}"))
        }
        Err(_) => Ok(None),
        Ok(_) if !seen.error.is_empty() => Err(format!("the claude helper failed: {}", last_line(&seen.answer))),
        Ok(searches) => {
            seen.steps = searches;
            Ok(Some(seen))
        }
    }
}

fn stop(child: &mut Child) {
    if cfg!(unix) {
        shell::kill_tree(child.id());
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Asks the helper about the code in `place` and waits at most `limit`; an error says why there is no answer.
pub fn run(
    home: &Path,
    place: &Place,
    with: &str,
    question: &str,
    hints: impl Fn() -> Vec<String> + Sync,
    limit: Duration,
) -> Result<Got, String> {
    let (by, exe) = helper::app(with)?;
    let (started, question) = (Instant::now(), question.trim());
    let ms = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let quest = Quest {
        home,
        place,
        exe: &exe,
        question,
        until: started + limit,
        hints: &hints,
        near: OnceLock::new(),
        search: OnceLock::new(),
        hits: OnceLock::new(),
    };
    if by == "claude"
        && let Some(Pair { said, seen, search, model }) = pair::run(&quest)?
    {
        return Ok(Got { by, model, said, seen, ms: ms(), search: Some(search) });
    }
    let way = if by == "codex" { Way::Codex } else { Way::Tools };
    let only = if place.within.is_empty() { String::new() } else { format!("\nSearch only in {}", place.within) };
    let seen = by_itself(home, &place.root, way, &exe, &format!("{question}{only}"), || quest.near(), quest.until)?;
    let search = Search::new(&place.root, &place.within);
    let said = check::verify(&seen.answer, &place.root, search.as_ref());
    let model = if by == "codex" { "codex" } else { "haiku" };
    Ok(Got { by, model: model.into(), said, seen, ms: ms(), search })
}

/// The helper with tools of its own. It starts up while `hints` asks the code map.
fn by_itself(
    home: &Path,
    root: &Path,
    way: Way,
    exe: &Path,
    question: &str,
    hints: impl FnOnce() -> Vec<String>,
    until: Instant,
) -> Result<Seen, String> {
    let by = way.by();
    let rules = if way == Way::Codex { format!("{RULES}\n\n") } else { String::new() };
    let mut live = start(home, root, way, exe, format!("{rules}Question: {question}"))?;
    if let Some(input) = live.input.take() {
        let _ = input.send(hint_text(&hints()));
    }
    let end = wait(&mut live.child, until);
    if end != "answered" {
        shell::kill_tree(live.child.id());
    }
    let code = live.child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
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
        let said = |verdict: &str| doubt(&format!("ASKED: how it stays open\nVERDICT: {verdict}"));
        assert_eq!(said("DOUBT, it says when it closes").as_deref(), Some("it says when it closes"));
        assert_eq!(said("**DOUBT** - `keep` is not shown").as_deref(), Some("`keep` is not shown"));
        assert_eq!(said("FITS, no doubt"), None);
        assert_eq!(doubt("It fits."), None, "without a verdict the two answers count");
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
        let full = in_other_words("q", "rust, go", "Keeps apps open.", &names_of(&found, ""));
        let told = "Question: q\nLanguages: rust, go\nThe project: Keeps apps open.\n\nNames a first search found, maybe \
                    not the right ones:\nsrc/view.rs: load, Store.save\nweb/app.js: cut\n\nThe code";
        assert!(full.starts_with(told), "{full}");
        assert!(in_other_words("q", "", "", "").starts_with("Question: q\n\nThe code"));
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
        assert_eq!(talk(&mut look, &input, &told, until), Ok(4));
        assert!(sent.try_iter().all(|m| m.ends_with("}\n") && !m.contains("Answer now.")));
        for _ in 0..9 {
            tell.send("LOOK:\na".into()).unwrap();
        }
        assert_eq!(talk(&mut look, &input, &told, until), Err("lost"));
        let last: Vec<bool> = sent.try_iter().map(|m| m.contains("Answer now.")).collect();
        assert_eq!(last, [false, false, true, true]);
        assert_eq!(*looks.borrow(), [2, 1, 1, 1, 1, 1]);
        drop(tell);
        while told.try_recv().is_ok() {}
        assert_eq!(talk(&mut look, &input, &told, until), Err("ended"));
    }
}
