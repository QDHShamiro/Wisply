use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use half::f16;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use wisply_core::local_parts;

use super::nindex::{Lexical, NoteIndex, shared};
use super::text::{oneline, scrub, stop_word};
use super::vecs::Vecs;

pub const VEC_DIM: usize = 256;
const RRF_K: f64 = 60.0;
// The note closest in meaning gets points (`Scale`). Points by place in the list, as before, say nothing about how close
// a note is: of 1,936 written questions 83.5 % instead of 78.0 % had the right note in the first three.
/// The share of these points a search gives up when a word hit already covers the whole question: rare exact words
/// (names, flags, ids) are what the person means, and a small model does not know them.
const WORDS_FIRST: f64 = 0.4;
/// A note less close than this gets none of them.
const NEAR_FROM: f64 = 0.5;
/// When even the closest note is less close than this, it does not get all the points.
const NEAR_FULL: f64 = 0.7;
const POOL: usize = 60;
const PROJECT_BOOST: f64 = 1.3;
const USER_BOOST: f64 = 1.2;
const FRESH_BOOST: f64 = 0.5;
/// A note from the day a question names counts this much more.
const DATE_BOOST: f64 = 3.0;
/// Days after the named day that still count: a session is often saved a day or two after it ran.
const DAY_SPAN: i64 = 2;
const HALF_LIFE_S: f64 = 45.0 * 86_400.0;
const FOLD_POOL: usize = 3;
pub(crate) const BUSY: Duration = Duration::from_secs(15);
const BUSY_PAUSE: Duration = Duration::from_millis(20);
const TITLE_CHARS: usize = 200;
const WAL_KEEP: i64 = 8 << 20;
/// Up to this size the file is mapped into memory instead of read page by page. Its own cache is so small beside it that
/// the same pages were read over and over: 300 small questions took 165,619 reads and 0.9 s, mapped none and 0.2 s.
const MAPPED: i64 = 256 << 20;
pub(crate) const TASK_CHARS: usize = 300;
const FILE_SOURCES: &[&str] = &["vault", "claude", "files"];
const SCHEMA: &str = "
create table if not exists vecs(id integer primary key, v blob);
create index if not exists vecs_ids on vecs(id);
create table if not exists vec_moves(id integer primary key, n integer);
create index if not exists vec_moves_n on vec_moves(n);
create table if not exists notes(id integer primary key, project text, kind text, title text, body text,
  files text default '', source text, session text default '', created real, updated real, hits integer default 0,
  origin text default '');
create index if not exists notes_project on notes(project, updated);
create index if not exists notes_origin on notes(origin);
create index if not exists notes_updated on notes(updated);
create index if not exists notes_source on notes(source, kind, project, updated);
create virtual table if not exists notes_fts using fts5(title, body, content='notes', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2');
create trigger if not exists notes_ai after insert on notes begin
  insert into notes_fts(rowid, title, body) values (new.id, new.title, new.body); end;
create trigger if not exists notes_ad after delete on notes begin
  insert into notes_fts(notes_fts, rowid, title, body) values ('delete', old.id, old.title, old.body);
  delete from vecs where id = old.id; end;
create trigger if not exists notes_au after update of title, body on notes begin
  insert into notes_fts(notes_fts, rowid, title, body) values ('delete', old.id, old.title, old.body);
  insert into notes_fts(rowid, title, body) values (new.id, new.title, new.body);
  delete from vecs where id = old.id; end;
create table if not exists sessions(id text primary key, project text, cwd text, transcript text default '',
  started real, last real, ended integer default 0, offset integer default 0, learned real default 0,
  title text default '', summary text default '', next text default '', status text default 'open',
  tries integer default 0, retry_at real default 0, source text default 'live', why text default '',
  rejected text default '');
create index if not exists sessions_project on sessions(project, last);
create index if not exists sessions_last on sessions(last);
create index if not exists sessions_open on sessions(last) where status = 'open';
create table if not exists todos(id integer primary key, project text, list text default '', task text,
  status text default 'todo', note text default '', created real, updated real, origin text default '');
create index if not exists todos_project on todos(project, status);
create table if not exists meta(k text primary key, v text);
drop trigger if exists vecs_ai;
drop trigger if exists vecs_ad;
create trigger if not exists vecs_put after insert on vecs begin
  insert into meta(k, v) values ('vec_changes', '1') on conflict(k) do update set v = v + 1;
  insert into vec_moves(id, n) select new.id, cast(v as integer) from meta where k = 'vec_changes'
    on conflict(id) do update set n = excluded.n; end;
create trigger if not exists vecs_gone after delete on vecs begin
  insert into meta(k, v) values ('vec_changes', '1') on conflict(k) do update set v = v + 1;
  insert into vec_moves(id, n) select old.id, cast(v as integer) from meta where k = 'vec_changes'
    on conflict(id) do update set n = excluded.n; end;
create table if not exists lessons(sig text primary key, cmd text, target text, kind text, fix text,
  ups integer default 1, downs integer default 0, created real, updated real);
create table if not exists uses(note integer, session text, how text, n integer default 1, t real,
  primary key(note, session, how));
create index if not exists uses_t on uses(t);
create trigger if not exists notes_uses_ad after delete on notes begin delete from uses where note = old.id; end;
create table if not exists note_groups(note integer, grp text, by text default 'user', primary key(note, grp));
create index if not exists note_groups_grp on note_groups(grp);
create trigger if not exists notes_groups_ad after delete on notes begin delete from note_groups where note = old.id; end;
";
const MIGRATE: &[&str] = &[
    "alter table sessions add column why text default ''",
    "alter table sessions add column rejected text default ''",
    "alter table notes add column via text default ''",
    "alter table lessons add column last_sid text default ''",
    "alter table notes add column pinned integer default 0",
    "alter table notes add column superseded_by integer default 0",
    "alter table notes add column used integer default 0",
    "alter table notes add column hash text default ''",
    "create index if not exists notes_hash on notes(hash, project)",
    "create index if not exists notes_pinned on notes(project) where pinned = 1",
];

#[derive(Debug, Clone, Default)]
pub struct Note {
    pub id: i64,
    pub project: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub files: String,
    pub source: String,
    pub session: String,
    pub created: f64,
    pub updated: f64,
    pub hits: i64,
    pub origin: String,
    pub pinned: bool,
    pub superseded_by: i64,
    /// How often the note was opened in full (`recall <id>`).
    pub used: i64,
}

impl Note {
    pub fn path(&self) -> Option<&str> {
        if !FILE_SOURCES.contains(&self.source.as_str()) {
            return None;
        }
        let path = self.origin.split_once(':').map(|(_, p)| p)?;
        match path.rsplit_once('#') {
            Some((file, n)) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => Some(file),
            _ => Some(path),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub note: Note,
    pub score: f64,
    pub sim: Option<f32>,
    /// How much of the question the note answers, 0 to 1: its share of the words, or the meaning where that says more.
    pub cover: f64,
}

struct Cand {
    score: f64,
    sim: Option<f32>,
    lex: Option<Lexical>,
}

pub struct NewNote<'a> {
    pub project: &'a str,
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub source: &'a str,
    pub session: &'a str,
}

pub struct Store {
    pub(crate) db: Connection,
    pub(crate) vecs: Arc<RwLock<Vecs>>,
    /// `vec_changes` and the number of notes when every note had its vector.
    pub(crate) complete: Option<(i64, i64)>,
    lex: Arc<RwLock<NoteIndex>>,
    seen: Option<(i64, u64)>,
    pub(crate) clock: Option<f64>,
}

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

pub fn day(t: f64) -> String {
    let [_, m, d, ..] = local_parts(t);
    format!("{m:02}-{d:02}")
}

pub fn date(t: f64) -> String {
    let [y, m, d, ..] = local_parts(t);
    format!("{y:04}-{m:02}-{d:02}")
}

pub(crate) fn text(row: &Row, key: &str) -> String {
    row.get::<_, Option<String>>(key).ok().flatten().unwrap_or_default()
}

pub(crate) fn real(row: &Row, key: &str) -> f64 {
    row.get::<_, Option<f64>>(key).ok().flatten().unwrap_or(0.0)
}

pub(crate) fn note_of(row: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get("id")?,
        project: text(row, "project"),
        kind: text(row, "kind"),
        title: text(row, "title"),
        body: text(row, "body"),
        files: text(row, "files"),
        source: text(row, "source"),
        session: text(row, "session"),
        created: real(row, "created"),
        updated: real(row, "updated"),
        hits: row.get::<_, Option<i64>>("hits")?.unwrap_or(0),
        origin: text(row, "origin"),
        pinned: row.get::<_, Option<i64>>("pinned")?.unwrap_or(0) != 0,
        superseded_by: row.get::<_, Option<i64>>("superseded_by")?.unwrap_or(0),
        used: row.get::<_, Option<i64>>("used")?.unwrap_or(0),
    })
}

pub fn halves(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| f16::from_f32(*x).to_le_bytes()).collect()
}

fn prepare(db: &Connection) -> rusqlite::Result<()> {
    db.pragma_update(None, "journal_mode", "wal")?;
    db.pragma_update(None, "synchronous", "normal")?;
    // After a checkpoint the log file shrinks back to this size instead of keeping its largest size.
    db.pragma_update(None, "journal_size_limit", WAL_KEEP)?;
    db.pragma_update(None, "mmap_size", MAPPED)?;
    db.execute_batch(SCHEMA)?;
    for sql in MIGRATE {
        match db.execute(sql, []) {
            Err(e) if busy(&e) => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Drops the 3-letter prefix index of older stores: search adds `*` only from 4 letters, so no query used it,
/// and it held almost half the word index. Runs once; the freed pages go back to the disk right after.
fn lean_words(db: &Connection) {
    let old = |db: &Connection| {
        db.query_row("select sql like '%prefix=%' from sqlite_master where name = 'notes_fts'", [], |r| r.get(0))
            .unwrap_or(false)
    };
    if !old(db) || db.execute_batch("begin immediate").is_err() {
        return;
    }
    let done = !old(db)
        || db
            .execute_batch(
                "drop table notes_fts;
                 create virtual table notes_fts using fts5(title, body, content='notes', content_rowid='id',
                   tokenize='unicode61 remove_diacritics 2');
                 insert into notes_fts(notes_fts) values ('rebuild');",
            )
            .is_ok();
    let _ = db.execute_batch(if done { "commit" } else { "rollback" });
    if done {
        let _ = db.execute_batch("vacuum; pragma wal_checkpoint(truncate);");
    }
}

pub(crate) fn busy(e: &rusqlite::Error) -> bool {
    matches!(e.sqlite_error_code(), Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked))
}

impl Store {
    pub fn open(home: &Path) -> rusqlite::Result<Store> {
        let dir = home.join("memory");
        let _ = fs::create_dir_all(&dir);
        let db = Connection::open(dir.join("memory.db"))?;
        db.busy_timeout(BUSY)?;
        let until = Instant::now() + BUSY;
        while let Err(e) = prepare(&db) {
            if !busy(&e) || Instant::now() >= until {
                return Err(e);
            }
            std::thread::sleep(BUSY_PAUSE);
        }
        super::list::migrate(&db);
        super::tidy::backfill(&db);
        lean_words(&db);
        let key = dir.join("memory.db");
        Ok(Store { db, vecs: super::vecs::shared(&key), complete: None, lex: shared(&key), seen: None, clock: None })
    }

    pub fn note(&self, id: i64) -> rusqlite::Result<Option<Note>> {
        self.db.query_row("select * from notes where id = ?1", [id], note_of).optional()
    }

    /// The title and body as they are stored.
    pub(crate) fn prepared(&self, n: &NewNote) -> (String, String) {
        (oneline(&scrub(n.title), TITLE_CHARS), scrub(n.body).trim().to_string())
    }

    pub fn add_note(&mut self, n: &NewNote) -> rusqlite::Result<Option<i64>> {
        let (title, body) = self.prepared(n);
        if title.is_empty() {
            return Ok(None);
        }
        let t = now();
        let hash = super::tidy::note_hash(&title, &body);
        self.db.execute(
            "insert into notes(project, kind, title, body, files, source, session, created, updated, origin, hash) \
             values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, '', ?9)",
            params![
                n.project,
                if n.kind.is_empty() { "note" } else { n.kind },
                title,
                body,
                "[]",
                n.source,
                n.session,
                t,
                hash
            ],
        )?;
        Ok(Some(self.db.last_insert_rowid()))
    }

    pub fn forget(&mut self, id: i64) -> rusqlite::Result<Result<usize, String>> {
        if let Some(n) = self.note(id)?
            && let Some(path) = n.path()
        {
            return Ok(Err(format!("#{id} is the file {path}: edit or delete the file itself")));
        }
        Ok(Ok(self.db.execute("delete from notes where id = ?1", [id])?))
    }

    /// Hits and opens do not change the word index, so it needs no new sync.
    pub(crate) fn keep_stamp(&mut self) {
        if let Some((version, _)) = self.seen {
            self.seen = Some((version, self.db.total_changes()));
        }
    }

    /// Builds the word index anew at the next search, after projects changed.
    pub(crate) fn reindex(&mut self) {
        if let Ok(mut w) = self.lex.write() {
            *w = NoteIndex::default();
        }
        self.seen = None;
    }

    pub fn save_vecs(&mut self, pairs: &[(i64, Vec<f32>)]) -> rusqlite::Result<()> {
        let tx = self.db.transaction()?;
        for (id, v) in pairs {
            tx.execute("insert or replace into vecs(id, v) values (?1, ?2)", params![id, halves(v)])?;
        }
        tx.commit()
    }

    /// Saves the numbers of notes that still say what was read and tells how many did. One that changed or went in the
    /// meantime gets none: old numbers would stay with the new words until the next change.
    pub fn save_read(&mut self, read: &[(i64, String)], vecs: &[Vec<f32>]) -> rusqlite::Result<usize> {
        let tx = self.db.transaction()?;
        let mut saved = 0;
        for ((id, text), v) in read.iter().zip(vecs) {
            saved += tx.execute(
                "insert or replace into vecs(id, v) select id, ?2 from notes \
                 where id = ?1 and coalesce(title, '') || char(10) || coalesce(body, '') = ?3",
                params![id, halves(v), text],
            )?;
        }
        tx.commit()?;
        Ok(saved)
    }

    /// Goes up with every change of a vector, also by another program on this database.
    pub(crate) fn vec_changes(&self) -> rusqlite::Result<i64> {
        Ok(self.meta("vec_changes")?.and_then(|n| n.parse().ok()).unwrap_or(0))
    }

    fn lexical(&mut self, want: &[String], only: Option<&HashSet<i64>>) -> Option<Vec<Lexical>> {
        let version: i64 = self.db.query_row("pragma data_version", [], |r| r.get(0)).ok()?;
        let stamp = (version, self.db.total_changes());
        if self.seen != Some(stamp) || !self.lex.read().ok()?.ready() {
            let mut w = self.lex.write().ok()?;
            w.sync(&self.db).ok()?;
            w.prepare();
            self.seen = Some(stamp);
        }
        let r = self.lex.read().ok()?;
        if !r.ready() {
            return None;
        }
        Some(r.search(&r.members(want), POOL, only))
    }

    pub fn warm(&mut self) {
        let _ = self.lexical(&[], None);
    }

    fn words_only(&self, query: &str, only: Option<&HashSet<i64>>) -> rusqlite::Result<Vec<i64>> {
        let fq = super::text::fts_query(query);
        if fq.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.db.prepare_cached(
            "select rowid from notes_fts where notes_fts match ?1 order by bm25(notes_fts, 3.0, 1.0) limit ?2",
        )?;
        let cap = if only.is_some() { -1 } else { POOL as i64 };
        let ids = stmt
            .query_map(params![fq, cap], |r| r.get::<_, i64>(0))
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .unwrap_or_default();
        Ok(ids.into_iter().filter(|id| only.is_none_or(|set| set.contains(id))).take(POOL).collect())
    }

    /// Notes with a word that the normal search leaves out, like `wisply`. Empty when a better word is there.
    pub fn typed(&self, query: &str, limit: usize, only: Option<&HashSet<i64>>) -> rusqlite::Result<Vec<Note>> {
        let fq = super::text::fts_typed(query);
        if fq.is_empty() || !super::text::fts_query(query).is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.db.prepare_cached(
            "select rowid from notes_fts where notes_fts match ?1 order by bm25(notes_fts, 3.0, 1.0)",
        )?;
        let ids = stmt.query_map([&fq], |r| r.get::<_, i64>(0))?.collect::<Result<Vec<_>, _>>()?;
        let ids: Vec<i64> = ids.into_iter().filter(|id| only.is_none_or(|set| set.contains(id))).take(limit).collect();
        let mut notes = self.notes_by_id(&ids)?;
        Ok(ids.iter().filter_map(|id| notes.remove(id)).collect())
    }

    fn notes_by_id(&self, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Note>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let marks = vec!["?"; ids.len()].join(",");
        let mut stmt = self.db.prepare(&format!("select * from notes where id in ({marks})"))?;
        let rows = stmt.query_map(params_from_iter(ids.iter()), note_of)?;
        let mut out = HashMap::new();
        for n in rows {
            let n = n?;
            out.insert(n.id, n);
        }
        Ok(out)
    }

    fn vector_hits(
        &mut self,
        q: &[f32],
        (min_sim, lift): (f32, f32),
        only: Option<&HashSet<i64>>,
    ) -> rusqlite::Result<Vec<(f32, i64)>> {
        let now = self.vec_changes()?;
        if self.vecs.read().unwrap_or_else(PoisonError::into_inner).at() != Some(now) {
            let mut vecs = self.vecs.write().unwrap_or_else(PoisonError::into_inner);
            if vecs.at() != Some(now) {
                vecs.catch_up(&self.db, now)?;
            }
        }
        let mut all = self.vecs.read().unwrap_or_else(PoisonError::into_inner).nearest(q, POOL, only);
        all.iter_mut().for_each(|(sim, _)| *sim += lift);
        all.retain(|(sim, _)| *sim >= min_sim);
        Ok(all)
    }

    pub fn search(
        &mut self,
        query: &str,
        project: &str,
        limit: usize,
        vec: Option<&[f32]>,
        min_sim: f32,
    ) -> rusqlite::Result<Vec<Hit>> {
        self.search_in(query, project, limit, vec, min_sim, None)
    }

    /// Like `search`, but only notes in `only` are scored (a group): the filter runs inside the
    /// word index and the vector scan, so a small group is not crowded out of the candidate pool.
    pub fn search_in(
        &mut self,
        query: &str,
        project: &str,
        limit: usize,
        vec: Option<&[f32]>,
        min_sim: f32,
        only: Option<&HashSet<i64>>,
    ) -> rusqlite::Result<Vec<Hit>> {
        self.find(query, project, limit, (vec, min_sim), only, false)
    }

    /// Like `search_in`, but replaced notes and old unused imports are found too (`recall --all`).
    pub fn search_every(
        &mut self,
        query: &str,
        project: &str,
        limit: usize,
        vec: Option<&[f32]>,
        min_sim: f32,
        only: Option<&HashSet<i64>>,
    ) -> rusqlite::Result<Vec<Hit>> {
        self.find(query, project, limit, (vec, min_sim), only, true)
    }

    fn find(
        &mut self,
        query: &str,
        project: &str,
        limit: usize,
        (vec, min_sim): (Option<&[f32]>, f32),
        only: Option<&HashSet<i64>>,
        all: bool,
    ) -> rusqlite::Result<Vec<Hit>> {
        if only.is_some_and(HashSet::is_empty) {
            return Ok(Vec::new());
        }
        let want = super::rank::terms(query);
        let surface = super::rank::groups(&want);
        let mut cands: HashMap<i64, Cand> = HashMap::new();
        let words = want.iter().any(|t| !stop_word(t));
        let lexical = if words { self.lexical(&want, only) } else { None };
        match lexical {
            Some(hits) => {
                for h in hits {
                    let score = f64::from(h.score) / (RRF_K + 1.0);
                    cands.insert(h.id, Cand { score, sim: None, lex: Some(h) });
                }
            }
            None => {
                for (rank, id) in self.words_only(query, only)?.into_iter().enumerate() {
                    cands.insert(id, Cand { score: 1.0 / (RRF_K + rank as f64 + 1.0), sim: None, lex: None });
                }
            }
        }
        if let Some(q) = vec.filter(|q| q.len() == VEC_DIM) {
            let scale = super::rank::scale(self.read_by()?.as_deref());
            for (sim, id) in self.vector_hits(q, (min_sim, scale.lift), only)? {
                cands.entry(id).or_insert(Cand { score: 0.0, sim: None, lex: None }).sim = Some(sim);
            }
            let far: HashSet<i64> = cands.iter().filter(|(_, c)| c.sim.is_none()).map(|(id, _)| *id).collect();
            for (sim, id) in self.vecs.read().unwrap_or_else(PoisonError::into_inner).nearest(q, far.len(), Some(&far))
            {
                if let Some(c) = cands.get_mut(&id) {
                    c.sim = Some(sim + scale.lift);
                }
            }
            let covered = cands.values().filter_map(|c| c.lex.as_ref().map(|h| h.cover)).fold(0.0, f64::max);
            let points = scale.points * (1.0 - WORDS_FIRST * covered);
            let full = cands.values().filter_map(|c| c.sim).map(f64::from).fold(NEAR_FULL, f64::max);
            for c in cands.values_mut() {
                let near = c.sim.map_or(0.0, |s| ((f64::from(s) - NEAR_FROM) / (full - NEAR_FROM)).clamp(0.0, 1.0));
                c.score += points * near / (RRF_K + 1.0);
            }
        }
        let days = super::rank::dates(query);
        if cands.is_empty() {
            return Ok(Vec::new());
        }
        let t = self.clock.unwrap_or_else(now);
        let boost = |s: f64, cover: f64, proj: &str, user: bool, updated: f64| {
            let mut s = s * super::rank::weight(cover);
            if !project.is_empty() && proj == project {
                s *= PROJECT_BOOST;
            }
            if user {
                s *= USER_BOOST;
            }
            if !days.is_empty() && {
                let [_, nm, nd, ..] = local_parts(updated);
                let at = i64::from(nm * 31 + nd);
                days.iter().any(|&(m, d)| (0..=DAY_SPAN).contains(&(at - i64::from(m * 31 + d))))
            } {
                s *= DATE_BOOST;
            }
            s * (1.0 + FRESH_BOOST * 0.5f64.powf((t - updated).max(0.0) / HALF_LIFE_S))
        };
        let bare: Vec<i64> = cands.iter().filter(|(_, c)| c.lex.is_none()).map(|(id, _)| *id).collect();
        let loaded = self.notes_by_id(&bare)?;
        let mut ranked: Vec<(i64, f64, Option<f32>, f64)> = Vec::with_capacity(cands.len());
        for (id, c) in &cands {
            let (s, cover) = match (&c.lex, loaded.get(id)) {
                (Some(h), _) => {
                    let cover = h.cover.max(super::rank::semantic(c.sim));
                    (boost(c.score, cover, &h.project, h.user, h.updated), cover)
                }
                (None, Some(n)) => {
                    let cover = super::rank::coverage(n, &surface, c.sim);
                    (boost(c.score, cover, &n.project, n.source == "user", n.updated), cover)
                }
                (None, None) => continue,
            };
            ranked.push((*id, s, c.sim, cover));
        }
        // Notes too far away have no points at all: then the closer one comes first, and the order is always the same.
        ranked.sort_by(|a, b| {
            b.1.total_cmp(&a.1).then(b.2.unwrap_or(0.0).total_cmp(&a.2.unwrap_or(0.0))).then(b.0.cmp(&a.0))
        });
        ranked.truncate(limit * FOLD_POOL * 2);
        self.settle(&mut ranked, all)?;
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked.truncate(limit * FOLD_POOL);
        let ids: Vec<i64> = ranked.iter().map(|r| r.0).collect();
        let mut notes = self.notes_by_id(&ids)?;
        let out: Vec<Hit> = ranked
            .into_iter()
            .filter_map(|(id, score, sim, cover)| notes.remove(&id).map(|note| Hit { note, score, sim, cover }))
            .collect();
        Ok(super::rank::fold(out, limit))
    }
}

#[cfg(test)]
mod tests;
