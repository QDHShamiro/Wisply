//! `--collider box|hull`: one simple convex collision mesh per part (`UCX_<part>`, the Unreal
//! convention; Unity takes it as a MeshCollider).

use crate::math::{Aabb, V3, v3};
use crate::mesh::Raw;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Collider {
    #[default]
    Hull,
    Box,
}

impl Collider {
    pub fn parse(s: &str) -> Option<Collider> {
        match s {
            "hull" | "convex" => Some(Collider::Hull),
            "box" | "aabb" => Some(Collider::Box),
            _ => None,
        }
    }
}

/// Collision shell of a point cloud (closed, outward, at most ~200 triangles).
pub fn shell(points: &[V3], kind: Collider) -> Raw {
    let mut b = Aabb::EMPTY;
    for p in points {
        b.add(*p);
    }
    if b.is_empty() {
        return Raw::default();
    }
    if kind == Collider::Hull
        && let Some(h) = hull(&extremes(points, 7, &[]))
    {
        if h.tri.len() <= 200 {
            return h;
        }
        // something round: fewer directions, and the six main ones so that it stays as big as the part
        let main = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        let main = [main, main.map(|d| d * -1.0)].concat();
        return hull(&extremes(points, 4, &main)).unwrap_or(h);
    }
    let mut r = crate::mesh::cube(b.size() * 0.5);
    r.transform(&crate::math::Xf::translate(b.center()));
    r
}

/// The extreme points of the cloud along 4·k² directions and `more` (keeps the hull small).
fn extremes(points: &[V3], k: usize, more: &[V3]) -> Vec<V3> {
    let n = 4 * k * k;
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    let mut best: Vec<(f32, V3)> = vec![(f32::MIN, V3::ZERO); n + more.len()];
    let dirs: Vec<V3> = (0..n)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let a = golden * i as f32;
            v3(r * a.cos(), y, r * a.sin())
        })
        .chain(more.iter().copied())
        .collect();
    for p in points {
        for (d, b) in dirs.iter().zip(best.iter_mut()) {
            let s = d.dot(*p);
            if s > b.0 {
                *b = (s, *p);
            }
        }
    }
    let mut out: Vec<V3> = Vec::new();
    for (_, p) in best {
        if !out.iter().any(|q| (*q - p).len() < 1e-6) {
            out.push(p);
        }
    }
    out
}

/// Incremental 3D convex hull. None when the points are (nearly) flat.
pub fn hull(pts: &[V3]) -> Option<Raw> {
    if pts.len() < 4 {
        return None;
    }
    let mut b = Aabb::EMPTY;
    for p in pts {
        b.add(*p);
    }
    let eps = b.size().max_elem() * 1e-5;
    // start tetrahedron: farthest pair, farthest from that line, farthest from that plane
    let a = 0;
    let i1 = (0..pts.len()).max_by(|&x, &y| (pts[x] - pts[a]).len().total_cmp(&(pts[y] - pts[a]).len()))?;
    let i0 = (0..pts.len()).max_by(|&x, &y| (pts[x] - pts[i1]).len().total_cmp(&(pts[y] - pts[i1]).len()))?;
    let line = (pts[i1] - pts[i0]).norm();
    let off = |p: V3| {
        let d = p - pts[i0];
        (d - line * d.dot(line)).len()
    };
    let i2 = (0..pts.len()).max_by(|&x, &y| off(pts[x]).total_cmp(&off(pts[y])))?;
    if off(pts[i2]) < eps * 10.0 {
        return None;
    }
    let n = (pts[i1] - pts[i0]).cross(pts[i2] - pts[i0]).norm();
    let i3 = (0..pts.len()).max_by(|&x, &y| n.dot(pts[x] - pts[i0]).abs().total_cmp(&n.dot(pts[y] - pts[i0]).abs()))?;
    if n.dot(pts[i3] - pts[i0]).abs() < eps * 10.0 {
        return None;
    }
    let mut faces: Vec<[usize; 3]> = vec![[i0, i1, i2], [i0, i3, i1], [i1, i3, i2], [i2, i3, i0]];
    let centre = (pts[i0] + pts[i1] + pts[i2] + pts[i3]) * 0.25;
    let normal = |f: &[usize; 3]| (pts[f[1]] - pts[f[0]]).cross(pts[f[2]] - pts[f[0]]);
    for f in faces.iter_mut() {
        if normal(f).dot(centre - pts[f[0]]) > 0.0 {
            f.swap(1, 2);
        }
    }
    for (pi, &p) in pts.iter().enumerate() {
        if [i0, i1, i2, i3].contains(&pi) {
            continue;
        }
        let visible: Vec<bool> = faces
            .iter()
            .map(|f| {
                let nn = normal(f);
                let l = nn.len();
                l > 0.0 && nn.dot(p - pts[f[0]]) / l > eps
            })
            .collect();
        if !visible.iter().any(|&v| v) {
            continue;
        }
        // horizon: edges of visible faces whose twin belongs to a hidden face
        let mut horizon = Vec::new();
        for (f, _) in faces.iter().zip(&visible).filter(|(_, v)| **v) {
            for e in 0..3 {
                let (u, w) = (f[e], f[(e + 1) % 3]);
                let twin_visible =
                    faces.iter().zip(&visible).any(|(g, v)| *v && (0..3).any(|k| g[k] == w && g[(k + 1) % 3] == u));
                if !twin_visible {
                    horizon.push((u, w));
                }
            }
        }
        let mut keep: Vec<[usize; 3]> = faces.iter().zip(&visible).filter(|(_, v)| !**v).map(|(f, _)| *f).collect();
        keep.extend(horizon.into_iter().map(|(u, w)| [u, w, pi]));
        faces = keep;
    }
    // compact the vertex list
    let mut map = vec![u32::MAX; pts.len()];
    let mut raw = Raw::default();
    for f in &faces {
        let mut t = [0u32; 3];
        for k in 0..3 {
            if map[f[k]] == u32::MAX {
                map[f[k]] = raw.pos.len() as u32;
                raw.pos.push(pts[f[k]]);
            }
            t[k] = map[f[k]];
        }
        raw.tri.push(t);
    }
    raw.is_closed().then_some(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hull_of_a_cube_cloud_is_a_closed_box() {
        let mut pts = Vec::new();
        for i in 0..1000 {
            let f = |k: u32| ((crate::math::hash32(i * 7 + k) as f32) / u32::MAX as f32) - 0.5;
            pts.push(v3(f(1), f(2), f(3)));
        }
        for c in 0..8 {
            pts.push(v3(
                if c & 1 == 0 { -0.5 } else { 0.5 },
                if c & 2 == 0 { -0.5 } else { 0.5 },
                if c & 4 == 0 { -0.5 } else { 0.5 },
            ));
        }
        let h = shell(&pts, Collider::Hull);
        assert!(h.is_closed());
        assert!((h.volume() - 1.0).abs() < 0.02, "volume {}", h.volume());
        assert!(h.tri.len() <= 200, "{}", h.tri.len());
        let b = shell(&pts, Collider::Box);
        assert_eq!(b.tri.len(), 12);
        // flat input falls back to the box
        let flat: Vec<V3> = (0..20).map(|i| v3(i as f32, (i * i) as f32 * 0.1, 0.0)).collect();
        assert!(shell(&flat, Collider::Hull).tri.len() == 12);
    }
}
