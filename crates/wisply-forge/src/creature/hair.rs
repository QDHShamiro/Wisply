//! Hair as clumps: flat tapered locks, many of them, each following its own curve.

use super::parts::tube;
use crate::math::{V3, hash3};
use crate::mesh::Mesh;

/// A repeatable number in -1..1 for lock `i`.
pub fn jitter(i: usize, salt: u32) -> f32 {
    hash3(i as u32, salt, 0x5eed) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// One lock through `path`, `width` wide at its root and running out to a point.
/// `side` is the direction the width runs.
pub fn lock(path: &[V3], width: f32, side: V3) -> Mesh {
    let n = path.len().saturating_sub(1).max(1) as f32;
    let shaped: Vec<(V3, f32, f32)> = path
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let t = i as f32 / n;
            let w = width * (1.0 - t.powf(2.2)).max(0.06) * (0.75 + 0.25 * (t * 3.0).min(1.0));
            (p, w, w * 0.22)
        })
        .collect();
    tube(&shaped, 4, Some(side))
}

/// Points of a curve from `a` bending past `mid` to `b`.
pub fn curve(a: V3, mid: V3, b: V3, seg: usize) -> Vec<V3> {
    (0..=seg)
        .map(|i| {
            let t = i as f32 / seg as f32;
            a.lerp(mid, t).lerp(mid.lerp(b, t), t)
        })
        .collect()
}
