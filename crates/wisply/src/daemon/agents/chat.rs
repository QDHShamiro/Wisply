//! A session as a talk: its transcript read in pieces, from the end backwards or from where the last look stopped.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::transcript::HALTED;
use crate::daemon::web::unescape;

/// One look back. Transcripts grow to 60 MB, nearly all of it is not talk.
const PIECE: u64 = 1 << 20;
const PIECES: usize = 12;
const LINE_MAX: u64 = 64 << 20;
/// So many talk items are enough for the first screen.
const ENOUGH: usize = 40;
const WHAT_MAX: usize = 160;
const MORE_MAX: usize = 4000;
const OUT_MAX: usize = 3000;
const SCREEN_ABOVE: usize = 9;

pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_string(),
    }
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p["type"] == "text")
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Where the pictures stand in a list of blocks.
fn pictures(blocks: &Value) -> impl Iterator<Item = usize> + '_ {
    blocks.as_array().into_iter().flatten().enumerate().filter(|(_, b)| b["type"] == "image").map(|(i, _)| i)
}

/// What a person wrote, with the pictures they put in.
fn told(content: &Value) -> Option<Value> {
    let pics: Vec<String> = pictures(content).map(|i| i.to_string()).collect();
    let said = said(&text_of(content));
    if pics.is_empty() {
        return said;
    }
    let mut item = said.unwrap_or_else(|| json!({"k": "you", "text": ""}));
    item["pics"] = json!(pics);
    Some(item)
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}>"))?;
    Some(rest.split_once(&format!("</{tag}>"))?.0.trim())
}

static PASTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"</?pasted_content id="[^"]*">\n?"#).expect("pasted"));

/// What a person wrote, without the marks Claude Code puts around text that was pasted.
fn bare(text: &str) -> String {
    PASTED.replace_all(text, "").trim().to_string()
}

/// The window shows the model and the effort below the input, so the commands that set them stay out of the talk.
const SETS: &[&str] = &["/model", "/effort"];
/// The kind of a note about them.
pub const SETTING: &str = "setting";
const SET: &[&str] = &["Set model to", "Kept model as", "Set effort level to", "Kept effort level", "Ultracode o"];

/// What a person typed, a command they ran, or a line from Claude Code itself. Nothing for text only Claude reads.
fn said(text: &str) -> Option<Value> {
    let text = &bare(text);
    if let Some(name) = between(text, "command-name") {
        if SETS.contains(&name) {
            return None;
        }
        let args = between(text, "command-args").unwrap_or("");
        return Some(json!({"k": "you", "text": format!("{name} {args}").trim()}));
    }
    if let Some(out) = between(text, "local-command-stdout") {
        let out = plain(out);
        let kind = if SET.iter().any(|s| out.starts_with(s)) { SETTING } else { "note" };
        return (!out.is_empty()).then(|| json!({"k": kind, "text": cut(&out, MORE_MAX)}));
    }
    if let Some(line) = between(text, "bash-input") {
        return Some(json!({"k": "you", "text": format!("!{line}")}));
    }
    if text.starts_with("<bash-stdout>") {
        let out = [between(text, "bash-stdout"), between(text, "bash-stderr")];
        let out = unescape(plain(out.into_iter().flatten().collect::<Vec<_>>().join("\n").trim()).as_str());
        return (!out.is_empty()).then(|| json!({"k": "note", "text": cut(&out, MORE_MAX)}));
    }
    if text.starts_with("<task-notification>") {
        let line = between(text, "summary").unwrap_or("A background task ended");
        return Some(json!({"k": "note", "text": cut(line, WHAT_MAX)}));
    }
    if text.starts_with(HALTED) {
        return Some(json!({"k": "note", "text": "Stopped"}));
    }
    (!text.is_empty() && !text.starts_with('<')).then(|| json!({"k": "you", "text": text}))
}

fn short_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

/// One line that says what a tool call does.
pub fn what(input: &Value) -> String {
    let path = ["file_path", "notebook_path"].iter().find_map(|k| input[*k].as_str()).map(short_path);
    let line = path.or_else(|| {
        ["description", "command", "pattern", "query", "url", "skill", "prompt"]
            .iter()
            .find_map(|k| input[*k].as_str())
            .map(String::from)
    });
    let line = line.or_else(|| input.as_object()?.values().find_map(|v| v.as_str().map(String::from)));
    cut(&line.unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" "), WHAT_MAX)
}

pub fn tool(block: &Value) -> Value {
    let (name, input) = (block["name"].as_str().unwrap_or("Tool"), &block["input"]);
    let mut v = json!({"k": "tool", "id": block["id"], "name": name, "what": what(input)});
    match (input["old_string"].as_str(), input["new_string"].as_str()) {
        (Some(old), Some(new)) => {
            v["old"] = json!(cut(old, MORE_MAX));
            v["new"] = json!(cut(new, MORE_MAX));
        }
        _ => {
            let more = ["command", "content", "prompt"].iter().find_map(|k| input[*k].as_str()).map(String::from);
            let more = more.unwrap_or_else(|| serde_json::to_string_pretty(input).unwrap_or_default());
            v["more"] = json!(cut(&more, MORE_MAX));
        }
    }
    match name {
        "AskUserQuestion" => v["ask"] = input["questions"].clone(),
        "Read" | "Write" | "Edit" => v["path"] = input["file_path"].clone(),
        "SendUserFile" => {
            v["files"] = input["files"].clone();
            v["what"] = json!(input["caption"].as_str().unwrap_or(""));
        }
        _ => {}
    }
    v
}

/// What the user wrote together with a no: Claude gets it as the answer to its tool.
fn why_not(content: &Value) -> Option<String> {
    let text = text_of(content);
    let own = text.split_once("the user said:\n").or_else(|| text.split_once(super::asks::NO_AND))?.1;
    let own = own.split("\n\nNote: The user's next message").next()?.trim();
    (!own.is_empty()).then(|| own.to_string())
}

/// `side`: this is the talk of a helper, where every line is one beside the talk of the session.
fn items_of(e: &Value, side: bool) -> Vec<Value> {
    let flag = |k: &str| e[k].as_bool().unwrap_or(false);
    if flag("isSidechain") && !side {
        return Vec::new();
    }
    let content = &e["message"]["content"];
    match e["type"].as_str() {
        Some("user") if flag("isCompactSummary") => {
            vec![json!({"k": "note", "text": "Claude shortened the talk above to keep going"})]
        }
        Some("user") if flag("isMeta") => Vec::new(),
        Some("user") => {
            let blocks = content.as_array().into_iter().flatten().enumerate();
            let results = blocks.filter(|(_, b)| b["type"] == "tool_result").flat_map(|(n, b)| {
                let text = cut(&plain(&text_of(&b["content"])), OUT_MAX);
                let bad = b["is_error"].as_bool().unwrap_or(false);
                let mut item = json!({"k": "out", "id": b["tool_use_id"], "bad": bad, "text": text});
                let pics: Vec<String> = pictures(&b["content"]).map(|i| format!("{n}.{i}")).collect();
                if !pics.is_empty() {
                    item["pics"] = json!(pics);
                }
                let why = why_not(&b["content"]).filter(|_| bad).map(|t| json!({"k": "you", "text": t}));
                std::iter::once(item).chain(why)
            });
            results.chain(told(content)).collect()
        }
        Some("assistant") if flag("isApiErrorMessage") => vec![json!({"k": "bad", "text": text_of(content)})],
        // Claude Code writes this itself when it goes on after a stop.
        Some("assistant") if e["message"]["model"] == "<synthetic>" && text_of(content) == "No response requested." => {
            Vec::new()
        }
        Some("assistant") => content
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| match b["type"].as_str() {
                Some("text") => {
                    let end = e["message"]["stop_reason"] == "end_turn";
                    b["text"].as_str().filter(|t| !t.trim().is_empty()).map(|t| {
                        let mut item = json!({"k": "ai", "text": t});
                        // A direct line notes no duration, the window counts from the message to here.
                        if end {
                            item["end"] = json!(true);
                        }
                        item
                    })
                }
                // Where Claude stands between two steps: the terminal shows it as well.
                Some("thinking") => {
                    let t = b["thinking"].as_str().map(str::trim).filter(|t| !t.is_empty());
                    t.map(|t| json!({"k": "think", "text": cut(t, MORE_MAX)}))
                }
                Some("tool_use") => Some(tool(b)),
                _ => None,
            })
            .collect(),
        Some("queue-operation") => {
            let text = e["content"].as_str().map(bare).unwrap_or_default();
            if text.starts_with('<') {
                return Vec::new();
            }
            match e["operation"].as_str() {
                Some("enqueue") if !text.is_empty() => vec![json!({"k": "queued", "text": text})],
                Some("dequeue" | "remove") => vec![json!({"k": "unqueued", "text": text})],
                _ => Vec::new(),
            }
        }
        // Text that reached Claude in the middle of its work.
        Some("attachment") if e["attachment"]["type"] == "queued_command" => {
            told(&e["attachment"]["prompt"]).into_iter().collect()
        }
        Some("system") if e["subtype"] == "turn_duration" => {
            e["durationMs"].as_u64().map(|ms| json!({"k": "turn", "secs": ms / 1000})).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

/// The lines worth parsing: a transcript holds many others, some of them megabytes long.
fn wanted(line: &str) -> bool {
    let head = [
        r#""type":"user""#,
        r#""type":"assistant""#,
        r#""type":"queue-operation""#,
        r#""type":"queued_command""#,
        r#""subtype":"turn_duration""#,
    ];
    !line.starts_with(r#"{"type":"api-request"#) && head.iter().any(|h| line.contains(h))
}

/// The talk in `raw`, which begins at `from` in the file. A picture is only named by its place: line, block, inner block.
fn parse(raw: &[u8], from: u64, side: bool) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut next = from;
    for line in raw.split_inclusive(|b| *b == b'\n') {
        let start = next;
        next += line.len() as u64;
        let line = String::from_utf8_lossy(line);
        if !wanted(&line) {
            continue;
        }
        let Ok(e) = serde_json::from_str::<Value>(&line) else { continue };
        let at = e["timestamp"].as_str().unwrap_or("");
        for mut item in items_of(&e, side) {
            item["at"] = json!(at);
            for pic in item["pics"].as_array_mut().into_iter().flatten() {
                *pic = json!(format!("{start}.{}", pic.as_str().unwrap_or("")));
            }
            out.push(item);
        }
    }
    out
}

/// A picture of the talk, by the place `parse` gave it, as an address the window can show.
pub fn picture(path: &Path, place: &str) -> Option<String> {
    let mut place = place.split('.').map(|n| n.parse::<u64>().ok());
    let (from, block, inner) = (place.next()??, place.next()??, place.next());
    let mut file = BufReader::new(File::open(path).ok()?);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut line = Vec::new();
    file.take(LINE_MAX).read_until(b'\n', &mut line).ok()?;
    let e: Value = serde_json::from_slice(&line).ok()?;
    let content = if e["type"] == "attachment" { &e["attachment"]["prompt"] } else { &e["message"]["content"] };
    let mut found = &content[usize::try_from(block).ok()?];
    if let Some(inner) = inner {
        found = &found["content"][usize::try_from(inner?).ok()?];
    }
    let (kind, data) = (found["source"]["media_type"].as_str()?, found["source"]["data"].as_str()?);
    kind.starts_with("image/").then(|| format!("data:{kind};base64,{data}"))
}

fn piece(file: &mut File, from: u64, to: u64) -> Option<Vec<u8>> {
    let mut raw = Vec::new();
    file.seek(SeekFrom::Start(from)).ok()?;
    file.take(to - from).read_to_end(&mut raw).ok()?;
    Some(raw)
}

fn side(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(super::helpers::is)
}

fn talk(items: &[Value]) -> usize {
    items.iter().filter(|i| matches!(i["k"].as_str(), Some("you" | "ai"))).count()
}

/// Everything new since `from`. A file shorter than that was written anew: read it like the first time.
pub fn after(path: &Path, from: u64) -> Option<Value> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len < from {
        return before(path, None);
    }
    let raw = piece(&mut file, from, len)?;
    let end = raw.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    Some(json!({"items": parse(&raw[..end], from, side(path)), "to": from + end as u64}))
}

/// If there is something to read after `from`.
pub fn grown(path: &Path, from: u64) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.len() != from)
}

/// The talk that ends at `to` (or at the end of the file), read backwards until a screen is full.
pub fn before(path: &Path, to: Option<u64>) -> Option<Value> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut raw = Vec::new();
    let end = to.unwrap_or(len).min(len);
    let mut from = end;
    let (mut start, mut items) = (0, Vec::new());
    for _ in 0..PIECES {
        let next = from.saturating_sub(PIECE);
        let mut more = piece(&mut file, next, from)?;
        more.append(&mut raw);
        (raw, from) = (more, next);
        start = if from == 0 { 0 } else { raw.iter().position(|b| *b == b'\n').map_or(raw.len(), |i| i + 1) };
        items = parse(&raw[start..], from + start as u64, side(path));
        if from == 0 || talk(&items) >= ENOUGH {
            break;
        }
    }
    let last = raw.iter().rposition(|b| *b == b'\n').map_or(start, |i| i + 1).max(start);
    let to = end - (raw.len() - last) as u64;
    Some(json!({"items": items, "from": from + start as u64, "to": to}))
}

/// The questions Claude asked last, as they stand near the end of the transcript.
pub fn asked(path: &Path) -> Option<Value> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let raw = piece(&mut file, len.saturating_sub(PIECE), len)?;
    let lines = raw.rsplit(|b| *b == b'\n').filter(|l| l.windows(17).any(|w| w == b"\"AskUserQuestion\""));
    lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok()).find_map(|v| {
        let parts = v["message"]["content"].as_array()?;
        let tool = parts.iter().rfind(|p| p["type"] == "tool_use" && p["name"] == "AskUserQuestion")?;
        Some(tool["input"]["questions"].clone())
    })
}

/// If the transcript shows this text since `from`: as a message, or waiting in the queue.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn took(path: &Path, from: u64, text: &str) -> bool {
    let flat = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    let want = flat(text);
    let items = after(path, from).map(|v| v["items"].clone()).unwrap_or_default();
    items.as_array().into_iter().flatten().any(|i| {
        matches!(i["k"].as_str(), Some("you" | "queued")) && i["text"].as_str().is_some_and(|t| flat(t) == want)
    })
}

static CODES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-9;?>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b.").expect("terminal codes")
});
static OPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)([1-9])\. (\S.*?)(?:\s{3,}|\s*$)").expect("option"));

static EDGE: LazyLock<Regex> = LazyLock::new(|| Regex::new("[─▔]{10,}").expect("edge"));
static WENT_ON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)(?:^|\s{3,})[●⏺]\s").expect("went on"));
static GAP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\s{8,}|\s*[╌━═▔]{5,}\s*)+").expect("gap"));

pub fn plain(text: &str) -> String {
    CODES.replace_all(text, "").to_string()
}

fn ticked(option: &str) -> Option<(bool, &str)> {
    let (mark, label) = option.strip_prefix('[')?.split_once(']')?;
    (mark.chars().count() == 1).then(|| (mark != " ", label.trim()))
}

/// The question on Claude's screen: the last list that counts up from 1, and the lines above it. A line as wide as
/// the terminal comes without a break, so several of them can stand in one.
pub fn question(screen: &str) -> Option<Value> {
    let screen = plain(screen);
    let mut found: Vec<(Range<usize>, u32, String)> = Vec::new();
    let mut start = 0;
    for line in screen.split_inclusive('\n') {
        let mut at = 0;
        while let Some(c) = OPTION.captures_at(line, at) {
            let (from, end) = c.get(0).map_or((0, line.len()), |m| (m.start(), m.end()));
            found.push((start + from..start + end, c[1].parse().unwrap_or(0), c[2].trim().to_string()));
            // One space back: it also stands before the next number.
            at = if end < line.len() { end - 1 } else { break };
        }
        start += line.len();
    }
    let first = found.iter().rposition(|(_, n, _)| *n == 1)?;
    let list: Vec<_> = found[first..].iter().zip(1..).take_while(|((_, n, _), i)| n == i).map(|(f, _)| f).collect();
    let end = list.last()?.0.end;
    // Claude went on below it: an old question, the new one is not on the screen yet.
    if list.len() < 2 || WENT_ON.is_match(&screen[end..]) {
        return None;
    }
    let mut above: Vec<&str> = Vec::new();
    for line in screen[..found[first].0.start].lines().rev() {
        // The solid line is the upper edge of the question.
        let edge = EDGE.find_iter(line).last();
        let t = line[edge.map_or(0, |e| e.end())..].trim().trim_end_matches('❯').trim_end();
        if t.starts_with(['●', '⏺', '⎿', '❯']) || above.len() == SCREEN_ABOVE {
            break;
        }
        // Behind the edge stand the names of the questions.
        let t = if edge.is_some() && t.starts_with("Ask ") { GAP.splitn(t, 2).nth(1).unwrap_or("") } else { t };
        if !t.is_empty() {
            above.push(t);
        }
        if edge.is_some() && !above.is_empty() {
            break;
        }
    }
    above.reverse();
    let text = GAP.replace_all(&above.join("\n"), "\n").trim().to_string();
    // `[ ] Apple`: a number only ticks here, more than one may be ticked.
    let options: Vec<&str> = list.iter().map(|(_, _, label)| label.as_str()).collect();
    let boxes: Vec<(bool, &str)> = options.iter().filter_map(|o| ticked(o)).collect();
    let many = boxes.len() == options.len();
    let on: Vec<usize> = boxes.iter().enumerate().filter(|(_, (on, _))| many && *on).map(|(i, _)| i + 1).collect();
    let options = if many { boxes.iter().map(|(_, label)| *label).collect() } else { options };
    Some(json!({"text": text, "options": options, "many": many, "on": on}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_text_shows_without_its_marks() {
        let text = "Look at this:\n\n<pasted_content id=\"11d6\">\none\n\ntwo\n</pasted_content id=\"11d6\">\n";
        assert_eq!(said(text), Some(json!({"k": "you", "text": "Look at this:\n\none\n\ntwo"})));
    }

    #[test]
    fn the_output_of_a_shell_line_reads_as_it_was() {
        let out = said("<bash-stdout>a -&gt; b &amp;&amp; c</bash-stdout><bash-stderr></bash-stderr>");
        assert_eq!(out, Some(json!({"k": "note", "text": "a -> b && c"})));
    }

    fn write(name: &str, text: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("wisply-chat-{name}-{}.jsonl", std::process::id()));
        std::fs::write(&path, text).unwrap();
        path
    }

    fn kinds(v: &Value) -> Vec<String> {
        let one = |i: &Value| format!("{}:{}", i["k"].as_str().unwrap(), i["text"].as_str().unwrap_or(""));
        v["items"].as_array().unwrap().iter().map(one).collect()
    }

    const YOU: &str =
        r#"{"type":"user","timestamp":"2026-12-23T02:00:00.000Z","message":{"role":"user","content":"build it"}}"#;
    const RUN: &str = r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"On it."},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo build","description":"Build"}}]}}"#;
    const OUT: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"\u001b[31mfailed\u001b[0m"}]}}"#;
    const EDIT: &str = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t2","name":"Edit","input":{"file_path":"C:\\a\\b\\src\\main.rs","old_string":"x","new_string":"y"}}]}}"#;

    #[test]
    fn a_transcript_becomes_a_talk() {
        let noise = [
            r#"{"type":"user","isMeta":true,"message":{"content":"hidden"}}"#,
            r#"{"type":"user","isSidechain":true,"message":{"content":"helper"}}"#,
            r#"{"type":"user","message":{"content":"<system-reminder>x</system-reminder>"}}"#,
            r#"{"type":"api-request-blob","message":{"role":"user","content":"no \"type\":\"user\" talk"}}"#,
            r#"{"type":"mode","mode":"x"}"#,
            r#"{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"No response requested."}]}}"#,
        ];
        let rest = [
            r#"{"type":"user","message":{"content":"<command-name>/model</command-name>\n<command-args>haiku</command-args>"}}"#,
            r#"{"type":"user","message":{"content":"<local-command-stdout>Set model to \u001b[1mHaiku\u001b[22m</local-command-stdout>"}}"#,
            r#"{"type":"user","message":{"content":"<command-name>/compact</command-name>\n<command-args></command-args>"}}"#,
            r#"{"type":"queue-operation","operation":"enqueue","content":"and test"}"#,
            r#"{"type":"queue-operation","operation":"enqueue","content":"<agent-message>x</agent-message>"}"#,
            r#"{"type":"queue-operation","operation":"remove","content":"and test"}"#,
            r#"{"type":"attachment","attachment":{"type":"queued_command","prompt":"and test"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"Tests pass, next the docs."}]}}"#,
            r#"{"type":"assistant","isApiErrorMessage":true,"message":{"content":[{"type":"text","text":"You've hit your limit"}]}}"#,
        ];
        let text = [YOU, RUN, OUT, EDIT].into_iter().chain(noise).chain(rest).collect::<Vec<_>>().join("\n") + "\n";
        let path = write("talk", &text);
        let v = before(&path, None).unwrap();
        let want = [
            "you:build it",
            "ai:On it.",
            "tool:",
            "out:failed",
            "tool:",
            "setting:Set model to Haiku",
            "you:/compact",
            "queued:and test",
            "unqueued:and test",
            "you:and test",
            "think:Tests pass, next the docs.",
            "bad:You've hit your limit",
        ];
        assert_eq!(kinds(&v), want);
        let items = &v["items"];
        assert_eq!((items[2]["what"].as_str(), items[2]["more"].as_str()), (Some("Build"), Some("cargo build")));
        assert!(items[3]["bad"] == true && items[3]["id"] == "t1");
        assert_eq!((items[4]["what"].as_str(), items[4]["new"].as_str()), (Some("src/main.rs"), Some("y")));
        assert_eq!((v["from"].as_u64(), v["to"].as_u64()), (Some(0), Some(text.len() as u64)));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_reason_for_a_no_is_a_message_of_the_user() {
        let no = |text: &str| why_not(&json!(text));
        let said = "Rejected. To tell you how to proceed, the user said:\nuse kiwi\nplease\n\nNote: The user's next message may";
        assert_eq!(no(said).as_deref(), Some("use kiwi\nplease"));
        assert_eq!(no("The user said no, and: use yarn").as_deref(), Some("use yarn"));
        assert!(no("failed").is_none() && no("The user said no, and: ").is_none());
    }

    #[test]
    fn the_last_words_of_a_turn_are_marked() {
        let says = |why: &str| {
            let e = json!({"type": "assistant", "message": {"stop_reason": why, "content": [{"type": "text", "text": "ok"}]}});
            items_of(&e, false)[0]["end"].clone()
        };
        assert!(says("end_turn") == true && says("tool_use").is_null());
    }

    #[test]
    fn pictures_are_named_first_and_loaded_later() {
        let pic = |data: &str| json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": data}});
        let text = |t: &str| json!({"type": "text", "text": t});
        let result = |id: &str, content: Value| json!({"type": "tool_result", "tool_use_id": id, "content": content});
        let user = |content: Value| json!({"type": "user", "message": {"content": content}}).to_string();
        let lines = [
            YOU.replace("build it", "Grüße"),
            user(json!([result("a", json!("x")), result("b", json!([text("two"), pic("QQ=="), pic("Qg==")]))])),
            user(json!([text("see"), pic("Qw==")])),
            user(json!([pic("RA==")])),
            r#"{"type":"system","subtype":"turn_duration","durationMs":43252}"#.to_string(),
        ];
        let path = write("pics", &(lines.join("\n") + "\n"));
        let v = before(&path, None).unwrap();
        assert_eq!(kinds(&v), ["you:Grüße", "out:x", "out:two", "you:see", "you:", "turn:"]);
        let items = v["items"].as_array().unwrap();
        assert!(items[1]["pics"].is_null() && items[5]["secs"] == 43 && !v.to_string().contains("Qg=="));
        let shown = |item: &Value, n: usize| picture(&path, item["pics"][n].as_str().unwrap()).unwrap();
        assert_eq!(shown(&items[2], 0), "data:image/png;base64,QQ==");
        assert_eq!(shown(&items[2], 1), "data:image/png;base64,Qg==");
        assert_eq!(shown(&items[3], 0), "data:image/png;base64,Qw==");
        assert_eq!(shown(&items[4], 0), "data:image/png;base64,RA==");
        let later = after(&path, lines[0].len() as u64 + 1).unwrap();
        assert_eq!(later["items"][1]["pics"], items[2]["pics"]);
        for bad in ["", "0.0", "0", "x.1", "5.1.1", "0.0.9"] {
            assert!(picture(&path, bad).is_none(), "{bad}");
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn new_lines_come_once_and_a_half_line_waits() {
        let path = write("after", &format!("{YOU}\n"));
        let to = before(&path, None).unwrap()["to"].as_u64().unwrap();
        let (half, rest) = RUN.split_at(40);
        std::fs::write(&path, format!("{YOU}\n{half}")).unwrap();
        let v = after(&path, to).unwrap();
        assert!(kinds(&v).is_empty() && v["to"].as_u64() == Some(to));
        assert_eq!(before(&path, None).unwrap()["to"].as_u64(), Some(to));
        std::fs::write(&path, format!("{YOU}\n{half}{rest}\n{YOU}\n")).unwrap();
        let v = after(&path, to).unwrap();
        assert_eq!(kinds(&v), ["ai:On it.", "tool:", "you:build it"]);
        assert!(took(&path, to, " build  it") && !took(&path, to, "build"));
        std::fs::write(&path, format!("{YOU}\n")).unwrap();
        assert_eq!(kinds(&after(&path, 9999).unwrap()), ["you:build it"]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn older_talk_is_read_backwards_without_a_gap() {
        let long = format!(r#"{{"type":"mode","x":"{}"}}"#, "y".repeat(300_000));
        let mut text = String::new();
        for i in 0..90 {
            text += &format!("{}\n", YOU.replace("build it", &format!("m{i}")));
            if i % 9 == 0 {
                text += &format!("{long}\n");
            }
        }
        let path = write("back", &text);
        let mut all: Vec<String> = Vec::new();
        let mut to = None;
        loop {
            let v = before(&path, to).unwrap();
            let mut more = kinds(&v);
            more.append(&mut all);
            all = more;
            to = v["from"].as_u64();
            if to == Some(0) {
                break;
            }
        }
        assert_eq!(all, (0..90).map(|i| format!("you:m{i}")).collect::<Vec<_>>());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_question_on_the_screen_is_found() {
        let screen = "● Running 1 shell command?\n  1. old list\n\x1b[38;5;1m──────────────────\x1b[m\n Bash command\n Run curl\n╌╌╌╌╌╌╌╌\n curl -s http://x ; echo fin\n╌╌╌╌╌╌╌╌\n Do you want to proceed?\x1b[K\n \x1b[36m❯ \x1b[90m1. Yes\x1b[K\n   2. Yes, and don’t ask again for: curl\n   3. Yes, and switch to auto mode                       4. No\n        esc to cancel\n";
        let v = question(screen).unwrap();
        assert_eq!(v["text"], "Bash command\nRun curl\ncurl -s http://x ; echo fin\nDo you want to proceed?");
        let want = ["Yes", "Yes, and don’t ask again for: curl", "Yes, and switch to auto mode", "No"];
        assert_eq!(v["options"].as_array().unwrap().iter().map(|o| o.as_str().unwrap()).collect::<Vec<_>>(), want);
        assert!(question("nothing\n1. alone\n").is_none());
        assert_eq!((&v["many"], &v["on"]), (&json!(false), &json!([])));
        let wide = "✻ Cooked for 5s          ❯ Ask me which fruit          ────────────────────────  Ask · Fruit   ";
        let asks = format!("{wide}\n\n  Which fruit do\n  you like?\n ❯ 1. Apple\n   2. Pear\n");
        assert_eq!(question(&asks).unwrap()["text"], "Which fruit do\nyou like?");
        assert!(question(&format!("{asks}\n● Answered Claude's questions:\n")).is_none());
        let two = "● FERTIG\n❯ Ask me two things: 1. Colour 2. Animals\n\n────────────────────  Ask  Colour   Animals   Submit\n              Which colour?           ❯ 1. Red\n       pick red\n    2. Blue             pick blue             3. Type something else\n      ↑/↓ to navigate\n────────────── name ─";
        let v = question(two).unwrap();
        assert_eq!((&v["text"], &v["options"][1]), (&json!("Which colour?"), &json!("Blue")));
        let wide = "❯ Do it    ────────────────────── Bash command          Make a folder\n\n╌╌╌╌╌╌╌╌╌╌ mkdir x          ╌╌╌╌╌╌╌╌╌╌          Do you want to proceed?";
        let v = question(&format!("{wide}\n ❯ 1. Yes\n   2. No\n────────────── name ─")).unwrap();
        assert_eq!(v["text"], "Bash command\nMake a folder\nmkdir x\nDo you want to proceed?");
        let v = question("  Which fruit?\n ❯ 1. [✔] Apple\n   2. [ ] Pear\n   3. [✔] Plum\n     Submit\n").unwrap();
        assert_eq!(
            v,
            json!({"text": "Which fruit?", "options": ["Apple", "Pear", "Plum"], "many": true, "on": [1, 3]})
        );
    }
}
