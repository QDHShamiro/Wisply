//! The built model as a solid for measuring: its triangles in a bounding volume tree, rays
//! that see overlapping shells as one union, closest points and samples of the surface.

use crate::math::{Aabb, FastMap, V3};
use crate::pipeline::Model;

pub type P3 = [f64; 3];

pub fn p3(v: V3) -> P3 {
    [v.x as f64, v.y as f64, v.z as f64]
}
pub fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: P3) -> P3 {
    let l = len(a);
    if l > 0.0 { mul(a, 1.0 / l) } else { [0.0, 1.0, 0.0] }
}

/// A ray meeting the surface.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f64,
    pub tri: u32,
    /// leaving a shell (the ray runs along the outward normal)
    pub exit: bool,
    /// on an edge: the neighbour triangle reports the same crossing
    edge: bool,
}

struct Leaf {
    min: P3,
    max: P3,
    /// leaf: triangles `start..start + count`; else `start` is the right child
    start: u32,
    count: u32,
}

/// One part of a model: its name and how many of the triangles belong to it.
#[derive(Clone, Debug)]
pub struct Piece {
    pub name: String,
    /// shells: connected surfaces of this part (global numbers)
    pub shells: Vec<u32>,
}

pub struct Solid {
    pub tri: Vec<[P3; 3]>,
    /// outward unit normal of every triangle
    pub normal: Vec<P3>,
    /// part (node) of every triangle
    pub node: Vec<u32>,
    /// material (index into the model) of every triangle
    pub mat: Vec<u32>,
    /// connected surface of every triangle
    pub shell: Vec<u32>,
    pub pieces: Vec<Piece>,
    pub bounds: Aabb,
    /// longest side of the model
    pub size: f64,
    /// distances below this are "the same place"
    pub tol: f64,
    tree: Vec<Leaf>,
    order: Vec<u32>,
}

/// A point of the surface with its share of the area.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub p: P3,
    pub n: P3,
    pub area: f64,
    pub tri: u32,
}

impl Solid {
    pub fn new(model: &Model) -> Solid {
        let (mut tri, mut node, mut mat, mut shell) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut pieces = Vec::new();
        let mut shells = 0u32;
        for (ni, n) in model.nodes.iter().enumerate() {
            let mut ids: FastMap<(i64, i64, i64), u32> = FastMap::default();
            let mut up: Vec<u32> = Vec::new();
            let mut own: Vec<([u32; 3], [P3; 3], u32)> = Vec::new();
            for pr in model.prims(ni).iter() {
                let m = &pr.mesh;
                for c in m.idx.chunks_exact(3) {
                    let at: [V3; 3] = std::array::from_fn(|k| m.pos[c[k] as usize] + n.pos);
                    let id = at.map(|p| {
                        *ids.entry(crate::mesh::qkey(p)).or_insert_with(|| {
                            up.push(up.len() as u32);
                            up.len() as u32 - 1
                        })
                    });
                    own.push((id, at.map(p3), pr.mat as u32));
                }
            }
            for (id, ..) in &own {
                let a = root(&mut up, id[0]);
                for &v in &id[1..] {
                    let b = root(&mut up, v);
                    up[b as usize] = a;
                }
            }
            let mut number: FastMap<u32, u32> = FastMap::default();
            let mut list = Vec::new();
            for (id, p, m) in own {
                let r = root(&mut up, id[0]);
                let s = *number.entry(r).or_insert_with(|| {
                    list.push(shells);
                    shells += 1;
                    shells - 1
                });
                if len(cross(sub(p[1], p[0]), sub(p[2], p[0]))) <= 0.0 {
                    continue;
                }
                tri.push(p);
                node.push(ni as u32);
                mat.push(m);
                shell.push(s);
            }
            pieces.push(Piece { name: n.name.clone(), shells: list });
        }
        Solid::from_parts(tri, node, mat, shell, pieces)
    }

    fn from_parts(tri: Vec<[P3; 3]>, node: Vec<u32>, mat: Vec<u32>, shell: Vec<u32>, pieces: Vec<Piece>) -> Solid {
        let normal = tri.iter().map(|t| unit(cross(sub(t[1], t[0]), sub(t[2], t[0])))).collect();
        let mut bounds = Aabb::EMPTY;
        for t in &tri {
            for p in t {
                bounds.add(crate::math::v3(p[0] as f32, p[1] as f32, p[2] as f32));
            }
        }
        let size = if bounds.is_empty() { 1.0 } else { (bounds.size().max_elem() as f64).max(1e-6) };
        let mut order: Vec<u32> = (0..tri.len() as u32).collect();
        let mut tree = Vec::new();
        if !tri.is_empty() {
            let mid: Vec<P3> = tri.iter().map(|t| mul(add(add(t[0], t[1]), t[2]), 1.0 / 3.0)).collect();
            split(&tri, &mid, &mut order, 0, &mut tree);
        }
        Solid { tri, normal, node, mat, shell, pieces, bounds, size, tol: size * 2e-7 + 1e-8, tree, order }
    }

    pub fn min(&self) -> P3 {
        p3(self.bounds.min)
    }
    pub fn max(&self) -> P3 {
        p3(self.bounds.max)
    }

    /// Every crossing of the ray `from + t * dir` (dir of length 1) with `t` in `range`.
    pub fn hits(&self, from: P3, dir: P3, range: (f64, f64), out: &mut Vec<Hit>) {
        out.clear();
        if self.tree.is_empty() {
            return;
        }
        let inv = dir.map(|d| 1.0 / if d.abs() < 1e-12 { 1e-12f64.copysign(d) } else { d });
        let pad = self.tol * 4.0;
        let mut stack = vec![0u32];
        while let Some(at) = stack.pop() {
            let b = &self.tree[at as usize];
            let (mut lo, mut hi) = range;
            for a in 0..3 {
                let t0 = (b.min[a] - pad - from[a]) * inv[a];
                let t1 = (b.max[a] + pad - from[a]) * inv[a];
                lo = lo.max(t0.min(t1));
                hi = hi.min(t0.max(t1));
            }
            if lo > hi {
                continue;
            }
            if b.count == 0 {
                stack.push(at + 1);
                stack.push(b.start);
                continue;
            }
            for &i in &self.order[b.start as usize..(b.start + b.count) as usize] {
                let t = &self.tri[i as usize];
                let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
                let p = cross(dir, e2);
                let det = dot(e1, p);
                if det.abs() < 1e-30 {
                    continue;
                }
                let s = sub(from, t[0]);
                let u = dot(s, p) / det;
                let q = cross(s, e1);
                let v = dot(dir, q) / det;
                let w = 1.0 - u - v;
                if u < -1e-9 || v < -1e-9 || w < -1e-9 {
                    continue;
                }
                let d = dot(e2, q) / det;
                if d < range.0 || d > range.1 {
                    continue;
                }
                let exit = dot(self.normal[i as usize], dir) > 0.0;
                out.push(Hit { t: d, tri: i, exit, edge: u.min(v).min(w) < 1e-7 });
            }
        }
        out.sort_by(|a, b| a.t.total_cmp(&b.t).then(a.exit.cmp(&b.exit)).then(a.tri.cmp(&b.tri)));
        // a ray through a shared edge must count once
        let mut kept = 0;
        for i in 0..out.len() {
            let h = out[i];
            let twice =
                h.edge
                    && out[..kept].iter().rev().take_while(|o| h.t - o.t <= self.tol).any(|o| {
                        o.edge && o.exit == h.exit && self.shell[o.tri as usize] == self.shell[h.tri as usize]
                    });
            if !twice {
                out[kept] = h;
                kept += 1;
            }
        }
        out.truncate(kept);
    }

    /// Is `p` inside the union of the shells?
    pub fn inside(&self, p: P3, buf: &mut Vec<Hit>) -> bool {
        let dir = unit([0.577_41, 0.577_29, 0.577_35]);
        self.hits(p, dir, (0.0, f64::INFINITY), buf);
        buf.iter().map(|h| if h.exit { 1 } else { -1 }).sum::<i32>() != 0
    }

    /// From a point inside the solid: how far the material goes along `dir`, and the triangle
    /// where it ends. `None` for an open surface.
    pub fn way_out(&self, from: P3, dir: P3, buf: &mut Vec<Hit>) -> Option<(f64, u32)> {
        self.hits(from, dir, (0.0, f64::INFINITY), buf);
        let mut w: i32 = buf.iter().map(|h| if h.exit { 1 } else { -1 }).sum();
        if w <= 0 {
            return None;
        }
        let mut i = 0;
        while i < buf.len() {
            let t = buf[i].t;
            let mut last = None;
            while i < buf.len() && buf[i].t - t <= self.tol {
                w -= if buf[i].exit { 1 } else { -1 };
                if buf[i].exit {
                    last = Some(buf[i].tri);
                }
                i += 1;
            }
            if w <= 0 {
                return last.map(|tri| (t, tri));
            }
        }
        None
    }

    /// The solid stretches of the line through `from` along `dir`: (from, to, triangle that
    /// owns the stretch). Where shells overlap, the first part of the file owns it.
    pub fn runs(&self, from: P3, dir: P3, buf: &mut Vec<Hit>, out: &mut Vec<(f64, f64, u32)>) {
        out.clear();
        self.hits(from, dir, (0.0, f64::INFINITY), buf);
        // open entries (part, triangle, shell); their number is the winding number
        let mut active: Vec<(u32, u32, u32)> = Vec::new();
        let mut open = 0.0;
        let mut i = 0;
        while i < buf.len() {
            let t = buf[i].t;
            if let Some(&(_, owner, _)) = active.iter().min()
                && t > open
            {
                out.push((open, t, owner));
            }
            let mut j = i;
            while j < buf.len() && buf[j].t - t <= self.tol {
                j += 1;
            }
            // entries first, so shells that only touch stay joined
            for h in buf[i..j].iter().filter(|h| !h.exit) {
                let tri = h.tri as usize;
                active.push((self.node[tri], h.tri, self.shell[tri]));
            }
            for h in buf[i..j].iter().filter(|h| h.exit) {
                // a void inside a body is its own shell, so fall back to the same part
                let (node, shell) = (self.node[h.tri as usize], self.shell[h.tri as usize]);
                let found = active
                    .iter()
                    .rposition(|a| a.2 == shell)
                    .or_else(|| active.iter().rposition(|a| a.0 == node))
                    .or_else(|| active.len().checked_sub(1));
                if let Some(k) = found {
                    active.remove(k);
                }
            }
            i = j;
            open = t;
        }
    }

    /// Distance from `p` to the nearest triangle that `keep` accepts, if not above `max`.
    pub fn closest(&self, p: P3, max: f64, keep: impl Fn(usize) -> bool) -> Option<(f64, u32)> {
        if self.tree.is_empty() {
            return None;
        }
        let mut best = (max * max, u32::MAX);
        let mut stack = vec![0u32];
        while let Some(at) = stack.pop() {
            let b = &self.tree[at as usize];
            let d2: f64 = (0..3).map(|a| (b.min[a] - p[a]).max(p[a] - b.max[a]).max(0.0).powi(2)).sum();
            if d2 > best.0 {
                continue;
            }
            if b.count == 0 {
                stack.push(at + 1);
                stack.push(b.start);
                continue;
            }
            for &i in &self.order[b.start as usize..(b.start + b.count) as usize] {
                if !keep(i as usize) {
                    continue;
                }
                let q = closest_on(&self.tri[i as usize], p);
                let d = sub(p, q);
                let d2 = dot(d, d);
                if d2 < best.0 || (d2 == best.0 && i < best.1) {
                    best = (d2, i);
                }
            }
        }
        (best.1 != u32::MAX).then(|| (best.0.sqrt(), best.1))
    }

    /// The surface cut into small triangles of side `step` or less, at most about `cap` of them.
    pub fn samples(&self, step: f64, cap: usize) -> Vec<Sample> {
        let longest = |t: &[P3; 3]| len(sub(t[1], t[0])).max(len(sub(t[2], t[1]))).max(len(sub(t[0], t[2])));
        let area = |t: &[P3; 3]| len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.0;
        let mut step = step.max(self.size * 1e-4);
        // a coarser step when there would be too many; long thin triangles count by their area
        let cuts = |t: &[P3; 3], step: f64| {
            let by_edge = (longest(t) / step).ceil();
            let by_area = (area(t) * 8.0 / (step * step)).sqrt().ceil();
            (by_edge.min(by_area * 4.0).max(1.0) as usize).min(96)
        };
        for _ in 0..12 {
            let total: usize = self.tri.iter().map(|t| cuts(t, step).pow(2)).sum();
            if total <= cap.max(self.tri.len() * 2) {
                break;
            }
            step *= 1.6;
        }
        let mut out = Vec::new();
        for (i, t) in self.tri.iter().enumerate() {
            let k = cuts(t, step);
            let a = area(t) / (k * k) as f64;
            let (e1, e2) = (mul(sub(t[1], t[0]), 1.0 / k as f64), mul(sub(t[2], t[0]), 1.0 / k as f64));
            let at = |u: f64, v: f64| add(t[0], add(mul(e1, u), mul(e2, v)));
            for r in 0..k {
                for c in 0..k - r {
                    let n = self.normal[i];
                    out.push(Sample { p: at(c as f64 + 1.0 / 3.0, r as f64 + 1.0 / 3.0), n, area: a, tri: i as u32 });
                    if c + r + 1 < k {
                        out.push(Sample {
                            p: at(c as f64 + 2.0 / 3.0, r as f64 + 2.0 / 3.0),
                            n,
                            area: a,
                            tri: i as u32,
                        });
                    }
                }
            }
        }
        out
    }
}

fn root(up: &mut [u32], mut x: u32) -> u32 {
    while up[x as usize] != x {
        up[x as usize] = up[up[x as usize] as usize];
        x = up[x as usize];
    }
    x
}

fn split(tri: &[[P3; 3]], mid: &[P3], order: &mut [u32], first: u32, tree: &mut Vec<Leaf>) {
    let (mut min, mut max) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (mut lo, mut hi) = (min, max);
    for &i in order.iter() {
        for a in 0..3 {
            for p in &tri[i as usize] {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
            lo[a] = lo[a].min(mid[i as usize][a]);
            hi[a] = hi[a].max(mid[i as usize][a]);
        }
    }
    let at = tree.len();
    tree.push(Leaf { min, max, start: first, count: order.len() as u32 });
    if order.len() <= 4 {
        return;
    }
    let axis = (0..3).max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b]))).unwrap_or(0);
    let half = order.len() / 2;
    order
        .select_nth_unstable_by(half, |&a, &b| mid[a as usize][axis].total_cmp(&mid[b as usize][axis]).then(a.cmp(&b)));
    let (left, right) = order.split_at_mut(half);
    split(tri, mid, left, first, tree);
    let second = tree.len() as u32;
    split(tri, mid, right, first + half as u32, tree);
    tree[at].start = second;
    tree[at].count = 0;
}

/// Nearest point of a triangle (Ericson, Real-Time Collision Detection 5.1.5).
fn closest_on(t: &[P3; 3], p: P3) -> P3 {
    let [a, b, c] = *t;
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, mul(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, mul(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return add(b, mul(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let den = 1.0 / (va + vb + vc);
    add(a, add(mul(ab, vb * den), mul(ac, vc * den)))
}

impl Solid {
    /// Only the triangles of the listed parts.
    pub fn only(&self, keep: impl Fn(u32) -> bool) -> Solid {
        let pick: Vec<usize> = (0..self.tri.len()).filter(|&i| keep(self.node[i])).collect();
        Solid::from_parts(
            pick.iter().map(|&i| self.tri[i]).collect(),
            pick.iter().map(|&i| self.node[i]).collect(),
            pick.iter().map(|&i| self.mat[i]).collect(),
            pick.iter().map(|&i| self.shell[i]).collect(),
            self.pieces.clone(),
        )
    }

    /// Surface area of all triangles (hidden ones included).
    pub fn area(&self) -> f64 {
        self.tri.iter().map(|t| len(cross(sub(t[1], t[0]), sub(t[2], t[0]))) / 2.0).sum()
    }

    /// Solid stretches along the z axis through `ss x ss` points of every column of the grid
    /// `x` x `y`: calls `f(i, j, sub-area, from z, to z, owner triangle)` in a fixed order.
    pub fn columns(&self, x: &[f64], y: &[f64], ss: usize, mut f: impl FnMut(usize, usize, f64, f64, f64, u32)) {
        use rayon::prelude::*;
        let (nx, ny) = (x.len() - 1, y.len() - 1);
        let start = self.min()[2] - self.size * 0.01 - self.tol;
        // the odd shift keeps rays off faces that sit exactly on a subdivision
        let at = |line: &[f64], i: usize, s: usize| {
            line[i] + (line[i + 1] - line[i]) * ((s as f64 + 0.5 + 0.000_137) / ss as f64)
        };
        for block in 0..ny.div_ceil(16) {
            let rows: Vec<Vec<(usize, usize, f64, f64, f64, u32)>> = (block * 16..ny.min(block * 16 + 16))
                .into_par_iter()
                .map(|j| {
                    let (mut buf, mut runs, mut out) = (Vec::new(), Vec::new(), Vec::new());
                    for i in 0..nx {
                        let area = (x[i + 1] - x[i]) * (y[j + 1] - y[j]) / (ss * ss) as f64;
                        for sy in 0..ss {
                            for sx in 0..ss {
                                let from = [at(x, i, sx), at(y, j, sy), start];
                                self.runs(from, [0.0, 0.0, 1.0], &mut buf, &mut runs);
                                for &(a, b, tri) in &runs {
                                    out.push((i, j, area, start + a, start + b, tri));
                                }
                            }
                        }
                    }
                    out
                })
                .collect();
            for (i, j, area, a, b, tri) in rows.into_iter().flatten() {
                f(i, j, area, a, b, tri);
            }
        }
    }
}
