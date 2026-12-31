//! Binary STL in millimetres, Z-up (the 3D-printing convention).

use crate::math::{V3, v3};
use crate::pipeline::Model;

/// Forge (metres, Y-up) -> print space (mm, Z-up), keeping the handedness.
pub fn to_print(p: V3) -> V3 {
    v3(p.x * 1000.0, -p.z * 1000.0, p.y * 1000.0)
}

pub fn write(model: &Model) -> Vec<u8> {
    let nodes = || model.nodes.iter().enumerate().filter(|(_, n)| !super::game_only(&n.name));
    let tris: usize = nodes().flat_map(|(i, _)| model.source_prims(i)).map(|p| p.mesh.tri_count()).sum();
    let mut out = Vec::with_capacity(84 + tris * 50);
    let mut head = [0u8; 80];
    let t = b"Wisply Forge STL (mm, Z up)";
    head[..t.len()].copy_from_slice(t);
    out.extend_from_slice(&head);
    out.extend_from_slice(&(tris as u32).to_le_bytes());
    for (i, n) in nodes() {
        for p in model.prims(i).iter() {
            for c in p.mesh.idx.chunks_exact(3) {
                let q: Vec<V3> = c.iter().map(|&i| to_print(p.mesh.pos[i as usize] + n.pos)).collect();
                let nn = (q[1] - q[0]).cross(q[2] - q[0]).norm();
                for v in [nn, q[0], q[1], q[2]] {
                    for x in [v.x, v.y, v.z] {
                        out.extend_from_slice(&x.to_le_bytes());
                    }
                }
                out.extend_from_slice(&[0, 0]);
            }
        }
    }
    out
}

/// (triangles, min, max) of a binary STL.
pub fn read(b: &[u8]) -> Result<(usize, [f32; 3], [f32; 3]), String> {
    let n = u32::from_le_bytes(b.get(80..84).ok_or("too short")?.try_into().map_err(|_| "bad")?) as usize;
    if b.len() != 84 + n * 50 {
        return Err("size does not match the triangle count".into());
    }
    let mut mn = [f32::MAX; 3];
    let mut mx = [f32::MIN; 3];
    for t in 0..n {
        for v in 0..3 {
            for k in 0..3 {
                let o = 84 + t * 50 + 12 + v * 12 + k * 4;
                let x = f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
                mn[k] = mn[k].min(x);
                mx[k] = mx[k].max(x);
            }
        }
    }
    Ok((n, mn, mx))
}
