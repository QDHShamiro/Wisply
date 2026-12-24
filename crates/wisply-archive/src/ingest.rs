use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{OptionalExtension, params};

use crate::pieces::{Piece, chunks, split};
use crate::store::{Archive, Result, Writer, hash};

const SLICE: usize = 8 << 20;
const COMMIT: u64 = 32 << 20;
const TAIL: u64 = 4096;
const SETTLED: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Append,
    Snapshot,
}

#[derive(Debug, Clone)]
pub struct Source {
    pub path: PathBuf,
    pub kind: &'static str,
    pub mode: Mode,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Synced {
    pub files: usize,
    pub bytes: u64,
    pub failed: usize,
    pub stopped: bool,
}

struct Known {
    id: i64,
    done: u64,
    tail: Vec<u8>,
    mtime: i64,
}

fn secs(at: SystemTime) -> i64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_nanos() / 1_000_000).unwrap_or(0))
}

fn known(w: &Writer, path: &str) -> Result<Option<Known>> {
    let found =
        w.db.prepare_cached("SELECT id, done, tail, mtime FROM doc WHERE path=?1 ORDER BY id DESC LIMIT 1")?
            .query_row([path], |r| {
                Ok(Known { id: r.get(0)?, done: r.get::<_, i64>(1)? as u64, tail: r.get(2)?, mtime: r.get(3)? })
            })
            .optional()?;
    Ok(found)
}

fn new_doc(w: &Writer, path: &str, kind: &str) -> Result<i64> {
    let now = secs(SystemTime::now());
    w.db.prepare_cached(
        "INSERT INTO doc(path, kind, made, changed, mtime, done, tail, bytes) VALUES(?1, ?2, ?3, ?3, 0, 0, x'', 0)",
    )?
    .execute(params![path, kind, now])?;
    Ok(w.db.last_insert_rowid())
}

fn push_number(list: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        list.push((n & 0x7f) as u8 | 0x80);
        n >>= 7;
    }
    list.push(n as u8);
}

fn masked(text: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(text) {
        Ok(s) => wisply_memory::scrub_code(s).into_owned().into_bytes(),
        Err(_) => text.to_vec(),
    }
}

fn store_part(w: &mut Writer, doc: i64, raw: &[u8]) -> Result<u64> {
    let mut list = Vec::new();
    let mut kept = Vec::with_capacity(raw.len());
    let readable = std::str::from_utf8(raw).is_ok() && !raw.contains(&0);
    if readable {
        for piece in split(raw) {
            match piece {
                Piece::Text(text) => {
                    let text = masked(text);
                    for chunk in chunks(&text) {
                        push_number(&mut list, (w.put(chunk, false, doc)? as u64) << 1);
                    }
                    kept.extend_from_slice(&text);
                }
                Piece::Packed(bytes) => {
                    push_number(&mut list, (w.put(&bytes, true, doc)? as u64) << 1 | 1);
                    crate::pieces::encode(&bytes, &mut kept);
                }
            }
        }
    } else {
        push_number(&mut list, (w.put(raw, true, doc)? as u64) << 1);
        kept.extend_from_slice(raw);
    }
    let packed = zstd::bulk::compress(&list, 3)?;
    w.db.prepare_cached(
        "INSERT INTO part(doc, n, list, bytes, hash) VALUES(?1, (SELECT count(*) FROM part WHERE doc=?1), ?2, ?3, ?4)",
    )?
    .execute(params![doc, packed, kept.len() as i64, hash(&kept)])?;
    Ok(kept.len() as u64)
}

fn moved(w: &Writer, doc: i64, done: u64, tail: &[u8], mtime: i64, added: u64) -> Result<()> {
    w.db.prepare_cached("UPDATE doc SET done=?2, tail=?3, mtime=?4, changed=?5, bytes=bytes+?6 WHERE id=?1")?
        .execute(params![doc, done as i64, tail, mtime, secs(SystemTime::now()), added as i64])?;
    Ok(())
}

fn tail_at(file: &mut File, done: u64) -> Result<Vec<u8>> {
    let from = done.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(from))?;
    let mut buf = vec![0; (done - from) as usize];
    file.read_exact(&mut buf)?;
    Ok(hash(&buf))
}

struct Ingest<'a, 'w> {
    w: &'w mut Writer<'a>,
    pending: u64,
    since: Instant,
    hold: Duration,
    done: Synced,
}

impl Ingest<'_, '_> {
    fn count(&mut self, bytes: u64) -> Result<()> {
        self.done.bytes += bytes;
        self.pending += bytes;
        if self.pending >= COMMIT { self.save() } else { self.save_in_time() }
    }

    fn save_in_time(&mut self) -> Result<()> {
        if self.since.elapsed() >= self.hold { self.save() } else { Ok(()) }
    }

    fn save(&mut self) -> Result<()> {
        self.w.commit()?;
        self.pending = 0;
        self.since = Instant::now();
        Ok(())
    }

    fn append(&mut self, src: &Source, path: &str, stop: &dyn Fn() -> bool) -> Result<()> {
        let meta = fs::metadata(&src.path)?;
        let (len, at) = (meta.len(), meta.modified()?);
        let mtime = secs(at);
        self.w.begin()?;
        let found = known(self.w, path)?;
        if found.as_ref().is_some_and(|k| k.done == len && k.mtime == mtime) || len == 0 {
            return Ok(());
        }
        let settled = at.elapsed().is_ok_and(|age| age >= SETTLED);
        let mut file = File::open(&src.path)?;
        let (mut doc, mut start) = (None, 0);
        if let Some(k) = found
            && len >= k.done
            && tail_at(&mut file, k.done)? == k.tail
        {
            (doc, start) = (Some(k.id), k.done);
        }
        file.seek(SeekFrom::Start(start))?;
        let mut reader = BufReader::with_capacity(1 << 20, file);
        let mut slice = Vec::new();
        let mut counted = false;
        loop {
            slice.clear();
            while slice.len() < SLICE {
                let before = slice.len();
                if reader.read_until(b'\n', &mut slice)? == 0 {
                    break;
                }
                if slice.last() != Some(&b'\n') && !settled {
                    slice.truncate(before);
                    break;
                }
            }
            if slice.is_empty() {
                return Ok(());
            }
            self.w.begin()?;
            let id = match doc {
                Some(id) => id,
                None => new_doc(self.w, path, src.kind)?,
            };
            doc = Some(id);
            let added = store_part(self.w, id, &slice)?;
            start += slice.len() as u64;
            let mut again = File::open(&src.path)?;
            let tail = tail_at(&mut again, start)?;
            moved(self.w, id, start, &tail, mtime, added)?;
            if !counted {
                self.done.files += 1;
                counted = true;
            }
            self.count(slice.len() as u64)?;
            if stop() {
                return Ok(());
            }
        }
    }

    fn snapshot(&mut self, src: &Source, path: &str) -> Result<()> {
        let meta = fs::metadata(&src.path)?;
        let (len, mtime) = (meta.len(), secs(meta.modified()?));
        self.w.begin()?;
        let found = known(self.w, path)?;
        if found.as_ref().is_some_and(|k| k.done == len && k.mtime == mtime) || len == 0 {
            return Ok(());
        }
        let raw = fs::read(&src.path)?;
        let whole = hash(&raw);
        if let Some(k) = found.filter(|k| k.tail == whole) {
            return moved(self.w, k.id, raw.len() as u64, &whole, mtime, 0);
        }
        let id = new_doc(self.w, path, src.kind)?;
        let added = store_part(self.w, id, &raw)?;
        moved(self.w, id, raw.len() as u64, &whole, mtime, added)?;
        self.done.files += 1;
        self.count(raw.len() as u64)
    }
}

pub(crate) fn name(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Archive {
    pub fn sync(&self, sources: &[Source], stop: &dyn Fn() -> bool) -> Result<Synced> {
        let mut w = Writer::new(self);
        let mut run = Ingest { w: &mut w, pending: 0, since: Instant::now(), hold: self.hold, done: Synced::default() };
        for src in sources {
            if stop() {
                run.done.stopped = true;
                break;
            }
            let path = name(&src.path);
            let got = match src.mode {
                Mode::Append => run.append(src, &path, stop),
                Mode::Snapshot => run.snapshot(src, &path),
            };
            match got {
                Ok(()) => {}
                Err(crate::Error::Io(_)) => run.done.failed += 1,
                Err(e) => return Err(e),
            }
            run.save_in_time()?;
        }
        let done = run.done;
        w.commit()?;
        Ok(done)
    }
}
