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

type Row = [i16; VEC_DIM];

#[derive(Default)]
pub(crate) struct Vecs {
    ids: Vec<i64>,
    rows: Vec<Row>,
    whole: bool,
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

fn dot(a: &Row, b: &Row) -> f32 {
    let sum: i32 = a.iter().zip(b).map(|(x, y)| i32::from(*x) * i32::from(*y)).sum();
    sum as f32 / (ONE * ONE)
}

impl Vecs {
    pub(crate) fn whole(&self) -> bool {
        self.whole
    }

    pub(crate) fn load(&mut self, db: &Connection) -> rusqlite::Result<()> {
        self.whole = false;
        self.ids.clear();
        self.rows.clear();
        let count = db.query_row("select count(*) from vecs", [], |r| r.get::<_, i64>(0))? as usize;
        let room = count + count / SPARE + SPARE;
        if self.rows.capacity() < count || self.rows.capacity() > room * 2 {
            (self.ids, self.rows) = (Vec::with_capacity(room), Vec::with_capacity(room));
        }
        let mut stmt = db.prepare_cached("select id, v from vecs")?;
        let mut found = stmt.query([])?;
        while let Some(r) = found.next()? {
            let raw = r.get_ref(1)?.as_blob_or_null()?.unwrap_or_default();
            let Some((halves, _)) = raw.as_chunks::<2>().0.split_first_chunk::<VEC_DIM>() else { continue };
            self.ids.push(r.get(0)?);
            self.rows.push(halves.map(fixed));
        }
        self.whole = true;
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
        let all = Vecs { ids: (1..200).collect(), rows: rows.iter().map(row).collect(), whole: true };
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
        drop((a, b));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
