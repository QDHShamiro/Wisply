use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::thread;

use serde_json::Value;
use wisply_core::stamp_secs;

use super::cache::{self, Cache, Stamp};

pub const WINDOW_DAYS: u64 = 14;
pub const DAY: u64 = 86_400;
pub const FAMILIES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];
pub const OTHER: usize = FAMILIES.len();
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const NO_EFFORT: usize = EFFORTS.len();
const MAX_LINE: usize = 3_000_000;
const WORKERS: usize = 4;
const MCP_PREFIX: &str = "mcp__";
const NAME_MAX: usize = 80;
const STAMP_LEN: usize = 19;
const COMMAND_OPEN: &str = "<command-name>";
const COMMAND_CLOSE: &str = "</command-name>";
const SIDECHAIN: &str = "\"isSidechain\":true";
const ASSISTANT: &str = "\"type\":\"assistant\"";
const MARKS: [&str; 6] = [
    "compact_boundary",
    "\"isCompactSummary\":true",
    "skill_listing",
    "deferred_tools_delta",
    "mcp_instructions_delta",
    "invoked_skills",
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
    pub server_chars: BTreeMap<String, u64>,
    pub models: BTreeMap<String, String>,
    pub compactions: Vec<Compaction>,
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
}

impl Reader {
    fn tool_uses(&mut self, message: &Value) {
        let blocks = message.get("content").and_then(Value::as_array).into_iter().flatten();
        for block in blocks.filter(|b| text(b, "type") == "tool_use") {
            let name = text(block, "name");
            if let Some(server) = mcp_server(name) {
                *self.session.servers_used.entry(server.to_string()).or_default() += 1;
            }
            let skill = block.get("input").map_or("", |i| text(i, "skill"));
            if name == "Skill" && !skill.is_empty() {
                *self.session.skills_used.entry(skill.to_string()).or_default() += 1;
            }
        }
    }

    fn assistant(&mut self, entry: &Value) {
        let Some(message) = entry.get("message") else { return };
        self.tool_uses(message);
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

    fn line(&mut self, line: &str) {
        if line.len() > MAX_LINE || line.contains(SIDECHAIN) {
            return;
        }
        if line.contains(COMMAND_OPEN) {
            command_names(line, &mut self.session.skills_used);
        }
        let wanted = (line.contains(ASSISTANT) && line.contains("\"usage\"")) || MARKS.iter().any(|m| line.contains(m));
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
    let mut reader = Reader { session: Session::default(), seen: HashMap::new(), open: None, live: Live::default() };
    let Ok(file) = File::open(path) else { return reader.session };
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        reader.line(&line);
    }
    reader.session.server_chars = reader.live.peak;
    reader.session
}

fn recent(claude: &Path, now: u64, days: u64) -> Vec<(PathBuf, Stamp)> {
    let mut files = Vec::new();
    for dir in fs::read_dir(claude.join("projects")).into_iter().flatten().flatten() {
        for entry in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Some(stamp) = cache::stamp(&path) else { continue };
            if now.saturating_sub(stamp.0) <= days * DAY {
                files.push((path, stamp));
            }
        }
    }
    files.sort_by(|a, b| a.1.0.cmp(&b.1.0).then_with(|| a.0.cmp(&b.0)));
    files
}

fn read_all(paths: &[&Path]) -> Vec<Session> {
    let size = paths.len().div_ceil(WORKERS).max(1);
    thread::scope(|scope| {
        let parts: Vec<_> = paths
            .chunks(size)
            .map(|part| (part.len(), scope.spawn(move || part.iter().map(|p| read_file(p)).collect::<Vec<_>>())))
            .collect();
        parts
            .into_iter()
            .flat_map(|(len, part)| part.join().unwrap_or_else(|_| vec![Session::default(); len]))
            .collect()
    })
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
    let paths: Vec<&Path> = missing.iter().map(|i| dated[*i].0.as_path()).collect();
    for (i, fresh) in missing.iter().copied().zip(read_all(&paths)) {
        cache.put(&dated[i].0, dated[i].1, &fresh);
        found[i] = Some(fresh);
    }
    let files: Vec<PathBuf> = dated.iter().map(|(path, _)| path.clone()).collect();
    cache.keep_only(&files);
    cache.save();
    let stamped = found.into_iter().zip(&dated).filter_map(|(one, (_, stamp))| Some(Session { secs: stamp.0, ..one? }));
    stamped.filter(|one| !one.reqs.is_empty()).collect()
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
            r#"{"type":"user","message":{"content":"<command-name>/grill-me</command-name>"}}"#.to_string(),
            assistant("m1", "claude-opus-5-5", "xhigh", &usage(1000, 100, 5), skill),
            assistant("m1", "claude-opus-5-5", "xhigh", &usage(1000, 100, 50), ""),
            assistant("side", "claude-haiku-5-5", "low", &usage(1, 1, 1), "").replacen('{', r#"{"isSidechain":true,"#, 1),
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
        assert_eq!((s.server_chars["iris"], s.server_chars["plugin_wisply_wisply"]), (23, 10));
        assert_eq!(s.models["sonnet"], "claude-sonnet-5-5");
        assert_eq!(s.listing.len(), 2);
    }
}
