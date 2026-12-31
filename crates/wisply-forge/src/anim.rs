//! Built-in animation clips (Idle, Walk, Run) for the rigged people, written into GLB and FBX.
//! Every joint of the rig has no rest rotation, so a key is the joint's full local rotation.
//! The swings are derived from the bone directions of the rig, so they work for any arm pose.

use crate::human::Skin;
use crate::math::{V3, v3};
use std::f32::consts::TAU;

pub type Quat = [f32; 4]; // x y z w

#[derive(Clone, Debug)]
pub struct Track {
    pub bone: String,
    pub rot: Vec<Quat>,
    /// local translation (only the hips: bob and sway)
    pub pos: Option<Vec<V3>>,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: &'static str,
    pub times: Vec<f32>,
    pub tracks: Vec<Track>,
}

impl Clip {
    pub fn duration(&self) -> f32 {
        self.times.last().copied().unwrap_or(0.0)
    }
}

pub fn axis_angle(axis: V3, deg: f32) -> Quat {
    let a = axis.norm();
    let (s, c) = (deg.to_radians() / 2.0).sin_cos();
    [a.x * s, a.y * s, a.z * s, c]
}

/// a * b: apply b first, then a.
pub fn mul(a: Quat, b: Quat) -> Quat {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

pub fn rotate(q: Quat, p: V3) -> V3 {
    let u = v3(q[0], q[1], q[2]);
    let t = u.cross(p) * 2.0;
    p + t * q[3] + u.cross(t)
}

/// Euler angles in degrees for FBX (rotation order XYZ: R = Rz * Ry * Rx).
pub fn to_euler_xyz(q: Quat) -> V3 {
    let [x, y, z, w] = q;
    let r00 = 1.0 - 2.0 * (y * y + z * z);
    let r10 = 2.0 * (x * y + z * w);
    let r20 = 2.0 * (x * z - y * w);
    let r21 = 2.0 * (y * z + x * w);
    let r22 = 1.0 - 2.0 * (x * x + y * y);
    let b = (-r20).clamp(-1.0, 1.0).asin();
    v3(r21.atan2(r22).to_degrees(), b.to_degrees(), r10.atan2(r00).to_degrees())
}

const ID: Quat = [0.0, 0.0, 0.0, 1.0];

struct Rig<'a> {
    skin: &'a Skin,
}

impl Rig<'_> {
    fn idx(&self, n: &str) -> Option<usize> {
        self.skin.bones.iter().position(|b| b.name == n)
    }
    fn head(&self, n: &str) -> Option<V3> {
        self.idx(n).map(|i| self.skin.bones[i].head)
    }
    /// direction from bone `a` to bone `b`
    fn dir(&self, a: &str, b: &str) -> Option<V3> {
        Some((self.head(b)? - self.head(a)?).norm())
    }
    fn local_t(&self, n: &str) -> Option<V3> {
        let i = self.idx(n)?;
        let b = &self.skin.bones[i];
        Some(match b.parent {
            Some(p) => b.head - self.skin.bones[p].head,
            None => b.head,
        })
    }
}

/// How one clip moves, all angles in degrees.
struct Gait {
    name: &'static str,
    dur: f32,
    thigh: f32,
    knee: f32,
    knee_min: f32,
    arm: f32,
    arm_hang: f32,
    elbow: f32,
    /// finger curl per joint (relaxed hand ~25, half fist ~55)
    curl: f32,
    lean: f32,
    twist: f32,
    bob: f32,
    breathe: f32,
}

const FWD_LEG: V3 = v3(-1.0, 0.0, 0.0); // turns -Y toward +Z (a leg or a hanging arm forward)

/// Idle, Walk and Run for a person's rig, or a creature's own clips; empty for anything else.
pub fn human_clips(skin: &Skin) -> Vec<Clip> {
    let r = Rig { skin };
    if ["Hips", "LeftUpLeg", "RightUpLeg", "LeftLeg", "RightLeg"].iter().any(|b| r.idx(b).is_none()) {
        return crate::creature::clips::clips(skin);
    }
    // a person built in a still pose only breathes (and waves): a gait would undo the pose
    if !skin.extra.pose.is_empty() {
        return posed_clips(&r, &skin.extra.pose);
    }
    let gaits = [
        Gait {
            name: "Idle",
            dur: 4.0,
            thigh: 0.0,
            knee: 0.0,
            knee_min: 2.0,
            arm: 2.0,
            arm_hang: 83.0,
            elbow: 14.0,
            curl: 25.0,
            lean: 0.0,
            twist: 0.0,
            bob: 0.0,
            breathe: 1.5,
        },
        Gait {
            name: "Walk",
            dur: 1.1,
            thigh: 24.0,
            knee: 38.0,
            knee_min: 4.0,
            arm: 20.0,
            arm_hang: 82.0,
            elbow: 20.0,
            curl: 28.0,
            lean: 3.0,
            twist: 5.0,
            bob: 0.025,
            breathe: 0.0,
        },
        Gait {
            name: "Run",
            dur: 0.7,
            thigh: 42.0,
            knee: 85.0,
            knee_min: 18.0,
            arm: 38.0,
            arm_hang: 77.0,
            elbow: 85.0,
            curl: 55.0,
            lean: 10.0,
            twist: 9.0,
            bob: 0.05,
            breathe: 0.0,
        },
    ];
    gaits.iter().map(|g| clip(&r, g)).collect()
}

/// Clips of a posed figure, as small turns on top of its bind pose.
fn posed_clips(r: &Rig, pose: &str) -> Vec<Clip> {
    let swing = |name: &'static str, dur: f32, bone: &str, axis: V3, degrees: f32| {
        let n = 24;
        let times = (0..=n).map(|i| dur * i as f32 / n as f32).collect();
        let rot = (0..=n).map(|i| axis_angle(axis, degrees * (TAU * (i % n) as f32 / n as f32).sin())).collect();
        let tracks = r.idx(bone).map(|_| Track { bone: bone.into(), rot, pos: None }).into_iter().collect();
        Clip { name, times, tracks }
    };
    let mut out = vec![swing("Idle", 4.0, "Spine1", v3(1.0, 0.0, 0.0), 1.2)];
    if pose == "wave" {
        out.push(swing("Wave", 0.9, "RightForeArm", v3(0.0, 0.0, 1.0), 20.0));
    }
    out
}

fn clip(r: &Rig, g: &Gait) -> Clip {
    let n = 24;
    let times: Vec<f32> = (0..=n).map(|i| g.dur * i as f32 / n as f32).collect();
    let mut tracks: Vec<Track> = Vec::new();
    let mut add = |bone: &str, f: &dyn Fn(f32) -> Quat, pos: Option<&dyn Fn(f32) -> V3>| {
        if r.idx(bone).is_none() {
            return;
        }
        let ph = |i: usize| (i % n) as f32 / n as f32;
        tracks.push(Track {
            bone: bone.into(),
            rot: (0..=n).map(|i| f(ph(i))).collect(),
            pos: pos.map(|p| (0..=n).map(|i| p(ph(i))).collect()),
        });
    };
    let hips_t = r.local_t("Hips").unwrap_or(V3::ZERO);
    let (bob, twist, lean, breathe) = (g.bob, g.twist, g.lean, g.breathe);
    let walking = g.thigh > 0.0;
    let hip_pos = move |p: f32| {
        let s = (TAU * p).sin();
        let dy = if walking { -bob * s * s } else { 0.0 };
        let sway = if walking { 0.01 * (TAU * p).cos() } else { 0.004 * (TAU * p).sin() };
        hips_t + v3(sway, dy, 0.0)
    };
    add("Hips", &|p| axis_angle(v3(0.0, 1.0, 0.0), twist * (TAU * p).sin()), Some(&hip_pos));
    add(
        "Spine",
        &|p| mul(axis_angle(v3(1.0, 0.0, 0.0), lean), axis_angle(v3(0.0, 1.0, 0.0), -twist * 1.6 * (TAU * p).sin())),
        None,
    );
    add("Spine1", &|p| axis_angle(v3(1.0, 0.0, 0.0), breathe * (TAU * p).sin()), None);
    add(
        "Head",
        &|p| {
            if walking {
                axis_angle(v3(1.0, 0.0, 0.0), -lean * 0.8)
            } else {
                mul(
                    axis_angle(v3(0.0, 1.0, 0.0), 5.0 * (TAU * p * 0.5).sin()),
                    axis_angle(v3(1.0, 0.0, 0.0), breathe * 0.5 * (TAU * p).cos()),
                )
            }
        },
        None,
    );
    for (side, off) in [("Left", 0.0f32), ("Right", 0.5)] {
        let phase = move |p: f32| TAU * (p + off);
        // legs: the thigh swings, the knee bends most while the leg swings through
        let (thigh, knee, kmin) = (g.thigh, g.knee, g.knee_min);
        let thigh_a = move |p: f32| thigh * phase(p).sin();
        let knee_a = move |p: f32| kmin + knee * phase(p).cos().max(0.0).powf(1.5);
        add(&format!("{side}UpLeg"), &|p| axis_angle(FWD_LEG, thigh_a(p)), None);
        add(&format!("{side}Leg"), &|p| axis_angle(v3(1.0, 0.0, 0.0), knee_a(p)), None);
        add(&format!("{side}Foot"), &|p| axis_angle(FWD_LEG, (knee_a(p) - kmin - thigh_a(p)) * 0.5), None);
        // arms: lowered from the rig pose, swing against the leg of the same side
        let (Some(d), Some(d2)) = (
            r.dir(&format!("{side}Arm"), &format!("{side}ForeArm")),
            r.dir(&format!("{side}ForeArm"), &format!("{side}Hand")),
        ) else {
            continue;
        };
        let elev = (-d.y).clamp(-1.0, 1.0).asin().to_degrees();
        let down_axis = d.cross(v3(0.0, -1.0, 0.0));
        let low = if down_axis.len() > 1e-4 { axis_angle(down_axis, g.arm_hang - elev) } else { ID };
        let (arm, elbow) = (g.arm, g.elbow);
        add(&format!("{side}Arm"), &|p| mul(axis_angle(FWD_LEG, -arm * phase(p).sin()), low), None);
        let bend_axis = d2.cross(v3(0.0, 0.0, 1.0));
        // the elbow angle is the one wanted in the clip, so the bend of the rig pose is taken off
        let bent = d.dot(d2).clamp(-1.0, 1.0).acos().to_degrees().copysign(d.cross(d2).dot(bend_axis));
        add(
            &format!("{side}ForeArm"),
            &|p| {
                let k = elbow + if walking { elbow * 0.4 * (-phase(p).sin()).max(0.0) } else { 0.0 };
                if bend_axis.len() > 1e-4 { axis_angle(bend_axis, k - bent) } else { ID }
            },
            None,
        );
    }
    // fingers: curled toward the palm (palm down in the rig pose), the thumb half as much
    for side in ["Left", "Right"] {
        for f in ["Thumb", "Index", "Middle", "Ring", "Little"] {
            let k = if f == "Thumb" { 0.5 } else { 1.0 };
            for i in 1..=3 {
                let (a, b) = if i < 3 { (i, i + 1) } else { (2, 3) };
                let Some(d) = r.dir(&format!("{side}Hand{f}{a}"), &format!("{side}Hand{f}{b}")) else {
                    continue;
                };
                let axis = d.cross(v3(0.0, -1.0, 0.0));
                if axis.len() < 1e-4 {
                    continue;
                }
                let q = axis_angle(axis, g.curl * k * if i == 2 { 1.3 } else { 1.0 });
                add(&format!("{side}Hand{f}{i}"), &|_| q, None);
            }
        }
    }
    Clip { name: g.name, times, tracks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human::SkinBone;

    fn t_rig() -> Skin {
        let b = |name: &str, parent: Option<usize>, h: V3| SkinBone { name: name.into(), parent, head: h };
        let bones = vec![
            b("Hips", None, v3(0.0, 1.0, 0.0)),
            b("Spine", Some(0), v3(0.0, 1.1, 0.0)),
            b("Spine1", Some(1), v3(0.0, 1.25, 0.0)),
            b("Head", Some(2), v3(0.0, 1.6, 0.0)),
            b("LeftArm", Some(2), v3(0.2, 1.45, 0.0)),
            b("LeftForeArm", Some(4), v3(0.48, 1.45, 0.0)),
            b("LeftHand", Some(5), v3(0.74, 1.45, 0.0)),
            b("RightArm", Some(2), v3(-0.2, 1.45, 0.0)),
            b("RightForeArm", Some(7), v3(-0.48, 1.45, 0.0)),
            b("RightHand", Some(8), v3(-0.74, 1.45, 0.0)),
            b("LeftUpLeg", Some(0), v3(0.1, 0.95, 0.0)),
            b("LeftLeg", Some(10), v3(0.1, 0.5, 0.0)),
            b("LeftFoot", Some(11), v3(0.1, 0.08, 0.0)),
            b("RightUpLeg", Some(0), v3(-0.1, 0.95, 0.0)),
            b("RightLeg", Some(13), v3(-0.1, 0.5, 0.0)),
            b("RightFoot", Some(14), v3(-0.1, 0.08, 0.0)),
        ];
        Skin { bones, ref_pos: Vec::new(), ref_w: Vec::new(), extra: Default::default() }
    }

    fn key(c: &Clip, bone: &str, i: usize) -> Quat {
        c.tracks.iter().find(|t| t.bone == bone).unwrap().rot[i]
    }

    #[test]
    fn clips_loop_and_move_limbs_the_right_way() {
        let skin = t_rig();
        let clips = human_clips(&skin);
        assert_eq!(clips.iter().map(|c| c.name).collect::<Vec<_>>(), ["Idle", "Walk", "Run"]);
        for c in &clips {
            for t in &c.tracks {
                let (a, b) = (t.rot[0], *t.rot.last().unwrap());
                assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5), "{} {} does not loop", c.name, t.bone);
                assert!(t.rot.iter().all(|q| (q.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-4));
            }
        }
        let walk = &clips[1];
        // quarter cycle: left leg forward (+Z), right leg back, left arm back
        let down = v3(0.0, -1.0, 0.0);
        assert!(rotate(key(walk, "LeftUpLeg", 6), down).z > 0.3);
        assert!(rotate(key(walk, "RightUpLeg", 6), down).z < -0.3);
        // the T-pose arm hangs down in every clip, and swings backward with the left leg forward
        let la = rotate(key(walk, "LeftArm", 6), v3(1.0, 0.0, 0.0));
        assert!(la.y < -0.9 && la.z < 0.0, "left arm {la:?}");
        let idle = rotate(key(&clips[0], "RightArm", 0), v3(-1.0, 0.0, 0.0));
        assert!(idle.y < -0.95, "right arm hangs {idle:?}");
        // the knee only bends backward
        for i in 0..24 {
            assert!(rotate(key(&clips[2], "LeftLeg", i), down).z <= 1e-4);
        }
        // euler round trip
        let q = mul(axis_angle(v3(0.0, 1.0, 0.0), 30.0), axis_angle(v3(1.0, 0.0, 0.0), 20.0));
        let e = to_euler_xyz(q);
        let back = mul(
            axis_angle(v3(0.0, 0.0, 1.0), e.z),
            mul(axis_angle(v3(0.0, 1.0, 0.0), e.y), axis_angle(v3(1.0, 0.0, 0.0), e.x)),
        );
        assert!(
            q.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-4)
                || q.iter().zip(back).all(|(a, b)| (a + b).abs() < 1e-4)
        );
    }
}
