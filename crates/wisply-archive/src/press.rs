use rusqlite::params;
use zstd::bulk::Compressor;
use zstd::zstd_safe::CParameter;

use crate::pictures;
use crate::store::{ALONE, Archive, Error, LOOSE, Result, unpack};

const LEVEL: i32 = 19;
const ALONE_LEVEL: i32 = 9;
const WINDOW: u32 = 26;

struct Seg {
    id: i64,
    off: usize,
    len: usize,
}

fn tight(data: &[u8]) -> Result<Vec<u8>> {
    let mut c = Compressor::new(LEVEL)?;
    c.set_parameter(CParameter::WindowLog(WINDOW))?;
    c.set_parameter(CParameter::EnableLongDistanceMatching(true))?;
    let small = c.compress(data)?;
    if unpack(small.clone(), data.len() as i64, true)? != data {
        return Err(Error::Broken("a pack did not come back the same, nothing was changed".into()));
    }
    Ok(small)
}

impl Archive {
    pub fn press(&self, stop: &dyn Fn() -> bool) -> Result<usize> {
        let mut done = 0;
        while !stop() && self.press_text()? {
            done += 1;
        }
        for block in self.loose_blobs()? {
            if stop() {
                break;
            }
            done += usize::from(self.press_blob(block, stop)?);
        }
        if done > 0 {
            self.shrink()?;
        }
        Ok(done)
    }

    pub(crate) fn loose(&self) -> Result<u64> {
        let sum: i64 =
            self.db.query_row("SELECT coalesce(sum(length(data)), 0) FROM block WHERE pack=0", [], |r| r.get(0))?;
        Ok(sum as u64)
    }

    fn loose_blobs(&self) -> Result<Vec<i64>> {
        let mut query = self.db.prepare("SELECT id FROM block WHERE blob=1 AND pack=0 ORDER BY id")?;
        let ids = query.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
        Ok(ids)
    }

    fn next_pack(&self) -> Result<Option<Vec<i64>>> {
        let mut query = self.db.prepare("SELECT id, raw FROM block WHERE blob=0 AND pack=0 ORDER BY id")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        let mut all = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        all.pop();
        let (mut ids, mut size) = (Vec::new(), 0);
        for (id, raw) in all {
            ids.push(id);
            size += raw as usize;
            if size >= self.sizes.pack {
                return Ok(Some(ids));
            }
        }
        Ok(None)
    }

    fn press_text(&self) -> Result<bool> {
        let Some(ids) = self.next_pack()? else { return Ok(false) };
        let mut data = Vec::new();
        let mut places = Vec::new();
        for id in ids {
            let block = self.block(id)?;
            places.push((id, data.len(), block.len()));
            data.extend_from_slice(&block);
        }
        let small = tight(&data)?;
        self.write(|| {
            self.db.execute("INSERT INTO pack(data, raw) VALUES(?1, ?2)", params![small, data.len() as i64])?;
            let pack = self.db.last_insert_rowid();
            let mut set = self.db.prepare_cached(
                "UPDATE block SET data=x'', packed=1, pack=?1, at=?2 WHERE id=?3 AND raw=?4 AND pack=?5",
            )?;
            for (id, at, len) in &places {
                if set.execute(params![pack, *at as i64, id, *len as i64, LOOSE])? != 1 {
                    return Ok(false);
                }
            }
            Ok(true)
        })
    }

    fn press_blob(&self, block: i64, stop: &dyn Fn() -> bool) -> Result<bool> {
        let old = self.block(block)?;
        let mut query = self.db.prepare_cached("SELECT id, off, len FROM seg WHERE block=?1 ORDER BY off")?;
        let segs = query
            .query_map([block], |r| {
                Ok(Seg { id: r.get(0)?, off: r.get::<_, i64>(1)? as usize, len: r.get::<_, i64>(2)? as usize })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut data = Vec::with_capacity(old.len());
        let mut places = Vec::with_capacity(segs.len());
        for seg in segs {
            if stop() {
                return Ok(false);
            }
            let raw = old
                .get(seg.off..seg.off + seg.len)
                .ok_or_else(|| Error::Broken(format!("piece {} points past its block", seg.id)))?;
            let off = data.len();
            let how = match pictures::pack(raw) {
                Some((how, small)) => {
                    data.extend_from_slice(&small);
                    how
                }
                None => {
                    data.extend_from_slice(raw);
                    pictures::RAW
                }
            };
            places.push((seg.id, off, data.len() - off, how));
        }
        let small = zstd::bulk::compress(&data, ALONE_LEVEL)?;
        let packed = small.len() < data.len();
        let body = if packed { &small } else { &data };
        self.write(|| {
            let changed = self.db.execute(
                "UPDATE block SET data=?1, raw=?2, packed=?3, pack=?4 WHERE id=?5 AND pack=?6 AND raw=?7",
                params![body, data.len() as i64, packed, ALONE, block, LOOSE, old.len() as i64],
            )?;
            if changed != 1 {
                return Ok(false);
            }
            let mut set = self.db.prepare_cached("UPDATE seg SET off=?1, len=?2, how=?3 WHERE id=?4")?;
            for (id, off, len, how) in &places {
                set.execute(params![*off as i64, *len as i64, how, id])?;
            }
            Ok(true)
        })
    }

    fn write(&self, work: impl FnOnce() -> Result<bool>) -> Result<bool> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let done = work();
        let end = if matches!(done, Ok(true)) { "COMMIT" } else { "ROLLBACK" };
        self.db.execute_batch(end)?;
        done
    }

    fn shrink(&self) -> Result<()> {
        for sql in ["PRAGMA incremental_vacuum", "PRAGMA wal_checkpoint(TRUNCATE)"] {
            let mut query = self.db.prepare(sql)?;
            let mut rows = query.query([])?;
            while rows.next()?.is_some() {}
        }
        Ok(())
    }
}
