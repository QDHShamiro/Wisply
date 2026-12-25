//! The head the hair grows on (its shape and hairline), the knot of a bun and the strand texture of
//! a beard.

use super::bake::noise;
use super::hair::{normals, orient, smooth};
use crate::math::{V3, clamp01, v3};
use crate::mesh::Mesh;
use crate::tex::{Px, Tex};
use std::f32::consts::PI;

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

/// The frame of the head: a point inside the skull, the eyes and the two directions.
#[derive(Clone)]
pub(super) struct Skull {
    pub centre: V3,
    /// middle between the eyes
    pub eye: V3,
    pub fwd: V3,
    pub side: V3,
    /// head size against an adult head
    pub k: f32,
}

impl Skull {
    pub fn new(head: &[V3], eye: V3, fwd: V3, side: V3) -> Skull {
        let top = head.iter().map(|p| p.y).fold(eye.y + 0.02, f32::max);
        let k = ((top - eye.y) / 0.115).clamp(0.6, 1.4);
        let (mut z0, mut z1) = (f32::MAX, f32::MIN);
        for p in head.iter().filter(|p| p.y > eye.y) {
            let z = (*p - eye).dot(fwd);
            z0 = z0.min(z);
            z1 = z1.max(z);
        }
        let mid = if z0 <= z1 { (z0 + z1) * 0.5 } else { -0.08 };
        let centre = eye + fwd * mid + UP * (0.01 * k);
        Skull { centre, eye, fwd, side, k }
    }

    /// A point given relative to the eyes, in adult-head metres: side, up, front.
    pub fn rel(&self, x: f32, y: f32, z: f32) -> V3 {
        self.eye + self.side * (x * self.k) + UP * (y * self.k) + self.fwd * (z * self.k)
    }

    fn local(&self, p: V3) -> (f32, f32, f32) {
        let d = (p - self.eye) * (1.0 / self.k);
        (d.dot(self.side), d.y, d.dot(self.fwd))
    }

    /// Positive where hair grows (metres above the hairline), a little ragged. Only told apart
    /// between `low` and `high`; beyond them it may be the clean line.
    pub fn hairline(&self, p: V3, male: f32, low: f32, high: f32) -> f32 {
        const RAGGED: f32 = 0.0034;
        let line = self.line(p, male);
        if !(low - RAGGED..=high + RAGGED).contains(&line) {
            return line;
        }
        line + noise(p, 0.007, 11) * 0.0024 + noise(p, 0.0025, 12) * 0.0009
    }

    /// How far below its edge the hair still thins out: over a finger's width on the forehead, less
    /// at the nape, and hardly at all over the ears, which would turn dark.
    pub fn thinning(&self, p: V3) -> f32 {
        let (_, _, z) = self.local(p);
        (0.003 + 0.009 * smooth(-0.05, -0.012, z) + 0.005 * smooth(-0.112, -0.135, z)) * self.k
    }

    /// The same as a clean line.
    pub fn line(&self, p: V3, male: f32) -> f32 {
        let (x, y, z) = self.local(p);
        hairline(x, y, z, male) * self.k
    }
}

/// How far the temples of a person recede, as a share of a grown man's: old men more.
pub(super) fn recede(male: f32, age: f32) -> f32 {
    let t = clamp01((age - 45.0) / 30.0);
    male * (1.0 + 1.6 * t * t * (3.0 - 2.0 * t))
}

/// Height over the hairline of a point relative to the eyes (adult head).
fn hairline(x: f32, y: f32, z: f32, male: f32) -> f32 {
    let ax = x.abs();
    // an arch over the forehead that stays high at the temples; grown men recede a little there
    let front = if z < -0.008 {
        0.0 // not asked for so far back
    } else {
        0.052
            + 0.024 * (1.0 - (x / 0.064).powi(2)).max(0.0)
            + 0.011 * (-((ax - 0.056) / 0.016).powi(2)).exp()
            + 0.009 * male * (-((ax - 0.046) / 0.012).powi(2)).exp()
    };
    // from the nape forwards: below the ear, over the ear, the sideburn, up to the forehead
    let around = [
        (-0.200, -0.052),
        (-0.130, -0.050),
        (-0.116, -0.022),
        // over the ear: its upper part stays free
        (-0.104, 0.022),
        (-0.074, 0.026),
        (-0.064, -0.010),
        (-0.044, -0.008),
        (-0.030, 0.026),
        (-0.008, 0.042),
        (0.018, front),
    ];
    let mut line = front;
    if z < 0.018 {
        line = around[0].1;
        for w in around.windows(2) {
            if z >= w[0].0 {
                let t = clamp01((z - w[0].0) / (w[1].0 - w[0].0));
                line = w[0].1 + (w[1].1 - w[0].1) * t;
            }
        }
        // the ears are only at the sides
        let back = clamp01((0.058 - ax) / 0.02);
        if z < -0.02 {
            line += (-0.045 - line) * back;
        }
    }
    y - line
}

/// Deterministic value 0..1 for a lock number.
pub(super) fn rnd(k: usize, salt: u32) -> f32 {
    let h = (k as u32).wrapping_add(salt.wrapping_mul(7919)).wrapping_mul(2_654_435_761);
    ((h >> 16) as f32) / 65535.0
}

/// v by height below the crown, so that the strands of the texture hang.
pub(super) fn drop_uvs(m: &mut Mesh, top: f32, bottom: f32) {
    let span = (top - bottom).max(0.05);
    for (uv, p) in m.uv.iter_mut().zip(&m.pos) {
        uv[1] = 0.97 - clamp01((top - p.y) / span) * 0.94;
    }
}

/// A knot at the back of the head, strands running round it.
pub(super) fn knot(c: V3, r: f32) -> Mesh {
    let (nu, nv) = (18u32, 10u32);
    let mut m = Mesh::default();
    for j in 0..=nv {
        let th = PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = 2.0 * PI * i as f32 / nu as f32;
            // wound strands: a twisted ridge around the knot
            let bulge = 1.0 + 0.09 * (ph * 3.0 + th * 5.0).sin();
            let d = v3(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            m.pos.push(c + d * (r * bulge));
            m.uv.push([th / PI + 0.3 * i as f32 / nu as f32, 0.9 - 0.8 * i as f32 / nu as f32]);
        }
    }
    let w = nu + 1;
    for j in 0..nv {
        for i in 0..nu {
            let a = j * w + i;
            m.idx.extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
        }
    }
    orient(&mut m, &|_| c);
    normals(&mut m);
    m
}

const SIZE: usize = 256;

/// The strand texture: fine streaks from root (top row) to tip, two soft bands of shine, and grey
/// strands with age.
pub(super) fn texture(col: [f32; 3], grey: f32) -> Tex {
    let n = SIZE;
    let strand = |x: usize, r: usize, seed: u32| {
        let q = v3(x as f32 / 2.2, r as f32 / 70.0, 0.0);
        let wide = v3(x as f32 / 7.0, r as f32 / 130.0, 0.0);
        noise(q, 1.0, seed) * 0.6 + noise(wide, 1.0, seed + 1) * 0.55
    };
    let mut px = Px { base: Vec::with_capacity(n * n * 4), orm: Vec::new(), nrm: Vec::new(), emit: None };
    let lum = 0.3 * col[0] + 0.59 * col[1] + 0.11 * col[2];
    for r in 0..n {
        let s = r as f32 / (n - 1) as f32;
        for x in 0..n {
            let h = strand(x, r, 21);
            let slope = strand((x + 1) % n, r, 21) - h;
            let band =
                |at: f32, w: f32| (-((s - at + 0.05 * noise(v3(x as f32 / 9.0, 0.0, 0.0), 1.0, 33)) / w).powi(2)).exp();
            let shine = (band(0.24, 0.07) + 0.55 * band(0.62, 0.11)) * clamp01(0.55 + h);
            let greyed = clamp01((strand(x, r, 25) * 0.5 + 0.5 - (1.0 - grey)) * 6.0);
            let mut c = [0.0; 3];
            for k in 0..3 {
                let base = col[k] + (0.74 - col[k]) * greyed;
                let mut v = base * (1.0 + 0.34 * h);
                v += shine * (0.02 + 0.12 * lum + 0.07 * base);
                v *= 0.82 + 0.18 * clamp01(s * 6.0);
                c[k] = clamp01(v);
            }
            px.base.extend_from_slice(&[to8(c[0]), to8(c[1]), to8(c[2]), 255]);
            px.orm.extend_from_slice(&[to8(0.86 + 0.14 * clamp01(h + 0.5)), to8(0.66 - 0.08 * shine), 0]);
            let tn = v3((-slope * 1.4).clamp(-0.9, 0.9), 0.0, 1.0).norm();
            px.nrm.extend_from_slice(&[to8(tn.x * 0.5 + 0.5), 128, to8(tn.z * 0.5 + 0.5)]);
        }
    }
    Tex::new(n, false, px)
}

fn to8(x: f32) -> u8 {
    (clamp01(x) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hairline_is_higher_on_the_forehead_than_at_the_nape() {
        assert!(hairline(0.0, 0.08, 0.02, 0.0) > 0.0);
        assert!(hairline(0.0, 0.06, 0.02, 0.0) < 0.0);
        assert!(hairline(0.0, -0.02, -0.14, 0.0) > 0.0);
        // over the ear there is none, above it there is
        assert!(hairline(0.075, 0.0, -0.09, 0.0) < 0.0);
        assert!(hairline(0.075, 0.05, -0.09, 0.0) > 0.0);
        // the sideburn ends right in front of the ear, not beside the eye
        assert!(hairline(0.072, 0.005, -0.055, 0.0) > 0.0);
        assert!(hairline(0.066, 0.005, -0.02, 0.0) < 0.0);
    }

    #[test]
    fn the_strand_texture_streaks_along_the_hair() {
        let t = texture([0.3, 0.2, 0.1], 0.0);
        let px = t.px();
        let at = |x: usize, y: usize| px.base[(y * SIZE + x) * 4] as f32;
        let (mut across, mut along) = (0.0, 0.0);
        for y in 100..150 {
            for x in 0..200 {
                across += (at(x + 1, y) - at(x, y)).abs();
                along += (at(x, y + 1) - at(x, y)).abs();
            }
        }
        assert!(across > 3.0 * along, "{across} {along}");
    }
}
