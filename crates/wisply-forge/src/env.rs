//! Image-based light for the preview (`env` line): a sky preset or a Radiance `.hdr` panorama
//! lights the model. The brightest spot becomes the sun (the key light, with shadows), the rest
//! gives the ambient light (9 spherical harmonics) and the reflections (a blur chain picked by
//! roughness). Exposure is set automatically, `ev=` shifts it in stops.

use crate::cine::studio::{BOXES, Rig};
use crate::math::{V3, v3};
use std::f32::consts::PI;
use std::path::Path;

/// The `env` line.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvSpec {
    /// preset name, or a file path when `file`
    pub what: String,
    pub file: bool,
    /// turn around the up axis in degrees
    pub turn: f32,
    /// exposure change in stops
    pub ev: f32,
    /// show the sky behind the model
    pub bg: bool,
    pub line: u32,
}

pub const PRESETS: &[&str] = &["studio", "noon", "sunset", "overcast", "night"];

/// An equirectangular panorama: u = 0.5 looks towards -Z (behind the model in the front view),
/// v = 0 is straight up.
#[derive(Clone)]
pub struct Map {
    pub w: usize,
    pub h: usize,
    pub px: Vec<V3>,
}

fn lum(c: V3) -> f32 {
    c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722
}

fn dir_of(u: f32, v: f32) -> V3 {
    let (phi, th) = ((u - 0.5) * 2.0 * PI, v * PI);
    v3(th.sin() * phi.sin(), th.cos(), -th.sin() * phi.cos())
}

impl Map {
    pub fn from_fn(w: usize, h: usize, f: impl Fn(V3) -> V3) -> Map {
        let px = (0..w * h).map(|i| f(dir_of(((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32)));
        Map { w, h, px: px.collect() }
    }
    fn dir(&self, i: usize) -> V3 {
        dir_of(((i % self.w) as f32 + 0.5) / self.w as f32, ((i / self.w) as f32 + 0.5) / self.h as f32)
    }
    /// solid angle of a pixel in row `y`
    fn omega(&self, y: usize) -> f32 {
        let th = (y as f32 + 0.5) / self.h as f32 * PI;
        (2.0 * PI / self.w as f32) * (PI / self.h as f32) * th.sin()
    }
    /// bilinear, wrapping around in u
    fn sample(&self, d: V3) -> V3 {
        let u = 0.5 + d.x.atan2(-d.z) / (2.0 * PI);
        let v = d.y.clamp(-1.0, 1.0).acos() / PI;
        let (fx, fy) = (u * self.w as f32 - 0.5, (v * self.h as f32 - 0.5).clamp(0.0, (self.h - 1) as f32));
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let xi = |x: f32| (x as i64).rem_euclid(self.w as i64) as usize;
        let (xa, xb) = (xi(x0), xi(x0 + 1.0));
        let (ya, yb) = (y0 as usize, (y0 as usize + 1).min(self.h - 1));
        let p = |x: usize, y: usize| self.px[y * self.w + x];
        p(xa, ya).lerp(p(xb, ya), tx).lerp(p(xa, yb).lerp(p(xb, yb), tx), ty)
    }
    /// box filter by an integer factor (wraps in u), energy per solid angle is kept
    fn shrink(&self, k: usize) -> Map {
        let (w, h) = ((self.w / k).max(1), (self.h / k).max(1));
        let mut px = vec![V3::ZERO; w * h];
        for (i, c) in px.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let mut s = V3::ZERO;
            for dy in 0..k {
                for dx in 0..k {
                    s += self.px[((y * k + dy).min(self.h - 1)) * self.w + (x * k + dx) % self.w];
                }
            }
            *c = s / (k * k) as f32;
        }
        Map { w, h, px }
    }
    /// half size with a soft 4x4 tent
    fn blur_half(&self) -> Map {
        let (w, h) = ((self.w / 2).max(1), (self.h / 2).max(1));
        let wt = [1.0, 3.0, 3.0, 1.0];
        let mut px = vec![V3::ZERO; w * h];
        for (i, c) in px.iter_mut().enumerate() {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            let (mut s, mut n) = (V3::ZERO, 0.0);
            for (dy, wy) in wt.iter().enumerate() {
                let yy = (y * 2 + dy as i64 - 1).clamp(0, self.h as i64 - 1) as usize;
                for (dx, wx) in wt.iter().enumerate() {
                    let xx = (x * 2 + dx as i64 - 1).rem_euclid(self.w as i64) as usize;
                    s += self.px[yy * self.w + xx] * (wx * wy);
                    n += wx * wy;
                }
            }
            *c = s / n;
        }
        Map { w, h, px }
    }
}

fn sh_basis(d: V3) -> [f32; 9] {
    let (x, y, z) = (d.x, d.y, d.z);
    [
        0.282_095,
        0.488_603 * y,
        0.488_603 * z,
        0.488_603 * x,
        1.092_548 * x * y,
        1.092_548 * y * z,
        0.315_392 * (3.0 * z * z - 1.0),
        1.092_548 * x * z,
        0.546_274 * (x * x - y * y),
    ]
}

pub struct Env {
    levels: Vec<Map>,
    sh: [V3; 9],
    /// direction to the sun and its strength per colour (key light units), if the sky has one
    pub sun: Option<(V3, V3)>,
    pub bg: bool,
    turn: f32,
    /// `env studio`: large softboxes and a dark room instead of a sky picture
    pub rig: Option<Rig>,
}

/// Azimuth of the preview's three-quarter camera.
const PREVIEW_AZ: f32 = 0.672;

impl Env {
    /// Build from the `env` line; files are read relative to `dir`.
    pub fn load(spec: &EnvSpec, dir: &Path) -> Result<Env, String> {
        let (map, sun, ev) = if spec.file {
            let p = dir.join(&spec.what);
            let len = std::fs::metadata(&p).map_err(|e| format!("cannot read {}: {e}", spec.what))?.len();
            if len > 512 << 20 {
                return Err(format!("{} is larger than 512 MB", spec.what));
            }
            let b = std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", spec.what))?;
            (read_hdr(&b)?, None, 0.0)
        } else {
            preset(&spec.what).ok_or_else(|| format!("unknown env '{}'", spec.what))?
        };
        let mut env = Env::new(map, sun, spec.turn, spec.ev + ev, spec.bg);
        if !spec.file && spec.what == "studio" {
            env.rig = Some(Rig::new(PREVIEW_AZ, 2f32.powf(spec.ev)));
            env.aim(PREVIEW_AZ);
        }
        Ok(env)
    }

    /// `sun`: an explicit key light (direction, colour); without one the brightest spot of the
    /// map is cut out and becomes the sun.
    pub fn new(map: Map, sun: Option<(V3, V3)>, turn_deg: f32, ev: f32, bg: bool) -> Env {
        let mut map = map;
        while map.w > 256 {
            map = map.shrink(2);
        }
        let k = (map.w / 128).max(1);
        if k > 1 {
            map = map.shrink(k);
        }
        let omega: Vec<f32> = (0..map.h).map(|y| map.omega(y)).collect();
        let total: f32 = map.px.iter().enumerate().map(|(i, c)| lum(*c) * omega[i / map.w]).sum();
        let mean = (total / (4.0 * PI)).max(1e-6);
        let mut sun = sun.map(|(d, c)| (d.norm(), c));
        if sun.is_none() {
            // pixels far brighter than the sky are the sun: keep them out of the ambient light
            let cut = mean * 12.0;
            let (mut e, mut dsum) = (V3::ZERO, V3::ZERO);
            for i in 0..map.px.len() {
                let l = lum(map.px[i]);
                if l > cut {
                    let ex = map.px[i] * (1.0 - cut / l);
                    map.px[i] = map.px[i] - ex;
                    let w = omega[i / map.w];
                    e += ex * w;
                    dsum += map.dir(i) * (lum(ex) * w);
                }
            }
            if lum(e) > 0.1 * PI * mean && dsum.len() > 1e-9 {
                sun = Some((dsum.norm(), e / PI));
            }
        }
        let mut sh = [V3::ZERO; 9];
        for (i, c) in map.px.iter().enumerate() {
            let w = omega[i / map.w];
            for (s, b) in sh.iter_mut().zip(sh_basis(map.dir(i))) {
                *s += *c * (b * w);
            }
        }
        let turn = turn_deg.to_radians();
        let mut env = Env { levels: Vec::new(), sh, sun: None, bg, turn, rig: None };
        // auto exposure: a white surface facing the sun lands in the upper midtones, below the
        // shoulder of the tone curve, so the colour of the light stays visible
        let sun_up = sun.map(|(_, c)| lum(c)).unwrap_or(0.0);
        let up = lum(env.ambient_raw(v3(0.0, 1.0, 0.0))) + sun_up;
        let scale = 1.8 / up.max(1e-6) * 2f32.powf(ev);
        for c in map.px.iter_mut() {
            *c = *c * scale;
        }
        for s in env.sh.iter_mut() {
            *s = *s * scale;
        }
        env.sun = sun.map(|(d, c)| (env.turned(d, 1.0), c * scale));
        env.levels.push(map);
        while env.levels.last().is_some_and(|m| m.w > 4) {
            let next = env.levels.last().map(Map::blur_half).unwrap_or_else(|| Map::from_fn(1, 1, |_| V3::ZERO));
            env.levels.push(next);
        }
        env
    }

    /// Turn the studio to a camera that looks from azimuth `az` (radians, from +Z towards +X).
    pub fn aim(&mut self, az: f32) {
        if let Some(old) = self.rig {
            let rig = Rig::new(az + self.turn, old.gain);
            self.sun = Some((rig.boxes[0].dir, v3(1.0, 0.9, 0.8) * (2.5 * rig.gain)));
            self.rig = Some(rig);
        }
    }

    /// world direction -> map direction (`sign` -1), or back (+1)
    fn turned(&self, d: V3, sign: f32) -> V3 {
        let (s, c) = (self.turn * sign).sin_cos();
        v3(d.x * c + d.z * s, d.y, -d.x * s + d.z * c)
    }

    fn ambient_raw(&self, n: V3) -> V3 {
        let a = [PI, 2.0 * PI / 3.0, 2.0 * PI / 3.0, 2.0 * PI / 3.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0];
        let b = sh_basis(n);
        let mut e = V3::ZERO;
        for i in 0..9 {
            e += self.sh[i] * (a[i] * b[i]);
        }
        e.max(V3::ZERO) / PI
    }

    /// Diffuse light arriving at a surface with normal `n` (key light units, sun excluded).
    pub fn ambient(&self, n: V3) -> V3 {
        if let Some(r) = &self.rig {
            return r.irradiance(n, &[1.0; BOXES]);
        }
        self.ambient_raw(self.turned(n, -1.0))
    }

    /// Reflected sky in direction `r`, blurrier for rougher surfaces.
    pub fn spec(&self, r: V3, rough: f32) -> V3 {
        if let Some(rig) = &self.rig {
            return rig.radiance(r, rough * rough * 1.1, &[1.0; BOXES]);
        }
        let d = self.turned(r, -1.0);
        let f = rough.clamp(0.0, 1.0) * (self.levels.len() - 1) as f32;
        let i = (f.floor() as usize).min(self.levels.len() - 1);
        let j = (i + 1).min(self.levels.len() - 1);
        let s = self.levels[i].sample(d).lerp(self.levels[j].sample(d), f - i as f32);
        s.lerp(self.ambient_raw(d), rough * rough)
    }

    /// The sky behind the model.
    pub fn background(&self, d: V3) -> V3 {
        if let Some(rig) = &self.rig {
            return Rig::backdrop(d, rig.view());
        }
        let sky = self.levels[1.min(self.levels.len() - 1)].sample(self.turned(d, -1.0));
        // below the horizon the floor of the preview goes on
        if d.y < 0.0 { sky.lerp(self.ground(1.0), (-d.y * 10.0).min(1.0)) } else { sky }
    }

    /// Key light colour (zero without a sun).
    pub fn sun_col(&self) -> V3 {
        self.sun.map(|s| s.1).unwrap_or(V3::ZERO)
    }

    /// A grey ground lit by the sky and, where not in shadow (`lit`), the sun.
    pub fn ground(&self, lit: f32) -> V3 {
        if let Some(rig) = &self.rig {
            return rig.irradiance(v3(0.0, 1.0, 0.0), &Rig::visibility(lit, lit)) * 0.016;
        }
        let up = v3(0.0, 1.0, 0.0);
        let sun = self.sun.map(|(d, c)| c * (d.y.max(0.0) * lit)).unwrap_or(V3::ZERO);
        (self.ambient(up) + sun) * 0.3
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// a soft round light of angular radius `deg` around `c`
fn spot(d: V3, c: V3, deg: f32) -> f32 {
    let k = deg.to_radians().cos();
    smooth((d.dot(c.norm()) - k) / (1.0 - k) * 3.0)
}

fn sky(d: V3, zenith: V3, horizon: V3, ground: V3) -> V3 {
    if d.y >= 0.0 { horizon.lerp(zenith, d.y.powf(0.5)) } else { horizon.lerp(ground, (-d.y * 6.0).min(1.0)) }
}

/// map, key light and default exposure of a preset
fn preset(name: &str) -> Option<(Map, Option<(V3, V3)>, f32)> {
    let (w, h) = (128, 64);
    Some(match name {
        "noon" => (
            Map::from_fn(w, h, |d| sky(d, v3(0.22, 0.42, 0.9), v3(0.85, 0.9, 1.0) * 1.2, v3(0.2, 0.18, 0.15))),
            Some((v3(-0.4, 0.85, 0.35), v3(1.0, 0.95, 0.88) * 9.0)),
            0.0,
        ),
        "sunset" => {
            let s = v3(0.75, 0.13, 0.65).norm();
            let m = Map::from_fn(w, h, |d| {
                let glow = (d.dot(s).max(0.0)).powi(6) * 2.5;
                sky(d, v3(0.12, 0.2, 0.5) * 0.7, v3(1.0, 0.55, 0.32) * 1.2, v3(0.12, 0.08, 0.06))
                    + v3(1.0, 0.5, 0.2) * (glow * (1.0 - d.y.abs()).max(0.0))
            });
            (m, Some((s, v3(1.0, 0.52, 0.24) * 6.0)), -0.2)
        }
        "overcast" => {
            (Map::from_fn(w, h, |d| sky(d, v3(0.9, 0.92, 0.95), v3(0.72, 0.74, 0.77), v3(0.2, 0.2, 0.2))), None, 0.0)
        }
        "studio" => {
            let m = Map::from_fn(w, h, |d| {
                let back = sky(d, v3(0.1, 0.1, 0.11), v3(0.16, 0.16, 0.17), v3(0.05, 0.05, 0.05));
                back + V3::splat(6.0 * spot(d, v3(-0.5, 0.6, 0.62), 22.0) + 4.0 * spot(d, v3(0.65, 0.4, -0.65), 16.0))
                    + V3::splat(1.5 * spot(d, v3(0.8, 0.2, 0.5), 30.0))
            });
            (m, Some((v3(-0.45, 0.85, 0.6), V3::splat(2.5))), 0.0)
        }
        "night" => (
            Map::from_fn(w, h, |d| sky(d, v3(0.01, 0.015, 0.04), v3(0.03, 0.04, 0.08), v3(0.01, 0.01, 0.012))),
            Some((v3(0.5, 0.7, 0.5), v3(0.55, 0.65, 1.0) * 1.5)),
            -1.5,
        ),
        _ => return None,
    })
}

/// Read a Radiance RGBE `.hdr` (flat or run-length scanlines, `-Y h +X w`).
pub fn read_hdr(b: &[u8]) -> Result<Map, String> {
    let mut i = 0;
    let mut line = || -> Result<&[u8], String> {
        let rest = b.get(i..).ok_or("truncated header")?;
        let n = rest.iter().position(|&c| c == b'\n').ok_or("not an .hdr file (no header end)")?;
        i += n + 1;
        let l = &rest[..n];
        Ok(l.strip_suffix(b"\r").unwrap_or(l))
    };
    if !line()?.starts_with(b"#?") {
        return Err("not an .hdr file (needs #?RADIANCE)".into());
    }
    for _ in 0..200 {
        let l = line()?;
        if l.is_empty() {
            break;
        }
        if l.starts_with(b"FORMAT=") && l != b"FORMAT=32-bit_rle_rgbe" {
            return Err("only RGBE .hdr files are read (FORMAT=32-bit_rle_rgbe)".into());
        }
    }
    let res = String::from_utf8_lossy(line()?).to_string();
    let t: Vec<&str> = res.split_whitespace().collect();
    let (h, w) = match t.as_slice() {
        ["-Y", h, "+X", w] => (h.parse::<usize>().unwrap_or(0), w.parse::<usize>().unwrap_or(0)),
        _ => return Err(format!("unsupported .hdr orientation '{res}' (needs -Y h +X w)")),
    };
    if w == 0 || h == 0 || w > 16384 || h > 8192 {
        return Err(format!("bad .hdr size {w}x{h}"));
    }
    let data = &b[i..];
    let mut pos = 0;
    let short = || "truncated .hdr pixel data".to_string();
    let mut px = Vec::with_capacity(w * h);
    let mut scan = vec![[0u8; 4]; w];
    for _ in 0..h {
        let rle = (8..32768).contains(&w)
            && data
                .get(pos..pos + 4)
                .is_some_and(|q| q[0] == 2 && q[1] == 2 && ((q[2] as usize) << 8 | q[3] as usize) == w);
        if rle {
            pos += 4;
            for c in 0..4 {
                let mut x = 0;
                while x < w {
                    let n = *data.get(pos).ok_or_else(short)? as usize;
                    pos += 1;
                    if n > 128 {
                        let n = n - 128;
                        let v = *data.get(pos).ok_or_else(short)?;
                        pos += 1;
                        if x + n > w {
                            return Err("bad run in .hdr".into());
                        }
                        scan[x..x + n].iter_mut().for_each(|s| s[c] = v);
                        x += n;
                    } else {
                        if n == 0 || x + n > w {
                            return Err("bad run in .hdr".into());
                        }
                        let s = data.get(pos..pos + n).ok_or_else(short)?;
                        for (k, &v) in s.iter().enumerate() {
                            scan[x + k][c] = v;
                        }
                        pos += n;
                        x += n;
                    }
                }
            }
        } else {
            let s = data.get(pos..pos + 4 * w).ok_or_else(short)?;
            for (x, q) in s.chunks_exact(4).enumerate() {
                scan[x] = [q[0], q[1], q[2], q[3]];
            }
            pos += 4 * w;
        }
        px.extend(scan.iter().map(|q| {
            if q[3] == 0 {
                V3::ZERO
            } else {
                let f = 2f32.powi(q[3] as i32 - 136);
                v3((q[0] as f32 + 0.5) * f, (q[1] as f32 + 0.5) * f, (q[2] as f32 + 0.5) * f)
            }
        }));
    }
    Ok(Map { w, h, px })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgbe(c: V3) -> [u8; 4] {
        let m = c.max_elem();
        if m < 1e-30 {
            return [0; 4];
        }
        let e = m.log2().floor() as i32 + 1;
        let s = 256.0 / 2f32.powi(e);
        [(c.x * s) as u8, (c.y * s) as u8, (c.z * s) as u8, (e + 128) as u8]
    }

    fn file(w: usize, h: usize, rle: bool, f: impl Fn(usize, usize) -> V3) -> Vec<u8> {
        let mut b = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=1\n\n-Y {h} +X {w}\n").into_bytes();
        for y in 0..h {
            let row: Vec<[u8; 4]> = (0..w).map(|x| rgbe(f(x, y))).collect();
            if !rle {
                row.iter().for_each(|q| b.extend(q));
                continue;
            }
            b.extend([2, 2, (w >> 8) as u8, w as u8]);
            for c in 0..4 {
                // first half as one run of its first value, the rest as literals
                let half = w / 2;
                b.extend([128 + half as u8, row[0][c]]);
                for chunk in row[half..].chunks(100) {
                    b.push(chunk.len() as u8);
                    b.extend(chunk.iter().map(|q| q[c]));
                }
            }
        }
        b
    }

    #[test]
    fn reads_flat_and_run_length_hdr() {
        let f = |x: usize, y: usize| v3(0.1 + x as f32 * 0.05, 2.0 + y as f32, 300.0);
        for rle in [false, true] {
            let m = read_hdr(&file(40, 6, rle, f)).unwrap();
            assert_eq!((m.w, m.h), (40, 6));
            for y in 0..6 {
                for x in 0..40 {
                    let want = if rle && x < 20 { f(0, y) } else { f(x, y) };
                    let got = m.px[y * 40 + x];
                    for k in 0..3 {
                        assert!(
                            (got[k] - want[k]).abs() <= want.max_elem() / 100.0,
                            "{rle} {x},{y}: {got:?} vs {want:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn broken_hdr_files_fail_cleanly() {
        let good = file(16, 4, true, |_, _| V3::splat(1.0));
        for n in [0, 5, 20, good.len() - 30, good.len() - 1] {
            assert!(read_hdr(&good[..n]).is_err(), "cut at {n}");
        }
        assert!(read_hdr(b"#?RADIANCE\n\n-Y 99999 +X 99999\n").is_err());
        assert!(read_hdr(b"#?RADIANCE\n\n+X 4 -Y 4\n").is_err());
        assert!(read_hdr(b"#?RADIANCE\nFORMAT=32-bit_rle_xyze\n\n-Y 1 +X 1\n\0\0\0\0").is_err());
        let mut bad = good.clone();
        let at = bad.len() - 40;
        bad[at] = 200; // a run longer than the line
        let _ = read_hdr(&bad);
    }

    #[test]
    fn a_uniform_sky_lights_every_side_the_same() {
        let e = Env::new(Map::from_fn(64, 32, |_| V3::splat(1.0)), None, 0.0, 0.0, true);
        assert!(e.sun.is_none());
        let up = e.ambient(v3(0.0, 1.0, 0.0)).x;
        assert!((up - 1.8).abs() < 0.05, "exposure {up}");
        for n in [v3(1.0, 0.0, 0.0), v3(0.0, -1.0, 0.0), v3(0.3, 0.2, -0.9).norm()] {
            assert!((e.ambient(n).x / up - 1.0).abs() < 0.03, "{n:?}");
        }
    }

    #[test]
    fn the_brightest_spot_becomes_the_sun() {
        // dim blue sky, a tiny very bright spot at azimuth 90 deg (u = 0.75 -> +X), 30 deg up
        let s = v3(60f32.to_radians().sin(), 60f32.to_radians().cos(), 0.0);
        let m = Map::from_fn(256, 128, |d| if d.dot(s) > 0.9995 { V3::splat(5000.0) } else { v3(0.3, 0.4, 0.8) });
        let e = Env::new(m, None, 0.0, 0.0, true);
        let (d, c) = e.sun.expect("sun");
        assert!(d.dot(s) > 0.995, "sun at {d:?}");
        assert!(lum(c) > lum(e.ambient(v3(0.0, 1.0, 0.0))), "sun {c:?}");
        // turned by 90 degrees the sun moves with the sky
        let t = Env::new(
            Map::from_fn(256, 128, |d| if d.dot(s) > 0.9995 { V3::splat(5000.0) } else { V3::ZERO }),
            None,
            90.0,
            0.0,
            true,
        );
        let (d2, _) = t.sun.unwrap();
        assert!((d2.x.abs() < 0.05) && d2.z.abs() > 0.8, "turned sun {d2:?}");
        // a blue sky reflects blue, a rough surface reflects the mean
        let sp = e.spec(v3(0.0, 1.0, 0.0), 0.0);
        assert!(sp.z > sp.x * 1.8, "{sp:?}");
    }

    #[test]
    fn presets_and_spec() {
        for p in PRESETS {
            let spec = EnvSpec { what: p.to_string(), file: false, turn: 0.0, ev: 0.0, bg: true, line: 1 };
            let e = Env::load(&spec, Path::new(".")).unwrap();
            assert!(e.ambient(v3(0.0, 1.0, 0.0)).max_elem() > 0.01, "{p}");
        }
        let bad = EnvSpec { what: "mars".into(), file: false, turn: 0.0, ev: 0.0, bg: true, line: 1 };
        assert!(Env::load(&bad, Path::new(".")).is_err());
        let sunset = Env::load(&EnvSpec { what: "sunset".into(), ..bad.clone() }, Path::new(".")).unwrap();
        let c = sunset.sun_col();
        assert!(c.x > c.z * 2.0, "warm sun {c:?}");
    }

    #[test]
    fn an_env_line_lights_the_preview() {
        let src = "env sunset turn=0 ev=0\npart ball mat=#e0e0e0\n  sphere 0.5\n";
        let r = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(
            r.diags.iter().all(|d| !d.is_error()),
            "{:?}",
            r.diags.iter().map(|d| d.to_string()).collect::<Vec<_>>()
        );
        let spec = r.scene.env.clone().expect("env parsed");
        assert_eq!((spec.what.as_str(), spec.file, spec.bg), ("sunset", false, true));
        let (m, _) = crate::pipeline::build_model("t.forge", src);
        let m = m.unwrap();
        let e = Env::load(&spec, Path::new(".")).unwrap();
        let (lit, plain) = (crate::render::preview_env(&m, &[], 256, Some(&e)), crate::render::preview(&m, &[], 256));
        let px = |img: &crate::render::Img, x: usize, y: usize| {
            let i = (y * img.w + x) * 3;
            v3(img.rgb[i] as f32, img.rgb[i + 1] as f32, img.rgb[i + 2] as f32)
        };
        // front view (top-left tile, 128 px): the sun stands low on the right (+X)
        let (right, left) = (px(&lit, 64 + 35, 64), px(&lit, 64 - 35, 64));
        assert!(lum(right) > lum(left) + 20.0, "right {right:?} left {left:?}");
        crate::tex::write_png(Path::new(&std::env::temp_dir().join("forge_env_test.png")), &lit.rgb, 256, 256, 3)
            .unwrap();
        assert!(right.x > right.z + 30.0, "warm light {right:?}");
        assert!(px(&lit, 120, 12) != px(&plain, 120, 12), "sky behind the model");
        // nobg keeps the default backdrop; unknown presets are an error with a hint
        let nobg = Env::new(Map::from_fn(32, 16, |_| V3::splat(1.0)), None, 0.0, 0.0, false);
        assert_eq!(px(&crate::render::preview_env(&m, &[], 256, Some(&nobg)), 120, 12), px(&plain, 120, 12));
        let bad = crate::lang::parse("t.forge", "env mars\nbox 1 1 1\n", &|_| Err(std::io::Error::other("no")), false);
        assert!(bad.diags.iter().any(|d| d.is_error() && d.to_string().contains("sunset")));
    }
}
