use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Map, Value, json};

use super::price::{self, Tokens};

const TEXT_KEEP: usize = 600;
/// A streamed answer repeats its message id line after line, never after other messages came in between.
const RECENT: usize = 4;
const CHUNK: u64 = 4 << 20;
const FILE: &str = "stats.json";
const SAVE_EVERY: Duration = Duration::from_secs(600);
const MISS_FIRST: Duration = Duration::from_secs(10);
const MISS_LAST: Duration = Duration::from_secs(1800);

pub fn claude_home() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".claude")))
        .unwrap_or_default()
}

/// Where Wisply writes the talks with other AIs, in the shape of Claude's.
pub fn talks() -> PathBuf {
    wisply_proto::home().join("agents").join("talks")
}

fn own(sid: &str) -> Option<PathBuf> {
    Some(talks().join(format!("{sid}.jsonl"))).filter(|f| f.is_file())
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Stats {
    pub tokens: i64,
    pub cost: f64,
    pub last_text: String,
    pub limit: Option<String>,
    pub ended_ms: i64,
    pub model: String,
    pub effort: String,
    /// If ultracode was on when the talk last said so, and when that was.
    pub ultra: (bool, i64),
    pub context: i64,
    pub goal: String,
    /// The user stopped the last turn and nothing came after it.
    pub halted: bool,
    /// How far the transcript was read: the same number means the same stats.
    pub seen: u64,
}

/// How Claude Code writes down that the user stopped it.
pub const HALTED: &str = "[Request interrupted";

#[derive(Clone, Default, Debug, PartialEq)]
struct Usage {
    id: String,
    input: i64,
    write: i64,
    /// The part of `write` that is kept for an hour.
    hour: i64,
    read: i64,
    out: i64,
    model: String,
}

impl Usage {
    fn tokens(&self) -> i64 {
        self.input + self.write + self.out
    }

    fn cost(&self) -> f64 {
        let &Usage { input, write, hour, read, out, .. } = self;
        price::of_request(&self.model, Tokens { input, write, hour, read, out }, price::FALLBACK)
    }
}

#[derive(Default, Debug, PartialEq)]
pub struct Parser {
    recent: Vec<Usage>,
    tokens: i64,
    cost: f64,
    last_text: String,
    limit: Option<String>,
    ended_ms: i64,
    model: String,
    effort: String,
    ultra: (bool, i64),
    context: i64,
    goal: String,
    halted: bool,
    offset: u64,
    len: u64,
    time: Option<SystemTime>,
}

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b["type"] == "text")
            .filter_map(|b| b["text"].as_str())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

fn is_limit(text: &str) -> bool {
    let low = text.to_lowercase();
    low.contains("limit reached") || (low.contains("hit your") && low.contains("limit"))
}

pub fn millis(stamp: &str) -> i64 {
    let flat: String = stamp.chars().take(19).collect::<String>().replace('T', " ");
    wisply_core::stamp_secs(&flat).map_or(0, |s| s * 1000)
}

/// Ultracode turned on or off: what the command answered, or the note Claude Code adds with the next message.
fn ultra_of(line: &str) -> Option<(bool, i64)> {
    const SAID: &str = "<local-command-stdout>Ultracode o";
    if line.starts_with(r#"{"type":"api-request"#)
        || !(line.contains(r#""type":"ultra_effort_"#) || line.contains(SAID))
    {
        return None;
    }
    let e: Value = serde_json::from_str(line).ok()?;
    let on = match (e["attachment"]["type"].as_str(), e["message"]["content"].as_str()) {
        (Some("ultra_effort_enter"), _) => true,
        (Some("ultra_effort_exit"), _) => false,
        (_, Some(text)) => text.strip_prefix(SAID)?.starts_with('n'),
        _ => return None,
    };
    (e["isSidechain"] != true).then(|| (on, millis(e["timestamp"].as_str().unwrap_or(""))))
}

impl Parser {
    pub fn feed(&mut self, chunk: &str) {
        for line in chunk.lines() {
            if let Some(ultra) = ultra_of(line) {
                self.ultra = ultra;
            }
            if line.contains(r#""type":"goal_status""#) {
                self.take_goal(line);
                continue;
            }
            if line.contains(r#""effort":""#) && !line.contains(r#""type":"assistant""#) {
                if let Some(effort) =
                    serde_json::from_str::<Value>(line).ok().and_then(|e| e["effort"].as_str().map(String::from))
                {
                    self.effort = effort;
                }
                continue;
            }
            if !line.contains(r#""type":"assistant""#) && !line.contains(r#""type":"user""#) {
                continue;
            }
            let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
            if e["isSidechain"].as_bool().unwrap_or(false) {
                continue;
            }
            if let Some(ts) = e["timestamp"].as_str() {
                self.ended_ms = self.ended_ms.max(millis(ts));
            }
            let m = &e["message"];
            let text = text_of(&m["content"]);
            self.halted = e["type"] == "user" && text.starts_with(HALTED);
            match e["type"].as_str() {
                Some("assistant") if e["isApiErrorMessage"].as_bool().unwrap_or(false) => {
                    if is_limit(&text) {
                        self.limit = Some(text);
                    }
                }
                Some("assistant") => {
                    self.limit = None;
                    self.take_usage(&e, m);
                    if !text.trim().is_empty() {
                        self.last_text = text.chars().take(TEXT_KEEP).collect();
                    }
                }
                Some("user") => self.limit = None,
                _ => {}
            }
        }
    }

    fn take_goal(&mut self, line: &str) {
        let Ok(e) = serde_json::from_str::<Value>(line) else { return };
        let a = &e["attachment"];
        if a["type"] != "goal_status" {
            return;
        }
        self.goal = match (a["met"].as_bool().unwrap_or(false), a["condition"].as_str()) {
            (false, Some(text)) => text.trim().to_string(),
            _ => String::new(),
        };
    }

    fn take_usage(&mut self, e: &Value, m: &Value) {
        let u = &m["usage"];
        if !u.is_object() {
            return;
        }
        let n = |k: &str| u[k].as_i64().unwrap_or(0);
        let key = m["id"].as_str().or_else(|| e["uuid"].as_str()).unwrap_or("");
        let at = self.recent.iter().position(|u| u.id == key).unwrap_or_else(|| {
            if self.recent.len() == RECENT {
                let old = self.recent.remove(0);
                self.tokens += old.tokens();
                self.cost += old.cost();
            }
            self.recent.push(Usage { id: key.to_string(), ..Usage::default() });
            self.recent.len() - 1
        });
        let slot = &mut self.recent[at];
        slot.input = slot.input.max(n("input_tokens"));
        slot.write = slot.write.max(n("cache_creation_input_tokens"));
        slot.hour = slot.hour.max(u["cache_creation"]["ephemeral_1h_input_tokens"].as_i64().unwrap_or(0));
        slot.read = slot.read.max(n("cache_read_input_tokens"));
        slot.out = slot.out.max(n("output_tokens"));
        self.context = slot.input + slot.write + slot.read;
        if let Some(model) = m["model"].as_str().filter(|s| !s.is_empty() && *s != "<synthetic>") {
            slot.model = model.to_string();
            self.model = model.to_string();
        }
    }

    pub fn stats(&self) -> Stats {
        Stats {
            tokens: self.tokens + self.recent.iter().map(Usage::tokens).sum::<i64>(),
            cost: self.cost + self.recent.iter().map(Usage::cost).sum::<f64>(),
            last_text: self.last_text.clone(),
            limit: self.limit.clone(),
            ended_ms: self.ended_ms,
            model: self.model.clone(),
            effort: self.effort.clone(),
            ultra: self.ultra,
            context: self.context,
            goal: self.goal.clone(),
            halted: self.halted,
            seen: self.offset,
        }
    }

    /// True when something new was read, nothing when the file is gone.
    pub fn refresh(&mut self, path: &Path) -> Option<bool> {
        let meta = fs::metadata(path).ok()?;
        let (len, time) = (meta.len(), meta.modified().ok());
        if len == self.len && time == self.time {
            return Some(false);
        }
        if len < self.offset {
            *self = Parser::default();
        }
        let from = self.offset;
        if from < len {
            let mut file = File::open(path).ok()?;
            while self.offset < len && self.step(&mut file) {}
        }
        (self.len, self.time) = (len, time);
        Some(self.offset > from)
    }

    /// The next whole lines, a few MB at a time (a long session has 60 MB); a longer line is taken in one piece.
    fn step(&mut self, file: &mut File) -> bool {
        let mut raw = Vec::new();
        for size in [CHUNK, u64::MAX] {
            raw.clear();
            if file.seek(SeekFrom::Start(self.offset)).is_err()
                || file.by_ref().take(size).read_to_end(&mut raw).is_err()
            {
                return false;
            }
            if let Some(i) = raw.iter().rposition(|b| *b == b'\n') {
                self.feed(&String::from_utf8_lossy(&raw[..=i]));
                self.offset += i as u64 + 1;
                return true;
            }
            if (raw.len() as u64) < CHUNK {
                return false;
            }
        }
        false
    }

    fn json(&self) -> Value {
        let recent: Vec<Value> =
            self.recent.iter().map(|u| json!([u.id, u.input, u.write, u.read, u.out, u.model, u.hour])).collect();
        json!({
            "at": self.offset, "recent": recent, "tokens": self.tokens, "cost": self.cost, "text": self.last_text,
            "limit": self.limit, "ended": self.ended_ms, "model": self.model, "effort": self.effort,
            "context": self.context, "goal": self.goal, "halted": self.halted, "ultra": self.ultra,
            "prices": price::TABLE,
        })
    }

    fn from_json(v: &Value) -> Option<Parser> {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let n = |v: &Value| v.as_i64().unwrap_or(0);
        // Counted with other prices: read the talk again.
        let offset = v["at"].as_u64().filter(|_| v["prices"] == price::TABLE)?;
        let recent = v["recent"].as_array()?.iter().map(|u| Usage {
            id: text(&u[0]),
            input: n(&u[1]),
            write: n(&u[2]),
            read: n(&u[3]),
            out: n(&u[4]),
            model: text(&u[5]),
            hour: n(&u[6]),
        });
        Some(Parser {
            recent: recent.collect(),
            tokens: n(&v["tokens"]),
            cost: v["cost"].as_f64()?,
            last_text: text(&v["text"]),
            limit: v["limit"].as_str().map(String::from),
            ended_ms: n(&v["ended"]),
            model: Some(text(&v["model"])).filter(|m| m != "<synthetic>").unwrap_or_default(),
            effort: text(&v["effort"]),
            // A file from before this was kept: read the talk again.
            ultra: (v["ultra"][0].as_bool()?, n(&v["ultra"][1])),
            context: n(&v["context"]),
            goal: text(&v["goal"]),
            halted: v["halted"].as_bool().unwrap_or(false),
            offset,
            len: offset,
            time: None,
        })
    }
}

struct Miss {
    next: Instant,
    wait: Duration,
}

#[derive(Default)]
pub struct Cache {
    paths: HashMap<String, PathBuf>,
    parsers: HashMap<String, Parser>,
    missing: HashMap<String, Miss>,
    dirty: bool,
}

impl Cache {
    pub fn path(&mut self, root: &Path, sid: &str) -> Option<PathBuf> {
        if plain(sid) && !self.paths.contains_key(sid) {
            // Looked for at once, without the growing pauses of `locate`: a new session writes its file late.
            let name = format!("{sid}.jsonl");
            let mut dirs = fs::read_dir(root).into_iter().flatten().flatten();
            if let Some(file) =
                own(sid).or_else(|| dirs.find_map(|d| Some(d.path().join(&name)).filter(|f| f.is_file())))
            {
                self.missing.remove(sid);
                self.paths.insert(sid.to_string(), file);
            }
        }
        self.paths.get(sid).cloned()
    }

    /// One walk over all project folders finds every transcript not known yet. A session whose transcript is gone
    /// is looked for less and less often: with 650 folders each look costs thousands of file checks.
    fn locate(&mut self, root: &Path, sids: &[&str], now: Instant) {
        for sid in sids.iter().filter(|s| plain(s)) {
            if !self.paths.contains_key(*sid)
                && let Some(file) = own(sid)
            {
                self.missing.remove(*sid);
                self.paths.insert((*sid).to_string(), file);
            }
        }
        let due =
            |s: &&str| plain(s) && !self.paths.contains_key(*s) && self.missing.get(*s).is_none_or(|m| m.next <= now);
        let wanted: Vec<&str> = sids.iter().copied().filter(due).collect();
        if wanted.is_empty() {
            return;
        }
        let names: HashMap<String, &str> = wanted.iter().map(|s| (format!("{s}.jsonl"), *s)).collect();
        for dir in fs::read_dir(root).into_iter().flatten().flatten() {
            for file in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
                if let Some(sid) = file.file_name().to_str().and_then(|n| names.get(n)) {
                    self.paths.insert((*sid).to_string(), file.path());
                }
            }
        }
        for sid in wanted {
            if self.paths.contains_key(sid) {
                self.missing.remove(sid);
                continue;
            }
            let wait = self.missing.get(sid).map_or(MISS_FIRST, |m| (m.wait * 2).min(MISS_LAST));
            self.missing.insert(sid.to_string(), Miss { next: now + wait, wait });
        }
    }

    pub fn stats(&mut self, root: &Path, sids: &[&str]) -> Vec<Stats> {
        self.locate(root, sids, Instant::now());
        sids.iter()
            .map(|sid| {
                let Some(path) = self.paths.get(*sid) else { return Stats::default() };
                let parser = self.parsers.entry((*sid).to_string()).or_default();
                let Some(grown) = parser.refresh(path) else {
                    self.paths.remove(*sid);
                    self.parsers.remove(*sid);
                    return Stats::default();
                };
                self.dirty |= grown;
                parser.stats()
            })
            .collect()
    }

    fn load(home: &Path) -> Cache {
        let text = fs::read_to_string(home.join("agents").join(FILE)).unwrap_or_default();
        let saved: Map<String, Value> = serde_json::from_str(&text).unwrap_or_default();
        let parsers = saved.iter().filter_map(|(sid, v)| Some((sid.clone(), Parser::from_json(v)?))).collect();
        Cache { parsers, ..Cache::default() }
    }

    /// Keeps what was read of every talk that is still there: the board of the moment can lack all of Claude's.
    fn save(&mut self, home: &Path, root: &Path) {
        let sids: Vec<String> = self.parsers.keys().cloned().collect();
        self.locate(root, &sids.iter().map(String::as_str).collect::<Vec<_>>(), Instant::now());
        self.parsers.retain(|sid, _| self.paths.get(sid).is_some_and(|p| p.is_file()));
        let body: Map<String, Value> = self.parsers.iter().map(|(sid, p)| (sid.clone(), p.json())).collect();
        self.dirty = wisply_core::save(home.join("agents").join(FILE), Value::Object(body).to_string()).is_err();
    }
}

fn plain(sid: &str) -> bool {
    !sid.is_empty() && sid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

struct Shared {
    cache: Cache,
    saved: Option<Instant>,
}

static CACHE: Mutex<Option<Shared>> = Mutex::new(None);

fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    let mut guard = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    f(guard.get_or_insert_with(|| Shared { cache: Cache::load(&wisply_proto::home()), saved: None }))
}

fn root() -> PathBuf {
    claude_home().join("projects")
}

pub fn stats_of(sid: &str) -> Stats {
    shared(|s| s.cache.stats(&root(), &[sid]).pop().unwrap_or_default())
}

/// The stats of every session on the board. What was read is kept on disk now and then, so that the next start of
/// the daemon does not read every transcript (a gigabyte after some weeks) again.
pub fn stats_all(sids: &[&str]) -> Vec<Stats> {
    shared(|s| {
        let out = s.cache.stats(&root(), sids);
        if s.cache.dirty && s.saved.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
            s.cache.save(&wisply_proto::home(), &root());
            s.saved = Some(Instant::now());
        }
        out
    })
}

pub fn path_of(sid: &str) -> Option<PathBuf> {
    shared(|s| s.cache.path(&root(), sid))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: &str = r#"{"type":"assistant","timestamp":"2026-11-02T01:00:00.000Z","isApiErrorMessage":true,"message":{"content":[{"type":"text","text":"You've hit your session limit · resets 3:40am (Europe/Berlin)"}]}}"#;
    const ANSWER: &str = r#"{"type":"assistant","timestamp":"2026-11-02T00:59:00.000Z","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"output_tokens":50},"content":[{"type":"text","text":"building now"}]}}"#;
    const USER: &str = r#"{"type":"user","timestamp":"2026-11-02T03:00:00.000Z","message":{"content":"weiter"}}"#;
    const SIDE: &str = r#"{"type":"user","isSidechain":true,"message":{}}"#;

    #[test]
    fn numbers_text_and_an_open_limit_are_read() {
        let mut p = Parser::default();
        p.feed(&format!("{ANSWER}\n{ANSWER}\n{LIMIT}\n"));
        let s = p.stats();
        assert_eq!(s.tokens, 160);
        assert!(s.cost > 0.0);
        assert_eq!(s.last_text, "building now");
        assert!(s.limit.as_deref().is_some_and(|l| l.contains("resets 3:40am")));
        assert!(s.ended_ms > 0);
    }

    #[test]
    fn what_was_read_stays_as_long_as_its_talk() {
        let home = std::env::temp_dir().join(format!("wisply-agents-kept-{}", std::process::id()));
        let root = home.join("projects");
        fs::create_dir_all(root.join("p")).unwrap();
        fs::create_dir_all(home.join("agents")).unwrap();
        let file = |sid: &str| root.join("p").join(format!("{sid}.jsonl"));
        ["kept-1", "kept-2"].iter().for_each(|sid| fs::write(file(sid), format!("{ANSWER}\n")).unwrap());
        let kept = || -> Vec<String> {
            let text = fs::read_to_string(home.join("agents").join(FILE)).unwrap();
            let mut sids: Vec<_> = serde_json::from_str::<Map<String, Value>>(&text).unwrap().keys().cloned().collect();
            sids.sort();
            sids
        };
        let mut cache = Cache::default();
        cache.stats(&root, &["kept-1", "kept-2"]);
        cache.save(&home, &root);
        // The next start, with a board that lacks one of them.
        let mut cache = Cache::load(&home);
        cache.stats(&root, &["kept-1"]);
        cache.save(&home, &root);
        assert_eq!(kept(), ["kept-1", "kept-2"]);
        fs::remove_file(file("kept-2")).unwrap();
        cache.save(&home, &root);
        assert_eq!(kept(), ["kept-1"]);
        fs::remove_dir_all(&home).unwrap();
    }

    const STOP: &str = r#"{"type":"user","timestamp":"2026-11-02T03:00:01.000Z","message":{"content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#;

    #[test]
    fn an_error_line_does_not_replace_the_model() {
        let mut p = Parser::default();
        p.feed(&format!("{ANSWER}\n{}\n", ANSWER.replace("claude-sonnet-5-5", "<synthetic>").replace("m1", "m2")));
        assert_eq!(p.model, "claude-sonnet-5-5");
    }

    #[test]
    fn a_stopped_turn_counts_until_something_new_comes() {
        let mut p = Parser::default();
        p.feed(&format!("{ANSWER}\n{USER}\n{STOP}\n"));
        assert!(p.stats().halted);
        assert_eq!(Parser::from_json(&p.json()).map(|p| p.halted), Some(true));
        p.feed(USER);
        assert!(!p.stats().halted);
    }

    const GOAL: &str =
        r#"{"type":"attachment","attachment":{"type":"goal_status","met":false,"condition":"fix every issue"}}"#;
    const MET: &str =
        r#"{"type":"attachment","attachment":{"type":"goal_status","met":true,"condition":"fix every issue"}}"#;
    const QUOTED: &str = r#"{"type":"user","message":{"content":"he wrote \"type\":\"goal_status\" in a text"}}"#;

    #[test]
    fn the_context_is_the_last_request_and_the_goal_follows_its_status() {
        let mut p = Parser::default();
        p.feed(&format!(
            "{GOAL}
{QUOTED}
{ANSWER}
"
        ));
        let s = p.stats();
        assert_eq!((s.context, s.goal.as_str()), (1110, "fix every issue"));
        p.feed(&format!(
            "{MET}
"
        ));
        assert_eq!(p.stats().goal, "");
    }

    #[test]
    fn a_later_message_closes_the_limit() {
        let mut p = Parser::default();
        p.feed(&format!("{ANSWER}\n{LIMIT}\n{USER}\n"));
        assert_eq!(p.stats().limit, None);
    }

    #[test]
    fn sidechains_and_noise_are_skipped_and_files_grow_in_steps() {
        let dir = std::env::temp_dir().join(format!("wisply-agents-tr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        std::fs::write(&file, format!("{ANSWER}\n{SIDE}\nnot json\n{LIMIT}")).unwrap();
        let mut p = Parser::default();
        assert_eq!(p.refresh(&file), Some(true));
        assert_eq!(p.stats().limit, None);
        std::fs::write(&file, format!("{ANSWER}\n{SIDE}\nnot json\n{LIMIT}\n")).unwrap();
        assert_eq!(p.refresh(&file), Some(true));
        assert!(p.stats().limit.is_some());
        assert_eq!(p.refresh(&file), Some(false));
        let mut kept = Parser::from_json(&p.json()).unwrap();
        assert_eq!(kept.stats(), p.stats());
        assert_eq!(kept.refresh(&file), Some(false));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(p.refresh(&file), None);
    }

    fn answer(id: usize, out: i64) -> String {
        ANSWER
            .replace(r#""id":"m1""#, &format!(r#""id":"m{id}""#))
            .replace(r#""output_tokens":50"#, &format!(r#""output_tokens":{out}"#))
    }

    #[test]
    fn many_answers_count_once_each_and_survive_a_restart_in_the_middle_of_one() {
        let mut p = Parser::default();
        for id in 0..20 {
            p.feed(&format!("{}\n{}\n", answer(id, 1), answer(id, 50)));
        }
        p.feed(&answer(20, 1));
        let mut p = Parser::from_json(&p.json()).unwrap();
        p.feed(&answer(20, 50));
        assert_eq!((p.stats().tokens, p.recent.len()), (21 * 160, RECENT));
        let one = price::cost("claude-sonnet-5-5", Tokens { input: 10, write: 100, hour: 0, read: 1000, out: 50 });
        assert!((p.stats().cost - 21.0 * one).abs() < 1e-9);
    }

    #[test]
    fn a_line_longer_than_one_step_is_read_whole() {
        let dir = std::env::temp_dir().join(format!("wisply-agents-long-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        let long = format!(r#"{{"type":"other","x":"{}"}}"#, "y".repeat(CHUNK as usize + 9));
        std::fs::write(&file, format!("{long}\n{ANSWER}\n")).unwrap();
        let mut p = Parser::default();
        assert_eq!(p.refresh(&file), Some(true));
        assert_eq!((p.stats().tokens, p.offset), (160, std::fs::metadata(&file).unwrap().len()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_transcript_is_looked_for_less_and_less_often() {
        let root = std::env::temp_dir().join(format!("wisply-agents-miss-{}", std::process::id()));
        std::fs::create_dir_all(root.join("p")).unwrap();
        let (mut c, now) = (Cache::default(), Instant::now());
        c.locate(&root, &["late"], now);
        std::fs::write(root.join("p").join("late.jsonl"), format!("{ANSWER}\n")).unwrap();
        c.locate(&root, &["late"], now + MISS_FIRST / 2);
        assert!(c.paths.is_empty());
        std::fs::write(root.join("p").join("open.jsonl"), "").unwrap();
        c.missing.insert("open".into(), Miss { next: now + MISS_LAST, wait: MISS_LAST });
        assert!(c.path(&root, "open").is_some() && c.path(&root, "../p/open").is_none());
        c.paths.clear();
        c.locate(&root, &["late"], now + MISS_FIRST);
        assert_eq!((c.paths.len(), c.missing.len()), (1, 0));
        assert_eq!(c.stats(&root, &["late", "never"])[0].tokens, 160);
        for _ in 0..20 {
            c.locate(&root, &["never"], now + MISS_LAST * 40);
            c.missing.get_mut("never").unwrap().next = now;
        }
        assert_eq!(c.missing["never"].wait, MISS_LAST);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(c.stats(&root, &["late"])[0], Stats::default());
    }
}
