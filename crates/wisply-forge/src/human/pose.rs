//! Still poses. The finished person (all pieces and joints) is bent by forward kinematics with
//! dual-quaternion skinning, so elbows and knees keep their volume. The posed figure becomes the
//! bind pose: previews and static formats show it without any animation.

use super::{Piece, Skin, shoulder};
use crate::anim::{Quat, axis_angle, mul, rotate};
use crate::math::{V3, clamp01, v3};

pub const POSES: &[&str] = &["stand", "sit", "wave", "walk", "run", "cross", "point", "kneel", "hold"];

const ID: Quat = [0.0, 0.0, 0.0, 1.0];
const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };
const FINGERS: [&str; 5] = ["Thumb", "Index", "Middle", "Ring", "Little"];

/// Targets of one side. Directions are (out to that side, up, forward).
#[derive(Clone, Copy)]
struct Limbs {
    arm: [f32; 3],
    fore: [f32; 3],
    /// where the palm looks; None keeps it as it comes
    palm: Option<[f32; 3]>,
    /// curl of the thumb and of the four fingers, degrees per joint
    curl: [f32; 2],
    /// the index finger stays straight
    point: bool,
    thigh: [f32; 3],
    shin: [f32; 3],
    /// how far the toes point down, degrees
    toes: f32,
}

struct Pose {
    left: Limbs,
    right: Limbs,
    /// lean of the trunk forwards, degrees; negative leans back
    lean: f32,
    /// head turn (to the person's left) and nod (down), degrees
    head: [f32; 2],
    /// hips shifted to the side, metres (negative = towards the person's right leg)
    sway: f32,
}

const REST_SIDE: Limbs = Limbs {
    arm: [0.19, -1.0, 0.0],
    fore: [0.11, -1.0, 0.17],
    palm: Some([-1.0, 0.0, 0.1]),
    curl: [8.0, 13.0],
    point: false,
    thigh: [0.035, -1.0, 0.0],
    shin: [0.015, -1.0, -0.02],
    toes: 0.0,
};

fn pose_of(name: &str) -> Pose {
    let base = Pose { left: REST_SIDE, right: REST_SIDE, lean: 0.0, head: [0.0; 2], sway: 0.0 };
    let l = REST_SIDE;
    match name {
        // weight on the right leg, the left one eased
        "stand" => Pose {
            left: Limbs { thigh: [0.08, -1.0, 0.04], shin: [0.04, -1.0, -0.07], ..l },
            right: Limbs { thigh: [-0.02, -1.0, 0.0], shin: [-0.005, -1.0, 0.0], ..l },
            sway: -0.022,
            head: [4.0, 2.0],
            ..base
        },
        "sit" => {
            let s = Limbs {
                arm: [0.16, -1.0, 0.16],
                fore: [-0.06, -0.55, 1.0],
                palm: Some([0.0, -1.0, 0.0]),
                thigh: [0.12, -0.02, 1.0],
                shin: [0.02, -1.0, 0.04],
                ..l
            };
            Pose { left: s, right: s, lean: 3.0, ..base }
        }
        "wave" => Pose {
            right: Limbs {
                arm: [0.92, -0.18, 0.16],
                fore: [0.12, 1.0, 0.16],
                palm: Some([0.0, 0.0, 1.0]),
                curl: [0.0, 4.0],
                ..l
            },
            head: [-6.0, 0.0],
            ..base
        },
        "walk" => Pose {
            left: Limbs {
                arm: [0.14, -1.0, -0.3],
                fore: [0.1, -1.0, -0.12],
                thigh: [0.03, -1.0, 0.44],
                shin: [0.02, -1.0, 0.2],
                toes: -8.0,
                ..l
            },
            right: Limbs {
                arm: [0.14, -1.0, 0.34],
                fore: [0.08, -0.85, 0.6],
                thigh: [0.03, -1.0, -0.32],
                shin: [0.02, -1.0, -0.62],
                toes: 22.0,
                ..l
            },
            lean: 4.0,
            ..base
        },
        "run" => {
            let arm =
                |z: f32, fz: [f32; 3]| Limbs { arm: [0.16, -1.0, z], fore: fz, palm: None, curl: [30.0, 62.0], ..l };
            Pose {
                left: Limbs {
                    thigh: [0.03, -0.55, 0.85],
                    shin: [0.02, -1.0, -0.15],
                    toes: -6.0,
                    ..arm(-0.8, [0.0, -0.45, 0.6])
                },
                right: Limbs {
                    thigh: [0.03, -1.0, -0.5],
                    shin: [0.02, -0.25, -1.0],
                    toes: 30.0,
                    ..arm(0.55, [-0.12, 0.55, 0.85])
                },
                lean: 13.0,
                head: [0.0, -5.0],
                ..base
            }
        }
        "cross" => Pose {
            left: Limbs {
                arm: [0.14, -0.86, 0.46],
                fore: [-1.0, 0.16, 0.34],
                palm: Some([0.0, 0.0, -1.0]),
                curl: [20.0, 40.0],
                ..l
            },
            right: Limbs {
                arm: [0.14, -0.93, 0.36],
                fore: [-1.0, 0.22, 0.52],
                palm: Some([0.0, 0.0, -1.0]),
                curl: [20.0, 40.0],
                ..l
            },
            lean: -2.0,
            ..base
        },
        "point" => Pose {
            right: Limbs {
                arm: [0.26, -0.1, 1.0],
                fore: [0.14, 0.02, 1.0],
                palm: Some([0.0, -1.0, 0.0]),
                curl: [40.0, 78.0],
                point: true,
                ..l
            },
            head: [-10.0, 0.0],
            ..base
        },
        "kneel" => Pose {
            left: Limbs {
                arm: [0.12, -0.8, 0.55],
                fore: [-0.1, -0.35, 1.0],
                palm: Some([0.0, -1.0, 0.0]),
                thigh: [0.1, -0.06, 1.0],
                shin: [0.02, -1.0, 0.0],
                ..l
            },
            right: Limbs { thigh: [0.03, -1.0, 0.04], shin: [0.01, -0.07, -1.0], toes: 72.0, ..l },
            lean: 5.0,
            ..base
        },
        "hold" => {
            let s = Limbs {
                arm: [0.13, -1.0, 0.1],
                fore: [-0.16, -0.02, 1.0],
                palm: Some([-1.0, 0.45, 0.0]),
                curl: [15.0, 34.0],
                ..l
            };
            Pose { left: s, right: s, head: [0.0, 9.0], ..base }
        }
        _ => base,
    }
}

/// The shortest rotation taking direction `a` onto `b`.
fn between(a: V3, b: V3) -> Quat {
    let (a, b) = (a.norm(), b.norm());
    let c = a.dot(b);
    if c < -0.9999 {
        let axis = a.cross(if a.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { UP }).norm();
        return axis_angle(axis, 180.0);
    }
    let x = a.cross(b);
    norm_q([x.x, x.y, x.z, 1.0 + c])
}

fn norm_q(q: Quat) -> Quat {
    let l = q.iter().map(|x| x * x).sum::<f32>().sqrt();
    if l < 1e-9 { ID } else { q.map(|x| x / l) }
}

fn conj(q: Quat) -> Quat {
    [-q[0], -q[1], -q[2], q[3]]
}

struct Posing<'a> {
    skin: &'a Skin,
    side: V3,
    fwd: V3,
    /// world rotation per bone
    rot: Vec<Option<Quat>>,
}

impl Posing<'_> {
    fn idx(&self, n: &str) -> Option<usize> {
        self.skin.bones.iter().position(|b| b.name == n)
    }
    fn head(&self, n: &str) -> Option<V3> {
        self.idx(n).map(|i| self.skin.bones[i].head)
    }
    fn dir(&self, a: &str, b: &str) -> Option<V3> {
        Some((self.head(b)? - self.head(a)?).norm())
    }
    fn set(&mut self, n: &str, q: Quat) {
        if let Some(i) = self.idx(n) {
            self.rot[i] = Some(q);
        }
    }
    fn world(&self, d: [f32; 3], out: f32) -> V3 {
        (self.side * (d[0] * out) + UP * d[1] + self.fwd * d[2]).norm()
    }

    fn arm(&mut self, sd: &str, out: f32, t: &Limbs) {
        let n = |p: &str| format!("{sd}{p}");
        let (Some(d1), Some(d2)) = (self.dir(&n("Arm"), &n("ForeArm")), self.dir(&n("ForeArm"), &n("Hand"))) else {
            return;
        };
        let upper = between(d1, self.world(t.arm, out));
        self.set(&n("Arm"), upper);
        let want = self.world(t.fore, out);
        let fore = mul(between(rotate(upper, d2), want), upper);
        // the palm of the rest pose looks down, as far as the arm direction allows
        let palm_rest = (UP * -1.0 - d2 * d2.dot(UP * -1.0)).norm();
        let mut hand = fore;
        if let Some(p) = t.palm {
            let now = rotate(fore, palm_rest);
            let goal = self.world(p, out);
            let (a, b) = ((now - want * now.dot(want)).norm(), (goal - want * goal.dot(want)).norm());
            if a.len() > 0.5 && b.len() > 0.5 {
                let ang = a.cross(b).dot(want).atan2(a.dot(b)).to_degrees();
                hand = mul(axis_angle(want, ang), fore);
                // the forearm takes half of the turn, so the wrist does not wring
                self.set(&n("ForeArm"), mul(axis_angle(want, ang * 0.5), fore));
            } else {
                self.set(&n("ForeArm"), fore);
            }
        } else {
            self.set(&n("ForeArm"), fore);
        }
        self.set(&n("Hand"), hand);
        // fingers curl towards the palm, each joint on top of the one before
        for (k, f) in FINGERS.iter().enumerate() {
            let curl = if k == 0 { t.curl[0] } else { t.curl[1] + 3.0 * (k as f32 - 2.0) };
            let curl = if t.point && k == 1 { 0.0 } else { curl };
            let mut acc = ID;
            for i in 1..=3 {
                let (a, b) = if i < 3 { (i, i + 1) } else { (2, 3) };
                let name = n(&format!("Hand{f}{i}"));
                let Some(d) = self.dir(&n(&format!("Hand{f}{a}")), &n(&format!("Hand{f}{b}"))) else { continue };
                let axis = d.cross(palm_rest);
                if axis.len() > 1e-4 {
                    let joint = if i == 2 { 1.25 } else { 1.0 };
                    acc = mul(
                        axis_angle(axis, curl.max(0.0) * joint * clamp01(if k == 0 && i == 1 { 0.3 } else { 1.0 })),
                        acc,
                    );
                }
                self.set(&name, mul(hand, acc));
            }
        }
    }

    fn leg(&mut self, sd: &str, out: f32, t: &Limbs) {
        let n = |p: &str| format!("{sd}{p}");
        let (Some(d1), Some(d2)) = (self.dir(&n("UpLeg"), &n("Leg")), self.dir(&n("Leg"), &n("Foot"))) else { return };
        let thigh = between(d1, self.world(t.thigh, out));
        self.set(&n("UpLeg"), thigh);
        let shin = mul(between(rotate(thigh, d2), self.world(t.shin, out)), thigh);
        self.set(&n("Leg"), shin);
        // the foot stays level unless the pose points the toes
        let foot = axis_angle(self.side, t.toes);
        self.set(&n("Foot"), foot);
        self.set(&n("ToeBase"), if t.toes > 40.0 { axis_angle(self.side, t.toes - 55.0) } else { foot });
    }
}

/// Rigid motion per bone as a dual quaternion (real, dual).
fn motions(skin: &Skin, rot: &[Option<Quat>], sway: V3) -> Vec<(Quat, Quat)> {
    let n = skin.bones.len();
    let mut q = vec![ID; n];
    let mut at = vec![V3::ZERO; n];
    for i in 0..n {
        let b = &skin.bones[i];
        // parents stand before their children in the list
        match b.parent.filter(|&p| p < i) {
            Some(p) => {
                q[i] = rot[i].unwrap_or(q[p]);
                at[i] = at[p] + rotate(q[p], b.head - skin.bones[p].head);
                if b.name == "Hips" {
                    at[i] += sway;
                }
            }
            None => {
                q[i] = rot[i].unwrap_or(ID);
                at[i] = b.head;
            }
        }
    }
    (0..n)
        .map(|i| {
            let t = at[i] - rotate(q[i], skin.bones[i].head);
            let d = mul([t.x, t.y, t.z, 0.0], q[i]).map(|x| x * 0.5);
            (q[i], d)
        })
        .collect()
}

/// Blend the motions of a point's bones; returns the rotation and the moved point.
fn skin_point(m: &[(Quat, Quat)], w: &[(u16, f32); 4], p: V3) -> (Quat, V3) {
    let first = m.get(w[0].0 as usize).map_or(ID, |x| x.0);
    let (mut r, mut d) = ([0.0f32; 4], [0.0f32; 4]);
    for &(b, x) in w {
        let Some((rb, db)) = m.get(b as usize) else { continue };
        let dot: f32 = rb.iter().zip(&first).map(|(a, b)| a * b).sum();
        let x = if dot < 0.0 { -x } else { x };
        for k in 0..4 {
            r[k] += rb[k] * x;
            d[k] += db[k] * x;
        }
    }
    let l = r.iter().map(|x| x * x).sum::<f32>().sqrt();
    if l < 1e-6 {
        return (ID, p);
    }
    let (r, d) = (r.map(|x| x / l), d.map(|x| x / l));
    let t = mul(d, conj(r)).map(|x| x * 2.0);
    (r, rotate(r, p) + v3(t[0], t[1], t[2]))
}

/// Which bones a piece may follow: hair and face things never follow an arm.
fn weights(skin: &Skin, p: &Piece) -> Vec<[(u16, f32); 4]> {
    let mut w = skin.weights_for(&p.mesh.pos);
    let find = |n: &str| skin.bones.iter().position(|b| b.name == n).unwrap_or(0) as u16;
    let head = find("Head");
    let chest = find("Spine2");
    match p.what {
        "eye" | "glasses" | "lash" | "beard" | "hat" | "bow" => {
            w.iter_mut().for_each(|x| *x = [(head, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
        }
        "hair" | "necklace" => {
            let arm = |b: u16| {
                skin.bones
                    .get(b as usize)
                    .is_some_and(|b| b.name.contains("Arm") || b.name.contains("Hand") || b.name.contains("Shoulder"))
            };
            for x in w.iter_mut().flatten() {
                if arm(x.0) {
                    x.0 = chest;
                }
            }
        }
        _ => shoulder::blend(skin, &p.mesh.pos, &mut w),
    }
    w
}

/// How far the two parts of a hanging arm lean outwards: as little as the body beside them allows. In
/// the resting shape the arms are held out, so whatever lies lower than half an upper arm is body.
fn beside(pieces: &[Piece], skin: &Skin, sd: &str, out: V3) -> Option<(f32, f32)> {
    let at = |n: &str| skin.bones.iter().find(|b| b.name == format!("{sd}{n}")).map(|b| b.head);
    let (joint, elbow, wrist) = (at("Arm")?, at("ForeArm")?, at("Hand")?);
    let (upper, fore) = ((elbow - joint).len(), (wrist - elbow).len());
    if (elbow - joint).norm().y < -0.7 {
        return None;
    }
    // how far the body reaches out from the shoulder joint between two depths below it
    let reach = |a: f32, b: f32| {
        let mut far = f32::MIN;
        for p in pieces.iter().filter(|p| !matches!(p.what, "hair" | "strap" | "bag")) {
            for q in &p.mesh.pos {
                let deep = joint.y - q.y;
                if deep > a && deep < b {
                    far = far.max((*q - joint).dot(out));
                }
            }
        }
        far
    };
    // half an arm in its sleeve, and half a hand with a little air
    let (thick, hand) = (0.21 * upper, 0.2 * upper);
    let arm = ((reach(0.6 * upper, 1.1 * upper) + thick) / upper).clamp(0.09, 0.35);
    let low = reach(upper + 0.6 * fore, upper + 1.5 * fore) + hand - arm * upper;
    Some((arm, (low / fore).clamp(0.03, 0.17)))
}

/// Bend the person into `name` and set it on the floor.
pub(super) fn apply(name: &str, pieces: &mut [Piece], skin: &mut Skin, side: V3, fwd: V3) -> Vec<Vec<Quat>> {
    let mut pose = pose_of(name);
    if name == "stand" {
        for (sd, out, limbs) in [("Left", 1.0f32, &mut pose.left), ("Right", -1.0, &mut pose.right)] {
            if let Some((arm, fore)) = beside(pieces, skin, sd, side * out) {
                (limbs.arm[0], limbs.fore[0]) = (arm, fore);
            }
        }
    }
    let mut ps = Posing { skin, side, fwd, rot: vec![None; skin.bones.len()] };
    let lean = axis_angle(side, pose.lean);
    for (bone, k) in [("Spine", 0.4f32), ("Spine1", 0.7), ("Spine2", 1.0)] {
        ps.set(bone, axis_angle(side, pose.lean * k));
    }
    for (bone, k) in [("Neck", 0.4f32), ("Head", 1.0)] {
        let turn = axis_angle(UP, pose.head[0] * k);
        ps.set(bone, mul(turn, axis_angle(side, pose.lean * (1.0 - k) + pose.head[1] * k)));
    }
    ps.set("LeftShoulder", lean);
    ps.set("RightShoulder", lean);
    for (sd, out, limbs) in [("Left", 1.0f32, pose.left), ("Right", -1.0, pose.right)] {
        ps.arm(sd, out, &limbs);
        ps.leg(sd, out, &limbs);
    }
    let rot = ps.rot;
    let m = motions(skin, &rot, side * pose.sway);
    // pieces first: their weights come from the skeleton and reference points at rest
    let all: Vec<Vec<[(u16, f32); 4]>> = pieces.iter().map(|p| weights(skin, p)).collect();
    // the turn of every point, for offsets that live beside the meshes
    let mut turns = Vec::with_capacity(pieces.len());
    let straps = shoulder::Held::on_cloth(pieces);
    for (p, w) in pieces.iter_mut().zip(&all) {
        let mut turn = Vec::with_capacity(w.len());
        for (k, w) in w.iter().enumerate() {
            let (q, moved) = skin_point(&m, w, p.mesh.pos[k]);
            p.mesh.pos[k] = moved;
            if let Some(n) = p.mesh.nrm.get_mut(k) {
                *n = rotate(q, *n);
            }
            turn.push(q);
        }
        turns.push(turn);
    }
    for (p, w) in skin.ref_pos.iter_mut().zip(&skin.ref_w) {
        *p = skin_point(&m, w, *p).1;
    }
    for (i, b) in skin.bones.iter_mut().enumerate() {
        if b.name != "Root" {
            let (q, d) = m[i];
            let t = mul(d, conj(q)).map(|x| x * 2.0);
            b.head = rotate(q, b.head) + v3(t[0], t[1], t[2]);
        }
    }
    shoulder::round(pieces, skin, fwd);
    straps.settle(pieces);
    let low = pieces.iter().flat_map(|p| p.mesh.pos.iter().map(|q| q.y)).fold(f32::MAX, f32::min);
    if low < f32::MAX {
        let down = v3(0.0, -low, 0.0);
        pieces.iter_mut().flat_map(|p| p.mesh.pos.iter_mut()).for_each(|q| *q += down);
        skin.ref_pos.iter_mut().for_each(|q| *q += down);
        skin.bones.iter_mut().filter(|b| b.name != "Root").for_each(|b| b.head += down);
    }
    turns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dual_quaternion_blend_of_one_bone_is_its_rigid_motion() {
        let q = axis_angle(v3(0.0, 0.0, 1.0), 90.0);
        let t = v3(1.0, 2.0, 3.0);
        let d = mul([t.x, t.y, t.z, 0.0], q).map(|x| x * 0.5);
        let (_, p) = skin_point(&[(q, d)], &[(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)], v3(1.0, 0.0, 0.0));
        assert!((p - v3(1.0, 3.0, 3.0)).len() < 1e-5, "{p:?}");
    }

    #[test]
    fn between_turns_one_direction_onto_the_other() {
        for (a, b) in [(v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)), (v3(0.0, 1.0, 0.0), v3(0.0, -1.0, 0.0))] {
            assert!((rotate(between(a, b), a) - b).len() < 1e-4);
        }
    }
}
