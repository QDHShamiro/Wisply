use crate::junk::{self, Junk};
use crate::readstate::{Seen, Table, append, load, normal, now_s, record, stat, state_file, valid};
use crate::readview::{BIG_LINES, cut_view, fit_view, json_like, json_view, stays_whole};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MIN_STUB_CHARS: usize = 600;
const BIG_CHARS: usize = 12_000;
const JUNK_CHARS: usize = 2_000;
/// Writing a smaller file again costs less than the hint that says so.
const WRITE_HINT_BYTES: u64 = 1_500;
const GARBLED_SAMPLE: usize = 4_000;

static CAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*(?:rtk\s+)?cat\s+(?:-n\s+)?("[^"]+"|'[^']+'|[^\s|;&<>$`*?()"']+)\s*$"#).expect("cat pattern")
});
static MSYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^/([a-zA-Z])/(.*)$").expect("msys pattern"));
static CD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:^|[;&\n])\s*cd\s+("[^"]+"|'[^']+'|[^\s;&|]+)"#).expect("cd pattern"));
static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""[^"]+"|'[^']+'|[^\s"'<>]+"#).expect("shell word pattern"));

fn off(state: &Path) -> bool {
    state.join("reads-off").exists()
}

fn junk_off(state: &Path) -> bool {
    state.join("junk-off").exists()
}

fn named<'a>(event: &'a Value, key: &str) -> Option<&'a str> {
    event[key].as_str().filter(|s| !s.is_empty())
}

fn table_file(state: &Path, event: &Value) -> Option<PathBuf> {
    Some(state_file(state, named(event, "session_id")?, named(event, "agent_id")))
}

/// Who reads: its own table, and what it may get instead of the text.
struct Reader {
    table: PathBuf,
    /// False for a subagent that only names its type: its table may hold what another thread has read.
    stubs: bool,
    held: bool,
}

impl Reader {
    fn of(state: &Path, event: &Value) -> Option<Self> {
        let stubs = named(event, "agent_id").is_some() || named(event, "agent_type").is_none();
        Some(Reader { table: table_file(state, event)?, stubs, held: crate::hook::held(event) })
    }
}

fn edited_path(event: &Value) -> Option<&str> {
    let input = &event["tool_input"];
    input["file_path"].as_str().or_else(|| input["notebook_path"].as_str())
}

pub fn forget(state: &Path, event: &Value) {
    let (Some(table), Some(path)) = (table_file(state, event), edited_path(event)) else { return };
    let path = normal(path);
    if valid(&path) {
        append(&table, &[format!("E\t{path}")]);
    }
}

pub fn other_event(state: &Path, event: &Value) -> Option<String> {
    let file = table_file(state, event)?;
    match event["hook_event_name"].as_str()? {
        "PreCompact" => {
            if file.exists() {
                append(&file, &["C".to_string()]);
            }
            None
        }
        "PreToolUse" if event["tool_name"].as_str() == Some("Write") && !off(state) => {
            let raw = event["tool_input"]["file_path"].as_str()?;
            if !fs::metadata(raw).is_ok_and(|m| m.is_file() && m.len() >= WRITE_HINT_BYTES) {
                return None;
            }
            let path = normal(raw);
            let table = load(&file);
            let known = table.edited.contains(&path) || table.seen.keys().any(|k| k.0 == path);
            if !known || table.told {
                return None;
            }
            append(&file, &["T".to_string()]);
            let text = format!(
                "wisply: {} exists and you know it. Edit sends only the changed lines, Write the whole file again.",
                file_name(raw)
            );
            Some(json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": text}}).to_string())
        }
        _ => None,
    }
}

enum Verdict {
    Pass,
    Stub(String, String),
    Cut(String, String),
    /// The parts of a handwritten file that fit the task.
    Fit(String, String),
    Junk(String, Option<String>),
    /// The first look at a file since its text was cut, with the name of that text and whether all of it was read.
    Back(String, bool),
}

struct View<'a> {
    state: &'a Path,
    who: &'a Reader,
    event: &'a Value,
    path: &'a str,
    start: u64,
    count: u64,
    content: &'a str,
    whole: bool,
    asked: bool,
    total: u64,
    /// Too long for one answer: the agent gets a page of it, so the next look at it is no repeat.
    paged: bool,
}

fn quick_hash(content: &str) -> u64 {
    crate::hook::quick(&[content]) ^ content.len() as u64
}

fn keep(state: &Path, path: &str, content: &str) -> Option<String> {
    let name = format!("hr-{:010x}", crate::hook::quick(&[path, content]) >> 24);
    let dir = state.join("out");
    let file = dir.join(format!("{name}.txt"));
    if !file.exists() {
        let _ = fs::create_dir_all(&dir);
        fs::write(&file, content).ok()?;
    }
    Some(name)
}

fn ago(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs} s"),
        60..=3599 => format!("{} min", secs / 60),
        _ => format!("{} h", secs / 3600),
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn garbled(content: &str) -> bool {
    content
        .chars()
        .take(GARBLED_SAMPLE)
        .any(|c| c == char::REPLACEMENT_CHARACTER || (c.is_control() && !c.is_whitespace()))
}

fn no_text(path: &str, kind: Junk, size: u64) -> String {
    let name = file_name(path);
    let list = junk::inside(path).map(|tool| format!(" Its file list: {tool} {name}")).unwrap_or_default();
    format!("[wisply] {name} is {} ({}) - nothing to read as text.{list}", kind.what(), junk::size(size))
}

fn rarely_read(v: &View, kind: Junk, name: &str) -> String {
    let tokens = v.content.len() / 4;
    let (lines, back) = if v.total > v.count {
        (format!("{} lines, its first {} are ~{tokens} tokens", v.total, v.count), "Those lines")
    } else {
        (format!("{} lines, ~{tokens} tokens", v.count), "Whole text")
    };
    format!(
        "[wisply] {} is {} ({lines}), rarely worth reading whole. For one part: Read with offset/limit or Grep. {back}: Read it again, or wisply more {name}.",
        file_name(v.path),
        kind.what()
    )
}

fn junk_kind(v: &View, size: u64) -> Result<Option<Junk>, Verdict> {
    if !v.asked || v.content.len() <= JUNK_CHARS || junk_off(v.state) {
        return Ok(None);
    }
    match junk::of(v.path) {
        Some(kind) if kind.text() => Ok(Some(kind)),
        Some(kind) if garbled(v.content) => Err(Verdict::Junk(no_text(v.path, kind, size), None)),
        _ => Ok(None),
    }
}

fn decide(v: &View) -> Verdict {
    let Some((size, mtime)) = stat(v.path) else { return Verdict::Pass };
    let path = normal(v.path);
    if !valid(&path) {
        return Verdict::Pass;
    }
    let kind = match junk_kind(v, size) {
        Ok(kind) => kind,
        Err(replaced) => return replaced,
    };
    let table = load(&v.who.table);
    match (judge(v, &path, &table, (size, mtime), kind), table.kept.get(&path)) {
        (Verdict::Pass, Some(name)) => back(&v.who.table, &path, name, v.asked),
        (verdict, _) => verdict,
    }
}

fn back(file: &Path, path: &str, name: &str, whole: bool) -> Verdict {
    append(file, &[format!("K\t{path}")]);
    Verdict::Back(name.to_string(), whole)
}

fn judge(v: &View, path: &str, table: &Table, (size, mtime): (u64, u64), kind: Option<Junk>) -> Verdict {
    let hash = quick_hash(v.content);
    let file = &v.who.table;
    let key = (path.to_string(), v.start, v.count);
    let now = now_s();
    let fresh = |cut: bool, at: u64| Seen { size, mtime, hash, at, cut };
    if let Some(seen) = table.seen.get(&key)
        && seen.hash == hash
        && seen.size == size
        && seen.mtime == mtime
    {
        if seen.cut {
            append(file, &[record(path, v.start, v.count, &fresh(false, now))]);
            // A part of it may have been read in between, which took the note of the cut away.
            let name = if v.whole && !v.paged { keep(v.state, path, v.content) } else { None };
            return name.map_or(Verdict::Pass, |name| back(file, path, &name, true));
        }
        if !v.who.stubs || v.content.len() < MIN_STUB_CHARS {
            return Verdict::Pass;
        }
        let Some(name) = keep(v.state, path, v.content) else { return Verdict::Pass };
        let last = v.start + v.count.saturating_sub(1);
        let text = format!(
            "[wisply] unchanged since your read {} ago, lines {}-{}; wisply more {name} for the text",
            ago(now.saturating_sub(seen.at)),
            v.start,
            last
        );
        return Verdict::Stub(text, name);
    }
    let untouched = !table.edited.contains(path);
    if let Some(kind) = kind.filter(|_| untouched)
        && let Some(name) = keep(v.state, path, v.content)
    {
        append(file, &[record(path, v.start, v.count, &fresh(true, now))]);
        return Verdict::Junk(rarely_read(v, kind, &name), Some(name));
    }
    let view = if untouched { big_view(v, path).or_else(|| fitting(v, path)) } else { None };
    if let Some((verdict, name)) = view {
        let mut rows = vec![record(path, v.start, v.count, &fresh(!v.who.held, now))];
        rows.extend((!v.who.held).then(|| format!("K\t{path}\t{name}")));
        append(file, &rows);
        return verdict;
    }
    append(file, &[record(path, v.start, v.count, &fresh(v.paged, now))]);
    Verdict::Pass
}

/// A big whole file: JSON keeps its errors and outliers, a log or a generated file its top, outline and end.
fn big_view(v: &View, path: &str) -> Option<(Verdict, String)> {
    let json = json_like(v.content);
    if !v.whole || v.content.len() <= BIG_CHARS || !(json || v.count as usize >= BIG_LINES) {
        return None;
    }
    let whole = stays_whole(path, v.content);
    if whole && !json {
        return None;
    }
    let name = keep(v.state, path, v.content)?;
    let view = json.then(|| json_view(v.content, &name)).flatten();
    let view = view.or_else(|| if whole { None } else { cut_view(v.content, &name) })?;
    Some((Verdict::Cut(view, name.clone()), name))
}

/// A big handwritten file: the parts that fit the task, as long as the agents get along with them.
fn fitting(v: &View, path: &str) -> Option<(Verdict, String)> {
    if !v.whole || v.paged || json_like(v.content) || !stays_whole(path, v.content) {
        return None;
    }
    let cap = crate::kept::fit_cap(v.state).filter(|cap| v.content.len() > *cap)?;
    let words = crate::aim::words(v.event)?;
    let name = keep(v.state, path, v.content)?;
    let view = fit_view(v.content, &words, cap, &name, v.event["tool_name"] == "Read")?;
    Some((Verdict::Fit(view, name.clone()), name))
}

pub fn post_tool(state: &Path, event: &mut Value, entry: &mut Map<String, Value>) -> Option<String> {
    if off(state) {
        return None;
    }
    let who = Reader::of(state, event)?;
    let tool = event["tool_name"].as_str()?.to_string();
    let (replacement, chars, kind) = match tool.as_str() {
        "Read" => (read(state, event, &who)?, event["tool_response"]["file"]["content"].as_str()?.len(), "read"),
        "Bash" => {
            let done = bash(state, event, &who).or_else(|| again(&who, &shown(event)))?;
            (done, event["tool_response"]["stdout"].as_str()?.len(), "view")
        }
        "Grep" => {
            (again(&who, &searched(event))?, event["tool_response"]["content"].as_str().map_or(0, str::len), "view")
        }
        _ => return None,
    };
    let kind = if matches!(replacement, Verdict::Fit(..)) { "fit" } else { kind };
    let (text, name, act) = match replacement {
        Verdict::Stub(t, n) => (t, Some(n), "stub"),
        Verdict::Cut(t, n) | Verdict::Fit(t, n) => (t, Some(n), if who.held { "holdout" } else { "cut" }),
        Verdict::Junk(t, n) => (t, n, "junk"),
        Verdict::Back(n, whole) => {
            entry.insert("act".into(), json!("reload"));
            entry.insert("in".into(), json!(chars));
            entry.insert("ref".into(), json!(n));
            entry.insert("whole".into(), json!(whole));
            return None;
        }
        Verdict::Pass => return None,
    };
    entry.insert("act".into(), json!(act));
    entry.insert("kind".into(), json!(kind));
    entry.insert("in".into(), json!(chars));
    entry.insert("out".into(), json!(text.len()));
    if let Some(name) = name {
        entry.insert("ref".into(), json!(name));
    }
    if act == "holdout" {
        return None;
    }
    let mut updated = event["tool_response"].take();
    if tool == "Read" {
        updated["file"]["content"] = Value::String(text.clone());
        updated["file"]["numLines"] = json!(text.lines().count());
    } else {
        updated["stdout"] = Value::String(text);
    }
    Some(crate::hook::answer(updated))
}

fn read(state: &Path, event: &Value, who: &Reader) -> Option<Verdict> {
    let resp = &event["tool_response"];
    if resp["type"].as_str() != Some("text") {
        return None;
    }
    let file = resp.get("file")?;
    let content = file["content"].as_str()?;
    let path = file["filePath"].as_str().or_else(|| event["tool_input"]["file_path"].as_str())?;
    let (start, count) = (file["startLine"].as_u64()?, file["numLines"].as_u64()?);
    let ranged = !event["tool_input"]["offset"].is_null() || !event["tool_input"]["limit"].is_null();
    let total = file["totalLines"].as_u64().unwrap_or(count);
    let asked = !ranged && start == 1;
    let whole = asked && total == count;
    Some(decide(&View { state, who, event, path, start, count, content, whole, asked, total, paged: false }))
}

fn resolve(token: &str, cwd: &str) -> String {
    let bare = token.trim_matches(['"', '\'']);
    let bare = match MSYS.captures(bare) {
        Some(c) if cfg!(windows) => format!("{}:/{}", &c[1], &c[2]),
        _ => bare.to_string(),
    };
    let absolute = Path::new(&bare).is_absolute() || bare.starts_with('/');
    if absolute || cwd.is_empty() { bare } else { format!("{}/{bare}", cwd.trim_end_matches(['/', '\\'])) }
}

/// The files a shell line shows with `cat`, `head`, `tail` or `sed -n`, as the read table names them.
fn shown(event: &Value) -> Vec<String> {
    let cwd = event["cwd"].as_str().unwrap_or_default();
    let cmd = event["tool_input"]["command"].as_str().unwrap_or_default();
    let dir = CD.captures(cmd).map_or_else(|| cwd.to_string(), |c| resolve(&c[1], cwd));
    crate::hook::file_reads(cmd)
        .flat_map(|args| WORD.find_iter(args))
        .map(|word| normal(&resolve(word.as_str(), &dir)))
        .collect()
}

fn searched(event: &Value) -> Vec<String> {
    let cwd = event["cwd"].as_str().unwrap_or_default();
    event["tool_input"]["path"].as_str().map(|p| normal(&resolve(p, cwd))).into_iter().collect()
}

/// A look at a file whose text was cut: the agent needed more of it, as with `wisply more`.
fn again(who: &Reader, paths: &[String]) -> Option<Verdict> {
    if paths.is_empty() {
        return None;
    }
    let table = load(&who.table);
    paths.iter().find_map(|path| Some(back(&who.table, path, table.kept.get(path)?, false)))
}

fn bash(state: &Path, event: &Value, who: &Reader) -> Option<Verdict> {
    let cmd = event["tool_input"]["command"].as_str()?;
    let token = CAT.captures(cmd)?.get(1)?.as_str().to_string();
    let stdout = event["tool_response"]["stdout"].as_str()?;
    if event["tool_response"]["isImage"].as_bool() == Some(true) || stdout.is_empty() {
        return None;
    }
    let path = resolve(&token, event["cwd"].as_str().unwrap_or_default());
    let (count, paged) = (stdout.lines().count() as u64, event["tool_response"]["persistedOutputPath"].is_string());
    let (path, start, content, total) = (path.as_str(), 1, stdout, count);
    Some(decide(&View { state, who, event, path, start, count, content, whole: true, asked: true, total, paged }))
}

#[cfg(test)]
#[path = "reads/tests.rs"]
mod tests;
