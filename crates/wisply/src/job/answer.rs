//! What the helper is told and how its answer is read: the rules, the job text, the answer lines, the
//! `--done` items, which checks are heavy and what a job saved.

use super::store::Job;
use crate::daemon::agents::price;

/// The main session's context when its transcript cannot be read.
pub const CONTEXT_GUESS: u64 = 105_000;
/// Tokens a hand-off costs the main session anyway: the call, the report and the reading.
const HANDOFF: u64 = 4_000;
const KEYS: [(&str, Key); 7] = [
    ("result", Key::Result),
    ("proof", Key::Proof),
    ("files", Key::Files),
    ("repeat", Key::Repeat),
    ("needs-go", Key::NeedsGo),
    ("needs go", Key::NeedsGo),
    ("done", Key::Done),
];
const NONE: [&str; 9] = ["", "none", "no", "nothing", "-", "n/a", "keine", "nein", "nichts"];
/// None-words that still mean none when a remark follows after punctuation: "none (read-only job)".
const NONE_LEAD: [&str; 5] = ["none", "nothing", "n/a", "keine", "nichts"];
/// Words a check command may start with that are no program on PATH: shell builtins and the tools of
/// the shell that runs the check.
const SHELL_WORDS: [&str; 32] = [
    "test", "true", "false", "cd", "echo", "exit", "if", "for", "while", "until", "case", "set", "export", "source",
    "grep", "diff", "cmp", "ls", "cat", "find", "head", "tail", "wc", "make", "sh", "bash", "command", "type",
    "printf", "eval", "exec", "time",
];
const YES: [&str; 7] = ["yes", "ja", "true", "ok", "done", "y", "erledigt"];
const HEAVY: [(&str, &[&str]); 12] = [
    ("cargo", &["build", "test", "clippy", "check", "nextest", "bench", "b", "t"]),
    ("npm", &["build", "test", "t", "ci"]),
    ("pnpm", &["build", "test", "t"]),
    ("yarn", &["build", "test"]),
    ("go", &["build", "test"]),
    ("dotnet", &["build", "test"]),
    ("docker", &["build"]),
    ("mvn", &[]),
    ("mvnw", &[]),
    ("gradle", &[]),
    ("gradlew", &[]),
    ("pytest", &[]),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Result,
    Proof,
    Files,
    Repeat,
    NeedsGo,
    Done,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Answer {
    pub result: String,
    pub proof: String,
    pub files: String,
    pub repeat: String,
    pub needs_go: String,
    pub done: String,
}

pub fn none(text: &str) -> bool {
    let low = text.trim().trim_end_matches('.').to_lowercase();
    NONE.contains(&low.as_str())
        || NONE_LEAD.iter().any(|word| {
            low.strip_prefix(word)
                .and_then(|rest| rest.trim_start().chars().next())
                .is_some_and(|c| ".,;:(-\u{2013}\u{2014}".contains(c))
        })
}

/// A `--check` that reads like a sentence ("the tests run green and print the count") and not like a
/// command: 4+ words, a first word that is no program (`known`) or shell word, and nothing a command line
/// has (flags, paths, pipes, quotes, variables).
pub fn prose(check: &str, known: impl Fn(&str) -> bool) -> bool {
    let text = check.trim().trim_end_matches('.');
    let words: Vec<&str> = text.split_whitespace().collect();
    let Some(first) = words.first() else { return false };
    words.len() >= 4
        && first.chars().all(char::is_alphabetic)
        && !text.contains([
            '|', '&', ';', '<', '>', '$', '=', '"', '\'', '`', '/', '\\', '.', '*', '(', ')', '[', ']', '{', '}', '~',
            '%',
        ])
        && !words.iter().any(|w| w.starts_with('-'))
        && !SHELL_WORDS.contains(&first.to_lowercase().as_str())
        && !known(first)
}

/// Items of a list answer that come back; the rest is only counted.
pub const LIST_MAX: usize = 12;

/// The rules for the helper, on one line so no shell or batch file has to carry line breaks.
pub fn rules(job: &Job) -> String {
    let edit = if job.edit.is_empty() {
        "Do not change any file.".to_string()
    } else {
        format!("You may change files only inside: {}.", job.edit.join(", "))
    };
    let done = if job.done.is_empty() {
        ""
    } else {
        " DONE: item=yes (a few words of proof) | item=no (why), one entry per item; the facts belong in RESULT."
    };
    // No double quotes in here: the text travels as one argument, also through batch files.
    format!(
        "You are a helper that does one routine job for Wisply and reports back. Use at most {steps} tool calls, then \
         answer. Work in {dir}. {edit} Never push, merge, commit, publish, deploy, delete, pay, send messages or change \
         settings: when the job needs one of these, stop and name it in NEEDS-GO. Ask no questions; decide sensibly. \
         Do only this job: skip memory, recall and note-taking steps it does not ask for. Before you answer that \
         nothing was found or nothing failed, also check the next likely place (earlier runs or attempts, the full \
         log) and say in PROOF what you checked. Keep tool output short (use quiet flags, head, tail) and pipe \
         it instead of saving it to files. Wisply runs the pass check itself afterwards. The caller sees only your answer lines, never your tool output, so put \
         every fact the job asks for into them and never point to output above. End your answer with these lines: \
         RESULT: the answer itself with the facts the job asked for, or what you did; a list goes below it, one item \
         per line starting with a dash, at most {LIST_MAX} items. PROOF: the output or fact that shows it. FILES: \
         changed files or none. REPEAT: one plain shell line that would redo the whole job next time, or none. \
         NEEDS-GO: a step of this job you left undone because it needs the user's go, or none; advice for later \
         belongs in RESULT.{done}",
        steps = job.steps,
        dir = job.dir,
    )
}

/// The job itself, sent on stdin; `retry` says why a first try did not pass.
pub fn task(job: &Job, retry: Option<&str>) -> String {
    let mut text = format!("Job: {}\nFolder: {}\n", job.task, job.dir);
    if let Some(check) = &job.check {
        text.push_str(&format!("Pass check Wisply runs afterwards: {check}\n"));
    }
    if !job.done.is_empty() {
        text.push_str(&format!("Done when all of these are true: {}\n", job.done.join(" | ")));
    }
    if let Some(why) = retry {
        text.push_str(&format!(
            "A first try did not pass: {why}. Continue from the current state; do not start over.\n"
        ));
    }
    text
}

fn key_of(line: &str) -> Option<(Key, &str)> {
    let (head, rest) = line.split_once(':')?;
    let head = head.trim().to_lowercase();
    KEYS.iter().find(|(name, _)| head == *name).map(|(_, key)| (*key, rest.trim()))
}

pub fn parse(text: &str) -> Answer {
    let mut out = Answer::default();
    let mut last: Option<Key> = None;
    for raw in text.lines() {
        let clean = raw.replace("**", "").replace('`', "");
        let line = clean.trim().trim_start_matches("- ").trim_start_matches("* ").trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = match key_of(line) {
            Some((key, value)) => (key, value.to_string()),
            None => match last {
                Some(key) => (key, line.to_string()),
                None => continue,
            },
        };
        let slot = match key {
            Key::Result => &mut out.result,
            Key::Proof => &mut out.proof,
            Key::Files => &mut out.files,
            Key::Repeat => &mut out.repeat,
            Key::NeedsGo => &mut out.needs_go,
            Key::Done => &mut out.done,
        };
        if last == Some(key) && !slot.is_empty() && key_of(line).is_none() {
            // "NEEDS-GO: none" followed by a remark stays none; the remark belongs to no key.
            if none(slot) {
                continue;
            }
            if key == Key::Result {
                // A list stays a list: one item per line under RESULT, its dash kept.
                slot.push_str("\n  ");
                slot.push_str(clean.trim());
            } else {
                slot.push(' ');
                slot.push_str(&value);
            }
        } else {
            *slot = value;
        }
        last = Some(key);
    }
    out
}

/// Each `--done` item with yes/no and the helper's note; unanswered items are no.
pub fn done(asked: &[String], line: &str) -> Vec<(String, bool, String)> {
    let given: Vec<(String, String)> = line
        .split('|')
        .filter_map(|part| {
            let (name, rest) = part.split_once('=').or_else(|| part.split_once(':'))?;
            Some((name.trim().to_lowercase(), rest.trim().to_string()))
        })
        .collect();
    asked
        .iter()
        .enumerate()
        .map(|(n, item)| {
            let low = item.trim().to_lowercase();
            let by_name = given.iter().find(|(name, _)| {
                !name.is_empty() && (low == *name || low.contains(name.as_str()) || name.contains(low.as_str()))
            });
            let Some((_, rest)) = by_name.or_else(|| given.get(n)) else {
                return (item.clone(), false, "not answered".into());
            };
            let cut = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
            let word = rest[..cut].to_lowercase();
            let note = rest[cut..].trim().trim_start_matches('(').trim_end_matches(')').trim();
            (item.clone(), YES.contains(&word.as_str()), note.to_string())
        })
        .collect()
}

fn command_words(segment: &str) -> Vec<String> {
    segment
        .split_whitespace()
        .map(|w| w.trim_matches(['"', '\'']).to_lowercase())
        .skip_while(|w| {
            w.contains('=') || ["rtk", "npx", "time", "nice", "env", "sudo", "-n", "19", "10"].contains(&w.as_str())
        })
        .collect()
}

/// Builds and test runs that make a PC slow; they wait for an idle PC unless the job says `--now`.
pub fn looks_heavy(text: &str) -> bool {
    text.split([';', '&', '|', '\n']).any(|segment| {
        let words = command_words(segment);
        let Some(first) = words.first() else { return false };
        let head = first.rsplit(['/', '\\']).next().unwrap_or(first).trim_end_matches(".exe").trim_end_matches(".cmd");
        let sub = words.iter().skip(1).find(|w| !w.starts_with('-')).map_or("", String::as_str);
        let sub = if sub == "run" {
            words.iter().skip(2).find(|w| !w.starts_with('-')).map_or("", String::as_str)
        } else {
            sub
        };
        head == "make"
            || (head.starts_with("python") && words.iter().any(|w| w == "pytest"))
            || HEAVY.iter().any(|(name, subs)| head == *name && (subs.is_empty() || subs.contains(&sub)))
    })
}

/// Dollars the main session would have paid to do this itself, minus the helper: every helper turn
/// would have been one more main-session request that reads its whole context from the cache, and the
/// tool output the helper read would have been written into the main context once.
pub fn saved(turns: u32, context: u64, model: &str, kept_out: u64, helper_usd: f64) -> f64 {
    let rate = price::input_rate(model).unwrap_or(3.0);
    f64::from(turns) * price::warm(context, rate) + price::recache(kept_out, rate, false) - helper_usd
}

pub fn kept_out(input: u64, written: u64, output: u64) -> u64 {
    (input + written + output).saturating_sub(HANDOFF)
}
