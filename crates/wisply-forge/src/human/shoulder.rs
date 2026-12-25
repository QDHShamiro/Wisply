//! The shoulder of a figure whose arms hang. The clothes are cut for arms held out: turned down they
//! would end in a corner above the joint. Two cures: the sleeve cap follows both bones of the joint
//! by degrees, and in the posed shape the outline from the neck to the upper arm is drawn onto one
//! curve.

use super::hair::smooth;
use super::{Piece, Skin};
use crate::math::FastMap;
use crate::math::{V3, v3};
use std::f32::consts::FRAC_PI_2;

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };
/// A point of the frontal plane through a shoulder joint: out from it and above it.
type P = (f32, f32);

fn bone(skin: &Skin, name: &str) -> Option<usize> {
    skin.bones.iter().position(|b| b.name == name)
}

/// Spread the weights around each shoulder joint of the resting body evenly between collar bone and
/// upper arm, along the arm.
pub(super) fn blend(skin: &Skin, pts: &[V3], weights: &mut [[(u16, f32); 4]]) {
    for side in ["Left", "Right"] {
        let find = |n: &str| bone(skin, &format!("{side}{n}"));
        let (Some(arm), Some(fore), Some(collar)) = (find("Arm"), find("ForeArm"), find("Shoulder")) else {
            continue;
        };
        let joint = skin.bones[arm].head;
        let along = skin.bones[fore].head - joint;
        let len = along.len();
        if len < 1e-3 {
            continue;
        }
        let axis = along * (1.0 / len);
        for (&p, w) in pts.iter().zip(weights.iter_mut()) {
            let d = p - joint;
            let own: f32 = w.iter().filter(|x| x.0 as usize == arm || x.0 as usize == collar).map(|x| x.1).sum();
            let take = (1.0 - smooth(0.35 * len, 0.6 * len, d.len())) * smooth(0.05, 0.4, own);
            if take > 0.0 {
                let to_arm = smooth(-0.22 * len, 0.3 * len, d.dot(axis));
                *w = mix(w, [(arm as u16, to_arm), (collar as u16, 1.0 - to_arm)], take);
            }
        }
    }
}

/// `take` of the two target weights and the rest of the old ones, as the four largest.
fn mix(old: &[(u16, f32); 4], new: [(u16, f32); 2], take: f32) -> [(u16, f32); 4] {
    let mut all: Vec<(u16, f32)> = Vec::with_capacity(6);
    let parts = old.iter().map(|&(b, x)| (b, x * (1.0 - take))).chain(new.map(|(b, x)| (b, x * take)));
    for (b, x) in parts {
        match all.iter_mut().find(|a| a.0 == b) {
            Some(a) => a.1 += x,
            None => all.push((b, x)),
        }
    }
    // stable order: equal weights keep the order of their bones
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let sum: f32 = all.iter().take(4).map(|x| x.1).sum();
    std::array::from_fn(|i| all.get(i).map_or((0, 0.0), |&(b, x)| (b, x / sum.max(1e-6))))
}

/// How far from `from` towards angle `a` the outermost of the segments is crossed; 0 if none is.
fn reach(from: P, a: f32, segs: &[(P, P)]) -> f32 {
    let (dx, dy) = (a.cos(), a.sin());
    segs.iter().fold(0.0f32, |far, &(p, q)| {
        let (ex, ey) = (q.0 - p.0, q.1 - p.1);
        let det = dx * ey - dy * ex;
        if det.abs() < 1e-12 {
            return far;
        }
        let (wx, wy) = (p.0 - from.0, p.1 - from.1);
        let (r, t) = ((wx * ey - wy * ex) / det, (wx * dy - wy * dx) / det);
        if (-1e-4..=1.0001).contains(&t) { far.max(r) } else { far }
    })
}

/// The wanted outline: it follows the slope of the neck line as far as the joint, turns down over
/// the deltoid to its widest point `wide` out and comes back to the arm, `arm` out, at height `end`.
fn curve(start: P, slope: f32, wide: f32, arm: f32, end: f32, len: f32) -> Vec<(P, P)> {
    let turn = (wide, start.1 + slope * (wide - start.0));
    // begun at the neck already, the turn would make the shoulder a bell
    let round = 0.78 * (wide - start.0);
    let from = (wide - round, turn.1 - slope * round);
    let low = (wide, (turn.1 - 1.05 * round).max(end + 0.05 * len));
    let mut pts = vec![start];
    for i in 0..=16 {
        let t = i as f32 / 16.0;
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        pts.push((a * from.0 + b * turn.0 + c * low.0, a * from.1 + b * turn.1 + c * low.1));
    }
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        pts.push((wide + (arm - wide) * smooth(0.0, 1.0, t), low.1 + (end - low.1) * t));
    }
    pts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// One normal for every place of the cloth: the parts left fine at the shoulders and cuffs, the
/// decimated rest and the two sides of a uv seam meet in the same points and would else be lit as
/// separate flat plates. Faces that look the other way (the lining of a hem) keep their own.
pub(super) fn weld_normals(pieces: &mut [Piece]) {
    let worn = |p: &Piece| matches!(p.what, "top" | "inner" | "lapel" | "bottom" | "skirt" | "gown" | "coat");
    let key = |p: V3| ((p.x * 5000.0).round() as i32, (p.y * 5000.0).round() as i32, (p.z * 5000.0).round() as i32);
    for piece in pieces.iter_mut().filter(|p| worn(p)) {
        let m = &mut piece.mesh;
        // per place the faces around it, each as area normal
        let mut at: FastMap<(i32, i32, i32), Vec<V3>> = FastMap::default();
        for t in m.idx.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.pos[t[i] as usize]);
            let f = (b - a).cross(c - a);
            for &v in t {
                at.entry(key(m.pos[v as usize])).or_default().push(f);
            }
        }
        for (p, n) in m.pos.iter().zip(&mut m.nrm) {
            let Some(faces) = at.get(&key(*p)) else { continue };
            let sum = faces.iter().filter(|f| f.dot(*n) > 0.0).fold(V3::ZERO, |s, &f| s + f);
            if sum.len() > 1e-9 {
                *n = sum.norm();
            }
        }
    }
}

/// Round the shoulders of the posed figure; `skin` holds the posed joints.
pub(super) fn round(pieces: &mut [Piece], skin: &Skin, fwd: V3) {
    // what makes up the outline and moves with it: with the head in, the jaw would pass for a shoulder
    let worn = |p: &Piece| matches!(p.what, "top" | "inner" | "lapel" | "skin" | "coat" | "gown" | "skirt" | "bottom");
    for (side, other) in [("Left", "Right"), ("Right", "Left")] {
        let at = |s: &str, n: &str| bone(skin, &format!("{s}{n}")).map(|i| skin.bones[i].head);
        let (Some(joint), Some(elbow), Some(across)) = (at(side, "Arm"), at(side, "ForeArm"), at(other, "Arm")) else {
            continue;
        };
        let len = (elbow - joint).len();
        // only an arm that hangs; a raised one fills its sleeve cap
        if len < 1e-3 || (elbow - joint).y > -0.75 * len {
            continue;
        }
        let out = v3(joint.x - across.x, 0.0, joint.z - across.z).norm();
        let flat = |q: V3| {
            let d = q - joint;
            ((d.dot(out), d.y), d.dot(fwd))
        };
        // the outline as it is: every edge of the cloth near the joint, seen from the front
        let mut edges: Vec<(P, P)> = Vec::new();
        for p in pieces.iter().filter(|p| worn(p)) {
            for t in p.mesh.idx.as_chunks::<3>().0 {
                for k in 0..3 {
                    let (a, az) = flat(p.mesh.pos[t[k] as usize]);
                    let (b, bz) = flat(p.mesh.pos[t[(k + 1) % 3] as usize]);
                    if az.abs() < 0.45 * len && bz.abs() < 0.45 * len && a.0.hypot(a.1) < 1.2 * len {
                        edges.push((a, b));
                    }
                }
            }
        }
        // where the neck line is left alone and where the arm takes over again
        let (inner, end) = (-0.35 * len, -0.65 * len);
        let pivot = (inner, -0.45 * len);
        let top = |o: f32| {
            let r = reach((o, pivot.1), FRAC_PI_2, &edges);
            (r > 0.0).then_some(pivot.1 + r)
        };
        let across_arm = reach((inner, end), 0.0, &edges);
        let (Some(high), Some(before)) = (top(inner), top(inner - 0.1 * len)) else { continue };
        if across_arm <= 0.0 {
            continue;
        }
        let arm = inner + across_arm;
        let slope = ((high - before) / (0.1 * len)).clamp(-0.56, -0.42);
        // the deltoid stands no further out than the arm below it, which leans away from the body
        let wanted = curve((inner, high), slope, arm - 0.02 * len, arm, end, len);
        let low = (end - pivot.1).atan2(arm - pivot.0);
        const STEPS: usize = 128;
        let scale: Vec<f32> = (0..=STEPS)
            .map(|i| {
                let a = low + (FRAC_PI_2 - low) * i as f32 / STEPS as f32;
                let (now, want) = (reach(pivot, a, &edges), reach(pivot, a, &wanted));
                if now <= 0.0 || want <= 0.0 { 1.0 } else { (want / now).clamp(0.7, 1.35) }
            })
            .collect();
        let now: Vec<f32> =
            (0..=STEPS).map(|i| reach(pivot, low + (FRAC_PI_2 - low) * i as f32 / STEPS as f32, &edges)).collect();
        let look = |t: &[f32], a: f32| {
            let k = ((a - low) / (FRAC_PI_2 - low) * STEPS as f32).clamp(0.0, STEPS as f32);
            let i = (k.floor() as usize).min(STEPS - 1);
            t[i] + (t[i + 1] - t[i]) * (k - i as f32)
        };
        // a strap over the shoulder goes along, or the cloth swallows it; so does the head, or the
        // skin of the neck tears away from its lower edge
        for p in pieces.iter_mut().filter(|p| worn(p) || matches!(p.what, "strap" | "head")) {
            for q in &mut p.mesh.pos {
                let ((o, u), z) = flat(*q);
                if o <= inner || u < end || o.hypot(u) > 0.8 * len || z.abs() > 0.6 * len {
                    continue;
                }
                let (x, y) = (o - pivot.0, u - pivot.1);
                let (r, a) = (x.hypot(y), y.atan2(x));
                if a <= low || a >= FRAC_PI_2 {
                    continue;
                }
                // what lies inside stays; layers near the outline move together and keep their order
                let w = smooth(0.45, 0.9, r / look(&now, a).max(1e-6))
                    * smooth(low, low + 0.2, a)
                    * (1.0 - smooth(FRAC_PI_2 - 0.2, FRAC_PI_2, a));
                let by = r * (look(&scale, a) - 1.0) * w;
                *q += out * (by * a.cos()) + UP * (by * a.sin());
            }
        }
    }
}

/// The points of a strap and the place of the cloth each of them lies on. The strap has bone weights
/// of its own and would stand off a shoulder that goes down with the arm.
pub(super) struct Held {
    piece: usize,
    /// point of the strap, piece and corners of the cloth, their shares, height above it, how firmly
    points: Vec<(usize, usize, [usize; 3], [f32; 3], f32, f32)>,
}

impl Held {
    /// Call before the pieces are posed.
    pub fn on_cloth(pieces: &[Piece]) -> Held {
        const FAR: f32 = 0.03;
        let Some(piece) = pieces.iter().position(|p| p.what == "strap") else {
            return Held { piece: 0, points: Vec::new() };
        };
        let cloth: Vec<(usize, &Piece)> = pieces
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p.what, "top" | "coat" | "gown" | "skirt" | "bottom"))
            .collect();
        let mut points = Vec::new();
        for (k, &q) in pieces[piece].mesh.pos.iter().enumerate() {
            let mut best: Option<(usize, [usize; 3], [f32; 3], f32)> = None;
            let mut near = FAR;
            for &(i, p) in &cloth {
                for t in p.mesh.idx.as_chunks::<3>().0 {
                    let t = t.map(|x| x as usize);
                    let [a, b, c] = t.map(|x| p.mesh.pos[x]);
                    let n = (b - a).cross(c - a);
                    let area = n.dot(n);
                    let lowest = a.y.min(b.y).min(c.y) - near;
                    if area < 1e-16 || q.y < lowest || q.y > a.y.max(b.y).max(c.y) + near {
                        continue;
                    }
                    // the foot of the point in the plane of the triangle, held inside it
                    let share = [(c - b).cross(q - b).dot(n), (a - c).cross(q - c).dot(n), (b - a).cross(q - a).dot(n)];
                    let share = share.map(|x| (x / area).max(0.0));
                    let sum: f32 = share.iter().sum();
                    let share = share.map(|x| x / sum);
                    let foot = a * share[0] + b * share[1] + c * share[2];
                    let gap = (q - foot).len();
                    if gap < near {
                        near = gap;
                        best = Some((i, t, share, (q - foot).dot(n.norm())));
                    }
                }
            }
            if let Some((i, t, share, up)) = best {
                points.push((k, i, t, share, up, 1.0 - smooth(0.4 * FAR, FAR, near)));
            }
        }
        Held { piece, points }
    }

    /// Lays the strap back onto the posed cloth.
    pub fn settle(&self, pieces: &mut [Piece]) {
        for &(k, i, t, share, up, firm) in &self.points {
            let [a, b, c] = t.map(|x| pieces[i].mesh.pos[x]);
            let n = (b - a).cross(c - a);
            if n.len() < 1e-9 {
                continue;
            }
            let to = a * share[0] + b * share[1] + c * share[2] + n.norm() * up;
            let q = &mut pieces[self.piece].mesh.pos[k];
            *q = q.lerp(to, firm);
        }
        if !self.points.is_empty() {
            super::hair::normals(&mut pieces[self.piece].mesh);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strap_stays_on_cloth_that_moves_away() {
        let flat = |y: f32, r: f32, what: &'static str| Piece {
            pattern: None,
            what,
            color: [0.5; 3],
            rough: 0.5,
            double_sided: false,
            mesh: crate::mesh::Mesh {
                pos: vec![v3(-r, y, -r), v3(-r, y, r), v3(r, y, r)],
                nrm: vec![UP; 3],
                uv: vec![[0.0; 2]; 3],
                idx: vec![0, 1, 2],
            },
        };
        let mut pieces = vec![flat(1.0, 0.2, "top"), flat(1.004, 0.05, "strap")];
        let held = Held::on_cloth(&pieces);
        pieces[0].mesh.pos.iter_mut().for_each(|q| q.y -= 0.05);
        held.settle(&mut pieces);
        for q in &pieces[1].mesh.pos {
            assert!((q.y - 0.954).abs() < 1e-4, "{}", q.y);
        }
    }

    #[test]
    fn the_wanted_outline_turns_without_a_kink() {
        let segs = curve((-0.1, 0.07), -0.38, 0.06, 0.045, -0.19, 0.29);
        let dirs: Vec<f32> = segs.iter().map(|(a, b)| (b.1 - a.1).atan2(b.0 - a.0).to_degrees()).collect();
        assert!(dirs.windows(2).all(|w| (w[1] - w[0]).abs() < 25.0), "{dirs:?}");
        // the outermost crossing counts, and none is 0
        let two = [((1.0, -1.0), (1.0, 1.0)), ((2.0, -1.0), (2.0, 1.0))];
        assert!((reach((0.0, 0.0), 0.0, &two) - 2.0).abs() < 1e-6);
        assert_eq!(reach((0.0, 0.0), FRAC_PI_2, &two), 0.0);
    }

    #[test]
    fn mixed_weights_add_up_to_one() {
        let w = mix(&[(1, 0.4), (2, 0.3), (3, 0.2), (4, 0.1)], [(5, 0.7), (6, 0.3)], 0.5);
        assert!((w.iter().map(|x| x.1).sum::<f32>() - 1.0).abs() < 1e-5);
        assert_eq!(w[0].0, 5);
    }
}
