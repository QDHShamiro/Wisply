//! Coarser levels of a finished mesh (`--lod` of people and animals). Every vertex that is left is
//! one of the input, so normals, uvs, bone weights and face shapes stay valid and all levels
//! share the textures of the first one.

use crate::math::V3;
use crate::mesh::Mesh;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Bone weights of a point.
pub type Bones = [(u16, f32); 4];

/// How far a surface moves by a full change of its bone, in metres: keeps the rings of a joint.
const BEND: f32 = 0.02;
/// Flat surfaces lose their short edges first.
const SHORT: f64 = 5e-4;

/// Sum of weighted squared distances to planes and the sum of the weights.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 11]);

impl Quadric {
    fn plane(&mut self, n: V3, p: V3, w: f64) {
        let (a, b, c, d) = (n.x as f64, n.y as f64, n.z as f64, -n.dot(p) as f64);
        let q = [a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d, 1.0];
        self.0.iter_mut().zip(q).for_each(|(s, q)| *s += q * w);
    }
    fn plus(mut self, o: &Quadric) -> Quadric {
        self.0.iter_mut().zip(o.0).for_each(|(s, q)| *s += q);
        self
    }
    /// Mean squared distance of `p` to the planes.
    fn err(&self, p: V3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        let e = q[0] * x * x
            + q[4] * y * y
            + q[7] * z * z
            + q[9]
            + 2.0 * (q[1] * x * y + q[2] * x * z + q[3] * x + q[5] * y * z + q[6] * y + q[8] * z);
        (e / q[10].max(1e-30)).max(0.0)
    }
}

/// The meshes as one: vertices welded by position, corners keep their own vertex of the input.
struct Net {
    pos: Vec<V3>,
    /// triangles as welded vertices and as input vertices
    tri: Vec<[u32; 3]>,
    own: Vec<[u32; 3]>,
    alive: Vec<bool>,
    /// faces around every vertex
    around: Vec<Vec<u32>>,
    /// number of borders and seams that meet in a vertex
    lines: Vec<u32>,
    quad: Vec<Quadric>,
    bones: Vec<Bones>,
    /// how much closer than the rest a vertex is looked at, squared
    care: Vec<f32>,
}

impl Net {
    /// Faces with both `a` and `b`.
    fn shared(&self, a: u32, b: u32) -> impl Iterator<Item = u32> + '_ {
        self.around[a as usize].iter().copied().filter(move |&t| self.tri[t as usize].contains(&b))
    }

    /// The input vertex of corner `v` in face `t`.
    fn corner(&self, t: u32, v: u32) -> u32 {
        let k = self.tri[t as usize].iter().position(|&x| x == v).unwrap_or(0);
        self.own[t as usize][k]
    }

    /// Cost of moving `a` onto `b`.
    fn cost(&self, a: u32, b: u32) -> f64 {
        let (a, b) = (a as usize, b as usize);
        let l = (self.pos[a] - self.pos[b]).len() as f64;
        let of = |s: &Bones, bone: u16| s.iter().filter(|w| w.0 == bone).map(|w| w.1).sum::<f32>();
        let (wa, wb) = (&self.bones[a], &self.bones[b]);
        // what `a` loses, counted once for every bone
        let bend: f32 = (0..4)
            .filter(|&i| wa[..i].iter().all(|w| w.0 != wa[i].0))
            .map(|i| (of(wa, wa[i].0) - of(wb, wa[i].0)).max(0.0))
            .sum();
        let shape = self.quad[a].plus(&self.quad[b]).err(self.pos[b]) + ((bend * BEND) as f64).powi(2);
        (shape + SHORT * l * l) * self.care[a] as f64
    }

    /// May `a` move onto `b`? Then the new input vertex for every one `a` has.
    fn fits(&self, a: u32, b: u32) -> Option<Vec<(u32, u32)>> {
        let faces: Vec<u32> = self.shared(a, b).collect();
        let mut to: Vec<(u32, u32)> = Vec::with_capacity(2);
        for &t in &faces {
            let (x, y) = (self.corner(t, a), self.corner(t, b));
            match to.iter().find(|m| m.0 == x) {
                Some(m) if m.1 != y => return None,
                Some(_) => {}
                None => to.push((x, y)),
            }
        }
        // a vertex on a border or seam only slides along it
        let line = faces.len() == 1 || to.len() == 2;
        match self.lines[a as usize] {
            0 => {}
            2 if line => {}
            _ => return None,
        }
        // the last faces of a piece stay
        if faces.is_empty()
            || (self.around[a as usize].len() == faces.len() && self.around[b as usize].len() == faces.len())
        {
            return None;
        }
        // the surface stays a surface: only the shared faces touch both ends
        let ring = |v: u32| {
            let mut r: Vec<u32> = self.around[v as usize]
                .iter()
                .flat_map(|&t| self.tri[t as usize])
                .filter(|&x| x != a && x != b)
                .collect();
            r.sort_unstable();
            r.dedup();
            r
        };
        let rb = ring(b);
        if ring(a).iter().filter(|x| rb.binary_search(x).is_ok()).count() != faces.len() {
            return None;
        }
        for &t in &self.around[a as usize] {
            if faces.contains(&t) {
                continue;
            }
            let own = self.corner(t, a);
            if !to.iter().any(|m| m.0 == own) {
                return None;
            }
            let at =
                |move_a: bool| self.tri[t as usize].map(|v| self.pos[if v == a && move_a { b } else { v } as usize]);
            let (p, q) = (at(false), at(true));
            let (n0, n1) = ((p[1] - p[0]).cross(p[2] - p[0]), (q[1] - q[0]).cross(q[2] - q[0]));
            if n1.len() < 1e-12 || n0.norm().dot(n1.norm()) < 0.25 {
                return None;
            }
        }
        Some(to)
    }

    /// Move `a` onto `b`; returns the number of faces that are gone.
    fn join(&mut self, a: u32, b: u32, to: &[(u32, u32)]) -> usize {
        let gone: Vec<u32> = self.shared(a, b).collect();
        for &t in &gone {
            self.alive[t as usize] = false;
            for v in self.tri[t as usize] {
                self.around[v as usize].retain(|&x| x != t);
            }
        }
        for t in std::mem::take(&mut self.around[a as usize]) {
            for k in 0..3 {
                if self.tri[t as usize][k] == a {
                    let own = &mut self.own[t as usize][k];
                    self.tri[t as usize][k] = b;
                    *own = to.iter().find(|m| m.0 == *own).map_or(*own, |m| m.1);
                }
            }
            self.around[b as usize].push(t);
        }
        self.quad[b as usize] = self.quad[a as usize].plus(&self.quad[b as usize]);
        gone.len()
    }
}

/// `meshes` with together about `target` triangles, the shape kept where it is seen most. `bones`
/// gives the weights of points on a figure that bends; `care` how many times closer than the rest a
/// point of a mesh with these weights is looked at.
pub fn coarser(
    meshes: &[&Mesh],
    target: usize,
    bones: impl Fn(&[V3]) -> Vec<Bones>,
    care: impl Fn(usize, &Bones) -> f32,
) -> Vec<Mesh> {
    let mut left: usize = meshes.iter().map(|m| m.tri_count()).sum();
    if left <= target {
        return meshes.iter().map(|m| (*m).clone()).collect();
    }
    let mut net = net_of(meshes, bones, care);
    let mut stamp = vec![0u32; net.pos.len()];
    let mut heap = BinaryHeap::new();
    // non-negative f32 bits sort like the numbers; ties go by the vertices
    let entry = |net: &Net, stamp: &[u32], a: u32, b: u32| {
        Reverse(((net.cost(a, b) as f32).to_bits(), a, b, stamp[a as usize], stamp[b as usize]))
    };
    for t in &net.tri {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            for (a, b) in [(a, b), (b, a)] {
                if matches!(net.lines[a as usize], 0 | 2) {
                    heap.push(entry(&net, &stamp, a, b));
                }
            }
        }
    }
    while left > target {
        let Some(Reverse((_, a, b, sa, sb))) = heap.pop() else { break };
        if stamp[a as usize] != sa || stamp[b as usize] != sb {
            continue;
        }
        let Some(to) = net.fits(a, b) else { continue };
        left -= net.join(a, b, &to);
        stamp[a as usize] = u32::MAX;
        stamp[b as usize] += 1;
        let mut ring: Vec<u32> =
            net.around[b as usize].iter().flat_map(|&t| net.tri[t as usize]).filter(|&x| x != b).collect();
        ring.sort_unstable();
        ring.dedup();
        for x in ring {
            for (a, b) in [(x, b), (b, x)] {
                if matches!(net.lines[a as usize], 0 | 2) {
                    heap.push(entry(&net, &stamp, a, b));
                }
            }
        }
    }
    // back to single meshes
    let mut out = Vec::with_capacity(meshes.len());
    let (mut vert, mut face) = (0u32, 0usize);
    for m in meshes {
        let mut to = vec![u32::MAX; m.pos.len()];
        let mut o = Mesh::default();
        for t in face..face + m.tri_count() {
            if !net.alive[t] {
                continue;
            }
            for own in net.own[t] {
                let v = (own - vert) as usize;
                if to[v] == u32::MAX {
                    to[v] = o.pos.len() as u32;
                    o.pos.push(m.pos[v]);
                    o.nrm.push(m.nrm[v]);
                    o.uv.push(m.uv[v]);
                }
                o.idx.push(to[v]);
            }
        }
        vert += m.pos.len() as u32;
        face += m.tri_count();
        out.push(o);
    }
    out
}

fn net_of(meshes: &[&Mesh], bones: impl Fn(&[V3]) -> Vec<Bones>, care: impl Fn(usize, &Bones) -> f32) -> Net {
    let (mut pos, mut tri, mut own) = (Vec::new(), Vec::new(), Vec::new());
    let mut alive = Vec::new();
    let (mut base, mut from) = (0u32, Vec::new());
    for (k, m) in meshes.iter().enumerate() {
        let bits = |v: &[f32]| {
            v.iter().fold(0u64, |h, x| (h ^ (x + 0.0).to_bits() as u64).wrapping_mul(0x100_0000_01b3).rotate_left(23))
        };
        let mut at: HashMap<[u32; 3], u32> = HashMap::with_capacity(m.pos.len());
        let mut same: HashMap<(u32, u64), u32> = HashMap::with_capacity(m.pos.len());
        let ids: Vec<(u32, u32)> = (0..m.pos.len())
            .map(|i| {
                let p = m.pos[i];
                let v = *at.entry(p.arr().map(|x| (x + 0.0).to_bits())).or_insert_with(|| {
                    pos.push(p);
                    pos.len() as u32 - 1
                });
                let n = m.nrm[i];
                let look = bits(&[n.x, n.y, n.z, m.uv[i][0], m.uv[i][1]]);
                (v, *same.entry((v, look)).or_insert(base + i as u32))
            })
            .collect();
        for c in m.idx.chunks_exact(3) {
            let f = [ids[c[0] as usize], ids[c[1] as usize], ids[c[2] as usize]];
            let t = f.map(|x| x.0);
            tri.push(t);
            own.push(f.map(|x| x.1));
            alive.push(t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
        }
        base += m.pos.len() as u32;
        from.resize(pos.len(), k);
    }
    let mut around = vec![Vec::new(); pos.len()];
    let mut quad = vec![Quadric::default(); pos.len()];
    let mut sides: Vec<(u32, u32, u32)> = Vec::with_capacity(tri.len() * 3);
    for (i, t) in tri.iter().enumerate().filter(|(i, _)| alive[*i]) {
        let [a, b, c] = t.map(|v: u32| pos[v as usize]);
        let n: V3 = (b - a).cross(c - a);
        for k in 0..3 {
            around[t[k] as usize].push(i as u32);
            quad[t[k] as usize].plane(n.norm(), a, n.len() as f64 / 6.0);
            let (v, w) = (t[k], t[(k + 1) % 3]);
            sides.push((v.min(w), v.max(w), i as u32));
        }
    }
    sides.sort_unstable();
    let bones = bones(&pos);
    let care = from.iter().zip(&bones).map(|(&k, b)| care(k, b).powi(2)).collect();
    let mut net = Net { lines: vec![0; pos.len()], pos, tri, own, alive, around, quad, bones, care };
    for e in sides.chunk_by(|x, y| (x.0, x.1) == (y.0, y.1)) {
        let (a, b) = (e[0].0, e[0].1);
        let ends = |t: u32| (net.corner(t, a), net.corner(t, b));
        match e {
            [x, y] if ends(x.2) == ends(y.2) => continue,
            [_] | [_, _] => {
                net.lines[a as usize] += 1;
                net.lines[b as usize] += 1;
            }
            // three faces at one edge: nothing moves there
            _ => {
                net.lines[a as usize] += 3;
                net.lines[b as usize] += 3;
            }
        }
        // a wall along the line keeps its course
        let (p, d) = (net.pos[a as usize], net.pos[b as usize] - net.pos[a as usize]);
        for s in e {
            let [x, y, z] = net.tri[s.2 as usize].map(|v| net.pos[v as usize]);
            let wall = d.cross((y - x).cross(z - x)).norm();
            for v in [a, b] {
                net.quad[v as usize].plane(wall, p, d.dot(d) as f64);
            }
        }
    }
    net
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    /// A tube with a uv seam, open at both ends, bent by two bones in the middle.
    fn tube(rings: usize, sides: usize) -> Mesh {
        let mut m = Mesh::default();
        for r in 0..=rings {
            for s in 0..=sides {
                let (y, t) = (r as f32 / rings as f32, (s % sides) as f32 / sides as f32 * std::f32::consts::TAU);
                let n = v3(t.cos(), 0.0, t.sin());
                m.pos.push(n * 0.05 + v3(0.0, y, 0.0));
                m.nrm.push(n);
                m.uv.push([s as f32 / sides as f32, y]);
            }
        }
        let w = sides as u32 + 1;
        for r in 0..rings as u32 {
            for s in 0..sides as u32 {
                let i = r * w + s;
                m.idx.extend([i, i + w, i + 1, i + 1, i + w, i + w + 1]);
            }
        }
        m
    }

    fn none(p: &[V3]) -> Vec<Bones> {
        vec![[(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]; p.len()]
    }

    #[test]
    fn a_coarser_tube_keeps_ends_seam_and_joint() {
        let m = tube(40, 24);
        let bones = |p: &[V3]| {
            p.iter()
                .map(|p| {
                    let k = crate::math::smoothstep(0.4, 0.6, p.y);
                    [(1, 1.0 - k), (2, k), (0, 0.0), (0, 0.0)]
                })
                .collect::<Vec<Bones>>()
        };
        let c = &coarser(&[&m], 300, bones, |_, _| 1.0)[0];
        assert!(c.tri_count() <= 300 && c.tri_count() > 280, "{}", c.tri_count());
        // only points of the input, each with its own uv
        for (p, u) in c.pos.iter().zip(&c.uv) {
            assert!(m.pos.iter().zip(&m.uv).any(|(q, v)| p == q && u == v));
        }
        // no face runs over the seam
        for f in c.idx.chunks_exact(3) {
            let u = [0, 1, 2].map(|k| c.uv[f[k] as usize][0]);
            let wide = u.iter().fold(0.0f32, |a, x| a.max(*x)) - u.iter().fold(1.0f32, |a, x| a.min(*x));
            assert!(wide < 0.5, "{u:?}");
        }
        let near = |lo: f32, hi: f32| c.pos.iter().filter(|p| p.y > lo && p.y < hi).count();
        assert!(near(0.38, 0.62) * 2 > near(0.02, 0.98), "the joint keeps its rings");
        for end in [0.0, 1.0] {
            let r = c.pos.iter().filter(|p| p.y == end).count();
            assert!(r >= 7, "end {end}: {r}");
        }
    }

    #[test]
    fn small_enough_meshes_stay_and_pieces_do_not_vanish() {
        let (a, b) = (tube(2, 6), tube(30, 20));
        let same = coarser(&[&a, &b], 5000, none, |_, _| 1.0);
        assert_eq!((same[0].idx.len(), same[1].idx.len()), (a.idx.len(), b.idx.len()));
        let few = coarser(&[&a, &b], 40, none, |_, _| 1.0);
        assert!(few.iter().all(|m| m.tri_count() > 0));
        assert!(few.iter().map(|m| m.tri_count()).sum::<usize>() < 120);
    }
    #[test]
    fn what_is_looked_at_keeps_more() {
        let (a, b) = (tube(20, 20), tube(20, 20));
        let c = coarser(&[&a, &b], 500, none, |k, _| if k == 0 { 3.0 } else { 1.0 });
        assert!(c[0].tri_count() > c[1].tri_count() * 3 / 2, "{} {}", c[0].tri_count(), c[1].tri_count());
    }
}
