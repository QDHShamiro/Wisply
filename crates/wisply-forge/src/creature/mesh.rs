//! From the body field to a watertight game mesh: marching tetrahedra on a rectilinear grid that
//! is finer around head and feet (never leaves a hole or a doubled edge), then a quadric edge
//! collapse down to the triangle budget that spends more of it where the eye looks.

use super::field::Body;
use crate::math::FastMap;
use crate::math::{V3, v3};
use crate::mesh::Raw;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// A box that wants cells of size `h`.
#[derive(Clone, Copy, Debug)]
pub struct Fine {
    pub lo: V3,
    pub hi: V3,
    pub h: f32,
}

/// Grid coordinates on one axis: `h` wide, narrower near the fine boxes, growing gently between.
fn axis(lo: f32, hi: f32, h: f32, fine: &[(f32, f32, f32)]) -> Vec<f32> {
    let step = |x: f32| fine.iter().fold(h, |s, &(a, b, hf)| s.min(hf + 0.35 * (a - x).max(x - b).max(0.0)));
    let mut out = vec![lo];
    let mut x = lo;
    while x < hi && out.len() < 1500 {
        let s = step(x);
        x += step(x + s).min(s);
        out.push(x);
    }
    out
}

const TETS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]];

fn corner(q: usize) -> (usize, usize, usize) {
    (q & 1, (q >> 1) & 1, (q >> 2) & 1)
}

/// Sign of the volume of a tet of the unit cube.
fn tet_sign(t: &[usize; 4]) -> f32 {
    let p = t.map(|q| {
        let c = corner(q);
        v3(c.0 as f32, c.1 as f32, c.2 as f32)
    });
    (p[1] - p[0]).dot((p[2] - p[0]).cross(p[3] - p[0])).signum()
}

/// The surface of the field as a closed, outward-facing shell.
pub fn polygonize(body: &Body, h: f32, fine: &[Fine]) -> Raw {
    let b = body.bounds.grow(2.5 * h);
    let ax: [Vec<f32>; 3] = [0, 1, 2].map(|k| {
        let f: Vec<(f32, f32, f32)> = fine.iter().map(|f| (f.lo[k], f.hi[k], f.h)).collect();
        axis(b.min[k], b.max[k], h, &f)
    });
    let n = [ax[0].len(), ax[1].len(), ax[2].len()];
    let at = |i: usize, j: usize, k: usize| v3(ax[0][i], ax[1][j], ax[2][k]);
    let id = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
    // blocks of 4 cells: only those near the surface are sampled finely
    const B: usize = 4;
    let nb = [0, 1, 2].map(|k| (n[k] - 1).div_ceil(B));
    let blocks: Vec<(f32, bool)> = (0..nb[0] * nb[1] * nb[2])
        .into_par_iter()
        .map(|c| {
            let i = [c % nb[0], (c / nb[0]) % nb[1], c / (nb[0] * nb[1])];
            let lo = [0, 1, 2].map(|k| ax[k][i[k] * B]);
            let hi = [0, 1, 2].map(|k| ax[k][((i[k] + 1) * B).min(n[k] - 1)]);
            let (lo, hi) = (v3(lo[0], lo[1], lo[2]), v3(hi[0], hi[1], hi[2]));
            let d = body.dist((lo + hi) * 0.5);
            (d, d.abs() <= 0.8 * (hi - lo).len() + 0.5 * h)
        })
        .collect();
    let mut need = vec![false; n[0] * n[1] * n[2]];
    let mut val = vec![0.0f32; n[0] * n[1] * n[2]];
    let each_block = |f: &mut dyn FnMut(usize, [std::ops::RangeInclusive<usize>; 3])| {
        for c in 0..blocks.len() {
            let i = [c % nb[0], (c / nb[0]) % nb[1], c / (nb[0] * nb[1])];
            f(c, [0, 1, 2].map(|k| i[k] * B..=((i[k] + 1) * B).min(n[k] - 1)));
        }
    };
    each_block(&mut |c, [x, y, z]| {
        for k in z.clone() {
            for j in y.clone() {
                for i in x.clone() {
                    val[id(i, j, k)] = if blocks[c].0 < 0.0 { -1.0 } else { 1.0 };
                    need[id(i, j, k)] |= blocks[c].1;
                }
            }
        }
    });
    val.par_chunks_mut(n[0] * n[1]).enumerate().for_each(|(k, slice)| {
        for (s, v) in slice.iter_mut().enumerate() {
            if need[k * n[0] * n[1] + s] {
                let d = body.dist(at(s % n[0], s / n[0], k));
                // a sample exactly on the surface would fold two sheets into one point
                *v = if d == 0.0 { 1e-7 } else { d };
            }
        }
    });
    let signs: [f32; 6] = std::array::from_fn(|t| tet_sign(&TETS[t]));
    let mut raw = Raw::default();
    let mut edges: FastMap<(u32, u32), u32> = FastMap::default();
    for k in 0..n[2] - 1 {
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let nodes: [usize; 8] = std::array::from_fn(|q| {
                    let c = corner(q);
                    id(i + c.0, j + c.1, k + c.2)
                });
                let inside = nodes.iter().filter(|&&x| val[x] < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let pos: [V3; 8] = std::array::from_fn(|q| {
                    let c = corner(q);
                    at(i + c.0, j + c.1, k + c.2)
                });
                for (ti, t) in TETS.iter().enumerate() {
                    // inside corners first; every swap turns the tet over
                    let mut v = *t;
                    let mut sign = signs[ti];
                    let mut m = 0;
                    for s in 0..4 {
                        if val[nodes[v[s]]] < 0.0 {
                            if s != m {
                                v.swap(s, m);
                                sign = -sign;
                            }
                            m += 1;
                        }
                    }
                    if m == 0 || m == 4 {
                        continue;
                    }
                    let mut cross = |a: usize, b: usize| -> u32 {
                        let (na, nb) = (nodes[v[a]], nodes[v[b]]);
                        let key = (na.min(nb) as u32, na.max(nb) as u32);
                        *edges.entry(key).or_insert_with(|| {
                            let (lo, hi) = if na < nb { (v[a], v[b]) } else { (v[b], v[a]) };
                            let (fa, fb) = (val[nodes[lo]], val[nodes[hi]]);
                            let s = (fa / (fa - fb)).clamp(0.04, 0.96);
                            raw.pos.push(pos[lo].lerp(pos[hi], s));
                            raw.pos.len() as u32 - 1
                        })
                    };
                    let tris: &[[u32; 3]] = &match m {
                        1 => vec![[cross(0, 1), cross(0, 2), cross(0, 3)]],
                        3 => vec![[cross(3, 0), cross(3, 1), cross(3, 2)]],
                        _ => {
                            let (ik, il, jl, jk) = (cross(0, 2), cross(0, 3), cross(1, 3), cross(1, 2));
                            vec![[ik, il, jl], [ik, jl, jk]]
                        }
                    };
                    for &[a, b, c] in tris {
                        raw.tri.push(if sign > 0.0 { [a, b, c] } else { [a, c, b] });
                    }
                }
            }
        }
    }
    raw
}

#[derive(Clone, Copy, Default)]
struct Quad([f64; 10]);

impl Quad {
    fn plane(n: V3, p: V3, w: f64) -> Quad {
        let (a, b, c) = (n.x as f64, n.y as f64, n.z as f64);
        let d = -(a * p.x as f64 + b * p.y as f64 + c * p.z as f64);
        Quad([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d].map(|x| x * w))
    }
    fn add(&mut self, o: &Quad) {
        for k in 0..10 {
            self.0[k] += o.0[k];
        }
    }
    fn err(&self, p: V3) -> f64 {
        let [a, b, c, d, e, f, g, h, i, j] = self.0;
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        x * (a * x + 2.0 * (b * y + c * z + d)) + y * (e * y + 2.0 * (f * z + g)) + z * (h * z + 2.0 * i) + j
    }
}

/// Share of the length term in the cost of an edge: it keeps flat skin evenly meshed.
const EVEN: f32 = 0.004;

/// Collapse edges of a closed mesh until at most `target` triangles are left. `weight` says how
/// much a place matters: a high value keeps small triangles there.
pub fn simplify(raw: &mut Raw, target: usize, weight: &(dyn Fn(V3) -> f32 + Sync)) {
    if raw.tri.len() <= target {
        return;
    }
    let w: Vec<f32> = raw.pos.par_iter().map(|p| weight(*p)).collect();
    let mut quads = vec![Quad::default(); raw.pos.len()];
    let mut area = 0.0f64;
    for t in &raw.tri {
        let p = t.map(|v| raw.pos[v as usize]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let len = n.len();
        if len > 1e-20 {
            let plane = Quad::plane(n / len, p[0], 1.0);
            t.iter().for_each(|&v| quads[v as usize].add(&plane));
            area += (0.5 * len * w[t[0] as usize]) as f64;
        }
    }
    let mut mesh = Shrink::new(std::mem::take(&mut raw.pos), std::mem::take(&mut raw.tri), quads, w);
    // Far more triangles than wanted: slices of the mesh lose their short edges first, side by
    // side, each with its cut rings left alone. The limit is a fraction of what an edge costs in
    // the end, so these are edges the last run over the whole mesh would take as well. The second
    // round has fewer slices, cut elsewhere, and takes what the first left at its rings.
    let end = EVEN * (area / (0.433 * target as f64)) as f32;
    for _ in 0..2 {
        let slices = mesh.tris.len() / SLICE;
        if slices > 1 && mesh.tris.len() > 3 * target {
            mesh = mesh.in_slices(slices, EARLY * end);
        }
    }
    mesh.run(target, f32::MAX);
    let (pos, tri) = mesh.packed();
    (raw.pos, raw.tri) = (pos, tri);
}

/// Triangles in one slice of the first run.
const SLICE: usize = 8000;
/// How far the first run goes, as a share of the cost at which the last one ends.
const EARLY: f32 = 0.5;
const END: u32 = u32::MAX;

/// A mesh whose edges are being collapsed.
struct Shrink {
    pos: Vec<V3>,
    tris: Vec<[u32; 3]>,
    quads: Vec<Quad>,
    w: Vec<f32>,
    /// the corners at each vertex as a chain: corner = 3 * triangle + place
    first: Vec<u32>,
    next: Vec<u32>,
    alive: Vec<bool>,
    live: usize,
    /// vertices that must stay where they are
    fixed: Vec<bool>,
}

impl Shrink {
    fn new(pos: Vec<V3>, tris: Vec<[u32; 3]>, quads: Vec<Quad>, w: Vec<f32>) -> Shrink {
        let mut first = vec![END; pos.len()];
        let mut next = vec![END; tris.len() * 3];
        for (i, t) in tris.iter().enumerate().rev() {
            for (k, &v) in t.iter().enumerate() {
                next[3 * i + k] = first[v as usize];
                first[v as usize] = (3 * i + k) as u32;
            }
        }
        let (live, alive, fixed) = (tris.len(), vec![true; tris.len()], vec![false; pos.len()]);
        Shrink { pos, tris, quads, w, first, next, alive, live, fixed }
    }

    /// Cost of an edge and the best place for the merged vertex.
    fn cost(&self, a: u32, b: u32) -> (f32, V3) {
        let (au, bu) = (a as usize, b as usize);
        let mut s = self.quads[au];
        s.add(&self.quads[bu]);
        let (pa, pb) = (self.pos[au], self.pos[bu]);
        let mut best = (f64::MAX, pa);
        for p in [(pa + pb) * 0.5, pa, pb] {
            let e = s.err(p);
            if e < best.0 {
                best = (e, p);
            }
        }
        let l = (pb - pa).dot(pb - pa);
        (((best.0.max(0.0) as f32 + EVEN * l) * self.w[au].max(self.w[bu])).max(0.0), best.1)
    }

    /// The live triangles at `v`; dead ones leave the chain on the way.
    fn around(&mut self, v: u32, out: &mut Vec<u32>) {
        out.clear();
        let (mut c, mut last) = (self.first[v as usize], END);
        while c != END {
            let after = self.next[c as usize];
            if self.alive[c as usize / 3] {
                out.push(c / 3);
                last = c;
            } else if last == END {
                self.first[v as usize] = after;
            } else {
                self.next[last as usize] = after;
            }
            c = after;
        }
    }

    /// Collapse the cheapest edge again and again, until `target` triangles are left or the next
    /// edge costs more than `limit`.
    fn run(&mut self, target: usize, limit: f32) {
        let nv = self.pos.len();
        let mut stamp = vec![0u32; nv];
        let mut first = Vec::with_capacity(self.tris.len() * 2);
        for t in &self.tris {
            for e in 0..3 {
                let (a, b) = (t[e], t[(e + 1) % 3]);
                if a < b && !self.fixed[a as usize] && !self.fixed[b as usize] {
                    let c = self.cost(a, b).0;
                    if c <= limit {
                        // non-negative floats sort like their bits
                        first.push(Reverse((c.to_bits(), a, b, 0u32, 0u32)));
                    }
                }
            }
        }
        let mut heap = BinaryHeap::from(first);
        let mut seen = vec![0u32; nv];
        let mut tick = 0u32;
        let (mut at_a, mut at_b) = (Vec::new(), Vec::new());
        while self.live > target {
            let Some(Reverse((_, a, b, sa, sb))) = heap.pop() else { break };
            let (au, bu) = (a as usize, b as usize);
            if stamp[au] != sa || stamp[bu] != sb {
                continue;
            }
            self.around(a, &mut at_a);
            self.around(b, &mut at_b);
            // link condition: the two ends share exactly the two opposite corners
            tick += 2;
            let mut shared = 0;
            for &t in &at_a {
                let t = self.tris[t as usize];
                shared += t.contains(&b) as u32;
                t.iter().for_each(|&x| seen[x as usize] = tick - 1);
            }
            let mut common = 0;
            for &t in &at_b {
                for &x in &self.tris[t as usize] {
                    if x != a && x != b && seen[x as usize] == tick - 1 {
                        seen[x as usize] = tick;
                        common += 1;
                    }
                }
            }
            if shared != 2 || common != 2 {
                continue;
            }
            let np = self.cost(a, b).1;
            if self.turns(&at_a, a, b, np) || self.turns(&at_b, b, a, np) {
                continue;
            }
            for &t in &at_b {
                let tri = &mut self.tris[t as usize];
                if tri.contains(&a) {
                    self.alive[t as usize] = false;
                    self.live -= 1;
                } else if let Some(k) = tri.iter().position(|x| *x == b) {
                    tri[k] = a;
                    let c = 3 * t as usize + k;
                    self.next[c] = self.first[au];
                    self.first[au] = c as u32;
                }
            }
            self.pos[au] = np;
            let other = self.quads[bu];
            self.quads[au].add(&other);
            stamp[au] += 1;
            stamp[bu] += 1;
            tick += 1;
            seen[au] = tick;
            self.around(a, &mut at_a);
            for &t in &at_a {
                for x in self.tris[t as usize] {
                    if seen[x as usize] != tick {
                        seen[x as usize] = tick;
                        if !self.fixed[x as usize] {
                            let c = self.cost(a, x).0;
                            if c <= limit {
                                heap.push(Reverse((c.to_bits(), a, x, stamp[au], stamp[x as usize])));
                            }
                        }
                    }
                }
            }
        }
    }

    /// Would a triangle at `v` turn over or become a needle if `v` moved to `to`?
    fn turns(&self, at: &[u32], v: u32, other: u32, to: V3) -> bool {
        at.iter().any(|&t| {
            let t = self.tris[t as usize];
            if t.contains(&other) {
                return false;
            }
            let p = t.map(|x| self.pos[x as usize]);
            let q = t.map(|x| if x == v { to } else { self.pos[x as usize] });
            let n0 = (p[1] - p[0]).cross(p[2] - p[0]);
            let n1 = (q[1] - q[0]).cross(q[2] - q[0]);
            let e2: f32 = (0..3).map(|k| (q[(k + 1) % 3] - q[k]).dot(q[(k + 1) % 3] - q[k])).sum();
            let quality = 3.464 * n1.len() / e2.max(1e-30);
            n0.len() > 1e-12 && (n0.norm().dot(n1.norm()) < 0.25 || quality < 0.04)
        })
    }

    /// `run` up to `limit` in `n` slices of the vertex list at once. The polygonizer numbers its
    /// vertices along the body, so a slice is a stretch of it.
    fn in_slices(self, n: usize, limit: f32) -> Shrink {
        let nv = self.pos.len();
        let step = nv.div_ceil(n);
        let mut inner: Vec<Vec<[u32; 3]>> = vec![Vec::new(); n];
        let mut fixed = vec![false; nv];
        let mut tris = Vec::new();
        for t in &self.tris {
            let s = t[0] as usize / step;
            if t.iter().all(|&v| v as usize / step == s) {
                inner[s].push(t.map(|v| v - (s * step) as u32));
            } else {
                t.iter().for_each(|&v| fixed[v as usize] = true);
                tris.push(*t);
            }
        }
        let parts: Vec<Shrink> = inner
            .into_par_iter()
            .enumerate()
            .map(|(s, tris)| {
                let r = s * step..((s + 1) * step).min(nv);
                let (pos, quads) = (self.pos[r.clone()].to_vec(), self.quads[r.clone()].to_vec());
                let mut part = Shrink::new(pos, tris, quads, self.w[r.clone()].to_vec());
                part.fixed.copy_from_slice(&fixed[r]);
                part.run(0, limit);
                part
            })
            .collect();
        let (mut pos, mut quads) = (Vec::with_capacity(nv), Vec::with_capacity(nv));
        for (s, p) in parts.into_iter().enumerate() {
            let live = p.tris.iter().zip(&p.alive).filter(|x| *x.1);
            tris.extend(live.map(|(t, _)| t.map(|v| v + (s * step) as u32)));
            pos.extend(p.pos);
            quads.extend(p.quads);
        }
        // leave out what is gone, in the same order: a later run works on close neighbours
        let mut map = vec![0; nv];
        tris.iter().flatten().for_each(|&v| map[v as usize] = 1);
        let mut out = (Vec::new(), Vec::new(), Vec::new());
        for v in (0..nv).filter(|&v| map[v] == 1).collect::<Vec<_>>() {
            map[v] = out.0.len() as u32;
            out.0.push(pos[v]);
            out.1.push(quads[v]);
            out.2.push(self.w[v]);
        }
        tris.iter_mut().flatten().for_each(|v| *v = map[*v as usize]);
        Shrink::new(out.0, tris, out.1, out.2)
    }

    /// The live triangles with the vertices they use.
    fn packed(self) -> (Vec<V3>, Vec<[u32; 3]>) {
        let mut map = vec![END; self.pos.len()];
        let mut pos = Vec::new();
        let live = self.tris.iter().zip(&self.alive).filter(|x| *x.1);
        let tri = live
            .map(|(t, _)| {
                t.map(|v| {
                    let u = v as usize;
                    if map[u] == END {
                        map[u] = pos.len() as u32;
                        pos.push(self.pos[u]);
                    }
                    map[u]
                })
            })
            .collect();
        (pos, tri)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creature::field::{Layers, Prim, Tag};

    #[test]
    fn a_carved_blend_stays_closed_at_any_budget() {
        let mut l = Layers::default();
        let (a, b) = (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        l.add.push(Prim::cone(a, b, 0.3, 0.2, 1.3, 0.1, 0, Tag::Torso));
        l.add.push(Prim::cone(b, v3(0.0, 0.6, 1.4), 0.2, 0.05, 1.0, 0.08, 0, Tag::Neck));
        // a thin slit and a socket: the places where grids like to pinch
        l.cut.push(Prim::oval(v3(0.0, 0.0, -0.2), v3(0.0, 0.0, 1.0), v3(0.5, 0.02, 0.3), 0.005, 0, Tag::Mouth));
        l.cut.push(Prim::oval(v3(0.27, 0.1, 0.5), v3(1.0, 0.0, 0.0), v3(0.08, 0.08, 0.08), 0.01, 0, Tag::Socket));
        let body = Body::new(l);
        let fine = [Fine { lo: v3(-0.4, -0.4, -0.3), hi: v3(0.4, 0.4, 0.2), h: 0.012 }];
        // the finer one is large enough to be taken in slices first
        for (h, least) in [(0.03, 1500), (0.01, 4 * SLICE)] {
            let mut r = polygonize(&body, h, &fine);
            assert!(r.tri_count() > least, "only {} tris", r.tri_count());
            assert!(r.is_closed(), "shell not closed");
            assert!(r.volume() > 0.1, "volume {}", r.volume());
            let v0 = r.volume();
            simplify(&mut r, 1500, &|_| 1.0);
            assert!((1400..=1500).contains(&r.tri_count()), "{} tris", r.tri_count());
            assert!(r.is_closed(), "shell not closed after simplifying");
            assert!((r.volume() - v0).abs() < 0.03 * v0, "volume {} -> {}", v0, r.volume());
            // the vertical radius is the wider one
            let bb = r.bounds();
            assert!(bb.max.y > 0.3 && bb.max.x < 0.3, "{bb:?}");
        }
    }
}
