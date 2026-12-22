//! Keeps the skills that matter the same in every AI: the ones Wisply keeps and the ones used often.
//! The newest copy wins; every copy it replaces goes to `skills/.old` first.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::look::walk;
use super::{BYTES_MAX, FILES_MAX, MARK, NAME_MAX, SKILL, folders, keep, leaf, mirror, places, slash, store};
use crate::setup::place::copy_tree;

/// A skill used this often in Claude Code is worth keeping the same in every AI.
pub const MIN_USES: u64 = 2;
pub const DAYS: u64 = 30;
pub const EVERY_MIN: u64 = 10;
const OLD: &str = ".old";
const STATE: &str = ".sync.json";
const OLD_KEPT: usize = 5;
const MINE: &str = "wisply";
const FIRST_CHOICE: &str = "claude";

struct Copy {
    label: &'static str,
    dir: PathBuf,
    hash: u64,
    at: SystemTime,
    linked: bool,
}

fn copy_of(label: &'static str, dir: PathBuf) -> Option<Copy> {
    if !dir.join(SKILL).is_file() {
        return None;
    }
    let linked = fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_symlink());
    let mut files = Vec::new();
    walk(&dir, &dir, &mut files);
    files.sort();
    let (mut hash, mut at) = (DefaultHasher::new(), UNIX_EPOCH);
    for (rel, _) in files.iter().filter(|(rel, _)| rel != MARK) {
        let path = dir.join(rel);
        rel.hash(&mut hash);
        fs::read(&path).unwrap_or_default().hash(&mut hash);
        if let Ok(t) = fs::metadata(&path).and_then(|m| m.modified()) {
            at = at.max(t);
        }
    }
    Some(Copy { label, dir, hash: hash.finish(), at, linked })
}

/// Adds up name, size and time of every file below `dir`, so the order of the listing does not matter.
fn stamps(root: &Path, dir: &Path, sum: &mut u64) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            stamps(root, &path, sum);
            continue;
        }
        let mut one = DefaultHasher::new();
        path.strip_prefix(root).unwrap_or(&path).hash(&mut one);
        if let Ok(meta) = e.metadata() {
            meta.len().hash(&mut one);
            meta.modified().ok().hash(&mut one);
        }
        *sum = sum.wrapping_add(one.finish());
    }
}

/// Changes as soon as a file of a managed skill changes anywhere; reads folder listings only, no file.
pub fn mark(home: &Path, user: &Path, uses: &BTreeMap<String, u64>) -> u64 {
    let kept = folders(&store(home)).iter().map(|d| leaf(d)).collect::<Vec<_>>();
    let used = uses.iter().filter(|(name, n)| **n >= MIN_USES && plain_name(name)).map(|(name, _)| name.clone());
    let names: BTreeSet<String> = kept.into_iter().chain(used).collect();
    let mut all = DefaultHasher::new();
    for place in std::iter::once(store(home)).chain(places(user).into_iter().map(|(_, place)| place)) {
        for name in &names {
            let (dir, mut sum) = (place.join(name), 0);
            stamps(&dir, &dir, &mut sum);
            (name, dir.is_dir(), sum).hash(&mut all);
        }
    }
    all.finish()
}

/// Notes that a look found nothing new, for the "synced ... ago" of `wisply skill`.
pub fn still_the_same(home: &Path) {
    let file = store(home).join(STATE);
    let state = fs::read(&file).ok().and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
    let Some(mut state) = state.filter(Value::is_object) else { return };
    state["at"] = json!(secs());
    let _ = wisply_core::save(file, serde_json::to_vec_pretty(&state).unwrap_or_default());
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_MAX
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What one run did, for `wisply skill sync` and the state file.
#[derive(Default)]
pub struct Synced {
    pub kept: Vec<String>,
    pub used: Vec<String>,
    pub changed: Vec<String>,
    pub skipped: Vec<String>,
    pub dry: bool,
}

impl Synced {
    pub fn text(&self, home: &Path) -> String {
        let all = self.kept.len() + self.used.len();
        let skipped = self.skipped.iter().map(|s| format!("not synced: {s}"));
        if all == 0 {
            let none = format!(
                "ok: no skill to keep in sync yet (one is kept by wisply skill add, or used {MIN_USES}+ times in \
                 {DAYS} days)"
            );
            return std::iter::once(none).chain(skipped).collect::<Vec<_>>().join("\n");
        }
        let mut why = Vec::new();
        if !self.kept.is_empty() {
            why.push(format!("kept: {}", self.kept.join(", ")));
        }
        if !self.used.is_empty() {
            why.push(format!("used {MIN_USES}+ times in {DAYS} days: {}", self.used.join(", ")));
        }
        let are = if self.dry { "would be" } else { "are" };
        let mut lines = vec![format!("ok: {all} skill(s) {are} the same in every AI ({})", why.join("; "))];
        let verb = if self.dry { "would update" } else { "updated" };
        if self.changed.is_empty() {
            lines.push("nothing to update, every copy is the newest".into());
        } else {
            lines.extend(self.changed.iter().map(|c| format!("{verb}: {c}")));
            let old = slash(&store(home).join(OLD));
            lines.push(if self.dry {
                format!("nothing was written (without --dry, the copies it replaces go to {old})")
            } else {
                format!("the copies it replaced: {old}")
            });
        }
        lines.extend(skipped);
        lines.join("\n")
    }
}

/// Brings every managed skill to its newest copy in the store and in every AI; `dry` only says what it would do.
pub fn sync(home: &Path, user: &Path, uses: &BTreeMap<String, u64>, dry: bool) -> Synced {
    let spots = places(user);
    let kept = folders(&store(home)).iter().map(|d| leaf(d)).collect();
    let mut done = Synced { kept, dry, ..Synced::default() };
    for (name, n) in uses {
        let found = || spots.iter().any(|(_, place)| place.join(name).join(SKILL).is_file());
        if *n >= MIN_USES && plain_name(name) && !done.kept.contains(name) && found() {
            done.used.push(name.clone());
        }
    }
    let stamp = secs();
    let names: Vec<String> = done.kept.iter().chain(&done.used).cloned().collect();
    for name in &names {
        match one(home, &spots, name, stamp, !dry) {
            Ok(Some(line)) => done.changed.push(line),
            Ok(None) => {}
            Err(why) => done.skipped.push(format!("{name} ({why})")),
        }
    }
    let skipped: HashSet<&str> = done.skipped.iter().filter_map(|s| s.split(' ').next()).collect();
    done.used.retain(|n| !skipped.contains(n.as_str()));
    if !dry {
        let state = json!({"at": stamp, "kept": done.kept, "used": done.used, "changed": done.changed});
        let _ = wisply_core::save(store(home).join(STATE), serde_json::to_vec_pretty(&state).unwrap_or_default());
    }
    done
}

fn one(
    home: &Path,
    spots: &[(&'static str, PathBuf)],
    name: &str,
    stamp: u64,
    write: bool,
) -> Result<Option<String>, String> {
    let dir = store(home).join(name);
    let mine = copy_of(MINE, dir.clone());
    let theirs: Vec<Copy> = spots.iter().filter_map(|(label, place)| copy_of(label, place.join(name))).collect();
    let source = match &mine {
        None => theirs.iter().find(|c| c.label == FIRST_CHOICE).or_else(|| theirs.iter().max_by_key(|c| c.at)),
        Some(m) => theirs.iter().filter(|c| c.hash != m.hash && c.at > m.at).max_by_key(|c| c.at),
    };
    let Some(want) = source.or(mine.as_ref()).map(|c| c.hash) else { return Err("it is not in the store".into()) };
    let mut saved: HashSet<u64> = HashSet::new();
    let mut from = None;
    if let Some(src) = source {
        too_big(&src.dir)?;
        from = Some(src.label);
    }
    if let Some(src) = source.filter(|_| write) {
        if let Some(m) = &mine {
            back_up(home, name, m, stamp, &mut saved)?;
        }
        let mark = fs::read(dir.join(MARK)).ok().filter(|m| !m.is_empty()).unwrap_or_else(|| {
            serde_json::to_vec_pretty(&json!({"name": name, "from": src.label, "auto": true})).unwrap_or_default()
        });
        keep(home, &src.dir, &dir, false, &mark).map_err(|e| format!("cannot save it in {}: {e}", slash(&dir)))?;
    }
    let mut to: Vec<&str> = Vec::new();
    for (label, place) in spots {
        let there = place.join(name);
        let current = copy_of(label, there.clone());
        if current.as_ref().is_some_and(|c| c.hash == want || c.linked) {
            continue;
        }
        if write {
            if let Some(c) = &current {
                back_up(home, name, c, stamp, &mut saved)?;
            }
            mirror(&dir, &there).map_err(|e| format!("cannot write {}: {e}", slash(&there)))?;
        }
        if !to.contains(label) {
            to.push(label);
        }
    }
    if write {
        prune(&store(home).join(OLD).join(name));
    }
    Ok(match (from, to.is_empty()) {
        (None, true) => None,
        (Some(f), true) => Some(format!("{name} from {f}")),
        (f, false) => Some(format!("{name} from {} -> {}", f.unwrap_or(MINE), to.join(", "))),
    })
}

/// Only size stops a copy: style hints (`wisply skill check`) are the author's business.
fn too_big(dir: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    let bytes: u64 = files.iter().map(|(_, n)| n).sum();
    if files.len() > FILES_MAX || bytes > BYTES_MAX {
        let (has, most) = (crate::junk::size(bytes), crate::junk::size(BYTES_MAX));
        return Err(format!(
            "{} files with {has}, too much to copy into every AI (up to {FILES_MAX} files, {most})",
            files.len()
        ));
    }
    Ok(())
}

fn back_up(home: &Path, name: &str, copy: &Copy, stamp: u64, saved: &mut HashSet<u64>) -> Result<(), String> {
    if !saved.insert(copy.hash) {
        return Ok(());
    }
    let to = store(home).join(OLD).join(name).join(format!("{stamp}-{}", copy.label));
    copy_tree(&copy.dir, &to).map_err(|e| format!("no backup of the {} copy, so nothing was replaced: {e}", copy.label))
}

pub(super) fn prune(dir: &Path) {
    let mut old: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    old.sort();
    let extra = old.len().saturating_sub(OLD_KEPT);
    for gone in old.into_iter().take(extra) {
        let _ = fs::remove_dir_all(gone);
    }
}

/// One line about the last run for `wisply skill`.
pub fn status(home: &Path) -> Option<String> {
    let state: Value = serde_json::from_slice(&fs::read(store(home).join(STATE)).ok()?).ok()?;
    let at = state["at"].as_u64()?;
    let count = |key: &str| state[key].as_array().map_or(0, Vec::len);
    Some(format!(
        "{} of them are the same in every AI (newest copy wins, the old one goes to {}); synced {} ago, every \
         {EVERY_MIN} min, now: wisply skill sync",
        count("kept") + count("used"),
        slash(&store(home).join(OLD)),
        wisply_core::ago(secs().saturating_sub(at))
    ))
}

/// The managed names of the last run, to mark them in the list.
pub fn managed(home: &Path) -> Vec<String> {
    let Some(state) = fs::read(store(home).join(STATE)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return Vec::new();
    };
    ["kept", "used"]
        .iter()
        .flat_map(|key| state[*key].as_array().cloned().unwrap_or_default())
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}
