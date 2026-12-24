//! What git knows about a checkout, read from its files without starting it: a start takes 15 ms on a quiet computer and
//! up to a second on a busy one, and a question about code needs several. What only git reads right, like a split index
//! or an ignore file its settings name, is left to it.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use ignore::{WalkBuilder, WalkState};

/// With one of these git looks elsewhere.
const ELSEWHERE: [&str; 4] = ["GIT_DIR", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE"];
/// Settings of a repository that change what it lists, or how it keeps its names.
const SPECIAL: [&str; 5] = ["excludesfile", "objectformat", "refstorage", "worktree", "worktreeconfig"];
const THREADS: usize = 4;
/// Before the name of a file in the index: ten numbers, its hash and its flags.
const ENTRY: usize = 62;

pub struct Repo {
    root: PathBuf,
    /// The git folder of this checkout, and the one all checkouts of the repository share.
    own: PathBuf,
    shared: PathBuf,
    /// Where `root` lies in the checkout: empty for its top folder, else like `crates/core/`.
    below: String,
    any_case: bool,
}

fn moved() -> bool {
    ELSEWHERE.iter().any(|name| env::var_os(name).is_some())
}

fn top_of(root: &Path) -> Option<&Path> {
    root.ancestors().find(|dir| dir.join(".git").exists())
}

/// There is nothing to ask git here.
pub fn outside(root: &Path) -> bool {
    root.is_absolute() && !moved() && top_of(root).is_none()
}

fn slashed(path: &Path) -> String {
    let name = path.to_string_lossy();
    if cfg!(windows) { name.replace('\\', "/") } else { name.into_owned() }
}

/// Whether names count in any case; nothing when a setting is left to git.
fn any_case(config: &str) -> Option<bool> {
    let mut any = false;
    for line in config.lines().map(|line| line.trim().to_lowercase()) {
        let (name, value) = line.split_once('=').map_or((line.as_str(), ""), |(name, value)| (name.trim(), value));
        if line.starts_with("[include") || SPECIAL.contains(&name) {
            return None;
        }
        if name == "ignorecase" {
            any = value.trim() == "true";
        }
    }
    Some(any)
}

fn number(data: &[u8], at: usize) -> Option<usize> {
    let four: [u8; 4] = data.get(at..at + 4)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(four)).ok()
}

/// How much of the name before goes away in the fourth version of the index, and where that number ends.
fn shorter(data: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let mut byte = *data.get(at)?;
    let mut cut = usize::from(byte & 127);
    while byte & 128 != 0 {
        at += 1;
        byte = *data.get(at)?;
        cut = (cut.checked_add(1)? << 7) + usize::from(byte & 127);
    }
    Some((cut, at + 1))
}

/// The names in an index file; nothing when it holds what only git understands.
fn names(data: &[u8]) -> Option<Vec<String>> {
    let version = number(data, 4).filter(|v| data.starts_with(b"DIRC") && (2..=4).contains(v))?;
    let (mut all, mut name, mut at) = (Vec::new(), Vec::new(), 12);
    for _ in 0..number(data, 8)? {
        let start = at;
        let more = data.get(at + ENTRY - 2)? & 0x40 != 0;
        at += if more { ENTRY + 2 } else { ENTRY };
        if version == 4 {
            let (cut, end) = shorter(data, at)?;
            name.truncate(name.len().checked_sub(cut)?);
            at = end;
        } else {
            name.clear();
        }
        let len = data.get(at..)?.iter().position(|byte| *byte == 0)?;
        name.extend_from_slice(&data[at..at + len]);
        at = if version == 4 { at + len + 1 } else { start + (at + len - start) / 8 * 8 + 8 };
        all.push(String::from_utf8_lossy(&name).into_owned());
    }
    // A part whose name starts with a small letter changes what the list means. The last 20 bytes are a hash.
    while at + 28 <= data.len() {
        if !data[at].is_ascii_uppercase() {
            return None;
        }
        at += 8 + number(data, at + 4)?;
    }
    // A file in conflict is there up to three times.
    all.dedup();
    Some(all)
}

fn is_repo(dir: &Path) -> bool {
    let git = dir.join(".git");
    fs::metadata(&git).is_ok_and(|meta| meta.is_file() || git.join("HEAD").exists())
}

impl Repo {
    /// The checkout a folder lies in; nothing without one, and when git has to be asked.
    pub fn of(root: &Path) -> Option<Repo> {
        if !root.is_absolute() || moved() {
            return None;
        }
        let top = top_of(root)?;
        let mut own = top.join(".git");
        if own.is_file() {
            own = top.join(fs::read_to_string(&own).ok()?.trim().strip_prefix("gitdir:")?.trim());
        }
        let shared = fs::read_to_string(own.join("commondir")).map_or_else(|_| own.clone(), |to| own.join(to.trim()));
        let any_case = any_case(&fs::read_to_string(shared.join("config")).ok()?)?;
        let mut below = slashed(root.strip_prefix(top).ok()?);
        if !below.is_empty() {
            below.push('/');
        }
        Some(Repo { root: root.to_path_buf(), own, shared, below, any_case })
    }

    /// `git ls-files -c .`
    pub fn tracked(&self) -> Option<Vec<String>> {
        let all = match fs::read(self.own.join("index")) {
            Ok(data) => names(&data)?,
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(_) => return None,
        };
        if self.below.is_empty() {
            return Some(all);
        }
        let here: Vec<String> =
            all.iter().filter_map(|name| name.strip_prefix(&self.below)).map(String::from).collect();
        // It may be a folder git ignores as a whole, and the rules for that stand above it.
        (!here.is_empty()).then_some(here)
    }

    fn same(&self, name: &str) -> String {
        if self.any_case { name.to_lowercase() } else { name.to_string() }
    }

    /// `git ls-files -o --exclude-standard .` without the folders in `skip`: the files git neither keeps nor ignores,
    /// and another repository in here as `name/`. What is not found by `until` stays out.
    pub fn loose(&self, skip: &[&str], until: Option<Instant>) -> Option<Vec<String>> {
        let known: HashSet<String> = self.tracked()?.iter().map(|name| self.same(name)).collect();
        let found = Mutex::new(Vec::new());
        let visit = |entry: &ignore::DirEntry| {
            let name = entry.file_name();
            if entry.depth() == 0 {
                return WalkState::Continue;
            }
            let Some(path) = entry.path().strip_prefix(&self.root).ok().filter(|_| name != ".git").map(slashed) else {
                return WalkState::Skip;
            };
            let keep = |path: String| found.lock().unwrap_or_else(PoisonError::into_inner).push(path);
            let own = self.same(&path);
            if !entry.file_type().is_some_and(|kind| kind.is_dir()) {
                if !known.contains(&own) {
                    keep(path);
                }
                return WalkState::Continue;
            }
            if skip.iter().any(|dir| name == *dir) {
                return WalkState::Skip;
            }
            if !is_repo(entry.path()) || known.iter().any(|file| file.starts_with(&format!("{own}/"))) {
                return WalkState::Continue;
            }
            if !known.contains(&own) {
                keep(format!("{path}/"));
            }
            WalkState::Skip
        };
        let visit = &visit;
        let threads = std::thread::available_parallelism().map_or(1, usize::from).clamp(1, THREADS);
        let mut walk = WalkBuilder::new(&self.root);
        walk.hidden(false).ignore(false).ignore_case_insensitive(self.any_case).threads(threads);
        walk.build_parallel().run(|| {
            Box::new(move |entry| {
                if until.is_some_and(|t| Instant::now() >= t) {
                    return WalkState::Quit;
                }
                entry.map_or(WalkState::Continue, |entry| visit(&entry))
            })
        });
        let mut found = found.into_inner().unwrap_or_else(PoisonError::into_inner);
        found.sort_unstable();
        Some(found)
    }

    /// `git rev-parse HEAD`
    pub fn head(&self) -> Option<String> {
        let read = |path: PathBuf| fs::read_to_string(path).ok();
        let head = read(self.own.join("HEAD"))?;
        let hash = match head.trim().strip_prefix("ref:").map(str::trim) {
            None => head.trim().to_string(),
            Some(name) => match read(self.shared.join(name)) {
                Some(hash) => hash.trim().to_string(),
                None => {
                    let packed = read(self.shared.join("packed-refs"))?;
                    let line = packed.lines().find(|line| line.split_once(' ').is_some_and(|(_, of)| of == name))?;
                    line.split(' ').next()?.to_string()
                }
            },
        };
        (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
    }
}

#[cfg(test)]
mod tests;
