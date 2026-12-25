use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const STATE_MAX_LINES: usize = 400;
const STATE_KEEP: Duration = Duration::from_secs(7 * 86_400);
const STATE_KEEP_ROWS: usize = 300;
const SHRINK_MIN_BYTES: u64 = STATE_MAX_LINES as u64 * 16;
// How long a hook waits in line for the state lock before it gives up and drops its entry.
const LOCK_WAIT: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub struct Seen {
    pub size: u64,
    pub mtime: u64,
    pub hash: u64,
    pub at: u64,
    pub cut: bool,
}

#[derive(Default)]
pub struct Table {
    pub seen: HashMap<(String, u64, u64), Seen>,
    pub edited: HashSet<String>,
    /// Files whose cut text has not been looked at again yet, with the name of the full text.
    pub kept: HashMap<String, String>,
    /// True once this chat heard that Edit is cheaper than Write.
    pub told: bool,
}

impl Table {
    fn apply(&mut self, line: &str) {
        let f: Vec<&str> = line.split('\t').collect();
        match f.as_slice() {
            ["C"] => {
                self.seen.clear();
                self.edited.clear();
                self.kept.clear();
                self.told = false;
            }
            ["T"] => self.told = true,
            ["E", path] => {
                self.seen.retain(|k, _| k.0 != *path);
                self.edited.insert((*path).to_string());
                self.kept.remove(*path);
            }
            ["K", path, name] => {
                self.kept.insert((*path).to_string(), (*name).to_string());
            }
            ["K", path] => {
                self.kept.remove(*path);
            }
            ["R", path, start, count, size, mtime, hash, at, cut] => {
                let parsed = (|| {
                    Some((
                        (path.to_string(), start.parse().ok()?, count.parse().ok()?),
                        Seen {
                            size: size.parse().ok()?,
                            mtime: mtime.parse().ok()?,
                            hash: hash.parse().ok()?,
                            at: at.parse().ok()?,
                            cut: *cut == "1",
                        },
                    ))
                })();
                if let Some((key, seen)) = parsed {
                    self.seen.insert(key, seen);
                }
            }
            _ => {}
        }
    }

    fn trim(&mut self) {
        if self.seen.len() <= STATE_KEEP_ROWS {
            return;
        }
        let mut ages: Vec<u64> = self.seen.values().map(|s| s.at).collect();
        ages.sort_unstable_by(|a, b| b.cmp(a));
        let oldest = ages[STATE_KEEP_ROWS - 1];
        let mut room = STATE_KEEP_ROWS - ages.iter().filter(|at| **at > oldest).count();
        self.seen.retain(|_, s| {
            let tied = s.at == oldest && room > 0;
            room -= usize::from(tied);
            s.at > oldest || tied
        });
    }

    fn lines(&self) -> Vec<String> {
        let mut out: Vec<String> = self.edited.iter().map(|p| format!("E\t{p}")).collect();
        for ((path, start, count), s) in &self.seen {
            out.push(record(path, *start, *count, s));
        }
        out.extend(self.kept.iter().map(|(path, name)| format!("K\t{path}\t{name}")));
        out.extend(self.told.then(|| "T".to_string()));
        out
    }
}

pub fn record(path: &str, start: u64, count: u64, s: &Seen) -> String {
    format!("R\t{path}\t{start}\t{count}\t{}\t{}\t{}\t{}\t{}", s.size, s.mtime, s.hash, s.at, u8::from(s.cut))
}

/// The table of a session, or of one subagent: it runs under the session id of its parent but sees none of its texts.
pub fn state_file(state: &Path, sid: &str, agent: Option<&str>) -> PathBuf {
    let who = agent.map_or_else(|| crate::hook::fnv(&[sid]), |agent| crate::hook::fnv(&[sid, agent]));
    state.join("reads").join(format!("{who:016x}.tsv"))
}

pub fn load(file: &Path) -> Table {
    let mut table = Table::default();
    fs::read_to_string(file).unwrap_or_default().lines().for_each(|line| table.apply(line));
    for part in parts(file) {
        fs::read_to_string(part).unwrap_or_default().lines().for_each(|line| table.apply(line));
    }
    table
}

/// Entries a hook wrote beside the table because another hook held it too long (`<table>.<pid>-<ns>.part`).
pub(crate) fn parts(file: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (file.parent(), file.file_stem().and_then(|s| s.to_str())) else { return Vec::new() };
    let prefix = format!("{stem}.");
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "part")
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(&prefix))
        })
        .collect();
    found.sort();
    found
}

/// Writes the entries beside the table in one step (temp file, then rename), so a reader never sees half of them.
fn spill(file: &Path, text: &str) {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let part = file.with_extension(format!("{}-{ns}.part", std::process::id()));
    let temp = part.with_extension("tmp");
    if fs::write(&temp, text).is_ok() && fs::rename(&temp, &part).is_err() {
        let _ = fs::remove_file(&temp);
    }
}

fn open_state(file: &Path) -> Option<File> {
    let open = || OpenOptions::new().create(true).truncate(false).read(true).write(true).open(file);
    let handle = match open() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(dir) = file.parent() {
                let _ = fs::create_dir_all(dir);
                sweep(dir);
            }
            open()
        }
        other => other,
    };
    let handle = handle.ok()?;
    crate::filelock::within(handle, LOCK_WAIT)
}

pub fn append(file: &Path, lines: &[String]) {
    let mut text = lines.join("\n");
    text.push('\n');
    let Some(mut f) = open_state(file) else {
        // Another hook held the table past the wait (a slow disk, a busy PC): keep the entries beside it.
        spill(file, &text);
        return;
    };
    let waiting = parts(file);
    let mut earlier: String = waiting.iter().filter_map(|p| fs::read_to_string(p).ok()).collect();
    earlier.push_str(&text);
    let text = earlier;
    let Ok(size) = f.seek(SeekFrom::End(0)) else { return };
    if f.write_all(text.as_bytes()).is_err() {
        return;
    }
    for p in &waiting {
        let _ = fs::remove_file(p);
    }
    if size + (text.len() as u64) < SHRINK_MIN_BYTES {
        return;
    }
    let mut all = String::new();
    if f.seek(SeekFrom::Start(0)).is_err() || f.read_to_string(&mut all).is_err() {
        return;
    }
    if all.lines().count() <= STATE_MAX_LINES {
        return;
    }
    let mut table = Table::default();
    all.lines().for_each(|line| table.apply(line));
    table.trim();
    let mut small = table.lines().join("\n");
    small.push('\n');
    if f.seek(SeekFrom::Start(0)).is_ok() && f.write_all(small.as_bytes()).is_ok() {
        let _ = f.set_len(small.len() as u64);
    }
}

pub fn sweep(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.is_some_and(|age| age > STATE_KEEP) {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn stat(path: &str) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    Some((meta.len(), mtime))
}

pub fn normal(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    if cfg!(windows) { slashed.to_lowercase() } else { slashed }
}

pub fn valid(path: &str) -> bool {
    !path.is_empty() && !path.contains(['\t', '\n'])
}
