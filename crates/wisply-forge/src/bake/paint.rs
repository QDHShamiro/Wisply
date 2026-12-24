//! Paint a colour texture onto a mesh: lay it out in non-overlapping charts (the lightmap
//! atlas) and colour every texel from its point on the surface.

use super::PAD;
use super::atlas::{charts, cross2, pack, proj};
use crate::math::{V3, v3};
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::collections::HashMap;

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
    let mut out = Mesh::default();
    let mut p2 = Vec::new();
    let mut ext = Vec::new();
    let mut span = Vec::new();
    for (lab, ts) in charts(m) {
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
        for q in &p2[v0..] {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        ext.push([hi[0] - lo[0], hi[1] - lo[1]]);
        span.push((v0, out.pos.len(), lo, hi));
    }
    let (s, at) = pack(&ext, res)?;
    let r = res as f32;
    for (c, &(v0, v1, lo, hi)) in span.iter().enumerate() {
        let [ox, oy] = at[c];
        for v in v0..v1 {
            let q = p2[v];
            let x = ox as f32 + PAD as f32 + 0.5 + (q[0] - lo[0]) * s;
            let y = oy as f32 + PAD as f32 + 0.5 + (hi[1] - q[1]) * s;
            out.uv[v] = [x / r, 1.0 - y / r];
        }
    }
    // the surface point and normal under every texel
    let mut texel: Vec<Option<(V3, V3, V3, V3)>> = vec![None; res * res];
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
    bleed(&mut img, &filled, res, 4);
    for px in img.chunks_exact_mut(4) {
        px[3] = 255;
    }
    let nrm = height.map(|(h, e)| {
        let mut n8: Vec<u8> = texel
            .par_iter()
            .flat_map_iter(|t| match t {
                Some((p, n, tu, up)) => {
                    let mut t = *tu - *n * n.dot(*tu);
                    if t.len() < 1e-9 {
                        t = n.cross(if n.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) });
                    }
                    let t = t.norm();
                    // +Y of the normal map: image up = towards smaller pixel y
                    let b = n.cross(t);
                    let b = if b.dot(*up) < 0.0 { b * -1.0 } else { b };
                    let gx = (h(*p + t * e, *n) - h(*p - t * e, *n)) / (2.0 * e);
                    let gy = (h(*p + b * e, *n) - h(*p - b * e, *n)) / (2.0 * e);
                    let v = v3(-gx, -gy, 1.0).norm();
                    [enc(v.x), enc(v.y), enc(v.z)]
                }
                None => [128, 128, 255],
            })
            .collect();
        bleed(&mut n8, &filled, res, 3);
        n8
    });
    Some((out, img, nrm))
}

fn enc(x: f32) -> u8 {
    ((x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Spread the colour of filled texels into the empty padding around the charts.
fn bleed(img: &mut [u8], filled: &[bool], res: usize, ch: usize) {
    let mut have = filled.to_vec();
    for _ in 0..PAD + 2 {
        let prev = img.to_vec();
        let was = have.clone();
        for y in 0..res {
            for x in 0..res {
                if was[y * res + x] {
                    continue;
                }
                let (mut s, mut n) = ([0u32; 4], 0u32);
                for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < res && (ny as usize) < res {
                        let j = ny as usize * res + nx as usize;
                        if was[j] {
                            for k in 0..ch.min(3) {
                                s[k] += prev[j * ch + k] as u32;
                            }
                            n += 1;
                        }
                    }
                }
                if let Some(o) = (n > 0).then_some((y * res + x) * ch) {
                    for k in 0..ch.min(3) {
                        img[o + k] = s[k].checked_div(n).unwrap_or(0) as u8;
                    }
                    have[y * res + x] = true;
                }
            }
        }
    }
}
