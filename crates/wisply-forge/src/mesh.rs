//! Triangle meshes: raw shells (welded positions) and final render meshes (normals, UVs).

use crate::math::{Aabb, FastMap, V3, Xf, v3};

/// A raw triangle soup with shared (welded) positions. Shells are closed and outward-facing.
#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub pos: Vec<V3>,
    pub tri: Vec<[u32; 3]>,
}

pub(crate) fn qkey(p: V3) -> (i64, i64, i64) {
    let q = |x: f32| (x as f64 * 1e6).round() as i64;
    (q(p.x), q(p.y), q(p.z))
}

impl Raw {
    pub fn tri_count(&self) -> usize {
        self.tri.len()
    }
    /// Merge equal positions (1 µm grid) and drop degenerate triangles.
    pub fn weld(&mut self) {
        let mut map: FastMap<(i64, i64, i64), u32> =
            FastMap::with_capacity_and_hasher(self.pos.len(), Default::default());
        let mut remap = Vec::with_capacity(self.pos.len());
        let mut pos = Vec::with_capacity(self.pos.len());
        for p in &self.pos {
            let id = *map.entry(qkey(*p)).or_insert_with(|| {
                pos.push(*p);
                (pos.len() - 1) as u32
            });
            remap.push(id);
        }
        self.pos = pos;
        let mut tri = Vec::with_capacity(self.tri.len());
        for t in &self.tri {
            let t = [remap[t[0] as usize], remap[t[1] as usize], remap[t[2] as usize]];
            if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
                tri.push(t);
            }
        }
        self.tri = tri;
        self.drop_zero_area();
    }
    /// Remove triangles of (near) zero area that are flat "fins" (all 3 points collinear) by
    /// collapsing their shortest edge is risky; we only drop pairs that cancel exactly.
    fn drop_zero_area(&mut self) {
        // triangles with identical vertex sets but opposite orientation cancel each other
        let mut seen: FastMap<[u32; 3], usize> = FastMap::with_capacity_and_hasher(self.tri.len(), Default::default());
        let mut dead = vec![false; self.tri.len()];
        for (i, t) in self.tri.iter().enumerate() {
            let mut s = *t;
            s.sort_unstable();
            let parity = orient_parity(t);
            let key = [s[0], s[1], s[2]];
            if let Some(&j) = seen.get(&key)
                && !dead[j]
                && orient_parity(&self.tri[j]) != parity
            {
                dead[i] = true;
                dead[j] = true;
                seen.remove(&key);
                continue;
            }
            seen.insert(key, i);
        }
        if dead.iter().any(|d| *d) {
            let mut k = 0;
            self.tri.retain(|_| {
                k += 1;
                !dead[k - 1]
            });
        }
    }
    /// The triangles `keep` says yes to, with only the points they use, in the same order.
    pub fn only(&self, keep: impl Fn(usize) -> bool) -> Raw {
        let mut to = vec![u32::MAX; self.pos.len()];
        let mut out = Raw::default();
        for (_, t) in self.tri.iter().enumerate().filter(|(i, _)| keep(*i)) {
            out.tri.push(t.map(|i| {
                let n = &mut to[i as usize];
                if *n == u32::MAX {
                    *n = out.pos.len() as u32;
                    out.pos.push(self.pos[i as usize]);
                }
                *n
            }));
        }
        out
    }

    /// Without the separate pieces whose biggest side is smaller than `size` x `size`; the largest
    /// one always stays, so a thin bar goes before a plate of the same length.
    pub fn without_small(&self, size: f32) -> Raw {
        let mut root: Vec<u32> = (0..self.pos.len() as u32).collect();
        fn find(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        for t in &self.tri {
            for k in 1..3 {
                let (a, b) = (find(&mut root, t[0]), find(&mut root, t[k]));
                root[a.max(b) as usize] = a.min(b);
            }
        }
        let mut boxes = vec![Aabb::EMPTY; self.pos.len()];
        let piece: Vec<usize> = self.tri.iter().map(|t| find(&mut root, t[0]) as usize).collect();
        for (t, &p) in self.tri.iter().zip(&piece) {
            t.iter().for_each(|&i| boxes[p].add(self.pos[i as usize]));
        }
        let side = |b: &Aabb| {
            let s = b.size();
            (s.x * s.y).max(s.y * s.z).max(s.x * s.z)
        };
        let sides: Vec<f32> = boxes.iter().map(|b| if b.is_empty() { 0.0 } else { side(b) }).collect();
        let limit = sides.iter().fold(0.0f32, |a, b| a.max(*b)).min(size * size);
        self.only(|i| sides[piece[i]] >= limit)
    }

    pub fn transform(&mut self, x: &Xf) {
        for p in self.pos.iter_mut() {
            *p = x.apply(*p);
        }
        if x.det() < 0.0 {
            for t in self.tri.iter_mut() {
                t.swap(1, 2);
            }
        }
    }
    pub fn append(&mut self, o: &Raw) {
        let b = self.pos.len() as u32;
        self.pos.extend_from_slice(&o.pos);
        self.tri.extend(o.tri.iter().map(|t| [t[0] + b, t[1] + b, t[2] + b]));
    }
    pub fn volume(&self) -> f32 {
        let mut v = 0.0f64;
        for t in &self.tri {
            let (a, b, c) = (self.pos[t[0] as usize], self.pos[t[1] as usize], self.pos[t[2] as usize]);
            v += a.dot(b.cross(c)) as f64;
        }
        (v / 6.0) as f32
    }
    /// Make the shell face outward (positive volume).
    pub fn orient_outward(&mut self) {
        if self.volume() < 0.0 {
            for t in self.tri.iter_mut() {
                t.swap(1, 2);
            }
        }
    }
    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for p in &self.pos {
            b.add(*p);
        }
        b
    }
    /// Closed: every directed edge has a matching opposite edge (no holes, consistent winding).
    pub fn is_closed(&self) -> bool {
        closed_tris(&self.pos, self.tri.iter().copied())
    }
}

fn orient_parity(t: &[u32; 3]) -> bool {
    // even permutation of the sorted order?
    let (a, b, c) = (t[0], t[1], t[2]);
    (a < b) as u8 + (b < c) as u8 + (c < a) as u8 == 2
}

/// Watertight test on positions (welded at 1 µm): every directed edge has its reverse.
pub fn closed_tris(pos: &[V3], tris: impl Iterator<Item = [u32; 3]>) -> bool {
    let mut map: FastMap<(i64, i64, i64), u32> = FastMap::default();
    let mut id = Vec::with_capacity(pos.len());
    for p in pos {
        let n = map.len() as u32;
        id.push(*map.entry(qkey(*p)).or_insert(n));
    }
    let mut edges: FastMap<(u32, u32), i32> = FastMap::default();
    for t in tris {
        let t = [id[t[0] as usize], id[t[1] as usize], id[t[2] as usize]];
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a < b {
                *edges.entry((a, b)).or_insert(0) += 1;
            } else {
                *edges.entry((b, a)).or_insert(0) -= 1;
            }
        }
    }
    edges.values().all(|v| *v == 0)
}

/// Final mesh: one vertex per (position, normal, uv) combination.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
    pub idx: Vec<u32>,
}

impl Mesh {
    pub fn tri_count(&self) -> usize {
        self.idx.len() / 3
    }
    pub fn append(&mut self, o: &Mesh) {
        let b = self.pos.len() as u32;
        self.pos.extend_from_slice(&o.pos);
        self.nrm.extend_from_slice(&o.nrm);
        self.uv.extend_from_slice(&o.uv);
        self.idx.extend(o.idx.iter().map(|i| i + b));
    }
    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for p in &self.pos {
            b.add(*p);
        }
        b
    }
    pub fn translate(&mut self, d: V3) {
        for p in self.pos.iter_mut() {
            *p += d;
        }
    }
    pub fn is_closed(&self) -> bool {
        closed_tris(&self.pos, self.idx.chunks_exact(3).map(|c| [c[0], c[1], c[2]]))
    }
}

/// Box projection: (u axis, v axis, u sign, v sign) per dominant normal direction.
fn proj(axis: usize, long: usize, p: V3) -> [f32; 2] {
    // axis: 0=+X 1=-X 2=+Y 3=-Y 4=+Z 5=-Z
    let (u, v) = match axis {
        0 => (-p.z, p.y),
        1 => (p.z, p.y),
        2 => (p.x, -p.z),
        3 => (p.x, p.z),
        4 => (p.x, p.y),
        _ => (-p.x, p.y),
    };
    // grain follows the long axis of the shell when it lies in the projection plane
    let n_axis = axis / 2;
    let u_axis = match n_axis {
        0 => 2,
        _ => 0,
    };
    let v_axis = match n_axis {
        1 => 2,
        _ => 1,
    };
    if long != n_axis && long == v_axis && long != u_axis { [v, u] } else { [u, v] }
}

/// Turn a raw shell into a render mesh: crease-split normals and box-projected UVs.
/// `tile` = metres per texture repeat. Grain (texture u) follows the long axis of each connected shell,
/// so table legs get vertical grain and the top runs lengthwise.
pub fn finalize(raw: &Raw, crease_deg: f32, tile: f32) -> Mesh {
    let nv = raw.pos.len();
    let nt = raw.tri.len();
    // connected shells (union-find over triangle corners) and their long axis
    let mut up: Vec<u32> = (0..nv as u32).collect();
    fn root(up: &mut [u32], mut x: u32) -> u32 {
        while up[x as usize] != x {
            up[x as usize] = up[up[x as usize] as usize];
            x = up[x as usize];
        }
        x
    }
    for t in &raw.tri {
        let a = root(&mut up, t[0]);
        for &v in &t[1..] {
            let b = root(&mut up, v);
            if a != b {
                up[b as usize] = a;
            }
        }
    }
    let mut cb = vec![Aabb::EMPTY; nv];
    let comp: Vec<u32> = (0..nv as u32).map(|v| root(&mut up, v)).collect();
    for v in 0..nv as u32 {
        let r = comp[v as usize] as usize;
        cb[r] = cb[r].union(&Aabb { min: raw.pos[v as usize], max: raw.pos[v as usize] });
    }
    let mut fnrm = Vec::with_capacity(nt);
    for t in &raw.tri {
        let (a, b, c) = (raw.pos[t[0] as usize], raw.pos[t[1] as usize], raw.pos[t[2] as usize]);
        fnrm.push((b - a).cross(c - a));
    }
    let funit: Vec<V3> = fnrm.iter().map(|n| n.norm()).collect();
    // vertex -> faces (CSR)
    let mut cnt = vec![0u32; nv + 1];
    for t in &raw.tri {
        for &v in t {
            cnt[v as usize + 1] += 1;
        }
    }
    for i in 0..nv {
        cnt[i + 1] += cnt[i];
    }
    let mut fill = cnt.clone();
    let mut adj = vec![0u32; nt * 3];
    // adj holds corner ids (face * 3 + corner); the corner angles are computed once
    let mut ang = vec![0.0f32; nt * 3];
    for (fi, t) in raw.tri.iter().enumerate() {
        for (ci, &v) in t.iter().enumerate() {
            adj[fill[v as usize] as usize] = (fi * 3 + ci) as u32;
            fill[v as usize] += 1;
            let p0 = raw.pos[v as usize];
            let e1 = (raw.pos[t[(ci + 1) % 3] as usize] - p0).norm();
            let e2 = (raw.pos[t[(ci + 2) % 3] as usize] - p0).norm();
            ang[fi * 3 + ci] = e1.dot(e2).clamp(-1.0, 1.0).acos();
        }
    }
    let cos_c = crease_deg.to_radians().cos();
    let inv_tile = 1.0 / tile.max(1e-4);
    let mut out = Mesh::default();
    let mut map: FastMap<(u32, i32, i32, i32, u8), u32> = FastMap::with_capacity_and_hasher(nv * 2, Default::default());
    out.idx.reserve(nt * 3);
    for (fi, t) in raw.tri.iter().enumerate() {
        let long = long_axis(cb[comp[t[0] as usize] as usize].size());
        let fu = funit[fi];
        let a = fu.abs();
        let axis = if a.x >= a.y && a.x >= a.z {
            if fu.x >= 0.0 { 0 } else { 1 }
        } else if a.y >= a.z {
            if fu.y >= 0.0 { 2 } else { 3 }
        } else if fu.z >= 0.0 {
            4
        } else {
            5
        };
        for &v in t {
            let mut n = V3::ZERO;
            for k in cnt[v as usize]..cnt[v as usize + 1] {
                let c = adj[k as usize] as usize;
                let g = c / 3;
                if funit[g].dot(fu) >= cos_c {
                    // area x angle weighting: big flat faces dominate thin fillet/bevel strips
                    n += fnrm[g] * ang[c];
                }
            }
            let n = if n.len() < 1e-12 { fu } else { n.norm() };
            let q = |x: f32| (x * 4096.0).round() as i32;
            let key = (v, q(n.x), q(n.y), q(n.z), axis as u8);
            let id = *map.entry(key).or_insert_with(|| {
                let p = raw.pos[v as usize];
                out.pos.push(p);
                out.nrm.push(n);
                let uv = proj(axis, long, p);
                out.uv.push([uv[0] * inv_tile, uv[1] * inv_tile]);
                (out.pos.len() - 1) as u32
            });
            out.idx.push(id);
        }
    }
    out
}

/// Long axis of a box size (0..2).
pub fn long_axis(s: V3) -> usize {
    if s.x >= s.y && s.x >= s.z {
        0
    } else if s.y >= s.z {
        1
    } else {
        2
    }
}

/// A unit cube shell centred at 0 (12 triangles), used by tests and as a fallback.
pub fn cube(h: V3) -> Raw {
    let mut pos = Vec::new();
    for i in 0..8 {
        pos.push(v3(
            if i & 1 == 0 { -h.x } else { h.x },
            if i & 2 == 0 { -h.y } else { h.y },
            if i & 4 == 0 { -h.z } else { h.z },
        ));
    }
    let tri = vec![
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    let mut r = Raw { pos, tri };
    r.orient_outward();
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cube_closed_and_finalized() {
        let c = cube(v3(0.5, 0.5, 0.5));
        assert!(c.is_closed());
        assert!((c.volume() - 1.0).abs() < 1e-5);
        let m = finalize(&c, 40.0, 1.0);
        assert_eq!(m.tri_count(), 12);
        assert_eq!(m.pos.len(), 24);
        assert!(m.is_closed());
    }
}
