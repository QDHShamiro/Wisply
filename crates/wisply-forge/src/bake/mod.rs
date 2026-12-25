//! `--bake`: a second UV set for lightmaps (non-overlapping charts, shelf-packed into one atlas)
//! and the model's ambient occlusion ray-traced into it. GLB gets TEXCOORD_1 with an occlusion
//! map on it, FBX a second UV layer (Unity reads it as the lightmap UV2).

use crate::mesh::Mesh;
use crate::pipeline::Model;
use std::collections::HashMap;

mod atlas;
pub(crate) mod bvh;
mod paint;
mod trace;
use atlas::{charts, cross2, pack, proj};
use bvh::Bvh;
pub use paint::{paint_atlas, paint_atlas_bump, paint_atlas_surface};

#[derive(Debug)]
pub struct Lightmap {
    pub res: usize,
    /// grey ambient occlusion, row-major, top row first
    pub ao: Vec<u8>,
    /// per node, per prim, per vertex; (0,0) is the top-left texel (glTF convention)
    pub uv2: Vec<Vec<Vec<[f32; 2]>>>,
}

/// empty texels around every chart, so filtering and mip levels do not bleed between charts
const PAD: usize = 2;
const RAYS: usize = 48;

/// LOD level of a node for tracing: LOD nodes see their own level plus shared nodes,
/// collision meshes are not traced at all.
fn level(name: &str) -> Option<Option<u32>> {
    if name.starts_with("UCX_") {
        return None;
    }
    let lod = name.rsplit_once("_LOD").and_then(|(_, k)| k.parse::<u32>().ok());
    Some(lod)
}

/// Split every mesh into lightmap charts, pack them into one `res`×`res` atlas and trace the
/// ambient occlusion. Sets `model.lightmap`.
pub fn bake(model: &mut Model, res: usize) -> Result<(), String> {
    let res = res.clamp(64, 8192);
    // every copy stands in its own light, so it needs its own meshes and lightmap room
    model.unshare();
    // whoever moves carries the fine occlusion in the texture and leaves the rest behind with the first step: an
    // animal gets by with a quarter of the map side and a third of the rays, a person (the rig with a LeftUpLeg
    // bone) with half of both
    let rigged = model.nodes.iter().all(|n| n.skin.is_some());
    let person = |s: &crate::human::Skin| s.bones.iter().any(|b| b.name == "LeftUpLeg");
    let people = rigged && model.nodes.iter().filter_map(|n| n.skin.as_ref()).any(|s| person(s));
    let (res, rays) = match (rigged, people) {
        (true, false) => ((res / 4).max(64), RAYS / 3),
        (true, true) => ((res / 2).max(64), RAYS / 2),
        _ => (res, RAYS),
    };
    // 1. charts, vertices duplicated along chart borders
    let mut ext = Vec::new();
    let mut chart_of = Vec::new(); // (node, prim, first vertex, end vertex, lo, hi)
    let mut uv2: Vec<Vec<Vec<[f32; 2]>>> = Vec::new();
    let mut p2s: Vec<Vec<Vec<[f32; 2]>>> = Vec::new();
    for (ni, n) in model.nodes.iter_mut().enumerate() {
        let traced = level(&n.name).is_some();
        let (mut u_node, mut p_node) = (Vec::new(), Vec::new());
        for (pi, p) in n.prims.iter_mut().enumerate() {
            let m = &p.mesh;
            if !traced || m.idx.is_empty() {
                u_node.push(vec![[0.0; 2]; m.pos.len()]);
                p_node.push(Vec::new());
                continue;
            }
            let mut out = Mesh::default();
            let mut p2 = Vec::new();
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
                            out.uv.push(m.uv[i]);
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
                chart_of.push((ni, pi, v0, out.pos.len(), lo, hi));
            }
            p.mesh = out;
            u_node.push(vec![[0.0; 2]; p.mesh.pos.len()]);
            p_node.push(p2);
        }
        uv2.push(u_node);
        p2s.push(p_node);
    }
    if chart_of.is_empty() {
        return Err("nothing to bake".into());
    }
    // 2. one atlas
    // the charts of a body are many and small: on the small map they may need less padding, or the
    // next size after all
    let tries: &[(usize, usize)] = if rigged { &[(res, PAD), (res, 1), (res * 2, PAD)] } else { &[(res, PAD)] };
    let (res, pad, s, at) = tries
        .iter()
        .find_map(|&(res, pad)| pack(&ext, res, pad).map(|(s, at)| (res, pad, s, at)))
        .ok_or_else(|| format!("{} charts do not fit {res}x{res}", ext.len()))?;
    for (c, &(ni, pi, v0, v1, lo, hi)) in chart_of.iter().enumerate() {
        let [ox, oy] = at[c];
        for v in v0..v1 {
            let q = p2s[ni][pi][v];
            uv2[ni][pi][v] = [
                (ox as f32 + pad as f32 + 0.5 + (q[0] - lo[0]) * s) / res as f32,
                (oy as f32 + pad as f32 + 0.5 + (hi[1] - q[1]) * s) / res as f32,
            ];
        }
    }
    // 3. what every texel sees: a surface point, its normal and the scene level
    let mut levels: Vec<u32> = model.nodes.iter().filter_map(|n| level(&n.name).flatten()).collect();
    levels.sort_unstable();
    levels.dedup();
    if levels.is_empty() {
        levels.push(0);
    }
    let bvhs: Vec<Bvh> = levels
        .iter()
        .map(|&l| {
            let mut tris = Vec::new();
            for n in &model.nodes {
                if matches!(level(&n.name), Some(k) if k.is_none() || k == Some(l)) {
                    for p in &n.prims {
                        for t in p.mesh.idx.chunks_exact(3) {
                            tris.push([0, 1, 2].map(|k| p.mesh.pos[t[k] as usize] + n.pos));
                        }
                    }
                }
            }
            Bvh::new(tris)
        })
        .collect();
    let mut texel: Vec<trace::Texel> = vec![None; res * res];
    let mut best = vec![f32::MIN; res * res];
    for (ni, n) in model.nodes.iter().enumerate() {
        let Some(lv) = level(&n.name) else { continue };
        let li = lv.and_then(|l| levels.iter().position(|&x| x == l)).unwrap_or(0) as u16;
        for (pi, p) in n.prims.iter().enumerate() {
            let m = &p.mesh;
            // the shadow of the lids is painted on the eyes; traced, the dark behind the lids bleeds into them
            let li = if n.skin.is_some() && model.mats[p.mat].key.starts_with("eye_") { trace::OPEN } else { li };
            for t in m.idx.chunks_exact(3) {
                let i = [t[0] as usize, t[1] as usize, t[2] as usize];
                let q = i.map(|v| [uv2[ni][pi][v][0] * res as f32, uv2[ni][pi][v][1] * res as f32]);
                let area = cross2(q[0], q[1], q[2]);
                if area.abs() < 1e-9 {
                    continue;
                }
                let w = i.map(|v| m.pos[v] + n.pos);
                let mut ng = (w[1] - w[0]).cross(w[2] - w[0]).norm();
                let ns = i.map(|v| m.nrm[v]);
                if ng.dot(ns[0] + ns[1] + ns[2]) < 0.0 {
                    ng = -ng;
                }
                let elen = [0, 1, 2].map(|k| {
                    let (a, b) = (q[(k + 1) % 3], q[(k + 2) % 3]);
                    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt().max(1e-9)
                });
                let x0 = q.iter().map(|v| v[0]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
                let x1 = (q.iter().map(|v| v[0]).fold(f32::MIN, f32::max).ceil() as usize).min(res - 1);
                let y0 = q.iter().map(|v| v[1]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
                let y1 = (q.iter().map(|v| v[1]).fold(f32::MIN, f32::max).ceil() as usize).min(res - 1);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let c = [x as f32 + 0.5, y as f32 + 0.5];
                        let b =
                            [cross2(q[1], q[2], c) / area, cross2(q[2], q[0], c) / area, cross2(q[0], q[1], c) / area];
                        // distance (texels) of the centre outside the triangle, negative inside
                        let d = (0..3).map(|k| b[k] * area.abs() / elen[k]).fold(f32::MAX, f32::min);
                        let ti = y * res + x;
                        if d < -0.75 || d <= best[ti] {
                            continue;
                        }
                        best[ti] = d;
                        let bc = b.map(|v| v.max(0.0));
                        let sum = (bc[0] + bc[1] + bc[2]).max(1e-9);
                        let pt = (w[0] * bc[0] + w[1] * bc[1] + w[2] * bc[2]) / sum;
                        let mut ns = (ns[0] * bc[0] + ns[1] * bc[1] + ns[2] * bc[2]).norm();
                        if !ns.x.is_finite() || ns.dot(ng) <= 0.0 {
                            ns = ng;
                        }
                        texel[ti] = Some((pt, ns, ng, li));
                    }
                }
            }
        }
    }
    // 4. trace
    let radius = (model.bounds.size().len() * 0.5).max(1e-3);
    let light = trace::Light { texel: &texel, res, bvhs: &bvhs, radius, cell: 1.0 / s.max(1e-9), rays };
    let mut ao = light.trace();
    // 5. bleed into the padding (0 = empty), empty rest is white
    for _ in 0..pad + 1 {
        let prev = ao.clone();
        for y in 0..res {
            for x in 0..res {
                if prev[y * res + x] != 0 {
                    continue;
                }
                let (mut s, mut c) = (0u32, 0u32);
                for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx >= 0 && ny >= 0 && (nx as usize) < res && (ny as usize) < res {
                        let v = prev[ny as usize * res + nx as usize];
                        if v != 0 {
                            s += v as u32;
                            c += 1;
                        }
                    }
                }
                if let Some(v) = s.checked_div(c) {
                    ao[y * res + x] = v as u8;
                }
            }
        }
    }
    for v in &mut ao {
        *v = if *v == 0 { 255 } else { ((*v as u32 - 1) * 255 / 254) as u8 };
    }
    model.lightmap = Some(std::sync::Arc::new(Lightmap { res, ao, uv2 }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::V3;

    fn baked(src: &str, res: usize) -> Model {
        let (m, d) = crate::pipeline::build_model("t.forge", src);
        assert!(!d.iter().any(|d| d.is_error()), "{d:?}");
        let mut m = m.unwrap();
        bake(&mut m, res).unwrap();
        m
    }

    const SCENE: &str = "part plate mat=oak\n  box 1 0.1 1 at 0 0.05 0\npart block mat=steel\n  box 0.3 0.4 0.3 at 0 0.3 0\n  sphere 0.12 at 0.3 0.62 0.2\n  torus 0.15 0.03 at -0.3 0.5 0\n  cyl 0.05 0.5 at 0.35 0.35 -0.3\n";

    #[test]
    fn lightmap_uvs_never_overlap_and_stay_inside() {
        let m = baked(SCENE, 256);
        let lm = m.lightmap.as_ref().unwrap();
        // strict interiors at 4x the texel grid: no sample may lie inside two triangles
        let g = lm.res * 4;
        let mut cover = vec![0u8; g * g];
        let mut used = 0usize;
        for (ni, n) in m.nodes.iter().enumerate() {
            for (pi, p) in n.prims.iter().enumerate() {
                let uv = &lm.uv2[ni][pi];
                assert_eq!(uv.len(), p.mesh.pos.len());
                assert!(uv.iter().all(|u| (0.0..=1.0).contains(&u[0]) && (0.0..=1.0).contains(&u[1])));
                for t in p.mesh.idx.chunks_exact(3) {
                    let q = [0, 1, 2].map(|k| uv[t[k] as usize].map(|x| x * g as f32));
                    let area = cross2(q[0], q[1], q[2]);
                    if area.abs() < 1e-6 {
                        continue;
                    }
                    let x0 = q.iter().map(|v| v[0]).fold(f32::MAX, f32::min) as usize;
                    let x1 = q.iter().map(|v| v[0]).fold(f32::MIN, f32::max) as usize;
                    let y0 = q.iter().map(|v| v[1]).fold(f32::MAX, f32::min) as usize;
                    let y1 = q.iter().map(|v| v[1]).fold(f32::MIN, f32::max) as usize;
                    for y in y0..=y1.min(g - 1) {
                        for x in x0..=x1.min(g - 1) {
                            let c = [x as f32 + 0.5, y as f32 + 0.5];
                            let b =
                                [cross2(q[1], q[2], c), cross2(q[2], q[0], c), cross2(q[0], q[1], c)].map(|v| v / area);
                            if b.iter().all(|&v| v > 1e-3) {
                                cover[y * g + x] += 1;
                                used += 1;
                            }
                        }
                    }
                }
            }
        }
        let twice = cover.iter().filter(|&&c| c > 1).count();
        assert_eq!(twice, 0, "{twice} samples covered twice");
        let fill = used as f32 / (g * g) as f32;
        assert!(fill > 0.2, "atlas only {:.0}% used", fill * 100.0);
    }

    /// AO at the surface point `p` (on a triangle facing `n`).
    fn ao_near(m: &Model, p: V3, n: V3) -> u8 {
        let lm = m.lightmap.as_ref().unwrap();
        for (ni, nd) in m.nodes.iter().enumerate() {
            for (pi, pr) in nd.prims.iter().enumerate() {
                for t in pr.mesh.idx.chunks_exact(3) {
                    let w = [0, 1, 2].map(|k| pr.mesh.pos[t[k] as usize] + nd.pos);
                    let f = (w[1] - w[0]).cross(w[2] - w[0]);
                    let fl = f.len();
                    if fl < 1e-12 || f.dot(n) < 0.9 * fl || (p - w[0]).dot(f / fl).abs() > 1e-3 {
                        continue;
                    }
                    let b = [1, 2, 0].map(|k| (w[(k + 1) % 3] - w[k]).cross(p - w[k]).dot(f) / (fl * fl));
                    if b.iter().any(|&x| x < -1e-4) {
                        continue;
                    }
                    let u = [0, 1, 2].map(|k| lm.uv2[ni][pi][t[k] as usize]);
                    let x = u[0][0] * b[0] + u[1][0] * b[1] + u[2][0] * b[2];
                    let y = u[0][1] * b[0] + u[1][1] * b[1] + u[2][1] * b[2];
                    return lm.ao[(y * lm.res as f32) as usize * lm.res + (x * lm.res as f32) as usize];
                }
            }
        }
        panic!("no surface at {p:?}");
    }

    #[test]
    fn corners_are_darker_than_open_faces() {
        let src = "part plate mat=oak\n  box 1 0.1 1 at 0 0.05 0\npart block mat=steel\n  box 0.3 0.4 0.3 at 0 0.3 0\n";
        let m = baked(src, 256);
        let up = V3 { x: 0.0, y: 1.0, z: 0.0 };
        let top = ao_near(&m, V3 { x: 0.0, y: 0.5, z: 0.0 }, up);
        let corner = ao_near(&m, V3 { x: 0.17, y: 0.1, z: 0.0 }, up);
        let far = ao_near(&m, V3 { x: 0.45, y: 0.1, z: 0.45 }, up);
        assert!(top > 240, "top {top}");
        assert!(corner + 40 < far, "corner {corner} far {far}");
        // the same bake twice is the same bake
        let again = baked(src, 256);
        assert_eq!(m.lightmap.as_ref().unwrap().ao, again.lightmap.as_ref().unwrap().ao);
    }

    #[test]
    fn a_doubled_layer_does_not_black_out_the_surface_under_it() {
        // photo meshes fold into two sheets a millimetre apart; that is one surface, not a shadow
        let src =
            "part plate mat=oak\n  box 1 0.1 1 at 0 0.05 0\npart sheet mat=steel\n  box 0.6 0.002 0.6 at 0 0.102 0\n";
        let m = baked(src, 256);
        let up = V3 { x: 0.0, y: 1.0, z: 0.0 };
        let under = ao_near(&m, V3 { x: 0.0, y: 0.1, z: 0.0 }, up);
        let top = ao_near(&m, V3 { x: 0.0, y: 0.103, z: 0.0 }, up);
        assert!(under > 150, "under {under}"); // ~0 when the sheet counted as a roof
        assert!(top > 240, "top {top}");
    }

    #[test]
    fn a_person_gets_a_small_map_and_open_eyes() {
        let m = baked("human man\n", 512);
        let lm = m.lightmap.as_ref().unwrap();
        assert_eq!(lm.res, 256);
        let mut eyes = 0;
        for (ni, n) in m.nodes.iter().enumerate() {
            for (pi, _) in n.prims.iter().enumerate().filter(|(_, p)| m.mats[p.mat].key.starts_with("eye_")) {
                for u in &lm.uv2[ni][pi] {
                    let at = u.map(|x| (x * lm.res as f32) as usize);
                    assert_eq!(lm.ao[at[1] * lm.res + at[0]], 255);
                    eyes += 1;
                }
            }
        }
        assert!(eyes > 0);
    }

    #[test]
    fn models_without_a_light_map_do_not_pay_for_one() {
        let dir = std::env::temp_dir().join(format!("forge-nolight-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let build = |ext: &str| {
            let opts =
                crate::pipeline::BuildOpts { outs: vec![dir.join(format!("a.{ext}"))], bake: 64, ..Default::default() };
            crate::pipeline::build("t.forge", SCENE, &opts).written.len()
        };
        // the second file is the light map next to an FBX
        assert_eq!((build("stl"), build("fbx")), (1, 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exports_carry_the_second_uv_set() {
        let m = baked(SCENE, 128);
        let glb = crate::export::glb::write(&m, &[]);
        let info = crate::export::glb::read(&glb).unwrap();
        let j = String::from_utf8_lossy(&glb);
        assert!(info.tris > 0);
        assert!(j.contains("\"TEXCOORD_1\""), "no TEXCOORD_1");
        assert!(j.contains("\"texCoord\":1"), "no occlusion on uv2");
        let fbx = crate::export::fbx::write(&m, &[]);
        let roots = crate::export::fbx::read(&fbx).unwrap();
        let objs = roots.iter().find(|n| n.name == "Objects").unwrap();
        for g in objs.children("Geometry") {
            assert_eq!(g.children("LayerElementUV").count(), 2);
            assert_eq!(g.children("Layer").count(), 2);
        }
    }
}
