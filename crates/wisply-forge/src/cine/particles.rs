//! Particles: smoke, fire, sparks, dust, snow, rain, leaves and the spray of a fall.
//! Each one is a formula of its number and the time, so every frame stands on its own, the same
//! input draws the same picture, and the film loops.

use super::raster::Cam;
use super::render::{Frame, World};
use super::sky::Haze;
use super::{EmitKind, Emitter, Fall};
use crate::math::{V3, hash32, smoothstep, v3};
use rayon::prelude::*;
use std::f32::consts::TAU;

/// Most particles of one emitter.
pub const MAX_PER: usize = 5000;
const BAND: usize = 24;

#[derive(Clone, Copy)]
enum Shape {
    /// a soft ball, `1` = how fuzzy
    Puff,
    /// a small sharp drop or flake
    Drop,
    /// a line from `p` to the tail
    Streak,
    /// a flat leaf turned by the angle, narrowed by the second number
    Leaf(f32, f32),
}

#[derive(Clone, Copy)]
struct Dot {
    p: V3,
    tail: V3,
    /// metres
    r: f32,
    col: V3,
    alpha: f32,
    /// light that is added, not laid over
    add: bool,
    shape: Shape,
}

fn rand(seed: u32, i: u32, k: u32) -> f32 {
    let x = hash32(seed.wrapping_mul(0x9e37_79b9) ^ hash32(i.wrapping_mul(16).wrapping_add(k)));
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// Age 0..1 of particle `i`, whose life fits the film a whole number of times; and that time.
fn age(t: f32, total: f32, life: f32, start: f32) -> (f32, f32) {
    let cycles = (total / life.max(0.02)).round().max(1.0);
    ((t / total * cycles + start).fract(), total / cycles)
}

struct Lights {
    /// light on things that hang in the air
    air: V3,
}

/// One particle being worked out: its numbers, the two places it can start from, and the result.
struct Grain<'a> {
    e: &'a Emitter,
    i: u32,
    t: f32,
    total: f32,
    /// light on things that hang in the air
    air: V3,
}

impl Grain<'_> {
    fn r(&self, k: u32) -> f32 {
        rand(self.e.seed, self.i, k)
    }
    /// A place on a disc of radius 1.
    fn disc(&self) -> V3 {
        let (s, c) = (self.r(1) * TAU).sin_cos();
        v3(c, 0.0, s) * self.r(2).sqrt()
    }
    /// A place in a flat box of half size 1.
    fn flat(&self) -> V3 {
        v3(self.r(1) * 2.0 - 1.0, 0.0, self.r(2) * 2.0 - 1.0)
    }
    fn age(&self, life: f32) -> (f32, f32) {
        age(self.t, self.total, life, self.r(0))
    }
}

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

fn smoke(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, _) = g.age((e.h / 0.55).max(1.0));
    let sway = v3((TAU * (a * 1.3 + g.r(3))).sin(), 0.0, (TAU * (a * 0.9 + g.r(4))).cos());
    let rise = e.h * (1.0 - (1.0 - a).powf(1.5));
    d.p += g.disc() * (e.r * (1.0 + a)) + UP * rise + sway * (e.h * 0.13 * a) + v3(e.h * 0.2 * a * a, 0.0, 0.0);
    d.r = e.size * (0.7 + 2.6 * a) * (0.7 + 0.6 * g.r(5));
    d.col = g.air * (0.16 + 0.12 * g.r(6));
    d.alpha = smoothstep(0.0, 0.1, a) * (1.0 - a).powf(1.4) * 0.34;
    d.shape = Shape::Puff;
}

fn fire(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, _) = g.age(0.55 + 0.5 * g.r(3));
    let flick = v3((TAU * (a * 2.0 + g.r(4))).sin(), 0.0, (TAU * (a * 2.3 + g.r(5))).cos());
    d.p += g.disc() * (e.r * (1.0 - a * 0.8)) + UP * (e.h * a.powf(1.15)) + flick * (e.r * 0.3 * a);
    d.r = e.size * (1.0 - 0.65 * a) * (0.6 + 0.8 * g.r(6));
    let hot = v3(1.0, 0.62, 0.22) * 4.0;
    let mid = v3(1.0, 0.27, 0.035) * 2.4;
    let end = v3(0.45, 0.05, 0.01);
    d.col = if a < 0.4 { hot.lerp(mid, a / 0.4) } else { mid.lerp(end, (a - 0.4) / 0.6) };
    d.alpha = smoothstep(0.0, 0.08, a) * (1.0 - a) * 0.55;
    d.add = true;
    d.shape = Shape::Puff;
}

fn sparks(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, life) = g.age(0.7 + 0.8 * g.r(3));
    let rise = (2.0 * 9.81 * e.h.max(0.05)).sqrt() * (0.55 + 0.45 * g.r(4));
    let v = g.disc() * (e.h * 0.9) + UP * rise;
    let at = |s: f32| e.at + g.disc() * e.r + v * s - UP * (4.905 * s * s);
    let s = a * life;
    d.p = at(s);
    d.tail = at((s - 0.035).max(0.0));
    d.r = e.size;
    d.col = v3(1.0, 0.5, 0.12) * 7.0;
    d.alpha = (1.0 - a).powf(0.6);
    d.add = true;
    d.shape = Shape::Streak;
}

fn dust(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, _) = g.age(6.0);
    let drift = v3((TAU * (a + g.r(3))).sin(), 0.5 * (TAU * (a + g.r(4))).sin(), (TAU * (a + g.r(5))).cos());
    d.p += g.flat() * e.r + UP * (g.r(6) * e.h) + drift * 0.14;
    d.r = e.size * (0.5 + g.r(7));
    d.col = g.air * 0.9;
    d.alpha = 0.55 * (TAU * 0.5 * a).sin().max(0.0);
}

fn snow(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, _) = g.age(e.h / 0.6);
    let wob = v3((TAU * (a * 3.0 + g.r(3))).sin(), 0.0, (TAU * (a * 2.0 + g.r(4))).cos()) * 0.12;
    d.p += g.flat() * e.r + UP * (e.h * (1.0 - a)) + wob;
    d.r = e.size * (0.5 + g.r(5));
    d.col = g.air * 0.95;
    d.alpha = 0.9 * smoothstep(0.0, 0.05, a) * (1.0 - smoothstep(0.95, 1.0, a));
}

fn rain(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, _) = g.age(e.h / 7.0);
    d.p += g.flat() * e.r + UP * (e.h * (1.0 - a)) + v3(e.h * 0.06 * (1.0 - a), 0.0, 0.0);
    d.tail = d.p + v3(0.016, 0.26 + 0.1 * g.r(3), 0.0);
    d.r = e.size;
    d.col = g.air * 0.75;
    d.alpha = 0.34;
    d.shape = Shape::Streak;
}

fn leaf(g: &Grain, d: &mut Dot) {
    let e = g.e;
    let (a, _) = g.age(e.h / 0.45);
    let swirl = v3((TAU * (a * 2.0 + g.r(3))).sin(), 0.0, (TAU * (a * 2.0 + g.r(3))).cos()) * (0.12 + 0.2 * g.r(4));
    d.p += g.flat() * e.r + UP * (e.h * (1.0 - a) + 0.02) + swirl;
    d.r = e.size * (0.6 + 0.7 * g.r(5));
    let tone = g.r(6);
    let c = if tone < 0.55 {
        v3(0.10, 0.19, 0.03)
    } else if tone < 0.82 {
        v3(0.42, 0.28, 0.03)
    } else {
        v3(0.28, 0.08, 0.02)
    };
    d.col = c.mul(g.air * 1.2);
    d.alpha = smoothstep(0.0, 0.04, a) * (1.0 - smoothstep(0.96, 1.0, a));
    let spin = (TAU * (a * 3.0 + g.r(7))).sin().abs() * 0.75 + 0.2;
    d.shape = Shape::Leaf(TAU * (g.r(8) + a * 1.5), spin);
}

fn emit(e: &Emitter, t: f32, total: f32, l: &Lights, out: &mut Vec<Dot>) {
    let make: fn(&Grain, &mut Dot) = match e.kind {
        EmitKind::Smoke => smoke,
        EmitKind::Fire => fire,
        EmitKind::Sparks => sparks,
        EmitKind::Dust => dust,
        EmitKind::Snow => snow,
        EmitKind::Rain => rain,
        EmitKind::Leaves => leaf,
        // comes with its waterfall
        EmitKind::Spray => return,
    };
    for i in 0..e.n.min(MAX_PER) as u32 {
        let mut d = Dot { p: e.at, tail: e.at, r: e.size, col: l.air, alpha: 1.0, add: false, shape: Shape::Drop };
        make(&Grain { e, i, t, total, air: l.air }, &mut d);
        out.push(d);
    }
}

/// Mist and drops where a sheet of water hits.
fn spray(fall: &Fall, t: f32, total: f32, l: &Lights, out: &mut Vec<Dot>) {
    if fall.spray <= 0.0 {
        return;
    }
    let up = v3(0.0, 1.0, 0.0);
    let front = fall.front();
    let side = v3(front.z, 0.0, -front.x);
    let big = (fall.h / 2.5).clamp(0.3, 3.0);
    let n = ((420.0 * fall.spray * fall.w.clamp(0.3, 6.0)) as usize).min(MAX_PER);
    let seed = fall.seed.wrapping_add(0x5157);
    let white = l.air * 0.85;
    for i in 0..n as u32 {
        let r = |k: u32| rand(seed, i, k);
        let across = side * ((r(1) - 0.5) * fall.w * 1.05);
        let start = fall.foot + across + front * (0.04 + 0.1 * r(2));
        let mut d = Dot { p: start, tail: start, r: 0.0, col: white, alpha: 0.0, add: false, shape: Shape::Puff };
        if i % 7 == 0 {
            // the mist that hangs and rolls forward
            let (a, _) = age(t, total, 1.6 + r(3), r(0));
            d.p += up * (a * 0.42 * big * r(4)) + front * (a * 0.5 * big * r(5)) + side * ((r(6) - 0.5) * a * 0.5);
            d.r = (0.05 + 0.2 * a) * big;
            d.alpha = smoothstep(0.0, 0.2, a) * (1.0 - a) * 0.17;
        } else {
            let (a, life) = age(t, total, 0.32 + 0.3 * r(3), r(0));
            let v = side * ((r(4) - 0.5) * 1.5)
                + front * (0.15 + 1.1 * r(5) * r(5))
                + up * ((0.5 + 2.1 * r(6) * r(6)) * big.sqrt());
            let at = |s: f32| start + v * s - up * (4.905 * s * s);
            let s = a * life;
            d.p = at(s);
            d.tail = at((s - 0.022).max(0.0));
            d.r = 0.004 + 0.006 * r(7);
            d.alpha = 0.8 * (1.0 - a);
            d.shape = Shape::Streak;
        }
        out.push(d);
    }
}

/// A particle on the screen.
struct Spot {
    a: (f32, f32),
    b: (f32, f32),
    /// radius in pixels
    r: f32,
    z: f32,
    /// metres over which it sinks into a surface
    soft: f32,
    col: V3,
    alpha: f32,
    add: bool,
    shape: Shape,
}

impl Spot {
    fn reach(&self) -> (f32, f32, f32, f32) {
        let r = self.r + 1.0;
        (self.a.0.min(self.b.0) - r, self.a.0.max(self.b.0) + r, self.a.1.min(self.b.1) - r, self.a.1.max(self.b.1) + r)
    }

    /// Share of the pixel at (`x`, `y`) it covers.
    fn cover(&self, x: f32, y: f32) -> f32 {
        let (mut dx, mut dy) = (x - self.a.0, y - self.a.1);
        match self.shape {
            Shape::Puff => {
                let k = (1.0 - (dx * dx + dy * dy) / (self.r * self.r)).max(0.0);
                k * k
            }
            Shape::Drop => (self.r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0),
            Shape::Streak => {
                let (ex, ey) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
                let len = ex * ex + ey * ey;
                let t = if len > 1e-6 { ((dx * ex + dy * ey) / len).clamp(0.0, 1.0) } else { 0.0 };
                (dx, dy) = (dx - ex * t, dy - ey * t);
                (self.r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) * (1.0 - 0.6 * t)
            }
            Shape::Leaf(turn, narrow) => {
                let (s, c) = turn.sin_cos();
                let u = (dx * c + dy * s) / self.r;
                let v = (-dx * s + dy * c) / (self.r * 0.55 * narrow);
                // pointed ends
                let k = 1.0 - (u * u + v * v + u * u * v * v * 2.0).sqrt();
                (k * self.r * 0.55 * narrow + 0.5).clamp(0.0, 1.0)
            }
        }
    }
}

/// What the particles need besides the world.
pub struct Pass<'a> {
    pub emit: &'a [Emitter],
    pub falls: &'a [Fall],
    pub t: f32,
    pub total: f32,
}

/// Draw all particles over the picture, far ones first, hidden where something is in front.
pub fn draw(w: &World, p: &Pass, cam: &Cam, haze: Option<&Haze>, f: &mut Frame) {
    let up = v3(0.0, 1.0, 0.0);
    let toward = cam.fwd * -1.0;
    let lights = Lights { air: w.env.ambient((toward + up).norm()) + w.sun_col * 0.35 };
    let mut dots = Vec::new();
    p.falls.iter().for_each(|x| spray(x, p.t, p.total, &lights, &mut dots));
    p.emit.iter().for_each(|e| emit(e, p.t, p.total, &lights, &mut dots));
    if dots.is_empty() {
        return;
    }
    let (fw, fh) = (f.w as f32, f.h as f32);
    let mut spots: Vec<Spot> = dots.iter().filter_map(|d| project(d, cam, haze, fw, fh)).collect();
    // stable: equal depths keep their order
    spots.sort_by(|a, b| b.z.total_cmp(&a.z));
    let mut bands = vec![Vec::new(); f.h.div_ceil(BAND)];
    for (i, s) in spots.iter().enumerate() {
        let (_, _, y0, y1) = s.reach();
        let (first, last) = ((y0.max(0.0) as usize) / BAND, (y1.max(0.0) as usize) / BAND);
        for b in bands.iter_mut().take(last + 1).skip(first) {
            b.push(i as u32);
        }
    }
    paint(&spots, &bands, f);
}

fn paint(spots: &[Spot], bands: &[Vec<u32>], f: &mut Frame) {
    let width = f.w;
    let z = &f.z;
    f.rgb.par_chunks_mut(width * BAND).zip(bands).enumerate().for_each(|(band, (rows, list))| {
        let top = band * BAND;
        let bottom = top + rows.len() / width;
        for &i in list {
            let s = &spots[i as usize];
            let (x0, x1, y0, y1) = s.reach();
            let xs = (x0.max(0.0) as usize)..((x1.max(0.0) as usize) + 1).min(width);
            for y in (y0.max(0.0) as usize).max(top)..((y1.max(0.0) as usize) + 1).min(bottom) {
                for x in xs.clone() {
                    let k = s.cover(x as f32 + 0.5, y as f32 + 0.5) * s.alpha;
                    if k <= 0.001 {
                        continue;
                    }
                    let k = k * ((z[y * width + x] - s.z) / s.soft + 0.5).clamp(0.0, 1.0);
                    let out = &mut rows[(y - top) * width + x];
                    *out = if s.add { *out + s.col * k } else { out.lerp(s.col, k.min(1.0)) };
                }
            }
        }
    });
}

fn project(d: &Dot, cam: &Cam, haze: Option<&Haze>, fw: f32, fh: f32) -> Option<Spot> {
    let (q, qt) = (cam.view(d.p), cam.view(d.tail));
    if !(q.z > cam.near * 2.0 && qt.z > cam.near * 2.0 && d.alpha > 0.002) {
        return None;
    }
    let wide = d.r * fh / (2.0 * q.z * cam.th);
    // smaller than a pixel: keep a pixel and spend less of it
    let r = wide.clamp(0.6, fh * 0.22);
    let thin = (wide / r).clamp(0.0, 1.0);
    let mut col = d.col;
    let mut alpha = d.alpha * if matches!(d.shape, Shape::Streak) { thin } else { thin * thin };
    if let Some(h) = haze {
        let way = d.p - cam.eye;
        let k = h.through(cam.eye, way.norm(), way.len());
        col = if d.add { col * k } else { h.colour(way.norm()).lerp(col, k) };
    }
    // close to the eye a particle would be a blot over the picture
    alpha *= smoothstep(cam.near * 2.0, cam.near * 12.0, q.z);
    let (a, b) = (cam.screen(q, fw, fh), cam.screen(qt, fw, fh));
    let s = Spot { a, b, r, z: q.z, soft: d.r.max(0.01), col, alpha, add: d.add, shape: d.shape };
    let (x0, x1, y0, y1) = s.reach();
    (x1 >= 0.0 && x0 < fw && y1 >= 0.0 && y0 < fh && alpha > 0.002).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_the_same_again_after_one_film() {
        use EmitKind::*;
        let l = Lights { air: V3::splat(1.0) };
        for kind in [Smoke, Fire, Sparks, Dust, Snow, Rain, Leaves] {
            let e = Emitter { kind, at: V3::ZERO, r: 1.0, n: 50, h: 2.0, size: 0.05, seed: 4 };
            let (mut a, mut b) = (Vec::new(), Vec::new());
            emit(&e, 0.0, 3.0, &l, &mut a);
            emit(&e, 3.0, 3.0, &l, &mut b);
            assert_eq!(a.len(), 50);
            for (x, y) in a.iter().zip(&b) {
                assert!((x.p - y.p).len() < 2e-3, "{kind:?} {:?} {:?}", x.p, y.p);
                assert!((x.alpha - y.alpha).abs() < 2e-3, "{kind:?}");
            }
        }
    }
}
