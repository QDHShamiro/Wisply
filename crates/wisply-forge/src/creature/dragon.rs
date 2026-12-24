//! Dragon: a heavy four-legged body with a deep chest, a long neck with a horned head, clawed
//! feet, a long tail ending in a blade and a pair of bat-like wings.

use super::field::Tag;
use super::parts;
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use super::trex::{Skull, head_of};
use super::wing;
use crate::math::{V3, v3};

const BELLY_Y: f32 = 1.55;

pub(super) fn build(s: &mut Sculpt, sh: &Shape) {
    let up = |y: f32| if y < BELLY_Y { y * sh.leg } else { y + BELLY_Y * (sh.leg - 1.0) };
    let p = |x: f32, y: f32, z: f32| v3(x, up(y), z);
    let thick = sh.bulk;
    let slim = sh.bulk.sqrt();

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), p(0.0, 2.05, 0.0));
    let spine = s.bone("Spine", Some(hips), p(0.0, 2.0, 0.8));
    let chest = s.bone("Chest", Some(spine), p(0.0, 2.15, 1.55));

    // --- trunk: deep keel for the flight muscles, narrow waist
    let tr = |y: f32, z: f32, w: f32, h: f32| -> Ring { ring(up(y), z, w * thick, h * thick) };
    let pelvis = tr(2.0, 0.0, 0.46, 0.55);
    let waist = tr(1.95, 0.75, 0.44, 0.52);
    let ribs = tr(2.0, 1.6, 0.62, 0.76);
    let base = ring(up(2.3), 2.3, 0.37 * slim, 0.5 * slim);
    s.span(pelvis, waist, 0.18, hips, Tag::Torso);
    s.span(waist, ribs, 0.18, spine, Tag::Torso);
    s.span(ribs, base, 0.18, chest, Tag::Torso);
    s.oval(p(0.0, 1.6, 1.75), v3(0.0, 0.25, 1.0), v3(0.34 * thick, 0.5 * thick, 0.72), 0.2, chest, Tag::Torso);
    for sx in [1.0f32, -1.0] {
        // breast muscle, flight muscle at the wing root, hip bone
        s.muscle(p(sx * 0.3 * thick, 1.75, 1.3), p(sx * 0.36 * thick, 1.95, 2.3), 0.22, 0.27, 0.07, chest, Tag::Torso);
        s.muscle(p(sx * 0.3, 2.65, 1.75), p(sx * 0.5, 2.35, 0.95), 0.2, 0.17, 0.09, chest, Tag::Torso);
        s.limb(p(sx * 0.24, 2.46, -0.3), 0.13, p(sx * 0.22, 2.4, 0.55), 0.09, 0.1, hips, Tag::Torso);
    }

    // --- neck in an S
    let nb = base.c;
    let at = |y: f32, z: f32| nb + (v3(0.0, up(y), z) - nb) * sh.neck;
    let line = [
        (nb, 0.37f32, 0.5f32),
        (at(2.85, 2.85), 0.27, 0.36),
        (at(3.45, 3.05), 0.22, 0.28),
        (at(3.95, 3.35), 0.2, 0.24),
        (at(4.15, 3.85), 0.2, 0.23),
    ];
    let mut bone = chest;
    for i in 0..4 {
        bone = s.bone(&format!("Neck{}", i + 1), Some(bone), line[i].0);
        let r = |k: usize| Ring { c: line[k].0, w: line[k].1 * slim, h: line[k].2 * slim };
        s.span(r(i), r(i + 1), 0.1, bone, Tag::Neck);
        if i > 0 {
            s.fold(line[i].0, line[i + 1].0 - line[i].0, line[i].2 * slim * 1.15);
        }
    }
    let top = line[4].0;
    let head = s.bone("Head", Some(bone), top);
    let skull = Skull { wide: 0.92, rough: true, eye: 0.05 };
    head_of(s, sh, Frame::new(top, 14.0, 1.15 * (0.7 + 0.3 * sh.snout), sh.snout), head, &skull);
    let Some((h, _)) = s.head else { return };
    for sx in [1.0f32, -1.0] {
        // a fan of cheek spikes
        for (i, (u, v)) in [(0.16f32, -0.12f32), (0.1, -0.05), (0.07, 0.04)].into_iter().enumerate() {
            let a = h.p(u, v, sx * 0.12);
            let tip = a + (v3(sx * 0.35, 0.0, 0.0) - h.f + h.u * (0.1 * i as f32)).norm() * h.d(0.34);
            s.shell(
                "horns",
                parts::thorn(a, a.lerp(tip, 0.5) + h.u * h.d(0.03), tip, h.d(0.035), 6, 4),
                Paint::Horn,
                Some(head),
            );
        }
    }

    // --- tail with a flat blade at the end
    let tail: [(f32, f32, f32, f32); 9] = [
        (0.0, 2.0, 0.46, 0.55),
        (-0.7, 1.92, 0.31, 0.39),
        (-1.45, 1.75, 0.23, 0.29),
        (-2.25, 1.52, 0.17, 0.21),
        (-3.05, 1.3, 0.125, 0.15),
        (-3.85, 1.14, 0.092, 0.11),
        (-4.6, 1.07, 0.066, 0.078),
        (-5.3, 1.1, 0.045, 0.052),
        (-5.85, 1.18, 0.03, 0.034),
    ];
    let ta = |i: usize| {
        let (z, y, w, h) = tail[i];
        ring(up(2.0) + (y - 2.0) * sh.tail, z * sh.tail, w * slim, h * slim)
    };
    let mut bone = hips;
    for i in 0..8 {
        if i > 0 {
            bone = s.bone(&format!("Tail{i}"), Some(bone), ta(i).c);
        }
        s.span(ta(i), ta(i + 1), 0.07, bone, Tag::Tail);
        s.spine.push((ta(i).c, ta(i).h, bone));
    }
    blade(s, ta(8).c, ta(8).c - ta(7).c, bone);
    let tail1 = s.bones.iter().position(|b| b.name == "Tail1").unwrap_or(hips);
    for sx in [1.0f32, -1.0] {
        let a = p(sx * 0.26 * thick, 1.8, -0.1);
        s.limb(a, 0.27 * thick, v3(sx * 0.07, ta(2).c.y - 0.06, -1.6 * sh.tail), 0.08, 0.09, tail1, Tag::Tail);
    }
    s.spine.reverse();
    s.spine.extend([(pelvis.c, pelvis.h, hips), (waist.c, waist.h, spine), (ribs.c, ribs.h, chest)]);
    s.spine.extend(line.iter().take(4).map(|l| (l.0, l.2 * slim, head)));

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let q = |x: f32, y: f32, z: f32| p(sx * x, y, z);
        hind_leg(s, sh, sx, side, hips, &q);
        if !sh.wyvern {
            front_leg(s, sh, sx, side, chest, &q);
        }
    }
    wing::build(s, chest, sh.wings);
}

/// The flat spear point of the tail.
fn blade(s: &mut Sculpt, end: V3, dir: V3, bone: usize) {
    let d = dir.norm();
    let path: Vec<(V3, f32, f32)> = [(-0.12f32, 0.03f32), (0.12, 0.2), (0.3, 0.17), (0.58, 0.08), (0.82, 0.004)]
        .map(|(t, w)| (end + d * t, w, w * 0.12 + 0.006))
        .to_vec();
    s.shell("spikes", parts::tube(&path, 6, Some(v3(1.0, 0.0, 0.0))), Paint::Mark, Some(bone));
}

/// Three clawed toes in front of the ball of a foot.
fn toes_of(s: &mut Sculpt, sx: f32, ball: V3, size: f32, bone: usize) {
    s.oval(
        v3(ball.x, 0.12 * size, ball.z - 0.02),
        v3(0.0, 0.0, 1.0),
        v3(0.16 * size, 0.11 * size, 0.2 * size),
        0.06,
        bone,
        Tag::Pad,
    );
    for (dx, dz, tx, tz) in [(0.0f32, 0.3f32, 0.0f32, 0.55f32), (0.19, 0.22, 0.34, 0.4), (-0.17, 0.23, -0.28, 0.42)] {
        let m = v3(ball.x + sx * dx * size, 0.12 * size, ball.z + dz * size);
        let tip = v3(ball.x + sx * tx * size, 0.085 * size, ball.z + tz * size);
        s.limb(ball, 0.095 * size, m, 0.078 * size, 0.04, bone, Tag::Foot);
        s.limb(m, 0.082 * size, tip, 0.056 * size, 0.018, bone, Tag::Foot);
        let dir = v3(tip.x - m.x, 0.0, tip.z - m.z).norm();
        let end = v3(tip.x, 0.0, tip.z) + dir * (0.2 * size);
        s.shell("claws", parts::claw(tip, dir + v3(0.0, 0.25, 0.0), end, 0.055 * size), Paint::Claw, Some(bone));
    }
}

fn hind_leg(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, hips: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let (hip, knee, ankle, ball) = (q(0.45, 1.85, 0.05), q(0.68, 1.18, 0.6), q(0.64, 0.62, -0.12), q(0.66, 0.17, 0.15));
    let thigh = s.bone(&format!("{side}Thigh"), Some(hips), hip);
    let shin = s.bone(&format!("{side}Shin"), Some(thigh), knee);
    let foot = s.bone(&format!("{side}Foot"), Some(shin), ankle);
    let toes = s.bone(&format!("{side}Toes"), Some(foot), ball);
    s.muscle(q(0.45, 2.3, -0.18), knee, 0.22 * t, 0.42 * t, 0.1, thigh, Tag::Leg);
    s.limb(q(0.5, 1.95, 0.4), 0.18 * t, knee, 0.14, 0.07, thigh, Tag::Leg);
    s.limb(q(0.42, 1.85, -0.35), 0.24 * t, q(0.65, 1.05, 0.28), 0.1, 0.06, thigh, Tag::Leg);
    s.oval(knee, knee - ankle, v3(0.15, 0.16, 0.18), 0.05, shin, Tag::Leg);
    s.limb(knee, 0.15, ankle, 0.085, 0.055, shin, Tag::Shank);
    s.muscle(q(0.67, 1.2, 0.34), q(0.64, 0.78, -0.08), 0.13 * t, 0.2 * t, 0.045, shin, Tag::Shank);
    s.limb(q(0.64, 0.9, -0.1), 0.06, q(0.64, 0.64, -0.27), 0.045, 0.04, shin, Tag::Shank);
    s.oval(q(0.64, 0.62, -0.16), ankle - ball, v3(0.1, 0.11, 0.14), 0.04, foot, Tag::Shank);
    s.limb(ankle, 0.1, ball, 0.11, 0.05, foot, Tag::Foot);
    s.fold(knee, ankle - knee, 0.22);
    s.fold(ankle, ball - ankle, 0.17);
    toes_of(s, sx, ball, t, toes);
    s.focus(q(0.66, 0.15, 0.4), 0.45, 2.0);
}

fn front_leg(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, chest: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let (shoulder, elbow, wrist, ball) =
        (q(0.55, 1.88, 1.85), q(0.74, 1.08, 1.5), q(0.68, 0.45, 1.8), q(0.68, 0.16, 1.98));
    let upper = s.bone(&format!("{side}UpperArm"), Some(chest), shoulder);
    let fore = s.bone(&format!("{side}Forearm"), Some(upper), elbow);
    let hand = s.bone(&format!("{side}Hand"), Some(fore), wrist);
    let fingers = s.bone(&format!("{side}Fingers"), Some(hand), ball);
    s.muscle(q(0.46, 2.35, 1.6), elbow, 0.2 * t, 0.32 * t, 0.08, upper, Tag::Leg);
    s.limb(shoulder, 0.24 * t, elbow, 0.13, 0.07, upper, Tag::Leg);
    s.oval(q(0.75, 1.1, 1.38), v3(0.0, -0.5, 1.0), v3(0.085, 0.11, 0.14), 0.045, fore, Tag::Leg);
    s.limb(elbow, 0.14, wrist, 0.085, 0.045, fore, Tag::Shank);
    s.muscle(q(0.75, 1.1, 1.58), q(0.69, 0.62, 1.78), 0.1 * t, 0.12 * t, 0.04, fore, Tag::Shank);
    s.limb(wrist, 0.095, ball, 0.11, 0.035, hand, Tag::Foot);
    s.fold(elbow, wrist - elbow, 0.2);
    s.fold(wrist, ball - wrist, 0.15);
    toes_of(s, sx, ball, 0.9 * t, fingers);
    s.focus(q(0.68, 0.15, 2.2), 0.42, 2.0);
}
