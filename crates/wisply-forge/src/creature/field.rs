//! The creature body as one signed distance field: elliptic cones and ovals that are smooth-blended,
//! then carved (mouth, eye sockets, nostrils), then given late details (lids, tongue). A coarse
//! cell grid keeps for every cell only the pieces that can matter there.

use crate::math::{Aabb, V3, v3};
use rayon::prelude::*;

/// What the painter makes of a piece of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Torso,
    Neck,
    Tail,
    Head,
    Snout,
    Jaw,
    Leg,
    Shank,
    Foot,
    Pad,
    Hoof,
    Ear,
    Lid,
    Lip,
    Mouth,
    Gum,
    Tongue,
    Socket,
    Nose,
    Beak,
    Udder,
    Frill,
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// From `a` (radius `ra`) to `b` (radius `rb`), cross-section `su` high and `1/su` wide.
    Cone { a: V3, axis: V3, len: f32, ra: f32, rb: f32, up: V3, side: V3, su: f32 },
    /// Ellipsoid with its own axes.
    Oval { c: V3, x: V3, y: V3, z: V3, r: V3 },
}

#[derive(Clone, Copy, Debug)]
pub struct Prim {
    pub shape: Shape,
    /// blend radius towards what was there before
    pub k: f32,
    /// skin bone this volume moves with
    pub bone: usize,
    pub tag: Tag,
}

impl Prim {
    /// Elliptic cone; `aspect` = height / width, `r` is the mean radius.
    pub fn cone(a: V3, b: V3, ra: f32, rb: f32, aspect: f32, k: f32, bone: usize, tag: Tag) -> Prim {
        let d = b - a;
        let len = d.len().max(1e-6);
        let axis = if d.len() > 1e-6 { d / len } else { v3(0.0, 0.0, 1.0) };
        // "up" of the cross-section: world up made perpendicular to the axis
        let mut up = v3(0.0, 1.0, 0.0) - axis * axis.y;
        if up.len() < 0.2 {
            up = v3(0.0, 0.0, 1.0) - axis * axis.z;
        }
        let up = up.norm();
        let side = axis.cross(up).norm();
        let su = aspect.max(0.05).sqrt();
        Prim { shape: Shape::Cone { a, axis, len, ra, rb, up, side, su }, k, bone, tag }
    }

    /// Ellipsoid with radii `r` = (side, up, along); `fwd` is its long "along" axis.
    pub fn oval(c: V3, fwd: V3, r: V3, k: f32, bone: usize, tag: Tag) -> Prim {
        let z = fwd.norm();
        let mut x = v3(0.0, 1.0, 0.0).cross(z);
        if x.len() < 0.05 {
            x = v3(1.0, 0.0, 0.0);
        }
        let x = x.norm();
        let y = z.cross(x).norm();
        Prim { shape: Shape::Oval { c, x, y, z, r: v3(r.x.max(1e-4), r.y.max(1e-4), r.z.max(1e-4)) }, k, bone, tag }
    }

    pub fn dist(&self, p: V3) -> f32 {
        match self.shape {
            Shape::Cone { a, axis, len, ra, rb, up, side, su } => {
                let t = (p - a).dot(axis).clamp(0.0, len);
                let q = p - (a + axis * t);
                let r = ra + (rb - ra) * (t / len);
                let (qu, qs, qa) = (q.dot(up) / su, q.dot(side) * su, q.dot(axis));
                ((qu * qu + qs * qs + qa * qa).sqrt() - r) * su.min(1.0 / su)
            }
            Shape::Oval { c, x, y, z, r } => {
                let q = p - c;
                let l = v3(q.dot(x), q.dot(y), q.dot(z));
                let a = v3(l.x / r.x, l.y / r.y, l.z / r.z);
                let k0 = a.len();
                let k1 = v3(a.x / r.x, a.y / r.y, a.z / r.z).len();
                if k1 < 1e-9 { -r.x.min(r.y).min(r.z) } else { k0 * (k0 - 1.0) / k1 }
            }
        }
    }

    /// Direction the piece runs in (skin grain and folds follow it).
    pub fn axis(&self) -> V3 {
        match self.shape {
            Shape::Cone { axis, .. } => axis,
            Shape::Oval { z, .. } => z,
        }
    }

    /// Box around the piece without its blend radius.
    pub fn bounds(&self) -> Aabb {
        match self.shape {
            Shape::Cone { a, axis, len, ra, rb, su, .. } => {
                let b = a + axis * len;
                let reach = ra.max(rb) * su.max(1.0 / su);
                Aabb { min: a.min(b) - V3::splat(reach), max: a.max(b) + V3::splat(reach) }
            }
            Shape::Oval { c, x, y, z, r } => {
                let e = |f: fn(V3) -> f32| ((f(x) * r.x).powi(2) + (f(y) * r.y).powi(2) + (f(z) * r.z).powi(2)).sqrt();
                let e = v3(e(|v| v.x), e(|v| v.y), e(|v| v.z));
                Aabb { min: c - e, max: c + e }
            }
        }
    }
}

pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// The three layers of the body, in the order they act.
#[derive(Clone, Default)]
pub struct Layers {
    pub add: Vec<Prim>,
    pub cut: Vec<Prim>,
    pub late: Vec<Prim>,
}

struct Grid {
    lo: V3,
    cell: f32,
    n: [usize; 3],
    /// per cell: start of its adds, cuts and late pieces in `ids`
    at: Vec<[u32; 4]>,
    ids: Vec<u16>,
}

pub struct Body {
    pub l: Layers,
    pub bounds: Aabb,
    grid: Grid,
}

fn eval(
    l: &Layers,
    a: impl Iterator<Item = usize>,
    c: impl Iterator<Item = usize>,
    t: impl Iterator<Item = usize>,
    p: V3,
) -> f32 {
    let mut d = 1e9f32;
    for i in a {
        let s = &l.add[i];
        let e = s.dist(p);
        d = if d >= 1e9 { e } else { smin(d, e, s.k) };
    }
    for i in c {
        let s = &l.cut[i];
        d = smax(d, -s.dist(p), s.k);
    }
    for i in t {
        let s = &l.late[i];
        d = smin(d, s.dist(p), s.k);
    }
    d
}

impl Body {
    pub fn new(l: Layers) -> Body {
        let mut bounds = Aabb::EMPTY;
        for s in l.add.iter().chain(&l.late) {
            bounds = bounds.union(&s.bounds().grow(s.k));
        }
        if bounds.is_empty() {
            bounds = Aabb { min: V3::ZERO, max: V3::splat(1.0) };
        }
        let size = bounds.size();
        let cell = size.max_elem().max(1e-3) / 72.0;
        let lo = bounds.min - V3::splat(2.0 * cell);
        let n = [0, 1, 2].map(|k| ((size[k] + 4.0 * cell) / cell).ceil() as usize + 1);
        // distances are not exactly metric for squashed shapes: keep a margin
        let slack = 1.5 * 0.866 * cell;
        let per: Vec<(Vec<u16>, [u32; 3])> = (0..n[0] * n[1] * n[2])
            .into_par_iter()
            .map(|c| {
                let i = [c % n[0], (c / n[0]) % n[1], c / (n[0] * n[1])];
                let m = lo + v3(i[0] as f32 + 0.5, i[1] as f32 + 0.5, i[2] as f32 + 0.5) * cell;
                let best = l.add.iter().map(|s| s.dist(m)).fold(1e9f32, f32::min);
                let mut ids = Vec::new();
                for (j, s) in l.add.iter().enumerate() {
                    if s.dist(m) - slack <= best + slack + s.k {
                        ids.push(j as u16);
                    }
                }
                let na = ids.len() as u32;
                for (j, s) in l.cut.iter().enumerate() {
                    if s.dist(m) - slack < s.k + cell {
                        ids.push(j as u16);
                    }
                }
                let nc = ids.len() as u32 - na;
                for (j, s) in l.late.iter().enumerate() {
                    if s.dist(m) - slack < s.k + cell + best.max(0.0) {
                        ids.push(j as u16);
                    }
                }
                let nt = ids.len() as u32 - na - nc;
                (ids, [na, nc, nt])
            })
            .collect();
        let mut at = Vec::with_capacity(per.len());
        let mut ids = Vec::new();
        for (v, [na, nc, nt]) in per {
            let s = ids.len() as u32;
            at.push([s, s + na, s + na + nc, s + na + nc + nt]);
            ids.extend(v);
        }
        Body { l, bounds, grid: Grid { lo, cell, n, at, ids } }
    }

    fn cell_of(&self, p: V3) -> Option<[u32; 4]> {
        let g = &self.grid;
        let q = (p - g.lo) / g.cell;
        if !(q.x >= 0.0 && q.y >= 0.0 && q.z >= 0.0) {
            return None;
        }
        let (i, j, k) = (q.x as usize, q.y as usize, q.z as usize);
        (i < g.n[0] && j < g.n[1] && k < g.n[2]).then(|| g.at[(k * g.n[1] + j) * g.n[0] + i])
    }

    pub fn dist(&self, p: V3) -> f32 {
        match self.cell_of(p) {
            Some([a, b, c, d]) => {
                let r = |x: u32, y: u32| self.grid.ids[x as usize..y as usize].iter().map(|&i| i as usize);
                eval(&self.l, r(a, b), r(b, c), r(c, d), p)
            }
            None => eval(&self.l, 0..self.l.add.len(), 0..self.l.cut.len(), 0..self.l.late.len(), p),
        }
    }

    pub fn grad(&self, p: V3, h: f32) -> V3 {
        let f = |q: V3| self.dist(q);
        let (x, y, z) = (v3(h, 0.0, 0.0), v3(0.0, h, 0.0), v3(0.0, 0.0, h));
        v3(f(p + x) - f(p - x), f(p + y) - f(p - y), f(p + z) - f(p - z)) / (2.0 * h)
    }

    /// The point of the surface next to `p` (a few Newton steps).
    pub fn project(&self, p: V3, h: f32, steps: usize) -> (V3, V3) {
        let mut q = p;
        let mut g = v3(0.0, 1.0, 0.0);
        for _ in 0..steps {
            let gr = self.grad(q, h);
            let gg = gr.dot(gr);
            if gg < 1e-8 {
                break;
            }
            g = gr;
            q = q - gr * (self.dist(q) / gg);
        }
        (q, g.norm())
    }

    /// The piece the surface at `p` belongs to: a late detail or a carved wall wins over the body.
    pub fn owner(&self, p: V3) -> &Prim {
        let (a, b, c, d) = match self.cell_of(p) {
            Some([a, b, c, d]) => (a, b, c, d),
            None => (0, 0, 0, 0),
        };
        let ids = &self.grid.ids;
        let mut best: (f32, Option<&Prim>) = (f32::MAX, None);
        for &i in &ids[a as usize..b as usize] {
            let s = &self.l.add[i as usize];
            let e = s.dist(p);
            if e < best.0 {
                best = (e, Some(s));
            }
        }
        let near = 0.35 * self.grid.cell;
        for &i in &ids[b as usize..c as usize] {
            let s = &self.l.cut[i as usize];
            let e = s.dist(p);
            if e < near.min(s.k + near * 0.3) && -e >= best.0 - near {
                best = (-e, Some(s));
            }
        }
        for &i in &ids[c as usize..d as usize] {
            let s = &self.l.late[i as usize];
            let e = s.dist(p);
            if e <= best.0 + near * 0.3 {
                best = (e, Some(s));
            }
        }
        best.1.unwrap_or(&self.l.add[0])
    }
}

/// First crossing from inside to outside along `dir`.
pub fn march(f: impl Fn(V3) -> f32, from: V3, dir: V3, max: f32) -> Option<V3> {
    let dir = dir.norm();
    let step = (max / 160.0).max(1e-5);
    let mut inside = false;
    let mut last = 0.0;
    let mut t = 0.0;
    while t <= max {
        let d = f(from + dir * t);
        if d < 0.0 {
            inside = true;
        } else if inside {
            // bisect the last step
            let (mut lo, mut hi) = (last, t);
            for _ in 0..8 {
                let m = 0.5 * (lo + hi);
                if f(from + dir * m) < 0.0 { lo = m } else { hi = m }
            }
            return Some(from + dir * hi);
        }
        last = t;
        t += step;
    }
    None
}

/// Distance of the layers without a cell grid (used while the body is still being put together).
pub fn rough_dist(l: &Layers, p: V3) -> f32 {
    eval(l, 0..l.add.len(), 0..l.cut.len(), 0..l.late.len(), p)
}
