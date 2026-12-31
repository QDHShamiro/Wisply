//! The painted skin: colour and fine relief of every point of the body. Scales, short fur, wrinkled
//! hide or feathers, sized by body region, with countershading, patterns, joint folds and wear.

use super::field::{Body, Prim, Tag};
use super::sculpt::Fold;
use crate::math::{V3, hash3, hash32, smoothstep, v3};
use std::cell::RefCell;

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
    /// top of the back over the ground, the height a furred saddle hangs from
    pub back: f32,
    /// where the neck and the tail leave the trunk (z)
    pub neck_z: f32,
    pub tail_z: f32,
}

fn rnd(i: i32, j: i32, k: i32, s: u32) -> f32 {
    hash3(i as u32 ^ s.wrapping_mul(0x9e37_79b9), j as u32, k as u32) as f32 / u32::MAX as f32
}

/// `x.floor()` without the library call it is on a plain x86-64 target: adding 1.5 * 2^23 rounds
/// to a whole number and leaves it in the low bits. Good up to four million, a thousand times the
/// finest pattern on a body.
#[inline(always)]
fn floor(x: f32) -> i32 {
    const M: f32 = 12_582_912.0;
    let r = x + M;
    r.to_bits().wrapping_sub(M.to_bits()) as i32 - (r - M > x) as i32
}

/// The lattice values a thread used last. Neighbouring texels (and the four relief samples of one
/// texel) ask for the same few lattice cells over and over; the values are the same either way.
type Lattice = [([i32; 3], [f32; 8]); 128];

thread_local! {
    static LATTICE: RefCell<Lattice> = const { RefCell::new([([i32::MIN; 3], [0.0; 8]); 128]) };
}

#[inline(always)]
fn slot(k: [i32; 3]) -> usize {
    let h = (k[0] as u32).wrapping_mul(0x9e37_79b1)
        ^ (k[1] as u32).wrapping_mul(0x85eb_ca77)
        ^ (k[2] as u32).wrapping_mul(0xc2b2_ae3d);
    (h >> 25) as usize
}

type F4 = [f32; 4];

#[inline(always)]
fn each(f: impl Fn(usize) -> f32) -> F4 {
    [f(0), f(1), f(2), f(3)]
}

/// `hash3` in its three steps, so that lattice points in one row share the first two.
#[inline(always)]
fn hash_z(z: i32) -> u32 {
    hash32((z as u32).wrapping_add(0x85eb_ca6b))
}

#[inline(always)]
fn hash_y(y: i32, z: u32) -> u32 {
    hash32((y as u32).wrapping_add(0x632b_e5ab) ^ z)
}

#[inline(always)]
fn hash_x(x: u32, yz: u32) -> u32 {
    hash32(x.wrapping_mul(0x9e37_79b9) ^ yz)
}

/// The random values (`rnd` with seed 1) at the eight corners of a lattice cell, x fastest.
fn corners(at: [i32; 3]) -> [f32; 8] {
    let x = [0, 1].map(|a| (at[0] + a) as u32 ^ 0x9e37_79b9);
    let z = [0, 1].map(|c| hash_z(at[2] + c));
    let yz = [0, 1, 2, 3].map(|q| hash_y(at[1] + (q & 1), z[q as usize >> 1]));
    std::array::from_fn(|q| hash_x(x[q & 1], yz[q >> 1]) as f32 / u32::MAX as f32)
}

/// Smooth value noise in -1..1.
pub fn noise(p: V3) -> f32 {
    noise4([p; 4])[0]
}

/// `noise` of four points at once.
fn noise4(p: [V3; 4]) -> F4 {
    LATTICE.with_borrow_mut(|l| noise_in(l, &p))
}

#[inline]
fn noise_in(l: &mut Lattice, p: &[V3; 4]) -> F4 {
    let (px, py, pz) = (p.map(|p| p.x), p.map(|p| p.y), p.map(|p| p.z));
    let (ix, iy, iz) = (px.map(floor), py.map(floor), pz.map(floor));
    let mut r = [[0.0f32; 8]; 4];
    for i in 0..4 {
        let at = [ix[i], iy[i], iz[i]];
        let e = &mut l[slot(at)];
        if e.0 != at {
            *e = (at, corners(at));
        }
        r[i] = e.1;
    }
    let c: [F4; 8] = std::array::from_fn(|q| [r[0][q], r[1][q], r[2][q], r[3][q]]);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let u = each(|i| s(px[i] - ix[i] as f32));
    let v = each(|i| s(py[i] - iy[i] as f32));
    let w = each(|i| s(pz[i] - iz[i] as f32));
    let x00 = each(|i| c[0][i] + (c[1][i] - c[0][i]) * u[i]);
    let x10 = each(|i| c[2][i] + (c[3][i] - c[2][i]) * u[i]);
    let x01 = each(|i| c[4][i] + (c[5][i] - c[4][i]) * u[i]);
    let x11 = each(|i| c[6][i] + (c[7][i] - c[6][i]) * u[i]);
    let y0 = each(|i| x00[i] + (x10[i] - x00[i]) * v[i]);
    let y1 = each(|i| x01[i] + (x11[i] - x01[i]) * v[i]);
    each(|i| (y0[i] + (y1[i] - y0[i]) * w[i]) * 2.0 - 1.0)
}

const OCTAVE2: V3 = V3 { x: 5.1, y: 1.3, z: 7.7 };
const OCTAVE3: V3 = V3 { x: 2.2, y: 9.1, z: 3.4 };

pub fn fbm(p: V3) -> f32 {
    let c = p * 4.1 + OCTAVE3;
    let n = noise4([p, p * 2.03 + OCTAVE2, c, c]);
    n[0] * 0.55 + n[1] * 0.3 + n[2] * 0.15
}

/// `fbm` of four points at once.
fn fbm4(p: [V3; 4]) -> F4 {
    let (a, b, c) = LATTICE.with_borrow_mut(|l| {
        let a = noise_in(l, &p);
        let b = noise_in(l, &p.map(|p| p * 2.03 + OCTAVE2));
        (a, b, noise_in(l, &p.map(|p| p * 4.1 + OCTAVE3)))
    });
    each(|i| a[i] * 0.55 + b[i] * 0.3 + c[i] * 0.15)
}

/// Cell noise: distance to the nearest and second nearest feature point, and the nearest cell's id.
fn cells(p: V3) -> (f32, f32, u32) {
    let [d1, d2, id] = cells4([p; 4]);
    (d1[0], d2[0], id[0].to_bits())
}

/// `cells` of four neighbouring points at once; the ids are the bits of the third row. Cells are
/// visited from near to far and left as soon as no feature point in them can be among the two
/// nearest: about ten of the 27 are looked at.
fn cells4(p: [V3; 4]) -> [F4; 3] {
    let (px, py, pz) = (p.map(|p| p.x), p.map(|p| p.y), p.map(|p| p.z));
    // per axis: the cells in reach, nearest first, with the square of the way to their points
    let axis = |v: &F4| -> ([(f32, i32); 4], usize) {
        let (lo, hi) = (v[0].min(v[1]).min(v[2].min(v[3])), v[0].max(v[1]).max(v[2].max(v[3])));
        let (a, b) = (floor(lo) - 1, (floor(hi) + 1).min(floor(lo) + 2));
        let mut o = [(0.0, 0); 4];
        let n = (b - a + 1) as usize;
        for (k, o) in o[..n].iter_mut().enumerate() {
            let i = a + k as i32;
            let gap = (i as f32 + 0.149 - hi).max(lo - i as f32 - 0.851).max(0.0);
            *o = (gap * gap, i);
        }
        for k in 1..n {
            let mut m = k;
            while m > 0 && o[m].0 < o[m - 1].0 {
                o.swap(m, m - 1);
                m -= 1;
            }
        }
        (o, n)
    };
    let ((ax, nx), (ay, ny), (az, nz)) = (axis(&px), axis(&py), axis(&pz));
    let (mut d1, mut d2, mut id) = ([9.0f32; 4], [9.0f32; 4], [0.0f32; 4]);
    let mut reach = 9.0f32;
    for &(gz, z) in &az[..nz] {
        if gz >= reach {
            break;
        }
        let hz = hash_z(z);
        for &(gy, y) in &ay[..ny] {
            if gz + gy >= reach {
                break;
            }
            let hy = hash_y(y, hz);
            for &(gx, x) in &ax[..nx] {
                if gz + gy + gx >= reach {
                    break;
                }
                let h = hash_x(x as u32, hy);
                let jit = |s: u32| 0.15 + 0.7 * ((h >> s) & 1023) as f32 / 1023.0;
                let q = v3(x as f32 + jit(0), y as f32 + jit(10), z as f32 + jit(20));
                let e = each(|i| {
                    let (x, y, z) = (q.x - px[i], q.y - py[i], q.z - pz[i]);
                    x * x + y * y + z * z
                });
                let least = |a: f32, b: f32| if a < b { a } else { b };
                let most = |a: f32, b: f32| if a < b { b } else { a };
                id = each(|i| if e[i] < d1[i] { f32::from_bits(h) } else { id[i] });
                d2 = each(|i| least(d2[i], most(d1[i], e[i])));
                d1 = each(|i| least(d1[i], e[i]));
                reach = most(most(d2[0], d2[1]), most(d2[2], d2[3]));
            }
        }
    }
    [d1.map(f32::sqrt), d2.map(f32::sqrt), id]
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

/// One feather: `t` rises from the shadow under the row above to the free edge.
fn tile(a: f32, row: f32, t: f32) -> f32 {
    let a = a + 0.5 * row.rem_euclid(2.0);
    let fa = a - a.floor() - 0.5;
    smoothstep(0.0, 0.5, t - fa * fa * 2.0 + 0.2)
}

/// A saw tooth whose drop takes a fifth of the tooth instead of no width at all.
fn ramp(t: f32) -> f32 {
    if t < 0.8 { t / 0.8 } else { 1.0 - smoothstep(0.8, 1.0, t) }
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
        // fur takes it from the finished surface alone: a rule per piece draws the pieces
        if self.cover == Cover::Fur {
            let y = s.p.y / self.back.max(0.1);
            // a tabby's pale belly comes in softly
            let from = if self.pattern == "stripes" { 0.3 } else { 0.05 };
            let down = smoothstep(from, -0.75, s.n.y);
            let legs = 0.55 * inner * smoothstep(0.95, 0.6, y);
            return down.max(legs) * smoothstep(0.12, 0.35, y) * (1.0 - self.on_tail(s));
        }
        match s.prim.tag {
            Tag::Torso | Tag::Neck | Tag::Tail => smoothstep(0.05, -0.65, s.n.y),
            Tag::Jaw => smoothstep(0.55, -0.35, s.n.y),
            Tag::Head | Tag::Snout => 0.7 * smoothstep(-0.2, -0.8, s.n.y),
            Tag::Leg | Tag::Shank => {
                // gone before the foot: it has no belly colour and the two would meet in an edge
                let high = smoothstep(0.06, 0.2, s.p.y / self.size.max(0.1));
                (0.55 * inner + 0.6 * smoothstep(-0.1, -0.7, s.n.y)).min(1.0) * high
            }
            Tag::Udder => 1.0,
            _ => 0.0,
        }
    }

    /// 1 on the tail: behind its root, near the middle and above the hocks.
    fn on_tail(&self, s: &Spot) -> f32 {
        let l = self.size.max(0.1);
        smoothstep(self.tail_z, self.tail_z - 0.035 * l, s.p.z)
            * smoothstep(0.065 * l, 0.045 * l, s.p.x.abs())
            * smoothstep(0.24, 0.32, s.p.y / self.back.max(0.1))
    }

    /// Cape of a shepherd dog: one level line along the flanks, from the rump to the nape, the
    /// chest left free; the tail is dark on top.
    fn cape(&self, s: &Spot) -> f32 {
        if s.prim.tag == Tag::Ear {
            return 0.7;
        }
        let l = self.size.max(0.1);
        let q = s.p * (1.0 / l);
        let y = s.p.y / self.back.max(0.1) + 0.09 * fbm(q * 9.0) + 0.04 * fbm(q * 27.0);
        let z = s.p.z + 0.02 * l * fbm(q * 14.0);
        let body = smoothstep(0.7, 0.86, y)
            * smoothstep(self.neck_z + 0.06 * l, self.neck_z - 0.04 * l, z)
            * (1.0 - smoothstep(0.45, 0.8, s.n.z));
        let tail = self.on_tail(s);
        body * (1.0 - tail) + tail * smoothstep(-0.3, 0.5, s.n.y - 0.7 * s.n.z)
    }

    /// Tabby: bars that follow the ribs, rings on legs and tail, a dark line along the spine.
    fn tabby(&self, s: &Spot, under: f32) -> f32 {
        let l = self.size.max(0.1);
        let q = s.p * (1.0 / l);
        let y = s.p.y / self.back.max(0.1);
        let warp = fbm(q * 11.0) * 2.4;
        let legs = smoothstep(0.8, 0.62, y) * (1.0 - self.on_tail(s));
        let ribs = (q.z * 135.0 + warp * 1.6 + q.y * 30.0).sin();
        let rings = (q.y * 150.0 + warp * 1.2).sin();
        let wave = ribs + (rings - ribs) * legs + 0.35 * fbm(q * 23.0);
        let broken = smoothstep(-0.45, -0.1, fbm(q * 27.0));
        // the face keeps its marks small
        let face = 1.0 - 0.65 * smoothstep(self.neck_z, self.neck_z + 0.09 * l, s.p.z);
        // on the trunk the bars narrow to points and die away over the lower flank
        let flank = smoothstep(-0.55, 0.35, s.n.y + 0.12 * fbm(q * 19.0));
        let thin = (1.0 - flank) * (1.0 - legs);
        // unbroken where they narrow, or the tips drip off as single dots
        let bars = smoothstep(0.4 + 0.45 * thin, 0.85 + 0.3 * thin, wave)
            * (broken + (1.0 - broken) * smoothstep(0.0, 0.5, thin))
            * smoothstep(0.1, 0.25, y);
        let spine = smoothstep(0.82, 0.97, s.n.y) * smoothstep(0.8, 0.95, y) * (0.55 + 0.25 * broken);
        // the lines between the ears: they run along the head, from above the eyes to the nape
        let brow = self.muzzle.filter(|_| s.prim.tag != Tag::Ear).map_or(0.0, |(nose, _)| {
            smoothstep(0.045, 0.062, (s.p.y - nose.y) / l)
                * smoothstep(0.1, 0.5, s.n.y + 0.5 * s.n.z)
                * smoothstep(self.neck_z, self.neck_z + 0.05 * l, s.p.z)
                * smoothstep(0.35, 0.8, (q.x * 250.0 + 1.2 * fbm(q * 30.0)).cos())
        });
        // rings go all the way round a leg
        (bars.max(spine) * face).max(0.85 * brow) * (flank + (1.0 - flank) * legs) * (1.0 - under * legs)
    }

    fn pattern_at(&self, mut c: [f32; 3], s: &Spot, under: f32) -> [f32; 3] {
        let l = self.size.max(0.1);
        let q = s.p * (1.0 / l);
        let top = 1.0 - under;
        match self.pattern.as_str() {
            "stripes" if self.cover == Cover::Fur => c = mix(c, self.mark, self.tabby(s, under) * 0.85),
            "saddle" if self.cover == Cover::Fur => c = mix(c, self.mark, self.cape(s) * 0.92),
            "stripes" => {
                let warp = fbm(q * 11.0) * 2.4;
                let (pitch, wander, from, to, broken) = (100.0, 1.0, 0.25, 0.75, 1.0);
                let wave = (q.z * pitch + warp * wander + q.y * 12.0).sin() + 0.35 * fbm(q * 23.0);
                let high = smoothstep(-0.35, 0.55, s.n.y);
                let part = match s.prim.tag {
                    Tag::Leg | Tag::Shank => 0.45,
                    Tag::Foot | Tag::Pad | Tag::Jaw => 0.0,
                    Tag::Head | Tag::Snout => 0.4,
                    _ => 1.0,
                };
                c = mix(c, self.mark, smoothstep(from, to, wave) * broken * high * top * part * 0.88);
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
                let front = 1.0 - smoothstep(0.45, 0.8, s.n.z);
                let w = if back { smoothstep(0.0, 0.45, edge) * front } else { 0.0 };
                c = mix(c, self.mark, w * 0.92);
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
        if self.pattern == "coat" && matches!(tag, Tag::Leg | Tag::Shank | Tag::Foot) {
            // a soft stocking that fades out again above the hoof: a hard band reads as a boot,
            // and dark down to the ground the hoof would have no edge
            let y = s.p.y / l + 0.015 * fbm(q * 30.0);
            let low = smoothstep(0.21, 0.09, y) * smoothstep(0.02, 0.07, y);
            c = mix(c, self.points, 0.85 * low);
        }
        // by distance from the nose, so no seam shows where one piece of the face ends
        let masked = self.pattern == "coat" || (self.pattern == "saddle" && self.cover == Cover::Fur);
        if let Some((at, r)) = self.muzzle.filter(|_| masked) {
            // a shepherd's mask is as dark as the saddle and reaches up to the eyes
            let (to, r, full) =
                if self.pattern == "saddle" { (self.mark, 1.3 * r, 0.85) } else { (self.points, r, 0.75) };
            let far = (s.p - at).len();
            if far < 1.13 * r {
                c = mix(c, to, smoothstep(r, 0.35 * r, far + 0.12 * r * fbm(q * 40.0)) * full);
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
            if bare && self.pattern == "stripes" {
                c = mix(c, self.mark, 0.85);
            }
        }
        if tag == Tag::Lid {
            // the dark rim that makes an eye read on a furred face
            c = match (bare, self.pattern.as_str()) {
                // a tabby's points are the pink of its nose: its rims take the stripe colour
                (true, "stripes") => mix(c, self.mark, 0.45),
                (true, _) => mix(c, self.points, 0.55),
                _ => shade(c, 0.85),
            };
        }
        if tag == Tag::Nose {
            c = mix(c, self.points, if bare { 0.9 } else { 0.3 });
            // a shepherd's nose stands out black from the dark mask around it
            if bare && self.pattern == "saddle" {
                c = shade(c, 0.4);
            }
        }
        // mottling at two sizes so no large area is flat
        c = shade(c, 1.0 + 0.13 * fbm(q * 8.0) + 0.07 * fbm(q * 31.0));
        // dust and mud on whatever walks
        if s.p.y > 0.14 * l {
            return c;
        }
        let low = smoothstep(0.1, 0.0, s.p.y / l + 0.035 * fbm(q * 25.0));
        mix(c, [0.11, 0.075, 0.045], 0.55 * low)
    }

    /// Short coat: streaks along the lie of the hair, -1..1.
    fn hair(&self, s: &Spot) -> f32 {
        self.hair4([s.p; 4])[0]
    }

    fn hair4(&self, p: [V3; 4]) -> F4 {
        let f = 430.0 / self.size.max(0.1);
        let lie = p.map(|p| smoothstep(0.5, 0.75, p.y / self.back.max(0.1)));
        let at = |k: V3| {
            let q = p.map(|p| v3(p.x * k.x, p.y * k.y, p.z * k.z));
            let (a, b) = (noise4(q), noise4(q.map(|q| q * 2.3)));
            each(|i| a[i] * 0.7 + b[i] * 0.3)
        };
        // most of the body lies wholly in one direction
        if lie == [1.0; 4] {
            return at(v3(f, f, f * 0.13));
        }
        let down = at(v3(f, f * 0.13, f));
        if lie == [0.0; 4] {
            return down;
        }
        let along = at(v3(f, f, f * 0.13));
        each(|i| down[i] + (along[i] - down[i]) * lie[i])
    }

    /// Place in the feather pattern: along the body and across the rows.
    fn feather_at(&self, s: &Spot) -> (f32, f32) {
        let size = self.size.max(0.1) * if s.prim.tag == Tag::Head { 0.022 } else { 0.042 };
        ((s.p.z + 0.3 * s.p.y) / size, (s.p.y - s.p.x.abs()) / (0.55 * size))
    }

    /// Overlapping rows of feathers: (row tint, 1 on the feather .. 0 in its shadow).
    fn feather(&self, s: &Spot) -> (f32, f32) {
        let (a, b) = self.feather_at(s);
        let row = b.floor();
        let tint = rnd((a + 0.5 * row.rem_euclid(2.0)).floor() as i32, row as i32, 0, 7) - 0.5;
        (tint, tile(a, row, b - row))
    }

    /// The same rows as relief, run into the row above: a step becomes a white line in a normal
    /// map.
    fn feather_relief(&self, s: &Spot) -> f32 {
        let (a, b) = self.feather_at(s);
        let row = b.floor();
        let here = tile(a, row, b - row);
        here + (tile(a, row + 1.0, 0.0) - here) * smoothstep(0.75, 1.0, b - row)
    }

    /// Relief in metres above the surface at four points of one spot (`s.p` is not used), for the
    /// normal map.
    pub fn height4(&self, p: [V3; 4], s: &Spot, folds: &[Fold]) -> F4 {
        let l = self.size.max(0.1);
        let q = p.map(|p| p * (1.0 / l));
        let tag = s.prim.tag;
        if matches!(tag, Tag::Socket | Tag::Mouth | Tag::Gum) {
            return [0.0; 4];
        }
        // a small animal is seen from near: the same relief in proportion reads as plaster
        let fine = self.cover == Cover::Fur && self.size < 0.9;
        let rough = if fine { 0.0002 } else { 0.0007 } * l;
        let mut h = fbm4(q.map(|q| q * 75.0)).map(|n| rough * n);
        match self.cover {
            Cover::Scales => {
                let size = self.grain(s);
                if self.plated(s) {
                    let n = noise4(q.map(|q| q * 40.0));
                    for i in 0..4 {
                        let t = p[i].dot(s.prim.axis()) / (size * 1.5) + 0.25 * n[i];
                        h[i] += 0.1 * size * ramp(t - t.floor());
                    }
                } else {
                    // scattered bigger bumps on the upper side
                    let bumps =
                        s.n.y > -0.2 && matches!(tag, Tag::Torso | Tag::Neck | Tag::Tail | Tag::Head | Tag::Snout);
                    let [d1, d2, _] = cells4(p.map(|p| p * (1.0 / size)));
                    h = each(|i| h[i] + 0.11 * size * smoothstep(0.0, 0.45, d2[i] - d1[i]).sqrt());
                    if bumps {
                        let [d, _, id] = cells4(p.map(|p| p * (1.0 / (3.1 * size)) + v3(11.0, 3.0, 7.0)));
                        for i in 0..4 {
                            if id[i].to_bits() & 255 < 80 {
                                h[i] += 0.28 * size * smoothstep(0.45, 0.05, d[i]);
                            }
                        }
                    }
                }
            }
            Cover::Fur => {
                let n = self.hair4(p);
                let deep = if fine { 0.0004 } else { 0.0009 } * l;
                h = each(|i| h[i] + deep * n[i]);
            }
            Cover::Hide => {
                let warp = fbm4(q.map(|q| q * 20.0));
                let n = noise4(std::array::from_fn(|i| q[i] * 55.0 + v3(warp[i], 0.0, 0.0)));
                let size = self.grain(s);
                let [d1, d2, _] = cells4(p.map(|p| p * (1.0 / size)));
                h = each(|i| {
                    let h = h[i] - 0.0006 * l * (1.0 - n[i].abs()).powi(6);
                    h + 0.05 * size * smoothstep(0.0, 0.3, d2[i] - d1[i])
                });
            }
            Cover::Feathers => {
                for i in 0..4 {
                    h[i] += 0.0025 * l * self.feather_relief(&Spot { p: p[i], n: s.n, prim: s.prim });
                }
            }
        }
        // creases where the skin bunches at a joint
        let soft = if matches!(self.cover, Cover::Fur | Cover::Feathers) { 0.015 } else { 0.045 };
        for f in folds {
            let d = p.map(|p| p - f.at);
            if d.iter().all(|d| d.dot(*d) >= (1.7 * f.r) * (1.7 * f.r)) {
                continue;
            }
            let (warp, deep) = (noise4(q.map(|q| q * 35.0)), noise4(q.map(|q| q * 18.0)));
            for i in 0..4 {
                let near = smoothstep(1.7 * f.r, 0.8 * f.r, d[i].len());
                let along = d[i].dot(f.axis);
                let t = along / (0.3 * f.r) + 0.6 * warp[i];
                let groove = (1.0 - (t * std::f32::consts::PI).sin().abs()).powi(3);
                let fade = smoothstep(1.6, 0.4, (along / f.r).abs());
                h[i] -= soft * f.r * groove * near * fade * (0.6 + 0.4 * deep[i]);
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
