//! SDF path: exact distance functions per primitive, smooth CSG operators,
//! Dual Contouring (QEF) meshing on a sparse grid and quadric edge-collapse decimation.

use crate::math::{Aabb, V3, Xf, v3};
use crate::mesh::Raw;
use crate::scene::{Detail, Op, Part, Prim, Shape2};
use rayon::prelude::*;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// 2D region: polygons with + / - and their winding.
#[derive(Clone, Debug)]
pub(crate) struct Region {
    polys: Vec<(Op, Outline, [f32; 4])>,
}

/// A closed polygon; with [`Near`] a question about it looks at a few edges, not at all of them.
#[derive(Clone, Debug)]
struct Outline {
    pts: Vec<[f32; 2]>,
    near: Option<std::sync::Arc<Near>>,
}

/// Cells over an outline: which edges can be the nearest one from a cell, and per row of cells
/// which edges a ray to the side can cross. Gives exactly the numbers of [`poly_dist`].
#[derive(Debug)]
struct Near {
    lo: [f32; 2],
    per: [f32; 2],
    cells: Vec<Vec<[[f32; 2]; 2]>>,
    rows: Vec<Vec<[[f32; 2]; 2]>>,
}

impl Near {
    const N: usize = 32;

    fn new(v: &[[f32; 2]], b: [f32; 4]) -> Near {
        let n = Near::N;
        let grow = (b[2] - b[0]).max(b[3] - b[1]) * 0.12;
        let lo = [b[0] - grow, b[1] - grow];
        let step = [(b[2] - b[0] + 2.0 * grow) / n as f32, (b[3] - b[1] + 2.0 * grow) / n as f32];
        let edges: Vec<[[f32; 2]; 2]> = (0..v.len()).map(|i| [v[(i + v.len() - 1) % v.len()], v[i]]).collect();
        // rounding must never lose an edge: everything is taken a little larger than it is
        let slack = (step[0] + step[1]) * 0.01;
        let rows = (0..n).map(|y| {
            let (y0, y1) = (lo[1] + y as f32 * step[1] - slack, lo[1] + (y + 1) as f32 * step[1] + slack);
            edges.iter().copied().filter(|[a, b]| a[1].min(b[1]) <= y1 && a[1].max(b[1]) >= y0).collect()
        });
        let half = step[0].hypot(step[1]) * 0.5 + slack;
        let mut far = vec![0.0f32; edges.len()];
        let cells = (0..n * n).map(|i| {
            let c = [lo[0] + ((i % n) as f32 + 0.5) * step[0], lo[1] + ((i / n) as f32 + 0.5) * step[1]];
            let mut best = f32::MAX;
            for (f, e) in far.iter_mut().zip(&edges) {
                *f = edge_dist2(e[0], e[1], c).sqrt();
                best = best.min(*f);
            }
            edges.iter().zip(&far).filter(|(_, f)| **f <= best + 2.0 * half).map(|(e, _)| *e).collect()
        });
        Near { lo, per: [1.0 / step[0], 1.0 / step[1]], cells: cells.collect(), rows: rows.collect() }
    }

    fn dist(&self, p: [f32; 2]) -> Option<f32> {
        let at = [(p[0] - self.lo[0]) * self.per[0], (p[1] - self.lo[1]) * self.per[1]];
        let n = Near::N as f32;
        if !(at[0] >= 0.0 && at[0] < n && at[1] >= 0.0 && at[1] < n) {
            return None;
        }
        let (x, y) = (at[0] as usize, at[1] as usize);
        let d = self.cells[y * Near::N + x].iter().fold(f32::MAX, |d, e| d.min(edge_dist2(e[0], e[1], p))).sqrt();
        let inside = self.rows[y].iter().filter(|e| crosses(e[0], e[1], p)).count() % 2 == 1;
        Some(if inside { -d } else { d })
    }
}

impl Outline {
    fn dist(&self, p: [f32; 2]) -> f32 {
        self.near.as_ref().and_then(|n| n.dist(p)).unwrap_or_else(|| poly_dist(&self.pts, p))
    }
}

impl Region {
    pub(crate) fn new(s: &Shape2, seg: usize) -> Region {
        let polys = s
            .items
            .iter()
            .map(|it| {
                let p = it.polygon(seg);
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for q in &p {
                    b = [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])];
                }
                (it.op, Outline { pts: p, near: None }, b)
            })
            .collect();
        Region { polys }
    }
    /// Prepare for many questions.
    pub(crate) fn index(&mut self) {
        for (_, o, b) in &mut self.polys {
            if o.pts.len() >= 24 && b[2] > b[0] && b[3] > b[1] {
                o.near = Some(Near::new(&o.pts, *b).into());
            }
        }
    }
    pub(crate) fn dist(&self, p: [f32; 2]) -> f32 {
        let mut d = f32::MAX;
        for (op, poly, b) in &self.polys {
            // distance to the bounding box is a lower bound: skip polygons that cannot change d
            let bx = (b[0] - p[0]).max(p[0] - b[2]).max(0.0);
            let by = (b[1] - p[1]).max(p[1] - b[3]).max(0.0);
            let bd = (bx * bx + by * by).sqrt();
            match op {
                Op::Add if d != f32::MAX && bd >= d => continue,
                Op::Sub if bd > 0.0 && -bd <= d => continue,
                _ => {}
            }
            let e = poly.dist(p);
            d = match op {
                Op::Add => {
                    if d == f32::MAX {
                        e
                    } else {
                        d.min(e)
                    }
                }
                Op::Sub => d.max(-e),
                Op::Int => d.max(e),
            };
        }
        d
    }
}

/// Squared distance from `p` to the edge from `a` to `b`.
#[inline(always)]
fn edge_dist2(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> f32 {
    let e = [b[0] - a[0], b[1] - a[1]];
    let w = [p[0] - a[0], p[1] - a[1]];
    let ee = e[0] * e[0] + e[1] * e[1];
    let t = if ee > 0.0 { ((w[0] * e[0] + w[1] * e[1]) / ee).clamp(0.0, 1.0) } else { 0.0 };
    let q = [w[0] - e[0] * t, w[1] - e[1] * t];
    q[0] * q[0] + q[1] * q[1]
}

/// Does the ray from `p` along +x cross the edge?
#[inline(always)]
fn crosses(a: [f32; 2], b: [f32; 2], p: [f32; 2]) -> bool {
    (b[1] > p[1]) != (a[1] > p[1]) && p[0] < (a[0] - b[0]) * (p[1] - b[1]) / (a[1] - b[1]) + b[0]
}

/// Signed distance to a simple polygon (negative inside).
fn poly_dist(v: &[[f32; 2]], p: [f32; 2]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let mut a = v[v.len() - 1];
    for &b in v {
        d = d.min(edge_dist2(a, b, p));
        inside ^= crosses(a, b, p);
        a = b;
    }
    let d = d.sqrt();
    if inside { -d } else { d }
}

#[derive(Clone, Debug)]
enum Shp {
    Box(V3, f32),
    Sphere(f32),
    Cyl(f32, f32, f32),
    Cone(f32, f32, f32, f32),
    Capsule(f32, f32),
    Torus(f32, f32),
    Wedge(V3, f32),
    Ext(Region, f32, f32),
    Lathe(Region, f32),
    Tube(f32, f32, f32, f32),
    /// sweep or read mesh: a round tube along a polyline (the SDF stand-in)
    Chain(Vec<V3>, f32),
}

/// One placed primitive.
#[derive(Clone, Debug)]
pub struct Leaf {
    shp: Shp,
    inv: Xf,
    s: f32,
    pub op: Op,
    pub body: usize,
    pub bounds: Aabb,
}

fn len2(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn sd_box(p: V3, h: V3, r: f32) -> f32 {
    let q = p.abs() - (h - V3::splat(r));
    q.max(V3::ZERO).len() + q.max_elem().min(0.0) - r
}

/// Rounded rectangle in 2D (half sizes hx, hy), radius r.
fn sd_rect2(x: f32, y: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = x.abs() - hx + r;
    let qy = y.abs() - hy + r;
    len2(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

impl Shp {
    fn dist(&self, p: V3) -> f32 {
        match self {
            Shp::Box(h, r) => sd_box(p, *h, *r),
            Shp::Sphere(r) => p.len() - r,
            Shp::Cyl(r, hh, rr) => sd_rect2(len2(p.x, p.z), p.y, *r, *hh, *rr).max(-len2(p.x, p.z) - 1.0),
            Shp::Cone(r1, r2, hh, rr) => {
                // capped cone, exact-ish via 2D distance to the trapezoid (r, y)
                let q = [len2(p.x, p.z), p.y];
                let poly = [[0.0, -hh], [*r1, -hh], [*r2, *hh], [0.0, *hh]];
                poly_dist(&poly, [q[0], q[1]]) - rr * 0.0
            }
            Shp::Capsule(r, c) => {
                let y = p.y.clamp(-c, *c);
                (p - v3(0.0, y, 0.0)).len() - r
            }
            Shp::Torus(big, r) => len2(len2(p.x, p.y) - big, p.z) - r,
            Shp::Wedge(h, r) => {
                let b = sd_box(p, *h, *r);
                // slope plane through (y=+h, z=-h) and (y=-h, z=+h)
                let n = v3(0.0, h.z, h.y).norm();
                let pl = (p - v3(0.0, -h.y, h.z)).dot(n);
                b.max(pl - 0.0)
            }
            Shp::Ext(reg, hh, r) => {
                let d2 = reg.dist([p.x, p.y]);
                let w = [d2 + r, p.z.abs() - hh + r];
                w[0].max(w[1]).min(0.0) + len2(w[0].max(0.0), w[1].max(0.0)) - r
            }
            Shp::Lathe(reg, r) => reg.dist([len2(p.x, p.z), p.y]) - r,
            Shp::Chain(path, r) => crate::sweep::polyline_dist(p, path) - r,
            Shp::Tube(ro, t, hh, rr) => {
                let q = len2(p.x, p.z) - (ro - t / 2.0);
                sd_rect2(q, p.y, t / 2.0, *hh, *rr)
            }
        }
    }
}

impl Leaf {
    /// A pipe as thick as its outline really is; the fields take the corner of its box.
    pub fn slim(&mut self, shape: &crate::scene::Shape2) {
        if let Shp::Chain(_, r) = &mut self.shp {
            let far = |i: &crate::scene::Shape2Item| i.polygon(48).iter().map(|p| p[0].hypot(p[1])).fold(0.0, f32::max);
            *r = r.min(shape.items.iter().filter(|i| i.op == Op::Add).map(far).fold(0.0, f32::max));
        }
    }
    pub fn dist(&self, p: V3) -> f32 {
        self.shp.dist(self.inv.apply(p)) * self.s
    }
}

pub fn leaf(prim: &Prim, round: f32, xf: &Xf, op: Op, body: usize) -> Leaf {
    let lb = prim.local_bounds();
    let r = round.max(0.0);
    let shp = match prim {
        Prim::Box { w, h, d } => {
            let hv = v3(w / 2.0, h / 2.0, d / 2.0);
            Shp::Box(hv, r.min(hv.min_elem()))
        }
        Prim::Plane { w, d } => Shp::Box(v3(w / 2.0, 0.001, d / 2.0), 0.0),
        Prim::Sphere { r } => Shp::Sphere(*r),
        Prim::Cyl { r: cr, h } => Shp::Cyl(*cr, h / 2.0, r.min(*cr).min(h / 2.0)),
        Prim::Cone { r1, r2, h } => Shp::Cone(*r1, *r2, h / 2.0, r),
        Prim::Capsule { r: cr, h } => Shp::Capsule(*cr, (h / 2.0 - cr).max(0.0)),
        Prim::Torus { big, r } => Shp::Torus(*big, *r),
        Prim::Wedge { w, h, d } => Shp::Wedge(v3(w / 2.0, h / 2.0, d / 2.0), 0.0),
        Prim::Ext { shape, h } => Shp::Ext(Region::new(shape, 48), h / 2.0, r.min(h / 2.0)),
        Prim::Lathe { shape } => Shp::Lathe(Region::new(shape, 32), 0.0),
        Prim::Tube { r: ro, t, h } => Shp::Tube(*ro, *t, h / 2.0, r.min(t / 2.0).min(h / 2.0)),
        Prim::Sweep { shape, path, .. } => Shp::Chain(path.clone(), crate::scene::sweep_radius(shape)),
        Prim::Mesh(m) => {
            // a read mesh in a cut/blended part counts as its box, shrunk to a rounded block
            let b = m.0.bounds();
            let hv = b.size() * 0.5;
            Shp::Chain(vec![b.center()], hv.min_elem())
        }
    };
    let (smin, _) = xf.scale_range();
    Leaf { shp, inv: xf.inverse(), s: smin.max(1e-6), op, body, bounds: lb.transform(xf) }
}

/// Polynomial smooth minimum.
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

/// A whole part as one SDF.
pub struct Field {
    pub leaves: Vec<Leaf>,
    pub k: f32,
    pub bounds: Aabb,
}

impl Field {
    pub fn from_part(part: &Part) -> Field {
        let mut leaves = Vec::new();
        for (bi, b) in part.bodies.iter().enumerate() {
            let r = if b.bevel > 0.0 { b.bevel } else { b.round };
            for c in &b.copies {
                leaves.push(leaf(&b.prim, r, c, b.op, bi));
            }
        }
        // the first leaf must add
        if let Some(i) = leaves.iter().position(|l| l.op == Op::Add) {
            let l = leaves.remove(i);
            leaves.insert(0, l);
        }
        let mut bounds = Aabb::EMPTY;
        for l in &leaves {
            if l.op != Op::Sub {
                bounds = bounds.union(&l.bounds);
            }
        }
        Field { leaves, k: part.blend, bounds: bounds.grow(part.blend * 0.5) }
    }

    /// Prepare outlines with many edges for many questions; the answers stay the same.
    fn index(&mut self) {
        for l in &mut self.leaves {
            if let Shp::Ext(reg, ..) | Shp::Lathe(reg, _) = &mut l.shp {
                reg.index();
            }
        }
    }

    pub fn dist(&self, p: V3) -> f32 {
        let mut d = f32::MAX;
        for (i, l) in self.leaves.iter().enumerate() {
            // cheap reject for far leaves
            let e = if l.op == Op::Add && i > 0 {
                let bd = l.bounds.dist(p);
                if bd > d + self.k {
                    continue;
                }
                l.dist(p)
            } else if l.op == Op::Sub {
                let bd = l.bounds.dist(p);
                // smax(d, -e, k) == d once -e <= d - k, and e >= bd
                if bd > self.k - d + 1e-4 {
                    continue;
                }
                l.dist(p)
            } else {
                l.dist(p)
            };
            d = if i == 0 {
                e
            } else {
                match l.op {
                    Op::Add => smin(d, e, self.k),
                    Op::Sub => smax(d, -e, self.k),
                    Op::Int => smax(d, e, self.k),
                }
            };
        }
        d
    }

    pub fn grad(&self, p: V3, h: f32) -> V3 {
        let dx = self.dist(p + v3(h, 0.0, 0.0)) - self.dist(p - v3(h, 0.0, 0.0));
        let dy = self.dist(p + v3(0.0, h, 0.0)) - self.dist(p - v3(0.0, h, 0.0));
        let dz = self.dist(p + v3(0.0, 0.0, h)) - self.dist(p - v3(0.0, 0.0, h));
        let g = v3(dx, dy, dz);
        if g.len() < 1e-12 { v3(0.0, 1.0, 0.0) } else { g.norm() }
    }

    /// Which add-body is closest to p (for per-triangle materials).
    pub fn nearest_body(&self, p: V3) -> usize {
        let mut best = (f32::MAX, 0);
        for l in &self.leaves {
            if l.op != Op::Add {
                continue;
            }
            let d = l.dist(p);
            if d < best.0 {
                best = (d, l.body);
            }
        }
        best.1
    }
}

/// Cell size per world axis for a part. `feat` is the thinnest feature seen along each axis.
/// At least ~3 cells across it, never coarser than `longest / base`, never finer than `longest / cap`.
fn cell_size(size: V3, feat: V3, detail: Detail) -> V3 {
    let (base, cap) = match detail {
        Detail::Low => (32.0, 64.0),
        Detail::Mid => (48.0, 112.0),
        Detail::High => (80.0, 176.0),
    };
    let longest = size.max_elem().max(1e-4);
    let one = |f: f32| (f.max(1e-4) / 3.0).min(longest / base).max(longest / cap);
    v3(one(feat.x), one(feat.y), one(feat.z))
}

/// Thinnest feature of a part along each world axis. A box, sphere, cylinder or cone whose copy is
/// axis aligned only constrains the axes it is thin along (a flat disc needs fine cells in its
/// thickness only); anything else constrains all three axes with its smallest feature.
fn part_features(part: &Part) -> V3 {
    part.bodies.iter().fold(V3::splat(f32::MAX), |f, b| f.min(body_features(b)))
}

/// Thinnest extent of one body along each world axis (over all its copies).
fn body_features(b: &crate::scene::Body) -> V3 {
    let mut feat = V3::splat(f32::MAX);
    let local = match b.prim {
        Prim::Box { w, h, d } => Some([w, h, d]),
        Prim::Sphere { r } => Some([2.0 * r; 3]),
        Prim::Cyl { r, h } => Some([2.0 * r, h, 2.0 * r]),
        Prim::Cone { r1, r2, h } => Some([2.0 * r1.max(r2), h, 2.0 * r1.max(r2)]),
        _ => None,
    };
    for c in &b.copies {
        let (s, _) = c.scale_range();
        let iso = b.prim.min_feature() * s;
        let mut f = V3::splat(iso);
        if let Some(l) = local {
            // every world axis gets the smallest local extent that leans into it
            // (a permutation keeps the exact widths, a turn about Y keeps the thin Y)
            let mut w = [f32::MAX; 3];
            for j in 0..3 {
                let col = [c.m[0][j], c.m[1][j], c.m[2][j]];
                let len = (col[0] * col[0] + col[1] * col[1] + col[2] * col[2]).sqrt();
                for r in 0..3 {
                    if col[r].abs() > len * 0.02 {
                        w[r] = w[r].min(l[j] * len);
                    }
                }
            }
            f = v3(w[0], w[1], w[2]).max(V3::splat(iso));
        }
        feat = feat.min(f);
    }
    feat
}

/// Warnings for add-bodies thinner than ~1.5 cells of the grid the part gets (the grid is capped,
/// so a thin wall in a big blended part can tear or vanish).
pub fn thin_warnings(part: &Part) -> Vec<crate::diag::Diag> {
    let field = Field::from_part(part);
    let h = cell_size(field.bounds.size(), part_features(part), part.detail);
    let mut out = Vec::new();
    for b in part.bodies.iter().filter(|b| b.op == Op::Add) {
        let f = body_features(b);
        let r = [f.x / h.x, f.y / h.y, f.z / h.z];
        let ax = (0..3).min_by(|&x, &y| r[x].total_cmp(&r[y])).unwrap_or(0);
        if r[ax] < 1.5 {
            let mm = |x: f32| (x * 1000.0 * 10.0).round() / 10.0;
            out.push(crate::diag::Diag::warn(
                &b.file,
                b.line,
                format!(
                    "{} mm thin, under the {} mm smooth grid of part '{}': may tear - thicken it, own part or no ~blend",
                    mm([f.x, f.y, f.z][ax]),
                    mm([h.x, h.y, h.z][ax]),
                    part.name
                ),
            ));
        }
    }
    out
}

/// Mesh a part on the SDF path. Returns a closed shell.
pub fn mesh_part(part: &Part) -> (Raw, Field) {
    mesh_part_in(part, 0.0)
}

/// Like `mesh_part`; `unit` is the longest side of the whole model. A small part in a big model
/// may then be decimated to the model's tolerance instead of its own (fewer triangles, same look).
pub fn mesh_part_in(part: &Part, unit: f32) -> (Raw, Field) {
    let mut field = Field::from_part(part);
    field.index();
    let size = field.bounds.size();
    let feat = part_features(part);
    let h = cell_size(size, feat, part.detail);
    let mut raw = mesh_field_in(&field, h, size.max_elem(), unit);
    // A wall thinner than the capped grid can fall between the samples and vanish (a 6 mm blade
    // with a cut in it). Only then mesh again with cells from the thin axis, capped by that
    // axis's own length, and keep it when it covers more of the part.
    let reach = |r: &Raw| {
        used_bounds(r).map_or(0.0, |(lo, hi)| {
            let e = hi - lo;
            let k = |a: f32, s: f32| if s > 1e-6 { (a / s).min(1.0) } else { 1.0 };
            k(e.x, size.x).min(k(e.y, size.y)).min(k(e.z, size.z))
        })
    };
    let got = reach(&raw);
    if got < 0.6 {
        let cap = match part.detail {
            Detail::Low => 64.0,
            Detail::Mid => 112.0,
            Detail::High => 176.0,
        };
        let fine = |f: f32, h: f32, s: f32| (f.max(1e-4) / 3.0).min(h).max(s / cap).max(1e-4);
        let hf = v3(fine(feat.x, h.x, size.x), fine(feat.y, h.y, size.y), fine(feat.z, h.z, size.z));
        if hf.x < h.x * 0.67 || hf.y < h.y * 0.67 || hf.z < h.z * 0.67 {
            let again = mesh_field_in(&field, hf, size.max_elem(), unit);
            if reach(&again) > got + 0.1 {
                raw = again;
            }
        }
    }
    (raw, field)
}

/// Bounds of the vertices the triangles use (None for an empty shell).
pub fn used_bounds(r: &Raw) -> Option<(V3, V3)> {
    let mut it = r.tri.iter().flatten().map(|&i| r.pos[i as usize]);
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// Dual Contouring of `field` with cell size `h` per axis, then decimation.
pub fn mesh_field(field: &Field, h: V3, part_size: f32) -> Raw {
    mesh_field_in(field, h, part_size, 0.0)
}

/// Decimation tolerance: a share of the part, or of the model when that is coarser
/// (never more than 1.5 % of the part, so a small part keeps its shape).
pub fn decimate_eps(part_size: f32, unit: f32) -> f32 {
    (part_size * DECIM_PART).max((unit * DECIM_MODEL).min(part_size * 0.015)).max(1e-5)
}
pub const DECIM_PART: f32 = 0.004;
pub const DECIM_MODEL: f32 = 0.002;

pub fn mesh_field_in(field: &Field, h: V3, part_size: f32, unit: f32) -> Raw {
    let t = std::time::Instant::now();
    let mut raw = dual_contour(field, h);
    let t1 = t.elapsed();
    let tr = raw.tri_count();
    let eps = decimate_eps(part_size, unit);
    decimate(&mut raw, eps);
    if std::env::var_os("FORGE_PROF").is_some() {
        eprintln!("dc h={:.4} {:.4} {:.4} {tr} tris", h.x, h.y, h.z);
        eprintln!("dc {tr} tris {t1:?} -> {} tris {:?}", raw.tri_count(), t.elapsed());
    }
    raw
}

const BLOCK: usize = 4;

pub fn dual_contour(field: &Field, hv: V3) -> Raw {
    let prof = std::env::var_os("FORGE_PROF").is_some();
    let t0 = std::time::Instant::now();
    let lap = |what: &str| {
        if prof {
            eprintln!("  {what} {:?}", t0.elapsed());
        }
    };
    let b = field.bounds;
    let size = b.size();
    // smallest and largest cell edge
    let h = hv.min_elem();
    let hmax = hv.max_elem();
    // pad by 2 cells so the surface never touches the border
    let org = b.min - hv * 2.0;
    let dims = [
        ((size.x / hv.x).ceil() as usize + 4).max(2),
        ((size.y / hv.y).ceil() as usize + 4).max(2),
        ((size.z / hv.z).ceil() as usize + 4).max(2),
    ];
    // corners
    let cx = dims[0] + 1;
    let cy = dims[1] + 1;
    let cz = dims[2] + 1;
    let idx = |i: usize, j: usize, k: usize| (k * cy + j) * cx + i;
    let mut val = vec![f32::NAN; cx * cy * cz];
    let corner = |i: usize, j: usize, k: usize| org + v3(i as f32 * hv.x, j as f32 * hv.y, k as f32 * hv.z);
    // sparse: decide per block whether the surface can pass through it
    let nb = [dims[0].div_ceil(BLOCK), dims[1].div_ceil(BLOCK), dims[2].div_ceil(BLOCK)];
    let mut active_blocks = Vec::new();
    let half_diag = (hv * BLOCK as f32).len() * 0.5;
    let mut block_sign = vec![1.0f32; nb[0] * nb[1] * nb[2]];
    for bk in 0..nb[2] {
        for bj in 0..nb[1] {
            for bi in 0..nb[0] {
                let c = corner(bi * BLOCK, bj * BLOCK, bk * BLOCK) + hv * (BLOCK as f32 * 0.5);
                let d = field.dist(c);
                let bid = (bk * nb[1] + bj) * nb[0] + bi;
                block_sign[bid] = if d < 0.0 { -1.0 } else { 1.0 };
                if d.abs() <= half_diag * 1.05 + hmax {
                    active_blocks.push((bi, bj, bk));
                }
            }
        }
    }
    lap("scan");
    // evaluate corners of active blocks (multi-threaded over blocks)
    let threads = crate::load::threads().min(16);
    let chunk = active_blocks.len().div_ceil(threads * 4).max(1);
    let results: Vec<Vec<(usize, f32)>> = active_blocks
        .par_chunks(chunk)
        .map(|blocks| {
            let mut out = Vec::new();
            for &(bi, bj, bk) in blocks {
                // each block owns its low corners; the shared high face belongs to the next block.
                // If that block is inactive no grid edge near it crosses the surface, so its sign is enough.
                let end = |b: usize, a: usize| if b + 1 == nb[a] { dims[a] + 1 } else { (b + 1) * BLOCK };
                for k in bk * BLOCK..end(bk, 2) {
                    for j in bj * BLOCK..end(bj, 1) {
                        for i in bi * BLOCK..end(bi, 0) {
                            out.push((idx(i, j, k), field.dist(corner(i, j, k))));
                        }
                    }
                }
            }
            out
        })
        .collect();
    lap("eval");
    for r in results {
        for (i, v) in r {
            val[i] = v;
        }
    }
    if prof {
        eprintln!("  blocks {}/{} dims {:?}", active_blocks.len(), nb[0] * nb[1] * nb[2], dims);
    }
    lap("corners");
    // fill unevaluated corners with their block sign (far from the surface)
    let get = |val: &Vec<f32>, i: usize, j: usize, k: usize| -> f32 {
        let v = val[idx(i, j, k)];
        if v.is_nan() {
            let bi = (i / BLOCK).min(nb[0] - 1);
            let bj = (j / BLOCK).min(nb[1] - 1);
            let bk = (k / BLOCK).min(nb[2] - 1);
            block_sign[(bk * nb[1] + bj) * nb[0] + bi] * 1e3
        } else {
            v
        }
    };
    // cells with a sign change get a vertex
    // dense maps, stored as index + 1 so the zeroed allocation means "none"
    let mut cell_vert: Vec<u32> = vec![0; dims[0] * dims[1] * dims[2]];
    let mut pos: Vec<V3> = Vec::new();
    let cell_id = |i: usize, j: usize, k: usize| (k * dims[1] + j) * dims[0] + i;
    const EDGES: [(usize, usize); 12] =
        [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    let cells: Vec<(usize, usize, usize)> = active_blocks
        .par_iter()
        .with_min_len(16)
        .flat_map_iter(|&(bi, bj, bk)| {
            let val = &val;
            let mut cells = Vec::new();
            for k in bk * BLOCK..((bk + 1) * BLOCK).min(dims[2]) {
                for j in bj * BLOCK..((bj + 1) * BLOCK).min(dims[1]) {
                    for i in bi * BLOCK..((bi + 1) * BLOCK).min(dims[0]) {
                        let mut neg = 0;
                        for c in 0..8 {
                            if get(val, i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1)) < 0.0 {
                                neg += 1;
                            }
                        }
                        if neg > 0 && neg < 8 {
                            cells.push((i, j, k));
                        }
                    }
                }
            }
            cells
        })
        .collect();
    lap("cells");
    // crossing edges: every cell owns the 3 edges leaving its min corner. A crossing edge always
    // lies in a cell with a sign change, so walking `cells` finds each one exactly once.
    let corner_of = |c: usize, i: usize, j: usize, k: usize| (i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1));
    let val = &val;
    let found: Vec<(usize, V3, V3)> = cells
        .par_iter()
        .with_min_len(64)
        .flat_map_iter(|&(i, j, k)| {
            let mut out = Vec::new();
            let v0 = get(val, i, j, k);
            for axis in 0..3 {
                let (i2, j2, k2) = match axis {
                    0 => (i + 1, j, k),
                    1 => (i, j + 1, k),
                    _ => (i, j, k + 1),
                };
                let v1 = get(val, i2, j2, k2);
                if (v0 < 0.0) == (v1 < 0.0) {
                    continue;
                }
                let (pa, pb) = (corner(i, j, k), corner(i2, j2, k2));
                let (mut da, mut db) = (v0, v1);
                let (mut ta, mut tb) = (0.0f32, 1.0f32);
                let mut t = (da / (da - db)).clamp(0.0, 1.0);
                // regula falsi (Illinois) refinement on the true field
                for _ in 0..4 {
                    let d = field.dist(pa.lerp(pb, t));
                    if d.abs() < h * 1e-4 {
                        break;
                    }
                    if (d < 0.0) == (da < 0.0) {
                        ta = t;
                        da = d;
                        db *= 0.5;
                    } else {
                        tb = t;
                        db = d;
                        da *= 0.5;
                    }
                    t = (ta + (tb - ta) * (da / (da - db))).clamp(ta, tb);
                }
                let p = pa.lerp(pb, t);
                out.push((idx(i, j, k) * 3 + axis, p, field.grad(p, h * 0.1)));
            }
            out
        })
        .collect();
    let mut edge_ix: Vec<u32> = vec![0; cx * cy * cz * 3];
    let mut hits: Vec<(V3, V3)> = Vec::with_capacity(found.len());
    for (id, p, n) in found {
        hits.push((p, n));
        edge_ix[id] = hits.len() as u32;
    }
    lap("edges+hits");
    // solve QEFs
    let edge_ix = &edge_ix;
    let hits = &hits;
    let verts: Vec<V3> = cells
        .par_iter()
        .with_min_len(256)
        .map(|&(i, j, k)| {
            let mut q = Qef::default();
            for (a, b2) in EDGES {
                let (ai, aj, ak) = corner_of(a, i, j, k);
                let (bi2, bj2, _) = corner_of(b2, i, j, k);
                let axis = if bi2 != ai {
                    0
                } else if bj2 != aj {
                    1
                } else {
                    2
                };
                let e = edge_ix[idx(ai, aj, ak) * 3 + axis];
                if e > 0 {
                    let (p, n) = hits[e as usize - 1];
                    q.add(p, n);
                }
            }
            q.solve(corner(i, j, k), corner(i + 1, j + 1, k + 1), h)
        })
        .collect();
    for (ci, v) in cells.iter().zip(verts) {
        pos.push(v);
        cell_vert[cell_id(ci.0, ci.1, ci.2)] = pos.len() as u32;
    }
    lap("qef");
    // quads for every grid edge with a sign change
    let mut tri = Vec::new();
    let quad = |tri: &mut Vec<[u32; 3]>, pos: &[V3], q: [u32; 4]| {
        let p = q.map(|i| pos[i as usize]);
        // split along the diagonal that keeps the two triangles closest to planar
        let n1 = (p[1] - p[0]).cross(p[2] - p[0]).norm();
        let n2 = (p[2] - p[0]).cross(p[3] - p[0]).norm();
        let m1 = (p[1] - p[0]).cross(p[3] - p[0]).norm();
        let m2 = (p[2] - p[1]).cross(p[3] - p[1]).norm();
        if n1.dot(n2) >= m1.dot(m2) {
            tri.push([q[0], q[1], q[2]]);
            tri.push([q[0], q[2], q[3]]);
        } else {
            tri.push([q[0], q[1], q[3]]);
            tri.push([q[1], q[2], q[3]]);
        }
    };
    for &(i, j, k) in &cells {
        // each cell owns the 3 edges starting at its min corner along +x, +y, +z
        let v0 = get(val, i, j, k);
        for axis in 0..3 {
            let (a, b2, d) = match axis {
                0 => (i + 1, j, k),
                1 => (i, j + 1, k),
                _ => (i, j, k + 1),
            };
            let v1 = get(val, a, b2, d);
            if (v0 < 0.0) == (v1 < 0.0) {
                continue;
            }
            // the 4 cells around this edge
            let around: [(isize, isize, isize); 4] = match axis {
                0 => [(0, 0, 0), (0, -1, 0), (0, -1, -1), (0, 0, -1)],
                1 => [(0, 0, 0), (0, 0, -1), (-1, 0, -1), (-1, 0, 0)],
                _ => [(0, 0, 0), (-1, 0, 0), (-1, -1, 0), (0, -1, 0)],
            };
            let mut q = [0u32; 4];
            let mut ok = true;
            for (n, (di, dj, dk)) in around.iter().enumerate() {
                let (ii, jj, kk) = (i as isize + di, j as isize + dj, k as isize + dk);
                if ii < 0 || jj < 0 || kk < 0 {
                    ok = false;
                    break;
                }
                match cell_vert[cell_id(ii as usize, jj as usize, kk as usize)] {
                    0 => {
                        ok = false;
                        break;
                    }
                    v => q[n] = v - 1,
                }
            }
            if !ok {
                continue;
            }
            if v0 < 0.0 {
                q.reverse();
            }
            quad(&mut tri, &pos, q);
        }
    }
    lap("quads");
    // QEF vertices of neighbouring cells can land on the same sharp edge: weld them
    let mut raw = Raw { pos, tri };
    raw.weld();
    raw.orient_outward();
    lap("weld+orient");
    raw
}

/// Quadratic error function accumulator.
#[derive(Default, Clone, Copy)]
struct Qef {
    ata: [f32; 6],
    atb: [f32; 3],
    mass: V3,
    n: f32,
}

impl Qef {
    fn add(&mut self, p: V3, n: V3) {
        let d = n.dot(p);
        self.ata[0] += n.x * n.x;
        self.ata[1] += n.x * n.y;
        self.ata[2] += n.x * n.z;
        self.ata[3] += n.y * n.y;
        self.ata[4] += n.y * n.z;
        self.ata[5] += n.z * n.z;
        self.atb[0] += n.x * d;
        self.atb[1] += n.y * d;
        self.atb[2] += n.z * d;
        self.mass += p;
        self.n += 1.0;
    }
    fn solve(&self, lo: V3, hi: V3, h: f32) -> V3 {
        if self.n == 0.0 {
            return (lo + hi) * 0.5;
        }
        let c = self.mass / self.n;
        let a = [
            [self.ata[0], self.ata[1], self.ata[2]],
            [self.ata[1], self.ata[3], self.ata[4]],
            [self.ata[2], self.ata[4], self.ata[5]],
        ];
        // rhs relative to the mass point
        let ac = [
            a[0][0] * c.x + a[0][1] * c.y + a[0][2] * c.z,
            a[1][0] * c.x + a[1][1] * c.y + a[1][2] * c.z,
            a[2][0] * c.x + a[2][1] * c.y + a[2][2] * c.z,
        ];
        let r = [self.atb[0] - ac[0], self.atb[1] - ac[1], self.atb[2] - ac[2]];
        let x = pinv_solve(a, r, 0.1);
        let mut p = c + v3(x[0], x[1], x[2]);
        // keep the vertex in (a slightly grown) cell
        let m = h * 0.25;
        let inside = p.x >= lo.x - m
            && p.y >= lo.y - m
            && p.z >= lo.z - m
            && p.x <= hi.x + m
            && p.y <= hi.y + m
            && p.z <= hi.z + m;
        if !inside {
            p = p.max(lo).min(hi);
        }
        p
    }
}

/// Solve A x = b for symmetric A with a truncated pseudo-inverse (Jacobi eigen-decomposition).
fn pinv_solve(mut a: [[f32; 3]; 3], b: [f32; 3], tol: f32) -> [f32; 3] {
    let mut v = [[1.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..12 {
        let mut off = 0.0;
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            off += a[p][q].abs();
            if a[p][q].abs() < 1e-12 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // rotate rows/cols p,q
            for k in 0..3 {
                let akp = a[k][p];
                let akq = a[k][q];
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let apk = a[p][k];
                let aqk = a[q][k];
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in v.iter_mut() {
                let vp = row[p];
                let vq = row[q];
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
        if off < 1e-10 {
            break;
        }
    }
    let ev = [a[0][0], a[1][1], a[2][2]];
    let emax = ev.iter().fold(0.0f32, |m, e| m.max(e.abs()));
    let mut x = [0.0f32; 3];
    for i in 0..3 {
        if ev[i].abs() < tol * emax || emax == 0.0 {
            continue;
        }
        // component of b along eigenvector i
        let vb = v[0][i] * b[0] + v[1][i] * b[1] + v[2][i] * b[2];
        let s = vb / ev[i];
        for (k, xk) in x.iter_mut().enumerate() {
            *xk += v[k][i] * s;
        }
    }
    x
}

// ---------------------------------------------------------------- decimation

#[derive(Clone, Copy, Default)]
struct Quad([f64; 10]);

impl Quad {
    fn plane(n: V3, d: f32) -> Quad {
        let (a, b, c, d) = (n.x as f64, n.y as f64, n.z as f64, d as f64);
        Quad([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d])
    }
    fn add(&mut self, o: &Quad) {
        for i in 0..10 {
            self.0[i] += o.0[i];
        }
    }
    fn err(&self, p: V3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9]
    }
    fn optimum(&self) -> Option<V3> {
        let q = &self.0;
        let m = [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]];
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let scale = (q[0] + q[4] + q[7]).max(1e-30);
        if det.abs() < 1e-6 * scale * scale * scale {
            return None;
        }
        let b = [-q[3], -q[6], -q[8]];
        let solve = |col: usize| {
            let mut mm = m;
            for r in 0..3 {
                mm[r][col] = b[r];
            }
            (mm[0][0] * (mm[1][1] * mm[2][2] - mm[1][2] * mm[2][1])
                - mm[0][1] * (mm[1][0] * mm[2][2] - mm[1][2] * mm[2][0])
                + mm[0][2] * (mm[1][0] * mm[2][1] - mm[1][1] * mm[2][0]))
                / det
        };
        Some(v3(solve(0) as f32, solve(1) as f32, solve(2) as f32))
    }
}

/// Heap entry, 20 bytes: the cost as ordered f32 bits, the edge and the vertex stamps at push time.
#[derive(PartialEq, Eq)]
struct Cand {
    key: u32,
    a: u32,
    b: u32,
    sa: u32,
    sb: u32,
}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Cand {
    fn cmp(&self, o: &Self) -> Ordering {
        o.key.cmp(&self.key)
    }
}

/// Quadric edge-collapse decimation of a closed mesh. Stops when the next collapse
/// would move the surface by more than `eps`. Keeps the mesh closed (link condition).
/// Big meshes are first cut into slabs that are decimated in parallel (vertices on slab borders stay),
/// then one pass over the whole mesh removes the borders.
pub fn decimate(raw: &mut Raw, eps: f32) {
    // the same cut on every PC: the slabs shape the result
    let k = if std::env::var_os("FORGE_NOSLAB").is_some() {
        0
    } else {
        (raw.tri.len() / std::env::var("FORGE_SLAB").ok().and_then(|v| v.parse().ok()).unwrap_or(2500)).min(12)
    };
    let t0 = std::time::Instant::now();
    if k >= 2 {
        let b = Aabb::from_points(&raw.pos);
        let sz = b.size();
        let ax = if sz.x >= sz.y && sz.x >= sz.z {
            0
        } else if sz.y >= sz.z {
            1
        } else {
            2
        };
        let key = |t: &[u32; 3]| raw.pos[t[0] as usize][ax] + raw.pos[t[1] as usize][ax] + raw.pos[t[2] as usize][ax];
        let mut order: Vec<u32> = (0..raw.tri.len() as u32).collect();
        order.sort_unstable_by(|&x, &y| key(&raw.tri[x as usize]).total_cmp(&key(&raw.tri[y as usize])));
        let per = order.len().div_ceil(k);
        let mut owner = vec![u32::MAX; raw.pos.len()];
        let mut shared = vec![false; raw.pos.len()];
        for (ci, ch) in order.chunks(per).enumerate() {
            for &t in ch {
                for &v in &raw.tri[t as usize] {
                    let o = &mut owner[v as usize];
                    if *o == u32::MAX {
                        *o = ci as u32;
                    } else if *o != ci as u32 {
                        shared[v as usize] = true;
                    }
                }
            }
        }
        let src = &*raw;
        let shared = &shared;
        let parts: Vec<(Raw, Vec<u32>)> = order
            .par_chunks(per)
            .map(|ch| {
                let mut local = vec![u32::MAX; src.pos.len()];
                let mut sub = Raw::default();
                let mut orig = Vec::new();
                let mut lock = Vec::new();
                for &t in ch {
                    let tt = src.tri[t as usize].map(|v| {
                        if local[v as usize] == u32::MAX {
                            local[v as usize] = sub.pos.len() as u32;
                            sub.pos.push(src.pos[v as usize]);
                            orig.push(v);
                            lock.push(shared[v as usize]);
                        }
                        local[v as usize]
                    });
                    sub.tri.push(tt);
                }
                let kept = decimate_core(&mut sub, eps, &lock);
                let o = kept.iter().map(|&i| orig[i as usize]).collect();
                (sub, o)
            })
            .collect();
        let mut merged = Raw::default();
        let mut gmap = vec![u32::MAX; raw.pos.len()];
        for (sub, o) in parts {
            let lm: Vec<u32> = (0..sub.pos.len())
                .map(|i| {
                    let g = o[i] as usize;
                    if shared[g] {
                        if gmap[g] == u32::MAX {
                            gmap[g] = merged.pos.len() as u32;
                            merged.pos.push(sub.pos[i]);
                        }
                        gmap[g]
                    } else {
                        merged.pos.push(sub.pos[i]);
                        merged.pos.len() as u32 - 1
                    }
                })
                .collect();
            merged.tri.extend(sub.tri.iter().map(|t| t.map(|v| lm[v as usize])));
        }
        *raw = merged;
        if std::env::var_os("FORGE_PROF").is_some() {
            eprintln!("  slabs k={k} -> {} tris {:?}", raw.tri.len(), t0.elapsed());
        }
    }
    let lock = vec![false; raw.pos.len()];
    decimate_core(raw, eps, &lock);
}

/// [`decimate`] of one piece with `locked` vertices kept in place; returns, for every output
/// vertex, its index in the input.
pub fn decimate_locked(raw: &mut Raw, eps: f32, locked: &[bool]) -> Vec<u32> {
    decimate_core(raw, eps, locked)
}

/// Like [`decimate_locked`], but until only `target` triangles are left, in one go. Returns, for every
/// output vertex, its index in the input.
pub fn decimate_to(raw: &mut Raw, target: usize, locked: &[bool]) -> Vec<u32> {
    collapse(raw, 0.05, locked, target, 5e-4)
}

/// Returns, for every output vertex, its index in the input.
fn decimate_core(raw: &mut Raw, eps: f32, locked: &[bool]) -> Vec<u32> {
    collapse(raw, eps, locked, 0, 0.02)
}

/// Collapses edges, the cheapest first, while the surface moves by less than `eps` and more than `stop`
/// triangles are left. `short`: how much the length of an edge counts besides its error.
fn collapse(raw: &mut Raw, eps: f32, locked: &[bool], stop: usize, short: f64) -> Vec<u32> {
    let nv = raw.pos.len();
    if raw.tri.len() < 8 {
        return (0..nv as u32).collect();
    }
    let mut pos = raw.pos.clone();
    let mut tris = raw.tri.clone();
    let mut alive = vec![true; tris.len()];
    // faces around every vertex in one flat array, `cap` slots per vertex (no small allocations,
    // so parallel slabs do not fight over the allocator)
    let mut vn = vec![0u32; nv];
    for t in &tris {
        for &v in t {
            vn[v as usize] += 1;
        }
    }
    let cap = vn.iter().copied().max().unwrap_or(0) as usize + 12;
    vn.fill(0);
    let mut vd = vec![0u32; nv * cap];
    for (i, t) in tris.iter().enumerate() {
        for &v in t {
            let v = v as usize;
            vd[v * cap + vn[v] as usize] = i as u32;
            vn[v] += 1;
        }
    }
    macro_rules! vt {
        ($v:expr) => {{
            let v = $v as usize;
            &vd[v * cap..v * cap + vn[v] as usize]
        }};
    }
    let mut q = vec![Quad::default(); nv];
    for t in &tris {
        let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
        let n = (b - a).cross(c - a);
        let ar = n.len();
        if ar < 1e-20 {
            continue;
        }
        let n = n / ar;
        let pq = Quad::plane(n, -n.dot(a));
        for &v in t {
            q[v as usize].add(&pq);
        }
    }
    let mut stamp = vec![0u32; nv];
    let limit = (eps as f64) * (eps as f64);
    let mut heap = BinaryHeap::new();
    let eval = |q: &[Quad], pos: &[V3], a: u32, b: u32| -> (f64, V3) {
        let mut s = q[a as usize];
        s.add(&q[b as usize]);
        let pa = pos[a as usize];
        let pb = pos[b as usize];
        let mut best = (s.err(pa), pa);
        for p in [pb, (pa + pb) * 0.5] {
            let e = s.err(p);
            if e < best.0 {
                best = (e, p);
            }
        }
        if let Some(o) = s.optimum() {
            // only accept the optimum near the edge
            let l = (pb - pa).len();
            if (o - (pa + pb) * 0.5).len() < l * 1.5 {
                let e = s.err(o);
                if e < best.0 {
                    best = (e, o);
                }
            }
        }
        (best.0.max(0.0), best.1)
    };
    let order = |e: f64, pos: &[V3], a: u32, b: u32| -> u32 {
        let l = (pos[a as usize] - pos[b as usize]).dot(pos[a as usize] - pos[b as usize]) as f64;
        // non-negative f32 bits sort like the numbers
        ((e + l * short) as f32).max(0.0).to_bits()
    };
    for t in &tris {
        for e in 0..3 {
            let (v, w) = (t[e], t[(e + 1) % 3]);
            if v < w && !locked[v as usize] && !locked[w as usize] {
                let (cost, p) = eval(&q, &pos, v, w);
                if cost <= limit {
                    heap.push(Cand { key: order(cost, &pos, v, w), a: v, b: w, sa: 0, sb: 0 });
                    let _ = p;
                }
            }
        }
    }
    let mut seen = vec![0u32; nv];
    let mut tick = 0u32;
    let mut left = tris.len();
    while let Some(c) = heap.pop() {
        if left <= stop {
            break;
        }
        let (a, b) = (c.a, c.b);
        if stamp[a as usize] != c.sa || stamp[b as usize] != c.sb {
            continue;
        }
        // faces sharing a-b
        let mut shared = [0u32; 2];
        let mut ns = 0;
        for &t in vt!(a) {
            if alive[t as usize] && tris[t as usize].contains(&b) {
                if ns < 2 {
                    shared[ns] = t;
                }
                ns += 1;
            }
        }
        if ns != 2 {
            continue;
        }
        // link condition: common neighbours == the two opposite vertices
        tick += 2;
        for &t in vt!(a) {
            if alive[t as usize] {
                for &x in &tris[t as usize] {
                    seen[x as usize] = tick - 1;
                }
            }
        }
        let mut common = 0;
        for &t in vt!(b) {
            if alive[t as usize] {
                for &x in &tris[t as usize] {
                    if x != a && x != b && seen[x as usize] == tick - 1 {
                        seen[x as usize] = tick;
                        common += 1;
                    }
                }
            }
        }
        if common != 2 {
            continue;
        }
        // the merged fan must fit the slots of a
        if vn[a as usize] as usize + vn[b as usize] as usize > cap + 2 {
            continue;
        }
        // no flips, no slivers
        let np = eval(&q, &pos, a, b).1;
        let mut ok = true;
        for (v, other) in [(a, b), (b, a)] {
            for &t in vt!(v) {
                if !alive[t as usize] || tris[t as usize].contains(&other) {
                    continue;
                }
                let tt = tris[t as usize];
                let p = tt.map(|x| pos[x as usize]);
                let n0 = (p[1] - p[0]).cross(p[2] - p[0]);
                let p2 = tt.map(|x| if x == v { np } else { pos[x as usize] });
                let n1 = (p2[1] - p2[0]).cross(p2[2] - p2[0]);
                let l1 = n1.len();
                if l1 < 1e-20 || n0.norm().dot(n1 / l1) < 0.3 {
                    ok = false;
                    break;
                }
                let e2 = (p2[1] - p2[0]).dot(p2[1] - p2[0])
                    + (p2[2] - p2[1]).dot(p2[2] - p2[1])
                    + (p2[0] - p2[2]).dot(p2[0] - p2[2]);
                let quality = 6.928 * (l1 * 0.5) / e2.max(1e-30);
                if quality < 0.03 {
                    ok = false;
                    break;
                }
            }
            if !ok {
                break;
            }
        }
        if !ok {
            continue;
        }
        // collapse b into a
        for &t in &shared {
            alive[t as usize] = false;
        }
        left -= 2;
        let (au, bu) = (a as usize, b as usize);
        let mut n = 0;
        for i in 0..vn[au] as usize {
            let t = vd[au * cap + i];
            if alive[t as usize] {
                vd[au * cap + n] = t;
                n += 1;
            }
        }
        for i in 0..vn[bu] as usize {
            let t = vd[bu * cap + i];
            if !alive[t as usize] {
                continue;
            }
            for x in tris[t as usize].iter_mut() {
                if *x == b {
                    *x = a;
                }
            }
            vd[au * cap + n] = t;
            n += 1;
        }
        vn[au] = n as u32;
        vn[bu] = 0;
        pos[a as usize] = np;
        let qb = q[b as usize];
        q[a as usize].add(&qb);
        stamp[a as usize] += 1;
        stamp[b as usize] += 1;
        // refresh neighbour stamps so their old candidates with a are re-evaluated
        tick += 1;
        seen[a as usize] = tick;
        for &t in vt!(a) {
            for w in tris[t as usize] {
                if seen[w as usize] == tick || locked[w as usize] {
                    continue;
                }
                seen[w as usize] = tick;
                let (cost, p) = eval(&q, &pos, a, w);
                if cost <= limit {
                    heap.push(Cand {
                        key: order(cost, &pos, a, w),
                        a,
                        b: w,
                        sa: stamp[a as usize],
                        sb: stamp[w as usize],
                    });
                    let _ = p;
                }
            }
        }
    }
    // compact
    let mut remap = vec![u32::MAX; nv];
    let mut kept = Vec::new();
    let mut out = Raw::default();
    for (i, t) in tris.iter().enumerate() {
        if !alive[i] {
            continue;
        }
        let mut nt = [0u32; 3];
        for (k, &v) in t.iter().enumerate() {
            if remap[v as usize] == u32::MAX {
                remap[v as usize] = out.pos.len() as u32;
                out.pos.push(pos[v as usize]);
                kept.push(v);
            }
            nt[k] = remap[v as usize];
        }
        out.tri.push(nt);
    }
    *raw = out;
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::*;
    use std::sync::Arc;

    fn part(bodies: Vec<(Op, Prim, Xf, f32)>, blend: f32) -> Part {
        let f: Arc<str> = "t".into();
        Part {
            name: "p".into(),
            parent: None,
            pivot: None,
            mat: MatSpec::default(),
            blend,
            detail: Detail::Mid,
            of: None,
            bodies: bodies
                .into_iter()
                .map(|(op, prim, x, round)| Body {
                    op,
                    prim,
                    copies: vec![x],
                    round,
                    bevel: 0.0,
                    seg: None,
                    taper: 1.0,
                    subd: 0,
                    mat: None,
                    gear: None,
                    line: 1,
                    file: f.clone(),
                })
                .collect(),
            line: 1,
            file: f,
        }
    }

    #[test]
    fn the_index_of_an_outline_gives_the_same_distances() {
        // a gear-like star, off its origin
        let v: Vec<[f32; 2]> = (0..180)
            .map(|i| {
                let (a, r) = (i as f32 / 180.0 * std::f32::consts::TAU, if i % 6 < 3 { 0.018 } else { 0.0157 });
                [0.04 + r * a.cos(), r * a.sin()]
            })
            .collect();
        let near = Near::new(&v, [0.022, -0.018, 0.058, 0.018]);
        let mut hit = 0;
        for i in 0..40_000 {
            let p = [0.016 + (i % 200) as f32 * 0.00024, -0.024 + (i / 200) as f32 * 0.00024];
            if let Some(d) = near.dist(p) {
                hit += 1;
                assert_eq!(d.to_bits(), poly_dist(&v, p).to_bits(), "{p:?}");
            }
        }
        assert!(hit > 25_000, "{hit}");
        let few: usize = near.cells.iter().map(Vec::len).sum::<usize>() / near.cells.len();
        assert!(few < 40, "{few} edges per cell");
    }

    #[test]
    fn box_minus_box_is_closed_and_sharp() {
        let p = part(
            vec![
                (Op::Add, Prim::Box { w: 1.0, h: 1.0, d: 1.0 }, Xf::IDENTITY, 0.0),
                (Op::Sub, Prim::Box { w: 0.5, h: 0.5, d: 2.0 }, Xf::IDENTITY, 0.0),
            ],
            0.0,
        );
        let (raw, _) = mesh_part(&p);
        // no slivers along the sharp inner edges, every face axis-aligned
        for tr in &raw.tri {
            let (a, b, c) = (raw.pos[tr[0] as usize], raw.pos[tr[1] as usize], raw.pos[tr[2] as usize]);
            let n = (b - a).cross(c - a);
            assert!(n.len() > 1e-4, "sliver");
            let n = n.norm();
            assert!(n.x.abs().max(n.y.abs()).max(n.z.abs()) > 0.999, "slanted face {n:?}");
        }
        assert!(raw.is_closed(), "not watertight");
        let v = raw.volume();
        assert!((v - 0.75).abs() < 0.01, "volume {v}");
        // flat faces collapse: a box with a square hole needs few triangles
        assert!(raw.tri_count() < 400, "tris {}", raw.tri_count());
        let b = raw.bounds();
        assert!((b.max.x - 0.5).abs() < 0.003 && (b.min.y + 0.5).abs() < 0.003, "{b:?}");
    }

    #[test]
    fn smooth_blend_spheres() {
        let p = part(
            vec![
                (Op::Add, Prim::Sphere { r: 0.3 }, Xf::translate(v3(-0.2, 0.0, 0.0)), 0.0),
                (Op::Add, Prim::Sphere { r: 0.3 }, Xf::translate(v3(0.2, 0.0, 0.0)), 0.0),
            ],
            0.1,
        );
        let (raw, _) = mesh_part(&p);
        assert!(raw.is_closed());
        assert!(raw.volume() > 0.15);
        let i = part(
            vec![
                (Op::Add, Prim::Sphere { r: 0.5 }, Xf::IDENTITY, 0.0),
                (Op::Int, Prim::Box { w: 0.8, h: 0.8, d: 0.8 }, Xf::IDENTITY, 0.0),
            ],
            0.0,
        );
        let (raw, _) = mesh_part(&i);
        assert!(raw.is_closed());
        let b = raw.bounds();
        assert!((b.max.x - 0.4).abs() < 0.005, "{b:?}");
    }

    #[test]
    fn smooth_subtract_cull_is_exact() {
        // a big box minus a small box with a wide blend: inside the material near the hole
        // the culled field must equal the plain fold over all leaves
        let p = part(
            vec![
                (Op::Add, Prim::Box { w: 1.0, h: 1.0, d: 1.0 }, Xf::IDENTITY, 0.0),
                (Op::Sub, Prim::Box { w: 0.2, h: 0.2, d: 0.2 }, Xf::translate(v3(0.3, 0.0, 0.0)), 0.0),
            ],
            0.1,
        );
        let f = Field::from_part(&p);
        for i in 0..200 {
            let x = -0.5 + i as f32 * 0.005;
            let q = v3(x, 0.02, 0.0);
            let plain = smax(f.leaves[0].dist(q), -f.leaves[1].dist(q), f.k);
            assert!((f.dist(q) - plain).abs() < 1e-5, "x={x}: {} vs {plain}", f.dist(q));
        }
    }

    #[test]
    fn a_thin_blade_with_a_cut_does_not_vanish() {
        // a 6 mm sword blade with a fuller cut: one capped grid cell across, the shell used to be empty
        let blade = part(
            vec![
                (Op::Add, Prim::Box { w: 0.05, h: 0.8, d: 0.006 }, Xf::translate(v3(0.0, 0.5, 0.0)), 0.0),
                (Op::Sub, Prim::Box { w: 0.012, h: 0.6, d: 0.01 }, Xf::translate(v3(0.0, 0.5, 0.0)), 0.0),
            ],
            0.0,
        );
        let (raw, _) = mesh_part(&blade);
        let (lo, hi) = used_bounds(&raw).expect("blade vanished");
        assert!(hi.y - lo.y > 0.7, "height {}", hi.y - lo.y);
        assert!(hi.x - lo.x > 0.04, "width {}", hi.x - lo.x);
    }

    #[test]
    fn thin_wall_in_smooth_part_warns() {
        let thin = part(
            vec![
                (Op::Add, Prim::Sphere { r: 0.5 }, Xf::IDENTITY, 0.0),
                (Op::Add, Prim::Box { w: 0.002, h: 0.5, d: 0.5 }, Xf::translate(v3(0.5, 0.0, 0.0)), 0.0),
            ],
            0.02,
        );
        let w = thin_warnings(&thin);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].msg.contains("2 mm thin"), "{}", w[0].msg);
        let ok = part(vec![(Op::Add, Prim::Sphere { r: 0.5 }, Xf::IDENTITY, 0.0)], 0.02);
        assert!(thin_warnings(&ok).is_empty());
    }

    #[test]
    fn pinv() {
        let x = pinv_solve([[2.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 0.0]], [2.0, 3.0, 5.0], 0.1);
        assert!((x[0] - 1.0).abs() < 1e-5 && (x[1] - 1.0).abs() < 1e-5 && x[2].abs() < 1e-6);
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    #[test]
    #[ignore]
    fn bench_decimate() {
        let f: std::sync::Arc<str> = "t".into();
        let mk = |prim, x, op, round| crate::scene::Body {
            op,
            prim,
            copies: vec![x],
            round,
            bevel: 0.0,
            seg: None,
            taper: 1.0,
            subd: 0,
            mat: None,
            gear: None,
            line: 1,
            file: f.clone(),
        };
        let p = Part {
            name: "p".into(),
            parent: None,
            pivot: None,
            mat: crate::scene::MatSpec::default(),
            blend: 0.0,
            detail: crate::scene::Detail::Mid,
            of: None,
            bodies: vec![
                mk(Prim::Box { w: 0.44, h: 0.5, d: 0.03 }, Xf::IDENTITY, Op::Add, 0.01),
                mk(Prim::Box { w: 0.3, h: 0.12, d: 0.05 }, Xf::translate(v3(0.0, 0.1, 0.0)), Op::Sub, 0.02),
            ],
            line: 1,
            file: f.clone(),
        };
        let field = Field::from_part(&p);
        let raw = dual_contour(&field, V3::splat(field.bounds.size().max_elem() / 72.0));
        for _ in 0..3 {
            let mut r = raw.clone();
            let t = std::time::Instant::now();
            let lock = vec![false; r.pos.len()];
            decimate_core(&mut r, 0.5 * 0.0025, &lock);
            eprintln!("core {} -> {} {:?}", raw.tri.len(), r.tri.len(), t.elapsed());
            let mut r = raw.clone();
            let t = std::time::Instant::now();
            decimate(&mut r, 0.5 * 0.0025);
            eprintln!("par {} -> {} {:?} closed={}", raw.tri.len(), r.tri.len(), t.elapsed(), r.is_closed());
        }
    }
}

#[cfg(test)]
mod bench_eval {
    #[test]
    #[ignore]
    fn bench_decimate() {
        let src = std::fs::read_to_string("examples/head.forge").unwrap();
        let m = crate::lang::parse("head.forge", &src, &|p| std::fs::read_to_string(p), false);
        let f = super::Field::from_part(&m.scene.parts[0]);
        let size = f.bounds.size();
        let raw = super::dual_contour(&f, crate::math::V3::splat(0.0069));
        let eps = size.max_elem() * 0.0025;
        for _ in 0..3 {
            let mut r = raw.clone();
            let t = std::time::Instant::now();
            let lock = vec![false; r.pos.len()];
            super::decimate_core(&mut r, eps, &lock);
            eprintln!("serial {} -> {} {:?}", raw.tri.len(), r.tri.len(), t.elapsed());
            let mut r = raw.clone();
            let t = std::time::Instant::now();
            super::decimate(&mut r, eps);
            eprintln!("decimate {} -> {} {:?}", raw.tri.len(), r.tri.len(), t.elapsed());
        }
    }
}
