//! Paint a colour texture onto a mesh: lay it out in non-overlapping charts (the lightmap
//! atlas) and colour every texel from its point on the surface.

use super::PAD;
use super::atlas::{charts_cut, cross2, pack, proj};
use crate::math::{V3, v3};
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::collections::HashMap;

/// Padding of a skin atlas: seen from far away, filtering reaches several texels past a chart.
const SKIN_PAD: usize = 6;

/// A surface height in metres over the base mesh at (point, normal); bumps turn into a normal map.
pub type Height<'a> = &'a (dyn Fn(V3, V3) -> f32 + Sync);

/// Returns the mesh with chart UVs (v up; vertices split along chart borders) and a `res`×`res`
/// RGBA8 image (top row first) whose texels take `color(point, normal)`.
pub fn paint_atlas(m: &Mesh, res: usize, color: &(dyn Fn(V3, V3) -> [u8; 3] + Sync)) -> Option<(Mesh, Vec<u8>)> {
    paint_atlas_bump(m, res, color, None).map(|(m, img, _)| (m, img))
}

/// [`paint_atlas`] plus, with `height`, a tangent-space normal map (RGB8, glTF convention:
/// +X along u, +Y along v up) whose texels follow the slope of the height field; `step` is the
/// sampling distance in metres.
pub fn paint_atlas_bump(
    m: &Mesh,
    res: usize,
    color: &(dyn Fn(V3, V3) -> [u8; 3] + Sync),
    height: Option<(Height, f32)>,
) -> Option<(Mesh, Vec<u8>, Option<Vec<u8>>)> {
    let (out, texel) = unwrap(m, res, &|_| 1.0, false, PAD)?;
    let mut img: Vec<u8> = texel
        .par_iter()
        .flat_map_iter(|t| match t {
            Some((p, n, _, _)) => {
                let c = color(*p, *n);
                [c[0], c[1], c[2], 255]
            }
            None => [0, 0, 0, 0],
        })
        .collect();
    let filled: Vec<bool> = img.chunks_exact(4).map(|px| px[3] != 0).collect();
    bleed(&mut img, &filled, res, 4, PAD + 2);
    for px in img.chunks_exact_mut(4) {
        px[3] = 255;
    }
    let nrm = height.map(|(h, e)| {
        let mut n8: Vec<u8> = texel
            .par_iter()
            .flat_map_iter(|t| match t {
                Some((p, n, tu, up)) => {
                    let (t, b) = frame(*n, *tu, *up);
                    let gx = (h(*p + t * e, *n) - h(*p - t * e, *n)) / (2.0 * e);
                    let gy = (h(*p + b * e, *n) - h(*p - b * e, *n)) / (2.0 * e);
                    let v = v3(-gx, -gy, 1.0).norm();
                    [enc(v.x), enc(v.y), enc(v.z)]
                }
                None => [128, 128, 255],
            })
            .collect();
        bleed(&mut n8, &filled, res, 3, PAD + 2);
        n8
    });
    Some((out, img, nrm))
}

/// Surface point, normal and the world directions of image right and up under one texel.
type Texel = Option<(V3, V3, V3, V3)>;

/// Lay the mesh out in charts; `density` (by chart centre) gives a part more texels.
fn unwrap(m: &Mesh, res: usize, density: &dyn Fn(V3) -> f32, even: bool, pad: usize) -> Option<(Mesh, Vec<Texel>)> {
    let mut out = Mesh::default();
    let mut p2 = Vec::new();
    let mut ext = Vec::new();
    let mut span = Vec::new();
    let mut dense = Vec::new();
    for (lab, ts) in charts_cut(m, even) {
        let v0 = out.pos.len();
        let mut map: HashMap<u32, u32> = HashMap::new();
        for &t in &ts {
            for k in 0..3 {
                let v = m.idx[t as usize * 3 + k];
                let nv = *map.entry(v).or_insert_with(|| {
                    let i = v as usize;
                    out.pos.push(m.pos[i]);
                    out.nrm.push(m.nrm[i]);
                    out.uv.push([0.0; 2]);
                    p2.push(proj(lab, m.pos[i]));
                    (out.pos.len() - 1) as u32
                });
                out.idx.push(nv);
            }
        }
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        let (mut lo_p, mut hi_p) = (V3::splat(f32::MAX), V3::splat(f32::MIN));
        for p in &out.pos[v0..] {
            lo_p = lo_p.min(*p);
            hi_p = hi_p.max(*p);
        }
        for q in &p2[v0..] {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        let d = density((lo_p + hi_p) * 0.5);
        ext.push([(hi[0] - lo[0]) * d, (hi[1] - lo[1]) * d]);
        dense.push(d);
        span.push((v0, out.pos.len(), lo, hi));
    }
    let (s, at) = pack(&ext, res, pad)?;
    let r = res as f32;
    for (c, &(v0, v1, lo, hi)) in span.iter().enumerate() {
        let [ox, oy] = at[c];
        for v in v0..v1 {
            let q = p2[v];
            let x = ox as f32 + pad as f32 + 0.5 + (q[0] - lo[0]) * (s * dense[c]);
            let y = oy as f32 + pad as f32 + 0.5 + (hi[1] - q[1]) * (s * dense[c]);
            out.uv[v] = [x / r, 1.0 - y / r];
        }
    }
    // the surface point and normal under every texel
    let mut texel: Vec<Texel> = vec![None; res * res];
    for t in out.idx.chunks_exact(3) {
        let i = [t[0] as usize, t[1] as usize, t[2] as usize];
        let q = i.map(|v| [out.uv[v][0] * r, (1.0 - out.uv[v][1]) * r]);
        let area = cross2(q[0], q[1], q[2]);
        if area.abs() < 1e-9 {
            continue;
        }
        // world direction of +u (image x) on this triangle
        let (e1, e2) = (out.pos[i[1]] - out.pos[i[0]], out.pos[i[2]] - out.pos[i[0]]);
        let (dx1, dy1, dx2, dy2) = (q[1][0] - q[0][0], q[1][1] - q[0][1], q[2][0] - q[0][0], q[2][1] - q[0][1]);
        let tu = (e1 * dy2 - e2 * dy1) * (1.0 / area);
        // and of image up (smaller pixel y)
        let up = (e1 * dx2 - e2 * dx1) * (1.0 / area);
        let x0 = q.iter().map(|v| v[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let x1 = (q.iter().map(|v| v[0]).fold(f32::MIN, f32::max).ceil() as usize).min(res - 1);
        let y0 = q.iter().map(|v| v[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let y1 = (q.iter().map(|v| v[1]).fold(f32::MIN, f32::max).ceil() as usize).min(res - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let c = [x as f32 + 0.5, y as f32 + 0.5];
                let b = [cross2(q[1], q[2], c) / area, cross2(q[2], q[0], c) / area, cross2(q[0], q[1], c) / area];
                if b.iter().any(|&v| v < -0.02) {
                    continue;
                }
                let bc = b.map(|v| v.max(0.0));
                let sum = (bc[0] + bc[1] + bc[2]).max(1e-9);
                let p = (out.pos[i[0]] * bc[0] + out.pos[i[1]] * bc[1] + out.pos[i[2]] * bc[2]) / sum;
                let n = (out.nrm[i[0]] * bc[0] + out.nrm[i[1]] * bc[1] + out.nrm[i[2]] * bc[2]).norm();
                texel[y * res + x] = Some((p, n, tu, up));
            }
        }
    }
    Some((out, texel))
}

/// Tangent and bitangent of a texel; +Y of the normal map is image up.
fn frame(n: V3, tu: V3, up: V3) -> (V3, V3) {
    let mut t = tu - n * n.dot(tu);
    if t.len() < 1e-9 {
        t = n.cross(if n.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) });
    }
    let t = t.norm();
    let b = n.cross(t);
    (t, if b.dot(up) < 0.0 { b * -1.0 } else { b })
}

/// What a texel shows: colour and the normal the surface really has there (world space).
pub type Shade<'a> = &'a (dyn Fn(V3, V3) -> ([u8; 3], V3) + Sync);

/// Like [`paint_atlas_bump`], but the caller gives colour and true normal in one go (baking a
/// finer surface onto a coarse mesh); `density` enlarges the charts that matter more.
pub fn paint_atlas_surface(
    m: &Mesh,
    res: usize,
    density: &dyn Fn(V3) -> f32,
    shade: Shade,
) -> Option<(Mesh, Vec<u8>, Vec<u8>)> {
    let (out, texel) = unwrap(m, res, density, true, SKIN_PAD)?;
    let px: Vec<([u8; 4], [u8; 3])> = texel
        .par_iter()
        .map(|t| match t {
            Some((p, n, tu, up)) => {
                let (c, real) = shade(*p, *n);
                let (t, b) = frame(*n, *tu, *up);
                // a normal that looks away from the mesh cannot be stored: keep it in front
                let v = v3(real.dot(t), real.dot(b), real.dot(*n).max(0.25)).norm();
                ([c[0], c[1], c[2], 255], [enc(v.x), enc(v.y), enc(v.z)])
            }
            None => ([0, 0, 0, 0], [128, 128, 255]),
        })
        .collect();
    let mut img: Vec<u8> = px.iter().flat_map(|x| x.0).collect();
    let mut nrm: Vec<u8> = px.iter().flat_map(|x| x.1).collect();
    let filled: Vec<bool> = texel.iter().map(|t| t.is_some()).collect();
    bleed(&mut img, &filled, res, 4, SKIN_PAD + 2);
    bleed(&mut nrm, &filled, res, 3, SKIN_PAD + 2);
    for p in img.chunks_exact_mut(4) {
        p[3] = 255;
    }
    Some((out, img, nrm))
}

fn enc(x: f32) -> u8 {
    ((x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Spread the colour of filled texels into the empty padding around the charts.
fn bleed(img: &mut [u8], filled: &[bool], res: usize, ch: usize, rounds: usize) {
    let mut have = filled.to_vec();
    let near = |i: usize| {
        let (x, y) = (i % res, i / res);
        let all = [
            (x > 0).then(|| i - 1),
            (x + 1 < res).then(|| i + 1),
            (y > 0).then(|| i - res),
            (y + 1 < res).then(|| i + res),
        ];
        all.into_iter().flatten()
    };
    // only texels next to the ones filled last can be reached by the next round
    let mut open: Vec<usize> = (0..res * res).filter(|&i| !have[i] && near(i).any(|j| have[j])).collect();
    for _ in 0..rounds {
        // what is read was filled before this round, so nothing has to be copied
        for &i in &open {
            let (mut s, mut n) = ([0u32; 3], 0u32);
            for j in near(i).filter(|&j| have[j]) {
                for k in 0..ch.min(3) {
                    s[k] += img[j * ch + k] as u32;
                }
                n += 1;
            }
            for k in 0..ch.min(3) {
                img[i * ch + k] = s[k].checked_div(n).unwrap_or(0) as u8;
            }
        }
        for &i in &open {
            have[i] = true;
        }
        open = open.iter().flat_map(|&i| near(i)).filter(|&j| !have[j]).collect();
        open.sort_unstable();
        open.dedup();
    }
}
