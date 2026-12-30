//! Software preview renderer: 2×2 views (front, side, top, 3/4), supersampled, with a shadow-mapped
//! key light, hemisphere ambient, screen-space AO, GGX specular with an environment for metals,
//! normal maps, glass blending, ACES tone mapping and view labels.

use crate::material::{Material, srgb_to_lin};
use crate::math::{V3, v3};
use crate::pipeline::Model;
use crate::tex::Tex;

pub struct Img {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

/// One triangle vertex in world space.
#[derive(Clone, Copy)]
struct Vx {
    p: V3,
    n: V3,
    t: [f32; 4],
    uv: [f32; 2],
}

#[derive(Clone)]
struct Tri {
    v: [Vx; 3],
    mat: usize,
}

#[derive(Clone, Copy)]
struct Cam {
    eye: V3,
    fwd: V3,
    right: V3,
    up: V3,
    persp: bool,
    /// ortho: half height in metres; persp: tan(fov/2)
    scale: f32,
    /// width of the picture through its height
    aspect: f32,
}

impl Cam {
    /// World -> (screen x, screen y in -1..1, depth along fwd).
    fn project(&self, p: V3) -> (f32, f32, f32) {
        let d = p - self.eye;
        let z = d.dot(self.fwd);
        let (x, y) = (d.dot(self.right), d.dot(self.up));
        if self.persp {
            let zz = z.max(1e-4);
            (x / (zz * self.scale * self.aspect), y / (zz * self.scale), z)
        } else {
            (x / (self.scale * self.aspect), y / self.scale, z)
        }
    }
    fn ray_dir(&self, p: V3) -> V3 {
        if self.persp { (p - self.eye).norm() } else { self.fwd }
    }
}

fn look(eye: V3, target: V3, persp: bool, scale: f32) -> Cam {
    let fwd = (target - eye).norm();
    let wup = if fwd.y.abs() > 0.99 { v3(0.0, 0.0, -1.0) } else { v3(0.0, 1.0, 0.0) };
    let right = fwd.cross(wup).norm();
    let up = right.cross(fwd);
    Cam { eye, fwd, right, up, persp, scale, aspect: 1.0 }
}

// ---------------------------------------------------------------- shadow map

struct Shadow {
    cam: Cam,
    n: usize,
    depth: Vec<f32>,
    radius: f32,
}

impl Shadow {
    fn build(tris: &[Tri], mats: &[Material], center: V3, radius: f32, l: V3) -> Shadow {
        let n = 1024;
        let cam = look(center + l * (radius * 4.0), center, false, radius * 1.05);
        let mut depth = vec![f32::MAX; n * n];
        for t in tris {
            let q = t.v.each_ref().map(|v| {
                let (x, y, z) = cam.project(v.p);
                ((x * 0.5 + 0.5) * n as f32, (0.5 - y * 0.5) * n as f32, z)
            });
            raster(&q, n, n, |x, y, b, z| {
                let i = y * n + x;
                if z < depth[i] && !hole(t, mats, b) {
                    depth[i] = z;
                }
            });
        }
        Shadow { cam, n, depth, radius }
    }
    /// A second, finer map around what a close-up shows: the nearer half of the points `seen` (depth, place).
    /// None when the map of the whole model is fine enough. Its size and place go in steps, so that the
    /// shadows of a film stand still while the camera moves.
    fn closer(&self, tris: &[Tri], mats: &[Material], mut seen: Vec<(f32, V3)>, l: V3) -> Option<Shadow> {
        if seen.is_empty() {
            return None;
        }
        seen.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        seen.truncate(seen.len() * 6 / 10 + 1);
        let at = |p: V3| (p.dot(self.cam.right), p.dot(self.cam.up), p.dot(self.cam.fwd));
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (_, p) in &seen {
            let q = at(*p);
            for (k, q) in [q.0, q.1, q.2].into_iter().enumerate() {
                (lo[k], hi[k]) = (lo[k].min(q), hi[k].max(q));
            }
        }
        let half = ((hi[0] - lo[0]).max(hi[1] - lo[1]) * 0.55).max(self.radius * 0.01);
        let radius = ((half.log2() * 2.0).ceil() / 2.0).exp2();
        if radius > self.radius * 0.5 {
            return None;
        }
        let step = radius / 16.0;
        let mid = |k: usize| ((lo[k] + hi[k]) * 0.5 / step).round() * step;
        let c = self.cam.right * mid(0) + self.cam.up * mid(1) + self.cam.fwd * mid(2);
        Some(Shadow::build(tris, mats, c, radius, l))
    }
    /// 1 = lit, 0 = shadowed: 3×3 texels, weighted by where the point lies between them, so an edge has no steps.
    /// `nl`: how directly the light meets the surface. The second value falls to 0 at the rim of the map.
    fn lit(&self, p: V3, nrm: V3, nl: f32) -> (f32, f32) {
        let (x, y, z) = self.cam.project(p + nrm * (self.radius * 0.002));
        let z = z - self.radius * (0.004 + 0.01 * (1.0 - nl));
        let n = self.n as i32;
        let (fx, fy) = ((x * 0.5 + 0.5) * n as f32 - 0.5, (0.5 - y * 0.5) * n as f32 - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let w = |f: f32| [1.0 - f, 1.0, 1.0, f];
        let (wx, wy) = (w(fx - ix), w(fy - iy));
        let mut s = 0.0;
        let cols = [-1, 0, 1, 2].map(|dx| (ix as i32 + dx).clamp(0, n - 1) as usize);
        for (dy, wy) in (-1..).zip(wy) {
            let row = &self.depth[((iy as i32 + dy).clamp(0, n - 1) * n) as usize..][..n as usize];
            for (c, wx) in cols.into_iter().zip(wx) {
                s += if z <= row[c] { wx * wy } else { 0.0 };
            }
        }
        (s / 9.0, ((1.0 - x.abs().max(y.abs())) * 10.0).clamp(0.0, 1.0))
    }
}

/// Distance along the view at a pixel. In perspective its inverse is what runs straight across the picture:
/// without that a long board lets the things behind it through.
fn depth_at(persp: bool, q: &[(f32, f32, f32)], b: [f32; 3], z: f32) -> f32 {
    if !persp || q.iter().any(|q| q.2 < 1e-4) {
        return z;
    }
    1.0 / (b[0] / q[0].2 + b[1] / q[1].2 + b[2] / q[2].2)
}

/// Is the point of `t` at these weights cut out of its material?
fn hole(t: &Tri, mats: &[Material], b: [f32; 3]) -> bool {
    let m = &mats[t.mat];
    m.cutout() && m.hole([0, 1].map(|c| t.v[0].uv[c] * b[0] + t.v[1].uv[c] * b[1] + t.v[2].uv[c] * b[2]))
}

/// Rasterize a screen triangle; calls `f(x, y, bary, depth)` per covered pixel centre.
fn raster(q: &[(f32, f32, f32)], w: usize, h: usize, mut f: impl FnMut(usize, usize, [f32; 3], f32)) {
    let (a, b, c) = (q[0], q[1], q[2]);
    let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    if area.abs() < 1e-9 {
        return;
    }
    let minx = a.0.min(b.0).min(c.0).floor().max(0.0) as i32;
    let maxx = a.0.max(b.0).max(c.0).ceil().min(w as f32 - 1.0) as i32;
    let miny = a.1.min(b.1).min(c.1).floor().max(0.0) as i32;
    let maxy = a.1.max(b.1).max(c.1).ceil().min(h as f32 - 1.0) as i32;
    if minx > maxx || miny > maxy {
        return;
    }
    let inv = 1.0 / area;
    for y in miny..=maxy {
        let py = y as f32 + 0.5;
        for x in minx..=maxx {
            let px = x as f32 + 0.5;
            let w0 = ((b.0 - px) * (c.1 - py) - (b.1 - py) * (c.0 - px)) * inv;
            let w1 = ((c.0 - px) * (a.1 - py) - (c.1 - py) * (a.0 - px)) * inv;
            let w2 = 1.0 - w0 - w1;
            if w0 < -1e-6 || w1 < -1e-6 || w2 < -1e-6 {
                continue;
            }
            let z = w0 * a.2 + w1 * b.2 + w2 * c.2;
            f(x as usize, y as usize, [w0, w1, w2], z);
        }
    }
}

// ---------------------------------------------------------------- shading

pub(crate) struct Surf {
    pub(crate) albedo: V3,
    pub(crate) rough: f32,
    pub(crate) metal: f32,
    pub(crate) ao: f32,
    pub(crate) emit: V3,
    pub(crate) alpha: f32,
    pub(crate) n: V3,
    /// photo texture: its light is already in the pixels
    pub(crate) baked: bool,
}

/// One box-filtered level of a baked texture.
struct Level {
    n: usize,
    base: Vec<u8>,
    orm: Vec<u8>,
    nrm: Vec<u8>,
    emit: Option<Vec<u8>>,
}

/// Mip chain for the preview: level 0 borrows the texture, coarser levels are 2×2 box filtered.
/// Averaged normal maps get shorter; that lost detail is moved into roughness (Toksvig).
pub(crate) struct Mips<'a> {
    t: &'a Tex,
    lv: Vec<Level>,
}

fn down(src: &[u8], n: usize, ch: usize) -> Vec<u8> {
    let m = n / 2;
    let mut out = vec![0u8; m * m * ch];
    for y in 0..m {
        for x in 0..m {
            for c in 0..ch {
                let at = |xx: usize, yy: usize| src[(yy * n + xx) * ch + c] as u32;
                let s = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                out[(y * m + x) * ch + c] = ((s + 2) / 4) as u8;
            }
        }
    }
    out
}

impl<'a> Mips<'a> {
    /// texels along one side of the full picture
    pub(crate) fn size(&self) -> usize {
        self.t.size
    }

    pub(crate) fn new(t: &'a Tex) -> Mips<'a> {
        let mut lv: Vec<Level> = vec![];
        let mut n = t.size;
        let px = t.px();
        while n > 8 && lv.len() < 7 {
            let (b, o, nr, e) = match lv.last() {
                Some(l) => (&l.base, &l.orm, &l.nrm, l.emit.as_ref()),
                None => (&px.base, &px.orm, &px.nrm, px.emit.as_ref()),
            };
            let mut l = Level {
                n: n / 2,
                base: down(b, n, 4),
                orm: down(o, n, 3),
                nrm: down(nr, n, 3),
                emit: e.map(|e| down(e, n, 3)),
            };
            for i in 0..l.n * l.n {
                let q = &l.nrm[i * 3..i * 3 + 3];
                let v = v3(q[0] as f32 / 127.5 - 1.0, q[1] as f32 / 127.5 - 1.0, q[2] as f32 / 127.5 - 1.0);
                let len = v.len().clamp(0.05, 1.0);
                let var = (1.0 - len) / len;
                let r = l.orm[i * 3 + 1] as f32 / 255.0;
                l.orm[i * 3 + 1] = ((r * r + var * 0.5).sqrt().min(1.0) * 255.0) as u8;
            }
            n /= 2;
            lv.push(l);
        }
        Mips { t, lv }
    }
    fn level(&self, k: usize) -> (usize, &[u8], &[u8], &[u8], Option<&[u8]>) {
        match k.checked_sub(1).and_then(|k| self.lv.get(k).or(self.lv.last())) {
            Some(l) if k > 0 => (l.n, &l.base, &l.orm, &l.nrm, l.emit.as_deref()),
            _ => {
                let px = self.t.px();
                (self.t.size, &px.base, &px.orm, &px.nrm, px.emit.as_deref())
            }
        }
    }
}

/// Mip level for a triangle: texels per screen pixel.
fn tri_lod(t: &Tri, q: &[(f32, f32, f32)], n: usize) -> f32 {
    let (a, b, c) = (t.v[0].uv, t.v[1].uv, t.v[2].uv);
    let uva = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5 * (n * n) as f32;
    let pxa = ((q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[1].1 - q[0].1) * (q[2].0 - q[0].0)).abs() * 0.5;
    (0.5 * (uva / pxa.max(1e-6)).log2()).max(0.0)
}

fn lin3(c: [f32; 3]) -> V3 {
    v3(srgb_to_lin(c[0]), srgb_to_lin(c[1]), srgb_to_lin(c[2]))
}

pub(crate) fn surface(m: &Material, tex: Option<(&Mips, f32)>, uv: [f32; 2], n: V3, t: [f32; 4]) -> Surf {
    let mut s = Surf {
        albedo: v3(m.base[0], m.base[1], m.base[2]),
        rough: m.rough.clamp(0.03, 1.0),
        metal: m.metal.clamp(0.0, 1.0),
        ao: 1.0,
        emit: v3(m.emissive[0], m.emissive[1], m.emissive[2]),
        alpha: m.base[3],
        n,
        baked: m.key.starts_with("photo"),
    };
    if let Some((mp, lod)) = tex {
        let (nn, tb, to, tnr, te) = mp.level(lod.round() as usize);
        let (u, v) = (uv[0], -uv[1]);
        // mixed from the four texels around the point: a close-up shows no square pixels
        let cell = |f: f32| {
            let f = (f - f.floor()) * nn as f32 - 0.5;
            let i = f.floor();
            ((i as isize).rem_euclid(nn as isize) as usize, (i as isize + 1).rem_euclid(nn as isize) as usize, f - i)
        };
        let ((x0, x1, fx), (y0, y1, fy)) = (cell(u), cell(v));
        let at = [y0 * nn + x0, y0 * nn + x1, y1 * nn + x0, y1 * nn + x1];
        let w = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        let mix = |px: &[u8], ch: usize, c: usize| -> f32 {
            at.iter().zip(w).map(|(&i, w)| px[i * ch + c] as f32 * w).sum::<f32>()
        };
        let mix3 = |px: &[u8], ch: usize, k: f32| [mix(px, ch, 0) * k, mix(px, ch, 1) * k, mix(px, ch, 2) * k];
        const B: f32 = 1.0 / 255.0;
        s.albedo = lin3(mix3(tb, 4, B)).mul(s.albedo);
        s.alpha *= mix(tb, 4, 3) * B;
        let o = mix3(to, 3, B);
        s.ao = o[0];
        s.rough = (o[1] * m.rough).clamp(0.03, 1.0);
        s.metal = (o[2] * m.metal).clamp(0.0, 1.0);
        if let Some(e) = te {
            let k = if s.emit.max_elem() > 0.0 { s.emit.max_elem().max(1.0) } else { 1.0 };
            s.emit = lin3(mix3(e, 3, B)) * k;
        }
        let nm = mix3(tnr, 3, 1.0 / 127.5);
        let tn = v3(nm[0] - 1.0, nm[1] - 1.0, nm[2] - 1.0);
        let tt = v3(t[0], t[1], t[2]);
        if tt.len() > 0.5 {
            let bt = n.cross(tt) * t[3];
            let p = tt * tn.x + bt * tn.y + n * tn.z;
            if p.len() > 1e-6 {
                s.n = p.norm();
            }
        }
    }
    s
}

fn env(r: V3, rough: f32) -> V3 {
    let y = r.y;
    let sky = v3(0.75, 0.82, 0.95).lerp(v3(0.35, 0.45, 0.65), y.max(0.0).powf(0.6));
    let hor = v3(0.95, 0.92, 0.88);
    let ground = v3(0.16, 0.14, 0.13);
    let sharp = if y >= 0.0 { hor.lerp(sky, (y * 3.0).min(1.0)) } else { hor.lerp(ground, (-y * 4.0).min(1.0)) };
    // a soft box light up front-left
    let sb = (r.dot(v3(-0.45, 0.7, 0.55).norm()) - 0.9).max(0.0) * 25.0;
    let sharp = sharp + V3::splat(sb);
    sharp.lerp(v3(0.5, 0.52, 0.55), rough * rough)
}

pub(crate) fn shade(s: &Surf, p: V3, v: V3, l: V3, lit: f32, ssao: f32, lt: Light) -> V3 {
    let n = if s.n.dot(v) < 0.0 { s.n * -1.0 } else { s.n };
    let nl = n.dot(l).max(0.0);
    if s.baked {
        // show the photo as it was taken: only a soft shape cue and the shadow, then undo the
        // tone curve so a photo pixel comes out as itself
        let k = (0.78 + 0.3 * nl * lit) * (0.6 + 0.4 * s.ao * ssao);
        let c = s.albedo * k;
        return v3(untone(c.x), untone(c.y), untone(c.z));
    }
    let nv = n.dot(v).max(1e-3);
    let h = (l + v).norm();
    let nh = n.dot(h).max(0.0);
    let a = s.rough * s.rough;
    let a2 = a * a;
    let d = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.0) + 1.0).powi(2));
    let k = (s.rough + 1.0).powi(2) / 8.0;
    let g = (nv / (nv * (1.0 - k) + k)) * (nl / (nl * (1.0 - k) + k));
    let f0 = V3::splat(0.04).lerp(s.albedo, s.metal);
    let fr = |c: f32| f0 + (V3::splat(1.0) - f0) * (1.0 - c).powi(5);
    let f = fr(h.dot(v).max(0.0));
    let spec = f * (d * g / (4.0 * nv * nl.max(1e-3))).min(40.0);
    let diff = s.albedo * (1.0 - s.metal);
    if let Some(rig) = lt.env.and_then(|e| e.rig.as_ref()) {
        return crate::cine::render::studio(rig, s, v, [lit, lit], ssao);
    }
    if let Some(e) = lt.env {
        // image-based light: the sun as key, the sky as ambient light and reflection
        let ao = s.ao * ssao;
        let direct = (diff.mul(V3::splat(1.0) - f) + spec).mul(e.sun_col()) * (nl * lit);
        let r = v * -1.0 + n * (2.0 * n.dot(v));
        let fe = f0 + (V3::splat(1.0 - s.rough).max(f0) - f0) * (1.0 - nv).powi(5);
        let spec_amb = e.spec(r, s.rough).mul(fe) * (ao * (0.35 + 0.65 * lit.max(0.4)));
        return direct + diff.mul(e.ambient(n)) * ao + spec_amb + s.emit;
    }
    let direct = (diff.mul(V3::splat(1.0) - f) + spec) * (nl * lit * lt.key);
    let ao = s.ao * ssao;
    let sky = v3(0.5, 0.56, 0.68).lerp(v3(0.28, 0.25, 0.22), (0.5 - n.y * 0.5).clamp(0.0, 1.0));
    let fill = (n.dot(v3(0.6, 0.3, -0.4).norm()).max(0.0)) * 0.35;
    let amb = diff.mul(sky * 1.1 + V3::splat(fill)) * ao;
    let r = v * -1.0 + n * (2.0 * n.dot(v));
    let fe = f0 + (V3::splat(1.0 - s.rough).max(f0) - f0) * (1.0 - nv).powi(5);
    let spec_amb = env(r, s.rough).mul(fe) * (ao * (0.35 + 0.65 * lit.max(0.4)));
    let _ = p;
    (direct + amb + spec_amb) * lt.expo + s.emit
}

#[derive(Clone, Copy)]
pub(crate) struct Light<'a> {
    /// key light strength
    pub(crate) key: f32,
    /// scales key and ambient light together
    pub(crate) expo: f32,
    /// image-based light of an `env` line (replaces key and ambient light)
    pub(crate) env: Option<&'a crate::env::Env>,
    /// a sky with clouds behind buildings and streets instead of the studio sweep
    pub(crate) sky: bool,
}

/// Objects get a bright product-shot light that makes metal, lacquer and wood read like a studio
/// photo. A scene with people gets a softer, darker portrait light, so a garment's lit front shows
/// about its own colour (the product light washed tan out to yellow). Exported colours are the
/// same either way.
fn key_light(model: &Model) -> Light<'static> {
    let sky = model.nature.as_ref().is_some_and(|n| n.sky);
    if model.nodes.iter().any(|n| n.skin.is_some()) {
        Light { key: 2.0, expo: 0.85, env: None, sky }
    } else {
        Light { key: 3.0, expo: 1.0, env: None, sky }
    }
}

pub(crate) fn aces(x: f32) -> f32 {
    let (a, b, c, d, e) = (2.51, 0.03, 2.43, 0.59, 0.14);
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

/// Inverse of `aces(x * 0.9)`: the linear value that the tone curve maps to `y`.
pub(crate) fn untone(y: f32) -> f32 {
    let y = y.clamp(0.0, 0.98);
    let (a, b) = (2.51 - 2.43 * y, 0.03 - 0.59 * y);
    let z = (-b + (b * b + 4.0 * a * 0.14 * y).sqrt()) / (2.0 * a);
    z / 0.9
}

fn to_srgb8(c: V3) -> [u8; 3] {
    let f = |x: f32| (crate::material::lin_to_srgb(aces(x * 0.9)) * 255.0 + 0.5) as u8;
    [f(c.x), f(c.y), f(c.z)]
}

// ---------------------------------------------------------------- views

#[derive(Clone, Copy)]
struct G {
    depth: f32,
    tri: u32,
    b: [f32; 3],
}

fn render_view(
    tris: &[Tri],
    mats: &[Material],
    texs: &[Option<Mips>],
    cam: &Cam,
    sh: &Shadow,
    l: V3,
    (n, nh): (usize, usize),
    radius: f32,
    ground_y: f32,
    lt: Light,
    mut depth: Option<&mut Vec<f32>>,
) -> Vec<V3> {
    use rayon::prelude::*;
    let ss = 2;
    let (w, h) = (n * ss, nh * ss);
    let mut g = vec![G { depth: f32::MAX, tri: u32::MAX, b: [0.0; 3] }; w * h];
    let mut glass: Vec<usize> = Vec::new();
    let to_px = |p: V3| {
        let (x, y, z) = cam.project(p);
        ((x * 0.5 + 0.5) * w as f32, (0.5 - y * 0.5) * h as f32, z)
    };
    // (kept off the heap: it is asked for every sample that is shaded)
    let corners = |t: &Tri| t.v.each_ref().map(|v| to_px(v.p));
    for (ti, t) in tris.iter().enumerate() {
        let cut = mats[t.mat].cutout();
        let see_through =
            mats[t.mat].base[3] < 0.999 || texs.get(t.mat).and_then(|x| x.as_ref()).is_some_and(|x| x.t.alpha);
        if see_through && !cut {
            glass.push(ti);
            continue;
        }
        let q = corners(t);
        // the depths of a card are nearly equal, so screen weights are close enough for its holes
        raster(&q, w, h, |x, y, b, z| {
            let (i, z) = (y * w + x, depth_at(cam.persp, &q, b, z));
            if z < g[i].depth && !(cut && hole(t, mats, b)) {
                g[i] = G { depth: z, tri: ti as u32, b };
            }
        });
    }
    let lod_of = |t: &Tri, x: &Mips| tri_lod(t, &corners(t), x.t.size);
    // perspective-correct barycentrics
    let persp_b = |t: &Tri, b: [f32; 3]| -> [f32; 3] {
        if !cam.persp {
            return b;
        }
        let iz = t.v.each_ref().map(|v| 1.0 / (v.p - cam.eye).dot(cam.fwd).max(1e-4));
        let s = b[0] * iz[0] + b[1] * iz[1] + b[2] * iz[2];
        [b[0] * iz[0] / s, b[1] * iz[1] / s, b[2] * iz[2] / s]
    };
    let interp = |t: &Tri, b: [f32; 3]| -> Vx {
        let f = |k: usize| b[k];
        let p = t.v[0].p * f(0) + t.v[1].p * f(1) + t.v[2].p * f(2);
        let nn = (t.v[0].n * f(0) + t.v[1].n * f(1) + t.v[2].n * f(2)).norm();
        let tg = [0, 1, 2, 3].map(|c| t.v[0].t[c] * f(0) + t.v[1].t[c] * f(1) + t.v[2].t[c] * f(2));
        let uv = [0, 1].map(|c| t.v[0].uv[c] * f(0) + t.v[1].uv[c] * f(1) + t.v[2].uv[c] * f(2));
        Vx { p, n: nn, t: [tg[0], tg[1], tg[2], if tg[3] < 0.0 { -1.0 } else { 1.0 }], uv }
    };
    // world positions for AO
    let mut wp = vec![V3::ZERO; w * h];
    wp.par_iter_mut().zip(&g).filter(|(_, g)| g.tri != u32::MAX).for_each(|(p, g)| {
        let t = &tris[g.tri as usize];
        let b = persp_b(t, g.b);
        *p = t.v[0].p * b[0] + t.v[1].p * b[1] + t.v[2].p * b[2];
    });
    let seen = (0..h).step_by(8).flat_map(|y| (0..w).step_by(8).map(move |x| y * w + x));
    let seen = seen.filter(|i| cam.persp && g[*i].tri != u32::MAX).map(|i| (g[i].depth, wp[i])).collect();
    let near = sh.closer(tris, mats, seen, l);
    let lit_at = |p: V3, nrm: V3, nl: f32| {
        let (a, k) = near.as_ref().map_or((0.0, 0.0), |s| s.lit(p, nrm, nl));
        if k >= 1.0 { a } else { a * k + sh.lit(p, nrm, nl).0 * (1.0 - k) }
    };
    let ao_r = radius * 0.06;
    let wide = cam.scale * cam.aspect;
    let mut out = vec![V3::ZERO; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        // neighbours in a row mostly show the same triangle
        let mut last_lod = (u32::MAX, 0.0f32);
        for x in 0..w {
            let i = y * w + x;
            // background: ground plane (y = ground_y) or sky gradient
            let ndc = v3((x as f32 + 0.5) / w as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / h as f32 * 2.0, 0.0);
            if g[i].tri == u32::MAX {
                let (ro, rd) = if cam.persp {
                    (cam.eye, (cam.fwd + cam.right * (ndc.x * wide) + cam.up * (ndc.y * cam.scale)).norm())
                } else {
                    (cam.eye + cam.right * (ndc.x * wide) + cam.up * (ndc.y * cam.scale), cam.fwd)
                };
                let mut bg = v3(0.62, 0.66, 0.72).lerp(v3(0.86, 0.87, 0.88), ndc.y * -0.5 + 0.5);
                // orthographic views look at the sky through a wide virtual lens
                let d =
                    if cam.persp { rd } else { (cam.fwd + cam.right * (ndc.x * 0.6) + cam.up * (ndc.y * 0.6)).norm() };
                if let Some(e) = lt.env.filter(|e| e.bg) {
                    bg = e.background(d);
                } else if lt.sky {
                    bg = crate::cine::sky::backdrop(d, l);
                }
                let mut c = bg;
                if rd.y < -1e-3 {
                    let tt = (ground_y - ro.y) / rd.y;
                    if tt > 0.0 {
                        let p = ro + rd * tt;
                        let d = (v3(p.x, 0.0, p.z)).len() / (radius * 3.0);
                        let lit = lit_at(p, V3::ZERO, 1.0);
                        let gcol = match lt.env {
                            Some(e) => e.ground(lit),
                            None => v3(0.55, 0.54, 0.52) * (0.55 + 0.45 * lit),
                        };
                        // contact AO: darker close to the model footprint
                        c = gcol.lerp(bg, d.clamp(0.0, 1.0).powf(1.5));
                    }
                }
                row[x] = c;
                continue;
            }
            let t = &tris[g[i].tri as usize];
            let vx = interp(t, persp_b(t, g[i].b));
            let m = &mats[t.mat];
            let tex = texs.get(t.mat).and_then(|x| x.as_ref()).map(|x| {
                if last_lod.0 != g[i].tri {
                    last_lod = (g[i].tri, lod_of(t, x));
                }
                (x, last_lod.1)
            });
            let s = surface(m, tex, vx.uv, vx.n, vx.t);
            let v = cam.ray_dir(vx.p) * -1.0;
            let nl = vx.n.dot(l);
            let lit = if nl > 0.0 { lit_at(vx.p, vx.n, nl) } else { 0.0 };
            // screen-space AO: neighbours in front of the tangent plane occlude
            let mut occ = 0.0;
            let mut cnt = 0.0f32;
            let step = (ao_r / (2.0 * cam.scale * if cam.persp { g[i].depth } else { 1.0 }) * h as f32).clamp(2.0, 24.0)
                as i32;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                for k in [1, 2] {
                    let (sx, sy) = (x as i32 + dx * step * k / 2, y as i32 + dy * step * k / 2);
                    if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 {
                        continue;
                    }
                    let j = sy as usize * w + sx as usize;
                    if g[j].tri == u32::MAX {
                        cnt += 1.0;
                        continue;
                    }
                    let d = wp[j] - vx.p;
                    // most neighbours lie behind the plane or hardly above it and add nothing: no root for those
                    let up = d.dot(vx.n);
                    if up > 0.0 && up * up > 0.02 * d.dot(d) {
                        let dl = d.len();
                        if dl > 1e-6 && dl < ao_r * 2.5 {
                            occ += (up / dl - 0.15).max(0.0) * (1.0 - dl / (ao_r * 2.5));
                        }
                    }
                    cnt += 1.0;
                }
            }
            let ssao = (1.0 - occ / cnt.max(1.0) * 2.2).clamp(0.35, 1.0);
            row[x] = shade(&s, vx.p, v, l, lit, ssao, lt);
        }
    });
    let small = |v: &mut dyn FnMut(usize, usize)| (0..w * h).for_each(|i| v(i, i / w / ss * n + i % w / ss));
    if let Some(d) = depth.as_deref_mut() {
        d.clear();
        d.resize(n * nh, f32::INFINITY);
        small(&mut |i, o| {
            if g[i].tri != u32::MAX {
                d[o] = d[o].min(g[i].depth);
            }
        });
    }
    // glass: forward blend over the opaque result
    for &ti in &glass {
        let t = &tris[ti];
        let q = corners(t);
        raster(&q, w, h, |x, y, b, z| {
            let (i, z) = (y * w + x, depth_at(cam.persp, &q, b, z));
            if z >= g[i].depth {
                return;
            }
            if let Some(d) = depth.as_deref_mut() {
                let o = y / ss * n + x / ss;
                d[o] = d[o].min(z);
            }
            let vx = interp(t, persp_b(t, b));
            let m = &mats[t.mat];
            let s = surface(m, texs.get(t.mat).and_then(|x| x.as_ref()).map(|x| (x, lod_of(t, x))), vx.uv, vx.n, vx.t);
            let v = cam.ray_dir(vx.p) * -1.0;
            let c = shade(&s, vx.p, v, l, 1.0, 1.0, lt);
            let fres = 0.04 + 0.96 * (1.0 - vx.n.dot(v).abs()).powi(5);
            let a = (s.alpha + fres).clamp(0.0, 1.0);
            // a sticker is not glass: where it is see-through, nothing changes
            out[i] = if m.key.starts_with("decal_") {
                out[i].lerp(c, s.alpha)
            } else {
                out[i].mul(s.albedo.lerp(V3::splat(1.0), 0.3)).lerp(c, a)
            };
        });
    }
    // downsample
    let mut o = vec![V3::ZERO; n * nh];
    for y in 0..nh {
        for x in 0..n {
            let mut c = V3::ZERO;
            for sy in 0..ss {
                for sx in 0..ss {
                    c += out[(y * ss + sy) * w + x * ss + sx];
                }
            }
            o[y * n + x] = c / (ss * ss) as f32;
        }
    }
    o
}

/// 3×5 bitmap glyphs for the view labels.
fn glyph(c: char) -> [u8; 5] {
    match c {
        'F' => [7, 4, 6, 4, 4],
        'R' => [6, 5, 6, 5, 5],
        'O' => [7, 5, 5, 5, 7],
        'N' => [6, 5, 5, 5, 5],
        'T' => [7, 2, 2, 2, 2],
        'S' => [7, 4, 7, 1, 7],
        'I' => [7, 2, 2, 2, 7],
        'D' => [6, 5, 5, 5, 6],
        'E' => [7, 4, 6, 4, 7],
        'P' => [7, 5, 7, 4, 4],
        'A' => [2, 5, 7, 5, 5],
        'B' => [6, 5, 6, 5, 6],
        'C' => [3, 4, 4, 4, 3],
        'G' => [3, 4, 5, 5, 3],
        'H' => [5, 5, 7, 5, 5],
        'J' => [1, 1, 1, 5, 2],
        'K' => [5, 5, 6, 5, 5],
        'L' => [4, 4, 4, 4, 7],
        'M' => [5, 7, 7, 5, 5],
        'Q' => [2, 5, 5, 6, 3],
        'U' => [5, 5, 5, 5, 7],
        'W' => [5, 5, 7, 7, 5],
        'X' => [5, 5, 2, 5, 5],
        'Y' => [5, 5, 2, 2, 2],
        'Z' => [7, 1, 2, 4, 7],
        '-' => [0, 0, 7, 0, 0],
        '_' => [0, 0, 0, 0, 7],
        '3' => [7, 1, 3, 1, 7],
        '4' => [5, 5, 7, 1, 1],
        '/' => [1, 1, 2, 4, 4],
        'V' => [5, 5, 5, 5, 2],
        '0' => [7, 5, 5, 5, 7],
        '1' => [2, 6, 2, 2, 7],
        '2' => [7, 1, 7, 4, 7],
        '5' => [7, 4, 7, 1, 7],
        '6' => [7, 4, 7, 5, 7],
        '7' => [7, 1, 1, 2, 2],
        '8' => [7, 5, 7, 5, 7],
        '9' => [7, 5, 7, 1, 7],
        '.' => [0, 0, 0, 0, 2],
        _ => [0; 5],
    }
}

fn label(img: &mut [u8], w: usize, x0: usize, y0: usize, text: &str) {
    let sc = 2;
    for (ci, ch) in text.chars().enumerate() {
        let g = glyph(ch);
        for (ry, row) in g.iter().enumerate() {
            for cx in 0..3 {
                if row >> (2 - cx) & 1 == 0 {
                    continue;
                }
                for dy in 0..sc {
                    for dx in 0..sc {
                        let x = x0 + (ci * 4 + cx) * sc + dx;
                        let y = y0 + ry * sc + dy;
                        let i = (y * w + x) * 3;
                        if i + 2 < img.len() {
                            img[i..i + 3].copy_from_slice(&[40, 44, 52]);
                        }
                    }
                }
            }
        }
    }
}

fn collect(model: &Model) -> Vec<Tri> {
    let mut tris = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        for p in model.prims(i).iter() {
            let m = &p.mesh;
            let tg = crate::export::tangents(m, true);
            for c in m.idx.chunks_exact(3) {
                let v = [0, 1, 2].map(|k| {
                    let i = c[k] as usize;
                    Vx { p: m.pos[i] + n.pos, n: m.nrm[i].norm(), t: tg[i], uv: m.uv[i] }
                });
                tris.push(Tri { v, mat: p.mat });
            }
        }
    }
    tris
}

fn three_quarter(c: V3, radius: f32) -> Cam {
    let dir = v3(0.62, 0.45, 0.78).norm();
    let fov = (17.0f32).to_radians().tan();
    look(c + dir * (radius * 1.1 / fov), c, true, fov)
}

/// Only the 3/4 view, `size`×`size` pixels (tiles of the `--variants` contact sheet).
pub fn hero(model: &Model, texs: &[Option<Tex>], size: usize) -> Img {
    let tris = collect(model);
    let b = model.bounds;
    let c = if b.is_empty() { V3::ZERO } else { b.center() };
    let ext = if b.is_empty() { V3::splat(1.0) } else { b.size() };
    let radius = (ext.len() * 0.5).max(1e-3);
    let l = v3(-0.45, 0.85, 0.6).norm();
    let sh = Shadow::build(&tris, &model.mats, c, radius, l);
    let ground_y = if b.is_empty() { 0.0 } else { b.min.y };
    let mips: Vec<Option<Mips>> = texs.iter().map(|t| t.as_ref().map(Mips::new)).collect();
    let v = render_view(
        &tris,
        &model.mats,
        &mips,
        &three_quarter(c, radius),
        &sh,
        l,
        (size, size),
        radius,
        ground_y,
        key_light(model),
        None,
    );
    let mut rgb = vec![0u8; size * size * 3];
    for (i, px) in v.iter().enumerate().take(size * size) {
        rgb[i * 3..i * 3 + 3].copy_from_slice(&to_srgb8(*px));
    }
    Img { w: size, h: size, rgb }
}

/// An orthographic view looking from `c + to_eye` at `c`, `half` metres from centre to edge.
pub fn ortho(model: &Model, texs: &[Option<Tex>], to_eye: V3, c: V3, half: f32, size: usize) -> Img {
    let tris = collect(model);
    let b = model.bounds;
    let mc = if b.is_empty() { V3::ZERO } else { b.center() };
    let radius = if b.is_empty() { 1.0 } else { (b.size().len() * 0.5).max(1e-3) };
    let l = v3(-0.45, 0.85, 0.6).norm();
    let sh = Shadow::build(&tris, &model.mats, mc, radius, l);
    let ground_y = if b.is_empty() { 0.0 } else { b.min.y };
    let mips: Vec<Option<Mips>> = texs.iter().map(|t| t.as_ref().map(Mips::new)).collect();
    let cam = look(c + to_eye.norm() * (radius * 4.0 + (c - mc).len()), c, false, half);
    let v =
        render_view(&tris, &model.mats, &mips, &cam, &sh, l, (size, size), radius, ground_y, key_light(model), None);
    let mut rgb = vec![0u8; size * size * 3];
    for (i, px) in v.iter().enumerate().take(size * size) {
        rgb[i * 3..i * 3 + 3].copy_from_slice(&to_srgb8(*px));
    }
    Img { w: size, h: size, rgb }
}

/// Tiles in a grid of up to `cols` columns with white gaps and a "V1".. label each.
pub fn sheet(tiles: &[Img], cols: usize) -> Img {
    let names: Vec<String> = (1..=tiles.len()).map(|k| format!("V{k}")).collect();
    sheet_named(tiles, cols, &names)
}

/// [`sheet`] with own labels; all tiles have the size of the first one.
pub fn sheet_named(tiles: &[Img], cols: usize, names: &[String]) -> Img {
    let (t, th) = tiles.first().map_or((1, 1), |i| (i.w, i.h));
    let cols = cols.clamp(1, tiles.len().max(1));
    let rows = tiles.len().div_ceil(cols).max(1);
    let gap = 4;
    let (w, h) = (cols * t + (cols + 1) * gap, rows * th + (rows + 1) * gap);
    let mut rgb = vec![250u8; w * h * 3];
    for (k, tile) in tiles.iter().enumerate() {
        let (ox, oy) = (gap + (k % cols) * (t + gap), gap + (k / cols) * (th + gap));
        for y in 0..tile.h.min(th) {
            let src = &tile.rgb[y * tile.w * 3..(y * tile.w + tile.w.min(t)) * 3];
            let d = ((oy + y) * w + ox) * 3;
            rgb[d..d + src.len()].copy_from_slice(src);
        }
        label(&mut rgb, w, ox + 6, oy + 6, names.get(k).map_or("", |n| n));
    }
    Img { w, h, rgb }
}

/// Where a picture of a [`Stage`] is taken from.
pub enum View {
    /// the 3/4 view with everything in it
    Whole,
    /// a figure that looks to `ahead`, seen from its side
    Side { ahead: V3 },
    Cam {
        eye: V3,
        look: V3,
        /// degrees from bottom to top
        fov: f32,
    },
}

/// A model ready for many pictures: triangles and textures are prepared once, each picture only
/// moves the parts. Light and ground stay the same in all of them.
pub struct Stage<'a> {
    model: &'a Model,
    tris: Vec<Tri>,
    /// first triangle of every node
    first: Vec<usize>,
    mips: Vec<Option<Mips<'a>>>,
    b: crate::math::Aabb,
    c: V3,
    radius: f32,
    l: V3,
}

impl<'a> Stage<'a> {
    /// `b`: the room the model needs in all pictures.
    pub fn new(model: &'a Model, texs: &'a [Option<Tex>], b: crate::math::Aabb) -> Stage<'a> {
        use rayon::prelude::*;
        let mut first = vec![0];
        for i in 0..model.nodes.len() {
            let own: usize = model.source_prims(i).iter().map(|p| p.mesh.idx.len() / 3).sum();
            first.push(first[first.len() - 1] + own);
        }
        let empty = b.is_empty();
        Stage {
            model,
            tris: collect(model),
            first,
            mips: texs.par_iter().map(|t| t.as_ref().map(Mips::new)).collect(),
            b,
            c: if empty { V3::ZERO } else { b.center() },
            radius: if empty { 1.0 } else { (b.size().len() * 0.5).max(1e-3) },
            l: v3(-0.45, 0.85, 0.6).norm(),
        }
    }
    fn cam(&self, v: &View, aspect: f32) -> Cam {
        let cam = match v {
            View::Whole => three_quarter(self.c, self.radius),
            View::Side { ahead } => {
                let dir = (v3(ahead.z, 0.0, -ahead.x) + *ahead * 0.25 + v3(0.0, 0.14, 0.0)).norm();
                let fov = (17.0f32).to_radians().tan();
                look(self.c + dir * (self.radius * 1.02 / fov), self.c, true, fov)
            }
            View::Cam { eye, look: at, fov } => look(*eye, *at, true, (fov / 2.0).to_radians().tan()),
        };
        // a tall picture keeps the width of the whole model
        let scale = if aspect < 1.0 && matches!(v, View::Whole) { cam.scale / aspect } else { cam.scale };
        Cam { aspect, scale, ..cam }
    }
    /// Nearest and farthest depth of the whole room from a view.
    pub fn range(&self, v: &View) -> (f32, f32) {
        let cam = self.cam(v, 1.0);
        let z = (self.c - cam.eye).dot(cam.fwd);
        let lo = (z - self.radius).max(self.radius * 0.01);
        (lo, (z + self.radius).max(lo * 1.01))
    }
    /// One picture with every node at its place, and the depth in metres (infinite: background).
    pub fn shot(&self, pose: &[crate::motion::Rigid], v: &View, w: usize, h: usize, depth: bool) -> (Img, Vec<f32>) {
        use rayon::prelude::*;
        let cam = self.cam(v, w as f32 / h as f32);
        let mut tris = self.tris.clone();
        for (n, r) in pose.iter().enumerate().take(self.model.nodes.len()) {
            if *r == crate::motion::Rigid::STILL {
                continue;
            }
            let turn = |d: V3| crate::anim::rotate(r.q, d);
            tris[self.first[n]..self.first[n + 1]].par_iter_mut().flat_map_iter(|t| &mut t.v).for_each(|v| {
                let t = turn(v3(v.t[0], v.t[1], v.t[2]));
                *v = Vx { p: r.apply(v.p), n: turn(v.n), t: [t.x, t.y, t.z, v.t[3]], uv: v.uv };
            });
        }
        let sh = Shadow::build(&tris, &self.model.mats, self.c, self.radius, self.l);
        let near = self.radius * 1e-3;
        if tris.iter().any(|t| t.v.iter().any(|v| (v.p - cam.eye).dot(cam.fwd) < near)) {
            tris = tris.iter().flat_map(|t| clip(t, &cam, near)).collect();
        }
        let ground = if self.b.is_empty() { 0.0 } else { self.b.min.y };
        let mut far = Vec::new();
        let out = depth.then_some(&mut far);
        let lt = key_light(self.model);
        let mats = &self.model.mats;
        let px = render_view(&tris, mats, &self.mips, &cam, &sh, self.l, (w, h), self.radius, ground, lt, out);
        (Img { w, h, rgb: px.iter().flat_map(|c| to_srgb8(*c)).collect() }, far)
    }
}

/// The part of a triangle in front of the camera.
fn clip(t: &Tri, cam: &Cam, near: f32) -> Vec<Tri> {
    let z = t.v.map(|v| (v.p - cam.eye).dot(cam.fwd) - near);
    if z.iter().all(|z| *z >= 0.0) {
        return vec![t.clone()];
    }
    let mut poly: Vec<Vx> = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if z[i] >= 0.0 {
            poly.push(t.v[i]);
        }
        if (z[i] >= 0.0) != (z[j] >= 0.0) {
            let k = z[i] / (z[i] - z[j]);
            let (a, b) = (&t.v[i], &t.v[j]);
            let mix = |x: f32, y: f32| x + (y - x) * k;
            poly.push(Vx {
                p: a.p.lerp(b.p, k),
                n: a.n.lerp(b.n, k),
                t: [mix(a.t[0], b.t[0]), mix(a.t[1], b.t[1]), mix(a.t[2], b.t[2]), a.t[3]],
                uv: [mix(a.uv[0], b.uv[0]), mix(a.uv[1], b.uv[1])],
            });
        }
    }
    (2..poly.len()).map(|i| Tri { v: [poly[0], poly[i - 1], poly[i]], mat: t.mat }).collect()
}

/// Render the 2×2 preview, `size`×`size` pixels in total.
pub fn preview(model: &Model, texs: &[Option<Tex>], size: usize) -> Img {
    preview_env(model, texs, size, None)
}

/// The 2×2 preview lit by an `env` sky (None = the default studio light).
pub fn preview_env(model: &Model, texs: &[Option<Tex>], size: usize, env: Option<&crate::env::Env>) -> Img {
    let tris = collect(model);
    let b = model.bounds;
    let c = if b.is_empty() { V3::ZERO } else { b.center() };
    let ext = if b.is_empty() { V3::splat(1.0) } else { b.size() };
    let radius = (ext.len() * 0.5).max(1e-3);
    let l =
        env.and_then(|e| e.sun).map(|(d, _)| v3(d.x, d.y.max(0.08), d.z).norm()).unwrap_or(v3(-0.45, 0.85, 0.6).norm());
    let lt = match env {
        Some(e) => Light { key: 1.0, expo: 1.0, env: Some(e), sky: false },
        None => key_light(model),
    };
    let sh = Shadow::build(&tris, &model.mats, c, radius, l);
    let half = size / 2;
    let fit = |a: f32, bb: f32| a.max(bb) * 0.5 * 1.12;
    let d = radius * 4.0;
    let cams = [
        look(c + v3(0.0, 0.0, d), c, false, fit(ext.x, ext.y)),
        look(c + v3(d, 0.0, 0.0), c, false, fit(ext.z, ext.y)),
        look(c + v3(0.0, d, 0.0), c, false, fit(ext.x, ext.z)),
        three_quarter(c, radius),
    ];
    let ground_y = if b.is_empty() { 0.0 } else { b.min.y };
    use rayon::prelude::*;
    let mips: Vec<Option<Mips>> = texs.par_iter().map(|t| t.as_ref().map(Mips::new)).collect();
    let texs = &mips[..];
    let views: Vec<Vec<V3>> = cams
        .par_iter()
        .map(|cam| render_view(&tris, &model.mats, texs, cam, &sh, l, (half, half), radius, ground_y, lt, None))
        .collect();
    let mut img = vec![0u8; size * size * 3];
    for (vi, v) in views.iter().enumerate() {
        let (ox, oy) = ((vi % 2) * half, (vi / 2) * half);
        for y in 0..half {
            for x in 0..half {
                let c = v.get(y * half + x).copied().unwrap_or(V3::ZERO);
                let i = ((oy + y) * size + ox + x) * 3;
                img[i..i + 3].copy_from_slice(&to_srgb8(c));
            }
        }
    }
    // separators
    for k in 0..size {
        for (x, y) in [(half, k), (k, half)] {
            let i = (y * size + x) * 3;
            img[i..i + 3].copy_from_slice(&[250, 250, 250]);
        }
    }
    for (vi, name) in ["FRONT", "SIDE", "TOP", "3/4"].iter().enumerate() {
        label(&mut img, size, (vi % 2) * half + 6, (vi / 2) * half + 6, name);
    }
    Img { w: size, h: size, rgb: img }
}

/// Plausibility statistics of a preview: (object coverage 0..1, luminance std-dev 0..1,
/// number of distinct coarse hues among object pixels).
pub fn stats(img: &Img) -> (f32, f32, usize) {
    let n = img.w * img.h;
    let mut obj = 0usize;
    let mut sum = 0.0f64;
    let mut sum2 = 0.0f64;
    let mut hues = [0usize; 24];
    for i in 0..n {
        let p = &img.rgb[i * 3..i * 3 + 3];
        let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let lum = 0.3 * r + 0.55 * g + 0.15 * b;
        sum += lum as f64;
        sum2 += (lum * lum) as f64;
        // background is a low-saturation blue-grey gradient: count clearly different pixels
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
        let bgish = sat < 0.16 && b >= r && lum > 0.55;
        if !bgish {
            obj += 1;
            if sat > 0.12 && mx > 0.08 {
                let h = if mx == r {
                    ((g - b) / (mx - mn)).rem_euclid(6.0)
                } else if mx == g {
                    (b - r) / (mx - mn) + 2.0
                } else {
                    (r - g) / (mx - mn) + 4.0
                };
                hues[((h / 6.0 * 24.0) as usize).min(23)] += 1;
            }
        }
    }
    let mean = sum / n as f64;
    let sd = (sum2 / n as f64 - mean * mean).max(0.0).sqrt();
    let distinct = hues.iter().filter(|c| **c > n / 400).count();
    (obj as f32 / n as f32, sd as f32, distinct)
}

#[cfg(test)]
mod tone_tests {
    #[test]
    fn untone_inverts_the_tone_curve() {
        for y in [0.0f32, 0.01, 0.1, 0.4, 0.8, 0.95] {
            assert!((super::aces(super::untone(y) * 0.9) - y).abs() < 1e-3, "y {y}");
        }
    }

    #[test]
    fn long_boards_hide_what_is_behind_them() {
        // the depth of every pixel equals the distance at which its ray meets the board
        let cam = super::look(crate::math::v3(0.6, 0.9, 1.0), crate::math::v3(0.0, 0.0, 0.0), true, 0.4);
        let t = [crate::math::v3(-2.0, 0.0, 0.7), crate::math::v3(2.0, 0.0, 0.7), crate::math::v3(0.0, 0.0, -9.0)];
        let q: Vec<(f32, f32, f32)> = t
            .iter()
            .map(|&p| {
                let (x, y, z) = cam.project(p);
                ((x * 0.5 + 0.5) * 200.0, (0.5 - y * 0.5) * 200.0, z)
            })
            .collect();
        assert!(q.iter().all(|q| q.2 > 0.1));
        let mut seen = 0;
        super::raster(&q, 200, 200, |x, y, b, z| {
            let (nx, ny) = ((x as f32 + 0.5) / 100.0 - 1.0, 1.0 - (y as f32 + 0.5) / 100.0);
            let d = cam.fwd + cam.right * (nx * cam.scale) + cam.up * (ny * cam.scale);
            let true_z = -cam.eye.y / d.y;
            assert!((super::depth_at(true, &q, b, z) / true_z - 1.0).abs() < 2e-3, "{x} {y}");
            seen += 1;
        });
        assert!(seen > 1000, "{seen}");
    }
}
