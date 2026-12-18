use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use super::project::{project_of, root_of};
use super::store::{NewNote, Note, Store, now};
use super::text::similar;

pub const STALE_DAYS: f64 = 90.0;
const CLASH_KINDS: &[&str] = &["decision", "rule", "fact", "preference", "feedback"];
const CLASH_SIM: f64 = 0.34;
const CLASH_POOL: usize = 6;
const CLASH_SHOWN: usize = 3;
const BACKFILL: &str = "hash_v1";
const PRIME: u64 = 0x0100_0000_01b3;
const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
// Only pins weigh in: rule, decision and use weights moved no bench question into the top 3 (12/2026).
const PIN_BOOST: f64 = 1.3;
/// A note this well covered by the words was asked for by name, so it shows even when it is an old import.
const NAMED_COVER: f64 = 0.999;

/// What `add_unique` did: saved a new note, or found the same text already kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    New(i64),
    Same(i64),
}

impl Kept {
    pub fn id(self) -> i64 {
        match self {
            Kept::New(id) | Kept::Same(id) => id,
        }
    }
}

struct Facts {
    stale: bool,
    replaced: bool,
    pinned: bool,
}

/// Projectless notes that got a project from their files, and the ones that stay global.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tidy {
    pub derived: usize,
    pub global: usize,
}

/// The same words in the same order give the same hash, whatever the case or spacing.
pub fn note_hash(title: &str, body: &str) -> String {
    let mut h = BASIS;
    let text = format!("{title} {body}").to_lowercase();
    for word in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        for b in word.bytes().chain(std::iter::once(b' ')) {
            h = (h ^ u64::from(b)).wrapping_mul(PRIME);
        }
    }
    format!("{h:016x}")
}

/// Gives notes saved before the hash column their hash, once.
pub(crate) fn backfill(db: &Connection) {
    let done = db.query_row("select v from meta where k = ?1", [BACKFILL], |r| r.get::<_, String>(0)).optional();
    if matches!(done, Ok(Some(_))) {
        return;
    }
    let Ok(mut stmt) = db.prepare("select id, title, body from notes where hash is null or hash = ''") else { return };
    let rows: Vec<(i64, String, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    drop(stmt);
    let _ = db.execute_batch("begin");
    for (id, title, body) in rows {
        let _ = db.execute("update notes set hash = ?2 where id = ?1", params![id, note_hash(&title, &body)]);
    }
    let _ = db.execute("insert or replace into meta(k, v) values (?1, '1')", [BACKFILL]);
    let _ = db.execute_batch("commit");
}

impl Store {
    /// Saves a note unless the same text is already kept in the same project.
    pub fn add_unique(&mut self, n: &NewNote) -> rusqlite::Result<Option<Kept>> {
        let (title, body) = self.prepared(n);
        if title.is_empty() {
            return Ok(None);
        }
        let hash = note_hash(&title, &body);
        let mut stmt = self.db.prepare(
            "select id, title, body from notes where hash = ?1 and project = ?2 and superseded_by = 0 order by id",
        )?;
        let twins: Vec<(i64, String, String)> = stmt
            .query_map(params![hash, n.project], |r| {
                Ok((
                    r.get(0)?,
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                ))
            })?
            .collect::<Result<_, _>>()?;
        drop(stmt);
        // A note edited after it was hashed keeps its old hash, so the text itself decides.
        if let Some((id, ..)) = twins.into_iter().find(|(_, t, b)| note_hash(t, b) == hash) {
            return Ok(Some(Kept::Same(id)));
        }
        Ok(self.add_note(n)?.map(Kept::New))
    }

    /// Decisions, rules and facts close to `title` that a new note may contradict.
    pub fn clashes(&mut self, project: &str, kind: &str, title: &str) -> rusqlite::Result<Vec<Note>> {
        if !CLASH_KINDS.contains(&kind) {
            return Ok(Vec::new());
        }
        let hits = self.search_every(title, project, CLASH_POOL, None, 0.0, None)?;
        Ok(hits
            .into_iter()
            .map(|h| h.note)
            .filter(|n| {
                CLASH_KINDS.contains(&n.kind.as_str())
                    && n.source != "import"
                    && n.superseded_by == 0
                    && (n.project == project || n.project.is_empty())
                    && similar(&n.title, title) >= CLASH_SIM
                    && !other_subject(&n.title, title)
            })
            .take(CLASH_SHOWN)
            .collect())
    }

    /// Retires `old` for `new`: it leaves recall, and its pin moves to the new note.
    pub fn supersede(&mut self, old: i64, new: i64) -> rusqlite::Result<Result<Note, String>> {
        let Some(was) = self.note(old)? else { return Ok(Err(format!("no note #{old}"))) };
        if old == new {
            return Ok(Err("a note cannot replace itself".into()));
        }
        if let Some(path) = was.path() {
            return Ok(Err(format!("#{old} is the file {path}: edit or delete the file itself")));
        }
        self.db.execute("update notes set superseded_by = ?2, pinned = 0 where id = ?1", params![old, new])?;
        if was.pinned {
            self.db.execute("update notes set pinned = 1 where id = ?1", [new])?;
        }
        Ok(Ok(was))
    }

    /// Drops replaced notes and old unused imports (unless `all` or asked for by name), and lifts pinned ones.
    pub(crate) fn settle(&self, ranked: &mut Vec<(i64, f64, Option<f32>, f64)>, all: bool) -> rusqlite::Result<()> {
        if ranked.is_empty() {
            return Ok(());
        }
        let marks = vec!["?"; ranked.len()].join(",");
        let mut stmt = self.db.prepare_cached(&format!(
            "select id, source, hits, pinned, superseded_by, updated from notes where id in ({marks})"
        ))?;
        let cutoff = self.clock.unwrap_or_else(now) - STALE_DAYS * 86_400.0;
        let mut rows = stmt.query(params_from_iter(ranked.iter().map(|r| r.0)))?;
        let mut facts: HashMap<i64, Facts> = HashMap::with_capacity(ranked.len());
        while let Some(r) = rows.next()? {
            let source = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            let hits = r.get::<_, Option<i64>>(2)?.unwrap_or(0);
            let pinned = r.get::<_, Option<i64>>(3)?.unwrap_or(0) != 0;
            let replaced = r.get::<_, Option<i64>>(4)?.unwrap_or(0) != 0;
            let updated = r.get::<_, Option<f64>>(5)?.unwrap_or(0.0);
            let stale = source == "import" && hits == 0 && updated < cutoff;
            facts.insert(r.get(0)?, Facts { stale, replaced, pinned });
        }
        ranked.retain(|r| all || facts.get(&r.0).is_none_or(|f| !f.replaced && (!f.stale || r.3 >= NAMED_COVER)));
        for r in ranked.iter_mut() {
            if facts.get(&r.0).is_some_and(|f| f.pinned) {
                r.1 *= PIN_BOOST;
            }
        }
        Ok(())
    }

    /// Gives projectless notes the project of the files they touched; `apply` writes it.
    pub fn tidy_projects(&mut self, apply: bool) -> rusqlite::Result<Tidy> {
        let mut stmt = self.db.prepare("select id, files from notes where project = '' and source != 'vault'")?;
        let rows: Vec<(i64, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?
            .collect::<Result<_, _>>()?;
        drop(stmt);
        let mut dirs: HashMap<String, String> = HashMap::new();
        let mut found: Vec<(i64, String)> = Vec::new();
        let mut global = 0;
        for (id, files) in rows {
            let list: Vec<String> = serde_json::from_str(&files).unwrap_or_default();
            match owner(&list, &mut dirs) {
                Some(name) => found.push((id, name)),
                None => global += 1,
            }
        }
        if apply && !found.is_empty() {
            let tx = self.db.transaction()?;
            for (id, name) in &found {
                tx.execute("update notes set project = ?2 where id = ?1 and project = ''", params![id, name])?;
            }
            tx.commit()?;
            self.reindex();
        }
        Ok(Tidy { derived: found.len(), global })
    }
}

/// The project most of the files belong to; none when a file is not a full path.
fn owner(paths: &[String], dirs: &mut HashMap<String, String>) -> Option<String> {
    let mut votes: Vec<(String, usize)> = Vec::new();
    for f in paths {
        let parent = Path::new(f).parent().filter(|_| Path::new(f).is_absolute())?;
        let key = parent.to_string_lossy().into_owned();
        let name = dirs
            .entry(key.clone())
            .or_insert_with(|| if root_of(parent).is_some() { project_of(&key) } else { String::new() })
            .clone();
        if name.is_empty() {
            continue;
        }
        match votes.iter_mut().find(|(n, _)| *n == name) {
            Some((_, c)) => *c += 1,
            None => votes.push((name, 1)),
        }
    }
    let best = votes.iter().map(|(_, c)| *c).max()?;
    votes.into_iter().find(|(_, c)| *c == best).map(|(n, _)| n)
}

/// The first quoted part of a title (`'video/format'`, "x" or `x`), a quote opening a word only.
fn quoted(title: &str) -> Option<&str> {
    let mut prev = ' ';
    for (i, c) in title.char_indices() {
        if matches!(c, '\'' | '"' | '`') && !prev.is_alphanumeric() {
            let rest = &title[i + c.len_utf8()..];
            return rest.find(c).map(|end| &rest[..end]).filter(|s| !s.trim().is_empty());
        }
        prev = c;
    }
    None
}

/// Notes from one template ("... bei 'video/format': ...") share most words; a different quoted subject makes
/// them different notes, not a clash.
fn other_subject(a: &str, b: &str) -> bool {
    matches!((quoted(a), quoted(b)), (Some(x), Some(y)) if !x.eq_ignore_ascii_case(y))
}

#[cfg(test)]
mod tests;
