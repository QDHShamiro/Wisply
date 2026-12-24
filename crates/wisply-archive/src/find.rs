use std::collections::{HashMap, HashSet};
use std::fs;

use rusqlite::{OptionalExtension, params};

use crate::pictures::unpack;
use crate::pieces::{encode, indexed};
use crate::store::{Archive, Block, Error, Result, STRIDE, hash};

const ROWS: usize = 400;
const BEFORE: usize = 60;
const AFTER: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub doc: i64,
    pub kind: String,
    pub path: String,
    pub changed: i64,
    pub line: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Info {
    pub docs: u64,
    pub chats: u64,
    pub bytes: u64,
    pub disk: u64,
    pub loose: u64,
}

fn terms(query: &str) -> Vec<String> {
    query.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 1).map(str::to_lowercase).collect()
}

fn snippet(line: &str, at: usize) -> String {
    let skip = line[..at.min(line.len())].chars().count().saturating_sub(BEFORE);
    let cut: String = line.chars().skip(skip).take(BEFORE + AFTER).collect();
    let flat = cut.replace("\\n", " ").replace("\\t", " ").replace("\\r", " ").replace("\\\"", "\"");
    flat.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn matching(segment: &str, terms: &[String]) -> Option<String> {
    segment.lines().rev().find_map(|line| {
        let low = line.to_lowercase();
        if !terms.iter().all(|t| low.contains(t.as_str())) {
            return None;
        }
        let mut at = low.find(terms[0].as_str()).unwrap_or(0).min(line.len());
        while !line.is_char_boundary(at) {
            at -= 1;
        }
        Some(snippet(line, at))
    })
}

impl Archive {
    fn blocks_with(&self, terms: &[String]) -> Result<Vec<i64>> {
        let wanted: Vec<String> = terms.iter().filter(|t| indexed(t)).map(|t| format!("\"{t}\"*")).collect();
        let (sql, arg) = if wanted.is_empty() {
            ("SELECT id * ?2 FROM block WHERE blob=0 AND ?1='' ORDER BY id DESC LIMIT ?3", String::new())
        } else {
            ("SELECT rowid FROM words WHERE words MATCH ?1 AND ?2>0 ORDER BY rowid DESC LIMIT ?3", wanted.join(" AND "))
        };
        let mut query = self.db.prepare(sql)?;
        let rows = query.query_map(params![arg, STRIDE, ROWS as i64], |r| r.get::<_, i64>(0))?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for row in rows {
            let block = row? / STRIDE;
            if seen.insert(block) {
                out.push(block);
            }
        }
        Ok(out)
    }

    pub fn find(&self, query: &str, max: usize, spent: &dyn Fn() -> bool) -> Result<Vec<Hit>> {
        let terms = terms(query);
        if terms.is_empty() || max == 0 {
            return Ok(Vec::new());
        }
        let _still = self.db.unchecked_transaction()?;
        let mut hits = Vec::new();
        let mut docs = HashSet::new();
        for block in self.blocks_with(&terms)? {
            if spent() {
                break;
            }
            let data = self.block(block)?;
            let mut segs = self.db.prepare_cached("SELECT off, len, doc FROM seg WHERE block=?1 ORDER BY off DESC")?;
            let rows = segs.query_map([block], |r| {
                Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize, r.get::<_, i64>(2)?))
            })?;
            for row in rows {
                let (off, len, doc) = row?;
                if docs.contains(&doc) {
                    continue;
                }
                let Some(bytes) = data.get(off..off + len) else { continue };
                let Some(line) = matching(&String::from_utf8_lossy(bytes), &terms) else { continue };
                let meta = self
                    .db
                    .prepare_cached("SELECT kind, path, changed FROM doc WHERE id=?1")?
                    .query_row([doc], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .optional()?;
                let Some((kind, path, changed)) = meta else { continue };
                docs.insert(doc);
                hits.push(Hit { doc, kind, path, changed, line });
                if hits.len() >= max {
                    return Ok(hits);
                }
            }
        }
        Ok(hits)
    }

    pub fn get(&self, doc: i64) -> Result<Option<(String, Vec<u8>)>> {
        let _still = self.db.unchecked_transaction()?;
        let path: Option<String> =
            self.db.query_row("SELECT path FROM doc WHERE id=?1", [doc], |r| r.get(0)).optional()?;
        let Some(path) = path else { return Ok(None) };
        let mut parts = self.db.prepare("SELECT list, hash FROM part WHERE doc=?1 ORDER BY n")?;
        let rows = parts.query_map([doc], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        let mut lists = Vec::new();
        for row in rows {
            let (list, want) = row?;
            lists.push((numbers(&zstd::decode_all(list.as_slice())?), want));
        }
        let pieces = self.pieces(doc, lists.iter().flat_map(|(list, _)| list.iter().map(|(seg, _)| *seg)))?;
        let mut out = Vec::new();
        for (list, want) in lists {
            let from = out.len();
            for (seg, packed) in list {
                if packed { encode(&pieces[&seg], &mut out) } else { out.extend_from_slice(&pieces[&seg]) }
            }
            if hash(&out[from..]) != want {
                return Err(Error::Broken(format!("#{doc} came back different from what was stored")));
            }
        }
        Ok(Some((path, out)))
    }

    fn pieces(&self, doc: i64, segs: impl Iterator<Item = i64>) -> Result<HashMap<i64, Vec<u8>>> {
        let mut places = Vec::new();
        let mut asked = HashSet::new();
        for seg in segs.filter(|s| asked.insert(*s)) {
            let place: (i64, i64, i64, i64, i64) = self
                .db
                .prepare_cached(
                    "SELECT b.pack, s.block, s.off, s.len, s.how FROM seg s JOIN block b ON b.id=s.block WHERE s.id=?1",
                )?
                .query_row([seg], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
            places.push((place, seg));
        }
        places.sort_unstable();
        let mut out = HashMap::with_capacity(places.len());
        let mut open: Option<(i64, Block)> = None;
        for ((_, block, off, len, how), seg) in places {
            let data = match open.take() {
                Some((id, data)) if id == block => data,
                _ => self.block(block)?,
            };
            let bytes = data
                .get(off as usize..(off + len) as usize)
                .and_then(|b| unpack(how, b))
                .ok_or_else(|| Error::Broken(format!("#{doc} has a piece that cannot be read")))?;
            out.insert(seg, bytes);
            open = Some((block, data));
        }
        Ok(out)
    }

    pub fn info(&self) -> Result<Info> {
        let (docs, chats, bytes): (i64, i64, i64) = self.db.query_row(
            "SELECT count(*), count(*) FILTER (WHERE kind='chat'), coalesce(sum(bytes), 0) FROM doc",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let wal = self.path.with_extension("db-wal");
        let disk = [self.path.clone(), wal].iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum();
        Ok(Info { docs: docs as u64, chats: chats as u64, bytes: bytes as u64, disk, loose: self.loose()? })
    }
}

fn numbers(list: &[u8]) -> Vec<(i64, bool)> {
    let mut out = Vec::new();
    let (mut n, mut shift) = (0_u64, 0);
    for b in list {
        n |= u64::from(b & 0x7f) << shift;
        if b & 0x80 != 0 {
            shift += 7;
            continue;
        }
        out.push(((n >> 1) as i64, n & 1 == 1));
        (n, shift) = (0, 0);
    }
    out
}
