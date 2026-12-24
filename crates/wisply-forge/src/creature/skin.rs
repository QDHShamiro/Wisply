//! The painted skin: colour and fine relief of every point of the body. Scales, short fur, wrinkled
//! hide or feathers, sized by body region, with countershading, patterns, joint folds and wear.

use super::field::{Body, Prim, Tag};
use super::sculpt::Fold;
use crate::math::{V3, hash3, smoothstep, v3};

pub const PATTERNS: [&str; 7] = ["scales", "stripes", "spots", "plain", "coat", "patches", "saddle"];

/// What the skin is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Scales,
    Fur,
    Hide,
    Feathers,
}

#[derive(Clone, Debug)]
pub struct Coat {
    pub base: [f32; 3],
    pub belly: [f32; 3],
    /// one of PATTERNS; coat = darker lower legs and muzzle, saddle = dark back
    pub pattern: String,
    pub mark: [f32; 3],
    /// colour of pads and of the darker lower legs of a coat
    pub points: [f32; 3],
    /// colour of hooves and beaks
    pub hoof: [f32; 3],
    /// nose to tail tip, the unit of all pattern and grain sizes
    pub size: f32,
    pub cover: Cover,
    /// nose tip and reach of a coat's dark muzzle (set once the head stands)
    pub muzzle: Option<(V3, f32)>,
}

fn rnd(i: i32, j: i32, k: i32, s: u32) -> f32 {
    hash3(i as u32 ^ s.wrapping_mul(0x9e37_79b9), j as u32, k as u32) as f32 / u32::MAX as f32
}

/// Smooth value noise in -1..1.
pub fn noise(p: V3) -> f32 {
    let (i, j, k) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let f = v3(p.x - i as f32, p.y - j as f32, p.z - k as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (s(f.x), s(f.y), s(f.z));
    let c = |a: i32, b: i32, d: i32| rnd(i + a, j + b, k + d, 1);
    let x00 = c(0, 0, 0) + (c(1, 0, 0) - c(0, 0, 0)) * u;
    let x10 = c(0, 1, 0) + (c(1, 1, 0) - c(0, 1, 0)) * u;
    let x01 = c(0, 0, 1) + (c(1, 0, 1) - c(0, 0, 1)) * u;
    let x11 = c(0, 1, 1) + (c(1, 1, 1) - c(0, 1, 1)) * u;
    let y0 = x00 + (x10 - x00) * v;
    let y1 = x01 + (x11 - x01) * v;
    (y0 + (y1 - y0) * w) * 2.0 - 1.0
}

pub fn fbm(p: V3) -> f32 {
    noise(p) * 0.55 + noise(p * 2.03 + v3(5.1, 1.3, 7.7)) * 0.3 + noise(p * 4.1 + v3(2.2, 9.1, 3.4)) * 0.15
}

/// Cell noise: distance to the nearest and second nearest feature point, and the nearest cell's id.
fn cells(p: V3) -> (f32, f32, u32) {
    let (i, j, k) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let (mut d1, mut d2, mut id) = (9.0f32, 9.0f32, 0u32);
    for a in -1..=1 {
        for b in -1..=1 {
            for c in -1..=1 {
                let (x, y, z) = (i + a, j + b, k + c);
                let h = hash3(x as u32, y as u32, z as u32);
                let jit = |s: u32| 0.15 + 0.7 * ((h >> s) & 1023) as f32 / 1023.0;
                let q = v3(x as f32 + jit(0), y as f32 + jit(10), z as f32 + jit(20));
                let d = (q - p).dot(q - p);
                if d < d1 {
                    d2 = d1;
                    d1 = d;
                    id = h;
                } else if d < d2 {
                    d2 = d;
                }
            }
        }
    }
    (d1.sqrt(), d2.sqrt(), id)
}

pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Linear colour -> sRGB byte.
pub fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// The skin at one point: what is there, ready for colour and relief.
pub struct Spot<'a> {
    pub p: V3,
    /// normal of the full surface
    pub n: V3,
    pub prim: &'a Prim,
}

impl Coat {
    /// Size in metres of one scale (or hair clump) on this part of the body.
    fn grain(&self, s: &Spot) -> f32 {
        let k = match s.prim.tag {
            Tag::Torso => 0.0046,
            Tag::Tail => 0.0036,
            Tag::Neck | Tag::Leg | Tag::Frill => 0.0032,
            Tag::Shank | Tag::Foot => 0.0027,
            Tag::Head | Tag::Jaw => 0.0026,
            Tag::Snout | Tag::Ear => 0.0022,
            _ => 0.0017,
        };
        k * self.size.max(0.1)
    }

    /// Broad transverse plates under the belly and on top of the toes.
    fn plated(&self, s: &Spot) -> bool {
        self.cover == Cover::Scales
            && match s.prim.tag {
                Tag::Torso | Tag::Neck | Tag::Tail => s.n.y < -0.62,
                Tag::Foot => s.n.y > 0.55,
                _ => false,
            }
    }

    fn under(&self, s: &Spot) -> f32 {
        let inner = smoothstep(-0.25, -0.85, s.n.x * s.p.x.signum());
        match s.prim.tag {
            Tag::Torso | Tag::Neck | Tag::Tail => smoothstep(0.05, -0.65, s.n.y),
            Tag::Jaw => smoothstep(0.55, -0.35, s.n.y),
            Tag::Head | Tag::Snout => 0.7 * smoothstep(-0.2, -0.8, s.n.y),
            Tag::Leg | Tag::Shank => (0.55 * inner + 0.6 * smoothstep(-0.1, -0.7, s.n.y)).min(1.0),
            Tag::Udder => 1.0,
            _ => 0.0,
        }
    }

    fn pattern_at(&self, mut c: [f32; 3], s: &Spot, under: f32) -> [f32; 3] {
        let l = self.size.max(0.1);
        let q = s.p * (1.0 / l);
        let top = 1.0 - under;
        match self.pattern.as_str() {
            "stripes" => {
                let warp = fbm(q * 11.0) * 2.4;
                let wave = (q.z * 100.0 + warp + q.y * 12.0).sin() + 0.35 * fbm(q * 23.0);
                let high = smoothstep(-0.35, 0.55, s.n.y);
                let part = match s.prim.tag {
                    Tag::Leg | Tag::Shank => 0.45,
                    Tag::Foot | Tag::Pad | Tag::Jaw => 0.0,
                    Tag::Head | Tag::Snout => 0.4,
                    _ => 1.0,
                };
                c = mix(c, self.mark, smoothstep(0.25, 0.75, wave) * high * top * part * 0.88);
            }
            "spots" => {
                let (d1, _, id) = cells(q * 42.0 + v3(fbm(q * 20.0) * 0.4, 0.0, 0.0));
                let r = 0.2 + 0.24 * ((id >> 8) & 255) as f32 / 255.0;
                let w = smoothstep(r + 0.07, r - 0.05, d1) * top * smoothstep(-0.7, 0.1, s.n.y).max(0.15);
                c = mix(c, self.mark, w * 0.88);
            }
            "patches" => {
                let warp = v3(fbm(q * 9.0), fbm(q * 9.0 + v3(3.1, 0.0, 0.0)), fbm(q * 9.0 + v3(0.0, 4.7, 0.0)));
                let n = fbm(q * 4.6 + warp * 0.7);
                c = mix(c, self.mark, smoothstep(-0.02, 0.03, n));
            }
            "saddle" => {
                let back = matches!(s.prim.tag, Tag::Torso | Tag::Neck | Tag::Tail);
                let edge = s.n.y + 0.22 * fbm(q * 14.0);
                c = mix(c, self.mark, if back { smoothstep(0.0, 0.45, edge) * 0.92 } else { 0.0 });
            }
            _ => {}
        }
        c
    }

    /// Colour (linear) of the skin.
    pub fn colour(&self, s: &Spot) -> [f32; 3] {
        let l = self.size.max(0.1);
        let q = s.p * (1.0 / l);
        let tag = s.prim.tag;
        match tag {
            Tag::Mouth => return shade([0.085, 0.022, 0.02], 1.0 + 0.25 * fbm(q * 90.0)),
            Tag::Gum => return shade([0.17, 0.065, 0.055], 1.0 + 0.3 * fbm(q * 120.0)),
            Tag::Tongue => return shade([0.27, 0.085, 0.08], 1.0 + 0.2 * fbm(q * 150.0)),
            Tag::Socket => return shade(self.base, 0.6),
            Tag::Udder => return shade([0.42, 0.2, 0.18], 1.0 + 0.12 * fbm(q * 60.0)),
            Tag::Hoof | Tag::Beak => {
                return shade(self.hoof, 1.0 + 0.25 * fbm(v3(q.x * 300.0, q.y * 40.0, q.z * 300.0)));
            }
            _ => {}
        }
        let under = self.under(s);
        let mut c = mix(self.base, self.belly, under);
        // the back is darker than the flanks
        c = shade(c, 1.0 - 0.26 * smoothstep(0.35, 0.95, s.n.y));
        c = self.pattern_at(c, s, under);
        if self.pattern == "coat" {
            if matches!(tag, Tag::Leg | Tag::Shank | Tag::Foot) {
                let low = smoothstep(0.17, 0.09, s.p.y / l + 0.015 * fbm(q * 30.0));
                c = mix(c, self.points, low);
            }
            // by distance from the nose, so no seam shows where one piece of the face ends
            if let Some((at, r)) = self.muzzle {
                c = mix(c, self.points, smoothstep(r, 0.35 * r, (s.p - at).len() + 0.12 * r * fbm(q * 40.0)) * 0.75);
            }
        }
        match self.cover {
            Cover::Scales => {
                let size = self.grain(s);
                if self.plated(s) {
                    let t = s.p.dot(s.prim.axis()) / (size * 1.5) + 0.25 * noise(q * 40.0);
                    let seam = smoothstep(0.02, 0.16, (t - t.floor() - 0.5).abs().mul_add(-1.0, 0.5));
                    c = shade(mix(c, self.belly, 0.25), 0.74 + 0.3 * seam);
                } else {
                    let (d1, d2, id) = cells(s.p * (1.0 / size));
                    let seam = smoothstep(0.02, 0.2, d2 - d1);
                    let tint = 0.86 + 0.26 * ((id & 255) as f32 / 255.0);
                    c = shade(c, (0.64 + 0.36 * seam) * tint);
                }
            }
            Cover::Fur => {
                c = shade(c, 1.0 + 0.16 * self.hair(s) + 0.05 * fbm(q * 45.0));
            }
            Cover::Hide => {
                c = shade(c, 1.0 + 0.09 * fbm(q * 90.0) - 0.04 * smoothstep(0.88, 0.99, 1.0 - noise(q * 55.0).abs()));
            }
            Cover::Feathers => {
                let (row, edge) = self.feather(s);
                c = shade(c, 0.72 + 0.34 * edge + 0.08 * row);
            }
        }
        if tag == Tag::Pad {
            c = mix(c, self.points, 0.65);
        }
        // on fur the bare skin of nose and lips is far darker than the coat around it
        let bare = self.cover == Cover::Fur;
        if tag == Tag::Lip {
            c = mix(c, self.points, if bare { 0.75 } else { 0.22 });
        }
        if tag == Tag::Lid {
            c = shade(c, 0.85);
        }
        if tag == Tag::Nose {
            c = mix(c, self.points, if bare { 0.9 } else { 0.3 });
        }
        // mottling at two sizes so no large area is flat
        c = shade(c, 1.0 + 0.13 * fbm(q * 8.0) + 0.07 * fbm(q * 31.0));
        // dust and mud on whatever walks
        let low = smoothstep(0.1, 0.0, s.p.y / l + 0.035 * fbm(q * 25.0));
        mix(c, [0.11, 0.075, 0.045], 0.55 * low)
    }

    /// Short coat: streaks along the lie of the hair, -1..1.
    fn hair(&self, s: &Spot) -> f32 {
        let f = 430.0 / self.size.max(0.1);
        let down = matches!(s.prim.tag, Tag::Leg | Tag::Shank | Tag::Foot | Tag::Neck);
        let q =
            if down { v3(s.p.x * f, s.p.y * f * 0.13, s.p.z * f) } else { v3(s.p.x * f, s.p.y * f, s.p.z * f * 0.13) };
        noise(q) * 0.7 + noise(q * 2.3) * 0.3
    }

    /// Overlapping rows of feathers: (row tint, 1 on the feather .. 0 in its shadow).
    fn feather(&self, s: &Spot) -> (f32, f32) {
        let size = self.size.max(0.1) * if s.prim.tag == Tag::Head { 0.022 } else { 0.042 };
        let a = (s.p.z + 0.3 * s.p.y) / size;
        let b = (s.p.y - s.p.x.abs()) / (0.55 * size);
        let row = b.floor();
        let a = a + 0.5 * row.rem_euclid(2.0);
        let (fa, fb) = (a - a.floor() - 0.5, b - row);
        let edge = smoothstep(0.0, 0.5, fb - fa * fa * 2.0 + 0.2);
        (rnd(a.floor() as i32, row as i32, 0, 7) - 0.5, edge)
    }

    /// Relief in metres above the surface, for the normal map.
    pub fn height(&self, s: &Spot, folds: &[Fold]) -> f32 {
        let l = self.size.max(0.1);
        let q = s.p * (1.0 / l);
        let tag = s.prim.tag;
        if matches!(tag, Tag::Socket | Tag::Mouth | Tag::Gum) {
            return 0.0;
        }
        let mut h = 0.0007 * l * fbm(q * 75.0);
        match self.cover {
            Cover::Scales => {
                let size = self.grain(s);
                if self.plated(s) {
                    let t = s.p.dot(s.prim.axis()) / (size * 1.5) + 0.25 * noise(q * 40.0);
                    h += 0.1 * size * (t - t.floor());
                } else {
                    let (d1, d2, _) = cells(s.p * (1.0 / size));
                    h += 0.11 * size * smoothstep(0.0, 0.45, d2 - d1).sqrt();
                    // scattered bigger bumps on the upper side
                    if s.n.y > -0.2 && matches!(tag, Tag::Torso | Tag::Neck | Tag::Tail | Tag::Head | Tag::Snout) {
                        let (d, _, id) = cells(s.p * (1.0 / (3.1 * size)) + v3(11.0, 3.0, 7.0));
                        if id & 255 < 80 {
                            h += 0.28 * size * smoothstep(0.45, 0.05, d);
                        }
                    }
                }
            }
            Cover::Fur => h += 0.0009 * l * self.hair(s),
            Cover::Hide => {
                let w = 1.0 - noise(q * 55.0 + v3(fbm(q * 20.0), 0.0, 0.0)).abs();
                h -= 0.0006 * l * w.powi(6);
                let (d1, d2, _) = cells(s.p * (1.0 / self.grain(s)));
                h += 0.05 * self.grain(s) * smoothstep(0.0, 0.3, d2 - d1);
            }
            Cover::Feathers => h += 0.0025 * l * self.feather(s).1,
        }
        // creases where the skin bunches at a joint
        for f in folds {
            let d = s.p - f.at;
            let near = smoothstep(1.7 * f.r, 0.8 * f.r, d.len());
            if near > 0.0 {
                let t = d.dot(f.axis) / (0.3 * f.r) + 0.6 * noise(q * 35.0);
                let groove = (1.0 - (t * std::f32::consts::PI).sin().abs()).powi(3);
                let fade = smoothstep(1.6, 0.4, (d.dot(f.axis) / f.r).abs());
                let soft = if matches!(self.cover, Cover::Fur | Cover::Feathers) { 0.015 } else { 0.045 };
                h -= soft * f.r * groove * near * fade * (0.6 + 0.4 * noise(q * 18.0));
            }
        }
        h
    }

    /// Ambient occlusion from the distance field: creases between muscles, under the jaw and
    /// where the legs meet the body get darker.
    pub fn occlusion(&self, body: &Body, p: V3, n: V3) -> f32 {
        let s = self.size.max(0.1) * 0.006;
        let mut occ = 0.0;
        for (k, w) in [(1.0f32, 0.45f32), (2.6, 0.32), (6.5, 0.23)] {
            let d = s * k;
            occ += w * ((d - body.dist(p + n * d)) / d).clamp(0.0, 1.0);
        }
        (1.0 - 1.25 * occ).clamp(0.38, 1.0)
    }
}
