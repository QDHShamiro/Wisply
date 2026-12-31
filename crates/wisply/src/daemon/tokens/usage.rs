//! Models, advisor calls and your own turn time from Claude Code transcripts, cached per file. A chat that was copied
//! (gone on in another session, or kept for remote control) has the same answers again: each one counts once.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisply_core::{entry_meta, local_day, stamp_of, stamp_secs};

use super::super::game;

const CACHE: &str = "savers-usage.json";
/// Raise when `File` or what it counts changes, so old cache entries are read again.
const FORMAT: u32 = 3;
const TURN_MAX: usize = 120;
/// An answer stands in several lines that follow each other: so many of the last ones are known by their id.
const LAST_IDS: usize = 8;
const THREADS: usize = 4;
const BUFFER: usize = 256 * 1024;

/// Two that ask at once: the second one takes what the first one read.
static READING: Mutex<()> = Mutex::new(());

/// [requests, input, cache write, cache read, output, the part of the cache write that is kept for an hour]
pub type Count = [i64; 6];
/// day on the user's clock -> model -> counts
pub type Models = BTreeMap<String, BTreeMap<String, Count>>;

#[derive(Default, Serialize, Deserialize)]
struct File {
    size: u64,
    mtime: u64,
    /// Up to here it is counted: a chat only grows, so the next reading goes on from here.
    read: u64,
    ids: VecDeque<String>,
    /// The answers counted here, by a number that stands for their id.
    own: Vec<u64>,
    /// When the last tool result came, while the answer to it is still open.
    asked: Option<f64>,
    main: Models,
    advisor: Models,
    /// whole seconds between a tool result and the next answer -> how often
    turns: BTreeMap<usize, i64>,
}

#[derive(Default)]
pub struct Usage {
    pub main: Models,
    pub advisor: Models,
    pub(super) turns: BTreeMap<usize, i64>,
}

impl Usage {
    /// The middle time one model turn took on this PC.
    pub fn turn_seconds(&self) -> Option<i64> {
        let half = self.turns.values().sum::<i64>() / 2;
        let mut seen = 0;
        self.turns.iter().find_map(|(s, n)| {
            seen += n;
            (seen > half).then_some(*s as i64)
        })
    }
}

/// The answers that some file has counted already.
type Seen = Mutex<HashSet<u64>>;

/// FNV-1a: the same id has the same number on every start.
fn number_of(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn add(into: &mut Models, day: &str, model: &str, c: Count) {
    let slot = into.entry(day.to_string()).or_default().entry(model.to_string()).or_default();
    for (a, b) in slot.iter_mut().zip(c) {
        *a += b;
    }
}

fn counts(u: &Value) -> Count {
    let n = |k: &str| u[k].as_i64().unwrap_or(0);
    let hour = u["cache_creation"]["ephemeral_1h_input_tokens"].as_i64().unwrap_or(0);
    [1, n("input_tokens"), n("cache_creation_input_tokens"), n("cache_read_input_tokens"), n("output_tokens"), hour]
}

fn stamp(line: &str) -> Option<f64> {
    let rest = line.split_once(r#""timestamp":""#)?.1;
    let t = rest.get(..19)?.replace('T', " ");
    stamp_secs(&t).map(|s| s as f64)
}

impl File {
    fn line(&mut self, line: &str, seen: &Seen) {
        if line.contains(r#""type":"tool_result""#) {
            self.asked = stamp(line);
            return;
        }
        if !line.contains(r#""usage""#) || !line.contains(r#""type":"assistant""#) {
            return;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { return };
        let msg = &row["message"];
        let at = row["timestamp"].as_str().and_then(|t| t.get(..19)).and_then(stamp_secs);
        let (Some(model), Some(day)) = (msg["model"].as_str(), at.map(local_day)) else { return };
        if model.starts_with('<') || !self.is_new(msg["id"].as_str(), seen) {
            return;
        }
        if let (Some(from), Some(to)) = (self.asked.take(), stamp(line)) {
            let s = (to - from).round();
            if (0.0..=TURN_MAX as f64).contains(&s) {
                *self.turns.entry(s as usize).or_default() += 1;
            }
        }
        add(&mut self.main, &day, model, counts(&msg["usage"]));
        for step in msg["usage"]["iterations"].as_array().into_iter().flatten() {
            if step["type"] == "advisor_message" {
                add(&mut self.advisor, &day, step["model"].as_str().unwrap_or("advisor"), counts(step));
            }
        }
    }

    fn is_new(&mut self, id: Option<&str>, seen: &Seen) -> bool {
        let Some(id) = id else { return true };
        if self.ids.iter().any(|known| known == id) {
            return false;
        }
        if self.ids.len() == LAST_IDS {
            self.ids.pop_front();
        }
        self.ids.push_back(id.to_string());
        let number = number_of(id);
        if !seen.lock().unwrap_or_else(PoisonError::into_inner).insert(number) {
            self.asked = None;
            return false;
        }
        self.own.push(number);
        true
    }

    /// Counts the lines that came since the last reading. One that is still being written waits for the next.
    fn read_on(&mut self, path: &Path, size: u64, mtime: u64, seen: &Seen) -> io::Result<()> {
        let mut file = BufReader::with_capacity(BUFFER, fs::File::open(path)?);
        file.seek(SeekFrom::Start(self.read))?;
        let mut raw = Vec::new();
        loop {
            raw.clear();
            let n = file.read_until(b'\n', &mut raw)?;
            if raw.last() != Some(&b'\n') {
                break;
            }
            self.line(&String::from_utf8_lossy(&raw), seen);
            self.read += n as u64;
        }
        (self.size, self.mtime) = (size, mtime);
        Ok(())
    }
}

struct Todo {
    path: PathBuf,
    key: String,
    size: u64,
    mtime: u64,
    file: File,
}

/// Reads all of them in some threads. One that could not be read to its end keeps its old size, so it comes again.
fn read_all(todo: Vec<Todo>, threads: usize, seen: &Seen) -> Vec<(String, File)> {
    let todo = Mutex::new(todo.into_iter());
    let work = || {
        let mut done = Vec::new();
        loop {
            let next = todo.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some(mut one) = next else { return done };
            let _ = one.file.read_on(&one.path, one.size, one.mtime, seen);
            done.push((one.key, one.file));
        }
    };
    thread::scope(|s| {
        let hands: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        hands.into_iter().flat_map(|hand| hand.join().unwrap_or_default()).collect()
    })
}

/// Every transcript below `dir` with when it changed and how big it is.
fn files(dir: &Path, out: &mut Vec<(PathBuf, (u64, u64))>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            files(&path, out);
        } else if path.extension().is_some_and(|x| x == "jsonl")
            && let Some(stamp) = entry_meta(&e).as_ref().and_then(stamp_of)
        {
            out.push((path, stamp));
        }
    }
}

/// Counts every transcript changed since `since` (a date, "" = all): of each only what is new since the last time.
pub fn load(home: &Path, claude: &Path, since: &str) -> Usage {
    let _one = READING.lock().unwrap_or_else(PoisonError::into_inner);
    let from = stamp_secs(&format!("{since} 00:00:00")).map_or(0, |s| s as u64);
    let mut cache: HashMap<String, File> = fs::read(home.join(CACHE))
        .ok()
        .and_then(|raw| serde_json::from_slice::<(u32, _)>(&raw).ok())
        .filter(|(format, _)| *format == FORMAT)
        .map(|(_, files)| files)
        .unwrap_or_default();
    let mut paths = Vec::new();
    files(&claude.join("projects"), &mut paths);
    let before = cache.len();
    let there: HashSet<String> = paths.iter().map(|(p, _)| p.to_string_lossy().into_owned()).collect();
    cache.retain(|path, _| there.contains(path));
    let gone = cache.len() != before;
    let (mut wanted, mut todo) = (Vec::new(), Vec::new());
    for (path, (mtime, size)) in paths {
        if mtime < from {
            continue;
        }
        let key = path.to_string_lossy().into_owned();
        if cache.get(&key).is_none_or(|f| f.size != size || f.mtime != mtime) {
            // A file that got shorter is another one.
            let file = cache.remove(&key).filter(|f| f.read <= size).unwrap_or_default();
            todo.push(Todo { path, key: key.clone(), size, mtime, file });
        }
        wanted.push(key);
    }
    let changed = gone || !todo.is_empty();
    let known = cache.values().chain(todo.iter().map(|t| &t.file)).flat_map(|f| f.own.iter().copied()).collect();
    cache.extend(read_all(todo, if game::playing().is_empty() { THREADS } else { 1 }, &Mutex::new(known)));
    let mut out = Usage::default();
    for f in wanted.iter().filter_map(|key| cache.get(key)) {
        for (into, from_file) in [(&mut out.main, &f.main), (&mut out.advisor, &f.advisor)] {
            for (day, models) in from_file.iter().filter(|(d, _)| d.as_str() >= since) {
                for (model, c) in models {
                    add(into, day, model, *c);
                }
            }
        }
        for (s, n) in &f.turns {
            *out.turns.entry(*s).or_default() += n;
        }
    }
    if changed && let Ok(raw) = serde_json::to_vec(&(FORMAT, &cache)) {
        let _ = wisply_core::note(home.join(CACHE), raw);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_advisor_and_turn_time_come_out_of_a_transcript() {
        let answer = r#"{"type":"assistant","timestamp":"2026-12-03T10:00:09.000Z","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":2,"cache_creation_input_tokens":10,"cache_creation":{"ephemeral_1h_input_tokens":8},"cache_read_input_tokens":100,"output_tokens":7,"iterations":[{"type":"advisor_message","model":"claude-opus-5-5","input_tokens":50,"output_tokens":5},{"type":"message","input_tokens":2}]}}}"#;
        let asked = r#"{"type":"user","timestamp":"2026-12-03T10:00:05.000Z","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#;
        let mut f = File::default();
        let seen = Seen::default();
        [asked, answer, answer].iter().for_each(|line| f.line(line, &seen));
        assert_eq!(f.main["2026-12-03"]["claude-sonnet-5-5"], [1, 2, 10, 100, 7, 8]);
        assert_eq!(f.advisor["2026-12-03"]["claude-opus-5-5"], [1, 50, 0, 0, 5, 0]);
        assert_eq!(f.turns.get(&4), Some(&1));
        let u = Usage { turns: f.turns, ..Usage::default() };
        assert_eq!(u.turn_seconds(), Some(4));
        assert_eq!(Usage::default().turn_seconds(), None);
    }

    #[test]
    fn an_answer_belongs_to_the_day_on_the_users_clock() {
        let midnight = wisply_core::local_to_utc(stamp_secs("2026-12-04 00:00:00").unwrap());
        let mut f = File::default();
        for (id, at) in [("a", midnight - 1), ("b", midnight + 1)] {
            let [day, rest] = [at.div_euclid(86_400), at.rem_euclid(86_400)];
            let line = format!(
                r#"{{"type":"assistant","timestamp":"{}T{:02}:{:02}:{:02}.000Z","message":{{"id":"{id}","model":"m","usage":{{"output_tokens":1}}}}}}"#,
                super::super::date_of(day),
                rest / 3600,
                rest / 60 % 60,
                rest % 60
            );
            f.line(&line, &Seen::default());
        }
        assert_eq!(f.main.keys().map(String::as_str).collect::<Vec<_>>(), ["2026-12-03", "2026-12-04"]);
    }

    #[test]
    fn a_chat_that_grew_is_read_on_and_nothing_counts_twice() {
        let base = std::env::temp_dir().join(format!("wisply-usage-{}", std::process::id()));
        let (home, dir) = (base.join("home"), base.join("claude/projects/p"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&dir).unwrap();
        let line = |id: &str| {
            format!(
                "{{\"type\":\"assistant\",\"timestamp\":\"2026-12-03T10:00:09.000Z\",\"message\":{{\"id\":\"{id}\",\
                 \"model\":\"claude-sonnet-5-5\",\"usage\":{{\"input_tokens\":1,\"output_tokens\":2}}}}}}\n"
            )
        };
        let chat = dir.join("a.jsonl");
        let sum = |text: String| {
            fs::write(&chat, text).unwrap();
            load(&home, &base.join("claude"), "").main.get("2026-12-03").map(|m| m["claude-sonnet-5-5"])
        };
        let first = line("m1");
        assert_eq!(sum(first.clone()), Some([1, 1, 0, 0, 2, 0]));
        // The same answer goes on in the next line, and the one after it is not written to its end yet.
        let grown = format!("{first}{first}{}", line("m2"));
        assert_eq!(sum(format!("{grown}{}", &line("m3")[..60])), Some([2, 2, 0, 0, 4, 0]));
        assert_eq!(sum(format!("{grown}{}", line("m3"))), Some([3, 3, 0, 0, 6, 0]));
        assert_eq!(sum(line("m9")), Some([1, 1, 0, 0, 2, 0]), "a shorter file is another one");
        // A copy of the chat that went on: only its new answer is one more.
        fs::create_dir_all(dir.join("a/remote-control")).unwrap();
        let copy = dir.join("a/remote-control/a.jsonl");
        fs::write(&copy, format!("{}{}", line("m9"), line("m10"))).unwrap();
        assert_eq!(sum(line("m9")), Some([2, 2, 0, 0, 4, 0]));
        assert_eq!(sum(format!("{}{}", line("m9"), line("m11"))), Some([3, 3, 0, 0, 6, 0]));
        fs::remove_file(&copy).unwrap();
        fs::remove_file(&chat).unwrap();
        assert!(load(&home, &base.join("claude"), "").main.is_empty());
        let _ = fs::remove_dir_all(&base);
    }
}
