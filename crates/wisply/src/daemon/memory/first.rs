//! What the first message of a session brings along. The start names only the fixed rules, because nobody knows yet
//! what the session is about. The hand-over of a /clear, open to-dos and earlier sessions come with the first message
//! that says something: those that share words with it, or all of them when it goes on with the work.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;
use wisply_core::Fail;
use wisply_memory::{DbResult, Store, day, now, oneline, project_of};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::hook::{NEXT_CHARS, TITLE_CHARS, data_text, session_lines, stems, todo_lines, without_paths};
use super::{handoff, ledger, todo_line, with_store};

const TOLD: &str = "first";
const PARKED: &str = "first-";
const SAID_WORDS: usize = 3;
const SHARED: usize = 2;
const TODOS: usize = 4;
const SESSIONS: usize = 2;
const SESSIONS_READ: usize = 12;
const GOES_ON_CHARS: usize = 200;
const TEASER: usize = 90;

static GOES_ON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:weiter(?:machen|arbeiten)?|fortsetzen|wo\s+waren\s+wir|was\s+(?:ist|steht|war)\s+(?:noch\s+)?(?:offen|an)|",
        r"nächste[rsn]?\s+(?:schritt|aufgabe)|to-?dos?|continue|go\s+on|carry\s+on|keep\s+going|resume|",
        r"where\s+(?:were\s+we|did\s+we)|what(?:'s|\s+is)\s+(?:next|open|left)|next\s+(?:step|task))\b"
    ))
    .expect("goes on pattern")
});

fn goes_on(prompt: &str) -> bool {
    let head: String = prompt.chars().take(GOES_ON_CHARS).collect();
    GOES_ON.is_match(&head)
}

fn slot(sid: &str) -> String {
    format!("{PARKED}{sid}")
}

fn parked(home: &Path, sid: &str) -> Option<String> {
    let text = std::fs::read_to_string(ledger::named(home, &slot(sid), ledger::NOTE)?).ok()?;
    (!sid.is_empty() && !text.trim().is_empty()).then_some(text)
}

/// Keeps the hand-over of a /clear for the first message and names in one line what it is about.
pub(super) fn park(home: &Path, sid: &str, text: &str) -> String {
    if sid.is_empty() {
        return text.to_string();
    }
    handoff::save(home, &slot(sid), text);
    let about: Vec<String> = handoff::asked_in(text).iter().map(|said| oneline(said, TEASER)).collect();
    let about = if about.is_empty() { "work in this folder".to_string() } else { about.join(" | ") };
    format!("Before /clear: {about} (all of it: wisply memory before)")
}

/// `wisply memory before`: the whole hand-over of the /clear this session started with.
pub(super) fn before(d: &Daemon, ctx: &Ctx) -> Result<String, Fail> {
    let none = || Fail::hint("this session did not start with a /clear", "wisply recall \"<words>\"");
    parked(&d.home, &ctx.sid).ok_or_else(none)
}

/// The start told it already: a resumed session shows its to-dos, a compacted one goes on.
pub(super) fn settled(ctx: &mut Ctx) {
    ctx.told.insert(TOLD.into(), now());
}

pub(super) fn note(d: &Daemon, ctx: &mut Ctx, data: &Value, prompt: &str) -> Option<String> {
    if ctx.sid.is_empty() || ctx.told.contains_key(TOLD) {
        return None;
    }
    let asked = stems(&without_paths(prompt));
    let on = goes_on(prompt);
    // A greeting says nothing about the work: the next message decides.
    if !on && asked.len() < SAID_WORDS {
        return None;
    }
    settled(ctx);
    let shared = |text: &str| stems(text).intersection(&asked).count();
    let mut lines: Vec<String> = Vec::new();
    lines.extend(parked(&d.home, &ctx.sid).filter(|text| on || shared(text) > SHARED));
    let cwd = Some(data_text(data, "cwd")).filter(|c| !c.is_empty()).unwrap_or(ctx.cwd.as_str());
    let here = project_of(cwd);
    let found = with_store(d, |s| if on { open_work(s, &here) } else { fitting(s, &here, &shared) });
    lines.extend(found.unwrap_or_default());
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn open_work(s: &Store, here: &str) -> DbResult<Vec<String>> {
    let mut lines = todo_lines(s, here, false)?;
    lines.extend(session_lines(s, here, false)?);
    Ok(lines)
}

fn fitting(s: &Store, here: &str, shared: &impl Fn(&str) -> usize) -> DbResult<Vec<String>> {
    let mut lines = Vec::new();
    let todos = s.todos(Some(here).filter(|h| !h.is_empty()), true)?;
    let mut fits: Vec<(usize, String)> =
        todos.iter().map(|t| (shared(&t.task), format!("  {}", todo_line(t, true)))).collect();
    fits.retain(|(n, _)| *n >= SHARED);
    fits.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    if !fits.is_empty() {
        lines.push("Open to-dos on this:".to_string());
        lines.extend(fits.into_iter().take(TODOS).map(|(_, line)| line));
    }
    let past: Vec<String> = s
        .sessions(here, SESSIONS_READ)?
        .iter()
        .filter(|r| shared(&format!("{} {}", r.title, r.next)) >= SHARED)
        .take(SESSIONS)
        .map(|r| {
            let next =
                if r.next.is_empty() { String::new() } else { format!(". Open: {}", oneline(&r.next, NEXT_CHARS)) };
            format!("  {} {}{next}", day(r.last), oneline(&r.title, TITLE_CHARS))
        })
        .collect();
    if !past.is_empty() {
        lines.push("Earlier sessions on this:".to_string());
        lines.extend(past);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_that_goes_on_is_told_from_a_new_task() {
        for said in [
            "weiter",
            "mach da weiter",
            "Continue!",
            "wo waren wir",
            "was ist noch offen?",
            "zeig die to-dos",
            "what's next",
        ] {
            assert!(goes_on(said), "{said}");
        }
        for said in
            ["bau eine neue Seite", "die Weiterleitung geht nicht", "an open file handle leaks", "nächste Woche"]
        {
            assert!(!goes_on(said), "{said}");
        }
    }

    #[test]
    fn the_hand_over_of_a_clear_waits_under_the_new_session() {
        let home = std::env::temp_dir().join(format!("lt-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let text =
            "Head:\nGoal: cache the shop prices\nLatest request: keep it for five minutes\nWhere it stands:\n  - done";
        let line = park(&home, "s-2", text);
        assert_eq!(
            line,
            "Before /clear: cache the shop prices | keep it for five minutes (all of it: wisply memory before)"
        );
        assert_eq!(parked(&home, "s-2").as_deref(), Some(text));
        assert_eq!((parked(&home, "s-3"), parked(&home, "")), (None, None));
        assert_eq!(park(&home, "", text), text, "without a session nobody could ask for it later");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn only_work_that_shares_words_comes_with_a_new_task() {
        let home = std::env::temp_dir().join(format!("lt-first-fit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let s = Store::open(&home).unwrap();
        for task in
            ["Cache the price list for five minutes", "Remove the old coupon endpoint", "Test the list on phones"]
        {
            s.todo_add("Shop", task, "", "todo").unwrap();
        }
        let asked = stems("Make the price list load faster");
        let shared = |text: &str| stems(text).intersection(&asked).count();
        assert_eq!(
            fitting(&s, "Shop", &shared).unwrap(),
            ["Open to-dos on this:", "  #1 Cache the price list for five minutes"]
        );
        assert!(fitting(&s, "Shop", &|_: &str| 0).unwrap().is_empty());
        assert_eq!(open_work(&s, "Shop").unwrap().len(), 5);
        drop(s);
        let _ = std::fs::remove_dir_all(&home);
    }
}
