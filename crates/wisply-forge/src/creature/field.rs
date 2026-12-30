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

    /// The same piece with its cross-section turned so that "up" (the thin way of a flat one) points along `to`.
    pub fn turned(mut self, to: V3) -> Prim {
        match &mut self.shape {
            Shape::Cone { axis, up, side, .. } => {
                *up = (to - *axis * to.dot(*axis)).norm();
                *side = axis.cross(*up).norm();
            }
            Shape::Oval { x, y, z, .. } => {
                *y = (to - *z * to.dot(*z)).norm();
                *x = y.cross(*z).norm();
            }
        }
        self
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

type F4 = [f32; 4];

#[inline(always)]
fn each(f: impl Fn(usize) -> f32) -> F4 {
    [f(0), f(1), f(2), f(3)]
}

/// A piece ready for measuring: its axes already carry the squash or the radii, so a distance is
/// three dot products and a root. The bake of one skin asks for some hundred million of them.
struct Fast {
    at: V3,
    x: V3,
    y: V3,
    z: V3,
    /// cone: length, first radius, slope and squash; oval: one over the radii and the depth inside
    n: [f32; 4],
    k: f32,
    /// half of one over `k`
    ik: f32,
    oval: bool,
}

impl Fast {
    fn new(p: &Prim) -> Fast {
        let ik = if p.k > 0.0 { 0.5 / p.k } else { 0.0 };
        match p.shape {
            Shape::Cone { a, axis, len, ra, rb, up, side, su } => Fast {
                at: a,
                x: up / su,
                y: side * su,
                z: axis,
                n: [len, ra, (rb - ra) / len, su.min(1.0 / su)],
                k: p.k,
                ik,
                oval: false,
            },
            Shape::Oval { c, x, y, z, r } => Fast {
                at: c,
                x: x / r.x,
                y: y / r.y,
                z: z / r.z,
                n: [1.0 / r.x, 1.0 / r.y, 1.0 / r.z, -r.x.min(r.y).min(r.z)],
                k: p.k,
                ik,
                oval: true,
            },
        }
    }

    #[inline(always)]
    fn dist(&self, p: V3) -> f32 {
        let q = p - self.at;
        let (u, v, w) = (q.dot(self.x), q.dot(self.y), q.dot(self.z));
        let [a, b, c, d] = self.n;
        if self.oval {
            let k0 = (u * u + v * v + w * w).sqrt();
            let (u, v, w) = (u * a, v * b, w * c);
            let k1 = (u * u + v * v + w * w).sqrt();
            if k1 < 1e-9 { d } else { k0 * (k0 - 1.0) / k1 }
        } else {
            let t = w.clamp(0.0, a);
            let w = w - t;
            ((u * u + v * v + w * w).sqrt() - (b + c * t)) * d
        }
    }

    /// `dist` of four points at once.
    #[inline(always)]
    fn dist4(&self, px: &F4, py: &F4, pz: &F4) -> F4 {
        let (o, x, y, z) = (self.at, self.x, self.y, self.z);
        let (qx, qy, qz) = (each(|i| px[i] - o.x), each(|i| py[i] - o.y), each(|i| pz[i] - o.z));
        let u = each(|i| qx[i] * x.x + qy[i] * x.y + qz[i] * x.z);
        let v = each(|i| qx[i] * y.x + qy[i] * y.y + qz[i] * y.z);
        let w = each(|i| qx[i] * z.x + qy[i] * z.y + qz[i] * z.z);
        let [a, b, c, d] = self.n;
        if self.oval {
            let k0 = each(|i| (u[i] * u[i] + v[i] * v[i] + w[i] * w[i]).sqrt());
            let (u, v, w) = (each(|i| u[i] * a), each(|i| v[i] * b), each(|i| w[i] * c));
            let k1 = each(|i| (u[i] * u[i] + v[i] * v[i] + w[i] * w[i]).sqrt());
            each(|i| if k1[i] < 1e-9 { d } else { k0[i] * (k0[i] - 1.0) / k1[i] })
        } else {
            let t = each(|i| w[i].max(0.0).min(a));
            let w = each(|i| w[i] - t[i]);
            each(|i| ((u[i] * u[i] + v[i] * v[i] + w[i] * w[i]).sqrt() - (b + c * t[i])) * d)
        }
    }

    /// `smin(d, e, k)`, done with one comparison for the many pieces that are out of reach.
    #[inline(always)]
    fn blend(&self, d: f32, e: f32) -> f32 {
        if e >= d + self.k {
            d
        } else if d >= e + self.k {
            e
        } else {
            let h = 0.5 + (e - d) * self.ik;
            e + (d - e) * h - self.k * h * (1.0 - h)
        }
    }

    #[inline(always)]
    fn blend4(&self, d: F4, e: F4) -> F4 {
        let far = each(|i| e[i] - d[i] - self.k);
        if far[0].min(far[1]).min(far[2].min(far[3])) >= 0.0 {
            return d;
        }
        each(|i| {
            let h = (0.5 + (e[i] - d[i]) * self.ik).clamp(0.0, 1.0);
            let mix = e[i] + (d[i] - e[i]) * h - self.k * h * (1.0 - h);
            if self.k > 0.0 { mix } else { d[i].min(e[i]) }
        })
    }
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
    /// the pieces of `l`, prepared: adds, cuts, late details
    fast: [Vec<Fast>; 3],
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
        let fast = [&l.add, &l.cut, &l.late].map(|v| v.iter().map(Fast::new).collect::<Vec<_>>());
        // a row of cells along x at a time, four neighbours measured together
        let rows: Vec<(Vec<u16>, Vec<[u32; 3]>)> = (0..n[1] * n[2])
            .into_par_iter()
            .map_init(Vec::new, |near: &mut Vec<F4>, row| {
                let (y, z) = ((row % n[1]) as f32 + 0.5, (row / n[1]) as f32 + 0.5);
                let mut ids = Vec::new();
                let mut counts = Vec::with_capacity(n[0]);
                for x in (0..n[0]).step_by(4) {
                    let m: [V3; 4] = std::array::from_fn(|i| lo + v3((x + i) as f32 + 0.5, y, z) * cell);
                    let (px, py, pz) = (each(|i| m[i].x), each(|i| m[i].y), each(|i| m[i].z));
                    near.clear();
                    near.extend(fast.iter().flatten().map(|s| s.dist4(&px, &py, &pz)));
                    let (adds, rest) = near.split_at(fast[0].len());
                    let (cuts, lates) = rest.split_at(fast[1].len());
                    for i in 0..4.min(n[0] - x) {
                        let from = ids.len();
                        let best = adds.iter().map(|d| d[i]).fold(1e9f32, f32::min);
                        for (j, (s, d)) in fast[0].iter().zip(adds).enumerate() {
                            if d[i] - slack <= best + slack + s.k {
                                ids.push(j as u16);
                            }
                        }
                        let na = (ids.len() - from) as u32;
                        for (j, (s, d)) in fast[1].iter().zip(cuts).enumerate() {
                            if d[i] - slack < s.k + cell {
                                ids.push(j as u16);
                            }
                        }
                        let nc = (ids.len() - from) as u32 - na;
                        for (j, (s, d)) in fast[2].iter().zip(lates).enumerate() {
                            if d[i] - slack < s.k + cell + best.max(0.0) {
                                ids.push(j as u16);
                            }
                        }
                        counts.push([na, nc, (ids.len() - from) as u32 - na - nc]);
                    }
                }
                (ids, counts)
            })
            .collect();
        let mut at = Vec::with_capacity(n[0] * n[1] * n[2]);
        let mut ids = Vec::with_capacity(rows.iter().map(|r| r.0.len()).sum());
        for (v, counts) in rows {
            let mut s = ids.len() as u32;
            for [na, nc, nt] in counts {
                at.push([s, s + na, s + na + nc, s + na + nc + nt]);
                s += na + nc + nt;
            }
            ids.extend(v);
        }
        Body { l, fast, bounds, grid: Grid { lo, cell, n, at, ids } }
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
        let Some([a, b, c, d]) = self.cell_of(p) else { return rough_dist(&self.l, p) };
        let ids = |x: u32, y: u32| &self.grid.ids[x as usize..y as usize];
        let [add, cuts, late] = &self.fast;
        let mut o = 1e9f32;
        for &i in ids(a, b) {
            let s = &add[i as usize];
            o = s.blend(o, s.dist(p));
        }
        for &i in ids(b, c) {
            let s = &cuts[i as usize];
            o = -s.blend(-o, s.dist(p));
        }
        for &i in ids(c, d) {
            let s = &late[i as usize];
            o = s.blend(o, s.dist(p));
        }
        o
    }

    /// `dist` of four neighbouring points: together when one cell holds them all.
    fn dist4(&self, p: [V3; 4]) -> F4 {
        let cell = self.cell_of(p[0]);
        let Some([a, b, c, d]) = cell.filter(|_| p[1..].iter().all(|q| self.cell_of(*q) == cell)) else {
            return p.map(|q| self.dist(q));
        };
        let (x, y, z) = (p.map(|q| q.x), p.map(|q| q.y), p.map(|q| q.z));
        let ids = |x: u32, y: u32| &self.grid.ids[x as usize..y as usize];
        let [add, cuts, late] = &self.fast;
        let mut o = [1e9f32; 4];
        for (n, &i) in ids(a, b).iter().enumerate() {
            let s = &add[i as usize];
            let e = s.dist4(&x, &y, &z);
            o = if n == 0 { e } else { s.blend4(o, e) };
        }
        for &i in ids(b, c) {
            let s = &cuts[i as usize];
            o = s.blend4(o.map(|v| -v), s.dist4(&x, &y, &z)).map(|v| -v);
        }
        for &i in ids(c, d) {
            let s = &late[i as usize];
            o = s.blend4(o, s.dist4(&x, &y, &z));
        }
        o
    }

    pub fn grad(&self, p: V3, h: f32) -> V3 {
        self.sample(p, h).0
    }

    /// Gradient and value at `p` from four samples on a tetrahedron: six samples for the gradient
    /// and one for the value were the bulk of a texture bake.
    fn sample(&self, p: V3, h: f32) -> (V3, f32) {
        let corners = [v3(1.0, -1.0, -1.0), v3(-1.0, -1.0, 1.0), v3(-1.0, 1.0, -1.0), v3(1.0, 1.0, 1.0)];
        let (mut g, mut d) = (V3::ZERO, 0.0);
        for (k, f) in corners.into_iter().zip(self.dist4(corners.map(|k| p + k * h))) {
            g += k * f;
            d += f;
        }
        (g / (4.0 * h), d / 4.0)
    }

    /// The point of the surface next to `p` (a few Newton steps).
    pub fn project(&self, p: V3, h: f32, steps: usize) -> (V3, V3) {
        let mut q = p;
        let mut g = v3(0.0, 1.0, 0.0);
        for _ in 0..steps {
            let (gr, d) = self.sample(q, h);
            let gg = gr.dot(gr);
            if gg < 1e-8 {
                break;
            }
            g = gr;
            q = q - gr * (d / gg);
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
            let e = self.fast[0][i as usize].dist(p);
            if e < best.0 {
                best = (e, Some(s));
            }
        }
        let near = 0.35 * self.grid.cell;
        for &i in &ids[b as usize..c as usize] {
            let s = &self.l.cut[i as usize];
            let e = self.fast[1][i as usize].dist(p);
            if e < near.min(s.k + near * 0.3) && -e >= best.0 - near {
                best = (-e, Some(s));
            }
        }
        for &i in &ids[c as usize..d as usize] {
            let s = &self.l.late[i as usize];
            let e = self.fast[2][i as usize].dist(p);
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
