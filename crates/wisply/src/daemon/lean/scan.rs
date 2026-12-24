use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, DirEntry, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use serde_json::Value;
use wisply_core::{entry_meta, stamp_of, stamp_secs};
use wisply_memory::{raw_rows, side_row};

use super::cache::{Cache, Stamp};

pub const WINDOW_DAYS: u64 = 14;
pub const DAY: u64 = 86_400;
pub const FAMILIES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];
pub const OTHER: usize = FAMILIES.len();
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const NO_EFFORT: usize = EFFORTS.len();
const WORKERS: usize = 4;
const MCP_PREFIX: &str = "mcp__";
const NAME_MAX: usize = 80;
const STAMP_LEN: usize = 19;
const COMMAND_OPEN: &str = "<command-name>";
const COMMAND_CLOSE: &str = "</command-name>";
const SIDECHAIN: &str = "\"isSidechain\":true";
const ASSISTANT: &str = "\"type\":\"assistant\"";
const TOOL_USE: &str = "\"type\":\"tool_use\"";
const SNAPSHOT: &str = "\"prompt_snapshot\"";
const USER_ROW: &str = "\"type\":\"user\",\"message\":{";
const SUMMARY: &str = "\"isCompactSummary\":true";
/// Bytes at each end of a long row that hold its own fields.
const EDGE: usize = 4096;
const HEADLESS: &str = "sdk-cli";
/// `<chat>/subagents/...` holds the transcripts of the helpers of `<chat>.jsonl`.
const HELPERS: &str = "subagents";
const HELPER_DEPTH: usize = 3;
const DEFAULT_KIND: &str = "general-purpose";
const MARKS: [&str; 7] = [
    "compact_boundary",
    SUMMARY,
    "skill_listing",
    "deferred_tools_delta",
    "mcp_instructions_delta",
    "invoked_skills",
    "agent_listing_delta",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Req {
    pub t: u64,
    pub ctx: u64,
    pub read: u64,
    pub w5: u64,
    pub w1h: u64,
    pub inp: u64,
    pub out: u64,
    pub think: u64,
    pub family: usize,
    pub effort: usize,
    pub compacted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub name: String,
    pub chars: u64,
    pub described: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compaction {
    pub auto: bool,
    pub pre: u64,
    pub ctx: u64,
    pub read: u64,
    pub summary: u64,
    pub family: usize,
    pub skills: Vec<(String, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub secs: u64,
    pub reqs: Vec<Req>,
    pub listing: Vec<Listed>,
    pub skills_used: BTreeMap<String, u64>,
    pub servers_used: BTreeMap<String, u64>,
    pub tools_used: BTreeMap<String, u64>,
    pub server_chars: BTreeMap<String, u64>,
    /// Size of the text of each built-in tool in the tool list.
    pub tool_chars: BTreeMap<String, u64>,
    pub kinds_used: BTreeMap<String, u64>,
    pub kind_chars: BTreeMap<String, u64>,
    /// Started by a script (`claude -p`), not a chat of the user.
    pub headless: bool,
    pub models: BTreeMap<String, String>,
    pub compactions: Vec<Compaction>,
    /// The helpers this chat started; filled when the transcripts are put together, not cached here.
    pub helpers: Vec<Helper>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Helper {
    pub reqs: Vec<Req>,
    pub compactions: Vec<Compaction>,
}

impl Session {
    /// What a helper of this chat used was used; its requests stay apart from this chat's.
    fn add_helper(&mut self, helper: Session) {
        self.helpers.push(Helper { reqs: helper.reqs, compactions: helper.compactions });
        let pairs = [
            (&mut self.skills_used, helper.skills_used),
            (&mut self.servers_used, helper.servers_used),
            (&mut self.tools_used, helper.tools_used),
            (&mut self.kinds_used, helper.kinds_used),
        ];
        for (into, from) in pairs {
            for (name, n) in from {
                *into.entry(name).or_default() += n;
            }
        }
    }
}

pub fn family(model: &str) -> usize {
    FAMILIES.iter().position(|f| model.contains(f)).unwrap_or(OTHER)
}

pub fn effort(word: &str) -> usize {
    EFFORTS.iter().position(|e| *e == word).unwrap_or(NO_EFFORT)
}

pub fn stamp(text: &str) -> u64 {
    let head: String = text.chars().take(STAMP_LEN).collect();
    stamp_secs(&head).and_then(|s| u64::try_from(s).ok()).unwrap_or(0)
}

fn number(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

fn strings<'a>(a: &'a Value, key: &str) -> impl Iterator<Item = &'a str> {
    a.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

fn mcp_server(tool: &str) -> Option<&str> {
    tool.strip_prefix(MCP_PREFIX)?.split("__").next().filter(|s| !s.is_empty())
}

fn normalized(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

pub fn listing(content: &str, names: &[&str]) -> Vec<Listed> {
    let mut found: Vec<Listed> = Vec::new();
    for line in content.lines() {
        let chars = line.chars().count() as u64 + 1;
        let entry = line.strip_prefix("- ").map(|rest| match rest.split_once(": ") {
            Some((head, _)) => (head, true),
            None => (rest, false),
        });
        let named = entry.map(|(head, described)| {
            let name = if head.ends_with(')') { head.split_once(" (").map_or(head, |(n, _)| n) } else { head };
            (name, described)
        });
        match named.filter(|(name, _)| names.is_empty() || names.contains(name)) {
            Some((name, described)) => found.push(Listed { name: name.to_string(), chars, described }),
            None => {
                if let Some(last) = found.last_mut() {
                    last.chars += chars;
                }
            }
        }
    }
    found
}

fn command_names(line: &str, used: &mut BTreeMap<String, u64>) {
    let mut rest = line;
    while let Some(start) = rest.find(COMMAND_OPEN) {
        rest = &rest[start + COMMAND_OPEN.len()..];
        let Some(end) = rest.find(COMMAND_CLOSE) else { return };
        let name = rest[..end].trim().trim_start_matches('/');
        if !name.is_empty() && name.len() < NAME_MAX && !name.contains(char::is_whitespace) {
            *used.entry(name.to_string()).or_default() += 1;
        }
        rest = &rest[end..];
    }
}

#[derive(Default)]
struct Live {
    tools: HashMap<String, HashMap<String, u64>>,
    notes: HashMap<String, u64>,
    peak: BTreeMap<String, u64>,
}

impl Live {
    fn tools(&mut self, a: &Value) {
        for name in strings(a, "removedNames") {
            if let Some(set) = mcp_server(name).and_then(|s| self.tools.get_mut(s)) {
                set.remove(name);
            }
        }
        for name in strings(a, "addedNames") {
            if let Some(server) = mcp_server(name) {
                let chars = name.chars().count() as u64 + 1;
                self.tools.entry(server.to_string()).or_default().insert(name.to_string(), chars);
            }
        }
        self.mark();
    }

    fn notes(&mut self, a: &Value) {
        for name in strings(a, "removedNames") {
            self.notes.remove(&normalized(name));
        }
        for (name, block) in strings(a, "addedNames").zip(strings(a, "addedBlocks")) {
            self.notes.insert(normalized(name), block.chars().count() as u64);
        }
        self.mark();
    }

    fn mark(&mut self) {
        let servers: Vec<&String> = self.tools.keys().chain(self.notes.keys()).collect();
        for server in servers {
            let now = self.tools.get(server).map_or(0, |set| set.values().sum::<u64>())
                + self.notes.get(server).copied().unwrap_or(0);
            let slot = self.peak.entry(server.clone()).or_default();
            *slot = (*slot).max(now);
        }
    }
}

struct Reader {
    session: Session,
    seen: HashMap<String, usize>,
    open: Option<Compaction>,
    live: Live,
    helper: bool,
}

impl Reader {
    fn tool_uses(&mut self, message: &Value) {
        let blocks = message.get("content").and_then(Value::as_array).into_iter().flatten();
        for block in blocks.filter(|b| text(b, "type") == "tool_use") {
            let name = text(block, "name");
            match mcp_server(name) {
                Some(server) => *self.session.servers_used.entry(server.to_string()).or_default() += 1,
                None => *self.session.tools_used.entry(name.to_string()).or_default() += 1,
            }
            let skill = block.get("input").map_or("", |i| text(i, "skill"));
            if matches!(name, "Agent" | "Task") {
                let kind = block.get("input").map_or("", |i| text(i, "subagent_type"));
                let kind = if kind.is_empty() { DEFAULT_KIND } else { kind };
                *self.session.kinds_used.entry(kind.to_string()).or_default() += 1;
            }
            if name == "Skill" && !skill.is_empty() {
                *self.session.skills_used.entry(skill.to_string()).or_default() += 1;
            }
        }
    }

    /// The first list counts: Claude Code sends the same one again after every compact.
    fn tool_list(&mut self, a: &Value) {
        for tool in a.get("tools").and_then(Value::as_array).into_iter().flatten() {
            let name = text(tool, "name");
            if name.is_empty() || mcp_server(name).is_some() || tool.get("server").is_some() {
                continue;
            }
            let schema = tool.get("schema").map_or(0, |s| s.to_string().chars().count());
            let chars = name.chars().count() + text(tool, "description").chars().count() + schema;
            self.session.tool_chars.entry(name.to_string()).or_insert(chars as u64);
        }
    }

    fn kind_list(&mut self, a: &Value) {
        for (name, line) in strings(a, "addedTypes").zip(strings(a, "addedLines")) {
            self.session.kind_chars.insert(name.to_string(), line.chars().count() as u64 + 1);
        }
    }

    fn assistant(&mut self, entry: &Value) {
        let Some(message) = entry.get("message") else { return };
        self.tool_uses(message);
        self.session.headless |= text(entry, "entrypoint") == HEADLESS;
        let (id, Some(usage)) = (text(message, "id"), message.get("usage")) else { return };
        let out = number(usage, "output_tokens");
        let think = usage.get("output_tokens_details").map_or(0, |d| number(d, "thinking_tokens"));
        if let Some(at) = self.seen.get(id) {
            let req = &mut self.session.reqs[*at];
            req.out = req.out.max(out);
            req.think = req.think.max(think);
            return;
        }
        let (read, write) = (number(usage, "cache_read_input_tokens"), number(usage, "cache_creation_input_tokens"));
        let split = usage.get("cache_creation");
        let w5 = split.map_or(0, |c| number(c, "ephemeral_5m_input_tokens"));
        let w1h = split.map_or(0, |c| number(c, "ephemeral_1h_input_tokens"));
        let w1h = if w5 + w1h == 0 { write } else { w1h };
        let inp = number(usage, "input_tokens");
        let ctx = inp + read + write;
        if id.is_empty() || ctx == 0 {
            return;
        }
        let model = text(message, "model");
        let family = family(model);
        if let Some(name) = FAMILIES.get(family) {
            self.session.models.insert((*name).to_string(), model.to_string());
        }
        let compacted = self.open.is_some();
        if let Some(mut done) = self.open.take() {
            (done.ctx, done.read, done.family) = (ctx, read, family);
            self.session.compactions.push(done);
        }
        self.seen.insert(id.to_string(), self.session.reqs.len());
        self.session.reqs.push(Req {
            t: stamp(text(entry, "timestamp")),
            ctx,
            read,
            w5,
            w1h,
            inp,
            out,
            think,
            family,
            effort: effort(text(entry, "effort")),
            compacted,
        });
    }

    fn attachment(&mut self, a: &Value) {
        match text(a, "type") {
            "deferred_tools_delta" => self.live.tools(a),
            "mcp_instructions_delta" => self.live.notes(a),
            "prompt_snapshot" => self.tool_list(a),
            "agent_listing_delta" => self.kind_list(a),
            "skill_listing" => {
                let names: Vec<&str> = strings(a, "names").collect();
                let found = listing(text(a, "content"), &names);
                if found.len() >= self.session.listing.len() {
                    self.session.listing = found;
                }
            }
            "invoked_skills" => {
                let Some(open) = self.open.as_mut() else { return };
                for skill in a.get("skills").and_then(Value::as_array).into_iter().flatten() {
                    open.skills.push((text(skill, "name").to_string(), text(skill, "content").chars().count() as u64));
                }
            }
            _ => {}
        }
    }

    /// A long row of the user is tool output or a pasted text: only its ends are looked at, unless it is a summary.
    fn row(&mut self, raw: &[u8]) {
        if raw.len() > 2 * EDGE {
            let head = String::from_utf8_lossy(&raw[..EDGE]);
            let tail = String::from_utf8_lossy(&raw[raw.len() - EDGE..]);
            if head.contains(USER_ROW) && !head.contains(SUMMARY) && !tail.contains(SUMMARY) {
                if !self.helper && !side_row(raw) {
                    command_names(&head, &mut self.session.skills_used);
                }
                return;
            }
        }
        if let Ok(line) = std::str::from_utf8(raw) {
            self.line(line);
        }
    }

    fn line(&mut self, line: &str) {
        let said = line.contains(ASSISTANT);
        if line.contains(SIDECHAIN) && !self.helper {
            if said
                && line.contains(TOOL_USE)
                && let Ok(entry) = serde_json::from_str::<Value>(line)
                && let Some(message) = entry.get("message")
            {
                self.tool_uses(message);
            }
            return;
        }
        if line.contains(COMMAND_OPEN) && !self.helper {
            command_names(line, &mut self.session.skills_used);
        }
        let list = !self.helper && self.session.tool_chars.is_empty() && line.contains(SNAPSHOT);
        let wanted = list || (said && line.contains("\"usage\"")) || MARKS.iter().any(|m| line.contains(m));
        if !wanted {
            return;
        }
        let Ok(entry) = serde_json::from_str::<Value>(line) else { return };
        match text(&entry, "type") {
            "assistant" => self.assistant(&entry),
            "attachment" => {
                if let Some(a) = entry.get("attachment") {
                    self.attachment(a);
                }
            }
            "system" if text(&entry, "subtype") == "compact_boundary" => {
                let meta = entry.get("compactMetadata").unwrap_or(&Value::Null);
                self.open = Some(Compaction {
                    auto: text(meta, "trigger") == "auto",
                    pre: number(meta, "preTokens"),
                    ..Compaction::default()
                });
            }
            "user" if entry.get("isCompactSummary").and_then(Value::as_bool) == Some(true) => {
                if let (Some(open), Some(content)) = (self.open.as_mut(), entry.pointer("/message/content")) {
                    open.summary = content.to_string().len() as u64 / 4;
                }
            }
            _ => {}
        }
    }
}

pub fn read_file(path: &Path) -> Session {
    let helper = chat_of(path).is_some();
    let mut reader =
        Reader { session: Session::default(), seen: HashMap::new(), open: None, live: Live::default(), helper };
    let Ok(file) = File::open(path) else { return reader.session };
    raw_rows(file, |raw| reader.row(raw));
    reader.session.server_chars = reader.live.peak;
    reader.session
}

/// The transcript behind an entry of a folder and its stamp, none when it is something else.
fn dated(entry: &DirEntry) -> Option<(PathBuf, Stamp)> {
    let path = entry.path();
    let ours = path.extension().is_some_and(|e| e == "jsonl");
    ours.then(|| entry_meta(entry).as_ref().and_then(stamp_of)).flatten().map(|stamp| (path, stamp))
}

fn transcripts(dir: &Path, depth: usize, found: &mut Vec<(PathBuf, Stamp)>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        match dated(&entry) {
            Some(one) => found.push(one),
            None if depth > 0 => transcripts(&entry.path(), depth - 1, found),
            None => {}
        }
    }
}

fn recent(claude: &Path, now: u64, days: u64) -> Vec<(PathBuf, Stamp)> {
    let mut files = Vec::new();
    for dir in fs::read_dir(claude.join("projects")).into_iter().flatten().flatten() {
        for entry in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            match dated(&entry) {
                Some(one) => files.push(one),
                None => transcripts(&entry.path().join(HELPERS), HELPER_DEPTH, &mut files),
            }
        }
    }
    files.retain(|(_, stamp)| now.saturating_sub(stamp.0) <= days * DAY);
    files.sort_by(|a, b| a.1.0.cmp(&b.1.0).then_with(|| a.0.cmp(&b.0)));
    files
}

/// The transcript of the chat that started the helper of this transcript.
fn chat_of(path: &Path) -> Option<PathBuf> {
    let helpers = path.ancestors().find(|dir| dir.file_name().is_some_and(|name| name == HELPERS))?;
    Some(helpers.parent()?.with_extension("jsonl"))
}

fn joined(found: Vec<Option<Session>>, dated: &[(PathBuf, Stamp)]) -> Vec<Session> {
    let mut helpers: HashMap<PathBuf, Vec<Session>> = HashMap::new();
    let mut chats: Vec<(&Path, Session)> = Vec::new();
    for (one, (path, stamp)) in found.into_iter().zip(dated) {
        let Some(one) = one else { continue };
        match chat_of(path) {
            Some(chat) => helpers.entry(chat).or_default().push(one),
            None if one.reqs.is_empty() => {}
            None => chats.push((path, Session { secs: stamp.0, ..one })),
        }
    }
    let with_helpers = |(path, mut chat): (&Path, Session)| {
        for helper in helpers.remove(path).into_iter().flatten() {
            chat.add_helper(helper);
        }
        chat
    };
    chats.into_iter().map(with_helpers).collect()
}

/// Reads the files with a few threads, the biggest first: the chats of today are the biggest and stand next to each other.
fn read_all(files: &[(&Path, u64)]) -> Vec<Session> {
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|i| Reverse(files[*i].1));
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        while let Some(i) = order.get(next.fetch_add(1, Ordering::Relaxed)) {
            done.push((*i, read_file(files[*i].0)));
        }
        done
    };
    let mut found = vec![Session::default(); files.len()];
    thread::scope(|scope| {
        let parts: Vec<_> = (0..WORKERS.min(files.len())).map(|_| scope.spawn(work)).collect();
        for (i, one) in parts.into_iter().flat_map(|part| part.join().unwrap_or_default()) {
            found[i] = one;
        }
    });
    found
}

pub fn scan(claude: &Path, cache_dir: Option<&Path>, now: u64) -> Vec<Session> {
    scan_days(claude, cache_dir, now, WINDOW_DAYS)
}

/// The sessions of the last `days` days; a cache folder of its own per window, as it forgets files outside it.
pub fn scan_days(claude: &Path, cache_dir: Option<&Path>, now: u64, days: u64) -> Vec<Session> {
    let dated = recent(claude, now, days);
    let mut cache = Cache::open(cache_dir);
    let mut found: Vec<Option<Session>> = dated.iter().map(|(path, stamp)| cache.get(path, *stamp)).collect();
    let missing: Vec<usize> = (0..dated.len()).filter(|i| found[*i].is_none()).collect();
    let paths: Vec<(&Path, u64)> = missing.iter().map(|i| (dated[*i].0.as_path(), dated[*i].1.1)).collect();
    for (i, fresh) in missing.iter().copied().zip(read_all(&paths)) {
        cache.put(&dated[i].0, dated[i].1, &fresh);
        found[i] = Some(fresh);
    }
    let files: Vec<PathBuf> = dated.iter().map(|(path, _)| path.clone()).collect();
    cache.keep_only(&files);
    cache.save();
    joined(found, &dated)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn assistant(id: &str, model: &str, effort: &str, usage: &str, extra: &str) -> String {
        format!(
            r#"{{"type":"assistant","timestamp":"2026-12-05T13:57:05.710Z","effort":"{effort}","message":{{"id":"{id}","model":"{model}","content":[{extra}],"usage":{{{usage}}}}}}}"#
        )
    }

    #[test]
    fn a_time_stamp_becomes_unix_seconds() {
        assert_eq!(stamp("2026-12-05T13:57:05.710Z"), 1_796_479_025);
        assert_eq!(stamp("soon"), 0);
        assert_eq!((family("claude-opus-5-5"), family("claude-fable-5-2"), family("qwen3.8:27b")), (0, 3, OTHER));
        assert_eq!((effort("xhigh"), effort("")), (3, NO_EFFORT));
    }

    #[test]
    fn a_listing_knows_names_aliases_plugins_and_what_is_described() {
        let content = "- loop\n- git-flow: ships: all of it\nsecond line\n- ship-local (ship): On GitHub\n- remotion:remotion-maps: Maps\n- hyperframes:figma";
        let names = ["loop", "git-flow", "ship-local", "remotion:remotion-maps", "hyperframes:figma"];
        let found = listing(content, &names);
        let short: Vec<(&str, u64, bool)> = found.iter().map(|l| (l.name.as_str(), l.chars, l.described)).collect();
        assert_eq!(
            short,
            [
                ("loop", 7, false),
                ("git-flow", 41, true),
                ("ship-local", 31, true),
                ("remotion:remotion-maps", 31, true),
                ("hyperframes:figma", 20, false)
            ]
        );
        assert_eq!(listing("- a: b\n- not a skill: text", &["a"]).len(), 1);
        assert_eq!(listing("- a: b\n- c", &[]).len(), 2);
    }

    #[test]
    fn a_transcript_gives_requests_compactions_skills_and_servers() {
        let path = std::env::temp_dir().join(format!("wisply-lean-scan-{}.jsonl", std::process::id()));
        let usage = |read: u64, write: u64, out: u64| {
            format!(
                r#""input_tokens":10,"cache_creation_input_tokens":{write},"cache_read_input_tokens":{read},"output_tokens":{out},"output_tokens_details":{{"thinking_tokens":7}},"cache_creation":{{"ephemeral_1h_input_tokens":{write},"ephemeral_5m_input_tokens":0}}"#
            )
        };
        let skill = r#"{"type":"tool_use","name":"Skill","input":{"skill":"git-flow"}},{"type":"tool_use","name":"mcp__iris__watch_video","input":{}}"#;
        let lines = [
            r#"{"type":"attachment","attachment":{"type":"skill_listing","content":"- loop: Run a prompt\n- init","names":["loop","init"]}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"deferred_tools_delta","addedNames":["mcp__iris__watch_video","Read"],"removedNames":[]}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"mcp_instructions_delta","addedNames":["plugin:wisply:wisply"],"addedBlocks":["0123456789"]}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"agent_listing_delta","addedTypes":["Plan","Explore"],"addedLines":["- Plan: x","- Explore: finds"]}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"prompt_snapshot","systemPrompt":["You are"]}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"prompt_snapshot","tools":[{"name":"Bash","description":"Runs","schema":{"a":1}},{"name":"mcp__iris__x","description":"Far too much","schema":{}}]}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"prompt_snapshot","tools":[{"name":"Late","description":"","schema":{}}]}}"#.to_string(),
            r#"{"type":"user","message":{"content":"<command-name>/grill-me</command-name>"}}"#.to_string(),
            assistant("m1", "claude-opus-5-5", "xhigh", &usage(1000, 100, 5), skill),
            assistant("m1", "claude-opus-5-5", "xhigh", &usage(1000, 100, 50), ""),
            assistant("side", "claude-haiku-5-5", "low", &usage(1, 1, 1), r#"{"type":"tool_use","name":"Grep","input":{}},{"type":"tool_use","name":"Agent","input":{"subagent_type":"Plan"}},{"type":"tool_use","name":"Agent","input":{}}"#)
                .replacen('{', r#"{"isSidechain":true,"#, 1),
            r#"{"type":"system","subtype":"compact_boundary","compactMetadata":{"trigger":"auto","preTokens":168000}}"#.to_string(),
            r#"{"type":"user","isCompactSummary":true,"message":{"content":"0123456789012345678"}}"#.to_string(),
            r#"{"type":"attachment","attachment":{"type":"invoked_skills","skills":[{"name":"feature-god","content":"12345678"}]}}"#.to_string(),
            assistant("m2", "claude-sonnet-5-5", "medium", &usage(300, 700, 9), ""),
        ];
        fs::write(&path, lines.join("\n")).unwrap();
        let s = read_file(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(s.reqs.len(), 2);
        let first = &s.reqs[0];
        assert_eq!((first.ctx, first.read, first.w1h, first.w5, first.out, first.think), (1110, 1000, 100, 0, 50, 7));
        assert_eq!((first.family, first.effort, first.compacted, first.t), (0, 3, false, 1_796_479_025));
        assert_eq!((s.reqs[1].family, s.reqs[1].effort, s.reqs[1].compacted), (1, 1, true));
        let c = &s.compactions[0];
        assert_eq!((c.auto, c.pre, c.ctx, c.read, c.summary, c.family), (true, 168_000, 1010, 300, 5, 1));
        assert_eq!(c.skills, [("feature-god".to_string(), 8)]);
        assert_eq!(s.skills_used, BTreeMap::from([("git-flow".to_string(), 1), ("grill-me".to_string(), 1)]));
        assert_eq!(s.servers_used["iris"], 1);
        assert_eq!(
            s.tools_used,
            BTreeMap::from([("Agent".to_string(), 2), ("Grep".to_string(), 1), ("Skill".to_string(), 1)])
        );
        assert_eq!(s.kinds_used, BTreeMap::from([("Plan".to_string(), 1), ("general-purpose".to_string(), 1)]));
        assert_eq!(s.kind_chars, BTreeMap::from([("Explore".to_string(), 17), ("Plan".to_string(), 10)]));
        assert_eq!(s.tool_chars, BTreeMap::from([("Bash".to_string(), 15)]));
        assert_eq!((s.server_chars["iris"], s.server_chars["plugin_wisply_wisply"]), (23, 10));
        assert_eq!(s.models["sonnet"], "claude-sonnet-5-5");
        assert_eq!((s.listing.len(), s.headless), (2, false));
    }

    #[test]
    fn a_long_row_of_the_user_counts_by_its_ends() {
        let path = std::env::temp_dir().join(format!("wisply-lean-long-{}.jsonl", std::process::id()));
        let long = "x".repeat(3 * EDGE);
        let user = |text: &str, more: &str| format!(r#"{{"type":"user","message":{{"content":"{text}"}}{more}}}"#);
        let quoted = "<command-name>/quoted</command-name>";
        let lines = [
            user(&format!("<command-name>/goal</command-name>{long}"), ""),
            user(&format!("{long}{quoted}{long}"), ""),
            user(&format!("<command-name>/side</command-name>{long}"), "").replacen('{', r#"{"isSidechain":true,"#, 1),
            format!(r#"{{"type":"api-request-blob","message":"{quoted}"}}"#),
            r#"{"type":"system","subtype":"compact_boundary","compactMetadata":{"trigger":"auto","preTokens":9}}"#
                .into(),
            user(&long, r#","isCompactSummary":true"#),
            assistant("m1", "claude-opus-5-5", "high", r#""input_tokens":10,"output_tokens":5"#, ""),
        ];
        fs::write(&path, lines.join("\n")).unwrap();
        let s = read_file(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(s.skills_used, BTreeMap::from([("goal".to_string(), 1)]));
        assert_eq!(s.compactions[0].summary, (long.len() as u64 + 2) / 4);
        assert_eq!((s.reqs.len(), s.reqs[0].compacted), (1, true));
    }

    #[test]
    fn every_file_keeps_its_place_though_the_biggest_is_read_first() {
        let dir = std::env::temp_dir().join(format!("wisply-lean-order-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let files: Vec<(PathBuf, u64)> = (1..=9)
            .map(|n: u64| {
                let usage = format!(r#""input_tokens":{n},"output_tokens":5"#);
                let path = dir.join(format!("{n}.jsonl"));
                fs::write(&path, assistant("m1", "claude-opus-5-5", "high", &usage, "") + "\r\n").unwrap();
                (path, n % 4)
            })
            .collect();
        let asked: Vec<(&Path, u64)> = files.iter().map(|(path, size)| (path.as_path(), *size)).collect();
        let read: Vec<u64> = read_all(&asked).iter().map(|s| s.reqs[0].ctx).collect();
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(read, (1..=9).collect::<Vec<u64>>());
        assert!(read_all(&[]).is_empty());
    }

    #[test]
    fn what_a_helper_used_counts_for_its_chat() {
        let root = std::env::temp_dir().join(format!("wisply-lean-helpers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let project = root.join("projects").join("E--Shop");
        let flow = project.join("one").join("subagents").join("workflows").join("wf_1");
        fs::create_dir_all(&flow).unwrap();
        let usage = r#""input_tokens":10,"output_tokens":5"#;
        let call =
            |tool: &str, skill: &str| format!(r#"{{"type":"tool_use","name":"{tool}","input":{{"skill":"{skill}"}}}}"#);
        let side = |text: String| text.replacen('{', r#"{"isSidechain":true,"entrypoint":"cli","#, 1);
        let chat = assistant("m1", "claude-opus-5-5", "high", usage, &call("Bash", ""));
        fs::write(project.join("one.jsonl"), chat.replacen('{', r#"{"entrypoint":"sdk-cli","#, 1)).unwrap();
        fs::write(project.join("two.jsonl"), &chat).unwrap();
        let helper = side(assistant("h1", "claude-haiku-5-5", "low", usage, &call("Skill", "roblox:ui")));
        fs::write(flow.parent().unwrap().parent().unwrap().join("agent-a.jsonl"), helper).unwrap();
        fs::write(
            flow.join("agent-b.jsonl"),
            side(assistant("h2", "claude-haiku-5-5", "low", usage, &call("Bash", ""))),
        )
        .unwrap();
        fs::write(flow.join("journal.jsonl"), "{}").unwrap();
        let now = stamp_of(&fs::metadata(project.join("one.jsonl")).unwrap()).unwrap().0;
        for _ in 0..2 {
            let found = scan(&root, Some(&root.join("cache")), now);
            assert_eq!(found.len(), 2);
            let one = found.iter().find(|s| s.headless).unwrap();
            assert_eq!((one.tools_used["Bash"], one.skills_used["roblox:ui"], one.reqs.len()), (2, 1, 1));
            let helped: Vec<_> = one.helpers.iter().flat_map(|h| &h.reqs).map(|r| (r.family, r.ctx, r.out)).collect();
            assert_eq!(helped, [(2, 10, 5), (2, 10, 5)]);
            let two = found.iter().find(|s| !s.headless).unwrap();
            assert_eq!((two.tools_used["Bash"], two.skills_used.len(), two.helpers.len()), (1, 0, 0));
        }
        let _ = fs::remove_dir_all(&root);
    }
}
