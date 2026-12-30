use regex::{Captures, Regex};
use serde_json::{Map, Value, json};
use std::cmp::Reverse;
use std::fs::{self, OpenOptions};
use std::io::{self, IsTerminal, Read, Write};
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wisply_proto::home;
use wisply_squeeze::{SHORT_CHARS, Squeezed, apply, commas, extract, focus, squeeze_command, squeeze_tool, terms};

const MIN_CHARS: usize = SHORT_CHARS;
const TEXT_TOOLS: [&str; 3] = ["Grep", "WebSearch", "WebFetch"];
/// Up to here shortening takes a few milliseconds, so its result is used however late the PC came to it.
const INLINE_MAX: usize = 400_000;
const EDIT_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const MIX: u64 = 0x9e37_79b9_7f4a_7c15;
/// For a longer output. Folding JSON takes the longest, about 120 ms per MB.
const BUDGET: Duration = Duration::from_millis(400);
const HOLDOUT_EVERY: u64 = 10;
const ERRORS_MAX: usize = 3;
const ERRORS_WINDOW_S: u64 = 600;
const KEEP_FOR: Duration = Duration::from_secs(7 * 86_400);
const KEEP_BYTES: u64 = 200_000_000;
const TIDY_EVERY: Duration = Duration::from_secs(3600);
const LOG_MAX: u64 = 16_000_000;
const INPUT_MAX: u64 = 64 * 1024 * 1024;
const INPUT_WAIT: Duration = Duration::from_millis(2500);
const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;
/// The end of Spark's note on a click it placed by meaning: each one is a failed step Claude did not have to retry.
pub const SPARK_MARK: &str = "(no such words on the page, picked by meaning)";
const FNV_PRIME: u64 = 0x0100_0000_01b3;
const SEGMENT: &str = r"(?:^|[;\n(]|&&|\|\|)\s*(?:(?:then|do|else)\s+)?(?:rtk\s+)?";
const GIT: &str = r"git(?:\s+(?:-C\s+\S+|-c\s+\S+|--no-pager))*\s+";
/// A real log: its ending says so, or it lies in a log folder without an ending of its own (`/var/log/syslog.1`).
const LOG: &str = r#"\.(?:log|jsonl|out|output)\b|[/\s"']logs?/(?:[^\s/]+/)*[^\s/."']+(?:\.(?:\d+|txt))?(?:["'\s]|$)"#;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("hook pattern")
}

static FILE_READ: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(r"{SEGMENT}(?:(?P<all>cat)|head|tail|sed\s+-n)\b(?P<args>[^|;&\n]*)(?P<cut>\|\s*cut\b)?"))
});
static DIFF: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{SEGMENT}(?:{GIT}(?:diff|show)|diff)\b")));
static LISTING: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"{SEGMENT}(?:ls|dir|tree|find|fd|{GIT}(?:log|ls-files|status|blame|rev-list|show-ref|branch|tag)|rg\s+(?:--files|-l)|grep\s+-[A-Za-z]*l)\b"
    ))
});
static NEXT_STEP: LazyLock<Regex> = LazyLock::new(|| re(r"(?:[;\n]|&&|\|\|)\s*\S"));
static OWN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{SEGMENT}(?:\S*[/\\])?(?:wisply|lighting)(?:\.exe)?\b")));
/// Folded even when the agent asks for a part of it.
static LOG_NAME: LazyLock<Regex> = LazyLock::new(|| re(&format!("(?i){LOG}")));
static SSH: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"{SEGMENT}(?:timeout\s+\S+\s+)?ssh\s([^\n]*)")));
static LOGISH: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i){LOG}|\.(?:txt|csv)\b|results\.md")));
static KEPT: LazyLock<Regex> = LazyLock::new(|| re(r"(?:headroom[/\\]+out[/\\]+|\bmore\s+)(hr-[0-9a-f]{10})"));

struct Paths {
    state: PathBuf,
    out: PathBuf,
}

impl Paths {
    fn new(root: &Path) -> Self {
        let state = root.join("headroom");
        Paths { out: state.join("out"), state }
    }
}

pub fn post() {
    let started = Instant::now();
    panic::set_hook(Box::new(|_| {}));
    let root = home();
    if io::stdin().is_terminal() {
        return;
    }
    let Some(input) = take_input(io::stdin(), INPUT_MAX, INPUT_WAIT) else { return };
    let parsed = serde_json::from_slice::<Value>(&input);
    let paths = Paths::new(&root);
    if let Ok(event) = &parsed
        && event["hook_event_name"].as_str().is_some_and(|n| n != "PostToolUse")
    {
        if let Some(answer) = crate::progress::quick(&root, event) {
            let mut out = io::stdout().lock();
            let _ = out.write_all(answer.as_bytes());
            let _ = out.flush();
            return;
        }
        if let Some(no) = crate::rivals::hook(&root, event) {
            let mut out = io::stdout().lock();
            let _ = out.write_all(no.as_bytes());
            let _ = out.flush();
            return;
        }
        let ours = crate::pyramid::event(&root, event);
        if let Some(out) = ours.as_ref().filter(|o| o.wins()) {
            let mut out_lock = io::stdout().lock();
            let _ = out_lock.write_all(out.render().as_bytes());
            let _ = out_lock.flush();
            return;
        }
        let text = crate::startrules::helper(&root, event);
        let told = crate::progress::turn_event(&root, event);
        let text = text
            .or(told)
            .or_else(|| crate::prewarn::hint(&root, event))
            .or_else(|| crate::reads::other_event(&paths.state, event))
            .or_else(|| crate::goalbrake::hint(&root, event))
            .or_else(|| crate::brief::ask(&root, event));
        let text = joined(text, ours.map(|o| o.render()));
        let text = crate::webmark::stop(&root, event).or_else(|| crate::testhint::stop(&root, event)).or(text);
        if let Some(text) = crate::waits::with(&root, event, text) {
            let mut out = io::stdout().lock();
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        }
        return;
    }
    if let Ok(event) = &parsed {
        crate::pyramid::note(&root, event);
        crate::webmark::note(&root, event);
        crate::testhint::note(&root, event);
    }
    if let Ok(event) = &parsed
        && crate::progress::note(&root, event)
    {
        return;
    }
    let editing = parsed.as_ref().is_ok_and(|e| e["tool_name"].as_str().is_some_and(|t| EDIT_TOOLS.contains(&t)));
    if editing && let Ok(event) = &parsed {
        crate::reads::forget(&paths.state, event);
    }
    let test = || parsed.as_ref().ok().and_then(|event| crate::testhint::touched(&root, event));
    if editing && let Some(text) = wisply_think::after_edit(&root, &input) {
        let text = with_line(Some(text).filter(|t| !t.is_empty()), test()).unwrap_or_default();
        let mut out = io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
        return;
    }
    if paths.state.join("off").exists() {
        return;
    }
    let test = test();
    let event = parsed.map_err(|e| format!("hook input is not JSON ({e})"));
    let (reply, kept, entry) = run_event(event, &paths, started, BUDGET);
    if let Some(text) = with_line(reply, test) {
        let mut out = io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }
    if let Some(entry) = entry {
        note(&paths, &entry);
    }
    if kept {
        tidy(&paths);
    }
}

/// The answer after a tool with one more line for the AI.
fn with_line(answer: Option<String>, line: Option<String>) -> Option<String> {
    let Some(line) = line else { return answer };
    let mut full = match answer.as_deref().map(serde_json::from_str::<Value>) {
        Some(Ok(full)) if full.is_object() => full,
        Some(_) => return answer,
        None => json!({}),
    };
    let out = &mut full["hookSpecificOutput"];
    let said = out["additionalContext"].as_str().map_or_else(|| line.clone(), |text| format!("{text}\n\n{line}"));
    out["hookEventName"] = json!("PostToolUse");
    out["additionalContext"] = json!(said);
    Some(full.to_string())
}

/// Two hook texts in one answer: JSON keeps its shape and takes the other as more context.
fn joined(first: Option<String>, more: Option<String>) -> Option<String> {
    let (Some(first), Some(more)) = (&first, &more) else { return first.or(more) };
    let mut parsed = serde_json::from_str::<Value>(first).ok();
    if let Some(context) = parsed.as_mut().and_then(|v| v["hookSpecificOutput"].get_mut("additionalContext"))
        && let Some(text) = context.as_str()
    {
        *context = json!(format!("{text}\n\n{more}"));
        return parsed.map(|v| v.to_string());
    }
    Some(format!("{first}\n\n{more}"))
}

fn take_input(source: impl Read + Send + 'static, max: u64, wait: Duration) -> Option<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut raw = Vec::new();
        let read = source.take(max.saturating_add(1)).read_to_end(&mut raw);
        let _ = tx.send(read.ok().map(|_| raw));
    });
    rx.recv_timeout(wait).ok().flatten().filter(|raw| raw.len() as u64 <= max)
}

#[cfg(test)]
fn run(input: &[u8], paths: &Paths, started: Instant, budget: Duration) -> (Option<String>, bool) {
    let event = serde_json::from_slice::<Value>(input).map_err(|e| format!("hook input is not JSON ({e})"));
    let (reply, kept, entry) = run_event(event, paths, started, budget);
    if let Some(entry) = entry {
        note(paths, &entry);
    }
    (reply, kept)
}

type Done = (Option<String>, bool, Option<Value>);

fn run_event(event: Result<Value, String>, paths: &Paths, started: Instant, budget: Duration) -> Done {
    let event = match event {
        Ok(event) => event,
        Err(why) => return (failed(paths, &why), false, None),
    };
    match panic::catch_unwind(panic::AssertUnwindSafe(|| handle(event, paths, started, budget))) {
        Ok(Ok((reply, entry))) => {
            let kept = reply.is_some();
            (reply, kept, entry)
        }
        Ok(Err(why)) => (failed(paths, &why), false, None),
        Err(_) => (failed(paths, "the hook crashed"), false, None),
    }
}

type Handled = (Option<String>, Option<Value>);

fn handle(mut event: Value, paths: &Paths, started: Instant, budget: Duration) -> Result<Handled, String> {
    let tool = event["tool_name"].as_str().unwrap_or_default().to_owned();
    let tool = tool.as_str();
    let mut entry = Map::new();
    entry.insert("t".into(), json!(unix_ms()));
    entry.insert("sid".into(), event["session_id"].clone());
    entry.insert("tool".into(), json!(tool));
    let picked = spark_picks(tool, &event["tool_response"]);
    let reply = if big::saved(&event) {
        big::reply(&mut event, paths, budget, &mut entry)
    } else if let Some(done) = crate::reads::post_tool(&paths.state, &mut event, &mut entry) {
        Some(done)
    } else if entry.contains_key("act") {
        None
    } else if tool == "Bash" {
        bash(&mut event, paths, budget, &mut entry)?
    } else if TEXT_TOOLS.contains(&tool) {
        text_tool(&mut event, tool, paths, &mut entry)?
    } else {
        let input = event["tool_input"].to_string();
        if let Some(name) = kept_ref(&input) {
            entry.insert("act".into(), json!("reload"));
            entry.insert("ref".into(), json!(name));
            entry.insert("whole".into(), json!(crate::kept::whole(&input)));
        }
        None
    };
    if picked > 0 {
        entry.insert("spark".into(), json!(picked));
        entry.entry("act").or_insert_with(|| json!("spark"));
    }
    if entry.get("act").is_some_and(|a| a == "cut") || (entry.contains_key("focus") && entry.contains_key("ref")) {
        entry.insert("cwd".into(), json!(event["cwd"].as_str().unwrap_or_default()));
        entry.insert("what".into(), json!(crate::kept::what(tool, &event["tool_input"])));
    }
    let entry = entry.contains_key("act").then(|| {
        entry.insert("ms".into(), json!(started.elapsed().as_millis() as u64));
        Value::Object(entry)
    });
    Ok((reply, entry))
}

/// Only Wisply's own output is looked at: a shell command or Wisply's MCP tool.
fn spark_picks(tool: &str, response: &Value) -> usize {
    if tool == "Bash" {
        return response["stdout"].as_str().map_or(0, |out| out.matches(SPARK_MARK).count());
    }
    if tool.starts_with("mcp__") && tool.contains("wisply") {
        return response.to_string().matches(SPARK_MARK).count();
    }
    0
}

fn act(entry: &mut Map<String, Value>, why: &str) -> Result<Option<String>, String> {
    entry.insert("act".into(), json!(why));
    Ok(None)
}

fn bash(
    event: &mut Value,
    paths: &Paths,
    wait: Duration,
    entry: &mut Map<String, Value>,
) -> Result<Option<String>, String> {
    let cmd = event["tool_input"]["command"].as_str().unwrap_or_default();
    let response = &event["tool_response"];
    let Some(stdout) = response.get("stdout").and_then(Value::as_str) else { return act(entry, "shape") };
    let chars = stdout.chars().count();
    entry.insert("in".into(), json!(chars));
    if chars > MIN_CHARS {
        entry.insert("cmd".into(), json!(head::head(cmd)));
    }
    if response.get("isImage").and_then(Value::as_bool) == Some(true) {
        return act(entry, "image");
    }
    if let Some(name) = kept_ref(cmd) {
        entry.insert("ref".into(), json!(name));
        entry.insert("whole".into(), json!(crate::kept::whole(cmd)));
        return act(entry, "reload");
    }
    if let Some((kept, why)) = untouchable(cmd) {
        if chars > MIN_CHARS {
            entry.insert("why".into(), json!(why));
        }
        return act(entry, kept);
    }
    if chars <= MIN_CHARS {
        return act(entry, "small");
    }
    let download = head::head(cmd) == "curl";
    let squeezed = if chars <= INLINE_MAX {
        squeeze_command(stdout, download)
    } else {
        let text = stdout.to_owned();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(squeeze_command(&text, download));
        });
        match rx.recv_timeout(wait) {
            Ok(s) => s,
            Err(RecvTimeoutError::Timeout) => return act(entry, "slow"),
            Err(RecvTimeoutError::Disconnected) => return Err("squeeze crashed".into()),
        }
    };
    match squeezed {
        Ok(s) => cut(event, "Bash", paths, entry, s, chars),
        Err(why) => {
            entry.insert("why".into(), json!(why));
            act(entry, "same")
        }
    }
}

/// Lines around each hit (`-A`, `-B`, `-C`) are the AI's own pick, like `sed -n` in a shell. When they were cut, the
/// file was opened again after 48 to 88 % of the searches, and after 17 to 25 % when they stayed.
fn asked_around(input: &Value) -> bool {
    let lines = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).unwrap_or(0.0);
    ["-A", "-B", "-C", "context"].iter().any(|key| lines(&input[*key]) > 0.0)
}

fn text_tool(
    event: &mut Value,
    tool: &str,
    paths: &Paths,
    entry: &mut Map<String, Value>,
) -> Result<Option<String>, String> {
    let Some(text) = extract(tool, &event["tool_response"]) else { return act(entry, "shape") };
    let chars = text.chars().count();
    entry.insert("in".into(), json!(chars));
    let input = event["tool_input"].to_string();
    if let Some(name) = kept_ref(&input) {
        entry.insert("ref".into(), json!(name));
        entry.insert("whole".into(), json!(crate::kept::whole(&input)));
        return act(entry, "reload");
    }
    if chars <= MIN_CHARS {
        return act(entry, "small");
    }
    let done = if tool == "Grep" && asked_around(&event["tool_input"]) {
        squeeze_command(&text, false).ok()
    } else {
        squeeze_tool(tool, &text)
    };
    let Some(s) = done else { return act(entry, "same") };
    cut(event, tool, paths, entry, s, chars)
}

fn cut(
    event: &mut Value,
    tool: &str,
    paths: &Paths,
    entry: &mut Map<String, Value>,
    mut s: Squeezed,
    chars: usize,
) -> Result<Option<String>, String> {
    let name = kept_name(event, &s.plain);
    let file = paths.out.join(format!("{name}.txt"));
    let bottom = capped(&mut s, event, &name, paths, entry).unwrap_or_default();
    let top = top(&s, &file);
    let small = top.chars().count() + s.chars_out + bottom.chars().count();
    if small >= chars {
        return act(entry, "same");
    }
    entry.insert("out".into(), json!(small));
    entry.insert("kind".into(), json!(if s.json { "json" } else { "log" }));
    entry.insert("ref".into(), json!(name));
    if held(event) {
        return act(entry, "holdout");
    }
    keep(&paths.out, &file, &s.plain).map_err(|e| format!("cannot keep the full output ({e})"))?;
    entry.insert("act".into(), json!("cut"));
    let mut updated = event["tool_response"].take();
    let shown = top + &s.body + &bottom;
    if tool == "Bash" {
        updated["stdout"] = Value::String(shown);
    } else {
        apply(tool, &mut updated, &shown);
    }
    Ok(Some(answer(updated)))
}

fn kept_name(event: &Value, plain: &str) -> String {
    format!("hr-{:010x}", quick(&[event["tool_use_id"].as_str().unwrap_or_default(), plain]) >> 24)
}

/// Caps a short form that is still long to the parts that fit the call. The answer is its last line: how to get the
/// rest.
fn capped(
    s: &mut Squeezed,
    event: &Value,
    name: &str,
    paths: &Paths,
    entry: &mut Map<String, Value>,
) -> Option<String> {
    let cap = crate::kept::cap(crate::kept::level(&paths.state))?;
    let intent = crate::kept::intent(event["tool_name"].as_str().unwrap_or_default(), &event["tool_input"]);
    let f = focus(&s.body, &intent, cap)?;
    entry.insert("focus".into(), json!(f.hits));
    (s.body, s.lines_out, s.chars_out) = (f.body, f.lines_out, f.chars_out);
    Some(rest_hint(name, &intent))
}

fn top(s: &Squeezed, file: &Path) -> String {
    format!(
        "wisply squeezed {} lines (~{} tokens) to {} lines (~{} tokens), all of it: {}\n",
        commas(s.lines_in),
        commas(s.chars_in / 4),
        s.lines_out,
        commas(s.chars_out / 4),
        slashed(file),
    )
}

/// The tool's result with its new text. A result Claude Code saved to a file names that file, and as long as it does,
/// the model sees 2 KB of any text the hook gives back.
pub fn answer(mut updated: Value) -> String {
    if let Some(result) = updated.as_object_mut() {
        result.retain(|key, _| !key.starts_with("persistedOutput"));
    }
    json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "updatedToolOutput": updated}}).to_string()
}

/// Every tenth session gets its outputs whole, to compare the same work with and without the cuts.
pub fn held(event: &Value) -> bool {
    fnv(&[event["session_id"].as_str().unwrap_or_default()]).is_multiple_of(HOLDOUT_EVERY)
}

/// The last line of a capped output: how to get the rest without reading it all.
fn rest_hint(name: &str, intent: &str) -> String {
    let words: Vec<String> = terms(intent).into_iter().take(3).collect();
    let grep = if words.is_empty() { "error".to_string() } else { words.join("|") };
    format!(
        "\nwisply capped this to the parts that fit the call; the rest: wisply more {name} --grep \"{grep}\" or wisply more --search \"words\""
    )
}

fn keep(dir: &Path, file: &Path, text: &str) -> io::Result<()> {
    match fs::write(file, text) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(dir)?;
            fs::write(file, text)
        }
        other => other,
    }
}

/// The act of a command whose output stays whole, with the reason `wisply insight` shows for it.
fn untouchable(cmd: &str) -> Option<(&'static str, &'static str)> {
    if OWN.is_match(cmd) {
        return Some(("own", "Wisply's own answer"));
    }
    exact(cmd).or_else(|| remote(cmd)).map(|why| ("exact", why))
}

fn exact(cmd: &str) -> Option<&'static str> {
    if DIFF.is_match(cmd) {
        Some("diff")
    } else if LISTING.is_match(cmd) {
        Some("listing")
    } else if FILE_READ.captures_iter(cmd).any(|c| read_whole(&c)) {
        Some("file read")
    } else {
        None
    }
}

/// More steps follow the first one that shows a text. What they print stands at the end of the output.
fn goes_on(cmd: &str) -> bool {
    let texts = [&FILE_READ, &DIFF, &LISTING].into_iter().filter_map(|shows| shows.find(cmd));
    texts.map(|text| text.end()).min().is_some_and(|end| NEXT_STEP.is_match(&cmd[end..]))
}

/// `ssh host "cat f"`: a quote stands before the command of the other computer, so it is judged from there on.
fn remote(cmd: &str) -> Option<&'static str> {
    let mut lines = SSH.captures_iter(cmd).filter_map(|c| c.get(1)).map(|rest| rest.as_str());
    lines.find_map(|line| line.match_indices(['"', '\'']).find_map(|(at, _)| exact(&line[at + 1..])))
}

/// A file the agent reads line by line. A part it picks itself (`head`, `tail`, `sed -n`, `| cut`) stays whole
/// for texts and tables too, only a real log is folded then.
fn read_whole(read: &Captures) -> bool {
    let picked = read.name("all").is_none() || read.name("cut").is_some();
    let args = &read["args"];
    !LOGISH.is_match(args) || picked && !LOG_NAME.is_match(args)
}

/// What follows `cat`, `head`, `tail` or `sed -n` in each step of a shell line.
pub fn file_reads(cmd: &str) -> impl Iterator<Item = &str> {
    FILE_READ.captures_iter(cmd).filter_map(|c| c.name("args")).map(|args| args.as_str())
}

fn kept_ref(text: &str) -> Option<String> {
    KEPT.captures(text).map(|c| c[1].to_string())
}

fn failed(paths: &Paths, why: &str) -> Option<String> {
    let now = unix_ms() / 1000;
    let file = paths.state.join("errors.txt");
    let mut times: Vec<u64> = fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().parse().ok())
        .filter(|t| now.saturating_sub(*t) < ERRORS_WINDOW_S)
        .collect();
    times.push(now);
    let _ = fs::create_dir_all(&paths.state);
    let _ = fs::write(&file, times.iter().map(u64::to_string).collect::<Vec<_>>().join("\n") + "\n");
    note(paths, &json!({"t": unix_ms(), "act": "error", "why": why}));
    if times.len() < ERRORS_MAX {
        return None;
    }
    let off = paths.state.join("off");
    let _ = fs::write(&off, format!("{why}\n"));
    let message = format!(
        "Wisply stopped squeezing tool outputs after {ERRORS_MAX} errors in {} minutes (last: {why}). Outputs come through in full now; delete {} to turn it back on.",
        ERRORS_WINDOW_S / 60,
        slashed(&off)
    );
    Some(json!({ "systemMessage": message }).to_string())
}

fn open_log(paths: &Paths, file: &Path) -> Option<fs::File> {
    let open = || OpenOptions::new().create(true).append(true).open(file);
    match open() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir_all(&paths.state).ok()?;
            open().ok()
        }
        other => other.ok(),
    }
}

fn note(paths: &Paths, entry: &Value) {
    let file = paths.state.join("log.jsonl");
    let Some(mut f) = open_log(paths, &file) else { return };
    let line = format!("{entry}\n");
    if f.metadata().is_ok_and(|m| m.len() > LOG_MAX) {
        drop(f);
        let _ = fs::rename(&file, paths.state.join("log.1.jsonl"));
        let Some(fresh) = open_log(paths, &file) else { return };
        f = fresh;
    }
    let _ = f.write_all(line.as_bytes());
}

fn tidy(paths: &Paths) {
    let mark = paths.state.join("tidied");
    let recent = fs::metadata(&mark).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    if recent.is_some_and(|age| age < TIDY_EVERY) {
        return;
    }
    let _ = fs::create_dir_all(&paths.state);
    let _ = fs::write(&mark, b"");
    crate::kept::brake(&paths.state);
    let Ok(dir) = fs::read_dir(&paths.out) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = dir
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("hr-"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    files.sort_by_key(|f| Reverse(f.0));
    let mut total = 0;
    for (when, size, path) in files {
        total += size;
        if total > KEEP_BYTES || when.elapsed().is_ok_and(|age| age > KEEP_FOR) {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn fnv(parts: &[&str]) -> u64 {
    let mut h = FNV_START;
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            h = (h ^ 0xff).wrapping_mul(FNV_PRIME);
        }
        for b in part.bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(FNV_PRIME);
        }
    }
    h
}

pub fn quick(parts: &[&str]) -> u64 {
    let mut h = FNV_START;
    for part in parts {
        let (words, tail) = part.as_bytes().as_chunks::<8>();
        for w in words {
            h = (h ^ u64::from_le_bytes(*w)).wrapping_mul(MIX);
            h ^= h >> 29;
        }
        let rest = tail.iter().enumerate().fold(part.len() as u64, |a, (i, &b)| a ^ (u64::from(b) << (8 * i)));
        h = (h ^ rest).wrapping_mul(MIX);
        h ^= h >> 32;
    }
    h.wrapping_mul(MIX) ^ (h >> 29)
}

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[path = "hook/big.rs"]
mod big;
#[path = "hook/head.rs"]
mod head;

#[cfg(test)]
#[path = "hook/tools.rs"]
mod tools;

#[cfg(test)]
#[path = "hook/tests.rs"]
mod tests;
