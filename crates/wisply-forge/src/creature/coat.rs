//! Skin colour of a creature: base and belly colour, stripes, spots, scales, darker points.

use super::field::{Body, Tag};
use crate::math::{V3, hash3, smoothstep, v3};

pub const PATTERNS: [&str; 5] = ["scales", "stripes", "spots", "plain", "coat"];

#[derive(Clone, Debug)]
pub struct Coat {
    pub base: [f32; 3],
    pub belly: [f32; 3],
    /// scales|stripes|spots|plain|coat (coat = short fur, darker lower legs)
    pub pattern: String,
    pub mark: [f32; 3],
    /// colour of hooves and of the darker lower legs of a coat
    pub points: [f32; 3],
    /// size of the animal (nose to tail) for pattern scales
    pub size: f32,
    /// scales also under stripes and spots (reptiles)
    pub scaly: bool,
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
                let q = v3(x as f32 + rnd(x, y, z, 2), y as f32 + rnd(x, y, z, 3), z as f32 + rnd(x, y, z, 4));
                let d = (q - p).len();
                if d < d1 {
                    d2 = d1;
                    d1 = d;
                    id = hash3(x as u32, y as u32, z as u32);
                } else if d < d2 {
                    d2 = d;
                }
            }
        }
    }
    (d1, d2, id)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn shade(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

/// Linear colour -> sRGB byte.
fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

impl Coat {
    /// Colour (linear) at a surface point of the body.
    pub fn at(&self, body: &Body, p: V3, n: V3) -> [f32; 3] {
        let seg = &body.segs[body.owner(p)];
        let up = seg.height(p);
        let l = self.size.max(0.1);
        // counter-shading: lighter underneath the trunk, neck, tail and jaw
        let under = match seg.tag {
            Tag::Torso | Tag::Neck | Tag::Tail => smoothstep(-0.05, -0.6, up),
            Tag::Jaw => smoothstep(0.3, -0.4, up),
            Tag::Leg => 0.35 * smoothstep(0.2, -0.6, n.dot(seg.side()).abs() - 0.6),
            _ => 0.0,
        } * smoothstep(0.35, -0.2, n.y);
        let mut c = mix(self.base, self.belly, under);
        let top = 1.0 - under;
        let q = p * (1.0 / l);
        match self.pattern.as_str() {
            "stripes" => {
                let warp = fbm(q * 9.0) * 1.6;
                let s = (q.z * 55.0 + warp + q.y * 6.0).sin();
                let w = smoothstep(0.35, 0.75, s) * smoothstep(-0.25, 0.2, up) * top;
                c = mix(c, self.mark, w * 0.9);
            }
            "spots" => {
                let (d1, _, id) = cells(q * 38.0 + v3(fbm(q * 20.0) * 0.3, 0.0, 0.0));
                let r = 0.22 + 0.2 * ((id >> 8) & 255) as f32 / 255.0;
                let w = smoothstep(r + 0.06, r - 0.04, d1) * top * smoothstep(-0.6, -0.1, up).max(0.2);
                c = mix(c, self.mark, w * 0.9);
            }
            _ => {}
        }
        // scales: cells with darker seams and a little colour per scale
        if self.scaly || self.pattern == "scales" {
            let f = if seg.tag == Tag::Torso && under > 0.5 { 95.0 } else { 140.0 };
            let (d1, d2, id) = cells(q * f);
            let seam = smoothstep(0.0, 0.22, d2 - d1);
            let tint = 0.9 + 0.14 * ((id & 255) as f32 / 255.0);
            c = shade(c, (0.72 + 0.28 * seam) * tint);
        }
        // fur coat: darker lower legs (points), darker muzzle
        if self.pattern == "coat" {
            if seg.tag == Tag::Leg || seg.tag == Tag::Foot {
                let low = smoothstep(0.42, 0.2, p.y / l.max(0.1) * 2.0);
                c = mix(c, self.points, low);
            }
            if seg.tag == Tag::Snout {
                let (_, t, _) = seg.nearest(p);
                c = mix(c, shade(self.points, 1.4), smoothstep(0.5, 1.0, t) * 0.7);
            }
            c = shade(c, 1.0 + 0.05 * fbm(q * 60.0));
        }
        if seg.tag == Tag::Hoof {
            c = self.points;
        }
        // broad mottling so no large area is flat
        shade(c, 1.0 + 0.1 * fbm(q * 7.0))
    }

    pub fn rgb(&self, body: &Body, p: V3, n: V3) -> [u8; 3] {
        let ao = self.occlusion(body, p, n);
        self.at(body, p, n).map(|c| srgb(c * ao))
    }

    /// Relief in metres for the normal map: domed scales with sunken seams, fine skin folds.
    pub fn height(&self, body: &Body, p: V3) -> f32 {
        let l = self.size.max(0.1);
        let q = p * (1.0 / l);
        let mut h = 0.0012 * l * fbm(q * 70.0);
        if self.scaly || self.pattern == "scales" {
            let seg = &body.segs[body.owner(p)];
            let under = seg.tag == Tag::Torso && seg.height(p) < -0.3;
            let f = if under { 95.0 } else { 140.0 };
            let (d1, d2, _) = cells(q * f);
            let dome = smoothstep(0.0, 0.3, d2 - d1);
            h += 0.22 * (l / f) * dome.sqrt();
        }
        h
    }

    /// Ambient occlusion from the distance field: creases between muscles, under the jaw and
    /// where the legs meet the body get darker.
    pub fn occlusion(&self, body: &Body, p: V3, n: V3) -> f32 {
        let s = self.size.max(0.1) * 0.006;
        let mut occ = 0.0;
        for (k, w) in [(1.0f32, 0.5f32), (2.5, 0.3), (6.0, 0.2)] {
            let d = s * k;
            occ += w * ((d - body.dist(p + n * d)) / d).clamp(0.0, 1.0);
        }
        (1.0 - 1.3 * occ).clamp(0.4, 1.0)
    }
}
