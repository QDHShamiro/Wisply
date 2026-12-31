//! Things worn on top: shoes with a sole and laces, a necklace, a bow and a crossbody bag.
//!
//! Shoes are lofted around the foot: the foot is cut into slices along the toe direction, each
//! slice gets a star-shaped outline around the points in it (filled and rounded), and a sole is
//! extruded under the widest outline. Accessories lie on the body and the clothes: `Surface`
//! projects a point outward along a direction onto the outermost point there.

use super::hair::{normals, orient, smooth};
use crate::math::{V3, clamp01, lerp, v3};
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::f32::consts::PI;

pub const SHOES: &[&str] = &["shoe", "sneaker", "dress", "boot", "flat"];

pub struct Shoe {
    pub upper: Mesh,
    pub sole: Mesh,
    pub laces: Mesh,
}

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

fn quad(m: &mut Mesh, a: u32, b: u32, c: u32, d: u32) {
    m.idx.extend_from_slice(&[a, b, c, a, c, d]);
}

/// One shoe. `pts` are the points of one foot (with the ankle, for a boot up the calf), `fwd`
/// the direction the toes point.
pub fn shoe(pts: &[V3], fwd: V3, kind: &str) -> Shoe {
    let d = v3(fwd.x, 0.0, fwd.z).norm();
    let s = v3(d.z, 0.0, -d.x);
    let g = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let loc: Vec<(f32, f32, f32)> = pts.iter().map(|p| (p.dot(d), p.dot(s), p.y)).collect();
    let u0 = loc.iter().map(|x| x.0).fold(f32::MAX, f32::min);
    let u1 = loc.iter().map(|x| x.0).fold(f32::MIN, f32::max);
    let (n, na) = (30usize, 24usize);
    let margin = match kind {
        "dress" | "flat" => 0.004,
        "boot" => 0.007,
        _ => 0.006,
    };
    let (a, b) = (u0 - 0.006, u1 + 0.014);
    let win = ((b - a) / n as f32).max(0.012);
    // per slice: centre (across, y) and the outline radius per angle
    let mut secs: Vec<(f32, f32, f32, Vec<f32>)> = Vec::new();
    for k in 0..=n {
        let uk = a + (b - a) * k as f32 / n as f32;
        let uc = uk.clamp(u0 + 0.004, u1 - 0.004);
        let mut w = win;
        let sel = loop {
            let sel: Vec<(f32, f32)> = loc.iter().filter(|x| (x.0 - uc).abs() < w).map(|x| (x.1, x.2)).collect();
            if sel.len() >= 3 || w > 0.2 {
                break sel;
            }
            w *= 2.0;
        };
        let (amin, amax) = sel.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
        let ymax = sel.iter().map(|p| p.1).fold(g, f32::max);
        let (ac, yc) = ((amin + amax) * 0.5, (g + ymax) * 0.5);
        let mut r = vec![0f32; na];
        for p in &sel {
            let (x, y) = (p.0 - ac, p.1 - yc);
            let j = ((y.atan2(x) + PI) / (2.0 * PI) * na as f32) as usize % na;
            r[j] = r[j].max((x * x + y * y).sqrt());
        }
        // empty bins from their neighbours, dents (between toes) filled
        for _ in 0..na {
            if !r.contains(&0.0) {
                break;
            }
            let c = r.clone();
            for j in 0..na {
                if c[j] == 0.0 {
                    let (l, rr) = (c[(j + na - 1) % na], c[(j + 1) % na]);
                    r[j] = if l > 0.0 && rr > 0.0 { 0.5 * (l + rr) } else { l.max(rr) };
                }
            }
        }
        let c = r.clone();
        for j in 0..na {
            r[j] = c[j].max(0.5 * (c[(j + na - 1) % na] + c[(j + 1) % na]));
        }
        secs.push((uk, ac, yc, r));
    }
    // the ends are rounded: a short heel, a longer toe
    let round = |t: f32| {
        let (eh, et) = (0.07, 0.17);
        let f = if t < eh {
            (1.0 - (1.0 - t / eh).powi(2)).max(0.0).sqrt()
        } else if t > 1.0 - et {
            (1.0 - (1.0 - (1.0 - t) / et).powi(2)).max(0.0).sqrt()
        } else {
            1.0
        };
        f.max(0.08)
    };
    let at = |u: f32, x: f32, y: f32| d * u + s * x + v3(0.0, y, 0.0);
    let mut rings: Vec<Vec<(f32, f32)>> = Vec::new();
    for (k, (_, ac, yc, r)) in secs.iter().enumerate() {
        let t = k as f32 / n as f32;
        let f = round(t);
        // the toe is lower and flatter than the instep
        let ring: Vec<(f32, f32)> = (0..na)
            .map(|j| {
                let ph = -PI + 2.0 * PI * (j as f32 + 0.5) / na as f32;
                let rr = r[j] + margin;
                let x = ac + f * rr * ph.cos();
                let y = (yc + f * rr * ph.sin() * if ph.sin() > 0.0 { f } else { 1.0 }).max(g + 0.002);
                (x, y)
            })
            .collect();
        rings.push(ring);
    }
    // smooth along the foot: no steps where the ankle or a boot shaft ends
    for _ in 0..3 {
        let c = rings.clone();
        for k in 1..n {
            for j in 0..na {
                let (a0, a1, a2) = (c[k - 1][j], c[k][j], c[k + 1][j]);
                rings[k][j] = (0.25 * (a0.0 + a2.0) + 0.5 * a1.0, (0.25 * (a0.1 + a2.1) + 0.5 * a1.1).max(g + 0.002));
            }
        }
    }
    let mut upper = Mesh::default();
    for (k, ring) in rings.iter().enumerate() {
        for &(x, y) in ring {
            upper.pos.push(at(secs[k].0, x, y));
            upper.uv.push([x * 4.0, secs[k].0 * 4.0]);
        }
    }
    let na32 = na as u32;
    for k in 0..n as u32 {
        for j in 0..na32 {
            let (p, q) = (k * na32 + j, k * na32 + (j + 1) % na32);
            quad(&mut upper, p, q, q + na32, p + na32);
        }
    }
    // end caps
    for (k, ring) in [(0usize, &rings[0]), (n, &rings[n])] {
        let c = ring.iter().fold((0.0, 0.0), |m, p| (m.0 + p.0, m.1 + p.1));
        let ci = upper.pos.len() as u32;
        upper.pos.push(at(secs[k].0, c.0 / na as f32, c.1 / na as f32));
        upper.uv.push([0.0, 0.0]);
        for j in 0..na32 {
            upper.idx.extend_from_slice(&[ci, k as u32 * na32 + j, k as u32 * na32 + (j + 1) % na32]);
        }
    }
    let centre_at = |q: V3| {
        let u = q.dot(d);
        let k = (((u - a) / (b - a)) * n as f32).round().clamp(0.0, n as f32) as usize;
        at(u.clamp(a + 0.004, b - 0.004), secs[k].1, secs[k].2.min(q.y))
    };
    orient(&mut upper, &|q| centre_at(q));
    normals(&mut upper);

    // the sole, under the widest outline of every slice
    let (thick, rim) = match kind {
        "sneaker" => (0.022, 0.005),
        "boot" => (0.02, 0.004),
        "dress" => (0.011, 0.002),
        "flat" => (0.006, 0.002),
        _ => (0.014, 0.003),
    };
    let mut sole = Mesh::default();
    for (k, ring) in rings.iter().enumerate() {
        let t = k as f32 / n as f32;
        let low: Vec<f32> = ring.iter().filter(|p| p.1 < g + 0.03).map(|p| p.0).collect();
        let (l, r) = if low.is_empty() {
            (secs[k].1 - 0.003, secs[k].1 + 0.003)
        } else {
            low.iter().fold((f32::MAX, f32::MIN), |m, &x| (m.0.min(x), m.1.max(x)))
        };
        let (l, r) = (l - rim, r + rim);
        let bumper = if kind == "sneaker" { 0.014 * smooth(0.8, 1.0, t) + 0.01 * smooth(0.1, 0.0, t) } else { 0.0 };
        let top = g + 0.005 + bumper;
        let bot = g - thick + 0.012 * smooth(0.78, 1.0, t).powi(2);
        let uk = secs[k].0;
        for (x, y) in [(l, top), (r, top), (r, bot), (l, bot)] {
            sole.pos.push(at(uk, x, y));
            sole.uv.push([x * 4.0, uk * 4.0]);
        }
    }
    for k in 0..n as u32 {
        let (p, q) = (k * 4, k * 4 + 4);
        for j in 0..4 {
            let j1 = (j + 1) % 4;
            quad(&mut sole, p + j, p + j1, q + j1, q + j);
        }
    }
    let last = n as u32 * 4;
    quad(&mut sole, 0, 1, 2, 3);
    quad(&mut sole, last, last + 1, last + 2, last + 3);
    let sole_mid = g + 0.5 * (0.005 - thick);
    orient(&mut sole, &|q| {
        let c = centre_at(q);
        v3(c.x, sole_mid, c.z)
    });
    normals(&mut sole);

    // laces across the instep
    let mut laces = Mesh::default();
    if matches!(kind, "shoe" | "sneaker" | "boot") {
        let span = (0.42, 0.66);
        let count = 5;
        for i in 0..count {
            let t = span.0 + (span.1 - span.0) * i as f32 / (count - 1) as f32;
            let k = (t * n as f32).round() as usize;
            let ring = &rings[k];
            // the top of the outline: the highest point near the middle
            let (x, y) = ring.iter().copied().fold((0.0, f32::MIN), |m, p| if p.1 > m.1 { p } else { m });
            let wide = ring
                .iter()
                .filter(|p| p.1 > y - 0.012)
                .map(|p| p.0)
                .fold((f32::MAX, f32::MIN), |m, x| (m.0.min(x), m.1.max(x)));
            let half = (0.3 * (wide.1 - wide.0)).clamp(0.008, 0.016);
            let c = at(secs[k].0, x, y + 0.0015);
            lace_bar(&mut laces, c, s * half, UP * 0.0016, d * 0.0028);
        }
        normals(&mut laces);
    }
    Shoe { upper, sole, laces }
}

/// The shaft of a boot: a tube around the leg points from their bottom up to their top.
pub fn shaft(pts: &[V3]) -> Mesh {
    let (lo, hi) = pts.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.y), m.1.max(p.y)));
    let na = 20usize;
    let rows = (((hi - lo) / 0.015).ceil() as usize).max(2);
    let mut rings: Vec<(V3, Vec<f32>)> = Vec::new();
    for i in 0..=rows {
        let y = lo + (hi - lo) * i as f32 / rows as f32;
        let mut sel: Vec<V3> = Vec::new();
        let mut w = 0.01;
        while sel.len() < 6 && w < 0.1 {
            sel = pts.iter().copied().filter(|p| (p.y - y).abs() < w).collect();
            w *= 2.0;
        }
        let c = sel.iter().fold(V3::ZERO, |m, p| m + *p) / sel.len().max(1) as f32;
        let mut r = vec![0f32; na];
        for p in &sel {
            let (x, z) = (p.x - c.x, p.z - c.z);
            let j = ((z.atan2(x) + PI) / (2.0 * PI) * na as f32) as usize % na;
            r[j] = r[j].max((x * x + z * z).sqrt());
        }
        let m = r.iter().copied().fold(0f32, f32::max);
        for j in 0..na {
            if r[j] == 0.0 {
                r[j] = 0.8 * m;
            }
        }
        for _ in 0..3 {
            let o = r.clone();
            for j in 0..na {
                r[j] = o[j].max(0.5 * o[j] + 0.25 * (o[(j + na - 1) % na] + o[(j + 1) % na]));
            }
        }
        rings.push((v3(c.x, y, c.z), r));
    }
    // leather does not follow every bump: smooth up the leg
    for _ in 0..3 {
        let o = rings.clone();
        for i in 1..rows {
            let (a, b, c) = (&o[i - 1], &o[i], &o[i + 1]);
            let mid = (a.0 + c.0) * 0.25 + b.0 * 0.5;
            rings[i].0 = v3(mid.x, b.0.y, mid.z);
            for j in 0..na {
                rings[i].1[j] = 0.25 * (a.1[j] + c.1[j]) + 0.5 * b.1[j];
            }
        }
    }
    // a little wider towards the top, like leather standing off the calf
    let path: Vec<(V3, Vec<V3>)> = rings
        .iter()
        .enumerate()
        .map(|(i, (c, r))| {
            let t = i as f32 / rows as f32;
            let pts = (0..na)
                .map(|j| {
                    let a = -PI + 2.0 * PI * (j as f32 + 0.5) / na as f32;
                    *c + v3(a.cos(), 0.0, a.sin()) * (r[j] + 0.008 + 0.006 * t)
                })
                .collect();
            (*c, pts)
        })
        .collect();
    let mut m = Mesh::default();
    for (_, ring) in &path {
        for p in ring {
            m.pos.push(*p);
            m.uv.push([p.x * 4.0, p.y * 4.0]);
        }
    }
    let n32 = na as u32;
    for i in 0..rows as u32 {
        for j in 0..n32 {
            let (p, q) = (i * n32 + j, i * n32 + (j + 1) % n32);
            quad(&mut m, p, q, q + n32, p + n32);
        }
    }
    // the rim at the top
    let ci = m.pos.len() as u32;
    m.pos.push(path[rows].0);
    m.uv.push([0.0, 0.0]);
    for j in 0..n32 {
        m.idx.extend_from_slice(&[ci, rows as u32 * n32 + j, rows as u32 * n32 + (j + 1) % n32]);
    }
    let cs: Vec<V3> = path.iter().map(|x| x.0).collect();
    orient(&mut m, &|q| {
        let i = (((q.y - lo) / (hi - lo).max(1e-3)) * rows as f32).round().clamp(0.0, rows as f32) as usize;
        if q.y > hi - 1e-4 { cs[rows] - v3(0.0, 0.05, 0.0) } else { cs[i] }
    });
    normals(&mut m);
    m
}

/// A box with round edges from its centre and three half axes.
fn pillow(c: V3, a: V3, b: V3, e: V3) -> Mesh {
    let mut m = ball(16, 8, V3::ZERO, v3(1.0, 0.0, 0.0), UP, v3(0.0, 0.0, 1.0));
    // pushing the ball out towards its corners; the axes must not turn it inside out
    let turn = if a.cross(b).dot(e) >= 0.0 { a } else { a * -1.0 };
    let out = |x: f32| x.abs().powf(0.35).copysign(x);
    for p in &mut m.pos {
        *p = c + turn * out(p.x) + b * out(p.y) + e * out(p.z);
    }
    m
}

/// A small box: centre and the three half axes.
fn lace_bar(m: &mut Mesh, c: V3, a: V3, b: V3, e: V3) {
    let o = m.pos.len() as u32;
    for k in 0..8 {
        let sx = if k & 1 == 0 { -1.0 } else { 1.0 };
        let sy = if k & 2 == 0 { -1.0 } else { 1.0 };
        let sz = if k & 4 == 0 { -1.0 } else { 1.0 };
        m.pos.push(c + a * sx + b * sy + e * sz);
        m.uv.push([0.0, 0.0]);
    }
    for f in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        quad(m, o + f[0], o + f[1], o + f[2], o + f[3]);
    }
    // the faces above are wound outward for a right-handed (a, b, e); fix any other
    let tris = m.idx.len() - 36;
    let mut part = Mesh { pos: m.pos.clone(), idx: m.idx[tris..].to_vec(), ..Default::default() };
    orient(&mut part, &|_| c);
    m.idx.truncate(tris);
    m.idx.extend(part.idx);
}

/// The outermost body or cloth point along a direction.
pub struct Surface<'a> {
    pub pts: &'a [V3],
}

impl Surface<'_> {
    /// From `p` (inside the body) along `n`: the outermost point within 1.5 cm of that line,
    /// plus `gap`. `p` itself when nothing is there.
    pub fn project(&self, p: V3, n: V3, gap: f32) -> V3 {
        self.project_within(p, n, gap, f32::MAX)
    }

    /// As `project`, but only points up to `reach` from `p` count.
    pub fn project_within(&self, p: V3, n: V3, gap: f32, reach: f32) -> V3 {
        let mut best = f32::MIN;
        for &q in self.pts {
            let w = q - p;
            let t = w.dot(n);
            if t > best && t < reach && (w - n * t).len() < 0.015 {
                best = t;
            }
        }
        if best == f32::MIN { p } else { p + n * (best + gap) }
    }
}

/// A tube along `path`; every ring is `c + a cos + b sin`. `closed` joins the last ring to the
/// first, otherwise the ends are capped.
fn tube(path: &[(V3, V3, V3)], ring: usize, closed: bool) -> Mesh {
    let mut m = Mesh::default();
    for &(c, a, b) in path {
        for i in 0..ring {
            let t = 2.0 * PI * i as f32 / ring as f32;
            m.pos.push(c + a * t.cos() + b * t.sin());
            m.uv.push([i as f32 / ring as f32, 0.0]);
        }
    }
    let (r, n) = (ring as u32, path.len() as u32);
    let segs = if closed { n } else { n - 1 };
    for k in 0..segs {
        let k1 = (k + 1) % n;
        for i in 0..r {
            let i1 = (i + 1) % r;
            quad(&mut m, k * r + i, k * r + i1, k1 * r + i1, k1 * r + i);
        }
    }
    if !closed {
        for (k, c) in [(0, path[0].0), (n - 1, path[n as usize - 1].0)] {
            let ci = m.pos.len() as u32;
            m.pos.push(c);
            m.uv.push([0.0, 0.0]);
            for i in 0..r {
                m.idx.extend_from_slice(&[ci, k * r + i, k * r + (i + 1) % r]);
            }
        }
    }
    let cs: Vec<V3> = path.iter().map(|x| x.0).collect();
    orient(&mut m, &|q| *cs.iter().min_by(|a, b| (**a - q).len().total_cmp(&(**b - q).len())).unwrap_or(&q));
    normals(&mut m);
    m
}

/// Lift a strap onto the finished cloth: cut down, the cloth bulges through what was laid on the
/// finer one. `inside` gives a point inside the body at the height of the point it is given.
pub fn over(strap: &mut Mesh, cloth: &[&Mesh], inside: impl Fn(V3) -> V3) {
    const GAP: f32 = 0.003;
    let tris: Vec<[V3; 3]> =
        cloth.iter().flat_map(|m| m.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| m.pos[t[k] as usize]))).collect();
    let need: Vec<(V3, f32)> = strap
        .pos
        .iter()
        .map(|&q| {
            let from = inside(q);
            let reach = (q - from).len();
            let d = (q - from).norm();
            let mut lift = 0.0f32;
            for t in tris.iter().filter(|t| t.iter().any(|v| (*v - q).len() < 0.08)) {
                if let Some(at) = hit(from, d, t)
                    && at < reach + 0.03
                {
                    lift = lift.max(at + GAP - reach);
                }
                // a corner of the cloth beside the point of the strap
                for &v in t {
                    let h = (v - q).dot(d);
                    if h < 0.008 && (v - q - d * h).len() < 0.016 {
                        lift = lift.max(h + GAP);
                    }
                }
            }
            (d, lift.max(0.0))
        })
        .collect();
    // the band goes up as a whole and without a step
    let before = strap.pos.clone();
    for (i, q) in strap.pos.iter_mut().enumerate() {
        let lift = before
            .iter()
            .zip(&need)
            .map(|(p, n)| n.1 * smooth(0.06, 0.025, (*p - before[i]).len()))
            .fold(0.0f32, f32::max);
        *q += need[i].0 * lift;
    }
    normals(strap);
}

/// Pull bare skin that stands out of the cloth back under it. The rim of a neck hole is drawn
/// into one smooth curve after the skin was cut, and the cloth there has fewer corners than the skin.
pub fn under(skin: &mut Mesh, cloth: &[&Mesh], near: impl Fn(V3) -> bool + Sync, inside: impl Fn(V3) -> V3 + Sync) {
    const GAP: f32 = 0.004;
    let tris: Vec<[V3; 3]> =
        cloth.iter().flat_map(|m| m.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| m.pos[t[k] as usize]))).collect();
    skin.pos.par_iter_mut().filter(|q| near(**q)).for_each(|q| {
        let from = inside(*q);
        let reach = (*q - from).len();
        let d = (*q - from).norm();
        let mut to = reach;
        for t in tris.iter().filter(|t| t.iter().any(|v| (*v - *q).dot(*v - *q) < 0.06 * 0.06)) {
            // only cloth a little way under the point: further in it belongs to another limb
            if let Some(at) = hit(from, d, t)
                && at > reach - 0.02
            {
                to = to.min(at - GAP);
            }
        }
        *q = from + d * to;
    });
}

/// Where the ray from `o` along `d` meets the triangle.
fn hit(o: V3, d: V3, t: &[V3; 3]) -> Option<f32> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-10 {
        return None;
    }
    let s = o - t[0];
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    let at = e2.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at > 0.0).then_some(at)
}

/// Frame of a path point: the tangent and two axes across it, the first one along the surface.
fn across(path: &[V3], k: usize, out: V3) -> (V3, V3) {
    let t = (path[(k + 1).min(path.len() - 1)] - path[k.saturating_sub(1)]).norm();
    let side = t.cross(out).norm();
    let n = side.cross(t).norm();
    (side, n)
}

/// A chain around the neck that dips on the chest; `long` reaches to the middle of the chest.
pub fn necklace(surf: &Surface, neck: V3, fwd: V3, side: V3, long: bool) -> Mesh {
    let drop = if long { 0.2 } else { 0.075 };
    // coarse enough to leave out of the decimation, which would turn it into straight rods
    let steps = 56;
    let mut path = Vec::new();
    let mut outs = Vec::new();
    for k in 0..steps {
        // 0 = back, pi = front
        let th = 2.0 * PI * k as f32 / steps as f32;
        let w = ((1.0 - th.cos()) * 0.5).powi(3);
        let y = neck.y + 0.025 - drop * w;
        let dir = fwd * -th.cos() + side * th.sin();
        // it lies close around the neck on the shoulders and only reaches out on the chest
        let p = surf.project_within(v3(neck.x, y, neck.z), dir, 0.004, 0.075 + 0.4 * w);
        path.push(p);
        outs.push(dir);
    }
    // a chain hangs: no kinks from the projection
    for _ in 0..6 {
        let c = path.clone();
        for k in 0..steps {
            let a = c[(k + steps - 1) % steps];
            let b = c[(k + 1) % steps];
            path[k] = (a + b) * 0.25 + c[k] * 0.5;
        }
    }
    let rad = 0.0028;
    let rings: Vec<(V3, V3, V3)> = (0..steps)
        .map(|k| {
            let (s, n) = across(&path, k, outs[k]);
            (path[k], s * rad, n * rad)
        })
        .collect();
    let mut m = tube(&rings, 4, true);
    // a small pendant at the front
    let front = path[steps / 2];
    m.append(&ellipsoid(front - UP * 0.012 + fwd * 0.004, side * 0.009, UP * 0.011, fwd * 0.004));
    m
}

/// An ellipsoid from its three half axes.
pub fn ellipsoid(c: V3, a: V3, b: V3, e: V3) -> Mesh {
    ball(10, 6, c, a, b, e)
}

fn ball(nu: usize, nv: usize, c: V3, a: V3, b: V3, e: V3) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..=nv {
        let v = PI * i as f32 / nv as f32;
        for j in 0..nu {
            let u = 2.0 * PI * j as f32 / nu as f32;
            m.pos.push(c + a * (v.sin() * u.cos()) + e * (v.sin() * u.sin()) + b * v.cos());
            m.uv.push([j as f32 / nu as f32, i as f32 / nv as f32]);
        }
    }
    let nu32 = nu as u32;
    for i in 0..nv as u32 {
        for j in 0..nu32 {
            let (p, q) = (i * nu32 + j, i * nu32 + (j + 1) % nu32);
            let tri = [[p, q, q + nu32], [p, q + nu32, p + nu32]];
            for t in tri {
                let (x, y, z) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
                if (y - x).cross(z - x).len() > 1e-12 {
                    m.idx.extend_from_slice(&t);
                }
            }
        }
    }
    orient(&mut m, &|_| c);
    normals(&mut m);
    m
}

/// A bow: a knot, two loops and two short tails. `out` is the direction away from the surface it
/// sits on, `side` the direction of the loops; `k` the size (1 = a hair bow).
pub fn bow(c: V3, out: V3, side: V3, k: f32) -> Mesh {
    let up = out.cross(side).norm() * if out.cross(side).y < 0.0 { -1.0 } else { 1.0 };
    let mut m = ellipsoid(c, side * (0.011 * k), up * (0.012 * k), out * (0.009 * k));
    for sg in [-1.0f32, 1.0] {
        let dir = (side * sg * 0.95 + up * 0.3).norm();
        let tip = dir.cross(out).norm();
        m.append(&ellipsoid(
            c + dir * (0.03 * k) - out * (0.002 * k),
            dir * (0.03 * k),
            tip * (0.018 * k),
            out * (0.007 * k),
        ));
        let tail = (side * sg * 0.35 - up).norm();
        m.append(&ellipsoid(
            c + tail * (0.028 * k) - out * (0.003 * k),
            tail * (0.028 * k),
            tail.cross(out).norm() * (0.008 * k),
            out * (0.0035 * k),
        ));
    }
    m
}

/// The line of a strap under tension, from one end of the bag over the other shoulder to the other
/// end, with the direction away from the body at each point. A pulled band runs straight from one
/// high spot to the next: it is the hull of the body, cut by the plane that crosses the shoulder from
/// front to back and meets the bag. `mid` is the middle of the upper edge of the bag, `t` runs along
/// it, `half` is half of it.
fn band(surf: &Surface, f: &BagFrame, mid: V3, t: V3, half: f32) -> (Vec<V3>, Vec<V3>) {
    // coarse enough to leave out of the decimation
    const STEPS: usize = 42;
    let beside = f.neck - f.side * f.cross;
    let low = v3(beside.x, f.chest, beside.z);
    let top = surf.project(low, UP, 0.0);
    let shoulder = if top.y > low.y { top } else { beside };
    // the bag sits askew on the hip: along its edge the plane would run out over the upper arm, straight
    // ahead it would leave the bag level round the belly
    let ahead = if t.dot(f.fwd) < 0.0 { f.fwd * -1.0 } else { f.fwd };
    let u = (ahead * 0.55 + t * 0.45).norm();
    let up = shoulder - mid;
    let up = (up - u * up.dot(u)).norm();
    let through = u.cross(up);
    // half the edge as seen in the plane, and how far its front end lies off that
    let (edge, half) = (t * half, half * t.dot(u));
    let off = edge - u * half;
    let apart = |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let flat = |q: V3| ((q - mid).dot(u), (q - mid).dot(up));
    let mut cut: Vec<(f32, f32)> = surf
        .pts
        .iter()
        .filter(|&&q| (q - mid).dot(through).abs() < 0.015)
        .map(|&q| flat(q))
        .filter(|&(x, y)| y > 0.01 && x.abs() < 0.45)
        .collect();
    cut.extend([flat(shoulder), (half, 0.0), (-half, 0.0)]);
    cut.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // the hull, counterclockwise: first along the lower side, then back along the upper one
    let mut hull: Vec<(f32, f32)> = Vec::new();
    for turn in 0..2 {
        let keep = hull.len() + 1;
        for i in 0..cut.len() {
            let q = if turn == 0 { cut[i] } else { cut[cut.len() - 1 - i] };
            while hull.len() > keep {
                let (a, b) = (hull[hull.len() - 2], hull[hull.len() - 1]);
                if (b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0) > 0.0 {
                    break;
                }
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
    }
    // nothing lies under the edge of the bag, so both of its ends are corners of the hull
    let first = hull.iter().position(|&q| q == (half, 0.0)).unwrap_or(0);
    hull.rotate_left(first);
    let ends = hull.iter().position(|&q| q == (-half, 0.0)).unwrap_or(hull.len() - 1);
    hull.truncate(ends + 1);
    let mut run = vec![0.0f32];
    for p in hull.windows(2) {
        run.push(run[run.len() - 1] + apart(p[0], p[1]));
    }
    let long = run[run.len() - 1];
    // from the ends of the bag it runs straight to the first spot it touches
    let mut askew = vec![0.0f32; STEPS];
    let mut line: Vec<(f32, f32)> = (0..STEPS)
        .map(|i| {
            let s = long * i as f32 / (STEPS - 1) as f32;
            let k = run.partition_point(|&r| r <= s).clamp(1, hull.len() - 1);
            let g = clamp01((s - run[k - 1]) / (run[k] - run[k - 1]).max(1e-6));
            askew[i] = if k == 1 { 1.0 - g } else { 0.0 } - if k == hull.len() - 1 { g } else { 0.0 };
            (lerp(hull[k - 1].0, hull[k].0, g), lerp(hull[k - 1].1, hull[k].1, g))
        })
        .collect();
    let away = |l: &[(f32, f32)], i: usize| {
        let (a, b) = (l[i.saturating_sub(1)], l[(i + 1).min(l.len() - 1)]);
        let d = apart(a, b).max(1e-6);
        ((b.1 - a.1) / d, (a.0 - b.0) / d)
    };
    // the corners rounded, but never into the cloth
    let tight = line.clone();
    for _ in 0..4 {
        let (l, a) = (line.clone(), askew.clone());
        for i in 1..STEPS - 1 {
            askew[i] = (a[i - 1] + a[i + 1]) * 0.25 + a[i] * 0.5;
            let q = ((l[i - 1].0 + l[i + 1].0) * 0.25 + l[i].0 * 0.5, (l[i - 1].1 + l[i + 1].1) * 0.25 + l[i].1 * 0.5);
            let o = away(&l, i);
            let under = ((tight[i].0 - q.0) * o.0 + (tight[i].1 - q.1) * o.1).max(0.0);
            line[i] = (q.0 + o.0 * under, q.1 + o.1 * under);
        }
    }
    (0..STEPS)
        .map(|i| {
            let o = away(&line, i);
            let out = u * o.0 + up * o.1;
            // the ends sit in the bag
            let gap = if i == 0 || i == STEPS - 1 { 0.0 } else { 0.004 };
            (mid + u * line[i].0 + up * line[i].1 + off * askew[i] + out * gap, out)
        })
        .unzip()
}

/// A crossbody bag on the `side` hip with its strap over the other shoulder.
/// `axis(y)` is the middle of the torso at height `y`.
pub struct BagFrame {
    pub fwd: V3,
    pub side: V3,
    pub hip: f32,
    pub chest: f32,
    pub neck: V3,
    /// how far beside the middle of the neck the strap crosses the shoulder: inside the neckline it
    /// would run under the skin
    pub cross: f32,
}

pub fn bag(surf: &Surface, f: &BagFrame, axis: &dyn Fn(f32) -> V3) -> (Mesh, Mesh) {
    // a child carries a smaller bag on a narrower strap
    let k = (f.neck.y / 1.45).clamp(0.7, 1.0);
    let (w, h, dep) = (0.15 * k, 0.115 * k, 0.044 * k);
    // a little behind the hip, where a hanging hand does not go into it; further back it would hang
    // off the seat
    let n = (f.side * 0.92 - f.fwd * 0.39).norm();
    let t = UP.cross(n).norm();
    let from = axis(f.hip - 0.01);
    // it rests on the outermost cloth behind all of it: one line of sight can miss a wide skirt
    let rest = surf
        .pts
        .iter()
        .map(|&q| q - from)
        .filter(|q| q.y.abs() < h * 0.5 && q.dot(t).abs() < w * 0.5)
        .map(|q| q.dot(n))
        .filter(|&d| d < 0.35)
        .fold(0.08 * k, f32::max);
    let c = from + n * (rest + 0.002 + dep * 0.5);
    let mut body = pillow(c, t * (w * 0.5), UP * (h * 0.5), n * (dep * 0.5));
    // the flap over the upper half, standing a little proud
    let lid = c + n * (dep * 0.5) + UP * (h * 0.22);
    body.append(&pillow(lid, t * (w * 0.51), UP * (h * 0.3), n * 0.006));
    normals(&mut body);
    let (path, outs) = band(surf, f, c + UP * (h * 0.5), t, w * 0.47);
    let half = 0.013 * k;
    let rings: Vec<(V3, V3, V3)> = (0..path.len())
        .map(|k| {
            let (s, nn) = across(&path, k, outs[k]);
            (path[k], s * half, nn * 0.002)
        })
        .collect();
    let mut strap = tube(&rings, 6, false);
    // the buckle that holds the flap down
    let at = c + n * (dep * 0.5 + 0.006) - UP * (h * 0.08);
    let mut buckle = Mesh::default();
    lace_bar(&mut buckle, at, t * 0.011, UP * 0.008, n * 0.003);
    normals(&mut buckle);
    strap.append(&buckle);
    (body, strap)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A foot: a box 0.25 long (toes to +z), 0.09 wide, 0.07 high, with an ankle on the heel.
    fn foot() -> Vec<V3> {
        let mut p = Vec::new();
        for i in 0..26 {
            for j in 0..10 {
                for k in 0..8 {
                    let (z, x, y) =
                        (i as f32 * 0.01, -0.045 + j as f32 * 0.01, k as f32 * 0.01 * (1.0 - 0.6 * i as f32 / 25.0));
                    if i == 0 || i == 25 || j == 0 || j == 9 || k == 7 || k == 0 {
                        p.push(v3(x, y, z));
                    }
                }
            }
        }
        for k in 0..6 {
            for a in 0..12 {
                let t = 2.0 * PI * a as f32 / 12.0;
                p.push(v3(0.035 * t.cos(), 0.07 + k as f32 * 0.01, 0.04 + 0.035 * t.sin()));
            }
        }
        p
    }

    #[test]
    fn a_shoe_covers_the_foot_and_has_a_sole_and_laces() {
        let f = foot();
        let sh = shoe(&f, v3(0.0, 0.0, 1.0), "sneaker");
        let zmax = sh.upper.pos.iter().map(|p| p.z).fold(f32::MIN, f32::max);
        assert!(zmax > 0.25 && zmax < 0.29, "toe at {zmax}");
        // the sole is under the foot and as wide as it
        let smin = sh.sole.pos.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!(smin < -0.015, "sole bottom {smin}");
        let sw = sh.sole.pos.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!(sw > 0.045, "sole half width {sw}");
        assert!(sh.laces.tri_count() == 5 * 12);
        // every foot point is inside the upper's slice outline: check the width of the middle slice
        let mid: Vec<&V3> = sh.upper.pos.iter().filter(|p| (p.z - 0.12).abs() < 0.006).collect();
        let w = mid.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!(w >= 0.045, "upper half width {w}");
        // outward faces
        for t in sh.upper.idx.chunks_exact(3) {
            let (a, b, c) = (sh.upper.pos[t[0] as usize], sh.upper.pos[t[1] as usize], sh.upper.pos[t[2] as usize]);
            let nn = (b - a).cross(c - a);
            let m = (a + b + c) / 3.0;
            if nn.len() > 1e-9 && m.z > 0.03 && m.z < 0.2 && m.y > 0.01 {
                assert!(nn.dot(v3(m.x, 0.0, 0.0)) >= -1e-7 || nn.y > 0.0, "inward face at {m:?}");
            }
        }
        // a dress shoe has no laces
        assert_eq!(shoe(&f, v3(0.0, 0.0, 1.0), "dress").laces.tri_count(), 0);
    }

    #[test]
    fn a_necklace_lies_on_the_neck_and_dips_in_front() {
        // a cylinder neck over a box chest
        let mut pts = Vec::new();
        for i in 0..40 {
            for a in 0..48 {
                let t = 2.0 * PI * a as f32 / 48.0;
                pts.push(v3(0.06 * t.cos(), 1.4 + i as f32 * 0.005, 0.06 * t.sin()));
                pts.push(v3(0.18 * t.cos(), 1.1 + i as f32 * 0.008, 0.11 * t.sin()));
            }
        }
        let surf = Surface { pts: &pts };
        let m = necklace(&surf, v3(0.0, 1.45, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0), false);
        let front = m.pos.iter().filter(|p| p.z > 0.05).map(|p| p.y).fold(f32::MAX, f32::min);
        let back = m.pos.iter().filter(|p| p.z < -0.05).map(|p| p.y).fold(f32::MAX, f32::min);
        assert!(front < back - 0.04, "front {front} back {back}");
        // nothing inside the neck
        assert!(m.pos.iter().all(|p| p.y < 1.39 || (p.x * p.x + p.z * p.z).sqrt() > 0.058));
    }

    #[test]
    fn a_strap_runs_tight_round_the_body_from_end_to_end() {
        // an oval trunk with a round top, 0.34 wide and 0.22 deep
        let mut pts = Vec::new();
        for i in 0..90 {
            let y = 0.85 + i as f32 * 0.007;
            let s = ((1.478 - y) / 0.12).clamp(0.0, 1.0);
            let s = (1.0 - (1.0 - s).powi(2)).sqrt();
            for a in 0..96 {
                let t = 2.0 * PI * a as f32 / 96.0;
                pts.push(v3(0.17 * s * t.cos(), y, 0.11 * s * t.sin()));
            }
        }
        let (fwd, side) = (v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0));
        let f = BagFrame { fwd, side, hip: 0.9, chest: 1.3, neck: v3(0.0, 1.45, 0.0), cross: 0.11 };
        let n = (side * 0.8 - fwd * 0.6).norm();
        let t = UP.cross(n).norm();
        let mid = v3(0.0, 0.95, 0.0) + n * 0.19;
        let (path, outs) = band(&Surface { pts: &pts }, &f, mid, t, 0.07);
        let ends = [path[0], path[path.len() - 1]];
        assert!((ends[0] - (mid + t * 0.07)).len() < 1e-4 && (ends[1] - (mid - t * 0.07)).len() < 1e-4, "{ends:?}");
        for (p, o) in path.iter().zip(&outs) {
            let oval = (p.x / 0.17).powi(2) + (p.z / 0.11).powi(2);
            assert!(p.y > 1.36 || oval > 0.97, "in the body at {p:?}");
            assert!((o.len() - 1.0).abs() < 1e-3);
        }
        // over the far shoulder, and nowhere a sharp corner
        assert!(path.iter().any(|p| p.y > 1.4 && p.x < -0.05), "not over the shoulder");
        for w in path.windows(3).skip(1).take(path.len() - 4) {
            let turn = (w[1] - w[0]).norm().dot((w[2] - w[1]).norm());
            assert!(turn > 0.6, "corner at {:?}", w[1]);
        }
    }

    #[test]
    fn a_bow_has_two_loops() {
        let m = bow(v3(0.0, 1.6, -0.1), v3(0.0, 0.0, -1.0), v3(1.0, 0.0, 0.0), 1.0);
        let w = m.pos.iter().map(|p| p.x).fold(f32::MIN, f32::max) - m.pos.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        assert!(w > 0.09 && w < 0.14, "bow width {w}");
        assert!(m.pos.iter().all(|p| p.z < -0.085));
    }
}
