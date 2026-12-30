//! Garment helpers for the human line: smoothing, draping, loose trousers, lathed skirts,
//! clean cuts along lines, glasses.

use crate::math::{V3, v3};
use crate::mesh::Mesh;

pub(super) fn vertex_normals<'a>(pos: &[V3], faces: impl Iterator<Item = &'a [(u16, u16); 4]>) -> Vec<V3> {
    let mut n = vec![V3::ZERO; pos.len()];
    for c in faces {
        let vs: Vec<usize> = c.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0 as usize).collect();
        for k in 1..vs.len() - 1 {
            let f = (pos[vs[k]] - pos[vs[0]]).cross(pos[vs[k + 1]] - pos[vs[0]]);
            for &v in &[vs[0], vs[k], vs[k + 1]] {
                n[v] += f;
            }
        }
    }
    n.iter().map(|x| if x.len() > 1e-12 { x.norm() } else { v3(0.0, 1.0, 0.0) }).collect()
}

/// Triangulated mesh of the faces, vertices split by uv, pushed out by `off` along the normals.
/// A garment surface over the body faces it covers: Taubin-smoothed so it hangs over small details
/// instead of showing them, and its open edges (hems) smoothed along the edge so they run clean, not
/// in quad steps. Returns positions and normals for all vertices (only the garment's ones move).
pub(super) fn cloth(pos: &[V3], faces: &[&[(u16, u16); 4]], iters: usize) -> (Vec<V3>, Vec<V3>) {
    use crate::math::FastMap;
    let mut nb: FastMap<usize, Vec<usize>> = FastMap::default();
    let mut edges: FastMap<(usize, usize), u32> = FastMap::default();
    for c in faces {
        let vs: Vec<usize> = c.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0 as usize).collect();
        for k in 0..vs.len() {
            let (a, b) = (vs[k], vs[(k + 1) % vs.len()]);
            nb.entry(a).or_default().push(b);
            nb.entry(b).or_default().push(a);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut rim: FastMap<usize, Vec<usize>> = FastMap::default();
    for (&(a, b), &n) in &edges {
        if n == 1 {
            rim.entry(a).or_default().push(b);
            rim.entry(b).or_default().push(a);
        }
    }
    let mut verts: Vec<usize> = nb.keys().copied().collect();
    verts.sort_unstable();
    for l in nb.values_mut() {
        l.sort_unstable();
        l.dedup();
    }
    let mut p = pos.to_vec();
    for it in 0..iters * 2 {
        let lam = if it % 2 == 0 { 0.5 } else { -0.53 };
        let next: Vec<V3> = verts
            .iter()
            .map(|&v| {
                let ns = rim.get(&v).filter(|r| r.len() == 2).unwrap_or(&nb[&v]);
                let avg = ns.iter().fold(V3::ZERO, |s, &u| s + p[u]) / ns.len() as f32;
                p[v] + (avg - p[v]) * lam
            })
            .collect();
        for (k, &v) in verts.iter().enumerate() {
            p[v] = next[k];
        }
    }
    let n = vertex_normals(&p, faces.iter().copied());
    (p, n)
}

/// Fabric spans the front of the chest instead of tracing it: the forward depth of the front
/// vertices is Gaussian-blurred over side and height (sigma 3 cm), fading out toward the sides.
/// `reach` is how far the trunk goes to the side: a sleeve further out has a front and a back at
/// the same side and height, and blurring over both would press it flat.
pub(super) fn drape(p: &mut [V3], faces: &[&[(u16, u16); 4]], chest: V3, fwd: V3, side: V3, reach: f32) {
    let mut vs: Vec<usize> =
        faces.iter().flat_map(|c| c.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0 as usize)).collect();
    vs.sort_unstable();
    vs.dedup();
    let loc: Vec<(f32, f32, f32)> = vs
        .iter()
        .map(|&v| {
            let d = p[v] - chest;
            (d.dot(side), d.y, d.dot(fwd))
        })
        .collect();
    let front: Vec<usize> = (0..vs.len()).filter(|&k| loc[k].2 > 0.02 && loc[k].0.abs() < reach).collect();
    let s2 = 2.0 * 0.03f32 * 0.03;
    let moved: Vec<(usize, f32)> = front
        .iter()
        .map(|&k| {
            let (x, y, z) = loc[k];
            let (mut sw, mut sz) = (0.0f32, 0.0f32);
            for &j in &front {
                let (xj, yj, zj) = loc[j];
                let r2 = (xj - x).powi(2) + (yj - y).powi(2);
                if r2 < 9.0 * s2 {
                    let w = (-r2 / s2).exp();
                    sw += w;
                    sz += w * zj;
                }
            }
            // full on the chest, fading out above the belly so the hem stays on the body
            let w = ((z - 0.02) / 0.04).clamp(0.0, 1.0)
                * ((y + 0.12) / 0.08).clamp(0.0, 1.0)
                * ((reach - x.abs()) / 0.03).clamp(0.0, 1.0);
            (vs[k], (sz / sw - z) * w)
        })
        .collect();
    for (v, dz) in moved {
        p[v] += fwd * dz;
    }
}

/// Trousers hang from the hips instead of hugging the legs: every leg vertex is pushed out from
/// its hip-ankle line to at least `k0 - k1 * t` times the upper-thigh radius (t = 0 hip, 1 ankle).
#[allow(clippy::too_many_arguments)]
pub(super) fn loosen(
    p: &mut [V3],
    faces: &[&[(u16, u16); 4]],
    verts: &[usize],
    legs: &[(V3, V3)],
    mid: V3,
    side: V3,
    k0: f32,
    k1: f32,
) {
    let near = |q: V3| -> (usize, f32, V3) {
        let mut best = (0usize, 0.0f32, q, f32::MAX);
        for (i, &(a, b)) in legs.iter().enumerate() {
            let d = b - a;
            let t = ((q - a).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0);
            let f = a + d * t;
            let r = (q - f).len();
            if r < best.3 {
                best = (i, t, f, r);
            }
        }
        (best.0, best.1, best.2)
    };
    let mut rs = vec![Vec::new(); legs.len()];
    for &v in verts {
        let (i, t, f) = near(p[v]);
        if (0.1..0.16).contains(&t) {
            rs[i].push((p[v] - f).len());
        }
    }
    let rt: Vec<f32> = rs
        .into_iter()
        .zip(legs)
        .map(|(mut l, &(a, b))| {
            if l.is_empty() {
                return 0.07;
            }
            l.sort_by(f32::total_cmp);
            // a child's thigh is thick for its short leg: cut to the leg, else the trousers are bags
            l[l.len() * 3 / 4].min(0.14 * (b - a).len())
        })
        .collect();
    // the looseness comes in over the whole thigh: all at once it stands out like riding breeches
    let mut shift = vec![V3::ZERO; p.len()];
    for &v in verts {
        let (i, t, f) = near(p[v]);
        let w = (t / 0.45).clamp(0.0, 1.0);
        let w = w * w * (3.0 - 2.0 * w);
        let d = p[v] - f;
        let r = d.len();
        let want = rt[i] * (k0 - k1 * t);
        if w > 0.0 && r < want && r >= 1e-5 {
            shift[v] = d * ((want / r - 1.0) * w);
        }
    }
    // the offset is relaxed, not the body under it
    let raw = shift.clone();
    let mut near_of = vec![Vec::new(); p.len()];
    for c in faces {
        let vs: Vec<usize> = c.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0 as usize).collect();
        for k in 0..vs.len() {
            let (a, b) = (vs[k], vs[(k + 1) % vs.len()]);
            near_of[a].push(b);
            near_of[b].push(a);
        }
    }
    for _ in 0..8 {
        let next: Vec<V3> = verts
            .iter()
            .map(|&v| {
                let ns = &near_of[v];
                let avg = ns.iter().fold(V3::ZERO, |s, &u| s + shift[u]) / ns.len().max(1) as f32;
                (shift[v] + avg) * 0.5
            })
            .collect();
        for (&v, n) in verts.iter().zip(next) {
            shift[v] = n;
        }
    }
    for &v in verts {
        let (_, t, f) = near(p[v]);
        // by the ankle the cloth needs its full room again, or the foot comes through
        let mut q = p[v] + shift[v].lerp(raw[v], ((t - 0.6) / 0.3).clamp(0.0, 1.0));
        // stay on this leg's side of the middle
        let sg = if (f - mid).dot(side) >= 0.0 { 1.0 } else { -1.0 };
        let x = (q - mid).dot(side) * sg;
        if x < 0.004 {
            q += side * (sg * (0.004 - x));
        }
        p[v] = q;
    }
}

/// A skirt as a surface of revolution from `y0` down to `y1`: wide enough for the `fit`
/// vertices at every row, flaring by `flare` metres toward the hem (`pw` > 1 bells out early).
#[allow(clippy::too_many_arguments)]
pub(super) fn lathe(pos: &[V3], fit: &[usize], y0: f32, y1: f32, flare: f32, pw: f32, fwd: V3, side: V3) -> Mesh {
    let (n, rows) = (48usize, 28usize);
    let band: Vec<V3> = fit.iter().map(|&v| pos[v]).filter(|q| (q.y - y0).abs() < 0.02).collect();
    if band.is_empty() || y0 <= y1 {
        return Mesh::default();
    }
    let c = band.iter().fold(V3::ZERO, |s, q| s + *q) / band.len() as f32;
    let (mut rx, mut rf, mut rb) = (0.05f32, 0.05f32, 0.05f32);
    let mut prof = Vec::with_capacity(rows + 1);
    for j in 0..=rows {
        let u = j as f32 / rows as f32;
        let y = y0 + (y1 - y0) * u;
        // below the widest row the cloth falls a little inward instead of staying a tube
        let fall = 0.06 * (y1 - y0).abs() / rows as f32;
        (rx, rf, rb) = ((rx - fall).max(0.05), (rf - fall).max(0.05), (rb - fall).max(0.05));
        for &v in fit {
            let q = pos[v];
            if (q.y - y).abs() < 0.02 {
                let d = q - c;
                rx = rx.max(d.dot(side).abs());
                rf = rf.max(d.dot(fwd));
                rb = rb.max(-d.dot(fwd));
            }
        }
        let fl = flare * (1.0 - (1.0 - u).powf(pw));
        prof.push((y, rx + 0.015 + fl, rf + 0.015 + fl * 0.85, rb + 0.015 + fl * 0.85));
    }
    let mut m = Mesh::default();
    for (j, &(y, rx, rf, rb)) in prof.iter().enumerate() {
        for i in 0..=n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            let (s, co) = a.sin_cos();
            let rz = if s > 0.0 { rf } else { rb };
            let p = v3(c.x, y, c.z) + side * (co * rx) + fwd * (s * rz);
            m.pos.push(p);
            m.nrm.push((side * (co / rx) + fwd * (s / rz)).norm());
            m.uv.push([i as f32 / n as f32, j as f32 / rows as f32]);
        }
    }
    let w = (n + 1) as u32;
    for j in 0..rows as u32 {
        for i in 0..n as u32 {
            let a = j * w + i;
            // counter-clockwise seen from outside: the face normal points out like the vertex normals
            m.idx.extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
        }
    }
    m
}

/// Split a mesh along the zero set of `f` into (f >= 0, f < 0); crossing triangles are cut
/// at the interpolated zero, so the border follows `f` instead of the triangle edges.
pub(super) fn clip_mesh(m: &Mesh, f: &dyn Fn(V3) -> f32) -> (Mesh, Mesh) {
    use crate::math::FastMap;
    let val: Vec<f32> = m.pos.iter().map(|&p| f(p)).collect();
    let mut out = [Mesh::default(), Mesh::default()];
    let mut vmap: [FastMap<u32, u32>; 2] = [FastMap::default(), FastMap::default()];
    let mut emap: [FastMap<(u32, u32), u32>; 2] = [FastMap::default(), FastMap::default()];
    for t in m.idx.chunks(3) {
        for side in 0..2 {
            let inside = |v: u32| (val[v as usize] >= 0.0) == (side == 0);
            if !t.iter().any(|&v| inside(v)) {
                continue;
            }
            let o = &mut out[side];
            let mut poly: Vec<u32> = Vec::with_capacity(4);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if inside(a) {
                    let id = *vmap[side].entry(a).or_insert_with(|| {
                        o.pos.push(m.pos[a as usize]);
                        o.nrm.push(m.nrm[a as usize]);
                        o.uv.push(m.uv[a as usize]);
                        o.pos.len() as u32 - 1
                    });
                    poly.push(id);
                }
                if inside(a) != inside(b) {
                    let key = (a.min(b), a.max(b));
                    let id = *emap[side].entry(key).or_insert_with(|| {
                        let (va, vb) = (val[key.0 as usize], val[key.1 as usize]);
                        let s = (va / (va - vb)).clamp(0.0, 1.0);
                        let (i, j) = (key.0 as usize, key.1 as usize);
                        o.pos.push(m.pos[i] + (m.pos[j] - m.pos[i]) * s);
                        o.nrm.push((m.nrm[i] + (m.nrm[j] - m.nrm[i]) * s).norm());
                        o.uv.push([
                            m.uv[i][0] + (m.uv[j][0] - m.uv[i][0]) * s,
                            m.uv[i][1] + (m.uv[j][1] - m.uv[i][1]) * s,
                        ]);
                        o.pos.len() as u32 - 1
                    });
                    poly.push(id);
                }
            }
            for k in 1..poly.len().saturating_sub(1) {
                o.idx.extend_from_slice(&[poly[0], poly[k], poly[k + 1]]);
            }
        }
    }
    let [a, b] = out;
    (a, b)
}

/// An elliptic lens (`hole` = 0) or frame ring (`hole` = inner/outer ratio) facing `n`.
pub(super) fn lens(c: V3, rx: f32, ry: f32, hole: f32, x: V3, y: V3, n: V3) -> Mesh {
    let k = 24usize;
    let mut m = Mesh::default();
    for i in 0..=k {
        let a = std::f32::consts::TAU * i as f32 / k as f32;
        let d = x * (a.cos() * rx) + y * (a.sin() * ry);
        m.pos.push(c + d);
        m.pos.push(c + d * hole);
        for _ in 0..2 {
            m.nrm.push(n);
        }
        m.uv.push([i as f32 / k as f32, 0.0]);
        m.uv.push([i as f32 / k as f32, 1.0]);
    }
    for i in 0..k as u32 {
        let (o, ii, o2, i2) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        m.idx.extend_from_slice(&[o, o2, ii, ii, o2, i2]);
    }
    m
}

/// A thin band from `a` to `b`, `w` wide along `up`.
pub(super) fn strip(a: V3, b: V3, up: V3, w: f32, n: V3) -> Mesh {
    let h = up * (w * 0.5);
    Mesh {
        pos: vec![a - h, a + h, b - h, b + h],
        nrm: vec![n; 4],
        uv: vec![[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]],
        idx: vec![0, 2, 1, 1, 2, 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lathe_faces_point_out_like_their_normals() {
        // a skirt seen from outside must be front-facing, or Unity's backface culling hides it
        let mut pos = Vec::new();
        for k in 0..64 {
            let a = std::f32::consts::TAU * k as f32 / 64.0;
            for y in [1.0f32, 0.9, 0.8, 0.7] {
                pos.push(v3(a.cos() * 0.15, y, a.sin() * 0.1));
            }
        }
        let fit: Vec<usize> = (0..pos.len()).collect();
        let m = lathe(&pos, &fit, 1.0, 0.4, 0.1, 2.0, v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0));
        assert!(!m.idx.is_empty());
        for t in m.idx.chunks(3) {
            let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
            let face = (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]);
            assert!(face.dot(m.nrm[a] + m.nrm[b] + m.nrm[c]) > 0.0, "inward face {t:?}");
        }
    }
}
