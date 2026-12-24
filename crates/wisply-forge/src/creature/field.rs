//! The creature body as one signed distance field: elliptic round cones along the skeleton,
//! smooth-blended, meshed watertight by surface nets.

use crate::math::{Aabb, V3, v3};
use crate::mesh::Raw;
use rayon::prelude::*;

/// One piece of the body volume: a cone from `a` (radius `ra`) to `b` (radius `rb`) with an
/// elliptic cross-section (`aspect` = height / width) and its own blend radius `k`.
#[derive(Clone, Debug)]
pub struct Seg {
    pub a: V3,
    pub b: V3,
    pub ra: f32,
    pub rb: f32,
    pub aspect: f32,
    pub k: f32,
    /// skin bone this volume moves with
    pub bone: usize,
    /// what the painter makes of it
    pub tag: Tag,
    // derived
    axis: V3,
    len: f32,
    up: V3,
    side: V3,
    bounds: Aabb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Torso,
    Neck,
    Tail,
    Head,
    Snout,
    Jaw,
    Leg,
    Foot,
    Hoof,
    Ear,
}

impl Seg {
    pub fn new(a: V3, b: V3, ra: f32, rb: f32, aspect: f32, k: f32, bone: usize, tag: Tag) -> Seg {
        let d = b - a;
        let len = d.len().max(1e-6);
        let axis = if d.len() > 1e-6 { d / len } else { v3(0.0, 0.0, 1.0) };
        // "up" of the cross-section: world up made perpendicular to the axis
        let mut up = v3(0.0, 1.0, 0.0) - axis * axis.y;
        if up.len() < 0.2 {
            up = v3(0.0, 0.0, 1.0) - axis * axis.z;
        }
        let up = up.norm();
        let side = axis.cross(up).norm();
        let reach = ra.max(rb) * aspect.sqrt().max(1.0 / aspect.sqrt()) + k;
        let bounds = Aabb { min: a.min(b) - V3::splat(reach), max: a.max(b) + V3::splat(reach) };
        Seg { a, b, ra, rb, aspect, k, bone, tag, axis, len, up, side, bounds }
    }

    /// Point on the axis nearest to `p`, its parameter and the radius there.
    pub fn nearest(&self, p: V3) -> (V3, f32, f32) {
        let t = ((p - self.a).dot(self.axis) / self.len).clamp(0.0, 1.0);
        (self.a + self.axis * (t * self.len), t, self.ra + (self.rb - self.ra) * t)
    }

    pub fn dist(&self, p: V3) -> f32 {
        let (c, _, r) = self.nearest(p);
        let q = p - c;
        let (su, ss) = (self.aspect.sqrt(), 1.0 / self.aspect.sqrt());
        let (qu, qs, qa) = (q.dot(self.up) / su, q.dot(self.side) / ss, q.dot(self.axis));
        ((qu * qu + qs * qs + qa * qa).sqrt() - r) * su.min(ss)
    }

    /// Height of `p` over the axis as a share of the vertical radius (-1 bottom .. 1 top).
    pub fn height(&self, p: V3) -> f32 {
        let (c, _, r) = self.nearest(p);
        (p - c).dot(self.up) / (r * self.aspect.sqrt()).max(1e-6)
    }
    pub fn side(&self) -> V3 {
        self.side
    }
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

pub struct Body {
    pub segs: Vec<Seg>,
    pub bounds: Aabb,
}

impl Body {
    pub fn new(segs: Vec<Seg>) -> Body {
        let bounds = segs.iter().fold(Aabb::EMPTY, |b, s| b.union(&s.bounds));
        Body { segs, bounds }
    }

    pub fn dist(&self, p: V3) -> f32 {
        let mut d = f32::MAX;
        for s in &self.segs {
            if d != f32::MAX && s.bounds.dist(p) > d + s.k {
                continue;
            }
            let e = s.dist(p);
            d = if d == f32::MAX { e } else { smin(d, e, s.k) };
        }
        d
    }

    pub fn grad(&self, p: V3, h: f32) -> V3 {
        let f = |q: V3| self.dist(q);
        let (x, y, z) = (v3(h, 0.0, 0.0), v3(0.0, h, 0.0), v3(0.0, 0.0, h));
        v3(f(p + x) - f(p - x), f(p + y) - f(p - y), f(p + z) - f(p - z)) / (2.0 * h)
    }

    /// The segment that owns `p` (nearest surface).
    pub fn owner(&self, p: V3) -> usize {
        let mut best = (f32::MAX, 0);
        for (i, s) in self.segs.iter().enumerate() {
            if s.bounds.dist(p) > best.0 {
                continue;
            }
            let d = s.dist(p);
            if d < best.0 {
                best = (d, i);
            }
        }
        best.1
    }

    /// Walk from `from` along `dir` until the surface (inside to outside); `None` when it never leaves.
    pub fn surface(&self, from: V3, dir: V3, max: f32) -> Option<V3> {
        let dir = dir.norm();
        let mut t = 0.0;
        let mut inside = self.dist(from) < 0.0;
        let step = (max / 200.0).max(1e-4);
        while t < max {
            let p = from + dir * t;
            let d = self.dist(p);
            if inside && d >= 0.0 {
                return Some(p);
            }
            if !inside && d < 0.0 {
                inside = true;
            }
            t += if inside { step } else { d.abs().max(step) };
        }
        None
    }

    /// Surface nets on a grid with cells of `h`: a closed, outward-facing shell.
    pub fn mesh(&self, h: f32) -> Raw {
        let b = self.bounds.grow(2.0 * h);
        let n = [0, 1, 2].map(|k| ((b.max[k] - b.min[k]) / h).ceil() as usize + 1);
        let at = |i: usize, j: usize, k: usize| b.min + v3(i as f32 * h, j as f32 * h, k as f32 * h);
        let id = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
        // samples, one z-slice per task
        let val: Vec<f32> = (0..n[2])
            .into_par_iter()
            .flat_map_iter(|k| {
                let mut s = Vec::with_capacity(n[0] * n[1]);
                for j in 0..n[1] {
                    for i in 0..n[0] {
                        s.push(self.dist(at(i, j, k)));
                    }
                }
                s.into_iter()
            })
            .collect();
        // one vertex per cell with a sign change: mean of the edge crossings
        let cells = (n[0] - 1) * (n[1] - 1) * (n[2] - 1);
        let cid = |i: usize, j: usize, k: usize| (k * (n[1] - 1) + j) * (n[0] - 1) + i;
        const E: [[usize; 2]; 12] =
            [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
        let verts: Vec<Option<V3>> = (0..cells)
            .into_par_iter()
            .map(|c| {
                let i = c % (n[0] - 1);
                let j = (c / (n[0] - 1)) % (n[1] - 1);
                let k = c / ((n[0] - 1) * (n[1] - 1));
                let corner = |q: usize| (i + (q & 1), j + ((q >> 1) & 1), k + ((q >> 2) & 1));
                let f: [f32; 8] = std::array::from_fn(|q| {
                    let (x, y, z) = corner(q);
                    val[id(x, y, z)]
                });
                let neg = f.iter().filter(|v| **v < 0.0).count();
                if neg == 0 || neg == 8 {
                    return None;
                }
                let (mut sum, mut cnt) = (V3::ZERO, 0.0);
                for [a, bq] in E {
                    if (f[a] < 0.0) != (f[bq] < 0.0) {
                        let t = f[a] / (f[a] - f[bq]);
                        let (xa, ya, za) = corner(a);
                        let (xb, yb, zb) = corner(bq);
                        sum += at(xa, ya, za).lerp(at(xb, yb, zb), t);
                        cnt += 1.0;
                    }
                }
                let mut p = sum / cnt;
                // pull onto the surface, never further than most of a cell
                let start = p;
                for _ in 0..3 {
                    let g = self.grad(p, h * 0.25);
                    let gg = g.dot(g);
                    if gg < 1e-8 {
                        break;
                    }
                    p = p - g * (self.dist(p) / gg);
                }
                let d = p - start;
                if d.len() > 0.75 * h {
                    p = start + d.norm() * (0.75 * h);
                }
                Some(p)
            })
            .collect();
        let mut raw = Raw::default();
        let mut vid = vec![u32::MAX; cells];
        for (c, v) in verts.iter().enumerate() {
            if let Some(p) = v {
                vid[c] = raw.pos.len() as u32;
                raw.pos.push(*p);
            }
        }
        // one quad per grid edge with a sign change, around it the four cells
        let mut quad = |q: [usize; 4], flip: bool| {
            let v = q.map(|c| vid[c]);
            if v.contains(&u32::MAX) {
                return;
            }
            let v = if flip { [v[3], v[2], v[1], v[0]] } else { v };
            let p = v.map(|x| raw.pos[x as usize]);
            if (p[0] - p[2]).len() <= (p[1] - p[3]).len() {
                raw.tri.push([v[0], v[1], v[2]]);
                raw.tri.push([v[0], v[2], v[3]]);
            } else {
                raw.tri.push([v[0], v[1], v[3]]);
                raw.tri.push([v[1], v[2], v[3]]);
            }
        };
        for k in 1..n[2] - 1 {
            for j in 1..n[1] - 1 {
                for i in 1..n[0] - 1 {
                    let f0 = val[id(i, j, k)];
                    let inside = f0 < 0.0;
                    // x edge
                    if i + 1 < n[0] && (val[id(i + 1, j, k)] < 0.0) != inside {
                        quad([cid(i, j - 1, k - 1), cid(i, j, k - 1), cid(i, j, k), cid(i, j - 1, k)], !inside);
                    }
                    if j + 1 < n[1] && (val[id(i, j + 1, k)] < 0.0) != inside {
                        quad([cid(i - 1, j, k - 1), cid(i - 1, j, k), cid(i, j, k), cid(i, j, k - 1)], !inside);
                    }
                    if k + 1 < n[2] && (val[id(i, j, k + 1)] < 0.0) != inside {
                        quad([cid(i - 1, j - 1, k), cid(i, j - 1, k), cid(i, j, k), cid(i - 1, j, k)], !inside);
                    }
                }
            }
        }
        if raw.volume() < 0.0 {
            for t in raw.tri.iter_mut() {
                t.swap(1, 2);
            }
        }
        raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_blended_cones_mesh_closed() {
        let s = vec![
            Seg::new(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), 0.3, 0.2, 1.3, 0.1, 0, Tag::Torso),
            Seg::new(v3(0.0, 0.0, 1.0), v3(0.0, 0.6, 1.4), 0.2, 0.1, 1.0, 0.08, 0, Tag::Neck),
        ];
        let b = Body::new(s);
        let r = b.mesh(0.03);
        assert!(r.tri_count() > 500);
        assert!(r.is_closed(), "shell not closed");
        assert!(r.volume() > 0.1, "volume {}", r.volume());
        // the vertical radius is the wider one
        let bb = r.bounds();
        assert!(bb.max.y > 0.33 && bb.max.x < 0.3, "{bb:?}");
    }
}
