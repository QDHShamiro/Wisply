//! Sweeps: a 2D profile moved along a 3D path (cables, pipes, rails, neon letters, mouldings).
//! The path is smoothed with Catmull-Rom; the profile turns with rotation-minimising frames
//! (double reflection, Wang et al. 2008), so it never twists by itself.

use crate::exact::{point_in_poly, triangulate};
use crate::math::{V3, v3};
use crate::mesh::Raw;
use crate::scene::{Op, Shape2, signed_area};

/// Catmull-Rom points through `p` with `k` extra points per span.
pub fn smooth_path(p: &[V3], closed: bool, k: usize) -> Vec<V3> {
    let n = p.len();
    if n < 3 || k == 0 {
        return p.to_vec();
    }
    let at = |i: isize| -> V3 {
        if closed {
            p[i.rem_euclid(n as isize) as usize]
        } else if i < 0 {
            p[0] * 2.0 - p[1]
        } else if i as usize >= n {
            p[n - 1] * 2.0 - p[n - 2]
        } else {
            p[i as usize]
        }
    };
    let spans = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(spans * (k + 1) + 1);
    for s in 0..spans as isize {
        let (p0, p1, p2, p3) = (at(s - 1), at(s), at(s + 1), at(s + 2));
        for j in 0..=k {
            let t = j as f32 / (k + 1) as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                (p1 * 2.0
                    + (p2 - p0) * t
                    + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2
                    + (p1 * 3.0 - p0 - p2 * 3.0 + p3) * t3)
                    * 0.5,
            );
        }
    }
    if !closed {
        out.push(p[n - 1]);
    }
    out
}

/// Tangents and rotation-minimising normals along the path.
pub fn frames(p: &[V3], closed: bool) -> Vec<(V3, V3)> {
    let n = p.len();
    let tan: Vec<V3> = (0..n)
        .map(|i| {
            let (a, b) = if closed {
                (p[(i + n - 1) % n], p[(i + 1) % n])
            } else {
                (p[i.saturating_sub(1)], p[(i + 1).min(n - 1)])
            };
            let d = b - a;
            if d.len() > 1e-9 { d.norm() } else { v3(0.0, 0.0, 1.0) }
        })
        .collect();
    let t0 = tan[0];
    let pick = if t0.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
    let mut r = vec![(pick - t0 * pick.dot(t0)).norm()];
    let steps = if closed { n } else { n - 1 };
    for i in 0..steps {
        let j = (i + 1) % n;
        let v1 = p[j] - p[i];
        let c1 = v1.dot(v1);
        let ri = r[i];
        if c1 < 1e-18 {
            r.push(ri);
            continue;
        }
        let rl = ri - v1 * (2.0 / c1 * v1.dot(ri));
        let tl = tan[i] - v1 * (2.0 / c1 * v1.dot(tan[i]));
        let v2 = tan[j] - tl;
        let c2 = v2.dot(v2);
        let rn = if c2 < 1e-18 { rl } else { rl - v2 * (2.0 / c2 * v2.dot(rl)) };
        r.push((rn - tan[j] * rn.dot(tan[j])).norm());
    }
    if closed {
        // spread the left-over twist evenly so the seam closes
        let end = r[n];
        let b0 = tan[0].cross(r[0]);
        let ang = end.dot(b0).atan2(end.dot(r[0]));
        r.truncate(n);
        for (i, ri) in r.iter_mut().enumerate() {
            let a = -ang * i as f32 / n as f32;
            let b = tan[i].cross(*ri);
            *ri = (*ri * a.cos() + b * a.sin()).norm();
        }
    }
    tan.into_iter().zip(r).collect()
}

/// Outer loops (CCW) with their holes (CW) of a 2D profile.
pub fn profile_loops(shape: &Shape2, seg: usize) -> Vec<(Vec<[f32; 2]>, Vec<Vec<[f32; 2]>>)> {
    if crate::region::simple(shape, seg, false) {
        let holes: Vec<Vec<[f32; 2]>> =
            shape.items.iter().filter(|i| i.op == Op::Sub).map(|i| i.polygon(seg)).collect();
        shape
            .items
            .iter()
            .filter(|i| i.op == Op::Add)
            .map(|it| {
                let o = it.polygon(seg);
                let mine = holes.iter().filter(|h| point_in_poly(h[0], &o)).cloned().collect();
                (o, mine)
            })
            .collect()
    } else {
        let loops = crate::region::contour(shape, seg, 256, false);
        loops
            .iter()
            .filter(|l| signed_area(l) > 0.0)
            .map(|o| {
                let holes = loops.iter().filter(|l| signed_area(l) < 0.0 && point_in_poly(l[0], o)).cloned().collect();
                (o.clone(), holes)
            })
            .collect()
    }
}

/// Sweep `shape` along `path` (already smoothed). Profile x goes along the frame normal, y
/// along the binormal. Open paths get flat caps; the result is closed and outward-facing.
pub fn sweep(shape: &Shape2, path: &[V3], closed: bool, seg: usize) -> Raw {
    let mut out = Raw::default();
    let mut path = path.to_vec();
    path.dedup_by(|a, b| (*a - *b).len() < 1e-7);
    if closed && path.len() > 2 && (path[0] - path[path.len() - 1]).len() < 1e-7 {
        path.pop();
    }
    if path.len() < 2 {
        return out;
    }
    let fr = frames(&path, closed);
    let rings = path.len();
    for (outer, holes) in profile_loops(shape, seg) {
        let mut outer = outer;
        if signed_area(&outer) < 0.0 {
            outer.reverse();
        }
        let mut loops = vec![outer];
        for h in holes {
            let mut h = h;
            if signed_area(&h) > 0.0 {
                h.reverse();
            }
            loops.push(h);
        }
        let pts: Vec<[f32; 2]> = loops.iter().flatten().copied().collect();
        let np = pts.len() as u32;
        let base0 = out.pos.len() as u32;
        for (c, (t, nrm)) in path.iter().zip(&fr) {
            let b = t.cross(*nrm);
            for q in &pts {
                out.pos.push(*c + *nrm * q[0] + b * q[1]);
            }
        }
        let ring = |r: usize| base0 + (r % rings) as u32 * np;
        let spans = if closed { rings } else { rings - 1 };
        for r in 0..spans {
            let (lo, hi) = (ring(r), ring(r + 1));
            let mut start = 0u32;
            for l in &loops {
                let n = l.len() as u32;
                for i in 0..n {
                    let (a, b) = (start + i, start + (i + 1) % n);
                    out.tri.push([lo + a, lo + b, hi + b]);
                    out.tri.push([lo + a, hi + b, hi + a]);
                }
                start += n;
            }
        }
        if !closed {
            let caps = triangulate(&loops);
            let (first, last) = (ring(0), ring(rings - 1));
            for t in &caps {
                out.tri.push([first + t[0], first + t[2], first + t[1]]);
                out.tri.push([last + t[0], last + t[1], last + t[2]]);
            }
        }
    }
    out.weld();
    if out.volume() < 0.0 {
        for t in out.tri.iter_mut() {
            t.swap(1, 2);
        }
    }
    out
}

/// A hanging cable from `a` to `b`: a parabola that sags `sag` metres in the middle.
pub fn cable_path(a: V3, b: V3, sag: f32, n: usize) -> Vec<V3> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            a + (b - a) * t - v3(0.0, 4.0 * sag * t * (1.0 - t), 0.0)
        })
        .collect()
}

/// Distance from `p` to the polyline (for the SDF mesher: a sweep acts like a round tube there).
pub fn polyline_dist(p: V3, path: &[V3]) -> f32 {
    let mut best = f32::MAX;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let t = ((p - a).dot(ab) / ab.dot(ab).max(1e-18)).clamp(0.0, 1.0);
        best = best.min((p - (a + ab * t)).len());
    }
    if path.len() == 1 { (p - path[0]).len() } else { best }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Item2, Shape2Item};

    fn circle(r: f32) -> Shape2 {
        Shape2 { items: vec![Shape2Item { op: Op::Add, item: Item2::Circle { r }, at: [0.0, 0.0], rot: 0.0 }] }
    }

    #[test]
    fn open_and_closed_sweeps_are_watertight_and_do_not_twist() {
        let path = smooth_path(&[v3(0.0, 0.0, 0.0), v3(0.5, 0.3, 0.0), v3(1.0, 0.0, 0.4), v3(1.2, 0.8, 0.2)], false, 6);
        let s = sweep(&circle(0.03), &path, false, 16);
        assert!(s.is_closed() && s.volume() > 0.0);
        // volume close to pi r^2 * length
        let len: f32 = path.windows(2).map(|w| (w[1] - w[0]).len()).sum();
        let want = std::f32::consts::PI * 0.03 * 0.03 * len;
        assert!((s.volume() / want - 1.0).abs() < 0.15, "{} vs {want}", s.volume());
        let ring: Vec<V3> = (0..24).map(|i| v3((i as f32 * 0.2618).cos(), 0.3, (i as f32 * 0.2618).sin())).collect();
        let rect = Shape2 {
            items: vec![Shape2Item { op: Op::Add, item: Item2::Rect { w: 0.05, h: 0.02 }, at: [0.0, 0.0], rot: 0.0 }],
        };
        let t = sweep(&rect, &ring, true, 16);
        assert!(t.is_closed() && t.volume() > 0.0);
        // a flat ribbon around a circle keeps its width in the plane: no twist at the seam
        let fr = frames(&ring, true);
        for (tg, n) in &fr {
            assert!(tg.dot(*n).abs() < 1e-3);
        }
        let turn = fr[0].1.dot(fr[23].1);
        assert!(turn > 0.9, "seam twist {turn}");
    }

    #[test]
    fn cable_sags_and_profile_holes_stay_holes() {
        let p = cable_path(v3(0.0, 2.0, 0.0), v3(3.0, 2.0, 0.0), 0.3, 24);
        let mid = p[12];
        assert!((mid.y - 1.7).abs() < 1e-4);
        let pipe = Shape2 {
            items: vec![
                Shape2Item { op: Op::Add, item: Item2::Circle { r: 0.05 }, at: [0.0, 0.0], rot: 0.0 },
                Shape2Item { op: Op::Sub, item: Item2::Circle { r: 0.04 }, at: [0.0, 0.0], rot: 0.0 },
            ],
        };
        let s = sweep(&pipe, &p, false, 24);
        assert!(s.is_closed());
        let solid = sweep(&circle(0.05), &p, false, 24);
        assert!(s.volume() < solid.volume() * 0.5);
        assert!(polyline_dist(v3(1.5, 1.7, 0.0), &p) < 1e-3);
    }
}
