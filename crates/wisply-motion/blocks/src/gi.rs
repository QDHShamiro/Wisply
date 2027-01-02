//! Light that bounces. The land is made of cubes, so rays through its cells
//! find what reaches a face from the sky, from walls the sun lights and from
//! lamps. The still world gets it once per corner; figures read it from points
//! between which it is mixed, so it never flickers.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::math::*;
use crate::model::DIRS;
use crate::world::{Vertex, World};

/// The most a corner can hold; the byte stores the root, so shade stays fine.
const MOST: f32 = 6.0;
const NEAR: f32 = 22.0;

/// Sun, sky and ground as light without gamma.
#[derive(Debug, Clone, Copy)]
pub struct Air {
    pub sun: V3,
    pub beam: V3,
    pub top: V3,
    pub side: V3,
}

struct Lamp {
    at: V3,
    color: V3,
}

pub struct Bounce {
    size: [i32; 3],
    low: [i32; 3],
    /// 0 is open, otherwise the block and one.
    cells: Vec<u16>,
    albedo: Vec<V3>,
    lamps: Vec<Lamp>,
    air: Air,
    rays: [Vec<V3>; 6],
    points: Mutex<HashMap<[i32; 3], Option<[V3; 6]>>>,
}

fn normal(side: usize) -> V3 {
    DIRS[side].map(|v| v as f32)
}

/// Directions around a side, more of them close to straight out.
fn rays(side: usize, count: usize) -> Vec<V3> {
    let n = normal(side);
    let a = if n[1].abs() > 0.5 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let b = cross(n, a);
    (0..count)
        .map(|i| {
            let r = ((i as f32 + 0.5) / count as f32).sqrt();
            let w = i as f32 * 2.399_963 + 0.4;
            let out = (1.0 - r * r).max(0.0).sqrt();
            norm(add(mul(n, out), add(mul(a, r * w.cos()), mul(b, r * w.sin()))))
        })
        .collect()
}

/// Colour of the light a block gives.
fn flame(name: &str) -> V3 {
    match name {
        n if n.contains("soul") => [0.25, 0.75, 1.0],
        n if n.contains("redstone") => [1.0, 0.12, 0.06],
        n if n.contains("pearlescent") => [1.0, 0.72, 0.92],
        n if n.contains("verdant") => [0.72, 1.0, 0.68],
        n if n.contains("sea_lantern") || n.contains("end_rod") || n.contains("beacon") => [0.8, 0.95, 1.0],
        n if n.contains("crying") || n.contains("portal") || n.contains("amethyst") => [0.6, 0.25, 1.0],
        _ => [1.0, 0.64, 0.33],
    }
}

impl Bounce {
    pub fn new(world: &World, tex: &[Vec<u8>], air: Air) -> Bounce {
        let (size, low, cells) = world.solids();
        let linear = |v: f32| v.powf(2.2);
        let albedo = world
            .palette
            .iter()
            .map(|b| {
                let Some(q) = b.quads.iter().find(|q| q.side == 1).or(b.quads.first()) else { return [0.0; 3] };
                let Some(px) = tex.get((q.tex & 0xffff) as usize) else { return [0.3; 3] };
                let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
                for p in px.as_chunks::<4>().0.iter().step_by(7).filter(|p| p[3] > 128) {
                    sum = add(sum, [p[0], p[1], p[2]].map(|v| linear(v as f32 / 255.0)));
                    n += 1.0;
                }
                let c = mul(sum, 1.0 / n.max(1.0));
                let tint = if q.tint { world.grass.map(linear) } else { [1.0; 3] };
                [c[0] * tint[0], c[1] * tint[1], c[2] * tint[2]].map(|v| v * 0.85)
            })
            .collect();
        let mut near: HashMap<([i32; 3], u16), (V3, f32, f32)> = HashMap::new();
        world.lamps(|p, id, light| {
            let at = p.map(|v| v as f32 + 0.5);
            let e = near.entry((p.map(|v| v.div_euclid(2)), id)).or_insert(([0.0; 3], 0.0, 0.0));
            *e = (add(e.0, at), e.1 + 1.0, e.2 + (light as f32 / 15.0).powf(1.6));
        });
        let mut lamps: Vec<Lamp> = near
            .into_iter()
            .map(|((_, id), (sum, n, power))| {
                let b = &world.palette[id as usize];
                let strong = if b.solid { 1.15 } else { 2.9 };
                Lamp { at: mul(sum, 1.0 / n), color: mul(flame(&b.name), power * strong) }
            })
            .collect();
        lamps.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));
        let rays = [0, 1, 2, 3, 4, 5].map(|s| rays(s, 80));
        Bounce { size, low, cells, albedo, lamps, air, rays, points: Mutex::default() }
    }

    fn cell(&self, p: [i32; 3]) -> Option<u16> {
        let q = [p[0] - self.low[0], p[1] - self.low[1], p[2] - self.low[2]];
        let fits = (0..3).all(|i| (0..self.size[i]).contains(&q[i]));
        fits.then(|| self.cells[((q[1] * self.size[2] + q[2]) * self.size[0] + q[0]) as usize])
    }

    fn open(&self, p: V3) -> bool {
        self.cell(p.map(|v| v.floor() as i32)).is_none_or(|c| c == 0)
    }

    /// The first block a ray meets: its number, the side hit and how far.
    fn hit(&self, from: V3, d: V3, far: f32) -> Option<(u16, usize, f32)> {
        let mut c = from.map(|v| v.floor() as i32);
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        let each = d.map(|v| 1.0 / v.abs().max(1e-6));
        let mut next = [0, 1, 2].map(|i| {
            let edge = if d[i] > 0.0 { c[i] as f32 + 1.0 - from[i] } else { from[i] - c[i] as f32 };
            edge * each[i]
        });
        loop {
            let i = if next[0] < next[1] && next[0] < next[2] {
                0
            } else if next[1] < next[2] {
                1
            } else {
                2
            };
            let t = next[i];
            if t > far {
                return None;
            }
            next[i] += each[i];
            c[i] += step[i];
            let id = self.cell(c)?;
            if id > 0 {
                let side = match (i, step[i]) {
                    (0, 1) => 4,
                    (0, _) => 5,
                    (1, 1) => 0,
                    (1, _) => 1,
                    (_, 1) => 2,
                    _ => 3,
                };
                return Some((id - 1, side, t));
            }
        }
    }

    fn sky(&self, d: V3) -> V3 {
        let c = mix(self.air.side, self.air.top, smooth((d[1] + 0.05) / 0.6));
        if d[1] < 0.0 { mul(c, 0.45) } else { c }
    }

    fn sent(&self, from: V3, d: V3) -> V3 {
        let Some((id, side, t)) = self.hit(from, d, NEAR) else { return self.sky(d) };
        let n = normal(side);
        let at = add(add(from, mul(d, t)), mul(n, 0.02));
        let sun = dot(n, self.air.sun).max(0.0);
        let lit = if sun > 0.0 && self.hit(at, self.air.sun, 90.0).is_none() { sun } else { 0.0 };
        let again =
            mul(self.sky(n), if self.hit(at, norm(add(n, [0.0, 0.9, 0.0])), NEAR).is_none() { 0.55 } else { 0.07 });
        let lamps = self.lit(at, |l| dot(n, l).max(0.0), false);
        let (a, e) = (self.albedo[id as usize], add(add(mul(self.air.beam, lit), again), lamps));
        [a[0] * e[0], a[1] * e[1], a[2] * e[2]]
    }

    /// What lamps send to a point, weighed by where they stand.
    fn lit(&self, at: V3, weigh: impl Fn(V3) -> f32, exact: bool) -> V3 {
        let reach = if exact { 17.0f32 } else { 7.0 };
        let mut sum = [0.0; 3];
        for l in &self.lamps {
            let way = sub(l.at, at);
            let d2 = dot(way, way);
            if d2 > reach * reach {
                continue;
            }
            let d = d2.sqrt().max(0.01);
            let dir = mul(way, 1.0 / d);
            let w = weigh(dir);
            if w <= 0.0 || exact && self.hit(at, dir, d - 1.2).is_some() {
                continue;
            }
            let fade = (1.0 - d2 / (reach * reach)).powi(2);
            sum = add(sum, mul(l.color, w * fade / (d2 + 0.7)));
        }
        sum
    }

    /// Light on a corner of a face and how much of the sun it sees, the same
    /// from every face that has it.
    fn corner(&self, p: V3, side: usize) -> [u8; 4] {
        let n = normal(side);
        let (a, b) = match side {
            0 | 1 => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            2 | 3 => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            _ => ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        };
        let (mut sum, mut count, mut sun) = ([0.0; 3], 0.0f32, 0.0);
        for k in 0..4 {
            let (x, y) = (if k & 1 == 0 { -0.22 } else { 0.22 }, if k & 2 == 0 { -0.22 } else { 0.22 });
            let at = add(add(p, mul(n, 0.06)), add(mul(a, x), mul(b, y)));
            if !self.open(at) {
                continue;
            }
            let few: V3 = self.rays[side].iter().skip(k).step_by(4).fold([0.0; 3], |s, d| add(s, self.sent(at, *d)));
            sum = add(sum, add(mul(few, 1.0 / 20.0), self.lit(at, |l| dot(n, l).max(0.0), true)));
            sun += f32::from(self.hit(at, self.air.sun, 120.0).is_none());
            count += 1.0;
        }
        let [r, g, b, _] = pack(mul(sum, 1.0 / count.max(1.0)));
        [r, g, b, 1 + (sun / count.max(1.0) * 254.0) as u8]
    }

    /// Gives every corner of the still world its light.
    pub fn world(&self, all: &mut [Vertex]) {
        let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() * 3 / 4).max(1));
        let part = (all.len() / 6 / threads + 1) * 6;
        std::thread::scope(|s| {
            for some in all.chunks_mut(part) {
                s.spawn(move || {
                    let mut seen: HashMap<([i32; 3], usize), [u8; 4]> = HashMap::new();
                    for v in some.as_chunks_mut::<6>().0 {
                        let side = v[0].light[2] as usize;
                        if side > 6 {
                            continue;
                        }
                        let mid = mul(add(v[0].at, v[2].at), 0.5);
                        for (i, j) in [(0, 3), (1, 1), (2, 4), (5, 5)] {
                            let p = if side == 6 { mid } else { v[i].at };
                            let key = (p.map(|v| (v * 32.0).round() as i32), side);
                            let c =
                                *seen.entry(key).or_insert_with(|| self.corner(p, if side == 6 { 1 } else { side }));
                            (v[i].gi, v[j].gi) = (c, c);
                        }
                        let bright = |i: usize| v[i].gi[..3].iter().map(|v| *v as i32).sum::<i32>();
                        if (bright(0) - bright(2)).abs() > (bright(1) - bright(5)).abs() + 6 {
                            let q = [v[1], v[2], v[5], v[0]];
                            (v[0], v[1], v[2], v[3], v[4], v[5]) = (q[0], q[1], q[2], q[0], q[2], q[3]);
                        }
                    }
                });
            }
        });
    }

    /// Light from all six sides in the middle of a cell, none inside a block.
    fn point(&self, c: [i32; 3]) -> Option<[V3; 6]> {
        if let Some(v) = self.points.lock().ok()?.get(&c) {
            return *v;
        }
        let at = c.map(|v| v as f32 + 0.5);
        let v = self.open(at).then(|| {
            [0, 1, 2, 3, 4, 5].map(|s| {
                let n = normal(s);
                let few = self.rays[s].iter().step_by(2).fold([0.0; 3], |sum, d| add(sum, self.sent(at, *d)));
                add(mul(few, 1.0 / 40.0), self.lit(at, |l| dot(n, l).max(0.0), true))
            })
        });
        self.points.lock().ok()?.insert(c, v);
        v
    }

    fn mixed(&self, p: V3) -> Option<[V3; 6]> {
        let q = p.map(|v| v - 0.5);
        let c = q.map(|v| v.floor() as i32);
        let f = [0, 1, 2].map(|i| q[i] - c[i] as f32);
        let (mut sum, mut all) = ([[0.0; 3]; 6], 0.0);
        for k in 0..8 {
            let o = [k & 1, k >> 1 & 1, k >> 2];
            let w: f32 = (0..3).map(|i| if o[i] == 1 { f[i] } else { 1.0 - f[i] }).product();
            if w < 0.001 {
                continue;
            }
            if let Some(v) = self.point([c[0] + o[0], c[1] + o[1], c[2] + o[2]]) {
                all += w;
                for s in 0..6 {
                    sum[s] = add(sum[s], mul(v[s], w));
                }
            }
        }
        (all > 0.0).then(|| sum.map(|v| mul(v, 1.0 / all)))
    }

    /// Gives what moves its light.
    pub fn moving(&self, all: &mut [Vertex]) {
        let mut near: HashMap<[i32; 3], Option<[V3; 6]>> = HashMap::new();
        for v in all.as_chunks_mut::<6>().0 {
            let side = v[0].light[2] as usize;
            if side > 7 {
                continue;
            }
            let n = match side {
                7 => norm(cross(sub(v[2].at, v[0].at), sub(v[5].at, v[1].at))),
                6 => [0.0, 1.0, 0.0],
                _ => normal(side),
            };
            let mid = add(mul(add(v[0].at, v[2].at), 0.5), mul(n, 0.1));
            let key = mid.map(|v| (v * 8.0).round() as i32);
            let Some(cube) = near.entry(key).or_insert_with(|| self.mixed(key.map(|v| v as f32 / 8.0))) else {
                continue;
            };
            let mut c = [0.0; 3];
            for (i, [low, high]) in [[4, 5], [0, 1], [2, 3]].into_iter().enumerate() {
                c = add(c, mul(cube[if n[i] > 0.0 { high } else { low }], n[i] * n[i]));
            }
            let c = pack(c);
            v.iter_mut().for_each(|v| v.gi = c);
        }
    }
}

fn pack(c: V3) -> [u8; 4] {
    let [r, g, b] = c.map(|v| ((v / MOST).clamp(0.0, 1.0).sqrt() * 255.0).round() as u8);
    [r, g, b, 255]
}
