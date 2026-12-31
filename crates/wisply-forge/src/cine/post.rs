//! What a camera adds: motion blur, depth of field, bloom and the film tone curve.

use super::render::{Frame, Quality, noise, spin};
use super::studio::curve;
use crate::math::{V3, smoothstep, v3};
use rayon::prelude::*;

const TILE: usize = 24;

/// The largest value of every tile and its eight neighbours.
fn neighbourhood<T: Copy + Send + Sync>(
    w: usize,
    h: usize,
    zero: T,
    pick: impl Fn(T, usize) -> T + Sync,
    pick2: impl Fn(T, T) -> T + Sync,
) -> (usize, Vec<T>) {
    let (tw, th) = (w.div_ceil(TILE), h.div_ceil(TILE));
    let own: Vec<T> = (0..tw * th)
        .into_par_iter()
        .map(|t| {
            let (tx, ty) = (t % tw, t / tw);
            let mut best = zero;
            for y in ty * TILE..((ty + 1) * TILE).min(h) {
                for x in tx * TILE..((tx + 1) * TILE).min(w) {
                    best = pick(best, y * w + x);
                }
            }
            best
        })
        .collect();
    let wide = (0..tw * th)
        .map(|t| {
            let (tx, ty) = (t % tw, t / tw);
            let mut best = zero;
            for y in ty.saturating_sub(1)..(ty + 2).min(th) {
                for x in tx.saturating_sub(1)..(tx + 2).min(tw) {
                    best = pick2(best, own[y * tw + x]);
                }
            }
            best
        })
        .collect();
    (tw, wide)
}

pub fn motion_blur(f: &mut Frame, q: &Quality) {
    let (w, h) = (f.w, f.h);
    let most = h as f32 * 0.07;
    let len = |v: [f32; 2]| (v[0] * v[0] + v[1] * v[1]).sqrt();
    let longer = |a: [f32; 2], b: [f32; 2]| if len(b) > len(a) { b } else { a };
    let (tw, max) = neighbourhood(w, h, [0.0f32; 2], |best, i| longer(best, f.vel[i]), longer);
    if max.iter().all(|v| len(*v) < 0.8) {
        return;
    }
    let src = f.rgb.clone();
    let z = &f.z;
    let vel = &f.vel;
    f.rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let mut v = max[(y / TILE) * tw + x / TILE];
            let l = len(v);
            if l < 0.8 {
                continue;
            }
            if l > most {
                v = [v[0] * most / l, v[1] * most / l];
            }
            let l = l.min(most);
            let i = y * w + x;
            let zc = z[i].min(1e4);
            let own = len(vel[i]).min(most);
            let jitter = noise(x, y) - 0.5;
            let (mut sum, mut total) = (src[i], 1.0f32);
            for k in 0..q.blur {
                let s = (k as f32 + 0.5 + jitter) / q.blur as f32 - 0.5;
                let sx = (x as f32 + 0.5 + v[0] * s).clamp(0.0, w as f32 - 1.0) as usize;
                let sy = (y as f32 + 0.5 + v[1] * s).clamp(0.0, h as f32 - 1.0) as usize;
                let j = sy * w + sx;
                let zs = z[j].min(1e4);
                let dist = s.abs() * l;
                let reach = |len: f32| smoothstep(len * 0.5 + 1.0, len * 0.5 - 1.0, dist);
                let near = (1.0 - (zs - zc) / (0.05 * zc + 0.05)).clamp(0.0, 1.0);
                let far = (1.0 - (zc - zs) / (0.05 * zc + 0.05)).clamp(0.0, 1.0);
                let weight = near * reach(len(vel[j]).min(most)) + far * reach(own);
                sum += src[j] * weight;
                total += weight;
            }
            *out = sum / total;
        }
    });
}

/// `focus`: metres along the view that are sharp; `blur`: strength (1 = a clear portrait lens).
pub fn depth_of_field(f: &mut Frame, focus: f32, blur: f32, q: &Quality) {
    let (w, h) = (f.w, f.h);
    let unit = h as f32 / 720.0;
    let most = 16.0 * unit;
    let coc: Vec<f32> =
        f.z.par_iter().map(|z| (blur * 9.0 * unit * (1.0 - focus / z.clamp(0.05, 1e6)).abs()).min(most)).collect();
    // near things spread over the sharp ones behind them
    let z = &f.z;
    let (tw, max) = neighbourhood(w, h, 0.0f32, |best, i| if z[i] < focus { best.max(coc[i]) } else { best }, f32::max);
    let src = f.rgb.clone();
    f.rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let i = y * w + x;
            let radius = coc[i].max(max[(y / TILE) * tw + x / TILE]);
            if radius < 0.7 {
                continue;
            }
            let turned = spin(noise(x, y));
            let (mut sum, mut total) = (src[i] * 0.3, 0.3f32);
            for k in 0..q.dof {
                let (a, b) = turned.disc(k, q.dof);
                let sx = (x as f32 + 0.5 + a * radius).clamp(0.0, w as f32 - 1.0) as usize;
                let sy = (y as f32 + 0.5 + b * radius).clamp(0.0, h as f32 - 1.0) as usize;
                let j = sy * w + sx;
                let dist = (a * a + b * b).sqrt() * radius;
                // a sample behind must not bleed over a sharp thing in front of it
                let spread = if z[j] > z[i] { coc[j].min(coc[i] * 2.0) } else { coc[j] };
                let weight = (spread - dist + 1.0).clamp(0.0, 1.0);
                sum += src[j] * weight;
                total += weight;
            }
            *out = sum / total;
        }
    });
}

struct Level {
    w: usize,
    h: usize,
    px: Vec<V3>,
}

impl Level {
    /// Bilinear look at share (`u`, `v`) of the picture.
    fn at(&self, u: f32, v: f32) -> V3 {
        let x = (u * self.w as f32 - 0.5).clamp(0.0, self.w as f32 - 1.0);
        let y = (v * self.h as f32 - 0.5).clamp(0.0, self.h as f32 - 1.0);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| self.px[y * self.w + x];
        p(x0, y0).lerp(p(x1, y0), tx).lerp(p(x0, y1).lerp(p(x1, y1), tx), ty)
    }
    fn half(&self, f: impl Fn(V3) -> V3 + Sync) -> Level {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let px = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let mut s = V3::ZERO;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = ((2 * x + dx).min(self.w - 1), (2 * y + dy).min(self.h - 1));
                    s += f(self.px[sy * self.w + sx]);
                }
                s * 0.25
            })
            .collect();
        Level { w, h, px }
    }
}

/// The glow around very bright things.
pub fn bloom(f: &mut Frame) {
    let (w, h) = (f.w, f.h);
    let full = Level { w, h, px: std::mem::take(&mut f.rgb) };
    let bright = |c: V3| {
        let m = c.max_elem();
        if m > 1.3 { c * ((m - 1.3) / m).min(8.0 / m) } else { V3::ZERO }
    };
    let mut chain = vec![full.half(bright)];
    while chain.len() < 6 && chain[chain.len() - 1].w > 8 && chain[chain.len() - 1].h > 8 {
        let next = chain[chain.len() - 1].half(|c| c);
        chain.push(next);
    }
    f.rgb = full.px;
    if chain.iter().all(|l| l.px.iter().all(|c| c.max_elem() == 0.0)) {
        return;
    }
    let n = chain.len() as f32;
    f.rgb.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, c) in row.iter_mut().enumerate() {
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let mut s = V3::ZERO;
            for l in &chain {
                s += l.at(u, v);
            }
            *c += s * (0.45 / n);
        }
    });
}

/// Linear light to sRGB bytes: filmic curve, fade (1 = full light) and a little dither.
/// `studio`: the curve of the dark studio, with darker corners.
pub fn finish(f: &Frame, fade: f32, studio: bool) -> Vec<u8> {
    let w = f.w;
    let mut out = vec![0u8; w * f.h * 3];
    out.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let c = f.rgb[y * w + x] * (0.9 * fade * fade);
            let d = noise(x + 7, y + 13) - 0.5;
            let c = if studio {
                let (u, v) = ((x as f32 + 0.5) / w as f32 - 0.5, (y as f32 + 0.5) / f.h as f32 - 0.5);
                let dim = 1.0 - smoothstep(0.35, 0.85, (u * u + v * v).sqrt()) * 0.45;
                // a breath of blue in the blacks
                curve(c * dim.max(0.0)) + v3(0.0002, 0.0004, 0.0012)
            } else {
                v3(
                    crate::render::aces(c.x.max(0.0)),
                    crate::render::aces(c.y.max(0.0)),
                    crate::render::aces(c.z.max(0.0)),
                )
            };
            for (k, v) in c.arr().into_iter().enumerate() {
                let s = crate::material::lin_to_srgb(v.clamp(0.0, 1.0));
                row[x * 3 + k] = (s * 255.0 + 0.5 + d * 0.9).clamp(0.0, 255.0) as u8;
            }
        }
    });
    out
}
