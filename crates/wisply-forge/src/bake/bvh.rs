//! Bounding volume hierarchy over triangles for any-hit occlusion rays.

use crate::math::V3;

pub(super) struct Bvh {
    tris: Vec<[V3; 3]>,
    nodes: Vec<(V3, V3, u32, u32)>,
}

impl Bvh {
    pub(super) fn new(mut tris: Vec<[V3; 3]>) -> Bvh {
        let mut nodes = Vec::new();
        if !tris.is_empty() {
            let n = tris.len();
            Self::split(&mut tris, 0, n, &mut nodes);
        }
        Bvh { tris, nodes }
    }
    fn split(t: &mut [[V3; 3]], a: usize, b: usize, nodes: &mut Vec<(V3, V3, u32, u32)>) -> usize {
        let (mut lo, mut hi) = (V3::splat(f32::MAX), V3::splat(f32::MIN));
        for x in &t[a..b] {
            for p in x {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
        }
        let me = nodes.len();
        nodes.push((lo, hi, a as u32, (b - a) as u32));
        if b - a <= 4 {
            return me;
        }
        let d = hi - lo;
        let ax = if d.x >= d.y && d.x >= d.z {
            0
        } else if d.y >= d.z {
            1
        } else {
            2
        };
        let mid = (a + b) / 2;
        t[a..b].select_nth_unstable_by(mid - a, |p, q| {
            (p[0][ax] + p[1][ax] + p[2][ax]).total_cmp(&(q[0][ax] + q[1][ax] + q[2][ax]))
        });
        let l = Self::split(t, a, mid, nodes);
        let r = Self::split(t, mid, b, nodes);
        debug_assert_eq!(l, me + 1);
        nodes[me].2 = r as u32;
        nodes[me].3 = 0;
        me
    }
    /// Any hit with t in (tmin, tmax), both triangle sides. A nearly parallel surface closer
    /// than `near` is a doubled layer (it would z-fight anyway), not an occluder.
    pub(super) fn occluded(&self, o: V3, d: V3, tmin: f32, tmax: f32, ng: V3, near: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = V3 { x: 1.0 / d.x, y: 1.0 / d.y, z: 1.0 / d.z };
        let mut stack = vec![0usize];
        while let Some(i) = stack.pop() {
            let (lo, hi, a, n) = self.nodes[i];
            let (mut t0, mut t1) = (tmin, tmax);
            for k in 0..3 {
                let (u, v) = ((lo[k] - o[k]) * inv[k], (hi[k] - o[k]) * inv[k]);
                t0 = t0.max(u.min(v));
                t1 = t1.min(u.max(v));
            }
            if t0 > t1 {
                continue;
            }
            if n > 0 {
                for tr in &self.tris[a as usize..(a + n) as usize] {
                    let (e1, e2) = (tr[1] - tr[0], tr[2] - tr[0]);
                    let p = d.cross(e2);
                    let det = e1.dot(p);
                    if det.abs() < 1e-12 {
                        continue;
                    }
                    let s = o - tr[0];
                    let u = s.dot(p) / det;
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let q = s.cross(e1);
                    let v = d.dot(q) / det;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = e2.dot(q) / det;
                    if t > tmin && t < tmax {
                        let f = e1.cross(e2);
                        if t < near && f.dot(ng).abs() > 0.9 * f.len() {
                            continue;
                        }
                        return true;
                    }
                }
            } else {
                stack.push(a as usize);
                stack.push(i + 1);
            }
        }
        false
    }
}
