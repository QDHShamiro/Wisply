//! Bounding volume hierarchy over triangles for any-hit occlusion rays.

use crate::math::V3;

/// a corner and the two edges from it
#[derive(Clone, Copy)]
pub(super) struct Tri {
    a: V3,
    e1: V3,
    e2: V3,
}

impl Tri {
    /// Hit with t in (tmin, tmax), both triangle sides. A nearly parallel surface closer than
    /// `near` is a doubled layer (it would z-fight anyway), not an occluder.
    #[inline]
    pub(super) fn hit(&self, o: V3, d: V3, tmin: f32, tmax: f32, ng: V3, near: f32) -> bool {
        let Some(t) = self.at(o, d) else { return false };
        if !(t > tmin && t < tmax) {
            return false;
        }
        let f = self.e1.cross(self.e2);
        !(t < near && f.dot(ng).abs() > 0.9 * f.len())
    }

    /// Where the ray meets the triangle, however far ahead or behind.
    #[inline]
    fn at(&self, o: V3, d: V3) -> Option<f32> {
        let (e1, e2) = (self.e1, self.e2);
        let p = d.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-12 {
            return None;
        }
        let s = o - self.a;
        let u = s.dot(p) / det;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = s.cross(e1);
        let v = d.dot(q) / det;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        Some(e2.dot(q) / det)
    }
}

pub(crate) struct Bvh {
    tris: Vec<Tri>,
    /// box, first triangle (or right child) and triangle count (0 = inner node)
    nodes: Vec<(V3, V3, u32, u32)>,
}

impl Bvh {
    pub(crate) fn new(mut tris: Vec<[V3; 3]>) -> Bvh {
        let mut nodes = Vec::new();
        if !tris.is_empty() {
            let n = tris.len();
            Self::split(&mut tris, 0, n, 0, &mut nodes);
        }
        let tris = tris.iter().map(|t| Tri { a: t[0], e1: t[1] - t[0], e2: t[2] - t[0] }).collect();
        Bvh { tris, nodes }
    }
    fn split(t: &mut [[V3; 3]], a: usize, b: usize, depth: usize, nodes: &mut Vec<(V3, V3, u32, u32)>) -> usize {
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
        // halves from a certain depth on: the stack of a ray holds 64
        let mid = a + if depth < 32 { Self::cut(&mut t[a..b]) } else { (b - a) / 2 };
        let l = Self::split(t, a, mid, depth + 1, nodes);
        let r = Self::split(t, mid, b, depth + 1, nodes);
        debug_assert_eq!(l, me + 1);
        nodes[me].2 = r as u32;
        nodes[me].3 = 0;
        me
    }
    /// Parts the triangles in two where rays have the least to test (surface area, 12 steps per
    /// axis) and gives the size of the first part. A big wall beside small furniture would
    /// otherwise blow up every box it shares.
    fn cut(t: &mut [[V3; 3]]) -> usize {
        const STEPS: usize = 12;
        let mid = |p: &[V3; 3], ax: usize| p[0][ax] + p[1][ax] + p[2][ax];
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in t.iter() {
            for k in 0..3 {
                lo[k] = lo[k].min(mid(p, k));
                hi[k] = hi[k].max(mid(p, k));
            }
        }
        let step =
            |p: &[V3; 3], k: usize| (((mid(p, k) - lo[k]) / (hi[k] - lo[k]) * STEPS as f32) as usize).min(STEPS - 1);
        let none = (V3::splat(f32::MAX), V3::splat(f32::MIN), 0usize);
        let join = |a: (V3, V3, usize), b: (V3, V3, usize)| (a.0.min(b.0), a.1.max(b.1), a.2 + b.2);
        let cost = |b: (V3, V3, usize)| {
            let d = b.1 - b.0;
            if b.2 == 0 { 0.0 } else { (d.x * d.y + d.y * d.z + d.z * d.x) * b.2 as f32 }
        };
        let mut best = (f32::MAX, 0, 0);
        for k in 0..3 {
            if hi[k] <= lo[k] {
                continue;
            }
            let mut bins = [none; STEPS];
            for p in t.iter() {
                let b = &mut bins[step(p, k)];
                *b = join(*b, (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]), 1));
            }
            let mut right = [none; STEPS];
            let mut all = none;
            for i in (1..STEPS).rev() {
                all = join(all, bins[i]);
                right[i] = all;
            }
            all = none;
            for i in 1..STEPS {
                all = join(all, bins[i - 1]);
                let c = cost(all) + cost(right[i]);
                if all.2 > 0 && right[i].2 > 0 && c < best.0 {
                    best = (c, k, i);
                }
            }
        }
        if best.2 == 0 {
            return t.len() / 2; // all in one place
        }
        let mut n = 0;
        for i in 0..t.len() {
            if step(&t[i], best.1) < best.2 {
                t.swap(i, n);
                n += 1;
            }
        }
        n
    }

    /// The triangles a ray from `o` to the side of `ng` can reach within `dist`; false when there
    /// are more than `max` of them.
    pub(super) fn near(&self, o: V3, ng: V3, dist: f32, max: usize, out: &mut Vec<Tri>) -> bool {
        out.clear();
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let i = stack[top] as usize;
            let (lo, hi, a, n) = self.nodes[i];
            let gap = (lo - o).max(o - hi).max(V3::splat(0.0));
            if gap.dot(gap) > dist * dist {
                continue;
            }
            let high = V3 {
                x: if ng.x > 0.0 { hi.x } else { lo.x },
                y: if ng.y > 0.0 { hi.y } else { lo.y },
                z: if ng.z > 0.0 { hi.z } else { lo.z },
            };
            if (high - o).dot(ng) <= 0.0 {
                continue;
            }
            if n == 0 {
                stack[top] = a;
                stack[top + 1] = i as u32 + 1;
                top += 2;
                continue;
            }
            for t in &self.tris[a as usize..(a + n) as usize] {
                let h = (t.a - o).dot(ng);
                if h.max(h + t.e1.dot(ng)).max(h + t.e2.dot(ng)) > 0.0 {
                    if out.len() == max {
                        return false;
                    }
                    out.push(*t);
                }
            }
        }
        true
    }
    /// How far the ray gets before it meets something past `tmin`, at most `tmax`.
    pub(crate) fn free(&self, o: V3, d: V3, tmin: f32, mut tmax: f32) -> f32 {
        self.walk(o, d, tmin, tmax, |t| {
            for t in t {
                if let Some(t) = t.at(o, d).filter(|&t| t > tmin && t < tmax) {
                    tmax = t;
                }
            }
            Some(tmax)
        });
        tmax
    }
    /// Any hit with t in (tmin, tmax), see [`Tri::hit`].
    pub(crate) fn occluded(&self, o: V3, d: V3, tmin: f32, tmax: f32, ng: V3, near: f32) -> bool {
        self.walk(
            o,
            d,
            tmin,
            tmax,
            |t| {
                if t.iter().any(|t| t.hit(o, d, tmin, tmax, ng, near)) { None } else { Some(tmax) }
            },
        )
    }
    /// Shows `leaf` the triangles in every box on the way, nearer boxes first. It answers how far
    /// the ray still goes, or `None` to stop, which makes this true.
    #[inline(always)]
    fn walk(&self, o: V3, d: V3, tmin: f32, mut tmax: f32, mut leaf: impl FnMut(&[Tri]) -> Option<f32>) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = V3 { x: 1.0 / d.x, y: 1.0 / d.y, z: 1.0 / d.z };
        let enter = |i: u32, tmax: f32| {
            let (lo, hi, ..) = self.nodes[i as usize];
            let (mut t0, mut t1) = (tmin, tmax);
            for k in 0..3 {
                let (u, v) = ((lo[k] - o[k]) * inv[k], (hi[k] - o[k]) * inv[k]);
                t0 = t0.max(u.min(v));
                t1 = t1.min(u.max(v));
            }
            (t0 <= t1).then_some(t0)
        };
        let mut stack = [(0u32, 0.0f32); 64];
        let mut top = 0;
        if let Some(t) = enter(0, tmax) {
            stack[0] = (0, t);
            top = 1;
        }
        while top > 0 {
            top -= 1;
            let (i, t0) = stack[top];
            if t0 > tmax {
                continue;
            }
            let (_, _, a, n) = self.nodes[i as usize];
            if n > 0 {
                match leaf(&self.tris[a as usize..(a + n) as usize]) {
                    Some(t) => tmax = t,
                    None => return true,
                }
                continue;
            }
            let (l, r) = (enter(i + 1, tmax).map(|t| (i + 1, t)), enter(a, tmax).map(|t| (a, t)));
            let (first, then) = match (l, r) {
                (Some(l), Some(r)) if r.1 < l.1 => (Some(r), Some(l)),
                _ => (l, r),
            };
            for n in [then, first].into_iter().flatten() {
                stack[top] = n;
                top += 1;
            }
        }
        false
    }
}
