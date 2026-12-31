//! The head and the bare skin: their UV layout and the textures baked onto them after the
//! decimation, so the lips, brows and nails stay sharp whatever the triangle budget does.

use super::Piece;
use super::bake::bake;
use super::skinpaint::{Eyes, Flesh};
use crate::math::V3;
use crate::mesh::Mesh;
use crate::tex::Tex;

/// Gap between two UV islands, as a share of the texture side.
const PAD: f32 = 0.006;

fn find(par: &mut [u32], mut x: u32) -> u32 {
    while par[x as usize] != x {
        par[x as usize] = par[par[x as usize] as usize];
        x = par[x as usize];
    }
    x
}

/// Move the UV islands of a mesh together and scale them up, so a part of a larger atlas gets
/// the whole texture. Shapes and relative sizes of the islands stay.
pub(super) fn pack_uvs(m: &mut Mesh) {
    let n = m.pos.len();
    if n == 0 || m.uv.len() != n {
        return;
    }
    let mut par: Vec<u32> = (0..n as u32).collect();
    for t in m.idx.chunks_exact(3) {
        for k in 1..3 {
            let (a, b) = (find(&mut par, t[0]), find(&mut par, t[k]));
            if a != b {
                par[a.max(b) as usize] = a.min(b);
            }
        }
    }
    // the box of every island, in the order of its first corner
    let mut slot = vec![usize::MAX; n];
    let mut of = vec![0usize; n];
    let mut boxes: Vec<[f32; 4]> = Vec::new();
    for i in 0..n {
        let r = find(&mut par, i as u32) as usize;
        if slot[r] == usize::MAX {
            slot[r] = boxes.len();
            boxes.push([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
        }
        of[i] = slot[r];
        let (b, t) = (&mut boxes[slot[r]], m.uv[i]);
        *b = [b[0].min(t[0]), b[1].min(t[1]), b[2].max(t[0]), b[3].max(t[1])];
    }
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| (boxes[b][3] - boxes[b][1]).total_cmp(&(boxes[a][3] - boxes[a][1])).then(a.cmp(&b)));
    // shelves, tallest island first
    let place = |s: f32| -> Option<Vec<[f32; 2]>> {
        let mut at = vec![[0.0; 2]; boxes.len()];
        let (mut x, mut y, mut row) = (PAD, PAD, 0.0f32);
        for &i in &order {
            let (w, h) = ((boxes[i][2] - boxes[i][0]) * s, (boxes[i][3] - boxes[i][1]) * s);
            if x + w + PAD > 1.0 {
                (x, y, row) = (PAD, y + row + PAD, 0.0);
            }
            if x + w + PAD > 1.0 || y + h + PAD > 1.0 {
                return None;
            }
            at[i] = [x, y];
            x += w + PAD;
            row = row.max(h);
        }
        Some(at)
    };
    let (mut lo, mut hi) = (0.0f32, 1.0e4f32);
    for _ in 0..40 {
        let mid = (lo + hi) * 0.5;
        if place(mid).is_some() { lo = mid } else { hi = mid }
    }
    let Some(at) = place(lo) else { return };
    for i in 0..n {
        let (k, t) = (of[i], m.uv[i]);
        m.uv[i] = [at[k][0] + (t[0] - boxes[k][0]) * lo, at[k][1] + (t[1] - boxes[k][1]) * lo];
    }
}

/// Direction out of the back of the left and right hand, from the knuckles. It follows the arms
/// into any position.
pub(super) fn dorsal(joint: &dyn Fn(&str) -> V3) -> [V3; 2] {
    ["l", "r"].map(|s| {
        let wrist = joint(&format!("hand_{s}"));
        let a = joint(&format!("index_01_{s}")) - wrist;
        let b = joint(&format!("pinky_01_{s}")) - wrist;
        if s == "l" { a.cross(b).norm() } else { b.cross(a).norm() }
    })
}

/// Bake the textures of the bare skin, the head and the eyes.
pub(super) fn paint(pieces: &mut [Piece], flesh: &Flesh<'_>, eyes: &Eyes<'_>) -> Vec<(&'static str, Tex)> {
    let mut out = Vec::new();
    for p in pieces.iter_mut() {
        let tex = match p.what {
            "skin" | "face" | "head" => {
                pack_uvs(&mut p.mesh);
                bake(&[&p.mesh], 1024, flesh.base, flesh)
            }
            "eye" => bake(&[&p.mesh], 256, [0.87, 0.85, 0.83], eyes),
            _ => continue,
        };
        out.push((p.what, tex));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn packed_islands_fill_the_square_without_overlap() {
        // two quads far apart in a corner of the atlas, one twice as large
        let mut m = Mesh::default();
        for (at, s) in [(0.1f32, 0.05f32), (0.3, 0.1)] {
            let base = m.pos.len() as u32;
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                m.pos.push(v3(x, y, at));
                m.nrm.push(v3(0.0, 0.0, 1.0));
                m.uv.push([at + x * s, at + y * s]);
            }
            m.idx.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
        pack_uvs(&mut m);
        let size = |k: usize| (m.uv[k * 4 + 2][0] - m.uv[k * 4][0], m.uv[k * 4 + 2][1] - m.uv[k * 4][1]);
        assert!((size(1).0 / size(0).0 - 2.0).abs() < 0.01, "relative sizes stay");
        assert!(size(1).0 > 0.5, "grown from 0.1 to {}", size(1).0);
        assert!(m.uv.iter().all(|t| (0.0..=1.0).contains(&t[0]) && (0.0..=1.0).contains(&t[1])));
        let apart = m.uv[0][0] > m.uv[6][0] || m.uv[0][1] > m.uv[6][1] || m.uv[2][0] < m.uv[4][0];
        assert!(apart, "{:?}", m.uv);
    }
}
