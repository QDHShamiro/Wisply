//! Plain little-endian bytes for everything the store keeps. Reading believes nothing: lengths
//! are checked against the bytes that are left, and indices against the lists they point into.

use crate::human::{Piece, Skin, SkinBone, SkinExtra};
use crate::math::V3;
use crate::mesh::{Mesh, Raw};
use std::collections::HashSet;
use std::sync::Mutex;

pub struct Reader<'a> {
    b: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> {
        Reader { b }
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, rest) = self.b.split_at_checked(n)?;
        self.b = rest;
        Some(a)
    }
    /// Everything was read.
    pub fn done(&self) -> bool {
        self.b.is_empty()
    }
}

/// A value the store can keep. Every value takes at least one byte.
pub trait Pack: Sized {
    fn put(&self, o: &mut Vec<u8>);
    fn get(r: &mut Reader<'_>) -> Option<Self>;
    fn put_all(v: &[Self], o: &mut Vec<u8>) {
        v.iter().for_each(|x| x.put(o));
    }
    fn get_all(n: usize, r: &mut Reader<'_>) -> Option<Vec<Self>> {
        let mut v = Vec::with_capacity(n.min(1 << 16));
        for _ in 0..n {
            v.push(Self::get(r)?);
        }
        Some(v)
    }
}

macro_rules! number {
    ($($t:ty),*) => {$(
        impl Pack for $t {
            fn put(&self, o: &mut Vec<u8>) {
                o.extend_from_slice(&self.to_le_bytes());
            }
            fn get(r: &mut Reader<'_>) -> Option<Self> {
                Some(<$t>::from_le_bytes(r.take(size_of::<$t>())?.try_into().ok()?))
            }
        }
    )*};
}
number!(u16, u32, u64, f32);

impl Pack for u8 {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(*self);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        r.take(1).map(|b| b[0])
    }
    fn put_all(v: &[Self], o: &mut Vec<u8>) {
        o.extend_from_slice(v);
    }
    fn get_all(n: usize, r: &mut Reader<'_>) -> Option<Vec<Self>> {
        r.take(n).map(|b| b.to_vec())
    }
}

impl Pack for bool {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(*self as u8);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        match u8::get(r)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Pack for usize {
    fn put(&self, o: &mut Vec<u8>) {
        (*self as u64).put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        usize::try_from(u64::get(r)?).ok()
    }
}

impl<T: Pack> Pack for Vec<T> {
    fn put(&self, o: &mut Vec<u8>) {
        self.len().put(o);
        T::put_all(self, o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let n = usize::get(r)?;
        // every value takes a byte at least: a longer list is a lie
        if n > r.b.len() {
            return None;
        }
        T::get_all(n, r)
    }
}

impl<T: Pack> Pack for Option<T> {
    fn put(&self, o: &mut Vec<u8>) {
        self.is_some().put(o);
        if let Some(x) = self {
            x.put(o);
        }
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        if bool::get(r)? { T::get(r).map(Some) } else { Some(None) }
    }
}

impl<T: Pack + Copy + Default, const N: usize> Pack for [T; N] {
    fn put(&self, o: &mut Vec<u8>) {
        self.iter().for_each(|x| x.put(o));
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let mut a = [T::default(); N];
        for x in &mut a {
            *x = T::get(r)?;
        }
        Some(a)
    }
}

macro_rules! tuple {
    ($($n:ident $i:tt),*) => {
        impl<$($n: Pack),*> Pack for ($($n,)*) {
            fn put(&self, o: &mut Vec<u8>) {
                $(self.$i.put(o);)*
            }
            fn get(r: &mut Reader<'_>) -> Option<Self> {
                Some(($($n::get(r)?,)*))
            }
        }
    };
}
tuple!(A 0, B 1);
tuple!(A 0, B 1, C 2);

impl Pack for String {
    fn put(&self, o: &mut Vec<u8>) {
        self.len().put(o);
        o.extend_from_slice(self.as_bytes());
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        String::from_utf8(Vec::get(r)?).ok()
    }
}

impl Pack for V3 {
    fn put(&self, o: &mut Vec<u8>) {
        self.arr().put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let [x, y, z] = <[f32; 3]>::get(r)?;
        Some(V3 { x, y, z })
    }
}

impl Pack for Raw {
    fn put(&self, o: &mut Vec<u8>) {
        self.pos.put(o);
        self.tri.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let raw = Raw { pos: Pack::get(r)?, tri: Pack::get(r)? };
        let n = raw.pos.len();
        raw.tri.iter().flatten().all(|&i| (i as usize) < n).then_some(raw)
    }
}

impl Pack for Mesh {
    fn put(&self, o: &mut Vec<u8>) {
        self.pos.put(o);
        self.nrm.put(o);
        self.uv.put(o);
        self.idx.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let m = Mesh { pos: Pack::get(r)?, nrm: Pack::get(r)?, uv: Pack::get(r)?, idx: Pack::get(r)? };
        let n = m.pos.len();
        let fits = m.nrm.len() == n && m.uv.len() == n && m.idx.len().is_multiple_of(3);
        (fits && m.idx.iter().all(|&i| (i as usize) < n)).then_some(m)
    }
}

/// Fixed names (`&'static str`) read back from a file: each different one is kept once.
fn name(r: &mut Reader<'_>) -> Option<&'static str> {
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let s = String::get(r).filter(|s| s.len() <= 64)?;
    let mut lock = NAMES.lock().ok()?;
    let set = lock.get_or_insert_default();
    if let Some(x) = set.get(s.as_str()) {
        return Some(x);
    }
    let x: &'static str = Box::leak(s.into_boxed_str());
    set.insert(x);
    Some(x)
}

impl Pack for Piece {
    fn put(&self, o: &mut Vec<u8>) {
        let Piece { what, pattern, color, rough, double_sided, mesh } = self;
        what.to_string().put(o);
        pattern.is_some().put(o);
        if let Some(p) = pattern {
            p.to_string().put(o);
        }
        color.put(o);
        rough.put(o);
        double_sided.put(o);
        mesh.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        Some(Piece {
            what: name(r)?,
            pattern: if bool::get(r)? { Some(name(r)?) } else { None },
            color: Pack::get(r)?,
            rough: Pack::get(r)?,
            double_sided: Pack::get(r)?,
            mesh: Pack::get(r)?,
        })
    }
}

impl Pack for SkinBone {
    fn put(&self, o: &mut Vec<u8>) {
        let SkinBone { name, parent, head } = self;
        name.put(o);
        parent.put(o);
        head.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        Some(SkinBone { name: Pack::get(r)?, parent: Pack::get(r)?, head: Pack::get(r)? })
    }
}

impl Pack for Skin {
    fn put(&self, o: &mut Vec<u8>) {
        let Skin { bones, ref_pos, ref_w, extra } = self;
        bones.put(o);
        ref_pos.put(o);
        ref_w.put(o);
        extra.pose.put(o);
        extra.at.put(o);
        extra.delta.put(o);
    }
    fn get(r: &mut Reader<'_>) -> Option<Self> {
        let (bones, ref_pos, ref_w) = (Pack::get(r)?, Pack::get(r)?, Pack::get(r)?);
        let extra = SkinExtra { pose: Pack::get(r)?, at: Pack::get(r)?, delta: Pack::get(r)? };
        if extra.at.len() != extra.delta.len() {
            return None;
        }
        let s = Skin { bones, ref_pos, ref_w, extra };
        let n = s.bones.len();
        // a bone chain that bites its tail would never end
        let ends = |mut b: usize| {
            for _ in 0..=n {
                match s.bones[b].parent {
                    None => return true,
                    Some(p) if p < n => b = p,
                    Some(_) => return false,
                }
            }
            false
        };
        let ok = s.ref_pos.len() == s.ref_w.len()
            && s.ref_w.iter().flatten().all(|w| (w.0 as usize) < n)
            && (0..n).all(ends);
        ok.then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(v: &impl Pack) -> Vec<u8> {
        let mut o = Vec::new();
        v.put(&mut o);
        o
    }

    fn back<T: Pack>(b: &[u8]) -> Option<T> {
        let mut r = Reader::new(b);
        T::get(&mut r).filter(|_| r.done())
    }

    #[test]
    fn values_come_back() {
        let v = vec![(1u32, "käse".to_string(), Some([1.5f32, -0.0])), (2, String::new(), None)];
        assert_eq!(back::<Vec<(u32, String, Option<[f32; 2]>)>>(&bytes(&v)), Some(v));
        let raw = Raw { pos: vec![V3::splat(1.0); 3], tri: vec![[0, 1, 2]] };
        let got: Raw = back(&bytes(&raw)).unwrap();
        assert_eq!((got.pos, got.tri), (raw.pos, raw.tri));
    }

    #[test]
    fn lies_are_refused() {
        // a length far beyond the file, an index beyond the list, a list cut short
        assert!(back::<Vec<u32>>(&u64::MAX.to_le_bytes()).is_none());
        let raw = Raw { pos: vec![V3::ZERO; 2], tri: vec![[0, 1, 2]] };
        assert!(back::<Raw>(&bytes(&raw)).is_none());
        let mesh = Mesh { pos: vec![V3::ZERO], nrm: vec![], uv: vec![[0.0; 2]], idx: vec![0, 0, 0] };
        assert!(back::<Mesh>(&bytes(&mesh)).is_none());
        let bone = |p| SkinBone { name: "b".into(), parent: Some(p), head: V3::ZERO };
        let skin = Skin { bones: vec![bone(1), bone(0)], ref_pos: vec![], ref_w: vec![], extra: Default::default() };
        assert!(back::<Skin>(&bytes(&skin)).is_none(), "a circle of bones");
        let good = bytes(&vec![V3::ZERO; 4]);
        for n in 0..good.len() {
            assert!(back::<Vec<V3>>(&good[..n]).is_none(), "cut at {n}");
        }
    }
}
