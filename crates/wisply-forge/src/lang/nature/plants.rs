//! `plant KIND ...` (grass, bushes, ferns, flowers, trees, ivy) and `crag` (broken rock) as ordinary
//! mesh parts, so they show in every picture and export. One that stands more than once is meshed
//! once ([`Placed`]).

use super::*;
use crate::mesh::Raw;
use crate::scene::MeshData;
use std::f32::consts::TAU;

pub(super) const PLANT: &str = "plant grass 3 2 at 0 0 0 | plant tree 3 at 1 0 0 | plant ivy 2 3 at 0 0 0.5";
const CRAG: &str = "crag 2 3 1.5 at 0 0 0 [seed=2 rot=30 color=#5a564c]";
const KINDS: &[&str] = &["grass", "bush", "fern", "flowers", "tree", "ivy"];
const MAX_PLANTS: usize = 400;
/// Most leaves or blades of one statement.
const MAX_LEAVES: usize = 14_000;
/// Gap between the two faces of a leaf, so that their normals stay apart.
const SKIN: f32 = 0.0012;

struct Rng(u32, u32);

impl Rng {
    /// 0..1
    fn next(&mut self) -> f32 {
        self.1 = self.1.wrapping_add(1);
        (crate::math::hash32(self.0.wrapping_mul(0x9e37_79b9) ^ crate::math::hash32(self.1)) >> 8) as f32
            / (1u32 << 24) as f32
    }
    /// -1..1
    fn signed(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
    fn unit(&mut self) -> V3 {
        let y = self.signed();
        let (s, c) = (self.next() * TAU).sin_cos();
        let r = (1.0 - y * y).max(0.0).sqrt();
        v3(c * r, y, s * r)
    }
}

/// The triangles of a plant, one bucket per colour.
#[derive(Default)]
struct Plant {
    buckets: Vec<(&'static str, [f32; 3], Raw)>,
}

impl Plant {
    fn raw(&mut self, mat: &'static str, color: [f32; 3]) -> &mut Raw {
        let i = match self.buckets.iter().position(|b| b.0 == mat && b.1 == color) {
            Some(i) => i,
            None => {
                self.buckets.push((mat, color, Raw::default()));
                self.buckets.len() - 1
            }
        };
        &mut self.buckets[i].2
    }
}

/// One triangle seen from both sides.
fn both(raw: &mut Raw, a: V3, b: V3, c: V3) {
    let n = (b - a).cross(c - a);
    if n.len() < 1e-12 {
        return;
    }
    let back = n.norm() * -SKIN;
    let at = raw.pos.len() as u32;
    raw.pos.extend([a, b, c, a + back, b + back, c + back]);
    raw.tri.extend([[at, at + 1, at + 2], [at + 3, at + 5, at + 4]]);
}

/// Any direction across `d`.
fn across(d: V3) -> V3 {
    let up = if d.y.abs() > 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
    d.cross(up).norm()
}

/// A pointed leaf from `base` along `dir`, facing `face`, folded along its midrib.
fn leaf(raw: &mut Raw, base: V3, dir: V3, face: V3, len: f32, wide: f32) {
    let d = dir.norm();
    let side = d.cross(face);
    let side = if side.len() > 1e-4 { side.norm() } else { across(d) };
    let n = side.cross(d).norm();
    let mid = base + d * (len * 0.48) - n * (wide * 0.18);
    let left = base + d * (len * 0.42) - side * (wide * 0.5);
    let right = base + d * (len * 0.42) + side * (wide * 0.5);
    let tip = base + d * len;
    both(raw, base, right, mid);
    both(raw, right, tip, mid);
    both(raw, tip, left, mid);
    both(raw, left, base, mid);
}

/// A leaf too small for its fold to show: a diamond of two triangles, half the cost of `leaf`.
fn flat_leaf(raw: &mut Raw, base: V3, dir: V3, face: V3, len: f32, wide: f32) {
    let d = dir.norm();
    let side = d.cross(face);
    let side = if side.len() > 1e-4 { side.norm() } else { across(d) };
    let left = base + d * (len * 0.45) - side * (wide * 0.5);
    let right = base + d * (len * 0.45) + side * (wide * 0.5);
    let tip = base + d * len;
    both(raw, base, right, tip);
    both(raw, base, tip, left);
}

/// A closed tube along `pts` with a radius at every point.
fn tube(raw: &mut Raw, pts: &[V3], radii: &[f32], sides: usize) {
    let n = pts.len().min(radii.len());
    if n < 2 {
        return;
    }
    let start = raw.pos.len() as u32;
    for i in 0..n {
        let d = (pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)]).norm();
        let u = across(d);
        let v = d.cross(u);
        for k in 0..sides {
            let (s, c) = (k as f32 / sides as f32 * TAU).sin_cos();
            raw.pos.push(pts[i] + u * (c * radii[i]) + v * (s * radii[i]));
        }
    }
    let at = |i: usize, k: usize| start + (i * sides + k % sides) as u32;
    for i in 0..n - 1 {
        for k in 0..sides {
            raw.tri.push([at(i, k), at(i, k + 1), at(i + 1, k + 1)]);
            raw.tri.push([at(i, k), at(i + 1, k + 1), at(i + 1, k)]);
        }
    }
    for k in 1..sides - 1 {
        raw.tri.push([at(0, 0), at(0, k + 1), at(0, k)]);
        raw.tri.push([at(n - 1, 0), at(n - 1, k), at(n - 1, k + 1)]);
    }
}

/// The greens of one plant; `color=` gives the middle one.
fn greens(color: Option<[f32; 3]>) -> [[f32; 3]; 3] {
    let c = color.unwrap_or([0.27, 0.42, 0.14]);
    let shade = |k: f32, warm: f32| [(c[0] * k + warm).min(1.0), (c[1] * k + warm * 0.6).min(1.0), (c[2] * k).min(1.0)];
    [shade(0.72, 0.0), c, shade(1.22, 0.05)]
}

/// A curved blade of grass in `rings` pieces.
fn blade(raw: &mut Raw, base: V3, lean: V3, height: f32, wide: f32, rings: usize) {
    let side = across(lean) * (wide * 0.5);
    let at = |t: f32| base + v3(0.0, height * (t - 0.28 * t * t * t), 0.0) + lean * (height * 0.75 * t * t);
    let ring = |t: f32| (at(t) - side * (1.0 - t * t), at(t) + side * (1.0 - t * t));
    for i in 0..rings {
        let (a, b) = (ring(i as f32 / rings as f32), ring((i + 1) as f32 / rings as f32));
        both(raw, a.0, a.1, b.1);
        if i + 1 < rings {
            both(raw, a.0, b.1, b.0);
        }
    }
}

fn grass(p: &mut Plant, rng: &mut Rng, w: f32, d: f32, h: f32, color: [[f32; 3]; 3]) {
    const PER: usize = 11;
    // a mown lawn is seen from a few metres: fewer, broader and simpler blades cover the same ground
    let lawn = h < 0.15;
    let (rings, most) = if lawn { (2, MAX_LEAVES / 3) } else { (3, MAX_LEAVES) };
    let mut step = (h * 0.34).max(if lawn { 0.06 } else { 0.03 });
    while ((w / step).ceil() * (d / step).ceil()) as usize * PER > most {
        step *= 1.1;
    }
    let wide = if lawn { (step * 0.13).clamp(0.006, 0.016) } else { h * 0.045 };
    let (nx, nz) = ((w / step).ceil().max(1.0) as usize, (d / step).ceil().max(1.0) as usize);
    for j in 0..nz {
        for i in 0..nx {
            let cell = v3(
                ((i as f32 + 0.5 + 0.45 * rng.signed()) / nx as f32 - 0.5) * w,
                0.0,
                ((j as f32 + 0.5 + 0.45 * rng.signed()) / nz as f32 - 0.5) * d,
            );
            let tall = h * (0.55 + 0.45 * rng.next());
            let tone = (rng.next() * 3.0) as usize % 3;
            for _ in 0..PER {
                let out = v3(rng.signed(), 0.0, rng.signed()) * 0.8;
                // tufts in a meadow, an even cover on a lawn
                let mut base = cell + out * (step * if lawn { 0.9 } else { 0.45 });
                if lawn {
                    base = v3(base.x.clamp(-0.5 * w, 0.5 * w), 0.0, base.z.clamp(-0.5 * d, 0.5 * d));
                }
                let high = tall * (0.6 + 0.4 * rng.next());
                blade(p.raw("moss", color[tone]), base, out, high, wide.max(0.004), rings);
            }
        }
    }
}

fn bush(p: &mut Plant, rng: &mut Rng, r: f32, color: [[f32; 3]; 3]) {
    let center = v3(0.0, r * 0.85, 0.0);
    for k in 0..11 {
        let to = center + rng.unit() * (r * 0.65);
        let mid = to * 0.5 + v3(0.0, r * 0.12 * (k % 3) as f32, 0.0);
        tube(p.raw("bark", [0.24, 0.18, 0.12]), &[V3::ZERO, mid, to], &[r * 0.04, r * 0.022, r * 0.008], 5);
    }
    for _ in 0..850 {
        let dir = rng.unit();
        let far = r * (0.55 + 0.45 * rng.next().sqrt());
        let at = center + v3(dir.x * far, dir.y * far * 0.85, dir.z * far);
        if at.y < r * 0.04 {
            continue;
        }
        // the inside and the underside are in the shade of the rest
        let tone = if far < r * 0.75 || dir.y < -0.2 {
            0
        } else if rng.next() < 0.7 {
            1
        } else {
            2
        };
        let face = (dir + v3(0.0, 0.7, 0.0) + rng.unit() * 0.5).norm();
        let along = (across(face) * rng.signed() + rng.unit() * 0.7 + dir * 0.5).norm();
        let len = r * (0.143 + 0.091 * rng.next());
        flat_leaf(p.raw("leaf", color[tone]), at, along, face, len, len * 0.6);
    }
}

fn fern(p: &mut Plant, rng: &mut Rng, r: f32, color: [[f32; 3]; 3]) {
    let fronds = 13;
    for k in 0..fronds {
        let a = (k as f32 + 0.6 * rng.next()) / fronds as f32 * TAU;
        let out = v3(a.cos(), 0.0, a.sin());
        let reach = r * (0.7 + 0.35 * rng.next());
        let lift = 0.7 + 0.8 * rng.next();
        let at = |t: f32| out * (reach * t) + v3(0.0, reach * (1.35 * lift * t - 1.1 * t * t) + r * 0.03, 0.0);
        let rib: Vec<V3> = (0..=8).map(|i| at(i as f32 / 8.0)).collect();
        let radii: Vec<f32> = (0..=8).map(|i| r * 0.011 * (1.0 - i as f32 / 9.0)).collect();
        let tone = (rng.next() * 3.0) as usize % 3;
        tube(p.raw("leaf", color[0]), &rib, &radii, 4);
        for i in 1..16 {
            let t = i as f32 / 16.0;
            let dir = (at(t + 0.02) - at(t - 0.02)).norm();
            let side = dir.cross(v3(0.0, 1.0, 0.0)).norm();
            let len = reach * 0.24 * (1.0 - t * 0.75);
            for s in [-1.0f32, 1.0] {
                let way = (side * s + dir * 0.55 - v3(0.0, 0.18, 0.0)).norm();
                leaf(p.raw("leaf", color[tone]), at(t), way, v3(0.0, 1.0, 0.0), len, len * 0.34);
            }
        }
        leaf(
            p.raw("leaf", color[tone]),
            at(0.95),
            (at(1.0) - at(0.9)).norm(),
            v3(0.0, 1.0, 0.0),
            reach * 0.1,
            reach * 0.03,
        );
    }
}

fn flowers(p: &mut Plant, rng: &mut Rng, w: f32, d: f32, h: f32, color: Option<[f32; 3]>) {
    const PETALS: [[f32; 3]; 4] = [[0.95, 0.93, 0.88], [0.95, 0.76, 0.12], [0.86, 0.28, 0.45], [0.50, 0.33, 0.78]];
    let green = greens(None);
    let n = ((w * d * 38.0).ceil() as usize).clamp(3, 500);
    for _ in 0..n {
        let base = v3(rng.signed() * w * 0.5, 0.0, rng.signed() * d * 0.5);
        let tall = h * (0.55 + 0.45 * rng.next());
        let lean = v3(rng.signed(), 0.0, rng.signed()) * (tall * 0.14);
        let top = base + lean + v3(0.0, tall, 0.0);
        let mid = base + lean * 0.3 + v3(0.0, tall * 0.55, 0.0);
        tube(p.raw("leaf", green[0]), &[base, mid, top], &[h * 0.012; 3], 3);
        for _ in 0..3 {
            let way = v3(rng.signed(), 0.5, rng.signed()).norm();
            let from = base.lerp(mid, rng.next());
            leaf(p.raw("leaf", green[1]), from, way, v3(0.0, 1.0, 0.0), h * 0.28, h * 0.07);
        }
        let petal = color.unwrap_or(PETALS[(rng.next() * 4.0) as usize % 4]);
        let face = (v3(0.0, 1.0, 0.0) + lean * (1.0 / tall.max(1e-3)) + rng.unit() * 0.3).norm();
        let u = across(face);
        let v = face.cross(u);
        let size = h * (0.085 + 0.04 * rng.next());
        let turn = rng.next() * TAU;
        for k in 0..6 {
            let (s, c) = (turn + k as f32 / 6.0 * TAU).sin_cos();
            leaf(p.raw("leaf", petal), top, u * c + v * s + face * 0.22, face, size, size * 0.62);
        }
        for k in 0..6 {
            let at = |k: usize| {
                let (s, c) = (turn + k as f32 / 6.0 * TAU).sin_cos();
                top + (u * c + v * s) * (size * 0.3) + face * (size * 0.1)
            };
            both(p.raw("leaf", [0.85, 0.55, 0.05]), top + face * (size * 0.24), at(k), at(k + 1));
        }
    }
}

fn branch(
    p: &mut Plant,
    rng: &mut Rng,
    from: V3,
    dir: V3,
    len: f32,
    radius: f32,
    depth: u32,
    color: &[[f32; 3]; 3],
    h: f32,
) {
    let bend = rng.unit() * 0.16;
    let mid = from + (dir + bend).norm() * (len * 0.5);
    let to = mid + (dir + v3(0.0, 0.22, 0.0)).norm() * (len * 0.5);
    tube(p.raw("bark", [0.26, 0.20, 0.15]), &[from, mid, to], &[radius, radius * 0.78, radius * 0.56], 6);
    if depth == 0 {
        let tone = (rng.next() * 3.0) as usize % 3;
        // many small leaves: few large ones read as cut paper from a few metres away
        for _ in 0..115 {
            let off = rng.unit() * (h * 0.13 * rng.next().powf(0.4));
            let at = to + v3(off.x, off.y * 0.7, off.z);
            // faces mostly outwards and up, or neighbours flash light and dark like confetti
            let face = (off.norm() + v3(0.0, 0.9, 0.0) + rng.unit() * 0.4).norm();
            let long = h * (0.0242 + 0.0143 * rng.next());
            let shade = if off.y < -h * 0.03 { 0 } else { tone };
            let along = rng.unit();
            flat_leaf(p.raw("leaf", color[shade]), at, along, face, long, long * 0.62);
        }
        return;
    }
    let u = across(dir);
    let v = dir.cross(u);
    let turn = rng.next() * TAU;
    for k in 0..3 {
        let (s, c) = (turn + k as f32 / 3.0 * TAU + rng.signed() * 0.4).sin_cos();
        let spread = 0.65 + 0.35 * rng.next();
        let next = (dir + (u * c + v * s) * spread + v3(0.0, 0.18, 0.0)).norm();
        let shorter = len * (0.66 + 0.16 * rng.next());
        branch(p, rng, to, next, shorter, radius * 0.56, depth - 1, color, h);
    }
}

fn tree(p: &mut Plant, rng: &mut Rng, h: f32, color: [[f32; 3]; 3]) {
    let r = h * 0.04;
    let knee = v3(rng.signed() * h * 0.02, h * 0.2, rng.signed() * h * 0.02);
    let fork = v3(knee.x * 0.4, h * 0.38, knee.z * 0.4);
    let bark = [0.26, 0.20, 0.15];
    let low = v3(0.0, h * 0.03, 0.0);
    tube(p.raw("bark", bark), &[V3::ZERO, low, knee, fork], &[r * 1.6, r * 1.08, r * 0.86, r * 0.74], 10);
    let turn = rng.next() * TAU;
    for k in 0..4 {
        let (s, c) = (turn + k as f32 / 4.0 * TAU + rng.signed() * 0.35).sin_cos();
        let up = if k == 0 { 2.2 } else { 0.75 + 0.6 * rng.next() };
        branch(p, rng, fork, v3(c, up, s).norm(), h * 0.21, r * 0.55, 2, &color, h);
    }
}

fn ivy(p: &mut Plant, rng: &mut Rng, w: f32, h: f32, color: [[f32; 3]; 3]) {
    let walkers = ((w * 4.5).ceil() as usize).clamp(2, 60);
    let step = 0.07f32.max(h / 80.0);
    let mut leaves = 0;
    let mut starts: Vec<(V3, f32)> = (0..walkers)
        .map(|i| {
            let x = ((i as f32 + 0.5 + 0.4 * rng.signed()) / walkers as f32 - 0.5) * w;
            (v3(x, 0.0, 0.015), h * (0.45 + 0.55 * rng.next()))
        })
        .collect();
    let mut k = 0;
    while k < starts.len() && leaves < MAX_LEAVES {
        let (mut at, top) = starts[k];
        k += 1;
        let mut heading = rng.signed() * 0.5;
        let mut pts = vec![at];
        while at.y < top && pts.len() < 90 {
            heading = (heading + rng.signed() * 0.55).clamp(-1.2, 1.2);
            at += v3(heading.sin() * step, heading.cos() * step, 0.0);
            at.x = at.x.clamp(-w * 0.5, w * 0.5);
            at.z = 0.012 + 0.012 * rng.next();
            pts.push(at);
            // leaves get sparse towards the top
            let many = if at.y < top * 0.7 { 5 } else { 3 };
            for _ in 0..many {
                let off = v3(rng.signed() * step * 1.4, rng.signed() * step, 0.012 + 0.05 * rng.next());
                let down = v3(rng.signed(), -0.4 - rng.next(), 0.25).norm();
                let face = (v3(0.0, 0.35, 1.0) + rng.unit() * 0.45).norm();
                let len = 0.055 + 0.055 * rng.next();
                let tone = (rng.next() * 3.0) as usize % 3;
                leaf(p.raw("leaf", color[tone]), at + off, down, face, len, len * 0.82);
                leaves += 1;
            }
            if rng.next() < 0.06 && starts.len() < walkers * 3 {
                starts.push((at, (at.y + h * 0.3).min(h)));
            }
        }
        let n = pts.len();
        let radii: Vec<f32> = (0..n).map(|i| 0.012 * (1.0 - 0.8 * i as f32 / n as f32)).collect();
        tube(p.raw("bark", [0.22, 0.17, 0.11]), &pts, &radii, 4);
    }
}

/// Smooth noise in space, 0..1.
fn noise(seed: u32, p: V3) -> f32 {
    let cell = |v: f32| (v.floor() as i32, v - v.floor());
    let ((x, fx), (y, fy), (z, fz)) = (cell(p.x), cell(p.y), cell(p.z));
    let at = |i: i32, j: i32, k: i32| {
        let h = crate::math::hash32(seed ^ (x + i) as u32);
        let h = crate::math::hash32(h ^ (y + j) as u32);
        (crate::math::hash32(h ^ (z + k) as u32) >> 8) as f32 / (1u32 << 24) as f32
    };
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |j: i32, k: i32| mix(at(0, j, k), at(1, j, k), s(fx));
    mix(mix(row(0, 0), row(1, 0), s(fy)), mix(row(0, 1), row(1, 1), s(fy)), s(fz))
}

/// A block of rock standing on y = 0: a rounded box, broken up by noise, cracks and beds.
fn crag(raw: &mut Raw, seed: u32, size: V3) {
    let small = size.x.min(size.y).min(size.z);
    let n = ((size.max_elem() / 0.035) as usize).clamp(20, 64);
    let offset = v3((seed % 97) as f32 * 1.7, (seed % 89) as f32 * 2.3, (seed % 83) as f32 * 3.1);
    let shape = |q: V3| {
        let d = q.norm();
        let round = (d.x.abs().powi(6) + d.y.abs().powi(6) + d.z.abs().powi(6)).powf(-1.0 / 6.0);
        let p = v3(d.x * size.x, d.y * size.y, d.z * size.z) * (0.5 * round);
        let at = p * (1.6 / small.max(0.3)) + offset;
        let big = noise(seed, at * 0.8) - 0.5;
        // sharp grooves where a noise crosses its middle
        let crack = |f: f32| (1.0 - (noise(seed + 7, at * f) * 2.0 - 1.0).abs()).powi(3);
        let fine = noise(seed + 3, at * 4.3) - 0.5;
        let bed = p.y / (small * 0.22).max(0.08) + 1.4 * noise(seed + 5, at * 0.9);
        let ledge = ((bed - bed.floor()) * 3.0).min(1.0) - 0.5;
        let push = big * 0.34 + fine * 0.07 - crack(1.7) * 0.1 - crack(4.0) * 0.035 + ledge * 0.055;
        let out = v3(d.x / size.x, d.y / size.y, d.z / size.z).norm();
        let p = p + out * (push * small);
        v3(p.x, (p.y + size.y * 0.5).max(0.0), p.z)
    };
    // the six sides of a cube share their edges, so the surface is closed
    let mut seen = BTreeMap::new();
    for axis in 0..3 {
        for side in [0, n] {
            let mut at = |i: usize, j: usize| {
                let mut c = [0usize; 3];
                c[axis] = side;
                c[(axis + 1) % 3] = i;
                c[(axis + 2) % 3] = j;
                *seen.entry(c).or_insert_with(|| {
                    let f = |v: usize| (v as f32 / n as f32 * 2.0 - 1.0) * std::f32::consts::FRAC_PI_4;
                    raw.pos.push(shape(v3(f(c[0]).tan(), f(c[1]).tan(), f(c[2]).tan())));
                    raw.pos.len() as u32 - 1
                })
            };
            for i in 0..n {
                for j in 0..n {
                    let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                    let q = if side == n { q } else { [q[0], q[3], q[2], q[1]] };
                    raw.tri.push([q[0], q[1], q[2]]);
                    raw.tri.push([q[0], q[2], q[3]]);
                }
            }
        }
    }
}

impl Interp<'_> {
    pub(super) fn plant_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["at", "rot", "h", "color", "seed", "sway"];
        let rock = l.toks[0].s == "crag";
        let usage = if rock { CRAG } else { PLANT };
        let w = self.words_of(l, KEYS, usage)?;
        let (kind, sizes) = if rock {
            (&l.toks[0], &w.pos[..])
        } else {
            let Some(split) = w.pos.split_first() else {
                return Err(self.err(l, &l.toks[0], "plant needs a kind", PLANT));
            };
            split
        };
        let Some(&kind_name) = KINDS.iter().chain(&["crag"]).find(|k| **k == kind.s) else {
            let hint = match nearest(&kind.s, KINDS.iter().copied()) {
                Some(n) => format!("did you mean {n}?"),
                None => PLANT.into(),
            };
            return Err(self.err(l, kind, format!("unknown plant '{}'", kind.s), hint));
        };
        let need: &[&str] = match kind_name {
            "crag" => &["width", "height", "depth"],
            "grass" | "flowers" => &["width", "depth"],
            "ivy" => &["width", "height"],
            "tree" => &["height"],
            _ => &["radius"],
        };
        if sizes.len() != need.len() {
            let msg = format!("{kind_name} needs {}", need.join(" and "));
            return Err(self.err(l, kind, msg, usage));
        }
        let mut size = [0.0f32; 3];
        for (i, (t, what)) in sizes.iter().zip(need).enumerate() {
            size[i] = self.within(l, t.col, what, &t.s, 0.05, 60.0)?;
        }
        if self.scene.nature.plants >= MAX_PLANTS {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_PLANTS} plants"), "plant larger fields"));
        }
        self.scene.nature.plants += 1;
        let color = if w.keys.contains_key("color") { Some(self.colour(l, &w, "color", "")?) } else { None };
        let seed = self.opt(l, &w, "seed", 0.0, 1e6)?.map_or(1, |s| s as u32);
        let low = match kind_name {
            "grass" => self.opt(l, &w, "h", 0.02, 3.0)?.unwrap_or(0.22),
            "flowers" => self.opt(l, &w, "h", 0.02, 3.0)?.unwrap_or(0.3),
            _ => 0.0,
        };
        let sway = self.opt(l, &w, "sway", 0.0, 1.0)?.unwrap_or(match kind_name {
            "grass" => low * 0.14,
            "flowers" => low * 0.09,
            "tree" => size[0] * 0.014,
            "ivy" => 0.008,
            "crag" => 0.0,
            _ => size[0] * 0.03,
        });
        let at = self.place(l, &w, usage)?;
        let rot = self.opt(l, &w, "rot", -360.0, 360.0)?.unwrap_or(0.0);

        let key = format!("{kind_name} {size:?} {low} {color:?} {seed}");
        let proto = match self.scene.nature.protos.iter().find(|p| p.0 == key) {
            Some(p) => p.1.clone(),
            None => {
                let mut plant = Plant::default();
                let rng = &mut Rng(seed, 0);
                let green = greens(color);
                match kind_name {
                    "grass" => grass(&mut plant, rng, size[0], size[1], low, green),
                    "bush" => bush(&mut plant, rng, size[0], green),
                    "fern" => fern(&mut plant, rng, size[0], green),
                    "flowers" => flowers(&mut plant, rng, size[0], size[1], low, color),
                    "tree" => tree(&mut plant, rng, size[0], green),
                    "crag" => {
                        let c = color.unwrap_or([0.33, 0.31, 0.27]);
                        crag(plant.raw("stone", c), seed, v3(size[0], size[1], size[2]));
                    }
                    _ => ivy(&mut plant, rng, size[0], size[1], green),
                }
                let part = Arc::new(plant_part(l, kind_name, plant));
                self.scene.nature.protos.push((key, part.clone()));
                part
            }
        };
        let mut name = kind_name.to_string();
        let mut k = 1;
        while self.scene.parts.iter().any(|p| p.name == name) {
            k += 1;
            name = format!("{kind_name}_{k}");
        }
        let (s, c) = rot.to_radians().sin_cos();
        // `at` is already in the space of the model; only the turn is new
        let xf = Xf { m: [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]], t: at };
        let unit = proto.bodies.iter().fold(crate::math::Aabb::EMPTY, |b, x| b.union(&x.prim.local_bounds()));
        let mut part = (*proto).clone();
        part.name = name.clone();
        part.line = l.no;
        part.file = l.file.clone();
        part.bodies.iter_mut().for_each(|b| b.copies = vec![xf]);
        part.of = Some(Placed { part: proto, unit: unit.size().max_elem(), at: xf });
        self.scene.parts.push(part);
        if sway > 0.0 {
            self.scene.nature.sway.push((name, sway));
        }
        Ok(())
    }
}

/// The plant as a part: one body per colour.
fn plant_part(l: &Line, name: &str, plant: Plant) -> Part {
    let spec = |mat: &str, c: [f32; 3]| MatSpec {
        base: MatBase::Preset { name: mat.into(), color: Some(c) },
        ..Default::default()
    };
    let first = plant.buckets.first().map_or_else(|| spec("leaf", [0.3, 0.4, 0.15]), |b| spec(b.0, b.1));
    let bodies = plant
        .buckets
        .into_iter()
        .map(|(mat, color, raw)| Body {
            op: Op::Add,
            prim: Prim::Mesh(MeshData(Arc::new(raw), None)),
            copies: vec![Xf::IDENTITY],
            round: 0.0,
            bevel: 0.0,
            seg: None,
            taper: 1.0,
            subd: 0,
            mat: Some(spec(mat, color)),
            gear: None,
            line: l.no,
            file: l.file.clone(),
        })
        .collect();
    Part {
        name: name.into(),
        parent: None,
        pivot: None,
        mat: first,
        blend: 0.0,
        detail: Detail::Mid,
        bodies,
        of: None,
        line: l.no,
        file: l.file.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leaf_has_two_faces_that_look_apart() {
        let mut raw = Raw::default();
        leaf(&mut raw, V3::ZERO, v3(0.0, 0.0, 1.0), v3(0.0, 1.0, 0.0), 1.0, 0.5);
        assert_eq!(raw.tri.len(), 8);
        let normal = |t: [u32; 3]| {
            let [a, b, c] = t.map(|i| raw.pos[i as usize]);
            (b - a).cross(c - a).norm()
        };
        for pair in raw.tri.chunks(2) {
            assert!(normal(pair[0]).dot(normal(pair[1])) < -0.999);
        }
    }

    #[test]
    fn a_tube_is_closed() {
        let mut raw = Raw::default();
        tube(&mut raw, &[V3::ZERO, v3(0.0, 1.0, 0.0), v3(0.2, 2.0, 0.0)], &[0.1, 0.1, 0.05], 7);
        let mut edges = std::collections::BTreeMap::new();
        for t in &raw.tri {
            for i in 0..3 {
                *edges.entry((t[i], t[(i + 1) % 3])).or_insert(0) += 1;
            }
        }
        assert!(edges.iter().all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1)));
    }
}
