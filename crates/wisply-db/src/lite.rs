//! SQLite files, opened for reading only.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};

use crate::{No, Rows, WAIT_MS, bytes};

const BUSY_WAIT: Duration = Duration::from_secs(3);

pub struct Lite(Connection);

fn no(e: &rusqlite::Error) -> No {
    let what = match e {
        rusqlite::Error::SqliteFailure(_, Some(said)) => said.clone(),
        rusqlite::Error::SqlInputError { msg, .. } => msg.clone(),
        other => other.to_string(),
    };
    let what = if what == "interrupted" { "the question took longer than 15 s".into() } else { what };
    No::new(what, "wisply db <which> names the tables and columns")
}

/// A database in WAL mode that no program has open. Read the usual way it would get two new files next to it, which a
/// reader may not remove again.
fn resting(path: &Path) -> bool {
    let mut head = [0u8; 20];
    let wal = File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head[18..] == [2, 2];
    let side = path.with_file_name(format!("{}-wal", path.file_name().unwrap_or_default().to_string_lossy()));
    wal && !side.exists()
}

impl Lite {
    pub fn open(path: &Path) -> Result<Lite, No> {
        if !path.is_file() {
            return Err(No::new(format!("no file {}", path.display()), "wisply db lists what this project has"));
        }
        let only = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let look = |db: Connection| -> rusqlite::Result<Connection> {
            db.busy_timeout(BUSY_WAIT)?;
            db.execute_batch("pragma query_only = 1; pragma trusted_schema = 0")?;
            db.query_row("select count(*) from sqlite_schema", [], |_| Ok(()))?;
            Ok(db)
        };
        let db = if resting(path) {
            let plain = path.to_string_lossy().replace('\\', "/");
            let plain = plain.replace('%', "%25").replace('?', "%3f").replace('#', "%23");
            let root = if plain.starts_with('/') { "" } else { "/" };
            let uri = format!("file:{root}{plain}?immutable=1");
            Connection::open_with_flags(uri, only | OpenFlags::SQLITE_OPEN_URI)
        } else {
            Connection::open_with_flags(path, only)
        };
        db.and_then(look)
            .map(Lite)
            .map_err(|e| No { next: "is it a SQLite file, and not an encrypted one?".into(), ..no(&e) })
    }

    pub fn run(&mut self, sql: &str, limit: usize) -> Result<Rows, No> {
        let handle = self.0.get_interrupt_handle();
        let (done, wait) = channel::<()>();
        let watch = thread::spawn(move || {
            if wait.recv_timeout(Duration::from_millis(WAIT_MS)) == Err(RecvTimeoutError::Timeout) {
                handle.interrupt();
            }
        });
        let out = self.ask(sql, limit).map_err(|e| no(&e));
        drop(done);
        let _ = watch.join();
        out
    }

    fn ask(&self, sql: &str, limit: usize) -> rusqlite::Result<Rows> {
        let mut st = self.0.prepare(sql)?;
        let heads: Vec<String> = st.column_names().iter().map(|h| (*h).to_string()).collect();
        let count = heads.len();
        let mut rows = Rows { heads, ..Rows::default() };
        let mut all = st.query([])?;
        while let Some(row) = all.next()? {
            if rows.rows.len() >= limit {
                rows.more = true;
                break;
            }
            let cell = |i: usize| -> rusqlite::Result<Option<String>> {
                Ok(match row.get_ref(i)? {
                    ValueRef::Null => None,
                    ValueRef::Integer(n) => Some(n.to_string()),
                    ValueRef::Real(n) => Some(n.to_string()),
                    ValueRef::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
                    ValueRef::Blob(b) => Some(bytes(b)),
                })
            };
            rows.rows.push((0..count).map(cell).collect::<rusqlite::Result<_>>()?);
        }
        Ok(rows)
    }
}
