//! Long-necked sauropod: 21 m, columns for legs, elephant-like feet with nails, a thumb claw in
//! front, a small head with its high nose arch, a neck of muscle bands and a whip of a tail.

use super::field::{Prim, Tag};
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use crate::math::{V3, v3};

/// Height below which `leg=` stretches.
const BELLY_Y: f32 = 3.2;

pub(super) fn build(s: &mut Sculpt, sh: &Shape) {
    let up = |y: f32| if y < BELLY_Y { y * sh.leg } else { y + BELLY_Y * (sh.leg - 1.0) };
    let p = |x: f32, y: f32, z: f32| v3(x, up(y), z);
    let thick = sh.bulk;
    let slim = sh.bulk.sqrt();

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), p(0.0, 4.25, 0.0));
    let spine = s.bone("Spine", Some(hips), p(0.0, 4.15, 1.4));
    let chest = s.bone("Chest", Some(spine), p(0.0, 4.4, 2.9));

    // --- trunk, higher at the shoulders than at the hip
    let tr = |y: f32, z: f32, w: f32, h: f32| -> Ring { ring(up(y), z, w * thick, h * thick) };
    let pelvis = tr(4.1, 0.0, 0.95, 1.05);
    let belly = tr(3.85, 1.5, 1.22, 1.3);
    let ribs = tr(4.3, 3.0, 1.02, 1.33);
    let base = ring(up(4.95), 3.95, 0.66 * slim, 0.95 * slim);
    s.span(pelvis, belly, 0.4, hips, Tag::Torso);
    s.span(belly, ribs, 0.4, spine, Tag::Torso);
    s.span(ribs, base, 0.4, chest, Tag::Torso);
    s.oval(p(0.0, 3.5, 1.6), v3(0.0, 0.0, 1.0), v3(1.18 * thick, 1.02 * thick, 1.5), 0.4, spine, Tag::Torso);
    s.limb(p(0.0, 5.08, -0.1), 0.2, p(0.0, 5.4, 2.9), 0.2, 0.32, spine, Tag::Torso);
    for sx in [1.0f32, -1.0] {
        s.limb(p(sx * 0.6, 4.95, -0.65), 0.2, p(sx * 0.55, 4.95, 0.7), 0.18, 0.24, hips, Tag::Torso);
        s.muscle(p(sx * 0.82 * thick, 5.1, 2.5), p(sx * 1.02 * thick, 3.8, 3.55), 0.24, 0.46, 0.2, chest, Tag::Torso);
    }

    // --- neck: five links on a gentle curve
    let nb = base.c;
    let at = |y: f32, z: f32| nb + (v3(0.0, up(y), z) - nb) * sh.neck;
    let line = [
        (nb, 0.66f32, 0.95f32),
        (at(5.85, 4.95), 0.47, 0.68),
        (at(6.95, 5.9), 0.37, 0.52),
        (at(8.05, 6.75), 0.3, 0.41),
        (at(9.0, 7.6), 0.25, 0.33),
        (at(9.65, 8.5), 0.22, 0.27),
    ];
    let mut bone = chest;
    let mut prev = chest;
    for i in 0..5 {
        bone = s.bone(&format!("Neck{}", i + 1), Some(bone), line[i].0);
        let r = |k: usize| Ring { c: line[k].0, w: line[k].1 * slim, h: line[k].2 * slim };
        s.span(r(i), r(i + 1), 0.16, bone, Tag::Neck);
        if i > 0 {
            s.fold(line[i].0, line[i + 1].0 - line[i].0, line[i].2 * slim * 1.15);
        }
        // long muscle band under each link
        for sx in [1.0f32, -1.0] {
            let low = |k: usize| line[k].0 + v3(sx * 0.5 * line[k].1 * slim, -0.55 * line[k].2 * slim, 0.0);
            s.limb(low(i), 0.34 * line[i].2 * slim, low(i + 1), 0.34 * line[i + 1].2 * slim, 0.14, bone, Tag::Neck);
        }
        prev = bone;
    }
    let top = line[5].0;
    let head = s.bone("Head", Some(prev), top);
    head_of(s, sh, Frame::new(top, 28.0, 1.05 * (0.75 + 0.25 * sh.snout), sh.snout), head);

    // --- tail
    let tail: [(f32, f32, f32, f32); 9] = [
        (0.0, 4.15, 0.95, 1.05),
        (-1.3, 4.0, 0.62, 0.82),
        (-2.7, 3.65, 0.45, 0.6),
        (-4.2, 3.2, 0.33, 0.43),
        (-5.7, 2.75, 0.24, 0.3),
        (-7.2, 2.4, 0.16, 0.2),
        (-8.7, 2.15, 0.1, 0.12),
        (-10.2, 2.05, 0.055, 0.065),
        (-11.6, 2.1, 0.012, 0.015),
    ];
    let ta = |i: usize| {
        let (z, y, w, h) = tail[i];
        ring(up(4.15) + (y - 4.15) * sh.tail, z * sh.tail, w * slim, h * slim)
    };
    let mut bone = hips;
    for i in 0..8 {
        if i > 0 {
            bone = s.bone(&format!("Tail{i}"), Some(bone), ta(i).c);
        }
        s.span(ta(i), ta(i + 1), 0.15, bone, Tag::Tail);
        s.spine.push((ta(i).c, ta(i).h, bone));
    }
    let tail1 = s.bones.iter().position(|b| b.name == "Tail1").unwrap_or(hips);
    for sx in [1.0f32, -1.0] {
        let a = p(sx * 0.55 * thick, 3.7, -0.2);
        s.limb(a, 0.55 * thick, v3(sx * 0.15, ta(2).c.y - 0.15, -3.4 * sh.tail), 0.16, 0.2, tail1, Tag::Tail);
    }
    s.spine.reverse();
    s.spine.extend([(pelvis.c, pelvis.h, hips), (belly.c, belly.h, spine), (ribs.c, ribs.h, chest)]);
    s.spine.extend(line.iter().take(5).map(|l| (l.0, l.2 * slim, head)));

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let q = |x: f32, y: f32, z: f32| p(sx * x, y, z);
        hind_leg(s, sh, sx, side, hips, &q);
        front_leg(s, sh, sx, side, chest, &q);
    }
}

/// A round flat-soled foot with a row of nails.
pub(super) fn foot_of(s: &mut Sculpt, sx: f32, c: V3, r: f32, nails: usize, bone: usize) {
    let ground = v3(c.x, 0.0, c.z);
    s.limb(
        v3(c.x, 0.55 * r + c.y * 0.3, c.z - 0.1 * r),
        0.82 * r,
        ground + v3(0.0, 0.3 * r, 0.08 * r),
        r,
        0.12,
        bone,
        Tag::Foot,
    );
    s.oval(
        ground + v3(0.0, 0.18 * r, -0.35 * r),
        v3(0.0, 0.0, 1.0),
        v3(0.8 * r, 0.3 * r, 0.8 * r),
        0.1,
        bone,
        Tag::Pad,
    );
    s.cut(Prim::oval(v3(c.x, -1.0, c.z), v3(0.0, 0.0, 1.0), v3(3.0 * r, 1.0, 3.0 * r), 0.02, bone, Tag::Pad));
    for i in 0..nails {
        let a = ((i as f32 - (nails as f32 - 1.0) * 0.5) * 34.0 + 6.0 * sx).to_radians();
        let dir = v3(a.sin(), 0.0, a.cos());
        let at = ground + dir * (0.95 * r) + v3(0.0, 0.2 * r, 0.08 * r);
        let tip = ground + dir * (1.22 * r) + v3(0.0, 0.03 * r, 0.08 * r);
        s.shell("claws", parts::claw(at, dir + v3(0.0, -0.15, 0.0), tip, 0.17 * r), Paint::Claw, Some(bone));
    }
}

fn hind_leg(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, hips: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let (hip, knee, ankle, ball) = (q(0.9, 3.75, 0.0), q(1.0, 2.15, 0.35), q(0.98, 0.8, -0.08), q(0.98, 0.28, 0.08));
    let thigh = s.bone(&format!("{side}Thigh"), Some(hips), hip);
    let shin = s.bone(&format!("{side}Shin"), Some(thigh), knee);
    let foot = s.bone(&format!("{side}Foot"), Some(shin), ankle);
    let toes = s.bone(&format!("{side}Toes"), Some(foot), ball);
    s.muscle(q(0.85, 4.65, -0.15), knee, 0.52 * t, 0.75 * t, 0.25, thigh, Tag::Leg);
    s.limb(q(0.95, 4.1, 0.55), 0.38 * t, knee, 0.36, 0.2, thigh, Tag::Leg);
    s.limb(q(0.75, 4.0, -0.7), 0.45 * t, q(0.98, 2.1, 0.0), 0.26, 0.18, thigh, Tag::Leg);
    s.oval(knee, knee - ankle, v3(0.38, 0.42, 0.42), 0.13, shin, Tag::Leg);
    s.limb(knee, 0.4 * t, ankle, 0.3, 0.14, shin, Tag::Shank);
    s.muscle(q(0.98, 2.15, -0.02), q(0.98, 1.15, -0.14), 0.3 * t, 0.34 * t, 0.1, shin, Tag::Shank);
    s.limb(ankle, 0.34, ball, 0.38, 0.12, foot, Tag::Foot);
    s.fold(knee, ankle - knee, 0.6);
    s.fold(ankle, ball - ankle, 0.45);
    foot_of(s, sx, ball, 0.5 * t, 3, toes);
    s.focus(q(0.98, 0.25, 0.35), 0.75, 2.0);
}

fn front_leg(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, chest: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let (shoulder, elbow, wrist, knuckle) =
        (q(1.05, 3.85, 3.45), q(1.12, 2.45, 3.1), q(1.05, 1.0, 3.35), q(1.05, 0.28, 3.42));
    let upper = s.bone(&format!("{side}UpperArm"), Some(chest), shoulder);
    let fore = s.bone(&format!("{side}Forearm"), Some(upper), elbow);
    let hand = s.bone(&format!("{side}Hand"), Some(fore), wrist);
    let fingers = s.bone(&format!("{side}Fingers"), Some(hand), knuckle);
    s.muscle(q(0.9, 4.75, 3.1), elbow, 0.38 * t, 0.56 * t, 0.2, upper, Tag::Leg);
    s.limb(shoulder, 0.47 * t, elbow, 0.34, 0.2, upper, Tag::Leg);
    s.oval(q(1.12, 2.55, 2.85), v3(0.0, -0.5, 1.0), v3(0.2, 0.26, 0.3), 0.14, fore, Tag::Leg);
    s.limb(elbow, 0.35 * t, wrist, 0.26, 0.12, fore, Tag::Shank);
    s.muscle(q(1.14, 2.4, 3.22), q(1.07, 1.4, 3.35), 0.22 * t, 0.26 * t, 0.09, fore, Tag::Shank);
    s.limb(wrist, 0.28, knuckle, 0.31, 0.1, hand, Tag::Foot);
    s.fold(elbow, wrist - elbow, 0.5);
    s.fold(wrist, knuckle - wrist, 0.4);
    foot_of(s, sx, knuckle, 0.42 * t, 0, fingers);
    // the single big thumb claw on the inner side
    let base = knuckle + v3(-sx * 0.34 * t, 0.06, 0.2);
    let tip = base + v3(-sx * 0.2, -0.22, 0.36);
    s.shell(
        "claws",
        parts::claw(base, v3(-sx * 0.5, 0.2, 0.8), v3(tip.x, 0.04, tip.z), 0.1),
        Paint::Claw,
        Some(fingers),
    );
    s.focus(q(1.05, 0.25, 3.6), 0.65, 2.0);
}

fn head_of(s: &mut Sculpt, sh: &Shape, h: Frame, head: usize) {
    let l = h.len;
    let jaw_t = sh.jaw.clamp(0.4, 1.6);
    s.head = Some((h, head));
    let section = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l, h: hh * l };
    s.oval(h.p(0.2, 0.02, 0.0), h.f, v3(0.19 * l, 0.19 * l, 0.23 * l), 0.06 * l, head, Tag::Head);
    s.span(section(0.2, 0.0, 0.18, 0.17), section(0.62, -0.035, 0.15, 0.115), 0.06 * l, head, Tag::Snout);
    s.span(section(0.62, -0.035, 0.15, 0.115), section(0.9, -0.045, 0.17, 0.095), 0.05 * l, head, Tag::Snout);
    // the arch of the nose stands high in front of the eyes
    s.limb(h.p(0.28, 0.17, 0.0), h.d(0.075), h.p(0.52, 0.19, 0.0), h.d(0.07), 0.07 * l, head, Tag::Head);
    s.limb(h.p(0.52, 0.19, 0.0), h.d(0.07), h.p(0.76, 0.03, 0.0), h.d(0.05), 0.07 * l, head, Tag::Snout);
    for sx in [1.0f32, -1.0] {
        s.limb(
            h.p(0.22, 0.13, sx * 0.145),
            h.d(0.05),
            h.p(0.44, 0.1, sx * 0.13),
            h.d(0.038),
            0.03 * l,
            head,
            Tag::Head,
        );
        s.oval(h.p(0.16, -0.1, sx * 0.1), h.f, v3(0.09 * l, 0.11 * l, 0.14 * l), 0.04 * l, head, Tag::Head);
    }
    let hinge = h.p(0.14, -0.13, 0.0);
    let jaw = s.bone("Jaw", Some(head), hinge);
    let js = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l * jaw_t, h: hh * l * jaw_t };
    s.span(js(0.18, -0.16, 0.14, 0.07), js(0.6, -0.175, 0.12, 0.055), 0.015 * l, jaw, Tag::Jaw);
    s.span(js(0.6, -0.175, 0.12, 0.055), js(0.88, -0.155, 0.14, 0.045), 0.015 * l, jaw, Tag::Jaw);
    for sx in [1.0f32, -1.0] {
        // lips along the mouth, parted by a shallow groove
        let line = [(0.3, -0.115, 0.155), (0.62, -0.13, 0.142), (0.86, -0.125, 0.15), (0.98, -0.115, 0.02)];
        for w in line.windows(2) {
            let (a, b) = (h.p(w[0].0, w[0].1, sx * w[0].2), h.p(w[1].0, w[1].1, sx * w[1].2));
            s.cut(Prim::cone(a, b, h.d(0.022), h.d(0.02), 0.6, 0.026 * l, head, Tag::Lip));
        }
    }
    if sh.jaw > 0.05 {
        // short peg teeth at the front of the mouth
        let pegs = [[0.7, -0.105, 0.138], [0.84, -0.105, 0.148], [0.94, -0.1, 0.09], [0.975, -0.098, 0.02]];
        parts::teeth(s, &h, &pegs, 7, -0.05, head);
    }
    parts::eyes(s, &h, 0.3, 0.055, h.d(0.052), Pupil::Round, head);
    for sx in [1.0f32, -1.0] {
        let dir = v3(sx, 0.55, 0.25).norm();
        if let Some(at) = s.hit(h.p(0.74, 0.0, 0.0), dir, l) {
            s.cut(Prim::oval(at + dir * h.d(0.03), h.f, v3(0.055 * l, 0.055 * l, 0.09 * l), 0.06 * l, head, Tag::Nose));
        }
    }
    s.focus(h.p(0.5, -0.02, 0.0), 0.75 * l, 8.0);
}
