//! What makes a shape read as sewn clothes: creases where the body bends, seams with stitches,
//! hems, plackets and pockets as relief and colour, and at the openings a rim that shows the
//! thickness of the cloth, buttons and a zip.

use super::bake::{Look, Paint, noise};
use super::wear::{Surface, ellipsoid};
use crate::math::FastMap;
use crate::math::{V3, clamp01, v3};
use crate::mesh::Mesh;
use std::collections::BTreeMap;

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

/// The joints a garment is cut to, in node space. Index 0 = the person's left (`+side`).
#[derive(Clone, Copy)]
pub(super) struct Body {
    pub side: V3,
    pub fwd: V3,
    pub neck: V3,
    pub chest: V3,
    pub waist: f32,
    pub shoulder: [V3; 2],
    pub elbow: [V3; 2],
    pub wrist: [V3; 2],
    pub hip: [V3; 2],
    pub knee: [V3; 2],
    pub ankle: [V3; 2],
    /// height relative to 1.7 m: pockets and buttons grow with the person
    pub k: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Fabric {
    Jersey,
    Shirt,
    Suiting,
    Denim,
    Wool,
    Soft,
    Leather,
    Silk,
}

#[derive(Clone, Copy, PartialEq)]
enum Limb {
    Trunk,
    UpperArm,
    ForeArm,
    Thigh,
    Shin,
}

/// A point seen from the nearest bone: how far along it, how far out, and in which direction.
struct On {
    limb: Limb,
    /// 0 = left, 1 = right
    lr: usize,
    /// metres from the upper joint
    along: f32,
    len: f32,
    out: V3,
    dist: f32,
}

/// A bone with everything that does not depend on the point.
pub(super) struct Bone {
    limb: Limb,
    lr: usize,
    a: V3,
    d: V3,
    len: f32,
    /// distances count relative to the thickness of the part, so the wide trunk can win
    thick: f32,
}

impl Bone {
    fn new(limb: Limb, lr: usize, a: V3, b: V3, thick: f32) -> Bone {
        let d = b - a;
        let len = d.len().max(1e-4);
        Bone { limb, lr, a, d: d / len, len, thick }
    }
    /// Along the bone, the way out from it (not yet of length 1) and the distance.
    fn at(&self, p: V3) -> (f32, V3, f32) {
        let along = (p - self.a).dot(self.d);
        let q = self.a + self.d * along.clamp(0.0, self.len);
        let r = p - q;
        (along, r, r.len())
    }
}

impl Body {
    pub fn bones(&self) -> Vec<Bone> {
        let pelvis = (self.hip[0] + self.hip[1]) * 0.5;
        let low = v3(pelvis.x, pelvis.y - 0.04 * self.k, pelvis.z);
        let mut all = vec![Bone::new(Limb::Trunk, 0, self.neck, low, 0.16 * self.k)];
        for lr in 0..2 {
            for (limb, a, b, r) in [
                (Limb::UpperArm, self.shoulder[lr], self.elbow[lr], 0.055),
                (Limb::ForeArm, self.elbow[lr], self.wrist[lr], 0.045),
                (Limb::Thigh, self.hip[lr], self.knee[lr], 0.085),
                (Limb::Shin, self.knee[lr], self.ankle[lr], 0.062),
            ] {
                all.push(Bone::new(limb, lr, a, b, r * self.k));
            }
        }
        all
    }
}

/// The bone a point belongs to.
fn on(bones: &[Bone], p: V3) -> On {
    let mut best = (f32::MAX, 0, (0.0, V3::ZERO, 0.0));
    for (i, b) in bones.iter().enumerate() {
        let at = b.at(p);
        let score = at.2 / b.thick;
        if score < best.0 {
            best = (score, i, at);
        }
    }
    let (b, (along, out, dist)) = (&bones[best.1], best.2);
    On { limb: b.limb, lr: b.lr, along, len: b.len, out: out.norm(), dist }
}

// ---------------------------------------------------------------- open edges

/// Open borders of a garment's meshes: where hems, cuffs and openings are.
pub(super) struct Edges {
    segs: Vec<(V3, V3)>,
    /// a box of cells: the first one, how many along each axis, and where the list of each begins
    lo: [i32; 3],
    dim: [i32; 3],
    start: Vec<u32>,
    list: Vec<u32>,
}

/// farthest distance `Edges::near` can tell apart
const REACH: f32 = 0.03;

fn cell(p: V3) -> (i32, i32, i32) {
    ((p.x / REACH).floor() as i32, (p.y / REACH).floor() as i32, (p.z / REACH).floor() as i32)
}

/// Border edges of a mesh after welding equal positions, each in the direction of its triangle.
pub(super) fn open_edges(m: &Mesh) -> Vec<(u32, u32)> {
    let mut seen: FastMap<[i32; 3], u32> = FastMap::default();
    let weld: Vec<u32> = m
        .pos
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let k = [(p.x * 2e4).round() as i32, (p.y * 2e4).round() as i32, (p.z * 2e4).round() as i32];
            *seen.entry(k).or_insert(i as u32)
        })
        .collect();
    let mut count: BTreeMap<(u32, u32), (u32, (u32, u32))> = BTreeMap::new();
    for t in m.idx.chunks_exact(3) {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (wa, wb) = (weld[a as usize], weld[b as usize]);
            if wa == wb {
                continue;
            }
            count.entry((wa.min(wb), wa.max(wb))).or_insert((0, (a, b))).0 += 1;
        }
    }
    count.values().filter(|c| c.0 == 1).map(|c| c.1).collect()
}

impl Edges {
    pub fn of(meshes: &[&Mesh]) -> Edges {
        let mut e = Edges { segs: Vec::new(), lo: [0; 3], dim: [0; 3], start: Vec::new(), list: Vec::new() };
        let mut cells: Vec<([i32; 3], u32)> = Vec::new();
        for m in meshes {
            for (a, b) in open_edges(m) {
                let (a, b) = (m.pos[a as usize], m.pos[b as usize]);
                let lo = cell(v3(a.x.min(b.x) - REACH, a.y.min(b.y) - REACH, a.z.min(b.z) - REACH));
                let hi = cell(v3(a.x.max(b.x) + REACH, a.y.max(b.y) + REACH, a.z.max(b.z) + REACH));
                let k = e.segs.len() as u32;
                e.segs.push((a, b));
                for x in lo.0..=hi.0.min(lo.0 + 16) {
                    for y in lo.1..=hi.1.min(lo.1 + 16) {
                        for z in lo.2..=hi.2.min(lo.2 + 16) {
                            cells.push(([x, y, z], k));
                        }
                    }
                }
            }
        }
        if cells.is_empty() {
            return e;
        }
        let end =
            |f: fn(i32, i32) -> i32| cells.iter().skip(1).fold(cells[0].0, |m, c| [0, 1, 2].map(|i| f(m[i], c.0[i])));
        let (lo, hi) = (end(i32::min), end(i32::max));
        (e.lo, e.dim) = (lo, [0, 1, 2].map(|i| hi[i] - lo[i] + 1));
        let mut at: Vec<(u32, u32)> = cells.iter().filter_map(|&(c, k)| Some((e.index(c)? as u32, k))).collect();
        at.sort_unstable();
        e.start = vec![0; e.dim.iter().map(|&d| d as usize).product::<usize>() + 1];
        at.iter().for_each(|c| e.start[c.0 as usize + 1] += 1);
        (1..e.start.len()).for_each(|i| e.start[i] += e.start[i - 1]);
        e.list = at.into_iter().map(|c| c.1).collect();
        e
    }
    /// The place of a cell in the box, if it lies in it.
    fn index(&self, c: [i32; 3]) -> Option<usize> {
        let d = [0, 1, 2].map(|i| c[i].wrapping_sub(self.lo[i]));
        let inside = (0..3).all(|i| d[i] >= 0 && d[i] < self.dim[i]);
        inside.then(|| (d[0] as usize * self.dim[1] as usize + d[1] as usize) * self.dim[2] as usize + d[2] as usize)
    }
    /// Distance to the nearest open edge, capped at `REACH`.
    fn near(&self, p: V3) -> f32 {
        let c = cell(p);
        let Some(i) = self.index([c.0, c.1, c.2]) else { return REACH };
        let near = self.list[self.start[i] as usize..self.start[i + 1] as usize].iter().fold(f32::MAX, |best, &k| {
            let (a, b) = self.segs[k as usize];
            best.min(dist2_seg(p, a, b))
        });
        near.sqrt().min(REACH)
    }
}

fn dist2_seg(p: V3, a: V3, b: V3) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
    let r = p - (a + d * t);
    r.dot(r)
}

// ---------------------------------------------------------------- the garment surface

/// One garment being painted.
pub(super) struct Garment<'a> {
    pub body: Body,
    pub bones: Vec<Bone>,
    pub fabric: Fabric,
    pub what: &'static str,
    pub kind: &'a str,
    pub color: [f32; 3],
    pub edges: Edges,
}

/// A soft bump 1 at `x` = 0 with half width `w`.
fn bump(x: f32, w: f32) -> f32 {
    crate::math::exp_neg(-(x / w) * (x / w))
}

/// Folds that begin, end and run into each other as in real cloth. `across` counts folds, `along` is
/// the way beside them in lengths of one fold. Returns how deep in a valley the point lies, 0..1,
/// and the height, about -1..1. Lines at equal steps would read as the contours on a map.
fn fold(across: f32, along: (f32, f32), seed: u32) -> (f32, f32) {
    let n = noise(v3(across, along.0, along.1), 1.0, seed);
    // cloth lies in broad backs with narrower valleys between them
    let valley = clamp01(-1.6 * n);
    let valley = valley * valley * (3.0 - 2.0 * valley);
    (valley, 0.8 * n - 0.45 * valley)
}

/// A stitched line near the point: distance to it, and where along it the point is.
#[derive(Clone, Copy)]
struct Line {
    d: f32,
    along: f32,
    /// a seam joins two pieces (a groove); a topstitch only lies on the cloth
    seam: bool,
}

/// Distance in the (x, y) plane to a polyline, and the length along it.
fn poly(x: f32, y: f32, pts: &[(f32, f32)]) -> (f32, f32) {
    let mut best = (f32::MAX, 0.0);
    let mut run = 0.0;
    for w in pts.windows(2) {
        let (ax, ay, bx, by) = (w[0].0, w[0].1, w[1].0, w[1].1);
        let (dx, dy) = (bx - ax, by - ay);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        let t = (((x - ax) * dx + (y - ay) * dy) / (len * len)).clamp(0.0, 1.0);
        let d = ((x - ax - dx * t).powi(2) + (y - ay - dy * t).powi(2)).sqrt();
        if d < best.0 {
            best = (d, run + t * len);
        }
        run += len;
    }
    best
}

impl Garment<'_> {
    /// How deep the point lies in a crease, 0..1, and the height of the folds there.
    fn folds(&self, p: V3, on: &On) -> (f32, f32) {
        let b = &self.body;
        let k = b.k;
        // how much of a crease shows, and how high the folds are
        let (much, deep) = match self.fabric {
            Fabric::Jersey => (0.8, 0.0040),
            Fabric::Shirt => (0.8, 0.0045),
            Fabric::Suiting => (0.8, 0.0040),
            Fabric::Denim => (0.9, 0.0046),
            Fabric::Wool => (0.8, 0.0046),
            Fabric::Soft => (0.8, 0.0046),
            Fabric::Leather => (0.8, 0.0034),
            Fabric::Silk => return (0.0, 0.0),
        };
        let (mut g, mut h) = (0.0f32, 0.0);
        // most points lie on no fold, so one is worked out only where it shows
        let mut add = |mask: f32, amp: f32, at: &dyn Fn() -> (f32, (f32, f32), u32)| {
            if mask > 0.02 {
                let (across, along, seed) = at();
                let (c, up) = fold(across, along, seed);
                g = g.max(c * mask);
                h += up * mask * amp;
            }
        };
        // rings around a limb, `step` apart and `tilt` higher on the inside than on the outside
        let (sx, fz) = (on.out.dot(b.side), on.out.dot(b.fwd));
        let ring = |u: f32, step: f32, tilt: f32, seed: u32| {
            let r = on.dist / (0.075 * k);
            let turn = if on.lr == 0 { sx } else { -sx };
            ((u + tilt * k * turn) / (step * k), (sx * r, fz * r), seed + on.lr as u32)
        };
        // rays from a place where the cloth is pulled, `n` in a half circle
        let ray = |d: V3, n: f32, seed: u32| {
            let x = d.dot(b.side);
            (d.y.atan2(x.abs().max(1e-4)) * n / 3.0, (d.len() / (0.11 * k), x.signum()), seed)
        };
        match on.limb {
            Limb::UpperArm | Limb::ForeArm => {
                // metres below the elbow (negative on the upper arm)
                let u = if on.limb == Limb::ForeArm { on.along } else { on.along - on.len };
                let inner = clamp01(0.55 + 0.6 * fz + 0.2 * on.out.dot(UP));
                add(bump(u, 0.085 * k) * (0.4 + 0.6 * inner), deep, &|| ring(u, 0.026, 0.02, 41));
                // cloth gathers above the cuff
                if on.limb == Limb::ForeArm {
                    let w = on.len - on.along;
                    add(bump(w - 0.05 * k, 0.035 * k) * 0.7, deep * 0.8, &|| ring(w, 0.02, 0.008, 43));
                }
            }
            // a skirt has no knees
            Limb::Thigh | Limb::Shin if !matches!(self.what, "skirt" | "gown" | "coat") => {
                let u = if on.limb == Limb::Shin { on.along } else { on.along - on.len };
                let back = clamp01(0.5 - 0.8 * fz);
                add(bump(u, 0.085 * k) * (0.25 + 0.55 * back), deep, &|| ring(u, 0.032, 0.02, 47));
                if on.limb == Limb::Shin && self.kind != "skinny" {
                    // trousers break over the shoe
                    let w = on.len - on.along;
                    add(bump(w - 0.05 * k, 0.05 * k) * 0.7, deep, &|| ring(w, 0.03, 0.015, 49));
                }
            }
            Limb::Thigh | Limb::Shin => {}
            Limb::Trunk => {}
        }
        if matches!(on.limb, Limb::Trunk | Limb::UpperArm) {
            // pull lines from the armpits run on from the body into the sleeve; close to the pit
            // they would draw a star
            for lr in 0..2 {
                let d = p - (b.shoulder[lr] - UP * (0.09 * k));
                let off = clamp01((d.len() - 0.05 * k) / (0.04 * k));
                add(bump(d.len(), 0.12 * k) * 0.55 * off, deep, &|| ray(d, 6.0, 51 + lr as u32));
            }
        }
        // bunching just above the waist of anything worn on the upper body
        if matches!(self.what, "top" | "inner") && matches!(on.limb, Limb::Trunk) {
            let rel = p.y - (b.waist + 0.06 * k);
            let flank = 0.45 + 0.55 * sx.abs().max(-fz);
            let d = p - b.chest;
            let (x, z) = (d.dot(b.side), d.dot(b.fwd));
            add(bump(rel, 0.07 * k) * flank * 0.7, deep, &|| {
                // lower at the sides than in front
                ((rel + 0.25 * x.abs()) / (0.034 * k), (x / (0.09 * k), z / (0.09 * k)), 53)
            });
        }
        // whiskers from the crotch over hips and thighs, none at the crotch itself
        if self.what == "bottom" {
            let d = p - ((b.hip[0] + b.hip[1]) * 0.5 - UP * (0.075 * k));
            let r = d.dot(b.side).hypot(d.y);
            let front = clamp01(d.dot(b.fwd) * 30.0);
            let off = clamp01((r - 0.045 * k) / (0.04 * k)) * 0.6;
            add(bump(r - 0.11 * k, 0.05 * k) * front * off, deep, &|| ray(d, 6.0, 55));
        }
        (g * much, h)
    }

    /// Loose cloth is never quite flat.
    fn drape(&self, p: V3) -> f32 {
        let k = self.body.k;
        // taller than wide: the cloth hangs
        let q = v3(p.x, p.y * 0.3, p.z);
        let amp = match self.fabric {
            Fabric::Soft => 0.0030,
            Fabric::Wool | Fabric::Jersey => 0.0016,
            Fabric::Shirt | Fabric::Denim => 0.0013,
            Fabric::Suiting => 0.0009,
            Fabric::Leather | Fabric::Silk => 0.0004,
        };
        let mut h = noise(q, 0.045 * k, 5) * amp + noise(p, 0.022 * k, 6) * amp * 0.35;
        // a skirt falls in gathers, deeper towards the hem
        if matches!(self.what, "skirt" | "gown" | "coat") && self.kind != "coat" && self.kind != "frock" {
            let d = p - (self.body.hip[0] + self.body.hip[1]) * 0.5;
            let ang = d.dot(self.body.side).atan2(d.dot(self.body.fwd));
            let low = clamp01((self.body.waist - p.y) / (0.45 * k));
            h += (ang * 14.0 + noise(q, 0.12, 8) * 2.0).sin() * 0.005 * low;
        }
        h
    }

    /// The nearest seam or stitched line.
    fn line(&self, p: V3, n: V3, on: &On) -> Line {
        let b = &self.body;
        let k = b.k;
        let mut best = Line { d: 1.0, along: 0.0, seam: false };
        // under the arm the sleeve, side and underarm seams would all meet: none is drawn there
        if b.shoulder.iter().any(|&sh| (p - (sh - UP * (0.085 * k))).len() < 0.042 * k) {
            return best;
        }
        let mut put = |d: f32, along: f32, seam: bool| {
            let d = d.abs();
            if d < best.d {
                best = Line { d, along, seam };
            }
        };
        let pelvis = (b.hip[0] + b.hip[1]) * 0.5;
        let x = (p - pelvis).dot(b.side);
        let depth = (p - pelvis).dot(b.fwd);
        let front = n.dot(b.fwd) > 0.25;
        let back = n.dot(b.fwd) < -0.25;
        let tailored = matches!(self.what, "top" | "inner" | "coat" | "bottom");
        match on.limb {
            Limb::Trunk if tailored => {
                let axis = b.neck + (pelvis - b.neck) * clamp01(on.along / on.len);
                // the side seam ends in the armpit
                if on.out.dot(b.side).abs() > 0.8 && p.y < b.shoulder[0].y - 0.1 * k {
                    put((p - axis).dot(b.fwd), p.y, true);
                }
                // the shoulder seam runs from the collar to the sleeve
                if n.y > 0.55 && p.y > b.chest.y {
                    put((p - b.neck).dot(b.fwd) + 0.012 * k, x, true);
                }
            }
            Limb::UpperArm if tailored => {
                if on.out.dot(UP) < 0.0 && on.along > 0.02 {
                    put(on.out.dot(b.fwd) * on.dist, on.along, true);
                }
            }
            Limb::ForeArm if tailored => {
                if on.out.dot(UP) < 0.0 {
                    put(on.out.dot(b.fwd) * on.dist, on.along, true);
                }
            }
            // outseam and inseam
            Limb::Thigh | Limb::Shin if self.what == "bottom" && on.out.dot(b.side).abs() > 0.75 => {
                put(on.out.dot(b.fwd) * on.dist, p.y, true);
            }
            _ => {}
        }
        // the sleeve is set in along a plane through the shoulder, on the body's side of it as well
        if tailored && self.what != "bottom" && matches!(on.limb, Limb::Trunk | Limb::UpperArm) {
            for (sh, elbow) in b.shoulder.iter().zip(&b.elbow) {
                let d = p - *sh;
                let out = b.side * (*sh - b.neck).dot(b.side).signum() + (*elbow - *sh).norm();
                if d.len() < 0.14 * k {
                    put(d.dot(out.norm()) - 0.006 * k, d.y, true);
                }
            }
        }
        let w = b.waist;
        match self.what {
            "bottom" => {
                // the waistband
                for y in [w + 0.022, w - 0.014] {
                    put(p.y - y, x + depth, false);
                }
                if front && p.y < w - 0.01 && p.y > pelvis.y - 0.11 * k {
                    // the fly
                    let pts = [
                        (0.024, w - 0.014),
                        (0.024, pelvis.y),
                        (0.012, pelvis.y - 0.035 * k),
                        (0.0, pelvis.y - 0.045 * k),
                    ];
                    let (d, t) = poly(x, p.y, &pts);
                    put(d, t, false);
                    put(x, p.y, true);
                    // front pockets
                    let pts = [(0.062 * k, w - 0.014), (0.085 * k, w - 0.075 * k), (0.17 * k, w - 0.09 * k)];
                    let (d, t) = poly(x.abs(), p.y, &pts);
                    put(d, t, false);
                }
                if back && p.y < w - 0.01 && p.y > pelvis.y - 0.13 * k {
                    put(x, p.y, true);
                    if self.fabric == Fabric::Denim {
                        // yoke and patch pockets
                        let (d, t) = poly(x.abs(), p.y, &[(0.0, w - 0.06 * k), (0.16 * k, w - 0.025)]);
                        put(d, t, true);
                        let (a, c) = (w - 0.075 * k, w - 0.19 * k);
                        let pts = [
                            (0.028 * k, a),
                            (0.12 * k, a + 0.008),
                            (0.112 * k, c + 0.022 * k),
                            (0.07 * k, c),
                            (0.035 * k, c + 0.022 * k),
                            (0.028 * k, a),
                        ];
                        let (d, t) = poly(x.abs(), p.y, &pts);
                        put(d, t, false);
                    } else {
                        let (d, t) = poly(x.abs(), p.y, &[(0.035 * k, w - 0.075 * k), (0.125 * k, w - 0.072 * k)]);
                        put(d, t, false);
                    }
                }
            }
            "top" | "coat" | "inner" => {
                let c = b.chest.y;
                if self.fabric == Fabric::Shirt && front && p.y < b.neck.y - 0.01 && self.what == "top" {
                    // the button placket and a chest pocket
                    put(x.abs() - 0.017, p.y, false);
                    let (a, lo) = (c + 0.025 * k, c - 0.08 * k);
                    let pts = [
                        (0.05 * k, a),
                        (0.05 * k, lo + 0.012),
                        (0.09 * k, lo),
                        (0.13 * k, lo + 0.012),
                        (0.13 * k, a),
                        (0.05 * k, a),
                    ];
                    let (d, t) = poly(x, p.y, &pts);
                    put(d, t, false);
                }
                if matches!(self.fabric, Fabric::Suiting | Fabric::Wool | Fabric::Leather)
                    && front
                    && self.what != "inner"
                {
                    // welt pockets on the hips and one on the left breast
                    let y = w - 0.045 * k;
                    for d in [0.0, 0.012] {
                        let (dd, t) = poly(x.abs(), p.y, &[(0.07 * k, y + d), (0.155 * k, y + d + 0.004)]);
                        put(dd, t, false);
                    }
                    let (dd, t) = poly(x, p.y, &[(0.06 * k, c - 0.005), (0.12 * k, c + 0.008 * k)]);
                    put(dd, t, false);
                }
            }
            _ => {}
        }
        best
    }

    /// Height and look share the lines: (height, colour, shade, rough)
    fn surface(&self, p: V3, n: V3, color: bool) -> (f32, Look) {
        let on = on(&self.bones, p);
        let (g, fold) = self.folds(p, &on);
        let edge = self.edges.near(p);
        let line = self.line(p, n, &on);
        let k = self.body.k;
        let mut h = fold + self.drape(p);
        // hems: a doubled band with a groove above it
        // the opening of a suit jacket runs under its lapels: a hem there would show below their end
        let under_lapel = self.fabric == Fabric::Suiting && self.what == "top" && on.limb == Limb::Trunk;
        let hem = !matches!(self.what, "lapel" | "tie")
            && self.fabric != Fabric::Silk
            && !(under_lapel && p.y > self.body.waist + 0.02 * k);
        let width = if self.what == "gown" { 0.028 } else { 0.019 } * k;
        if hem && edge < width + 0.006 {
            h += 0.0009 * clamp01((width - edge) / 0.003) - 0.0007 * bump(edge - width, 0.0022);
            // ribbed knit at neck and cuffs
            if self.fabric == Fabric::Jersey && edge < width {
                h += 0.0005 * ((p.x + p.z) * (std::f32::consts::TAU / 0.006)).sin();
            }
        }
        if line.seam {
            h -= 0.0010 * bump(line.d, 0.0024);
        } else {
            h -= 0.0007 * bump(line.d, 0.0018);
        }
        // the weave
        let fine = match self.fabric {
            Fabric::Denim => ((p.x + p.z + p.y) * (std::f32::consts::TAU / 0.007)).sin() * 0.00018,
            Fabric::Wool => noise(p, 0.006, 21) * 0.0004,
            Fabric::Leather => noise(p, 0.007, 22) * 0.00035,
            Fabric::Jersey | Fabric::Soft => noise(p, 0.004, 23) * 0.00012,
            Fabric::Shirt | Fabric::Suiting => noise(p, 0.004, 24) * 0.0001,
            Fabric::Silk => ((p.x - p.y) * (std::f32::consts::TAU / 0.012)).sin() * 0.0002,
        };
        h += fine;
        if !color {
            return (h, Look { color: self.color, rough: 1.0, ao: 1.0 });
        }
        let mottle = noise(p, 0.012 * k, 31) * 0.5 + noise(p, 0.05 * k, 32);
        let grain = noise(p, 0.0035, 33);
        let (spread, speck, rough) = match self.fabric {
            Fabric::Denim => (0.07, 0.09, 0.9),
            Fabric::Wool => (0.04, 0.09, 0.95),
            Fabric::Jersey => (0.025, 0.035, 0.9),
            Fabric::Shirt => (0.015, 0.025, 0.75),
            Fabric::Suiting => (0.02, 0.05, 0.86),
            Fabric::Soft => (0.025, 0.03, 0.8),
            Fabric::Leather => (0.07, 0.02, 0.45),
            Fabric::Silk => (0.015, 0.02, 0.4),
        };
        let mut c = self.color.map(|v| v * (1.0 + mottle * spread + grain * speck));
        if self.fabric == Fabric::Denim {
            // worn lighter where trousers rub
            let worn = match on.limb {
                Limb::Thigh => clamp01(on.out.dot(self.body.fwd)) * bump(on.along - on.len * 0.5, on.len * 0.3),
                Limb::Shin => clamp01(on.out.dot(self.body.fwd)) * bump(on.along, 0.05 * k),
                _ => 0.0,
            };
            c = c.map(|v| v + (0.55 - v) * 0.22 * worn);
        }
        // shade in creases and next to seams so they read from a distance
        let mut shade = 1.0 - 0.14 * g - 0.20 * bump(line.d, if line.seam { 0.0026 } else { 0.0014 });
        if hem {
            shade -= 0.22 * bump(edge - width, 0.0022);
        }
        // stitches: short light dashes beside seams, on topstitched lines and above hems
        let dash = |along: f32| (along / 0.0065).rem_euclid(1.0) < 0.62;
        let along = p.x + p.y * 0.83 + p.z * 0.61;
        // only denim shows its thread along a seam; a tailored hem is sewn from the inside
        let tailored = matches!(self.fabric, Fabric::Suiting | Fabric::Wool);
        let hem_stitch = hem && !tailored && (edge - (width - 0.0045)).abs() < 0.0011 && dash(along);
        let off = if line.seam { 0.0048 } else { 0.0 };
        let seam_stitch =
            (self.fabric == Fabric::Denim || !line.seam) && (line.d - off).abs() < 0.0011 && dash(line.along);
        if hem_stitch || seam_stitch {
            let thread = match self.fabric {
                Fabric::Denim => [0.80, 0.56, 0.24],
                // thread a shade off the cloth, lighter on dark and darker on light
                _ => {
                    let lum = 0.3 * self.color[0] + 0.59 * self.color[1] + 0.11 * self.color[2];
                    self.color.map(|v| if lum > 0.5 { v * 0.72 } else { v + (1.0 - v) * 0.22 })
                }
            };
            let mix = if matches!(self.fabric, Fabric::Suiting | Fabric::Wool | Fabric::Silk) { 0.45 } else { 0.85 };
            for (v, t) in c.iter_mut().zip(thread) {
                *v += (t - *v) * mix;
            }
        }
        (h, Look { color: c.map(|v| clamp01(v * shade)), rough, ao: clamp01(1.0 - 0.3 * g) })
    }
}

impl Paint for Garment<'_> {
    fn height(&self, p: V3, n: V3) -> f32 {
        self.surface(p, n, false).0
    }
    fn look(&self, p: V3, n: V3) -> Look {
        self.surface(p, n, true).1
    }
    fn both(&self, p: V3, n: V3) -> (f32, Look) {
        self.surface(p, n, true)
    }
}

/// The fabric a piece of clothing is made of.
pub(super) fn fabric_of(what: &str, top: &str, bottom: &str, tailored: bool) -> Fabric {
    match what {
        "top" | "coat" | "cuff" => match top {
            "shirt" => Fabric::Shirt,
            "jacket" if tailored => Fabric::Suiting,
            "jacket" | "coat" | "frock" => Fabric::Wool,
            "dress" => Fabric::Soft,
            _ => Fabric::Jersey,
        },
        "inner" if tailored => Fabric::Shirt,
        "inner" => Fabric::Jersey,
        "collar" => Fabric::Shirt,
        "lapel" => Fabric::Suiting,
        "tie" => Fabric::Silk,
        "belt" => Fabric::Leather,
        _ if top == "dress" => Fabric::Soft,
        _ => match bottom {
            "jeans" | "skinny" => Fabric::Denim,
            "skirt" | "longskirt" | "gown" => Fabric::Soft,
            _ => Fabric::Suiting,
        },
    }
}

// ---------------------------------------------------------------- what stands out

/// The thickness of the cloth at its openings: a narrow wall from every open edge towards the body.
pub(super) fn rim(m: &mut Mesh, thick: f32) {
    let edges = open_edges(m);
    for (a, b) in edges {
        let (a, b) = (a as usize, b as usize);
        let (pa, pb, na, nb) = (m.pos[a], m.pos[b], m.nrm[a], m.nrm[b]);
        let (ua, ub) = (m.uv[a], m.uv[b]);
        // outward, away from the cloth
        let away = (pb - pa).cross(na + nb).norm();
        let base = m.pos.len() as u32;
        for (p, uv) in [(pb, ub), (pa, ua), (pa - na * thick, ua), (pb - nb * thick, ub)] {
            m.pos.push(p);
            m.nrm.push(away);
            m.uv.push(uv);
        }
        m.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Small round buttons lying on the cloth at the given heights on the centre front.
pub(super) fn buttons(on: &Surface, b: &Body, ys: &[f32], x: f32, size: f32) -> Mesh {
    let mut m = Mesh::default();
    for &y in ys {
        let inside = v3(b.chest.x, y, b.chest.z) + b.side * x;
        let c = on.project(inside, b.fwd, 0.0012);
        // nothing in front of the point: better no button than one on the back
        if (c - inside).dot(b.fwd) < 0.01 {
            continue;
        }
        m.append(&ellipsoid(c, b.side * size, UP * size, b.fwd * (size * 0.38)));
    }
    m
}

/// A zip along the opening of a jacket: two rows of teeth and the pull.
pub(super) fn zip(on: &Surface, b: &Body, y0: f32, y1: f32, gap: &dyn Fn(f32) -> f32) -> Mesh {
    let mut m = Mesh::default();
    let steps = 26usize;
    for sign in [-1.0f32, 1.0] {
        let base = m.pos.len() as u32;
        for i in 0..=steps {
            let y = y0 + (y1 - y0) * i as f32 / steps as f32;
            let x = gap(y) * sign;
            for w in [0.0, 0.0055] {
                let inside = v3(b.chest.x, y, b.chest.z) + b.side * (x + w * sign);
                m.pos.push(on.project(inside, b.fwd, 0.0016));
                m.nrm.push(b.fwd);
                m.uv.push([w, y]);
            }
        }
        for i in 0..steps as u32 {
            let a = base + 2 * i;
            let q = if sign > 0.0 { [a, a + 1, a + 3, a, a + 3, a + 2] } else { [a, a + 3, a + 1, a, a + 2, a + 3] };
            m.idx.extend_from_slice(&q);
        }
    }
    let at = v3(b.chest.x, y1 - 0.012, b.chest.z) + b.side * gap(y1);
    let c = on.project(at, b.fwd, 0.005);
    m.append(&ellipsoid(c, b.side * 0.0045, UP * 0.013, b.fwd * 0.003));
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: V3) -> Mesh {
        Mesh {
            pos: vec![at, at + v3(0.1, 0.0, 0.0), at + v3(0.1, 0.1, 0.0), at + v3(0.0, 0.1, 0.0)],
            nrm: vec![v3(0.0, 0.0, 1.0); 4],
            uv: vec![[0.0, 0.0]; 4],
            idx: vec![0, 1, 2, 0, 2, 3],
        }
    }

    #[test]
    fn a_square_has_four_open_edges_and_gets_a_rim() {
        let mut m = square(V3::ZERO);
        assert_eq!(open_edges(&m).len(), 4);
        let e = Edges::of(&[&m]);
        assert!((e.near(v3(0.05, 0.01, 0.0)) - 0.01).abs() < 1e-5);
        assert_eq!(e.near(v3(0.05, 0.05, 0.0)), REACH);
        rim(&mut m, 0.004);
        // two triangles per edge, all behind the face, facing away from it
        assert_eq!(m.tri_count(), 2 + 8);
        assert!(m.pos.iter().all(|p| p.z <= 0.0 && p.z >= -0.004 - 1e-6));
        let centre = v3(0.05, 0.05, 0.0);
        for t in m.idx[6..].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
            let face = (b - a).cross(c - a);
            let out = (a + b + c) / 3.0 - centre;
            assert!(face.dot(v3(out.x, out.y, 0.0)) > 0.0, "rim faces inward");
        }
    }

    #[test]
    fn polylines_measure_distance_and_length() {
        let pts = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)];
        let (d, t) = poly(1.2, 0.5, &pts);
        assert!((d - 0.2).abs() < 1e-6 && (t - 1.5).abs() < 1e-6);
    }

    #[test]
    fn folds_end_and_are_not_evenly_spaced() {
        // along one line across the folds: the valleys, and how far each is from the next
        let valley = |across: f32, along: f32| fold(across, (along, 0.0), 41).0;
        let deep: Vec<f32> = (0..12000).map(|i| i as f32 * 0.01).filter(|&x| valley(x, 0.5) > 0.9).collect();
        let gaps: Vec<f32> = deep.windows(2).map(|w| w[1] - w[0]).filter(|&g| g > 0.05).collect();
        let (min, max) = gaps.iter().fold((f32::MAX, 0.0f32), |m, &g| (m.0.min(g), m.1.max(g)));
        assert!(gaps.len() > 4 && max > 1.5 * min, "{gaps:?}");
        // five lengths further on the same place is no valley any more for most of them
        let left = deep.iter().filter(|&&x| valley(x, 5.5) > 0.9).count();
        assert!(left * 2 < deep.len(), "{left} of {}", deep.len());
        assert!((0..4000).all(|i| fold(i as f32 * 0.017, (0.3, 1.2), 3).1.abs() <= 1.3));
    }
}
