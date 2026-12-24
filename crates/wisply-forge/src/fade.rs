//! `tint=#a>#b>#c`: a colour that changes from one end of a body to the other. The picture of the material holds
//! the gradient from left to right, and the texture coordinate `u` says how far along the body a point is: one
//! ordinary picture, so every program shows it.

use crate::math::{FastMap, V3};
use crate::mesh::{Mesh, Raw};
use crate::scene::{Part, Prim};

/// A little room at both ends, so that small mip levels do not mix the last colour into the first one.
const EDGE: f32 = 0.012;

/// The colour at `u`, the place in the picture.
pub fn colour(c: &[[f32; 3]], u: f32) -> [f32; 3] {
    let last = c.len().saturating_sub(1);
    let x = ((u - EDGE) / (1.0 - 2.0 * EDGE)).clamp(0.0, 1.0) * last as f32;
    let i = (x as usize).min(last.saturating_sub(1));
    let (a, b, f) = (c[i], c[last.min(i + 1)], x - i as f32);
    // the middle of two colours keeps its strength: mixed as light, not as numbers
    [0, 1, 2].map(|k| (a[k] * a[k] * (1.0 - f) + b[k] * b[k] * f).sqrt())
}

/// How far along the body every point is (0..1): a sweep along its path, all others from bottom to top.
pub fn along(part: &Part, body: usize, raw: &Raw) -> Vec<f32> {
    let (from, at) = match &part.of {
        Some(o) => (&*o.part, Some(&o.at)),
        None => (part, None),
    };
    let Some(b) = from.bodies.get(body) else { return vec![0.0; raw.pos.len()] };
    let back: Vec<_> = b.copies.iter().map(|c| at.map_or(*c, |a| a.then(c)).inverse()).collect();
    let bb = b.prim.local_bounds();
    let high = (bb.max.y - bb.min.y).max(1e-9);
    let path: Vec<(V3, V3, f32, f32)> = match &b.prim {
        Prim::Sweep { path, closed, .. } => {
            let end = path.first().filter(|_| *closed);
            let pts: Vec<V3> = path.iter().chain(end).copied().collect();
            let all: f32 = pts.windows(2).map(|w| (w[1] - w[0]).len()).sum::<f32>().max(1e-9);
            let mut s = 0.0;
            let piece = |w: &[V3]| {
                let l = (w[1] - w[0]).len();
                s += l;
                (w[0], w[1], (s - l) / all, s / all)
            };
            pts.windows(2).map(piece).collect()
        }
        _ => Vec::new(),
    };
    let one = |p: V3| -> (f32, f32) {
        if path.is_empty() {
            let out = (bb.min - p).max(p - bb.max).max(V3::ZERO).len();
            return (out, ((p.y - bb.min.y) / high).clamp(0.0, 1.0));
        }
        let near = |(a, b, s, e): &(V3, V3, f32, f32)| {
            let d = *b - *a;
            let k = ((p - *a).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
            ((*a + d * k - p).len(), s + (e - s) * k)
        };
        path.iter().map(near).fold((f32::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a })
    };
    let best =
        |p: &V3| back.iter().map(|x| one(x.apply(*p))).fold((f32::MAX, 0.0), |a, b| if b.0 < a.0 { b } else { a }).1;
    raw.pos.iter().map(best).collect()
}

/// Put the way along the body into `u`; `v` keeps the size of the material.
pub fn set_uv(mesh: &mut Mesh, raw: &Raw, t: &[f32]) {
    let bits = |p: &V3| p.arr().map(f32::to_bits);
    let map: FastMap<[u32; 3], f32> = raw.pos.iter().map(bits).zip(t.iter().copied()).collect();
    for (p, uv) in mesh.pos.iter().zip(&mut mesh.uv) {
        uv[0] = EDGE + map.get(&bits(p)).copied().unwrap_or(0.0) * (1.0 - 2.0 * EDGE);
    }
}
