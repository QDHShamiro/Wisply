//! Moving water: waves that close into a loop, pool, river and waterfall meshes, and the pass
//! that draws them over the solid picture with reflection, depth colour and foam.

use super::geo::{Kind, Pose};
use super::raster::{Buffer, Cam, NONE};
use super::render::{self, Frame, Shadow, World, hit, noise, screen_tris, sky};
use super::{Fall, Water};
use crate::math::{V3, hash32, smoothstep, v3};
use rayon::prelude::*;
use std::f32::consts::TAU;

/// Most grid cells of one surface.
const MAX_CELLS: usize = 26_000;

fn rand(seed: u32, i: u32) -> f32 {
    (hash32(seed.wrapping_mul(0x9e37_79b9) ^ i) >> 8) as f32 / (1u32 << 24) as f32
}

#[derive(Clone, Copy)]
struct Wave {
    ku: f32,
    kv: f32,
    amp: f32,
    /// whole cycles in one loop
    cycles: f32,
    phase: f32,
}

/// The waves of one surface: a sum of sines. `u`, `v` are x and z for a pool, and along and
/// across the stream for a river.
pub struct Waves {
    waves: Vec<Wave>,
    /// length of the longest wave
    len: f32,
    /// waves only for the light, too small for the mesh
    ripples: Vec<Wave>,
    period: f32,
    /// river: points of the way and metres to each
    path: Vec<(V3, f32)>,
    /// how far the model was moved from where the water was written
    pub offset: V3,
}

impl Waves {
    pub fn new(w: &Water, total: f32) -> Waves {
        // the loop of the water fits a whole number of times into the film
        let period =
            if w.secs > 0.0 && total > 0.0 { total / (total / w.secs).round().max(1.0) } else { total.max(0.5) };
        let river = !w.path.is_empty();
        let base = if river { 0.0 } else { w.wind.to_radians() };
        let make = |i: u32, len: f32, amp: f32, spread: f32| {
            // a river's u runs along the stream, a pool's wind 0 blows to +z
            let a = base + (rand(w.seed, i) - 0.5) * spread;
            let k = TAU / len.max(0.02);
            let (du, dv) = if river { (a.cos(), a.sin()) } else { (a.sin(), a.cos()) };
            let omega = (9.81 * k).sqrt();
            let mut cycles = (omega * period / TAU).round().max(1.0);
            if river {
                cycles += (k * du * w.flow * period / TAU).round();
            }
            Wave { ku: du * k, kv: dv * k, amp, cycles, phase: rand(w.seed, i + 100) * TAU }
        };
        let shares = [1.0f32, 0.71, 0.53, 0.37, 0.26, 0.19];
        let sum: f32 = shares.iter().sum();
        let waves = shares
            .iter()
            .enumerate()
            .map(|(i, s)| make(i as u32, w.len * s, w.wave * s / sum, if river { 1.4 } else { 2.2 }))
            .collect();
        let ripples = [0.17f32, 0.13, 0.101, 0.079, 0.061, 0.047, 0.036]
            .iter()
            .enumerate()
            .map(|(i, s)| make(20 + i as u32, w.len * s, w.wave * s * 0.34, TAU))
            .collect();
        let mut path = Vec::new();
        let mut at = 0.0;
        for (i, p) in w.path.iter().enumerate() {
            if i > 0 {
                at += (*p - w.path[i - 1]).len();
            }
            path.push((*p, at));
        }
        Waves { waves, ripples, len: w.len, period, path, offset: V3::ZERO }
    }

    /// The nearest place of the stream: metres along, metres across, direction.
    fn stream(&self, x: f32, z: f32) -> (f32, f32, f32, f32) {
        let mut best = (f32::MAX, 0.0, 0.0, 1.0, 0.0);
        for s in self.path.windows(2) {
            let (a, b) = (s[0].0, s[1].0);
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let l2 = dx * dx + dz * dz;
            if l2 < 1e-9 {
                continue;
            }
            let t = (((x - a.x) * dx + (z - a.z) * dz) / l2).clamp(0.0, 1.0);
            let (ex, ez) = (x - a.x - dx * t, z - a.z - dz * t);
            let d = ex * ex + ez * ez;
            if d < best.0 {
                let l = l2.sqrt();
                let (tx, tz) = (dx / l, dz / l);
                best = (d, s[0].1 + (s[1].1 - s[0].1) * t, (x - a.x) * -tz + (z - a.z) * tx, tx, tz);
            }
        }
        (best.1, best.2, best.3, best.4)
    }

    fn sum(set: &[Wave], u: f32, v: f32, turn: f32) -> (f32, f32, f32) {
        let (mut h, mut du, mut dv) = (0.0, 0.0, 0.0);
        for w in set {
            let a = w.ku * u + w.kv * v - w.cycles * turn + w.phase;
            let (s, c) = a.sin_cos();
            // a little sharper crests than a plain sine
            let c2 = (2.0 * a).cos();
            h += w.amp * (s - 0.15 * c2);
            let d = w.amp * (c + 0.3 * (2.0 * a).sin());
            du += d * w.ku;
            dv += d * w.kv;
        }
        (h, du, dv)
    }

    /// Height and slope in x and z at second `t`; `fine` adds the ripples of the light.
    pub fn at(&self, x: f32, z: f32, t: f32, fine: bool) -> (f32, f32, f32) {
        let (x, z) = (x - self.offset.x, z - self.offset.z);
        let turn = TAU * (t / self.period).fract();
        let (u, v, frame) = if self.path.is_empty() {
            (x, z, None)
        } else {
            let (s, c, tx, tz) = self.stream(x, z);
            (s, c, Some((tx, tz)))
        };
        let (mut h, mut du, mut dv) = Self::sum(&self.waves, u, v, turn);
        if fine {
            // straight ripples across each other look woven: they are bent, and gusts leave calm patches
            let soft = |cell: f32, seed: u32| foam_noise(x, z, 0.0, self.len * cell, seed);
            let (bu, bv) = ((soft(0.45, 71) - 0.5) * self.len * 0.4, (soft(0.45, 72) - 0.5) * self.len * 0.4);
            let gust = 0.25 + 1.5 * smoothstep(0.25, 0.8, soft(2.6, 73));
            let r = Self::sum(&self.ripples, u + bu, v + bv, turn);
            (h, du, dv) = (h + r.0 * gust, du + r.1 * gust, dv + r.2 * gust);
        }
        match frame {
            Some((tx, tz)) => (h, du * tx - dv * tz, du * tz + dv * tx),
            None => (h, du, dv),
        }
    }
}

/// A grid as positions and triangles, facing up.
fn grid(nx: usize, nz: usize, f: impl Fn(f32, f32) -> V3) -> (Vec<V3>, Vec<[u32; 3]>) {
    let mut pos = Vec::with_capacity((nx + 1) * (nz + 1));
    for j in 0..=nz {
        for i in 0..=nx {
            pos.push(f(i as f32 / nx as f32, j as f32 / nz as f32));
        }
    }
    let mut tri = Vec::with_capacity(nx * nz * 2);
    let at = |i: usize, j: usize| (j * (nx + 1) + i) as u32;
    for j in 0..nz {
        for i in 0..nx {
            tri.push([at(i, j), at(i, j + 1), at(i + 1, j + 1)]);
            tri.push([at(i, j), at(i + 1, j + 1), at(i + 1, j)]);
        }
    }
    (pos, tri)
}

fn cells(a: f32, b: f32, step: f32) -> (usize, usize) {
    let mut step = step.max(a.max(b) / 200.0);
    loop {
        let n = ((a / step).ceil().max(1.0) as usize, (b / step).ceil().max(1.0) as usize);
        if n.0 * n.1 <= MAX_CELLS {
            return n;
        }
        step *= 1.15;
    }
}

/// The surface of a pool at second 0, in the coordinates of `w`.
pub fn pool_mesh(w: &Water) -> (Vec<V3>, Vec<[u32; 3]>) {
    let waves = Waves::new(w, 1.0);
    let (nx, nz) = cells(w.size[0], w.size[1], w.len / 7.0);
    grid(nx, nz, |u, v| {
        let p = w.center + v3((u - 0.5) * w.size[0], 0.0, (v - 0.5) * w.size[1]);
        p + v3(0.0, waves.at(p.x, p.z, 0.0, false).0, 0.0)
    })
}

/// The points of a river, smoothed.
pub fn smooth_path(points: &[V3]) -> Vec<V3> {
    if points.len() < 2 { points.to_vec() } else { super::motion::through(points, false, 6) }
}

/// The surface of a river at second 0; `w.path` is already smooth.
pub fn river_mesh(w: &Water) -> (Vec<V3>, Vec<[u32; 3]>) {
    let waves = Waves::new(w, 1.0);
    let length: f32 = w.path.windows(2).map(|s| (s[1] - s[0]).len()).sum();
    let step = (w.len / 5.0).max(w.width / 24.0);
    let (nx, nz) = cells(w.width, length, step);
    let at = |share: f32| {
        let mut left = share * length;
        let mut last = (w.path[0], v3(0.0, 0.0, 1.0));
        for s in w.path.windows(2) {
            let l = (s[1] - s[0]).len();
            if l < 1e-6 {
                continue;
            }
            let dir = (s[1] - s[0]) * (1.0 / l);
            last = (s[1], dir);
            if left <= l {
                return (s[0] + dir * left, dir);
            }
            left -= l;
        }
        last
    };
    grid(nx, nz, |u, v| {
        let (c, dir) = at(v);
        let side = v3(dir.z, 0.0, -dir.x);
        let side = if side.len() > 1e-6 { side.norm() } else { v3(1.0, 0.0, 0.0) };
        let p = c + side * ((u - 0.5) * w.width);
        p + v3(0.0, waves.at(p.x, p.z, 0.0, false).0, 0.0)
    })
}

/// The falling sheet.
pub fn fall_mesh(f: &Fall) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (nx, ny) = cells(f.w, f.h, (f.w.max(f.h) / 36.0).max(0.02));
    grid(nx.max(8), ny.max(20), |u, v| {
        let ripple = (u * 23.0 + rand(f.seed, 3) * TAU).sin() * 0.015 * f.w.min(2.0) * v;
        f.point(u - 0.5, v) + f.front() * ripple
    })
}

/// Value noise on a lattice whose second axis repeats after `period` cells.
fn loop_noise(x: f32, y: f32, period: u32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (tx, ty) = (x - xi, y - yi);
    let (tx, ty) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let p = period.max(1) as i64;
    let v = |dx: i64, dy: i64| {
        let a = (xi as i64 + dx) as u32;
        let b = (yi as i64 + dy).rem_euclid(p) as u32;
        rand(seed, a.wrapping_mul(0x0450_9f3b) ^ hash32(b))
    };
    let top = v(0, 0) + (v(1, 0) - v(0, 0)) * tx;
    let low = v(0, 1) + (v(1, 1) - v(0, 1)) * tx;
    top + (low - top) * ty
}

/// Foam flecks over a water surface, drifting in a small circle so that they loop.
fn foam_noise(x: f32, z: f32, turn: f32, size: f32, seed: u32) -> f32 {
    let (s, c) = turn.sin_cos();
    let at = |scale: f32, way: f32, k: u32| {
        loop_noise(x / scale + c * way + 40.0, z / scale + s * way + 40.0, 1 << 20, seed ^ k)
    };
    at(size, 0.7, 1) * 0.65 + at(size * 0.37, -1.1, 2) * 0.35
}

/// Thin bright webs between drifting cells, the pattern real foam breaks up into; 0..1.
fn lace(x: f32, z: f32, turn: f32, size: f32, seed: u32) -> f32 {
    let (x, z) = (x / size.max(1e-3), z / size.max(1e-3));
    let (xi, zi) = (x.floor() as i32, z.floor() as i32);
    let (mut near, mut next) = (9.0f32, 9.0f32);
    for j in -1..=1 {
        for i in -1..=1 {
            let (a, b) = (xi.wrapping_add(i), zi.wrapping_add(j));
            let id = (a as u32).wrapping_mul(0x0450_9f3b) ^ hash32(b as u32);
            let (s, c) = (turn + rand(seed, id) * TAU).sin_cos();
            let px = a as f32 + 0.15 + 0.7 * rand(seed ^ 5, id) + 0.14 * c;
            let pz = b as f32 + 0.15 + 0.7 * rand(seed ^ 9, id) + 0.14 * s;
            let d = (px - x).powi(2) + (pz - z).powi(2);
            if d < near {
                (near, next) = (d, near);
            } else if d < next {
                next = d;
            }
        }
    }
    1.0 - smoothstep(0.02, 0.32, next.sqrt() - near.sqrt())
}

/// What the water passes need besides the world.
pub struct Pass<'a> {
    pub water: &'a [Water],
    pub falls: &'a [Fall],
    pub waves: &'a [Waves],
    /// height of the flat bed of each water
    pub beds: &'a [Option<f32>],
    pub t: f32,
    pub total: f32,
}

/// The camera seen in the water plane at height `level`.
pub fn mirrored(c: &Cam, level: f32) -> Cam {
    let flip = |v: V3| v3(v.x, -v.y, v.z);
    Cam {
        eye: v3(c.eye.x, 2.0 * level - c.eye.y, c.eye.z),
        fwd: flip(c.fwd),
        right: flip(c.right),
        up: flip(c.up),
        ..*c
    }
}

/// The height of the biggest water surface, the one that mirrors.
pub fn level(water: &[Water]) -> Option<f32> {
    let area = |w: &Water| {
        if w.path.is_empty() {
            w.size[0] * w.size[1]
        } else {
            w.path.windows(2).map(|s| (s[1] - s[0]).len()).sum::<f32>() * w.width
        }
    };
    let w = water.iter().max_by(|a, b| area(a).total_cmp(&area(b)))?;
    Some(if w.path.is_empty() { w.center.y } else { w.path.iter().map(|p| p.y).sum::<f32>() / w.path.len() as f32 })
}

fn bilinear(f: &Frame, x: f32, y: f32) -> V3 {
    let x = (x - 0.5).clamp(0.0, f.w as f32 - 1.0);
    let y = (y - 0.5).clamp(0.0, f.h as f32 - 1.0);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(f.w - 1), (y0 + 1).min(f.h - 1));
    let (tx, ty) = (x - x0 as f32, y - y0 as f32);
    let p = |x: usize, y: usize| f.rgb[y * f.w + x];
    p(x0, y0).lerp(p(x1, y0), tx).lerp(p(x0, y1).lerp(p(x1, y1), tx), ty)
}

fn srgb(c: [f32; 3]) -> V3 {
    let l = |v: f32| crate::material::srgb_to_lin(v);
    v3(l(c[0]), l(c[1]), l(c[2]))
}

/// Samples per pixel along one side for the edges of water.
const SS: usize = 2;

/// Draw water and falling sheets over the solid picture. `mirror` is the half-size picture from
/// [`mirrored`], `before` the camera when the shutter opened.
pub fn draw(
    w: &World,
    p: &Pass,
    cam: &Cam,
    before: &Cam,
    pose: &Pose,
    sh: &Shadow,
    mirror: Option<&Frame>,
    f: &mut Frame,
) {
    let view: Vec<V3> = pose.pos.par_iter().map(|q| cam.view(*q)).collect();
    let (sw, sh_) = (f.w * SS, f.h * SS);
    let wet = screen_tris(w.geo, cam, &view, sw as f32, sh_ as f32, |_, k| matches!(k, Kind::Water(_)));
    if !wet.is_empty() {
        let buf = Buffer::fill(&wet, sw, sh_);
        let under = Frame { w: f.w, h: f.h, rgb: f.rgb.clone(), z: f.z.clone(), vel: Vec::new() };
        let size = (f.w as f32, f.h as f32);
        let width = f.w;
        f.rgb
            .par_chunks_mut(width)
            .zip(f.z.par_chunks_mut(width))
            .zip(f.vel.par_chunks_mut(width))
            .enumerate()
            .for_each(|(y, ((row, zrow), vrow))| {
                for x in 0..width {
                    let mut count = 0;
                    let mut first = None;
                    for (i, j) in [(0, 0), (1, 1), (1, 0), (0, 1)] {
                        let (sx, sy) = (x * SS + i, y * SS + j);
                        let (iz, id) = buf.get(sx, sy);
                        if id != NONE && 1.0 / iz < zrow[x] {
                            count += 1;
                            first.get_or_insert((sx, sy, iz, id));
                        }
                    }
                    let Some((sx, sy, iz, id)) = first else { continue };
                    let tri = &wet[id as usize];
                    let h = hit(w.geo, pose, tri.src, tri.source(sx as f32 + 0.5, sy as f32 + 0.5));
                    let Kind::Water(wi) = w.geo.kind[tri.src as usize] else { continue };
                    let (wi, z) = (wi as usize, 1.0 / iz);
                    let c = surface_colour(w, p, wi, cam, h.p, z, (x, y), size, &under, mirror, sh);
                    row[x] = row[x].lerp(c, count as f32 / (SS * SS) as f32);
                    if count >= 2 {
                        zrow[x] = z;
                        // water only moves with the camera; its waves are too small to blur
                        let b = before.view(h.p);
                        if b.z > before.near {
                            let (ax, ay) = cam.screen(cam.view(h.p), size.0, size.1);
                            let (bx, by) = before.screen(b, size.0, size.1);
                            vrow[x] = [ax - bx, ay - by];
                        }
                    }
                }
            });
    }
    falls(w, p, cam, pose, sh, &view, f);
}

#[allow(clippy::too_many_arguments)]
fn surface_colour(
    w: &World,
    p: &Pass,
    wi: usize,
    cam: &Cam,
    at: V3,
    z: f32,
    px: (usize, usize),
    size: (f32, f32),
    under: &Frame,
    mirror: Option<&Frame>,
    sh: &Shadow,
) -> V3 {
    let water = &p.water[wi];
    let waves = &p.waves[wi];
    let (x, y) = (px.0 as f32 + 0.5, px.1 as f32 + 0.5);
    let ray = (at - cam.eye).norm();
    let dist = (at - cam.eye).len();
    let (_, mut dx, mut dz) = waves.at(at.x, at.z, p.t, true);
    // far ripples are smaller than a pixel and would only glitter
    let calm = 1.0 / (1.0 + dist / (water.len * 30.0));
    dx *= calm;
    dz *= calm;
    let mut n = v3(-dx, 1.0, -dz).norm();
    if ray.y > 0.0 {
        n = n * -1.0;
    }
    let up = v3(0.0, 1.0, 0.0);
    let turn = noise(px.0, px.1);
    let lit = sh.lit(at, up, turn);

    // what is under: the bent look at the solid picture
    let bend = |k: f32| {
        let s = (size.1 * k / z.max(1.0)).min(size.1 * 0.04);
        (x + n.x * s, y + n.z * s)
    };
    let cos = ray.dot(cam.fwd).max(0.05);
    let thick = |zb: f32| if zb.is_finite() { ((zb - z) / cos).max(0.0) } else { 1e3 };
    let (mut bx, mut by) = bend(0.12);
    let index = |x: f32, y: f32| (y.clamp(0.0, size.1 - 1.0) as usize) * under.w + x.clamp(0.0, size.0 - 1.0) as usize;
    if under.z[index(bx, by)] < z {
        (bx, by) = (x, y);
    }
    let path = thick(under.z[index(bx, by)]);
    let behind = bilinear(under, bx, by);
    let amb = w.env.ambient(up);
    let glow = amb + w.sun_col * (w.sun.y.max(0.0) * lit);
    let deep = srgb(water.deep).mul(glow);
    let shallow = srgb(water.color);
    let clear = (-path * 0.55).exp();
    // red is lost first
    let through = v3(clear.powf(1.6), clear.powf(0.85), clear.powf(0.7));
    let tinted = behind.mul(through).mul(V3::splat(1.0).lerp(shallow, 0.35));
    let body = tinted + deep.mul(V3::splat(1.0) - through);

    // a little above the true value: dark water reads as water by what it mirrors
    let cosv = (-ray).dot(n).clamp(0.0, 1.0);
    let fres = 0.07 + 0.93 * (1.0 - cosv).powi(4);
    let mut r = ray - n * (2.0 * ray.dot(n));
    if r.y < 0.02 {
        r = v3(r.x, 0.02, r.z).norm();
    }
    let refl = match mirror {
        Some(m) if (at.y - level(p.water).unwrap_or(at.y)).abs() < 0.3 + water.wave * 2.0 => {
            let (mx, my) = bend(0.5);
            bilinear(m, mx * m.w as f32 / size.0, my * m.h as f32 / size.1)
        }
        _ => sky(w, r),
    };
    let mut c = body.lerp(refl, fres.clamp(0.0, 1.0));
    let glint = r.dot(w.sun).max(0.0).powf(350.0) * 12.0 * fres.max(0.04) * lit;
    c += w.sun_col * glint;

    // foam where something stands in the water, and where a fall hits it
    let vertical = path * (-ray.y).max(0.05);
    let phase = TAU * (p.t / p.total.max(0.1)).fract();
    let mut foam = 0.0f32;
    let fleck = foam_noise(at.x, at.z, phase, (water.foam * 1.6).max(0.08), water.seed);
    // in a shallow pool the bed is everywhere near the surface and must not count as a shore
    // (far away the seen depth is off by more than a centimetre: the lower third of the water counts as bed)
    let bed = p.beds.get(wi).copied().flatten().map_or(f32::MIN, |b| b + ((at.y - b) * 0.35).max(0.012));
    let on_bed = at.y - vertical < w.ground.map_or(f32::MIN, |floor| floor + 0.004).max(bed);
    let shore = water.foam * 1.6;
    if water.foam > 0.0 && vertical < shore && !on_bed {
        let edge = 1.0 - smoothstep(shore * 0.15, shore, vertical);
        let web = lace(at.x, at.z, phase, water.foam * 0.8, water.seed);
        foam = edge * (smoothstep(0.55, 0.85, fleck) * 0.7 + web * 0.45);
    }
    for fall in p.falls {
        let foot = fall.foot + fall.front() * 0.05;
        let side = v3(fall.front().z, 0.0, -fall.front().x);
        let d = at - foot;
        let along = d.dot(side).abs() - fall.w * 0.45;
        let away = d.dot(fall.front());
        let from = (along.max(0.0).powi(2) + away.powi(2)).sqrt();
        let reach = 0.15 + fall.h * 0.08 + fall.w * 0.2;
        if from < reach * 1.6 && (at.y - fall.foot.y).abs() < 0.6 {
            let churn = foam_noise(at.x, at.z, phase * 3.0, reach * 0.14, fall.seed);
            let k = 1.0 - smoothstep(reach * 0.1, reach * 1.6, from);
            // solid only where the water hits, further out it tears into webs
            let core = smoothstep(0.82, 1.0, k + (churn - 0.5) * 0.35) * (0.5 + 0.5 * churn);
            // bent by noise, or the cells show as a honeycomb
            let bend = |seed: u32| (foam_noise(at.x, at.z, phase, reach * 0.3, seed) - 0.5) * reach * 0.45;
            let (wx, wz) = (at.x + bend(fall.seed ^ 31), at.z + bend(fall.seed ^ 57));
            let cell = (reach * 0.14).max(0.03);
            let web = lace(wx, wz, phase * 2.0, cell, fall.seed) * 0.6
                + lace(wx, wz, -phase * 2.0, cell * 0.55, fall.seed ^ 3) * 0.4;
            let torn = web * smoothstep(0.05, 0.7, k) * smoothstep(0.3, 0.7, churn + k * 0.3);
            foam = foam.max(core.max(torn * 0.7));
        }
    }
    if foam > 0.0 {
        let white = (amb + w.sun_col * (w.sun.y.max(0.0) * lit)) * 0.55;
        c = c.lerp(white, (foam * 0.85).min(1.0));
    }
    // the shore fades in, so the edge is not a hard line
    let soft = smoothstep(0.0, (water.foam * 0.3).max(0.01), vertical);
    bilinear(under, x, y).lerp(c, soft.max(foam))
}

/// The falling sheets: streaks that run down and close into a loop.
fn falls(w: &World, p: &Pass, cam: &Cam, pose: &Pose, sh: &Shadow, view: &[V3], f: &mut Frame) {
    let tris = screen_tris(w.geo, cam, view, (f.w * SS) as f32, (f.h * SS) as f32, |_, k| matches!(k, Kind::Fall(_)));
    if tris.is_empty() {
        return;
    }
    let buf = Buffer::fill(&tris, f.w * SS, f.h * SS);
    let width = f.w;
    f.rgb.par_chunks_mut(width).zip(f.z.par_chunks_mut(width)).enumerate().for_each(|(y, (row, zrow))| {
        for x in 0..width {
            let mut count = 0;
            let mut first = None;
            for (i, j) in [(0, 0), (1, 1), (1, 0), (0, 1)] {
                let (sx, sy) = (x * SS + i, y * SS + j);
                let (iz, id) = buf.get(sx, sy);
                if id != NONE && 1.0 / iz < zrow[x] {
                    count += 1;
                    first.get_or_insert((sx, sy, iz, id));
                }
            }
            let Some((sx, sy, iz, id)) = first else { continue };
            let tri = &tris[id as usize];
            let h = hit(w.geo, pose, tri.src, tri.source(sx as f32 + 0.5, sy as f32 + 0.5));
            let Kind::Fall(fi) = w.geo.kind[tri.src as usize] else { continue };
            let fall = &p.falls[fi as usize];
            // where on the sheet: d is the time of the fall, s runs across
            let d = (1.0 - (h.p.y - fall.foot.y) / fall.h.max(0.01)).clamp(0.0, 1.0).sqrt();
            let side = v3(fall.front().z, 0.0, -fall.front().x);
            let s = (h.p - fall.foot).dot(side) / (fall.w * (0.92 + 0.16 * d)).max(0.01);
            let seconds = (2.0 * fall.h / 9.81).sqrt().max(0.2);
            let streaks = |cell_w: f32, per_sec: f32, k: u32| {
                // whole cells in one loop
                let cells = (p.total * per_sec).round().max(1.0);
                let v = (d * seconds - p.t) * cells / p.total.max(0.1);
                loop_noise(s * fall.w / cell_w + 50.0, v, cells as u32, fall.seed ^ k)
            };
            // clear and dark at the lip, torn into white strands further down
            let wide = (fall.w / 9.0).clamp(0.03, 0.22);
            let broad = streaks(wide * 2.4, 3.0, 3);
            let mid = streaks(wide * 0.8, 6.0, 1);
            let fine = streaks(wide * 0.26, 13.0, 2);
            let thread = streaks(wide * 0.11, 21.0, 6);
            let n = broad * 0.3 + mid * 0.34 + fine * 0.22 + thread * 0.14;
            let ragged = (mid - 0.5) * (0.08 + 0.22 * d) + (fine - 0.5) * 0.1 * d;
            let edge = 1.0 - smoothstep(0.34, 0.5, s.abs() + ragged);
            let white = smoothstep(0.44, 0.72, n + d * 0.13);
            let holes = smoothstep(0.30, 0.52, fine * 0.55 + mid * 0.45);
            let body_alpha = 0.34 + 0.6 * white;
            let alpha = (body_alpha * (1.0 - d * 0.75 * (1.0 - holes)) * edge * count as f32 / (SS * SS) as f32)
                .clamp(0.0, 0.96);
            let up = v3(0.0, 1.0, 0.0);
            let lit = sh.lit(h.p, fall.front(), noise(x, y));
            let light = w.env.ambient(fall.front().lerp(up, 0.6).norm())
                + w.sun_col * ((w.sun.dot(fall.front()).abs() * 0.5 + 0.35) * lit);
            let spark = smoothstep(0.72, 0.9, thread) * smoothstep(0.55, 0.8, mid);
            let body =
                v3(0.10, 0.22, 0.25).lerp(v3(0.80, 0.85, 0.88), white).mul(light) * 0.72 + light * (spark * 0.35);
            row[x] = row[x].lerp(body, alpha);
            if alpha > 0.6 {
                zrow[x] = 1.0 / iz;
            }
        }
    });
}

/// The half-size picture of the world in the water.
pub fn reflection(w: &World, cam: &Cam, pose: &Pose, sh: &Shadow, level: f32, width: usize, height: usize) -> Frame {
    let m = mirrored(cam, level);
    let mut quality = w.quality;
    (quality.ss, quality.ao) = (1, 0);
    let (rw, rh) = ((width / 2).max(2), (height / 2).max(2));
    render::solid_above(w, quality, &m, pose, sh, level, rw, rh)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool() -> Water {
        Water {
            node: "water".into(),
            center: V3::ZERO,
            size: [4.0, 4.0],
            path: Vec::new(),
            width: 0.0,
            wave: 0.08,
            len: 1.5,
            wind: 30.0,
            color: [0.2, 0.5, 0.6],
            deep: [0.0, 0.1, 0.15],
            foam: 0.1,
            secs: 0.0,
            flow: 0.0,
            seed: 3,
        }
    }

    #[test]
    fn waves_close_into_a_loop_and_stay_in_their_height() {
        let w = Waves::new(&pool(), 4.0);
        for i in 0..200 {
            let (x, z) = (i as f32 * 0.13 - 7.0, i as f32 * 0.07);
            let a = w.at(x, z, 0.0, true).0;
            let b = w.at(x, z, 4.0, true).0;
            assert!((a - b).abs() < 1e-4, "{a} {b}");
            assert!(a.abs() <= 0.08 * 1.5);
        }
    }

    #[test]
    fn slope_is_the_derivative_of_the_height() {
        let mut river = pool();
        river.path = vec![V3::ZERO, v3(3.0, 0.0, 4.0)];
        river.flow = 1.0;
        for water in [pool(), river] {
            let w = Waves::new(&water, 3.0);
            let (x, z, e) = (1.0, 1.4, 1e-3);
            let (_, dx, dz) = w.at(x, z, 0.7, false);
            let h = |x: f32, z: f32| w.at(x, z, 0.7, false).0;
            assert!(((h(x + e, z) - h(x - e, z)) / (2.0 * e) - dx).abs() < 0.02);
            assert!(((h(x, z + e) - h(x, z - e)) / (2.0 * e) - dz).abs() < 0.02);
        }
    }
}
