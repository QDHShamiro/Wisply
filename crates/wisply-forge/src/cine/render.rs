//! The film renderer: visibility at several samples per pixel, one shading per material and
//! pixel, soft sun shadows, ambient occlusion and glass. Light comes from the `env` sky; the
//! result stays in linear light with depth and motion for the effects that follow.

use super::geo::{Geo, Kind, Pose};
use super::indoor;
use super::raster::{Buffer, Cam, NONE, Tri2, project};
use super::studio::Rig;
use super::water::mirrored;
use crate::env::Env;
use crate::material::Material;
use crate::math::{Aabb, V3, v3};
use crate::render::{Light, Mips, Surf, shade, surface};
use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// samples per pixel along one side
    pub ss: usize,
    pub shadow: usize,
    pub pcf: usize,
    pub ao: usize,
    pub blur: usize,
    pub dof: usize,
    pub march: usize,
}

pub const DRAFT: Quality = Quality { ss: 1, shadow: 1024, pcf: 4, ao: 6, blur: 6, dof: 16, march: 12 };
pub const GOOD: Quality = Quality { ss: 2, shadow: 2048, pcf: 12, ao: 10, blur: 10, dof: 32, march: 24 };
pub const BEST: Quality = Quality { ss: 3, shadow: 3072, pcf: 24, ao: 16, blur: 16, dof: 64, march: 40 };

pub struct World<'a> {
    pub geo: &'a Geo,
    pub mats: &'a [Material],
    pub(crate) texs: Vec<Option<Mips<'a>>>,
    pub env: &'a Env,
    /// direction to the sun (straight up without one) and its colour
    pub sun: V3,
    pub sun_col: V3,
    /// room of the solid things over the whole film
    pub bounds: Aabb,
    /// height of the floor drawn where the scene brings none
    pub ground: Option<f32>,
    pub quality: Quality,
    pub indoor: indoor::Indoor<'a>,
}

/// A picture in linear light.
#[derive(Clone)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<V3>,
    /// metres along the view, `INFINITY` for the sky
    pub z: Vec<f32>,
    /// pixels moved since the shutter opened
    pub vel: Vec<[f32; 2]>,
}

/// Static noise per pixel, so shadows and marches do not band and do not flicker.
pub fn noise(x: usize, y: usize) -> f32 {
    let v = 0.067_110_56 * x as f32 + 0.005_837_15 * y as f32;
    (52.982_918 * v.fract()).fract()
}

/// Points spread evenly over a disc of radius 1, turned by `turn` (0..1). The angles of the
/// spiral are worked out once, so a turned disc costs one sine and cosine, not one per point.
#[derive(Clone, Copy)]
pub struct Spin {
    s: f32,
    c: f32,
    spiral: &'static [(f32, f32)],
}

const SPIRAL: usize = 64;

pub fn spin(turn: f32) -> Spin {
    static TABLE: std::sync::LazyLock<[(f32, f32); SPIRAL]> =
        std::sync::LazyLock::new(|| std::array::from_fn(|i| (i as f32 * 2.399_963).sin_cos()));
    let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
    Spin { s, c, spiral: &*TABLE }
}

impl Spin {
    /// Point `i` of `n` (at most `SPIRAL`).
    pub fn disc(&self, i: usize, n: usize) -> (f32, f32) {
        let r = ((i as f32 + 0.5) / n as f32).sqrt();
        let (s, c) = self.spiral[i % SPIRAL];
        (r * (c * self.c - s * self.s), r * (s * self.c + c * self.s))
    }
}

// ---------------------------------------------------------------- shadows

/// Is this point of a screen triangle there, or cut out of its material?
fn solid_at(w: &World, t: &Tri2, x: f32, y: f32) -> bool {
    let m = &w.mats[w.geo.mat[t.src as usize] as usize];
    if !m.cutout() {
        return true;
    }
    let b = t.source(x, y);
    let uv = w.geo.tri[t.src as usize].map(|i| w.geo.uv[i as usize]);
    !m.hole([0, 1].map(|c| b[0] * uv[0][c] + b[1] * uv[1][c] + b[2] * uv[2][c]))
}

/// Depth seen from the sun.
pub struct Shadow {
    right: V3,
    up: V3,
    sun: V3,
    u0: f32,
    v0: f32,
    /// map texels per metre
    scale: f32,
    map: Buffer,
    pcf: usize,
    /// second map, from the light above (studio only): it puts things onto the floor
    top: Option<Box<Shadow>>,
}

impl Shadow {
    pub fn build(w: &World, pose: &Pose) -> Shadow {
        let mut key = Shadow::from(w, pose, w.sun);
        key.top = w.env.rig.map(|r| Box::new(Shadow::from(w, pose, r.boxes[1].dir)));
        key
    }

    fn from(w: &World, pose: &Pose, sun: V3) -> Shadow {
        let side = if sun.y.abs() > 0.99 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
        let right = sun.cross(side).norm();
        let up = right.cross(sun);
        let b = if w.bounds.is_empty() { Aabb { min: v3(-1.0, -1.0, -1.0), max: v3(1.0, 1.0, 1.0) } } else { w.bounds };
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for k in 0..8 {
            let pick = |bit: usize, a: f32, z: f32| if k & bit == 0 { a } else { z };
            let c = v3(pick(1, b.min.x, b.max.x), pick(2, b.min.y, b.max.y), pick(4, b.min.z, b.max.z));
            let (u, v) = (c.dot(right), c.dot(up));
            lo = (lo.0.min(u), lo.1.min(v));
            hi = (hi.0.max(u), hi.1.max(v));
        }
        let n = w.quality.shadow;
        let size = (hi.0 - lo.0).max(hi.1 - lo.1).max(0.1) * 1.02;
        let scale = n as f32 / size;
        let (u0, v0) = ((lo.0 + hi.0 - size) * 0.5, (lo.1 + hi.1 - size) * 0.5);
        let q: Vec<V3> = pose
            .pos
            .par_iter()
            .map(|p| v3((p.dot(right) - u0) * scale, (p.dot(up) - v0) * scale, p.dot(sun)))
            .collect();
        let tris: Vec<Tri2> = w
            .geo
            .tri
            .par_iter()
            .zip(&w.geo.kind)
            .enumerate()
            .filter(|(_, (_, k))| matches!(k, Kind::Solid))
            .map(|(i, (t, _))| {
                let c = t.map(|k| q[k as usize]);
                Tri2 { x: c.map(|c| c.x), y: c.map(|c| c.y), iz: c.map(|c| c.z), src: i as u32, bc: [[0.0; 2]; 3] }
            })
            .collect();
        // a shadow map is seen without perspective: the screen weights are the weights
        let map = Buffer::fill_cut(&tris, n, n, |t, x, y| {
            let m = &w.mats[w.geo.mat[t.src as usize] as usize];
            if !m.cutout() {
                return true;
            }
            let Some(wt) = t.weights(x, y) else { return true };
            let uv = w.geo.tri[t.src as usize].map(|i| w.geo.uv[i as usize]);
            !m.hole([0, 1].map(|c| wt[0] * uv[0][c] + wt[1] * uv[1][c] + wt[2] * uv[2][c]))
        });
        Shadow { right, up, sun, u0, v0, scale, map, pcf: w.quality.pcf, top: None }
    }

    /// What the two shadowing lights see of a point.
    pub fn both(&self, p: V3, n: V3, turn: f32) -> [f32; 2] {
        let turned = spin(turn);
        let key = self.lit_by(p, n, turned);
        [key, self.top.as_ref().map_or(key, |t| t.lit_by(p, n, turned))]
    }

    fn texel(&self, x: f32, y: f32) -> f32 {
        let c = |v: f32, n: usize| (v.max(0.0) as usize).min(n - 1);
        self.map.get(c(x, self.map.w), c(y, self.map.h)).0
    }

    /// Share of the sun a surface point sees, soft by the distance to what shades it.
    /// Is the sun seen from a point in the air? One look, for the light shafts.
    pub fn open(&self, p: V3) -> bool {
        let (x, y) = ((p.dot(self.right) - self.u0) * self.scale, (p.dot(self.up) - self.v0) * self.scale);
        !(x >= 0.0 && y >= 0.0 && x < self.map.w as f32 && y < self.map.h as f32)
            || self.texel(x, y) <= p.dot(self.sun) + 1.0 / self.scale
    }

    pub fn lit(&self, p: V3, n: V3, turn: f32) -> f32 {
        self.lit_by(p, n, spin(turn))
    }

    fn lit_by(&self, p: V3, n: V3, turned: Spin) -> f32 {
        let texel = 1.0 / self.scale;
        let n = if n.dot(self.sun) < 0.0 { n * -1.0 } else { n };
        let q = p + n * (texel * 1.5);
        let (x, y) = ((q.dot(self.right) - self.u0) * self.scale, (q.dot(self.up) - self.v0) * self.scale);
        if !(x >= 0.0 && y >= 0.0 && x < self.map.w as f32 && y < self.map.h as f32) {
            return 1.0;
        }
        let d = q.dot(self.sun) + texel * (1.0 + 2.5 * (1.0 - n.dot(self.sun).abs()));
        // how far above the point the blockers are gives the width of the soft edge
        let search = (0.12 * self.scale).clamp(2.0, 14.0);
        let (mut sum, mut hits) = (0.0, 0);
        for i in 0..8 {
            let (a, b) = turned.disc(i, 8);
            let h = self.texel(x + a * search, y + b * search);
            if h > d {
                sum += h;
                hits += 1;
            }
        }
        if hits == 0 && self.texel(x, y) <= d {
            return 1.0;
        }
        let gap = if hits > 0 { sum / hits as f32 - d } else { 0.0 };
        let soft = (gap * 0.012 * self.scale).clamp(0.9, 18.0);
        let free = (0..self.pcf)
            .filter(|&i| {
                let (a, b) = turned.disc(i, self.pcf);
                self.texel(x + a * soft, y + b * soft) <= d
            })
            .count();
        free as f32 / self.pcf as f32
    }
}

// ---------------------------------------------------------------- surfaces

/// A point of a scene triangle.
pub struct Hit {
    /// weights of the three corners
    pub w: [f32; 3],
    pub p: V3,
    pub n: V3,
    pub uv: [f32; 2],
    pub tan: [f32; 4],
}

fn point(geo: &Geo, pose: &Pose, src: u32, w: [f32; 3]) -> V3 {
    let t = geo.tri[src as usize].map(|i| i as usize);
    pose.pos[t[0]] * w[0] + pose.pos[t[1]] * w[1] + pose.pos[t[2]] * w[2]
}

pub fn hit(geo: &Geo, pose: &Pose, src: u32, w: [f32; 3]) -> Hit {
    let t = geo.tri[src as usize].map(|i| i as usize);
    let mix = |v: &[V3]| v[t[0]] * w[0] + v[t[1]] * w[1] + v[t[2]] * w[2];
    let n = mix(&pose.nrm);
    let uv = [0, 1].map(|c| geo.uv[t[0]][c] * w[0] + geo.uv[t[1]][c] * w[1] + geo.uv[t[2]][c] * w[2]);
    let mut tan = [0, 1, 2, 3].map(|c| geo.tan[t[0]][c] * w[0] + geo.tan[t[1]][c] * w[1] + geo.tan[t[2]][c] * w[2]);
    tan[3] = if tan[3] < 0.0 { -1.0 } else { 1.0 };
    Hit { w, p: mix(&pose.pos), n: if n.len() > 1e-9 { n.norm() } else { v3(0.0, 1.0, 0.0) }, uv, tan }
}

/// Colour of a surface point seen from `eye`. `lod`: mip level of its texture.
pub fn light(w: &World, src: u32, h: &Hit, eye: V3, sh: [f32; 2], ao: f32, lod: f32) -> (V3, f32) {
    let mi = w.geo.mat[src as usize] as usize;
    let m = &w.mats[mi];
    let tex = w.texs.get(mi).and_then(|x| x.as_ref()).map(|x| (x, lod));
    let mut s = surface(m, tex, h.uv, h.n, h.tan);
    // polished metal mirrors the studio as it is: grain in its normal only reads as noise
    if w.env.rig.is_some() && m.preset.is_some_and(|p| p.metal > 0.5 && p.wear == 0.0) {
        s.n = h.n;
    }
    let v = (eye - h.p).norm();
    let leafy = m.preset.is_some_and(|p| p.name == "leaf" || p.name == "moss");
    if let Some(rig) = &w.env.rig
        && !s.baked
    {
        let mut c = studio(rig, &s, v, sh, ao);
        if leafy {
            let n = if h.n.dot(v) < 0.0 { h.n } else { h.n * -1.0 };
            c += s.albedo.mul(rig.irradiance(n, &Rig::visibility(sh[0], sh[1]))) * (0.4 * ao);
        }
        return (c, s.alpha);
    }
    let [sh, _] = sh;
    // light filters through a crown: a leaf inside it is never wholly in the dark
    let (lit, sh, ao) = if leafy { (sh, sh.max(0.25), 0.4 + 0.6 * ao) } else { (sh, sh, ao) };
    // not on glass: a lit pane reads as milk
    let room = m.preset.is_none_or(|p| p.kind != crate::material::Kind::Glass);
    let room = if room { w.indoor.at(h.p, h.n, eye, Some((src, h.w))) } else { None };
    // in a room the walls also keep the sky's light out of corners and from under things
    let ao = room.map_or(ao, |r| ao * r.open);
    let lt = Light { key: 3.0, expo: 1.0, env: Some(w.env), sky: false };
    let mut c = shade(&s, h.p, v, w.sun, sh, ao, lt);
    let n = if h.n.dot(v) < 0.0 { h.n * -1.0 } else { h.n };
    if !s.baked && w.env.rig.is_none() && w.sun_col.max_elem() > 0.0 {
        // the sides away from the sun are as open as in the stills: more sky, and the light
        // the sunlit ground throws back, most of it from below and the side
        let up = v3(0.0, 1.0, 0.0);
        let ground = (w.sun_col * w.sun.y.max(0.0) + w.env.ambient(up)) * 0.25;
        let fill = w.env.ambient(n) + ground * (0.6 - 0.4 * n.y);
        // below one: nothing here knows that a street shuts out part of the sky
        c += (s.albedo * (1.0 - s.metal)).mul(fill) * (s.ao * ao * 0.7);
    }
    if (m.double_sided || leafy) && m.base[3] >= 0.999 {
        // leaves and blades let the sun through; a leaf against the light turns yellow-green,
        // but not one that something else keeps the sun from, like ivy before a wall
        let through = if leafy { v3(1.15, 1.3, 0.4) } else { V3::splat(0.55) };
        c += s.albedo.mul(through).mul(w.sun_col) * ((-n.dot(w.sun)).max(0.0) * lit);
    }
    if let Some(room) = room {
        c += (s.albedo * (1.0 - s.metal)).mul(room.arriving) * s.ao.max(0.25);
    }
    (c, s.alpha)
}

/// A surface under the studio rig.
pub(crate) fn studio(rig: &Rig, s: &Surf, v: V3, sh: [f32; 2], ao: f32) -> V3 {
    // a detail normal that turns away at a silhouette is bent back; flipping it would light it from below
    let d = s.n.dot(v);
    let n = if d < -0.35 {
        s.n * -1.0
    } else if d < 0.08 {
        (s.n + v * (0.08 - d)).norm()
    } else {
        s.n
    };
    let nv = n.dot(v).clamp(1e-3, 1.0);
    let vis = Rig::visibility(sh[0], sh[1]);
    let ao = (s.ao * ao).max(0.18);
    let f0 = V3::splat(0.04).lerp(s.albedo, s.metal);
    let fe = f0 + (V3::splat(1.0 - s.rough).max(f0) - f0) * (1.0 - nv).powi(5);
    let r = v * -1.0 + n * (2.0 * n.dot(v));
    // rough surfaces look around the mirror direction, towards the normal
    let r = r.lerp(n, s.rough * s.rough).norm();
    let spec = rig.radiance(r, s.rough * s.rough * 1.1, &vis).mul(fe) * (0.35 + 0.65 * ao);
    let diff = s.albedo * (1.0 - s.metal);
    diff.mul(rig.irradiance(n, &vis)) * ao + spec + s.emit
}

// ---------------------------------------------------------------- frame

/// Screen triangles of all scene triangles of the wanted kinds, in their order.
pub fn screen_tris(
    geo: &Geo,
    cam: &Cam,
    view: &[V3],
    w: f32,
    h: f32,
    want: impl Fn(usize, Kind) -> bool + Sync,
) -> Vec<Tri2> {
    const CHUNK: usize = 8192;
    let parts: Vec<Vec<Tri2>> = (0..geo.tri.len().div_ceil(CHUNK))
        .into_par_iter()
        .map(|c| {
            let mut out = Vec::new();
            for i in c * CHUNK..((c + 1) * CHUNK).min(geo.tri.len()) {
                if want(i, geo.kind[i]) {
                    let q = geo.tri[i].map(|k| view[k as usize]);
                    project(cam, q, w, h, i as u32, &mut out);
                }
            }
            out
        })
        .collect();
    parts.concat()
}

/// What one pixel shows in front.
#[derive(Clone, Copy)]
struct Front {
    n: V3,
    z: f32,
}

/// Mip level at one sample: how far the texture moves from this pixel to the next ones. Per triangle it
/// would be one level for a whole street, washed out in front and glittering far away.
fn lod(w: &World, t: &Tri2, at: (f32, f32), ss: usize, turn: f32) -> f32 {
    let mi = w.geo.mat[t.src as usize] as usize;
    let Some(Some(tex)) = w.texs.get(mi) else { return 0.0 };
    let uv = w.geo.tri[t.src as usize].map(|i| w.geo.uv[i as usize]);
    let look = |x: f32, y: f32| {
        let b = t.source(x, y);
        [0, 1].map(|c| b[0] * uv[0][c] + b[1] * uv[1][c] + b[2] * uv[2][c])
    };
    let (here, step) = (look(at.0, at.1), ss as f32);
    let size = tex.size() as f32;
    let far = |q: [f32; 2]| (q[0] - here[0]).hypot(q[1] - here[1]) * size;
    let (a, b) = (far(look(at.0 + step, at.1)), far(look(at.0, at.1 + step)));
    // seen flat, a pixel covers a long thin strip: half its length keeps it calm and still sharp
    let texels = a.min(b).max(a.max(b) * 0.5);
    // the noise hides the line where one level ends and the next begins
    (texels.max(1e-6).log2() + (turn - 0.5) * 0.8).clamp(0.0, 12.0)
}

/// Darkening of creases and contacts from the front depths.
fn occlusion(q: Quality, cam: &Cam, f: &[Front], width: usize, height: usize) -> Vec<f32> {
    let rays = |x: usize, y: usize, z: f32| {
        let r = cam.ray(x as f32 + 0.5, y as f32 + 0.5, width as f32, height as f32);
        cam.eye + r * (z / r.dot(cam.fwd))
    };
    const REACH: f32 = 0.6;
    const TURNS: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let taps = q.ao;
    let mut raw = vec![1.0f32; width * height];
    if taps == 0 {
        return raw;
    }
    // where every pixel is in space, worked out once for all who look at it
    let place: Vec<V3> = (0..width * height)
        .into_par_iter()
        .map(|i| if f[i].z.is_finite() { rays(i % width, i / width, f[i].z) } else { V3::ZERO })
        .collect();
    // two samples close enough in depth to belong to the same surface
    let near = |a: f32, z: f32| (a - z).abs() < 0.03 * z + 0.05;
    // the finer qualities ask every second pixel of a surface only: the smoothing below fills
    // the others from their neighbours. A thin thing without such neighbours asks for itself.
    let skip = |x: usize, y: usize, z: f32| {
        let is = |xx: usize, yy: usize| usize::from(near(f[yy * width + xx].z, z));
        q.ss > 1
            && (x + y) % 2 == 1
            && x > 0
            && y > 0
            && x + 1 < width
            && y + 1 < height
            && is(x - 1, y) + is(x + 1, y) + is(x, y - 1) + is(x, y + 1) >= 2
    };
    raw.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let c = f[y * width + x];
            if !c.z.is_finite() {
                continue;
            }
            if skip(x, y, c.z) {
                *out = f32::NAN;
                continue;
            }
            let p = place[y * width + x];
            let radius = (REACH / (c.z * cam.th) * height as f32 * 0.5).clamp(3.0, height as f32 * 0.08);
            // the smoothing takes in 4 by 4 pixels: those have to look in evenly spread directions,
            // all of them and also every second one, or waves run over the walls
            let k = TURNS[y % 4][x % 4];
            let turned = spin((k % 8) as f32 / 8.0 + (k / 8) as f32 / 16.0);
            let mut occ = 0.0;
            for i in 0..taps {
                let (a, b) = turned.disc(i, taps);
                let (sx, sy) = (x as f32 + a * radius, y as f32 + b * radius);
                if sx < 0.0 || sy < 0.0 || sx >= width as f32 || sy >= height as f32 {
                    continue;
                }
                let (sx, sy) = (sx as usize, sy as usize);
                let q = f[sy * width + sx];
                if !q.z.is_finite() {
                    continue;
                }
                let d = place[sy * width + sx] - p;
                let l = d.len();
                if l > 1e-5 && l < REACH * 2.0 {
                    occ += (d.dot(c.n) / l - 0.1).max(0.0) * (1.0 - l / (REACH * 2.0));
                }
            }
            *out = (1.0 - occ / taps as f32 * 2.4).clamp(0.3, 1.0);
        }
    });
    // smooth the noise, but not across edges of depth
    let mut ao = vec![1.0f32; width * height];
    ao.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let z = f[y * width + x].z;
            if !z.is_finite() {
                continue;
            }
            let (mut s, mut n) = (0.0, 0.0);
            for yy in y.saturating_sub(2)..(y + 2).min(height) {
                for xx in x.saturating_sub(2)..(x + 2).min(width) {
                    let v = raw[yy * width + xx];
                    if near(f[yy * width + xx].z, z) && !v.is_nan() {
                        s += v;
                        n += 1.0;
                    }
                }
            }
            *out = if n > 0.0 { s / n } else { raw[y * width + x] };
        }
    });
    ao
}

/// The sky without clouds, with the disc of the sun.
pub fn sky(w: &World, d: V3) -> V3 {
    let mut c = w.env.background(d);
    if w.env.rig.is_some() {
        return c;
    }
    if w.sun_col.max_elem() > 0.0 {
        let a = d.dot(w.sun);
        if a > 0.999 {
            let disc = crate::math::smoothstep(0.999_86, 0.999_92, a);
            let glow = ((a - 0.999) * 1000.0).powi(4) * 0.12;
            c += w.sun_col * (disc * 3.0 + glow);
        }
    }
    c
}

/// The floor as the mirrored camera sees the scene in it: colour and, per pixel, how far above
/// the floor the reflected thing is.
struct Gloss {
    w: usize,
    h: usize,
    /// sharper to blurrier copies: colour and height
    levels: Vec<(usize, usize, Vec<(V3, f32)>)>,
}

impl Gloss {
    fn new(f: Frame, cam: &Cam, floor: f32, reach: f32) -> Gloss {
        // higher than this the floor is equally blurred, so the sky does not count as more
        let cap = reach / 2.2;
        let (w, h) = (f.w, f.h);
        let m = mirrored(cam, floor);
        let px: Vec<(V3, f32)> = (0..w * h)
            .into_par_iter()
            .map(|i| {
                let z = f.z[i];
                let height = if z.is_finite() {
                    let rd = m.ray((i % w) as f32 + 0.5, (i / w) as f32 + 0.5, w as f32, h as f32);
                    (m.eye.y + rd.y * z / rd.dot(m.fwd) - floor).clamp(0.0, cap)
                } else {
                    cap
                };
                (f.rgb[i], height)
            })
            .collect();
        let mut levels = vec![(w, h, px)];
        while levels.len() < 5 {
            let (lw, lh, px) = &levels[levels.len() - 1];
            if *lw <= 4 || *lh <= 4 {
                break;
            }
            let (nw, nh) = (lw / 2, lh / 2);
            let next = (0..nw * nh)
                .into_par_iter()
                .map(|i| {
                    let (x, y) = (i % nw, i / nw);
                    let (mut c, mut up) = (V3::ZERO, f32::MAX);
                    for k in 0..4 {
                        let p = px[(2 * y + k / 2) * lw + 2 * x + k % 2];
                        c += p.0 * 0.25;
                        up = up.min(p.1);
                    }
                    (c, up)
                })
                .collect();
            levels.push((nw, nh, next));
        }
        Gloss { w, h, levels }
    }

    fn at(&self, level: usize, u: f32, v: f32) -> (V3, f32) {
        let (w, h, px) = &self.levels[level];
        let x = (u * *w as f32 - 0.5).clamp(0.0, *w as f32 - 1.0);
        let y = (v * *h as f32 - 0.5).clamp(0.0, *h as f32 - 1.0);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| px[y * w + x];
        let c = p(x0, y0).0.lerp(p(x1, y0).0, tx).lerp(p(x0, y1).0.lerp(p(x1, y1).0, tx), ty);
        let up = |x: usize, y: usize| p(x, y).1;
        let near = |y: usize| up(x0, y) + (up(x1, y) - up(x0, y)) * tx;
        (c, near(y0) + (near(y1) - near(y0)) * ty)
    }

    /// The reflection at picture place (`u`, `v`), blurrier the higher the thing above the floor.
    fn look(&self, u: f32, v: f32, reach: f32, turn: f32) -> V3 {
        // levels are counted from half the picture size; the first kept one is level 1
        let top = self.levels.len();
        // the lowest thing nearby decides how sharp the floor is here
        let near = self.at((top - 1).min(2), u, v).1.min(self.at(0, u, v).1);
        let spread = (near / reach * 2.2).clamp(0.0, 1.0);
        // between two levels, or the steps show as square blocks in the floor
        let level = (spread * top as f32 * 0.8 + 1.0).min(top as f32);
        let turned = spin(turn);
        let ring = |level: usize| {
            let step = (1usize << level) as f32 * 0.4;
            let mut c = V3::ZERO;
            for i in 0..8 {
                let (a, b) = turned.disc(i, 8);
                c += self.at(level - 1, u + a * step / self.w as f32, v + b * step / self.h as f32).0;
            }
            c * 0.125
        };
        let low = level as usize;
        ring(low).lerp(ring((low + 1).min(top)), level - low as f32)
    }
}

/// Floor or sky behind everything: colour and depth of pixel position (`x`, `y`).
#[allow(clippy::too_many_arguments)]
fn behind(
    w: &World,
    cam: &Cam,
    sh: &Shadow,
    gloss: Option<&Gloss>,
    ao: f32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    turn: f32,
) -> (V3, f32) {
    let rd = cam.ray(x, y, width, height);
    if let Some((floor, t)) = floor_at(w, cam, rd) {
        let p = cam.eye + rd * t;
        let up = v3(0.0, 1.0, 0.0);
        let far = (w.bounds.size().max_elem() * 6.0).max(20.0);
        let fade = crate::math::smoothstep(far * 0.2, far, t);
        let z = t * rd.dot(cam.fwd);
        let c = match &w.env.rig {
            Some(rig) => {
                // dark polished stone: mostly a mirror at flat angles
                let [key, top] = sh.both(p, up, turn);
                let vis = Rig::visibility(key, top);
                let nv = (-rd.y).clamp(0.0, 1.0);
                let fres = 0.07 + 0.62 * (1.0 - nv).powf(3.6);
                let contact = ao * ao;
                let mut c = rig.irradiance(up, &vis) * (0.016 * contact);
                let r = v3(rd.x, -rd.y, rd.z);
                let seen = match gloss {
                    Some(g) => {
                        let reach = (w.bounds.max.y - floor).max(0.2);
                        g.look(x / width, y / height, reach, turn)
                    }
                    None => sky(w, r),
                };
                c += seen * (fres * (0.4 + 0.6 * contact));
                c.lerp(Rig::backdrop(rd, cam.fwd), fade)
            }
            None => {
                let lit = sh.lit(p, up, turn);
                (w.env.ground(lit) * (0.45 + 0.55 * ao)).lerp(sky(w, rd), fade)
            }
        };
        return (c, z);
    }
    match &w.env.rig {
        Some(_) => (Rig::backdrop(rd, cam.fwd), f32::INFINITY),
        None => (sky(w, rd), f32::INFINITY),
    }
}

/// Where a ray from the camera meets the drawn floor.
fn floor_at(w: &World, cam: &Cam, rd: V3) -> Option<(f32, f32)> {
    let floor = w.ground?;
    (rd.y < -1e-4 && cam.eye.y > floor).then_some((floor, (floor - cam.eye.y) / rd.y))
}

/// The solid picture at one moment. `before`: camera and corners when the shutter opened.
pub fn solid(
    w: &World,
    cam: &Cam,
    pose: &Pose,
    before: (&Cam, &Pose),
    sh: &Shadow,
    width: usize,
    height: usize,
) -> Frame {
    // the polished floor of the studio shows the scene a second time: it is never sharper than
    // a quarter of the size, seen at two samples a side
    let gloss = match (&w.env.rig, w.ground) {
        (Some(_), Some(floor)) if cam.eye.y > floor => {
            let m = mirrored(cam, floor);
            let mut q = w.quality;
            (q.ss, q.ao) = (2, 0);
            let (gw, gh) = ((width / 4).max(8), (height / 4).max(8));
            let seen = solid_above(w, q, &m, pose, sh, floor, gw, gh);
            Some(Gloss::new(seen, cam, floor, (w.bounds.max.y - floor).max(0.2)))
        }
        _ => None,
    };
    render(w, w.quality, cam, pose, before, sh, width, height, None, gloss.as_ref())
}

/// What is higher than `level`, without motion: the picture for a reflection.
#[allow(clippy::too_many_arguments)]
pub fn solid_above(
    w: &World,
    q: Quality,
    cam: &Cam,
    pose: &Pose,
    sh: &Shadow,
    level: f32,
    width: usize,
    height: usize,
) -> Frame {
    render(w, q, cam, pose, (cam, pose), sh, width, height, Some(level), None)
}

#[allow(clippy::too_many_arguments)]
fn render(
    w: &World,
    q: Quality,
    cam: &Cam,
    pose: &Pose,
    before: (&Cam, &Pose),
    sh: &Shadow,
    width: usize,
    height: usize,
    above: Option<f32>,
    gloss: Option<&Gloss>,
) -> Frame {
    let lap = lapper(if above.is_some() { "mirror" } else { "main" });
    let ss = q.ss;
    let (sw, sh_) = (width * ss, height * ss);
    let view: Vec<V3> = pose.pos.par_iter().map(|p| cam.view(*p)).collect();
    let tris = screen_tris(w.geo, cam, &view, sw as f32, sh_ as f32, |i, k| {
        k == Kind::Solid && above.is_none_or(|l| w.geo.tri[i].iter().any(|&v| pose.pos[v as usize].y >= l))
    });
    let buf = Buffer::fill_cut(&tris, sw, sh_, |t, x, y| solid_at(w, t, x, y));
    lap("raster");
    // the sample of every pixel nearest to its middle that shows something
    let mut order: Vec<(usize, usize)> = (0..ss * ss).map(|i| (i % ss, i / ss)).collect();
    let mid = |p: &(usize, usize)| (2 * p.0 + 1).abs_diff(ss).pow(2) + (2 * p.1 + 1).abs_diff(ss).pow(2);
    order.sort_by_key(mid);
    let size = (width as f32, height as f32);
    let mut front = vec![Front { n: V3::ZERO, z: f32::INFINITY }; width * height];
    let mut vel = vec![[0.0f32; 2]; width * height];
    front.par_chunks_mut(width).zip(vel.par_chunks_mut(width)).enumerate().for_each(|(y, (row, vrow))| {
        for x in 0..width {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let found = order.iter().find_map(|&(i, j)| {
                let (sx, sy) = (x * ss + i, y * ss + j);
                let (iz, id) = buf.get(sx, sy);
                (id != NONE).then_some((sx, sy, iz, id))
            });
            let (now, then) = match found {
                Some((sx, sy, iz, id)) => {
                    let t = &tris[id as usize];
                    let bary = t.source(sx as f32 + 0.5, sy as f32 + 0.5);
                    let h = hit(w.geo, pose, t.src, bary);
                    let v = (cam.eye - h.p).norm();
                    row[x] = Front { n: if h.n.dot(v) < 0.0 { h.n * -1.0 } else { h.n }, z: 1.0 / iz };
                    (h.p, point(w.geo, before.1, t.src, bary))
                }
                None => {
                    // the floor takes part in the depth so that occlusion and effects see it
                    let rd = cam.ray(px, py, size.0, size.1);
                    let far = match floor_at(w, cam, rd) {
                        Some((_, t)) if above.is_none() => {
                            row[x] = Front { n: v3(0.0, 1.0, 0.0), z: t * rd.dot(cam.fwd) };
                            cam.eye + rd * t
                        }
                        _ => cam.eye + rd * 1e4,
                    };
                    (far, far)
                }
            };
            let a = cam.view(now);
            let b = before.0.view(then);
            if a.z > cam.near && b.z > cam.near {
                let (ax, ay) = cam.screen(a, size.0, size.1);
                let (bx, by) = before.0.screen(b, size.0, size.1);
                vrow[x] = [ax - bx, ay - by];
            }
        }
    });
    lap("front");
    let ao = occlusion(q, cam, &front, width, height);
    lap("ao");
    let mut rgb = vec![V3::ZERO; width * height];
    let mut depth = vec![f32::INFINITY; width * height];
    rgb.par_chunks_mut(width).zip(depth.par_chunks_mut(width)).enumerate().for_each(|(y, (row, zrow))| {
        for x in 0..width {
            let turn = noise(x, y);
            let k = y * width + x;
            // one group per material: (material, first sample, number of samples)
            let mut groups = [(0u32, 0usize, 0usize, NONE, 0usize); 9];
            let mut n = 0;
            let mut empty = 0;
            for &(i, j) in &order {
                let (sx, sy) = (x * ss + i, y * ss + j);
                let id = buf.get(sx, sy).1;
                if id == NONE {
                    empty += 1;
                    continue;
                }
                let mat = w.geo.mat[tris[id as usize].src as usize];
                match groups[..n].iter_mut().find(|g| g.0 == mat) {
                    Some(g) => g.4 += 1,
                    None => {
                        groups[n] = (mat, sx, sy, id, 1);
                        n += 1;
                    }
                }
            }
            let mut c = V3::ZERO;
            let mut z = front[k].z;
            for &(_, sx, sy, id, count) in &groups[..n] {
                let t = &tris[id as usize];
                let at = (sx as f32 + 0.5, sy as f32 + 0.5);
                let h = hit(w.geo, pose, t.src, t.source(at.0, at.1));
                let shade_at = sh.both(h.p, h.n, turn);
                c += light(w, t.src, &h, cam.eye, shade_at, ao[k], lod(w, t, at, ss, turn)).0 * count as f32;
            }
            if empty > 0 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (b, bz) = behind(w, cam, sh, gloss, ao[k], px, py, size.0, size.1, turn);
                c += b * empty as f32;
                if n == 0 {
                    z = bz;
                }
            }
            row[x] = c / (ss * ss) as f32;
            zrow[x] = z;
        }
    });
    lap("shade");
    Frame { w: width, h: height, rgb, z: depth, vel }
}

/// Times of the passes on stderr when `FORGE_PROF` is set.
pub(super) fn lapper(of: &'static str) -> impl Fn(&str) {
    let on = std::env::var_os("FORGE_PROF").is_some();
    let clock = std::cell::Cell::new(std::time::Instant::now());
    move |what| {
        if on {
            eprintln!("    {of}.{what} {:?}", clock.replace(std::time::Instant::now()).elapsed());
        }
    }
}

/// Blend glass over the solid picture, far panes first.
pub fn glass(w: &World, cam: &Cam, pose: &Pose, sh: &Shadow, f: &mut Frame) {
    let view: Vec<V3> = pose.pos.par_iter().map(|p| cam.view(*p)).collect();
    let mut tris = screen_tris(w.geo, cam, &view, f.w as f32, f.h as f32, |_, k| k == Kind::Glass);
    tris.sort_by(|a, b| {
        let far = |t: &Tri2| t.iz[0] + t.iz[1] + t.iz[2];
        far(a).total_cmp(&far(b)).then(a.src.cmp(&b.src))
    });
    for t in &tris {
        let span = |v: &[f32; 3], n: usize| {
            let lo = v[0].min(v[1]).min(v[2]).max(0.0) as usize;
            let hi = (v[0].max(v[1]).max(v[2]).ceil().max(0.0) as usize).min(n);
            lo.min(n)..hi
        };
        for y in span(&t.y, f.h) {
            for x in span(&t.x, f.w) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let Some(wt) = t.weights(px, py) else { continue };
                if wt.iter().any(|v| *v < -1e-5) {
                    continue;
                }
                let iz = wt[0] * t.iz[0] + wt[1] * t.iz[1] + wt[2] * t.iz[2];
                let k = y * f.w + x;
                if 1.0 / iz >= f.z[k] {
                    continue;
                }
                let h = hit(w.geo, pose, t.src, t.source(px, py));
                let lit = sh.both(h.p, h.n, noise(x, y));
                let (c, alpha) = light(w, t.src, &h, cam.eye, lit, 1.0, 0.0);
                let v = (cam.eye - h.p).norm();
                let fres = 0.04 + 0.96 * (1.0 - h.n.dot(v).abs()).clamp(0.0, 1.0).powi(5);
                let a = (alpha + fres).clamp(0.0, 1.0);
                f.rgb[k] = f.rgb[k].lerp(c, a);
            }
        }
    }
}
