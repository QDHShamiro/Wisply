use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::eta::{self, Ask, Book, Past, Sample};

const MARKS_AT: [u64; 4] = [30, 120, 600, 1800];
const MARKS_MAX: usize = 40;
const HELPERS_MAX: usize = 40;
const RUN_MAX: u64 = 2 * 3600;
const STALE: u64 = 6 * 3600;
const DONE_SHOWN: u64 = 12 * 3600;
const WORD_MAX: usize = 24;
const LONG_PROMPT: usize = 80;
const VERY_LONG_PROMPT: usize = 400;
const HINT_FROM: u64 = 180;
const HINT: &str = "Wisply: this may take a while. For work with several steps keep a task list (TodoWrite, \
TaskCreate or `wisply progress 1/4 \"what you do\"`), so the user sees how much time is left.";

pub fn first_word(prompt: &str) -> String {
    let word = prompt.split_whitespace().next().unwrap_or_default();
    let plain = word.chars().all(|c| c.is_alphabetic() || matches!(c, '/' | '-' | ':'));
    if word.is_empty() || !plain || word.chars().count() > WORD_MAX {
        return "-".into();
    }
    word.to_lowercase()
}

pub fn size_of(prompt: &str) -> u8 {
    match prompt.chars().count() {
        n if n < LONG_PROMPT => 0,
        n if n < VERY_LONG_PROMPT => 1,
        _ => 2,
    }
}

fn file(progress: &Path, key: &str) -> PathBuf {
    progress.join(format!("{key}.turn"))
}

fn load(progress: &Path, key: &str) -> Value {
    fs::read_to_string(file(progress, key)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

fn change(progress: &Path, key: &str, edit: impl FnOnce(&mut Value) -> Option<String>) -> Option<String> {
    let mut handle = super::locked(&file(progress, key))?;
    let mut text = String::new();
    if handle.read_to_string(&mut text).is_err() {
        text.clear();
    }
    let mut state = serde_json::from_str::<Value>(&text).ok().filter(Value::is_object).unwrap_or_else(|| json!({}));
    let said = edit(&mut state);
    let out = state.to_string();
    handle.seek(SeekFrom::Start(0)).ok()?;
    handle.write_all(out.as_bytes()).ok()?;
    handle.set_len(out.len() as u64).ok()?;
    said
}

fn number(state: &Value, key: &str) -> u64 {
    state[key].as_u64().unwrap_or(0)
}

fn running(state: &Value) -> bool {
    number(state, "start") > 0 && number(state, "done") == 0
}

pub fn since(progress: &Path, key: &str, now: u64) -> Option<u64> {
    let state = load(progress, key);
    let start = number(&state, "start");
    (running(&state) && now.saturating_sub(start) <= STALE).then_some(start)
}

fn steps_in_turn(state: &Value, steps: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let (done, total) = steps?;
    let base = usize::try_from(number(state, "base")).unwrap_or(0);
    let since = done.checked_sub(base).unwrap_or(done);
    Some((since, total.saturating_sub(done)))
}

fn guess(book: &Book, state: &Value, now: u64, steps: Option<(usize, usize)>) -> Option<eta::Guess> {
    let ask = Ask {
        kind: eta::TURN,
        word: state["word"].as_str().unwrap_or("-"),
        size: u8::try_from(number(state, "size")).unwrap_or(0),
        elapsed: now.saturating_sub(number(state, "start")),
        steps: steps_in_turn(state, steps),
    };
    eta::guess(book, &ask)
}

fn mark(state: &mut Value, book: &Book, now: u64, steps: Option<(usize, usize)>) {
    let Some(got) = guess(book, state, now, steps) else { return };
    let at = now.saturating_sub(number(state, "start"));
    let Some(marks) = state["marks"].as_array_mut() else { return };
    if marks.len() < MARKS_MAX {
        marks.push(json!([at, got.left, got.max, got.by_history, got.by_steps]));
    }
}

fn start(progress: &Path, key: &str, event: &Value, now: u64, steps: Option<(usize, usize)>) -> Option<String> {
    let prompt = event["prompt"].as_str().unwrap_or_default();
    if prompt.starts_with("<task-notification") {
        return None;
    }
    let book = Book::load(progress);
    change(progress, key, |state| {
        let hinted = state["hinted"].as_bool().unwrap_or(false);
        let helpers = if state["helpers"].is_object() { state["helpers"].clone() } else { json!({}) };
        let base = steps.filter(|(done, total)| done < total).map_or(0, |(done, _)| done);
        *state = json!({
            "start": now, "done": 0, "word": first_word(prompt), "size": size_of(prompt), "base": base,
            "marks": [], "helpers": helpers, "hinted": hinted, "steps": base, "next": 0,
        });
        mark(state, &book, now, None);
        let first = guess(&book, state, now, None);
        state["max"] = json!(first.map_or(0, |g| g.max));
        let long = size_of(prompt) > 0 && first.is_some_and(|g| g.left >= HINT_FROM);
        if !long || hinted {
            return None;
        }
        state["hinted"] = json!(true);
        Some(HINT.to_string())
    })
}

fn finish(progress: &Path, key: &str, now: u64) {
    change(progress, key, |state| {
        if !running(state) {
            return None;
        }
        let took = now.saturating_sub(number(state, "start"));
        state["done"] = json!(now);
        if took == 0 || took >= RUN_MAX {
            return None;
        }
        let word = state["word"].as_str().unwrap_or("-").to_string();
        let size = u8::try_from(number(state, "size")).unwrap_or(0);
        eta::remember(progress, &Past { kind: eta::TURN.into(), word, size, secs: took });
        for mark in state["marks"].as_array().into_iter().flatten() {
            let at = |i: usize| mark[i].as_u64().unwrap_or(0);
            let actual = took.saturating_sub(at(0));
            let samples = [(eta::SHOWN, at(1), at(2)), (eta::BY_HISTORY, at(3), 0), (eta::BY_STEPS, at(4), 0)];
            for (source, predicted, max) in samples {
                if predicted > 0 && actual > 0 {
                    eta::score(progress, &Sample { source, predicted, max, actual });
                }
            }
        }
        state["marks"] = json!([]);
        None
    });
}

fn helper(progress: &Path, key: &str, event: &Value, now: u64, begins: bool) {
    let Some(id) = event["agent_id"].as_str().filter(|id| !id.is_empty()) else { return };
    let kind = format!("agent:{}", first_word(event["agent_type"].as_str().unwrap_or_default()));
    change(progress, key, |state| {
        if !state["helpers"].is_object() {
            state["helpers"] = json!({});
        }
        let helpers = state["helpers"].as_object_mut()?;
        helpers.retain(|_, h| now.saturating_sub(h["start"].as_u64().unwrap_or(0)) < STALE);
        if begins {
            if helpers.len() < HELPERS_MAX {
                helpers.insert(id.to_string(), json!({"kind": kind, "start": now}));
            }
            return None;
        }
        let was = helpers.remove(id)?;
        let secs = now.saturating_sub(was["start"].as_u64().unwrap_or(now));
        if secs > 0 && secs < RUN_MAX {
            let kind = was["kind"].as_str().unwrap_or_default().to_string();
            eta::remember(progress, &Past { kind, word: "-".into(), size: 0, secs });
        }
        None
    });
}

pub fn event(progress: &Path, key: &str, event: &Value, now: u64, steps: Option<(usize, usize)>) -> Option<String> {
    match event["hook_event_name"].as_str()? {
        "UserPromptSubmit" => return start(progress, key, event, now, steps),
        "Stop" => finish(progress, key, now),
        "SubagentStart" => helper(progress, key, event, now, true),
        "SubagentStop" => helper(progress, key, event, now, false),
        _ => {}
    }
    None
}

pub fn tool(progress: &Path, key: &str, now: u64, steps: Option<(usize, usize)>) {
    let state = load(progress, key);
    if !running(&state) {
        return;
    }
    let elapsed = now.saturating_sub(number(&state, "start"));
    let next = usize::try_from(number(&state, "next")).unwrap_or(0);
    let timed = MARKS_AT.get(next).is_some_and(|at| elapsed >= *at);
    let done = steps.map_or(0, |(done, _)| done) as u64;
    let stepped = steps.is_some() && done != number(&state, "steps");
    if !timed && !stepped {
        return;
    }
    let book = Book::load(progress);
    change(progress, key, |state| {
        if timed {
            state["next"] = json!(MARKS_AT.iter().filter(|at| elapsed >= **at).count());
        }
        if stepped {
            if done < number(state, "base") {
                state["base"] = json!(0);
            }
            state["steps"] = json!(done);
        }
        mark(state, &book, now, steps);
        None
    });
}

#[derive(Clone, Debug, PartialEq)]
pub enum Clock {
    Running { elapsed: u64, left: Option<(u64, u64)>, late: bool, helpers: usize, helpers_left: Option<u64> },
    Done { took: u64 },
}

pub fn clock(progress: &Path, key: &str, now: u64, steps: Option<(usize, usize)>) -> Option<Clock> {
    let state = load(progress, key);
    let start = number(&state, "start");
    let done = number(&state, "done");
    if start == 0 {
        return None;
    }
    if done > 0 {
        return (now.saturating_sub(done) <= DONE_SHOWN).then(|| Clock::Done { took: done.saturating_sub(start) });
    }
    let elapsed = now.saturating_sub(start);
    if elapsed > STALE {
        return None;
    }
    let book = Book::load(progress);
    let left = guess(&book, &state, now, steps).map(|g| (g.left, g.max));
    let max = number(&state, "max");
    let mut helpers = 0;
    let mut helpers_left = None;
    for helper in state["helpers"].as_object().into_iter().flat_map(|h| h.values()) {
        let age = now.saturating_sub(helper["start"].as_u64().unwrap_or(0));
        if age > STALE {
            continue;
        }
        helpers += 1;
        let kind = helper["kind"].as_str().unwrap_or_default();
        let ask = Ask { kind, word: "-", size: 0, elapsed: age, steps: None };
        helpers_left = helpers_left.max(eta::from_history(&book, &ask).map(|(half, _)| half));
    }
    Some(Clock::Running { elapsed, left, late: max > 0 && elapsed > max, helpers, helpers_left })
}
