//! Raptor (dromaeosaur): 3.2 m, hip at 0.86 m, long grasping arms with feathers, a stiff tail
//! with a fan, and the raised second toe with its sickle claw.

use super::field::Tag;
use super::hair::{curve, jitter, lock};
use super::parts;
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use super::trex::{Skull, head_of};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

const HIP_Y: f32 = 0.86;

pub(super) fn build(s: &mut Sculpt, sh: &Shape) {
    let up = |y: f32| if y < HIP_Y { y * sh.leg } else { y + HIP_Y * (sh.leg - 1.0) };
    let p = |x: f32, y: f32, z: f32| v3(x, up(y), z);
    let thick = sh.bulk;
    let slim = sh.bulk.sqrt();

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), p(0.0, 0.95, 0.0));
    let spine = s.bone("Spine", Some(hips), p(0.0, 0.92, 0.3));
    let chest = s.bone("Chest", Some(spine), p(0.0, 0.93, 0.58));

    // --- trunk
    let tr = |y: f32, z: f32, w: f32, h: f32| -> Ring { ring(up(y), z, w * thick, h * thick) };
    let pelvis = tr(0.95, 0.0, 0.13, 0.19);
    let belly = tr(0.9, 0.3, 0.155, 0.215);
    let ribs = tr(0.93, 0.6, 0.13, 0.19);
    let base = ring(up(1.02), 0.78, 0.085 * slim, 0.13 * slim);
    s.span(pelvis, belly, 0.05, hips, Tag::Torso);
    s.span(belly, ribs, 0.05, spine, Tag::Torso);
    s.span(ribs, base, 0.05, chest, Tag::Torso);
    s.oval(p(0.0, 0.72, 0.18), v3(0.0, -0.3, 1.0), v3(0.045 * thick, 0.065, 0.1), 0.06, hips, Tag::Torso);
    s.limb(p(0.0, 1.13, 0.08), 0.025, p(0.0, 1.1, 0.55), 0.022, 0.04, spine, Tag::Torso);
    for sx in [1.0f32, -1.0] {
        s.limb(p(sx * 0.055, 1.11, -0.14), 0.033, p(sx * 0.065, 1.1, 0.2), 0.026, 0.03, hips, Tag::Torso);
        s.muscle(
            p(sx * 0.11 * thick, 1.06, 0.5),
            p(sx * 0.13 * thick, 0.86, 0.68),
            0.032,
            0.05,
            0.022,
            chest,
            Tag::Torso,
        );
    }

    // --- neck, carried in an S
    let nb = v3(0.0, up(1.02), 0.78);
    let neck = |y: f32, z: f32| nb + (v3(0.0, up(y), z) - nb) * sh.neck;
    let (mid, top) = (neck(1.25, 0.88), neck(1.4, 1.08));
    let n1 = s.bone("Neck1", Some(chest), nb);
    let n2 = s.bone("Neck2", Some(n1), mid);
    let head = s.bone("Head", Some(n2), top);
    let mid_r = Ring { c: mid, w: 0.056 * slim, h: 0.08 * slim };
    s.span(base, mid_r, 0.035, n1, Tag::Neck);
    s.span(mid_r, Ring { c: top, w: 0.05 * slim, h: 0.062 * slim }, 0.025, n2, Tag::Neck);
    for sx in [1.0f32, -1.0] {
        let shoulder = v3(sx * 0.07 * thick, up(1.04), 0.68);
        s.limb(top + v3(sx * 0.03 * slim, 0.01, -0.02), 0.024 * slim, shoulder, 0.045 * slim, 0.022, n1, Tag::Neck);
    }
    s.fold(nb.lerp(mid, 0.5), mid - nb, 0.12);
    let skull = Skull { wide: 0.72, rough: false, eye: 0.062 };
    head_of(s, sh, Frame::new(top, 10.0, 0.4 * (0.7 + 0.3 * sh.snout), sh.snout * 1.06), head, &skull);

    // --- tail: long, held level by its stiff rear half
    let tail: [(f32, f32, f32, f32); 7] = [
        (0.0, 0.95, 0.13, 0.19),
        (-0.3, 0.95, 0.09, 0.13),
        (-0.65, 0.945, 0.058, 0.08),
        (-1.05, 0.94, 0.038, 0.05),
        (-1.45, 0.94, 0.027, 0.034),
        (-1.82, 0.945, 0.017, 0.022),
        (-2.05, 0.95, 0.004, 0.006),
    ];
    let at = |i: usize| {
        let (z, y, w, h) = tail[i];
        ring(up(0.95) + (y - 0.95) * sh.tail, z * sh.tail, w * slim, h * slim)
    };
    let mut bone = hips;
    for i in 0..6 {
        if i > 0 {
            bone = s.bone(&format!("Tail{i}"), Some(bone), at(i).c);
        }
        s.span(at(i), at(i + 1), 0.02, bone, Tag::Tail);
        s.spine.push((at(i).c, at(i).h, bone));
    }
    let tail1 = s.bones.iter().position(|b| b.name == "Tail1").unwrap_or(hips);
    for sx in [1.0f32, -1.0] {
        let a = p(sx * 0.07 * thick, 0.88, -0.05);
        s.limb(a, 0.075 * thick, v3(sx * 0.02, at(2).c.y - 0.02, -0.66 * sh.tail), 0.025, 0.025, tail1, Tag::Tail);
    }
    tail_fan(s, at(3).c, at(6).c);
    s.spine.reverse();
    s.spine.extend([
        (pelvis.c, pelvis.h, hips),
        (belly.c, belly.h, spine),
        (ribs.c, ribs.h, chest),
        (base.c, base.h, n1),
    ]);

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        leg_of(s, sh, sx, side, hips, &p);
        arm_of(s, sh, sx, side, chest, &p);
    }
}

fn leg_of(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, hips: usize, p: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let q = |x: f32, y: f32, z: f32| p(sx * x, y, z);
    let (hip, knee, ankle, ball) =
        (q(0.12, 0.86, 0.02), q(0.16, 0.57, 0.24), q(0.15, 0.27, -0.05), q(0.155, 0.065, 0.07));
    let thigh = s.bone(&format!("{side}Thigh"), Some(hips), hip);
    let shin = s.bone(&format!("{side}Shin"), Some(thigh), knee);
    let foot = s.bone(&format!("{side}Foot"), Some(shin), ankle);
    let toes = s.bone(&format!("{side}Toes"), Some(foot), ball);
    s.muscle(q(0.115, 1.03, -0.04), knee, 0.066 * t, 0.13 * t, 0.028, thigh, Tag::Leg);
    s.limb(q(0.13, 0.94, 0.14), 0.056 * t, knee, 0.042, 0.02, thigh, Tag::Leg);
    s.limb(q(0.1, 0.9, -0.12), 0.072 * t, q(0.155, 0.53, 0.14), 0.03, 0.018, thigh, Tag::Leg);
    s.oval(knee, knee - ankle, v3(0.043, 0.046, 0.05), 0.014, shin, Tag::Leg);
    s.limb(knee, 0.043, ankle, 0.025, 0.016, shin, Tag::Shank);
    s.muscle(q(0.155, 0.57, 0.15), q(0.15, 0.36, -0.01), 0.04 * t, 0.062 * t, 0.014, shin, Tag::Shank);
    s.limb(q(0.15, 0.42, 0.045), 0.02, q(0.15, 0.285, -0.075), 0.015, 0.014, shin, Tag::Shank);
    // fills the wedge above the knee, else one could see through between the hamstrings
    s.limb(q(0.132, 0.76, 0.04), 0.05 * t, q(0.157, 0.57, 0.19), 0.034, 0.022, thigh, Tag::Leg);
    s.oval(q(0.15, 0.272, -0.058), ankle - ball, v3(0.03, 0.034, 0.042), 0.012, foot, Tag::Shank);
    s.limb(ankle, 0.028, ball, 0.028, 0.016, foot, Tag::Foot);
    // the furrows between the thigh's bellies and along the calf
    let out = v3(sx, 0.0, 0.0);
    let furrows: [(&[(f32, f32)], usize, Tag); 3] = [
        (&[(0.99, 0.01), (0.86, 0.06), (0.72, 0.14), (0.63, 0.19)], thigh, Tag::Leg),
        (&[(0.96, -0.1), (0.82, -0.04), (0.69, 0.05), (0.6, 0.13)], thigh, Tag::Leg),
        (&[(0.52, 0.13), (0.43, 0.06), (0.34, 0.0)], shin, Tag::Shank),
    ];
    for (path, bone, tag) in furrows {
        let path: Vec<V3> = path.iter().map(|&(y, z)| q(0.13, y, z)).collect();
        s.groove(&path, out, 0.022, 0.009, bone, tag);
    }
    s.fold(knee, ankle - knee, 0.07);
    s.fold(ankle, ball - ankle, 0.05);
    s.oval(q(0.155, 0.042, 0.075), v3(0.0, 0.0, 1.0), v3(0.034, 0.03, 0.048), 0.016, toes, Tag::Pad);
    // the two walking toes
    for (mx, mz, tx, tz) in [(0.155, 0.17, 0.158, 0.25), (0.2, 0.14, 0.245, 0.2)] {
        let (m, tip) = (q(mx, 0.033, mz), q(tx, 0.022, tz));
        s.limb(ball.lerp(m, 0.15), 0.025, m, 0.019, 0.007, toes, Tag::Foot);
        s.limb(m, 0.02, tip, 0.014, 0.004, toes, Tag::Foot);
        for (a, b, r) in [(ball, m, 0.018f32), (m, tip, 0.015)] {
            let c = a.lerp(b, 0.6);
            s.oval(v3(c.x, r, c.z), b - a, v3(r, r * 0.9, r * 2.0), 0.004, toes, Tag::Pad);
        }
        let dir = v3(tip.x - m.x, 0.0, tip.z - m.z).norm();
        let end = v3(tip.x, 0.0, tip.z) + dir * 0.05;
        s.shell("claws", parts::claw(tip, dir + v3(0.0, 0.1, 0.0), end, 0.014), Paint::Claw, Some(toes));
    }
    // the second toe carries the sickle claw clear of the ground
    let (m, tip) = (q(0.108, 0.082, 0.13), q(0.102, 0.11, 0.165));
    s.limb(ball, 0.024, m, 0.022, 0.008, toes, Tag::Foot);
    s.limb(m, 0.022, tip, 0.019, 0.006, toes, Tag::Foot);
    let sickle = parts::claw(tip, v3(0.0, 0.7, 0.7), q(0.098, 0.066, 0.25), 0.025);
    s.shell("claws", sickle, Paint::Claw, Some(toes));
    s.focus(q(0.155, 0.07, 0.16), 0.16, 2.5);
}

fn arm_of(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, chest: usize, p: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let w = sh.bulk - 1.0;
    let q = |x: f32, y: f32, z: f32| p(sx * (x + 0.1 * w), y, z);
    let (shoulder, elbow, wrist, knuckle) =
        (q(0.13, 0.86, 0.66), q(0.21, 0.67, 0.52), q(0.19, 0.7, 0.8), q(0.185, 0.66, 0.89));
    let upper = s.bone(&format!("{side}UpperArm"), Some(chest), shoulder);
    let fore = s.bone(&format!("{side}Forearm"), Some(upper), elbow);
    let hand = s.bone(&format!("{side}Hand"), Some(fore), wrist);
    let fingers = s.bone(&format!("{side}Fingers"), Some(hand), knuckle);
    s.limb(shoulder, 0.045 * t, elbow, 0.024, 0.016, upper, Tag::Leg);
    s.muscle(q(0.155, 0.85, 0.66), q(0.21, 0.71, 0.56), 0.022, 0.033 * t, 0.009, upper, Tag::Leg);
    s.limb(elbow, 0.027, wrist, 0.017, 0.009, fore, Tag::Leg);
    s.muscle(q(0.208, 0.675, 0.57), q(0.196, 0.69, 0.7), 0.021, 0.027, 0.008, fore, Tag::Leg);
    s.limb(wrist, 0.019, knuckle, 0.016, 0.006, hand, Tag::Foot);
    s.fold(elbow, wrist - elbow, 0.035);
    for (x, y, z) in [(0.2f32, 0.6f32, 1.0f32), (0.165, 0.585, 0.975), (0.215, 0.625, 0.965)] {
        let tip = q(x, y, z);
        s.limb(knuckle, 0.011, tip, 0.008, 0.003, fingers, Tag::Foot);
        s.shell(
            "claws",
            parts::claw(tip, tip - knuckle, tip + v3(0.0, -0.045, 0.028), 0.008),
            Paint::Claw,
            Some(fingers),
        );
    }
    // flight-less wing: long feathers hang back from the forearm and the hand
    let mut arm = Mesh::default();
    let mut tips = Mesh::default();
    let back = v3(sx * 0.015, -0.05, -0.2);
    for i in 0..9 {
        let f = i as f32 / 8.0;
        let root = elbow.lerp(wrist, f) + v3(sx * 0.012, -0.004, 0.0);
        let end = root + back * (0.75 + 0.45 * f) + v3(0.0, 0.012 * jitter(i, 21), 0.0);
        arm.append(&lock(&curve(root, root + v3(sx * 0.02, -0.01, -0.09), end, 5), 0.03, v3(0.0, 1.0, 0.0)));
    }
    for i in 0..4 {
        let root = wrist.lerp(knuckle, i as f32 / 3.0) + v3(sx * 0.012, 0.0, 0.0);
        let end = root + back * 1.15 + v3(sx * 0.008, -0.01 * i as f32, 0.0);
        tips.append(&lock(&curve(root, root + v3(sx * 0.02, 0.0, -0.1), end, 5), 0.026, v3(0.0, 1.0, 0.0)));
    }
    s.shell("feathers", arm, Paint::Mane, Some(fore));
    s.shell("feathers", tips, Paint::Mane, Some(hand));
    s.focus(q(0.19, 0.65, 0.9), 0.1, 2.0);
}

/// Stiff feathers to both sides of the tail's rear half.
fn tail_fan(s: &mut Sculpt, from: V3, to: V3) {
    let Some(&(_, _, bone)) = s.spine.last() else { return };
    let mut m = Mesh::default();
    for sx in [1.0f32, -1.0] {
        for i in 0..8 {
            let f = i as f32 / 7.0;
            let root = from.lerp(to, f) + v3(sx * 0.01, 0.0, 0.0);
            let out = v3(sx * (0.06 + 0.07 * f), 0.006 * jitter(i, 22), -0.16 - 0.08 * f);
            let mid = root + v3(sx * (0.05 + 0.04 * f), 0.004, -0.06);
            m.append(&lock(&curve(root, mid, root + out, 5), 0.032, v3(0.0, 0.0, 1.0)));
        }
    }
    s.shell("feathers", m, Paint::Mane, Some(bone));
}
