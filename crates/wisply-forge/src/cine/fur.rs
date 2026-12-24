//! `fur` and `feathers`: thousands of thin strands, or small vanes, grown on the surface of a
//! thing when the film is set up. They take the material and texture place of the skin below them,
//! so a coat keeps the pattern of its animal. Only for films; files carry the bare surface.

use super::Fur;
use crate::math::{V3, hash32, v3};

/// Most strands of one `fur` line.
pub const MAX_STRANDS: usize = 150_000;

/// A corner of the skin the strands grow from.
#[derive(Clone, Copy)]
pub struct Root {
    pub p: V3,
    pub n: V3,
    pub uv: [f32; 2],
}

/// One strand corner, in the form the film keeps its corners.
pub type Corner = Root;

fn unit(seed: u32, k: u32) -> f32 {
    (hash32(seed ^ hash32(k)) >> 8) as f32 / (1u32 << 24) as f32
}

/// The area of every triangle added up, to pick them by size.
fn areas(tris: &[[Root; 3]]) -> Vec<f32> {
    let mut sum = 0.0;
    tris.iter()
        .map(|t| {
            sum += (t[1].p - t[0].p).cross(t[2].p - t[0].p).len() * 0.5;
            sum
        })
        .collect()
}

/// How many strands a surface of `area` square metres gets.
pub fn count(f: &Fur, area: f32) -> usize {
    let apart = f.len * if f.feathers { 0.42 } else { 0.16 };
    let own = (area / (apart * apart).max(1e-8)) as usize;
    f.n.map_or(own, |n| n as usize).min(MAX_STRANDS)
}

/// Strands on the triangles `tris`: for each, its corners and the number of the triangle it grew
/// from. Every strand takes the same number of corners.
pub fn grow(f: &Fur, tris: &[[Root; 3]], seed: u32, mut add: impl FnMut(usize, &[Corner], &[[u32; 3]])) {
    let sums = areas(tris);
    let Some(&area) = sums.last() else { return };
    if area <= 0.0 {
        return;
    }
    let n = count(f, area);
    for i in 0..n {
        let r = |k: u32| unit(seed, (i as u32).wrapping_mul(8).wrapping_add(k));
        // evenly over the surface: one strand in every equal piece of area
        let at = (i as f32 + r(0)) / n as f32 * area;
        let t = sums.partition_point(|s| *s < at).min(tris.len() - 1);
        let [a, b, c] = tris[t];
        let su = r(1).sqrt();
        let (wa, wb, wc) = (1.0 - su, su * (1.0 - r(2)), su * r(2));
        let p = a.p * wa + b.p * wb + c.p * wc;
        let nrm = (a.n * wa + b.n * wb + c.n * wc).norm();
        let uv = [a.uv[0] * wa + b.uv[0] * wb + c.uv[0] * wc, a.uv[1] * wa + b.uv[1] * wb + c.uv[1] * wc];
        // strands lie down along the coat: towards the ground, as far as the surface lets them
        let down = v3(0.0, -1.0, -0.25);
        let along = down - nrm * down.dot(nrm);
        let along = if along.len() > 1e-3 { along.norm() } else { v3(0.0, 0.0, -1.0) };
        let jitter = v3(r(3) - 0.5, r(4) - 0.5, r(5) - 0.5);
        let len = f.len * (0.65 + 0.7 * r(6));
        let lift = (1.0 - f.droop).max(0.08);
        let dir = (nrm * lift + along * f.droop + jitter * 0.45).norm();
        let bend = (dir + along * 0.7 - nrm * 0.15).norm();
        let mut side = dir.cross(nrm);
        if side.len() < 1e-4 {
            side = dir.cross(along);
        }
        let side = side.norm();
        let corner = |p: V3, k: f32| Corner { p, n: (nrm + dir * k).norm(), uv };
        if f.feathers {
            // a vane: narrow at the quill, round at the end, lying over the next one
            let flat = (along * 0.92 + nrm * 0.16 + jitter * 0.16).norm();
            let side = flat.cross(nrm).norm() * (len * 0.19);
            let mid = p + flat * (len * 0.55) + nrm * (len * 0.08);
            let v = [
                corner(p + nrm * (len * 0.02), 0.0),
                corner(mid - side, 0.1),
                corner(mid + nrm * (len * 0.03), 0.1),
                corner(mid + side, 0.1),
                corner(p + flat * len + nrm * (len * 0.05), 0.2),
            ];
            add(t, &v, &[[0, 1, 2], [0, 2, 3], [1, 4, 2], [2, 4, 3]]);
        } else {
            let wide = side * (f.len * 0.035);
            let mid = p + dir * (len * 0.55);
            let v = [
                corner(p - wide, 0.1),
                corner(p + wide, 0.1),
                corner(mid - wide * 0.65, 0.35),
                corner(mid + wide * 0.65, 0.35),
                corner(mid + bend * (len * 0.45), 0.6),
            ];
            add(t, &v, &[[0, 1, 3], [0, 3, 2], [2, 3, 4]]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<[Root; 3]> {
        let at = |x: f32, z: f32| Root { p: v3(x, 0.0, z), n: v3(0.0, 1.0, 0.0), uv: [x, z] };
        vec![[at(0.0, 0.0), at(0.0, 1.0), at(1.0, 1.0)], [at(0.0, 0.0), at(1.0, 1.0), at(1.0, 0.0)]]
    }

    #[test]
    fn strands_stand_on_the_surface_and_do_not_grow_longer_than_asked() {
        let f = Fur { target: "a".into(), len: 0.1, n: Some(500), droop: 0.5, feathers: false, seed: 1, line: 1 };
        let mut n = 0;
        grow(&f, &square(), 3, |_, v, _| {
            n += 1;
            let root = (v[0].p + v[1].p) * 0.5;
            assert!(root.y.abs() < 1e-5 && (-0.01..1.01).contains(&root.x), "{root:?}");
            assert!((v[4].p - root).len() < 0.1 * 1.35 + 1e-4);
            assert!(v[4].p.y > -1e-4, "a strand went into the skin");
        });
        assert_eq!(n, 500);
    }

    #[test]
    fn a_finer_coat_has_more_strands_up_to_the_cap() {
        let f = |len| Fur { target: "a".into(), len, n: None, droop: 0.3, feathers: false, seed: 1, line: 1 };
        assert!(count(&f(0.02), 1.0) > 3 * count(&f(0.05), 1.0));
        assert_eq!(count(&f(0.0001), 100.0), MAX_STRANDS);
    }
}
