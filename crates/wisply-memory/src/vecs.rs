//! The note vectors in memory: one copy for all open stores, as 16 bit whole numbers.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};

use rusqlite::Connection;

use super::store::VEC_DIM;

/// What 1.0 becomes. The numbers of a vector of length 1 stay below 2.0, so they fit, and a sum of `VEC_DIM` products
/// fits into 32 bits.
const ONE: f32 = 16_384.0;
/// 2^126: lifts the bits of a half float, read as a 32 bit float, to its value times `ONE`.
const LIFT: f32 = f32::from_bits(253 << 23);
const TOP: f32 = 32_767.0;
/// Room for new notes, so a few of them do not move the whole block.
const SPARE: usize = 64;
/// So many changes are looked up one by one; after more of them all vectors are read again.
const FEW: i64 = 512;

type Row = [i16; VEC_DIM];

#[derive(Default)]
pub(crate) struct Vecs {
    ids: Vec<i64>,
    rows: Vec<Row>,
    /// `Store::vec_changes` at the time they were read, none while they are not all here.
    at: Option<i64>,
}

static SHARED: LazyLock<Mutex<HashMap<PathBuf, Arc<RwLock<Vecs>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn shared(key: &Path) -> Arc<RwLock<Vecs>> {
    let mut all = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    all.entry(key.to_path_buf()).or_default().clone()
}

fn fixed(half: [u8; 2]) -> i16 {
    let bits = u32::from(u16::from_le_bytes(half));
    let size = (f32::from_bits((bits & 0x7fff) << 13) * LIFT + 0.5).min(TOP) as i32;
    (if bits & 0x8000 == 0 { size } else { -size }) as i16
}

fn row_of(raw: &[u8]) -> Option<Row> {
    raw.as_chunks::<2>().0.split_first_chunk::<VEC_DIM>().map(|(halves, _)| halves.map(fixed))
}

fn dot(a: &Row, b: &Row) -> f32 {
    let sum: i32 = a.iter().zip(b).map(|(x, y)| i32::from(*x) * i32::from(*y)).sum();
    sum as f32 / (ONE * ONE)
}

impl Vecs {
    pub(crate) fn at(&self) -> Option<i64> {
        self.at
    }

    /// Brings the copy to the state `at`: a changed note costs its own vector, not the 20 MB of all of them.
    pub(crate) fn catch_up(&mut self, db: &Connection, at: i64) -> rusqlite::Result<()> {
        match self.at.take() {
            Some(from) if (0..=FEW).contains(&(at - from)) => self.follow(db, from)?,
            _ => self.load(db)?,
        }
        self.at = Some(at);
        Ok(())
    }

    fn follow(&mut self, db: &Connection, from: i64) -> rusqlite::Result<()> {
        let mut stmt =
            db.prepare_cached("select m.id, v.v from vec_moves m left join vecs v on v.id = m.id where m.n > ?1")?;
        let mut moved = stmt.query([from])?;
        while let Some(r) = moved.next()? {
            let id: i64 = r.get(0)?;
            let row = r.get_ref(1)?.as_blob_or_null()?.and_then(row_of);
            match (self.ids.iter().position(|known| *known == id), row) {
                (Some(i), Some(row)) => self.rows[i] = row,
                (Some(i), None) => {
                    self.ids.swap_remove(i);
                    self.rows.swap_remove(i);
                }
                (None, Some(row)) => {
                    self.ids.push(id);
                    self.rows.push(row);
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    fn load(&mut self, db: &Connection) -> rusqlite::Result<()> {
        self.ids.clear();
        self.rows.clear();
        // A note has one vector at most.
        let count = db.query_row("select count(*) from notes", [], |r| r.get::<_, i64>(0))? as usize;
        let room = count + count / SPARE + SPARE;
        if self.rows.capacity() < count || self.rows.capacity() > room * 2 {
            (self.ids, self.rows) = (Vec::with_capacity(room), Vec::with_capacity(room));
        }
        let mut stmt = db.prepare_cached("select id, v from vecs")?;
        let mut found = stmt.query([])?;
        while let Some(r) = found.next()? {
            let Some(row) = r.get_ref(1)?.as_blob_or_null()?.and_then(row_of) else { continue };
            self.ids.push(r.get(0)?);
            self.rows.push(row);
        }
        Ok(())
    }

    /// The `limit` notes closest to `q`, best first.
    pub(crate) fn nearest(&self, q: &[f32], limit: usize, only: Option<&HashSet<i64>>) -> Vec<(f32, i64)> {
        let mut want = [0i16; VEC_DIM];
        for (to, x) in want.iter_mut().zip(q) {
            *to = (x * ONE).round() as i16;
        }
        let best = |a: &(f32, i64), b: &(f32, i64)| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1));
        let mut all: Vec<(f32, i64)> = self
            .rows
            .iter()
            .zip(&self.ids)
            .filter(|(_, id)| only.is_none_or(|set| set.contains(id)))
            .map(|(row, id)| (dot(row, &want), *id))
            .collect();
        if limit > 0 && all.len() > limit {
            all.select_nth_unstable_by(limit - 1, best);
        }
        all.truncate(limit);
        all.sort_unstable_by(best);
        all
    }
}

#[cfg(test)]
mod tests {
    use half::f16;

    use super::*;
    use crate::store::{NewNote, Store};

    #[test]
    fn a_stored_number_keeps_its_value() {
        for bits in 0..=u16::MAX {
            let x = f16::from_bits(bits).to_f32();
            if x.abs() < 1.99 {
                let got = f32::from(fixed(bits.to_le_bytes())) / ONE;
                assert!((got - x).abs() <= 0.5 / ONE, "{bits:#x}: {got} for {x}");
            }
        }
        assert_eq!(fixed(f16::INFINITY.to_le_bytes()), i16::MAX);
    }

    #[test]
    fn closeness_is_the_same_as_with_the_full_numbers() {
        let unit = |seed: u32| {
            let mut x = seed.wrapping_mul(2_654_435_761) | 1;
            let mut v: Vec<f32> = (0..VEC_DIM)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    (f64::from(x) / f64::from(u32::MAX)) as f32 - 0.5
                })
                .collect();
            let len = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            v.iter_mut().for_each(|x| *x /= len);
            v
        };
        let rows: Vec<Vec<f32>> = (1..200).map(unit).collect();
        let row = |v: &Vec<f32>| -> Row { std::array::from_fn(|i| fixed(f16::from_f32(v[i]).to_le_bytes())) };
        let all = Vecs { ids: (1..200).collect(), rows: rows.iter().map(row).collect(), at: Some(0) };
        let got = all.nearest(&rows[41], 10, None);
        assert_eq!((got.len(), got[0].1), (10, 42));
        for (sim, id) in got {
            let real: f32 = rows[id as usize - 1].iter().zip(&rows[41]).map(|(a, b)| a * b).sum();
            assert!((sim - real).abs() < 5e-4, "#{id}: {sim} for {real}");
        }
        assert_eq!(all.nearest(&rows[41], 10, Some(&HashSet::from([7]))).len(), 1);
        assert!(all.nearest(&rows[41], 0, None).is_empty());
    }

    #[test]
    fn two_stores_share_one_copy_and_see_each_others_changes() {
        let dir = std::env::temp_dir().join(format!("ltm-vecs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut a, mut b) = (Store::open(&dir).unwrap(), Store::open(&dir).unwrap());
        assert!(Arc::ptr_eq(&a.vecs, &b.vecs));
        let axis = |i: usize| -> Vec<f32> { (0..VEC_DIM).map(|n| f32::from(u8::from(n == i))).collect() };
        let new = |title| NewNote { project: "p", kind: "fact", title, body: "", source: "user", session: "" };
        let one = a.add_note(&new("first")).unwrap().unwrap();
        let two = a.add_note(&new("second")).unwrap().unwrap();
        a.save_vecs(&[(one, axis(1)), (two, axis(2))]).unwrap();
        let top =
            |s: &mut Store, i: usize| s.search("zzz", "", 3, Some(&axis(i)), 0.5).unwrap().first().map(|h| h.note.id);
        assert_eq!((top(&mut a, 1), top(&mut b, 2)), (Some(one), Some(two)));
        b.save_vecs(&[(one, axis(3))]).unwrap();
        assert_eq!((top(&mut a, 1), top(&mut a, 3), top(&mut b, 3)), (None, Some(one), Some(one)));
        a.forget(one).unwrap().unwrap();
        assert_eq!((top(&mut b, 3), top(&mut b, 2)), (None, Some(two)));
        let read_at = a.vecs.read().unwrap().at();
        a.set_meta("mark", "1").unwrap();
        a.add_note(&new("third")).unwrap().unwrap();
        assert_eq!((top(&mut b, 2), a.vecs.read().unwrap().at()), (Some(two), read_at), "no vector changed");
        assert_eq!(read_at, Some(a.vec_changes().unwrap()));
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn following_the_changes_gives_the_same_as_reading_all() {
        let dir = std::env::temp_dir().join(format!("ltm-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(&dir).unwrap();
        let axis = |i: usize| -> Vec<f32> { (0..VEC_DIM).map(|n| f32::from(u8::from(n == i))).collect() };
        let titles: Vec<String> = (0..6).map(|i| format!("note {i}")).collect();
        let new = |title| NewNote { project: "p", kind: "fact", title, body: "", source: "user", session: "" };
        let ids: Vec<i64> = titles.iter().map(|t| s.add_note(&new(t)).unwrap().unwrap()).collect();
        s.save_vecs(&ids[..4].iter().map(|id| (*id, axis(*id as usize))).collect::<Vec<_>>()).unwrap();
        let mut followed = Vecs::default();
        followed.catch_up(&s.db, s.vec_changes().unwrap()).unwrap();
        let from = followed.at().unwrap();
        s.save_vecs(&[(ids[0], axis(40)), (ids[4], axis(41))]).unwrap();
        s.save_vecs(&[(ids[0], axis(42))]).unwrap();
        s.forget(ids[1]).unwrap().unwrap();
        s.db.execute("update notes set body = 'other words' where id = ?1", [ids[2]]).unwrap();
        let now = s.vec_changes().unwrap();
        assert!(now > from && now - from <= FEW);
        followed.follow(&s.db, from).unwrap();
        let mut whole = Vecs::default();
        whole.load(&s.db).unwrap();
        let sorted = |v: &Vecs| {
            let mut all: Vec<(i64, Row)> = v.ids.iter().copied().zip(v.rows.iter().copied()).collect();
            all.sort_unstable_by_key(|(id, _)| *id);
            all
        };
        assert_eq!(sorted(&followed), sorted(&whole));
        assert_eq!(sorted(&whole).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [ids[0], ids[3], ids[4]]);
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notes_without_a_vector_are_looked_for_only_after_a_change() {
        let dir = std::env::temp_dir().join(format!("ltm-unembedded-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut s, mut other) = (Store::open(&dir).unwrap(), Store::open(&dir).unwrap());
        let new = |title| NewNote { project: "p", kind: "fact", title, body: "", source: "user", session: "" };
        let ids = |s: &mut Store| -> Vec<i64> { s.unembedded(9).unwrap().into_iter().map(|(id, _)| id).collect() };
        let one = s.add_note(&new("first")).unwrap().unwrap();
        assert_eq!((ids(&mut s), s.complete), (vec![one], None));
        s.save_vecs(&[(one, vec![0.1; VEC_DIM])]).unwrap();
        assert!(ids(&mut s).is_empty() && s.complete.is_some());
        let two = other.add_note(&new("second")).unwrap().unwrap();
        assert_eq!(ids(&mut s), [two]);
        other.save_vecs(&[(two, vec![0.1; VEC_DIM])]).unwrap();
        assert!(ids(&mut s).is_empty());
        other.db.execute("update notes set body = 'other words' where id = ?1", [one]).unwrap();
        assert_eq!(ids(&mut s), [one]);
        drop((s, other));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_note_that_changes_while_it_is_read_gets_no_old_vector() {
        let dir = std::env::temp_dir().join(format!("ltm-same-text-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut s, mut other) = (Store::open(&dir).unwrap(), Store::open(&dir).unwrap());
        let mut add = |title, body| {
            let new = NewNote { project: "p", kind: "fact", title, body, source: "user", session: "" };
            other.add_note(&new).unwrap().unwrap()
        };
        let (same, changed, gone) = (add("same", "words\nin two lines"), add("changed", "old words"), add("gone", ""));
        let read = s.unembedded(9).unwrap();
        assert_eq!(read.len(), 3);
        other.db.execute("update notes set body = 'new words' where id = ?1", [changed]).unwrap();
        other.db.execute("delete from notes where id = ?1", [gone]).unwrap();
        assert_eq!(s.save_read(&read, &vec![vec![0.1; VEC_DIM]; 3]).unwrap(), 1);
        let have: Vec<i64> =
            s.db.prepare("select id from vecs").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(have, [same]);
        let left = s.unembedded(9).unwrap();
        assert_eq!(left, [(changed, "changed\nnew words".to_string())]);
        assert_eq!(s.save_read(&left, &[vec![0.1; VEC_DIM]]).unwrap(), 1);
        assert!(s.unembedded(9).unwrap().is_empty());
        drop((s, other));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
