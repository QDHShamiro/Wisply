//! Quadric decimation for the game budget.

use crate::math::V3;
use crate::mesh::{Mesh, Raw};

/// Split off the faces whose corners `keep` all names, so the budget leaves them as they are
/// (lips and lids lose their shape first): (the rest, the kept faces).
pub(super) fn split(m: &Mesh, keep: &dyn Fn(V3) -> bool) -> [Mesh; 2] {
    let mut parts = [Mesh::default(), Mesh::default()];
    let mut map = [vec![u32::MAX; m.pos.len()], vec![u32::MAX; m.pos.len()]];
    for c in m.idx.chunks_exact(3) {
        let side = usize::from(c.iter().all(|&v| keep(m.pos[v as usize])));
        for &v in c {
            let (v, out) = (v as usize, &mut parts[side]);
            if map[side][v] == u32::MAX {
                map[side][v] = out.pos.len() as u32;
                out.pos.push(m.pos[v]);
                out.nrm.push(m.nrm[v]);
                out.uv.push(m.uv[v]);
            }
            out.idx.push(map[side][v]);
        }
    }
    parts
}

/// Quadric decimation of a uv-mapped mesh to about `target` triangles. Open borders and uv seams
/// stay where they are; seam corners pick the uv of their own side.
pub fn decimate_mesh(m: &Mesh, target: usize) -> Mesh {
    if m.tri_count() <= target {
        return m.clone();
    }
    // weld by position
    let mut wid = Vec::with_capacity(m.pos.len());
    let mut welded: Vec<V3> = Vec::new();
    let mut corners: Vec<Vec<u32>> = Vec::new();
    let mut seen: crate::math::FastMap<(i64, i64, i64), u32> = Default::default();
    for (i, p) in m.pos.iter().enumerate() {
        let k = ((p.x as f64 * 1e6) as i64, (p.y as f64 * 1e6) as i64, (p.z as f64 * 1e6) as i64);
        let w = *seen.entry(k).or_insert_with(|| {
            welded.push(*p);
            corners.push(Vec::new());
            welded.len() as u32 - 1
        });
        corners[w as usize].push(i as u32);
        wid.push(w);
    }
    let tri: Vec<[u32; 3]> =
        m.idx.chunks_exact(3).map(|c| [wid[c[0] as usize], wid[c[1] as usize], wid[c[2] as usize]]).collect();
    // lock borders and seams
    let mut locked: Vec<bool> = corners.iter().map(|c| c.len() > 1).collect();
    let mut edges: crate::math::FastMap<(u32, u32), i32> = Default::default();
    for t in &tri {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    for ((a, b), n) in edges {
        if n != 2 {
            locked[a as usize] = true;
            locked[b as usize] = true;
        }
    }
    let mut r = Raw { pos: welded, tri };
    let keep = crate::sdf::decimate_to(&mut r, target, &locked);
    // rebuild with uvs: a seam corner takes the source vertex whose uv is nearest the face's others
    let mut out = Mesh::default();
    let mut map: crate::math::FastMap<u32, u32> = Default::default();
    let mut fn_acc = vec![V3::ZERO; r.pos.len()];
    for t in &r.tri {
        let f = (r.pos[t[1] as usize] - r.pos[t[0] as usize]).cross(r.pos[t[2] as usize] - r.pos[t[0] as usize]);
        for &v in t {
            fn_acc[v as usize] += f;
        }
    }
    for t in &r.tri {
        let srcs: Vec<&Vec<u32>> = t.iter().map(|&v| &corners[keep[v as usize] as usize]).collect();
        let single: Vec<[f32; 2]> = srcs.iter().filter(|c| c.len() == 1).map(|c| m.uv[c[0] as usize]).collect();
        let refuv = if single.is_empty() {
            m.uv[srcs[0][0] as usize]
        } else {
            let n = single.len() as f32;
            [single.iter().map(|u| u[0]).sum::<f32>() / n, single.iter().map(|u| u[1]).sum::<f32>() / n]
        };
        for (k, &v) in t.iter().enumerate() {
            let c = srcs[k];
            let src = *c
                .iter()
                .min_by(|&&x, &&y| {
                    let d = |i: u32| {
                        let u = m.uv[i as usize];
                        (u[0] - refuv[0]).powi(2) + (u[1] - refuv[1]).powi(2)
                    };
                    d(x).total_cmp(&d(y))
                })
                .unwrap_or(&c[0]);
            let id = *map.entry(src).or_insert_with(|| {
                out.pos.push(r.pos[v as usize]);
                let n = fn_acc[v as usize];
                out.nrm.push(if n.len() > 1e-12 { n.norm() } else { m.nrm[src as usize] });
                out.uv.push(m.uv[src as usize]);
                out.pos.len() as u32 - 1
            });
            out.idx.push(id);
        }
    }
    out
}
