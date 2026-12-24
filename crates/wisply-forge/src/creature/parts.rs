//! Parts many species share: eyes with lids and pupil, teeth rows, claws, and the closed tubes
//! they are all made of.

use super::field::{Prim, Tag};
use super::sculpt::{Frame, Paint, Sculpt};
use crate::math::{V3, v3};
use crate::mesh::Mesh;
use std::f32::consts::PI;

/// Smooth vertex normals from the faces.
pub fn normals(m: &mut Mesh) {
    let mut n = vec![V3::ZERO; m.pos.len()];
    for t in m.idx.chunks_exact(3) {
        let (a, b, c) = (m.pos[t[0] as usize], m.pos[t[1] as usize], m.pos[t[2] as usize]);
        let f = (b - a).cross(c - a);
        for &i in t {
            n[i as usize] += f;
        }
    }
    m.nrm = n.into_iter().map(|v| if v.len() > 1e-12 { v.norm() } else { v3(0.0, 1.0, 0.0) }).collect();
    m.uv = vec![[0.0; 2]; m.pos.len()];
}

/// Flip the whole shell when it faces inward.
pub fn orient(m: &mut Mesh) {
    let c = m.pos.iter().fold(V3::ZERO, |a, p| a + *p) / m.pos.len().max(1) as f32;
    let mut vol = 0.0;
    for t in m.idx.chunks_exact(3) {
        let (a, b, d) = (m.pos[t[0] as usize] - c, m.pos[t[1] as usize] - c, m.pos[t[2] as usize] - c);
        vol += a.dot(b.cross(d));
    }
    if vol < 0.0 {
        for t in m.idx.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
    }
}

/// A closed tube through `path` (centre, half width, half height), pointed at both ends.
/// `side` fixes which way the width runs; without it the ring follows the path untwisted.
pub fn tube(path: &[(V3, f32, f32)], ring: usize, side: Option<V3>) -> Mesh {
    let mut m = Mesh::default();
    let n = path.len();
    if n < 2 || ring < 3 {
        return m;
    }
    let mut prev_a: Option<V3> = None;
    let mut prev_d = v3(0.0, 0.0, 1.0);
    for i in 0..n {
        let raw = path[(i + 1).min(n - 1)].0 - path[i.saturating_sub(1)].0;
        let d = if raw.len() > 1e-7 { raw.norm() } else { prev_d };
        prev_d = d;
        let want = side.or(prev_a).unwrap_or(if d.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) });
        let mut a = want - d * want.dot(d);
        if a.len() < 1e-4 {
            a = d.cross(v3(0.0, 1.0, 0.0));
        }
        let a = a.norm();
        prev_a = Some(a);
        let b = d.cross(a).norm();
        let (c, w, h) = path[i];
        for k in 0..ring {
            let t = k as f32 / ring as f32 * 2.0 * PI;
            m.pos.push(c + a * (t.cos() * w) + b * (t.sin() * h));
        }
    }
    let rg = ring as u32;
    for i in 0..n as u32 - 1 {
        for k in 0..rg {
            let (p, q) = (i * rg + k, i * rg + (k + 1) % rg);
            m.idx.extend_from_slice(&[p, q, q + rg, p, q + rg, p + rg]);
        }
    }
    for (ring_i, end) in [(0u32, path[0].0), (n as u32 - 1, path[n - 1].0)] {
        let c = m.pos.len() as u32;
        m.pos.push(end);
        for k in 0..rg {
            let (p, q) = (ring_i * rg + k, ring_i * rg + (k + 1) % rg);
            if ring_i == 0 {
                m.idx.extend_from_slice(&[c, q, p]);
            } else {
                m.idx.extend_from_slice(&[c, p, q]);
            }
        }
    }
    orient(&mut m);
    normals(&mut m);
    m
}

/// A curved point: thick at `base`, bending past `mid`, sharp at `tip` (claws, teeth, horns).
pub fn thorn(base: V3, mid: V3, tip: V3, r: f32, ring: usize, seg: usize) -> Mesh {
    let path: Vec<(V3, f32, f32)> = (0..=seg)
        .map(|i| {
            let t = i as f32 / seg as f32;
            let p = base.lerp(mid, t).lerp(mid.lerp(tip, t), t);
            let w = (r * (1.0 - t).powf(0.85)).max(r * 0.03);
            (p, w, w)
        })
        .collect();
    tube(&path, ring, None)
}

/// An ellipsoid shell with axes `x`, `y`, `z` (their lengths are the radii).
pub fn ellipsoid(c: V3, x: V3, y: V3, z: V3, ring: usize, rows: usize) -> Mesh {
    let mut m = Mesh::default();
    let (ring, rows) = (ring.max(3), rows.max(2));
    for i in 1..rows {
        let a = i as f32 / rows as f32 * PI;
        for k in 0..ring {
            let t = k as f32 / ring as f32 * 2.0 * PI;
            m.pos.push(c + z * (-a.cos()) + x * (a.sin() * t.cos()) + y * (a.sin() * t.sin()));
        }
    }
    let (rg, last) = (ring as u32, rows as u32 - 2);
    for i in 0..last {
        for k in 0..rg {
            let (p, q) = (i * rg + k, i * rg + (k + 1) % rg);
            m.idx.extend_from_slice(&[p, q, q + rg, p, q + rg, p + rg]);
        }
    }
    let (s, n) = (m.pos.len() as u32, m.pos.len() as u32 + 1);
    m.pos.push(c - z);
    m.pos.push(c + z);
    for k in 0..rg {
        m.idx.extend_from_slice(&[s, (k + 1) % rg, k]);
        m.idx.extend_from_slice(&[n, last * rg + k, last * rg + (k + 1) % rg]);
    }
    orient(&mut m);
    normals(&mut m);
    m
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pupil {
    Slit,
    Round,
    /// grazing animals
    Bar,
}

/// One eye on each side: a socket is carved where the ray from `(u, v)` leaves the head, a
/// glossy ball sits in it under an upper and a lower lid. `r` is the eyeball radius in metres.
pub fn eyes(s: &mut Sculpt, head: &Frame, u: f32, v: f32, r: f32, pupil: Pupil, bone: usize) {
    for sx in [1.0f32, -1.0] {
        let out = v3(sx, 0.0, 0.0);
        let Some(at) = s.hit(head.p(u, v, 0.0), out, head.len * 2.0) else { continue };
        // gaze: out to the side and a little forward
        let gaze = (out + head.f * 0.35 + head.u * 0.05).norm();
        let fwd = (head.f - gaze * head.f.dot(gaze)).norm();
        let up = gaze.cross(fwd).norm();
        let up = if up.dot(head.u) < 0.0 { -up } else { up };
        s.cut(Prim::oval(at, gaze, v3(1.1 * r, 0.9 * r, 1.0 * r), 0.3 * r, bone, Tag::Socket));
        let c = at - gaze * (0.55 * r);
        s.shell("eyes", ellipsoid(c, fwd * r, up * r, gaze * r, 10, 8), Paint::Eye, Some(bone));
        let (pw, ph) = match pupil {
            Pupil::Slit => (0.16, 0.66),
            Pupil::Round => (0.42, 0.42),
            Pupil::Bar => (0.66, 0.3),
        };
        let dot = ellipsoid(c + gaze * (0.93 * r), fwd * (pw * r), up * (ph * r), gaze * (0.13 * r), 8, 5);
        s.shell("pupils", dot, Paint::Pupil, Some(bone));
        // lids: two thick arcs around the ball
        for (from, to, thick) in [(12.0f32, 168.0f32, 0.34), (195.0, 345.0, 0.24)] {
            let pts: Vec<V3> = (0..=5)
                .map(|i| {
                    let a = (from + (to - from) * i as f32 / 5.0).to_radians();
                    let bulge = 0.32 + 0.3 * a.sin().abs();
                    c + fwd * (1.08 * r * a.cos()) + up * (0.98 * r * a.sin()) + gaze * (bulge * r)
                })
                .collect();
            for w in pts.windows(2) {
                s.late(Prim::cone(w[0], w[1], thick * r, thick * r, 1.0, 0.25 * r, bone, Tag::Lid));
            }
        }
    }
}

/// A nostril where the ray from `from` along `dir` leaves the head: a low swelling with a
/// slanted opening of half-length `r` in it. Both are wide blends, so the rim cannot tear.
pub fn nostril(s: &mut Sculpt, head: &Frame, from: V3, dir: V3, r: f32, bone: usize) {
    let dir = dir.norm();
    let Some(at) = s.hit(from, dir, head.len * 2.0) else { return };
    s.oval(at - dir * (0.5 * r), head.f + head.u * 0.35, v3(0.8 * r, 0.9 * r, 1.5 * r), 0.9 * r, bone, Tag::Snout);
    let Some(at) = s.hit(from, dir, head.len * 2.0) else { return };
    s.cut(Prim::oval(at, head.f + head.u * 0.35, v3(0.5 * r, 0.45 * r, r), 0.35 * r, bone, Tag::Nose));
}

/// Teeth along both sides of a jaw. `path` gives (u, v, w) of the gum line from back to front;
/// teeth hang down (`len` < 0) or stand up (`len` > 0), a little hooked backwards.
pub fn teeth(s: &mut Sculpt, head: &Frame, path: &[[f32; 3]], count: usize, len: f32, bone: usize) {
    if count == 0 || path.len() < 2 {
        return;
    }
    let mut m = Mesh::default();
    for sx in [1.0f32, -1.0] {
        for i in 0..count {
            let t = (i as f32 + 0.5) / count as f32 * (path.len() - 1) as f32;
            let (j, f) = ((t as usize).min(path.len() - 2), t - (t as usize).min(path.len() - 2) as f32);
            let at = |k: usize| path[j][k] + (path[j + 1][k] - path[j][k]) * f;
            // uneven on purpose: big and small teeth alternate
            let size = [1.0, 0.62, 1.18, 0.78, 0.9][i * 7 % 5] * (1.0 - 0.3 * t / (path.len() - 1) as f32);
            let l = head.d(len) * size;
            let root = head.p(at(0), at(1), sx * at(2)) - head.u * (0.3 * l);
            let tip = root + head.u * (1.3 * l) - head.f * (0.28 * l.abs()) + v3(sx * 0.05 * l.abs(), 0.0, 0.0);
            let mid = root + head.u * (0.8 * l) + head.f * (0.06 * l.abs());
            m.append(&thorn(root, mid, tip, 0.3 * l.abs(), 5, 3));
        }
    }
    s.shell("teeth", m, Paint::Tooth, Some(bone));
}

/// A claw that leaves the toe end `base` along `dir` and hooks down to `tip`.
pub fn claw(base: V3, dir: V3, tip: V3, r: f32) -> Mesh {
    let mid = base + dir.norm() * ((tip - base).len() * 0.72);
    thorn(base - dir.norm() * (0.7 * r), mid, tip, r, 6, 4)
}
