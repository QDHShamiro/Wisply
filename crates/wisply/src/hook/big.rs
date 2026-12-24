//! Outputs too long for Claude Code (over about 30,000 characters): it saves them to a file and shows the model only
//! the first 2 KB, so the next calls look into that file (160 of 207 real cases). Here the model gets a useful part at
//! once: the start of a text it wanted to read, or the short form of a log, a search or JSON.

use super::{Paths, answer, capped, goes_on, head, held, keep, kept_name, kept_ref, slashed, top, untouchable};
use serde_json::{Map, Value, json};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use wisply_squeeze::{Squeezed, clean, commas, decode, squeeze_command};

/// Stays below what Claude Code shows of a result.
const PAGE_CHARS: usize = 28_000;
/// A list of files or commits is narrowed down and not read to its end.
const LIST_CHARS: usize = 12_000;
/// Of these the end of the output, when it comes from later steps of the same command.
const END_CHARS: usize = 4000;
/// With a lower limit in Claude Code's settings the page shrinks too, down to this.
const LEAST_CHARS: usize = 4000;
const LINE_CHARS: usize = 2000;
const READ_MAX: u64 = 8_000_000;
/// Of a bigger file only the start is read.
const HEAD_BYTES: u64 = 1_000_000;

fn saved_file(event: &Value) -> Option<&str> {
    let reply = &event["tool_response"];
    let text = event["tool_name"].as_str() == Some("Bash") && reply["isImage"].as_bool() != Some(true);
    reply["persistedOutputPath"].as_str().filter(|path| text && !path.is_empty())
}

pub fn saved(event: &Value) -> bool {
    saved_file(event).is_some()
}

struct Text {
    text: String,
    bytes: u64,
    whole: bool,
}

fn load(file: &Path) -> Option<Text> {
    let bytes = fs::metadata(file).ok()?.len();
    let whole = bytes <= READ_MAX;
    let mut raw = Vec::new();
    File::open(file).ok()?.take(if whole { READ_MAX } else { HEAD_BYTES }).read_to_end(&mut raw).ok()?;
    Some(Text { text: decode(&raw), bytes, whole })
}

/// None leaves Claude Code's own preview: the file cannot be read, or the session is the control sample.
pub fn reply(event: &mut Value, paths: &Paths, wait: Duration, entry: &mut Map<String, Value>) -> Option<String> {
    entry.insert("act".into(), json!("big"));
    let cmd = event["tool_input"]["command"].as_str().unwrap_or_default().to_owned();
    entry.insert("cmd".into(), json!(head::head(&cmd)));
    let file = PathBuf::from(saved_file(event)?);
    let Text { text, bytes, whole } = load(&file)?;
    entry.insert("in".into(), json!(text.chars().count()));
    if held(event) {
        return None;
    }
    let shown = event["tool_response"]["stdout"].as_str().map_or(0, |s| s.chars().count());
    let room = shown.clamp(LEAST_CHARS, PAGE_CHARS);
    event["tool_response"]["stdout"] = Value::String(text);
    if whole && let Some(done) = crate::reads::post_tool(&paths.state, event, entry) {
        relabel(entry);
        return Some(done);
    }
    let mut updated = event["tool_response"].take();
    let Value::String(text) = updated["stdout"].take() else { return None };
    let kept = untouchable(&cmd).map(|(_, why)| why);
    let wanted = kept.is_some() || kept_ref(&cmd).is_some();
    let text = Arc::new(text);
    let mut short = (whole && (!wanted || records(&text)))
        .then(|| squeezed(&text, head::head(&cmd) == "curl", wait))
        .flatten()
        .filter(|s| s.json || !wanted);
    let mut rest = None;
    if let Some(s) = short.as_mut().filter(|s| !s.json) {
        let name = kept_name(event, &s.plain);
        if let Some(hint) = capped(s, event, &name, paths, entry) {
            // A copy with a ref: `wisply more` finds it, and reading it whole counts against the cap.
            let copy = paths.out.join(format!("{name}.txt"));
            keep(&paths.out, &copy, &s.plain).ok()?;
            entry.insert("ref".into(), json!(name));
            rest = Some((copy, hint));
        }
    }
    let short = short.filter(|s| s.chars_out <= room);
    let view = match &short {
        Some(s) => {
            let (all, hint) = rest.as_ref().map_or((&file, ""), |(copy, hint)| (copy, hint.as_str()));
            top(s, all) + &s.body + hint
        }
        None => {
            let room = if kept == Some("listing") { room.min(LIST_CHARS) } else { room };
            let end = if whole && goes_on(&cmd) { END_CHARS.min(room / 4) } else { 0 };
            page(&text, (!whole).then_some(bytes), room, end, &slashed(&file))
        }
    };
    entry.insert("out".into(), json!(view.chars().count()));
    entry.insert("why".into(), json!(if short.is_some() { "short" } else { "page" }));
    relabel(entry);
    updated["stdout"] = Value::String(view);
    Some(answer(updated))
}

/// Never counted as a saving: without the hook the model would have seen even less of the output.
fn relabel(entry: &mut Map<String, Value>) {
    if let Some(out) = entry.remove("out") {
        entry.insert("shown".into(), out);
    }
    if entry.get("act").is_none_or(|a| a != "reload") {
        entry.insert("act".into(), json!("big"));
    }
}

/// Maybe JSON. Its lists are told by their first and odd entries, the start of the file shows only the first ones.
fn records(text: &str) -> bool {
    text.trim_start().starts_with(['[', '{'])
}

fn squeezed(text: &Arc<String>, download: bool, wait: Duration) -> Option<Squeezed> {
    let (tx, rx) = mpsc::channel();
    let text = Arc::clone(text);
    thread::spawn(move || {
        let _ = tx.send(squeeze_command(&text, download));
    });
    rx.recv_timeout(wait).ok()?.ok()
}

fn clip(line: &str) -> (String, bool) {
    let line = if line.contains(['\x1b', '\r']) { clean(line) } else { line.to_owned() };
    match line.char_indices().nth(LINE_CHARS) {
        Some((at, _)) => (format!("{}... (+{} chars)", &line[..at], commas(line[at..].chars().count())), true),
        None => (line, false),
    }
}

/// The last whole lines that fit into `most` characters.
fn last_lines(lines: &[&str], most: usize, clipped: &mut bool) -> Vec<String> {
    let (mut out, mut used) = (Vec::new(), 0);
    for line in lines.iter().rev() {
        let (line, long) = clip(line);
        used += line.chars().count() + 1;
        if used > most {
            break;
        }
        *clipped |= long;
        out.push(line);
    }
    out.reverse();
    out
}

/// Whole lines from the start, then how to go on, then the last `end` characters. The line numbers are those of the
/// saved file. `Read` opens that file without asking the user, a shell command on it may be refused.
fn page(text: &str, cut_at: Option<u64>, room: usize, end: usize, file: &str) -> String {
    let (mut out, mut used, mut shown, mut clipped) = (String::new(), 0, 0, false);
    for line in text.lines() {
        let (line, long) = clip(line);
        let chars = line.chars().count() + 1;
        if used + chars > room - end {
            break;
        }
        used += chars;
        shown += 1;
        clipped |= long;
        out.push_str(&line);
        out.push('\n');
    }
    let mut rest: Vec<&str> = text.lines().skip(shown).collect();
    let ending = last_lines(&rest, end, &mut clipped);
    rest.truncate(rest.len() - ending.len());
    let ending = ending.join("\n");
    let rest: Vec<usize> = rest.into_iter().map(|l| l.chars().count() + 1).collect();
    let long = if clipped { format!("lines cut at {} characters", commas(LINE_CHARS)) } else { String::new() };
    if rest.is_empty() && cut_at.is_none() {
        out.push_str(&ending);
        let out = out.trim_end();
        return if clipped { format!("{out}\n[wisply] {long}, all of it: {file}") } else { out.to_owned() };
    }
    let next = shown + 1;
    let mut used = 0;
    let limit = rest.iter().take_while(|n| {
        used += (**n).min(LINE_CHARS);
        used <= room
    });
    let limit = limit.count().max(1);
    let left = match cut_at {
        Some(bytes) => format!("line {} and all after it left out ({} MB in all)", commas(next), bytes / 1_000_000),
        None => format!(
            "lines {}-{} left out (~{} tokens)",
            commas(next),
            commas(shown + rest.len()),
            commas(rest.iter().sum::<usize>() / 4)
        ),
    };
    let long = if clipped { format!(", {long}") } else { long };
    let ending = if ending.is_empty() { ending } else { format!("\n{ending}") };
    format!("{out}[wisply] {left}{long}. Go on with Read, offset {next}, limit {limit}: {file}{ending}")
}

#[cfg(test)]
#[path = "big/tests.rs"]
mod tests;
