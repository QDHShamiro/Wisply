//! A bat-like wing: upper arm, forearm, a thumb claw and four long finger bones, with one closed
//! membrane stretched between them and the flank. Between two fingers its edge curves inward.

use super::parts;
use super::sculpt::{Paint, Sculpt};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

/// Rows out from the wrist and columns per panel of the membrane.
const ROWS: usize = 6;
const COLS: usize = 5;

/// A line from the wrist outwards, read by share of its length.
fn along(ray: &[V3], u: f32) -> V3 {
    let lens: Vec<f32> = ray.windows(2).map(|w| (w[1] - w[0]).len()).collect();
    let mut left = u.clamp(0.0, 1.0) * lens.iter().sum::<f32>();
    for (i, l) in lens.iter().enumerate() {
        if left <= *l || i + 1 == lens.len() {
            return ray[i].lerp(ray[i + 1], left / l.max(1e-6));
        }
        left -= l;
    }
    ray.first().copied().unwrap_or(V3::ZERO)
}

/// The membrane over `rays`, which all start at the same point. Its rim is shared by both faces,
/// so the shell is closed; `thick` is the gap between the faces inside.
fn membrane(rays: &[Vec<V3>], thick: f32) -> Mesh {
    let mut m = Mesh::default();
    let panels = rays.len() - 1;
    let cols = panels * COLS;
    let point = |i: usize, j: usize| {
        let k = (j / COLS).min(panels - 1);
        let v = (j - k * COLS) as f32 / COLS as f32;
        let arc = (std::f32::consts::PI * v).sin();
        let t = i as f32 / ROWS as f32;
        // the last panel ends on the body and keeps a straight edge
        let scallop = if k + 1 == panels { 0.04 } else { 0.2 };
        let u = t * (1.0 - scallop * arc * t * t);
        let (a, b) = (along(&rays[k], u), along(&rays[k + 1], u));
        let sag = 0.05 * (a - b).len() * arc * t;
        a.lerp(b, v) - v3(0.0, sag, 0.0)
    };
    let rim = |i: usize, j: usize| i == 0 || i == ROWS || j == 0 || j == cols;
    // vertex index per grid place for the two faces
    let mut id = vec![[0u32; 2]; (ROWS + 1) * (cols + 1)];
    let wrist = rays[0][0];
    m.pos.push(wrist);
    for i in 1..=ROWS {
        for j in 0..=cols {
            let p = point(i, j);
            let at = i * (cols + 1) + j;
            if rim(i, j) {
                id[at] = [m.pos.len() as u32; 2];
                m.pos.push(p);
            } else {
                let du = point((i + 1).min(ROWS), j) - point(i - 1, j);
                let dv = point(i, j + 1) - point(i, j - 1);
                let n = du.cross(dv);
                let n = if n.len() > 1e-9 { n.norm() } else { v3(0.0, 1.0, 0.0) };
                let half = n * (0.5 * thick);
                id[at] = [m.pos.len() as u32, m.pos.len() as u32 + 1];
                m.pos.push(p + half);
                m.pos.push(p - half);
            }
        }
    }
    for face in 0..2 {
        let v = |i: usize, j: usize| if i == 0 { 0 } else { id[i * (cols + 1) + j][face] };
        let mut tri = |a: u32, b: u32, c: u32| {
            if face == 0 {
                m.idx.extend_from_slice(&[a, b, c]);
            } else {
                m.idx.extend_from_slice(&[a, c, b]);
            }
        };
        for j in 0..cols {
            tri(0, v(1, j), v(1, j + 1));
        }
        for i in 1..ROWS {
            for j in 0..cols {
                let (a, b, c, d) = (v(i, j), v(i + 1, j), v(i + 1, j + 1), v(i, j + 1));
                // every diagonal must touch an inner vertex, or the two faces would share it
                let corner = i + 1 == ROWS && j == 0;
                if corner {
                    tri(a, b, d);
                    tri(b, c, d);
                } else {
                    tri(a, b, c);
                    tri(a, c, d);
                }
            }
        }
    }
    parts::orient(&mut m);
    parts::normals(&mut m);
    m
}

fn bone_tube(a: V3, b: V3, ra: f32, rb: f32) -> Mesh {
    let mid = a.lerp(b, 0.5);
    let path = [
        (a, ra * 0.8, ra * 0.8),
        (a.lerp(b, 0.07), ra * 1.15, ra * 1.15),
        (mid, (ra + rb) * 0.42, (ra + rb) * 0.42),
        (b.lerp(a, 0.07), rb * 1.15, rb * 1.15),
        (b, rb * 0.7, rb * 0.7),
    ];
    parts::tube(&path, 6, None)
}

/// Both wings, `size` 1 = a span of about 12 m on an 11 m dragon.
pub(super) fn build(s: &mut Sculpt, chest: usize, size: f32) {
    if size <= 0.05 {
        return;
    }
    let mut web = Mesh::default();
    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let root = v3(sx * 0.45, 2.62, 1.6);
        let p = |x: f32, y: f32, z: f32| root + (v3(sx * x, y, z) - root) * size;
        let elbow = p(1.9, 3.55, 0.85);
        let wrist = p(3.25, 3.95, 1.85);
        let tips = [p(6.3, 3.75, 1.5), p(5.6, 3.35, -0.15), p(4.2, 3.05, -1.0), p(2.7, 2.8, -1.25)];
        let flank = p(0.55, 2.3, -0.45);
        let w1 = s.bone(&format!("{side}Wing1"), Some(chest), root);
        let w2 = s.bone(&format!("{side}Wing2"), Some(w1), elbow);
        let w3 = s.bone(&format!("{side}Wing3"), Some(w2), wrist);
        s.shell("wingbones", bone_tube(root, elbow, 0.17 * size, 0.11 * size), Paint::Skin, Some(w1));
        s.shell("wingbones", bone_tube(elbow, wrist, 0.115 * size, 0.085 * size), Paint::Skin, Some(w2));
        let mut rays = Vec::new();
        for (i, tip) in tips.iter().enumerate() {
            // fingers bow a little upward
            let knee = wrist.lerp(*tip, 0.45) + v3(0.0, 0.14 * size, 0.0);
            let r = (0.075 - 0.008 * i as f32) * size;
            s.shell("wingbones", bone_tube(wrist, knee, r, r * 0.65), Paint::Skin, Some(w3));
            s.shell("wingbones", bone_tube(knee, *tip, r * 0.65, 0.012 * size), Paint::Skin, Some(w3));
            rays.push(vec![wrist, knee, *tip]);
        }
        rays.push(vec![wrist, wrist.lerp(flank, 0.55) - v3(0.0, 0.1 * size, 0.0), flank]);
        rays.push(vec![wrist, elbow, root]);
        web.append(&membrane(&rays, 0.022 * size));
        let thumb = wrist + v3(sx * 0.1, 0.12, 0.3) * size;
        // the claw sits on its own short digit, or it would hang in the air beside the wrist
        s.shell("wingbones", bone_tube(wrist, thumb, 0.08 * size, 0.07 * size), Paint::Skin, Some(w3));
        let claw = parts::claw(thumb, v3(sx * 0.2, 0.5, 0.85), thumb + v3(sx * 0.05, -0.1, 0.34) * size, 0.07 * size);
        s.shell("claws", claw, Paint::Claw, Some(w3));
        s.holders.extend([(root, elbow, 0.2 * size, w1), (elbow, wrist, 0.14 * size, w2), (wrist, tips[0], 0.1, w3)]);
        for t in &tips[1..] {
            s.holders.push((wrist, *t, 0.1, w3));
        }
    }
    s.shell("membrane", web, Paint::Web, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_membrane_is_one_closed_shell() {
        let w = v3(0.0, 0.0, 0.0);
        let rays: Vec<Vec<V3>> =
            [v3(3.0, 0.0, 0.5), v3(2.0, 0.0, -1.5), v3(0.0, 0.0, -2.0)].map(|t| vec![w, t]).to_vec();
        let m = membrane(&rays, 0.02);
        assert!(crate::mesh::closed_tris(&m.pos, m.idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]])));
        assert_eq!(m.tri_count(), 2 * (rays.len() - 1) * COLS * (2 * ROWS - 1));
    }
}
