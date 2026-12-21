//! Closed little shells that sit on the body: eyes, teeth, claws, horns, back spikes, mane,
//! tail hair and bat-like wings (bones and membranes).

use super::field::Body;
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

/// Two unit vectors across `d`.
fn across(d: V3) -> (V3, V3) {
    let h = if d.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
    let a = d.cross(h).norm();
    (a, d.cross(a).norm())
}

/// A closed tube through `path` (point, radius); a radius of 0 at an end makes a point.
/// `flat` squeezes the ring along the second cross axis (`up_hint` picks it).
pub fn tube(path: &[(V3, f32)], ring: usize, flat: f32, up_hint: Option<V3>) -> Mesh {
    let mut m = Mesh::default();
    let n = path.len();
    if n < 2 {
        return m;
    }
    let mut prev_a: Option<V3> = None;
    let mut prev_d = v3(0.0, 0.0, 1.0);
    for i in 0..n {
        let raw = path[(i + 1).min(n - 1)].0 - path[i.saturating_sub(1)].0;
        let d = if raw.len() > 1e-7 { raw.norm() } else { prev_d };
        prev_d = d;
        let (mut a, _) = across(d);
        if let Some(u) = up_hint
            && d.cross(u).len() > 1e-3
        {
            a = d.cross(u).norm();
        } else if let Some(pa) = prev_a {
            // keep the ring from twisting
            a = (pa - d * pa.dot(d)).norm();
        }
        prev_a = Some(a);
        let b = d.cross(a).norm();
        let (c, r) = path[i];
        for k in 0..ring {
            let t = k as f32 / ring as f32 * 2.0 * PI;
            m.pos.push(c + a * (t.cos() * r) + b * (t.sin() * r * flat));
        }
    }
    let rg = ring as u32;
    for i in 0..n as u32 - 1 {
        for k in 0..rg {
            let (p, q) = (i * rg + k, i * rg + (k + 1) % rg);
            m.idx.extend_from_slice(&[p, q, q + rg, p, q + rg, p + rg]);
        }
    }
    // caps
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

/// Flip the whole shell when it faces inward.
fn orient(m: &mut Mesh) {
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

pub fn ball(c: V3, r: f32) -> Mesh {
    let path: Vec<(V3, f32)> = (0..=8)
        .map(|i| {
            let a = i as f32 / 8.0 * PI;
            (c + v3(0.0, 0.0, -r * a.cos()), r * a.sin())
        })
        .collect();
    tube(&path, 12, 1.0, Some(v3(0.0, 1.0, 0.0)))
}

/// A cone that bends: from `base` along `dir`, curling towards `curl` over its length.
pub fn horn(base: V3, dir: V3, curl: V3, len: f32, r: f32, ring: usize) -> Mesh {
    let path: Vec<(V3, f32)> = (0..=8)
        .map(|i| {
            let t = i as f32 / 8.0;
            (base + dir * (len * t) + curl * (len * t * t), r * (1.0 - t).powf(0.9))
        })
        .collect();
    tube(&path, ring, 1.0, None)
}

/// Eyes on both sides of the skull: one ball each, sunk a little into the surface.
pub fn eyes(body: &Body, c: V3, side: V3, r: f32) -> Mesh {
    let mut m = Mesh::default();
    for sx in [-1.0f32, 1.0] {
        if let Some(s) = body.surface(c, side * sx, 4.0 * r + 1.0) {
            m.append(&ball(s - side * (sx * 0.45 * r), r));
        }
    }
    m
}

/// Teeth along both sides of the mouth (upper row pointing down).
pub fn teeth(body: &Body, a: V3, b: V3, down: V3, side: V3, len: f32, n: usize) -> Mesh {
    let mut m = Mesh::default();
    for sx in [-1.0f32, 1.0] {
        for i in 0..n {
            let t = 0.12 + 0.8 * i as f32 / (n - 1).max(1) as f32;
            let c = a.lerp(b, t);
            let Some(s) = body.surface(c, side * sx, len * 30.0) else { continue };
            let l = len * (1.0 - 0.45 * t) * (0.85 + 0.3 * ((i * 7 % 5) as f32 / 4.0));
            let base = s - side * (sx * 0.25 * l) + down * (0.1 * l);
            m.append(&horn(base, (down * 0.95 - (b - a).norm() * 0.15).norm(), V3::ZERO, l, 0.28 * l, 6));
        }
    }
    m
}

/// A claw at a toe tip, curving down.
pub fn claw(tip: V3, dir: V3, r: f32) -> Mesh {
    let len = (r * 3.2).max(1e-3);
    let d = (dir + v3(0.0, -0.25, 0.0)).norm();
    horn(tip - dir * (0.6 * r), d, v3(0.0, -0.6, 0.0), len, r * 1.05, 8)
}

/// Spikes along the back ridge: (point on the axis, radius) samples, spike height per radius.
pub fn spikes(body: &Body, spine: &[(V3, f32, usize)], back: V3, height: f32) -> Mesh {
    let mut m = Mesh::default();
    let mut last: Option<V3> = None;
    for &(c, r, _) in spine {
        let h = height * r.max(0.02) * 0.8;
        if let Some(l) = last
            && (c - l).len() < h * 1.1
        {
            continue;
        }
        let Some(s) = body.surface(c, v3(0.0, 1.0, 0.0), r * 4.0 + 0.5) else { continue };
        let d = (v3(0.0, 1.0, 0.0) + back * 0.55).norm();
        let path: Vec<(V3, f32)> = (0..=5)
            .map(|i| (s - d * (0.25 * h) + d * (h * 1.25 * i as f32 / 5.0), 0.42 * h * (1.0 - i as f32 / 5.0)))
            .collect();
        m.append(&tube(&path, 8, 0.35, Some(back)));
        last = Some(c);
    }
    m
}

/// A hair crest on the top of the neck from the poll back to the withers, falling to one side.
pub fn mane(body: &Body, line: &[V3], width: f32) -> Mesh {
    let mut path = Vec::new();
    for (i, &c) in line.iter().enumerate() {
        let t = i as f32 / (line.len() - 1).max(1) as f32;
        let Some(s) = body.surface(c, v3(0.0, 1.0, 0.0), 2.0) else { continue };
        let r = width * (0.35 + 0.65 * (PI * t).sin().max(0.0).powf(0.4));
        let q = s + v3(0.25 * r, 0.25 * r, 0.0);
        if path.last().is_some_and(|l: &(V3, f32)| (l.0 - q).len() < 0.2 * r) {
            continue;
        }
        path.push((q, r));
    }
    tube(&path, 10, 0.45, Some(v3(0.0, 1.0, 0.0)))
}

/// A long hair tail hanging from the tail tip towards the ground.
pub fn tail_hair(top: V3, back: V3, len: f32, r: f32) -> Mesh {
    let path: Vec<(V3, f32)> = (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            // out over the dock, then falling nearly straight down
            let p = top + back * (len * 0.22 * (t * 2.2).min(1.0).sqrt()) + v3(0.0, -len * t.powf(1.3), 0.0);
            (p, r * (0.75 + 0.6 * (PI * t.min(0.8) / 0.8).sin().max(0.0)) * (1.0 - 0.55 * t))
        })
        .collect();
    tube(&path, 12, 0.8, None)
}

/// A thin closed sheet over the triangle (apex, e0, e1) with a sagging middle and a trailing
/// edge from e0 to e1 that curves in by `scallop` of its length.
pub fn membrane(apex: V3, e0: V3, e1: V3, scallop: f32, th: f32) -> Mesh {
    let (nu, nv) = (8usize, 8usize);
    let nrm = (e0 - apex).cross(e1 - apex).norm();
    let pull = (apex - e0.lerp(e1, 0.5)).norm();
    let edge_len = (e1 - e0).len();
    let at = |u: f32, v: f32| {
        let e = e0.lerp(e1, v) + pull * (scallop * edge_len * (PI * v).sin());
        apex + (e - apex) * u - nrm * (0.05 * (e - apex).len() * (PI * u).sin() * (PI * v).sin().max(0.3))
    };
    let mut m = Mesh::default();
    let id = |s: usize, i: usize, j: usize| (s * (nu + 1) * (nv + 1) + i * (nv + 1) + j) as u32;
    for s in 0..2 {
        let o = if s == 0 { th } else { -th };
        for i in 0..=nu {
            for j in 0..=nv {
                m.pos.push(at(i as f32 / nu as f32, j as f32 / nv as f32) + nrm * o);
            }
        }
    }
    // sides of the sheet
    for i in 0..nu {
        for j in 0..nv {
            let (a, b, c, d) = (id(0, i, j), id(0, i + 1, j), id(0, i + 1, j + 1), id(0, i, j + 1));
            m.idx.extend_from_slice(&[a, b, c, a, c, d]);
            let (a, b, c, d) = (id(1, i, j), id(1, i + 1, j), id(1, i + 1, j + 1), id(1, i, j + 1));
            m.idx.extend_from_slice(&[a, c, b, a, d, c]);
        }
    }
    // rim: v = 0 edge, u = 1 edge, v = 1 edge
    let mut rim: Vec<(usize, usize)> = (0..=nu).map(|i| (i, 0)).collect();
    rim.extend((1..=nv).map(|j| (nu, j)));
    rim.extend((0..nu).rev().map(|i| (i, nv)));
    for w in rim.windows(2) {
        let (p, q) = (w[0], w[1]);
        let (a, b) = (id(0, p.0, p.1), id(0, q.0, q.1));
        let (c, d) = (id(1, q.0, q.1), id(1, p.0, p.1));
        m.idx.extend_from_slice(&[a, d, c, a, c, b]);
    }
    // apex: all u = 0 points of one side coincide; close the last gap there
    let (a, b) = (id(0, 0, nv), id(0, 0, 0));
    let (c, d) = (id(1, 0, 0), id(1, 0, nv));
    m.idx.extend_from_slice(&[a, d, c, a, c, b]);
    orient(&mut m);
    normals(&mut m);
    m
}
