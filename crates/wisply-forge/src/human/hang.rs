//! Long cloth around the legs in a walk: one surface that hangs from the hips and leans with
//! both thighs. Borrowing the weights of the nearest leg splits a skirt into two flaps.

use super::{Piece, Skin, top4};
use crate::math::{V3, smoothstep, v3};
use crate::mesh::Mesh;

/// Share of the thighs at knee height and below; the rest stays with the pelvis, above all
/// higher up.
const SHARE: f32 = 0.65;

type Weights = [(u16, f32); 4];

/// Gives skirts, gowns and coat tails their own weights and lets what a closed skirt hides move
/// with it, so no thigh comes through in a stride. The reference of the skin becomes the
/// finished vertices, so every point finds its own weights again.
pub(super) fn weigh(skin: &mut Skin, pieces: &[Piece], waist: f32) {
    let closed = |p: &&Piece| matches!(p.what, "skirt" | "gown");
    let hem = pieces.iter().filter(closed).flat_map(|p| &p.mesh.pos).map(|q| q.y).fold(f32::MAX, f32::min);
    if hem == f32::MAX && !pieces.iter().any(|p| p.what == "coat") {
        return;
    }
    let find = |n: &str| skin.bones.iter().position(|b| b.name == n);
    let (Some(hips), Some(left), Some(right), Some(knee)) =
        (find("Hips"), find("LeftUpLeg"), find("RightUpLeg"), find("LeftLeg"))
    else {
        return;
    };
    let (l, r) = (skin.bones[left].head, skin.bones[right].head);
    let across = v3(r.x - l.x, 0.0, r.z - l.z);
    let (hip_y, knee_y) = ((l.y + r.y) * 0.5, skin.bones[knee].head.y);
    if across.len() < 0.02 || hip_y - knee_y < 0.05 {
        return;
    }
    let cloth = |q: V3| -> Weights {
        let s = SHARE * smoothstep(0.0, 1.0, (hip_y - q.y) / (hip_y - knee_y));
        // a wide band between the legs: the middle follows both and cancels in a stride
        let f = smoothstep(-0.25, 1.25, (q - l).dot(across) / across.dot(across));
        top4(&[(hips as u16, 1.0 - s), (left as u16, s * (1.0 - f)), (right as u16, s * f)])
    };
    let (mut pos, mut weights) = (Vec::new(), Vec::new());
    for p in pieces {
        let own = skin.weights_for(&p.mesh.pos);
        for (&q, own) in p.mesh.pos.iter().zip(own) {
            let below = smoothstep(waist, waist - 0.12, q.y);
            let k = match p.what {
                "skirt" | "gown" | "coat" => below,
                // the hips and thighs under a skirt, well above the hem where nobody sees them
                "bottom" | "skin" if hem < f32::MAX => below * smoothstep(hem + 0.08, hem + 0.23, q.y),
                _ => 0.0,
            };
            pos.push(q);
            weights.push(if k > 0.0 { mix(own, cloth(q), k) } else { own });
        }
    }
    skin.ref_pos = pos;
    skin.ref_w = weights;
}

/// A skirt or gown from the waist `y0` to the hem `y1`: snug at the waist, round over the hips,
/// from there it falls and opens by `flare` metres (`pw` > 1 bells out early) in soft folds.
/// It never comes closer to the body than the `fit` vertices of each row.
#[allow(clippy::too_many_arguments)]
pub(super) fn skirt(pos: &[V3], fit: &[usize], y0: f32, y1: f32, flare: f32, pw: f32, fwd: V3, side: V3) -> Mesh {
    let (n, rows) = (48usize, 28usize);
    let band: Vec<V3> = fit.iter().map(|&v| pos[v]).filter(|q| (q.y - y0).abs() < 0.02).collect();
    if band.is_empty() || y0 <= y1 {
        return Mesh::default();
    }
    let c = band.iter().fold(V3::ZERO, |s, q| s + *q) / band.len() as f32;
    // the body at each row: half width, depth forward, depth back
    let body: Vec<[f32; 3]> = (0..=rows)
        .map(|j| {
            let y = y0 + (y1 - y0) * j as f32 / rows as f32;
            fit.iter().map(|&v| pos[v]).filter(|q| (q.y - y).abs() < 0.02).fold([0.05f32; 3], |r, q| {
                let d = q - c;
                [r[0].max(d.dot(side).abs()), r[1].max(d.dot(fwd)), r[2].max(-d.dot(fwd))]
            })
        })
        .collect();
    // the hips are where the seat stands out furthest, in the upper half
    let hip = (1..=rows / 2).max_by(|&a, &b| body[a][2].total_cmp(&body[b][2])).unwrap_or(1);
    let full: [f32; 3] = std::array::from_fn(|k| body[..=hip].iter().map(|r| r[k]).fold(0.0, f32::max));
    let mut m = Mesh::default();
    let mut hung = full;
    for (j, at) in body.iter().enumerate() {
        let u = j as f32 / rows as f32;
        let y = y0 + (y1 - y0) * u;
        let over = (j as f32 / hip as f32).min(1.0);
        let below = (j.saturating_sub(hip)) as f32 / (rows - hip).max(1) as f32;
        let r: [f32; 3] = std::array::from_fn(|k| {
            if j <= hip {
                let round = (over * std::f32::consts::FRAC_PI_2).sin();
                at[k].max(body[0][k] + (full[k] - body[0][k]) * round)
            } else {
                hung[k] = hung[k].max(at[k]);
                hung[k]
            }
        });
        let open = flare * (1.0 - (1.0 - below).powf(pw));
        let room = 0.004 + 0.008 * over;
        for i in 0..=n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            let (s, co) = a.sin_cos();
            // folds only swell outward, so they never cut into the legs
            let fold = 0.042 * below.sqrt() * (0.5 + 0.5 * (6.0 * a + 1.3 * (3.0 * a).sin()).sin());
            let rx = r[0] + room + open + fold;
            let rz = if s > 0.0 { r[1] } else { r[2] } + room + open + fold;
            m.pos.push(v3(c.x, y, c.z) + side * (co * rx) + fwd * (s * rz));
            m.uv.push([i as f32 / n as f32, u]);
        }
    }
    let w = n + 1;
    for j in 0..=rows {
        for i in 0..=n {
            // the seam column is doubled, so the neighbours wrap around it
            let (l, rt) = (if i == 0 { n - 1 } else { i - 1 }, if i == n { 1 } else { i + 1 });
            let along = m.pos[j * w + rt] - m.pos[j * w + l];
            let down = m.pos[(j + 1).min(rows) * w + i] - m.pos[j.saturating_sub(1) * w + i];
            let mut nrm = along.cross(down).norm();
            if nrm.dot(m.pos[j * w + i] - v3(c.x, m.pos[j * w + i].y, c.z)) < 0.0 {
                nrm = -nrm;
            }
            m.nrm.push(nrm);
        }
    }
    let w = w as u32;
    for j in 0..rows as u32 {
        for i in 0..n as u32 {
            let a = j * w + i;
            // counter-clockwise seen from outside: the face normal points out like the vertex normals
            m.idx.extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
        }
    }
    m
}

/// `a` turned towards `b` by share `k`, the four strongest bones of both.
fn mix(a: Weights, b: Weights, k: f32) -> Weights {
    let mut sum: Vec<(u16, f32)> = Vec::with_capacity(8);
    for (bone, w) in a.iter().map(|x| (x.0, x.1 * (1.0 - k))).chain(b.iter().map(|x| (x.0, x.1 * k))) {
        if w <= 0.0 {
            continue;
        }
        match sum.iter_mut().find(|x| x.0 == bone) {
            Some(x) => x.1 += w,
            None => sum.push((bone, w)),
        }
    }
    top4(&sum)
}

#[cfg(test)]
mod tests {
    use super::super::SkinBone;
    use super::*;
    use crate::mesh::Mesh;

    fn share(w: &Weights, bone: u16) -> f32 {
        w.iter().filter(|x| x.0 == bone).map(|x| x.1).sum()
    }

    #[test]
    fn a_skirt_hangs_from_the_hips_and_follows_both_thighs() {
        let bone = |name: &str, x: f32, y: f32| SkinBone { name: name.into(), parent: None, head: v3(x, y, 0.0) };
        let mut skin = Skin {
            bones: vec![
                bone("Hips", 0.0, 1.0),
                bone("LeftUpLeg", 0.1, 0.95),
                bone("RightUpLeg", -0.1, 0.95),
                bone("LeftLeg", 0.1, 0.5),
            ],
            ref_pos: vec![v3(0.1, 0.5, 0.0)],
            ref_w: vec![[(1, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]],
            extra: Default::default(),
        };
        let mesh = Mesh { pos: vec![v3(0.0, 0.5, 0.15), v3(0.15, 0.5, 0.0), v3(0.0, 1.05, 0.15)], ..Mesh::default() };
        let skirt = Piece { pattern: None, what: "skirt", color: [0.0; 3], rough: 0.8, double_sided: true, mesh };
        weigh(&mut skin, &[skirt], 1.05);
        let [front, side, top] = [skin.ref_w[0], skin.ref_w[1], skin.ref_w[2]];
        assert!((share(&front, 1) - share(&front, 2)).abs() < 1e-4, "{front:?}");
        assert!(share(&front, 0) > 0.3, "{front:?}");
        assert!(share(&side, 1) > share(&side, 2) * 3.0, "{side:?}");
        // the waist keeps what it had, so the skirt stays on the shirt
        assert!((share(&top, 1) - 1.0).abs() < 1e-4, "{top:?}");
    }
}
