//! Air: clouds in a slab of the sky, light shafts through it and height fog.
//! Everything is a closed formula of place and time, and the drift closes into a loop.

use super::raster::Cam;
use super::render::{Frame, Shadow, World, noise};
use super::{Clouds, Fog};
use crate::math::{V3, hash32, smoothstep, v3};
use crate::render::untone;
use rayon::prelude::*;
use std::f32::consts::TAU;

/// How far the air is followed where there is no surface, metres.
const FAR: f32 = 400.0;
const CLOUD_STEPS: usize = 30;
const SHAFT_STEPS: usize = 32;

fn lattice(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let h = hash32((x as u32).wrapping_mul(0x8da6_b343) ^ hash32((y as u32).wrapping_mul(0xd816_3841) ^ seed));
    (hash32(h ^ (z as u32).wrapping_mul(0xcb1a_b31f)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Value noise in three dimensions, 0..1.
fn noise3(p: V3, seed: u32) -> f32 {
    let (xf, yf, zf) = (p.x.floor(), p.y.floor(), p.z.floor());
    let (xi, yi, zi) = (xf as i32, yf as i32, zf as i32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty, tz) = (s(p.x - xf), s(p.y - yf), s(p.z - zf));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let at = |dx: i32, dy: i32, dz: i32| lattice(xi.wrapping_add(dx), yi.wrapping_add(dy), zi.wrapping_add(dz), seed);
    let low = mix(mix(at(0, 0, 0), at(1, 0, 0), tx), mix(at(0, 1, 0), at(1, 1, 0), tx), ty);
    let high = mix(mix(at(0, 0, 1), at(1, 0, 1), tx), mix(at(0, 1, 1), at(1, 1, 1), tx), ty);
    mix(low, high, tz)
}

/// How thick the cloud is at `p`, 0..1.
fn density(c: &Clouds, p: V3, drift: V3, octaves: u32) -> f32 {
    let h = (p.y - c.at) / c.thick;
    if !(0.0..=1.0).contains(&h) {
        return 0.0;
    }
    let mut q = (p + drift) * (1.0 / c.size);
    q.y *= 1.6;
    let (mut n, mut amp, mut sum) = (0.0, 0.55, 0.0);
    for o in 0..octaves {
        n += amp * noise3(q, c.seed.wrapping_add(o));
        sum += amp;
        amp *= 0.52;
        q = q * 2.13;
    }
    n /= sum;
    // flat undersides, rounded tops
    let shape = smoothstep(0.0, 0.18, h) * (1.0 - smoothstep(0.45, 1.0, h));
    let edge = 0.74 - 0.44 * c.cover.clamp(0.0, 1.0);
    smoothstep(edge, edge + 0.13, n * (0.55 + 0.45 * shape)) * shape.min(1.0)
}

/// The sky behind a still picture of a building: blue fading into haze, with the clouds a film
/// would have. Depends on the direction only, so every view of a scene shows the same sky.
pub(crate) fn backdrop(rd: V3, sun: V3) -> V3 {
    // mixed as displayed light and then taken back through the tone curve
    let haze = v3(0.60, 0.70, 0.82);
    let mut c = haze.lerp(v3(0.13, 0.30, 0.66), rd.y.max(0.0).sqrt());
    let clouds = Clouds { cover: 0.5, at: 300.0, thick: 90.0, size: 190.0, seed: 3 };
    if rd.y > 0.02 {
        let at = |share: f32| rd * ((clouds.at + clouds.thick * share) / rd.y);
        let (mut open, mut shade) = (1.0, 0.0);
        for share in [0.15, 0.35, 0.55, 0.75] {
            let p = at(share);
            let d = density(&clouds, p, V3::ZERO, 5);
            open *= 1.0 - 0.75 * d;
            shade += density(&clouds, p + sun * 40.0, V3::ZERO, 3);
        }
        // grey bellies where more cloud stands between here and the sun
        let white = v3(0.92, 0.91, 0.89).lerp(v3(0.50, 0.56, 0.66), (shade * 0.45).min(1.0));
        // clouds near the horizon drown in the haze
        c = c.lerp(white, (1.0 - open) * smoothstep(0.02, 0.2, rd.y));
    }
    v3(untone(c.x), untone(c.y), untone(c.z))
}

/// Light and remaining see-through of the clouds along a ray of at most `most` metres.
fn march(c: &Clouds, w: &World, eye: V3, rd: V3, most: f32, drift: V3, jitter: f32) -> (V3, f32) {
    let (lo, hi) = (c.at, c.at + c.thick);
    let (t0, t1) = if rd.y.abs() < 1e-4 {
        if eye.y < lo || eye.y > hi {
            return (V3::ZERO, 1.0);
        }
        (0.0, FAR)
    } else {
        let (a, b) = ((lo - eye.y) / rd.y, (hi - eye.y) / rd.y);
        (a.min(b).max(0.0), a.max(b))
    };
    let reach = c.size * 30.0;
    let t1 = t1.min(most).min(t0 + c.size * 5.0).min(reach);
    if t1 <= t0 || t1.is_nan() || t0.is_nan() {
        return (V3::ZERO, 1.0);
    }
    let ds = (t1 - t0) / CLOUD_STEPS as f32;
    let sigma = 9.0 / c.size;
    let sun = w.sun;
    let mu = rd.dot(sun);
    // bright rim towards the sun
    let g = 0.55f32;
    let phase = 0.55 + 0.3 * (1.0 - g * g) / (1.0 + g * g - 2.0 * g * mu).max(0.05).powf(1.5);
    let up = w.env.ambient(v3(0.0, 1.0, 0.0));
    let down = w.env.ambient(v3(0.0, -1.0, 0.0));
    let (mut col, mut through) = (V3::ZERO, 1.0f32);
    for i in 0..CLOUD_STEPS {
        let t = t0 + (i as f32 + jitter) * ds;
        let p = eye + rd * t;
        let fade = 1.0 - smoothstep(reach * 0.5, reach, t);
        let d = density(c, p, drift, 5) * fade;
        if d <= 0.002 {
            continue;
        }
        let mut above = 0.0;
        let step = c.thick * 0.13;
        for k in 0..4 {
            above += density(c, p + sun * (step * (k as f32 + 0.7) * (1.0 + 0.4 * k as f32)), drift, 3)
                * step
                * (1.0 + 0.4 * k as f32);
        }
        let h = ((p.y - lo) / c.thick).clamp(0.0, 1.0);
        let direct = w.sun_col * ((-above * sigma).exp() * 0.75 + (-above * sigma * 0.25).exp() * 0.25) * phase;
        let light = direct + down.lerp(up, h) * (0.45 + 0.4 * h);
        let a = 1.0 - (-d * sigma * ds).exp();
        col += light * (through * a);
        through *= 1.0 - a;
        if through < 0.02 {
            through = 0.0;
            break;
        }
    }
    (col, through)
}

/// Bring a half-size layer (light, see-through) onto the picture, along the depth edges.
fn lay(f: &mut Frame, half: &[(V3, f32, f32)], hw: usize, hh: usize) {
    let z = &f.z;
    let w = f.w;
    f.rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let zc = z[y * w + x].min(FAR);
            let gx = (x as f32 * 0.5 - 0.25).clamp(0.0, hw as f32 - 1.0);
            let gy = (y as f32 * 0.5 - 0.25).clamp(0.0, hh as f32 - 1.0);
            let (x0, y0) = (gx as usize, gy as usize);
            let (tx, ty) = (gx - x0 as f32, gy - y0 as f32);
            let (mut col, mut through, mut total) = (V3::ZERO, 0.0, 0.0);
            for (dx, dy, k) in
                [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)]
            {
                let s = half[(y0 + dy).min(hh - 1) * hw + (x0 + dx).min(hw - 1)];
                let near = (k + 0.02) / (1.0 + (s.2 - zc).abs() / (0.03 * zc + 0.05));
                col += s.0 * near;
                through += s.1 * near;
                total += near;
            }
            *out = *out * (through / total) + col * (1.0 / total);
        }
    });
}

/// The half-size layer of a picture: `at(ray, metres, jitter)` for every second pixel.
fn half_layer(
    f: &Frame,
    cam: &Cam,
    at: impl Fn(V3, f32, f32) -> (V3, f32) + Sync,
) -> (Vec<(V3, f32, f32)>, usize, usize) {
    let (hw, hh) = (f.w.div_ceil(2), f.h.div_ceil(2));
    let size = (f.w as f32, f.h as f32);
    let layer = (0..hw * hh)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % hw, i / hw);
            let (px, py) = ((x * 2 + 1).min(f.w - 1), (y * 2 + 1).min(f.h - 1));
            let z = f.z[py * f.w + px];
            let rd = cam.ray(px as f32, py as f32, size.0, size.1);
            let metres = if z.is_finite() { z / rd.dot(cam.fwd).max(0.05) } else { FAR * 4.0 };
            let (col, through) = at(rd, metres, noise(x, y));
            (col, through, z.min(FAR))
        })
        .collect();
    (layer, hw, hh)
}

/// Draw the clouds into the picture, behind whatever is nearer than they are.
pub fn clouds(w: &World, c: &Clouds, cam: &Cam, t: f32, total: f32, f: &mut Frame) {
    let (s, co) = (TAU * (t / total.max(0.1)).fract()).sin_cos();
    let drift = v3(co, 0.0, s) * (c.size * 0.04);
    let (half, hw, hh) = half_layer(f, cam, |rd, metres, jitter| march(c, w, cam.eye, rd, metres, drift, jitter));
    lay(f, &half, hw, hh);
}

/// Shafts of sunlight in the air: the light that the air between the eye and each surface catches.
pub fn rays(w: &World, sh: &Shadow, cam: &Cam, strength: f32, f: &mut Frame) {
    if w.sun_col.max_elem() <= 0.0 {
        return;
    }
    let reach = (w.bounds.size().len() * 2.5).clamp(4.0, FAR);
    // the same look in a small and in a wide scene
    let per_metre = strength * 0.9 / reach;
    let mu = cam.fwd.dot(w.sun).clamp(-1.0, 1.0);
    let (half, hw, hh) = half_layer(f, cam, |rd, metres, jitter| {
        let far = metres.min(reach);
        let ds = far / SHAFT_STEPS as f32;
        let lit = (0..SHAFT_STEPS).filter(|&i| sh.open(cam.eye + rd * ((i as f32 + jitter) * ds))).count();
        let towards = rd.dot(w.sun).max(0.0);
        let phase = 0.35 + 1.1 * towards.powi(6) + 0.25 * mu.max(0.0);
        (w.sun_col * (lit as f32 * ds * per_metre * phase * 0.35), 1.0)
    });
    lay(f, &half, hw, hh);
}

/// Height fog: the light that is lost and gained over the way to every pixel.
pub struct Haze {
    density: f32,
    fall: f32,
    base: f32,
    color: V3,
    glow: V3,
    sun: V3,
}

impl Haze {
    pub fn new(fog: &Fog, w: &World, cam: &Cam) -> Haze {
        let flat = v3(cam.fwd.x, 0.0, cam.fwd.z);
        let ahead = if flat.len() > 1e-4 { flat.norm() } else { v3(0.0, 0.0, -1.0) };
        let horizon = if w.env.rig.is_some() {
            w.env.ambient(v3(0.0, 1.0, 0.0)) * 0.5
        } else {
            w.env.background((ahead + v3(0.0, 0.08, 0.0)).norm())
        };
        let color = match fog.color {
            Some(c) => {
                let l = |v: f32| crate::material::srgb_to_lin(v);
                let lit = w.env.ambient(v3(0.0, 1.0, 0.0)) + w.sun_col * 0.25;
                v3(l(c[0]), l(c[1]), l(c[2])).mul(lit)
            }
            None => horizon,
        };
        Haze {
            density: fog.density,
            fall: (fog.height / 3.0f32.ln()).max(0.01),
            base: fog.base,
            color,
            glow: w.sun_col * 0.18,
            sun: w.sun,
        }
    }

    /// Share of the light that gets through `metres` from `eye` along `rd`.
    pub fn through(&self, eye: V3, rd: V3, metres: f32) -> f32 {
        let at = self.density * (-(eye.y - self.base) / self.fall).clamp(-30.0, 3.0).exp();
        let climb = rd.y / self.fall;
        let tau = if climb.abs() < 1e-4 {
            at * metres
        } else {
            at * (1.0 - (-metres * climb).clamp(-30.0, 30.0).exp()) / climb
        };
        (-tau.max(0.0)).exp()
    }

    /// The colour of the air towards `rd`, warmer near the sun.
    pub fn colour(&self, rd: V3) -> V3 {
        self.color + self.glow * rd.dot(self.sun).max(0.0).powi(8)
    }

    pub fn apply(&self, cam: &Cam, f: &mut Frame) {
        let size = (f.w as f32, f.h as f32);
        let width = f.w;
        let z = &f.z;
        f.rgb.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let rd = cam.ray(x as f32 + 0.5, y as f32 + 0.5, size.0, size.1);
                let zz = z[y * width + x];
                let metres = if zz.is_finite() { zz / rd.dot(cam.fwd).max(0.05) } else { FAR };
                let k = self.through(cam.eye, rd, metres);
                *out = self.colour(rd).lerp(*out, k);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_through_a_way_is_the_integral_of_its_density() {
        let h = Haze { density: 0.05, fall: 4.0, base: 0.0, color: V3::ZERO, glow: V3::ZERO, sun: V3::ZERO };
        let (eye, rd, far) = (v3(0.0, 2.0, 0.0), v3(0.6, 0.8, 0.0), 30.0);
        let n = 20_000;
        let ds = far / n as f32;
        let tau: f32 = (0..n).map(|i| 0.05 * (-(eye.y + rd.y * (i as f32 + 0.5) * ds) / 4.0).exp() * ds).sum();
        assert!((h.through(eye, rd, far) - (-tau).exp()).abs() < 1e-3);
        assert!((h.through(eye, v3(1.0, 0.0, 0.0), 10.0) - (-0.5 * (-0.5f32).exp()).exp()).abs() < 1e-5);
    }

    #[test]
    fn noise_stays_in_its_range() {
        for i in 0..2000 {
            let n = noise3(v3(i as f32 * 0.37 - 300.0, i as f32 * 0.11, -(i as f32) * 0.53), 7);
            assert!((0.0..=1.0).contains(&n), "{n}");
        }
    }
}
