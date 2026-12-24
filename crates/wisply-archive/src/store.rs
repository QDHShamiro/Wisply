use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::ops::{Deref, Range};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::pieces::words;

pub const FILE: &str = "archive.db";
pub(crate) const STRIDE: i64 = 4096;
pub(crate) const LOOSE: i64 = 0;
pub(crate) const ALONE: i64 = -1;
const BLOCK: usize = 8 << 20;
const PACK: usize = 64 << 20;
const TEXT_LEVEL: i32 = 9;
const BLOB_LEVEL: i32 = 3;
const HASH: usize = 16;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS block(id INTEGER PRIMARY KEY, raw INTEGER NOT NULL, packed INTEGER NOT NULL,
  blob INTEGER NOT NULL, rows INTEGER NOT NULL, pack INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL DEFAULT 0,
  data BLOB NOT NULL);
CREATE INDEX IF NOT EXISTS block_loose ON block(blob, id) WHERE pack=0;
CREATE TABLE IF NOT EXISTS pack(id INTEGER PRIMARY KEY, raw INTEGER NOT NULL, data BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS seg(id INTEGER PRIMARY KEY, block INTEGER NOT NULL, off INTEGER NOT NULL,
  len INTEGER NOT NULL, doc INTEGER NOT NULL, how INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS seen(hash BLOB PRIMARY KEY, seg INTEGER NOT NULL) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS seg_block ON seg(block);
CREATE TABLE IF NOT EXISTS doc(id INTEGER PRIMARY KEY, path TEXT NOT NULL, kind TEXT NOT NULL,
  made INTEGER NOT NULL, changed INTEGER NOT NULL, mtime INTEGER NOT NULL, done INTEGER NOT NULL,
  tail BLOB NOT NULL, bytes INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS doc_path ON doc(path);
CREATE TABLE IF NOT EXISTS part(doc INTEGER NOT NULL, n INTEGER NOT NULL, list BLOB NOT NULL,
  bytes INTEGER NOT NULL, hash BLOB NOT NULL, PRIMARY KEY(doc, n)) WITHOUT ROWID;
CREATE VIRTUAL TABLE IF NOT EXISTS words USING fts5(w, content='', detail=none);
";

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
    Broken(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Db(e) => write!(f, "{e}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Broken(why) => f.write_str(why),
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Error {
        Error::Db(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn hash(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes)[..HASH].to_vec()
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Sizes {
    pub(crate) block: usize,
    pub(crate) pack: usize,
}

const SIZES: Sizes = Sizes { block: BLOCK, pack: PACK };
const HOLD: Duration = Duration::from_secs(60);

pub(crate) struct Block {
    data: Rc<Vec<u8>>,
    span: Range<usize>,
}

impl Deref for Block {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.data[self.span.clone()]
    }
}

pub struct Archive {
    pub(crate) db: Connection,
    pub(crate) path: PathBuf,
    pub(crate) sizes: Sizes,
    pub(crate) hold: Duration,
    last: RefCell<Option<(i64, Rc<Vec<u8>>)>>,
}

impl Archive {
    pub fn open(dir: &Path) -> Result<Archive> {
        fs::create_dir_all(dir)?;
        let path = dir.join(FILE);
        let db = Connection::open(&path)?;
        db.busy_timeout(Duration::from_secs(10))?;
        db.execute_batch(
            "PRAGMA page_size=8192; PRAGMA auto_vacuum=INCREMENTAL; PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;",
        )?;
        db.execute_batch(SCHEMA)?;
        Ok(Archive { db, path, sizes: SIZES, hold: HOLD, last: RefCell::default() })
    }

    pub fn read(dir: &Path) -> Result<Option<Archive>> {
        let path = dir.join(FILE);
        if !path.is_file() {
            return Ok(None);
        }
        let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(2))?;
        Ok(Some(Archive { db, path, sizes: SIZES, hold: HOLD, last: RefCell::default() }))
    }

    pub fn copy_to(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        let target = dir.join(FILE);
        if target.exists() {
            return Err(Error::Broken(format!("{} is already there", target.display())));
        }
        self.db.execute("VACUUM INTO ?1", [target.to_string_lossy().as_ref()])?;
        Ok(())
    }

    fn load(&self, key: i64, read: impl FnOnce() -> Result<Vec<u8>>) -> Result<Rc<Vec<u8>>> {
        if let Some((_, data)) = self.last.borrow().as_ref().filter(|(k, _)| *k == key) {
            return Ok(Rc::clone(data));
        }
        self.last.borrow_mut().take();
        let data = Rc::new(read()?);
        *self.last.borrow_mut() = Some((key, Rc::clone(&data)));
        Ok(data)
    }

    pub(crate) fn block(&self, id: i64) -> Result<Block> {
        let (pack, at, raw): (i64, i64, i64) = self
            .db
            .prepare_cached("SELECT pack, at, raw FROM block WHERE id=?1")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if pack <= 0 {
            let (data, packed): (Vec<u8>, bool) = self
                .db
                .prepare_cached("SELECT data, packed FROM block WHERE id=?1")?
                .query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            let data = Rc::new(unpack(data, raw, packed)?);
            return Ok(Block { span: 0..data.len(), data });
        }
        let data = self.load(pack, || {
            let (data, raw): (Vec<u8>, i64) = self
                .db
                .prepare_cached("SELECT data, raw FROM pack WHERE id=?1")?
                .query_row([pack], |r| Ok((r.get(0)?, r.get(1)?)))?;
            unpack(data, raw, true)
        })?;
        let span = at as usize..(at + raw) as usize;
        if span.end > data.len() {
            return Err(Error::Broken(format!("block {id} points past its pack")));
        }
        Ok(Block { data, span })
    }
}

pub(crate) fn unpack(data: Vec<u8>, raw: i64, packed: bool) -> Result<Vec<u8>> {
    if !packed {
        return Ok(data);
    }
    let size = usize::try_from(raw).map_err(|_| Error::Broken("a block has no size".into()))?;
    Ok(zstd::bulk::decompress(&data, size)?)
}

struct Stream {
    blob: bool,
    id: Option<i64>,
    data: Vec<u8>,
    rows: i64,
    words: BTreeSet<String>,
    dirty: bool,
}

impl Stream {
    fn new(blob: bool) -> Stream {
        Stream { blob, id: None, data: Vec::new(), rows: 0, words: BTreeSet::new(), dirty: false }
    }
}

pub(crate) struct Writer<'a> {
    pub(crate) db: &'a Connection,
    sizes: Sizes,
    open: bool,
    next: i64,
    text: Stream,
    blob: Stream,
}

impl<'a> Writer<'a> {
    pub(crate) fn new(archive: &'a Archive) -> Writer<'a> {
        Writer {
            db: &archive.db,
            sizes: archive.sizes,
            open: false,
            next: 0,
            text: Stream::new(false),
            blob: Stream::new(true),
        }
    }

    pub(crate) fn begin(&mut self) -> Result<()> {
        if self.open {
            return Ok(());
        }
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        self.open = true;
        self.next = self.db.query_row("SELECT coalesce(max(id), 0) + 1 FROM block", [], |r| r.get(0))?;
        self.text = Stream::new(false);
        self.blob = Stream::new(true);
        self.refill()
    }

    fn refill(&mut self) -> Result<()> {
        let last: Option<(i64, Vec<u8>, i64, bool, i64)> = self
            .db
            .query_row(
                "SELECT id, data, raw, packed, rows FROM block WHERE blob=0 AND pack=0 ORDER BY id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        if let Some((id, data, raw, packed, rows)) = last
            && usize::try_from(raw).is_ok_and(|n| n < self.sizes.block / 2)
            && rows < STRIDE - 1
        {
            self.text.id = Some(id);
            self.text.data = unpack(data, raw, packed)?;
            self.text.rows = rows;
        }
        Ok(())
    }

    pub(crate) fn put(&mut self, bytes: &[u8], blob: bool, doc: i64) -> Result<i64> {
        let key = hash(bytes);
        let known: Option<i64> =
            self.db.prepare_cached("SELECT seg FROM seen WHERE hash=?1")?.query_row([&key], |r| r.get(0)).optional()?;
        if let Some(id) = known {
            return Ok(id);
        }
        let stream = if blob { &mut self.blob } else { &mut self.text };
        let block = match stream.id {
            Some(id) => id,
            None => {
                let id = self.next;
                self.next += 1;
                stream.id = Some(id);
                id
            }
        };
        let off = stream.data.len();
        stream.data.extend_from_slice(bytes);
        stream.dirty = true;
        if !blob {
            words(bytes, |w| {
                if !stream.words.contains(w) {
                    stream.words.insert(w.to_string());
                }
            });
        }
        let full = stream.data.len() >= self.sizes.block;
        self.db.prepare_cached("INSERT INTO seg(block, off, len, doc) VALUES(?1, ?2, ?3, ?4)")?.execute(params![
            block,
            off as i64,
            bytes.len() as i64,
            doc
        ])?;
        let id = self.db.last_insert_rowid();
        self.db.prepare_cached("INSERT INTO seen(hash, seg) VALUES(?1, ?2)")?.execute(params![key, id])?;
        if full {
            let stream = if blob { &mut self.blob } else { &mut self.text };
            flush(self.db, stream)?;
            *stream = Stream::new(blob);
        }
        Ok(id)
    }

    pub(crate) fn commit(&mut self) -> Result<()> {
        if !self.open {
            return Ok(());
        }
        flush(self.db, &mut self.text)?;
        flush(self.db, &mut self.blob)?;
        self.db.execute_batch("COMMIT")?;
        self.open = false;
        Ok(())
    }
}

impl Drop for Writer<'_> {
    fn drop(&mut self) {
        if self.open {
            let _ = self.db.execute_batch("ROLLBACK");
        }
    }
}

fn flush(db: &Connection, s: &mut Stream) -> Result<()> {
    let Some(id) = s.id.filter(|_| s.dirty) else { return Ok(()) };
    let level = if s.blob { BLOB_LEVEL } else { TEXT_LEVEL };
    let small = zstd::bulk::compress(&s.data, level)?;
    let packed = small.len() < s.data.len() / 100 * 97;
    let data = if packed { &small } else { &s.data };
    if !s.words.is_empty() {
        let list = s.words.iter().map(String::as_str).collect::<Vec<_>>().join(" ");
        db.execute("INSERT INTO words(rowid, w) VALUES(?1, ?2)", params![id * STRIDE + s.rows, list])?;
        s.rows += 1;
        s.words.clear();
    }
    db.execute(
        "INSERT OR REPLACE INTO block(id, data, raw, packed, blob, rows) VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, data, s.data.len() as i64, packed, s.blob, s.rows],
    )?;
    s.dirty = false;
    Ok(())
}
