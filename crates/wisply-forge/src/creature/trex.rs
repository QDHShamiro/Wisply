//! Tyrannosaurus: a deep-chested, two-legged hunter, 11.7 m, hip at 2.85 m. Muscles and bone
//! edges are separate volumes so they show as relief under the skin.

use super::field::{Prim, Tag};
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use crate::math::{V3, v3};

const HIP_Y: f32 = 2.85;

pub(super) fn build(s: &mut Sculpt, sh: &Shape) {
    // `leg=` stretches everything below the hip and lifts the rest
    let up = |y: f32| if y < HIP_Y { y * sh.leg } else { y + HIP_Y * (sh.leg - 1.0) };
    let p = |x: f32, y: f32, z: f32| v3(x, up(y), z);
    let thick = sh.bulk;
    let slim = sh.bulk.sqrt();

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), p(0.0, 3.2, 0.0));
    let spine = s.bone("Spine", Some(hips), p(0.0, 3.05, 1.0));
    let chest = s.bone("Chest", Some(spine), p(0.0, 3.1, 2.0));

    // --- trunk
    let tr = |y: f32, z: f32, w: f32, h: f32| -> Ring { ring(up(y), z, w * thick, h * thick) };
    let pelvis = tr(3.2, 0.0, 0.6, 0.8);
    let belly = tr(3.0, 1.0, 0.7, 0.88);
    let ribs = tr(3.05, 2.0, 0.62, 0.8);
    let base = ring(up(3.36), 2.6, 0.46 * slim, 0.62 * slim);
    s.span(pelvis, belly, 0.2, hips, Tag::Torso);
    s.span(belly, ribs, 0.2, spine, Tag::Torso);
    s.span(ribs, base, 0.2, chest, Tag::Torso);
    s.oval(p(0.0, 2.72, 1.25), v3(0.0, 0.0, 1.0), v3(0.6 * thick, 0.68 * thick, 1.05), 0.2, spine, Tag::Torso);
    // the pubic bone's boot shows under the belly in front of the legs
    s.oval(p(0.0, 2.25, 0.55), v3(0.0, -0.3, 1.0), v3(0.17 * thick, 0.28, 0.36), 0.22, hips, Tag::Torso);
    s.limb(p(0.0, 3.93, 0.3), 0.11, p(0.0, 3.8, 1.8), 0.1, 0.16, spine, Tag::Torso);
    for sx in [1.0f32, -1.0] {
        // hip crest and shoulder blade are bone edges under the skin
        s.limb(p(sx * 0.21, 3.76, -0.5), 0.11, p(sx * 0.25, 3.83, 0.78), 0.11, 0.12, hips, Tag::Torso);
        s.muscle(p(sx * 0.44 * thick, 3.5, 1.62), p(sx * 0.55 * thick, 2.7, 2.22), 0.12, 0.2, 0.09, chest, Tag::Torso);
        s.limb(p(sx * 0.46 * thick, 2.62, 2.22), 0.21, p(sx * 0.5 * thick, 2.5, 2.34), 0.15, 0.1, chest, Tag::Torso);
    }

    // --- neck: `neck=` stretches it from its base
    let nb = v3(0.0, up(3.36), 2.6);
    let neck = |y: f32, z: f32| nb + (v3(0.0, up(y), z) - nb) * sh.neck;
    let (mid, top) = (neck(3.76, 3.04), neck(4.02, 3.42));
    let n1 = s.bone("Neck1", Some(chest), nb);
    let n2 = s.bone("Neck2", Some(n1), mid);
    let head = s.bone("Head", Some(n2), top);
    let mid_r = Ring { c: mid, w: 0.39 * slim, h: 0.52 * slim };
    s.span(base, mid_r, 0.14, n1, Tag::Neck);
    s.span(mid_r, Ring { c: top, w: 0.35 * slim, h: 0.4 * slim }, 0.1, n2, Tag::Neck);
    for sx in [1.0f32, -1.0] {
        let shoulder = v3(sx * 0.3 * thick, up(3.56), 2.15);
        s.limb(top + v3(sx * 0.24 * slim, 0.08, -0.05), 0.15 * slim, shoulder, 0.26 * slim, 0.09, n1, Tag::Neck);
    }
    s.limb(top + v3(0.0, -0.3, -0.05), 0.23 * slim, v3(0.0, up(2.85), 2.42), 0.32 * slim, 0.14, n1, Tag::Neck);
    for sx in [1.0f32, -1.0] {
        let along = |a: f32, up: f32| {
            let c = if a < 1.0 { base.c.lerp(mid, a) } else { mid.lerp(top, a - 1.0) };
            c + v3(0.0, up * slim, 0.0)
        };
        let path = [along(0.0, -0.22), along(0.5, -0.2), along(1.0, -0.14), along(1.5, -0.1), along(1.85, -0.09)];
        s.groove(&path, v3(sx, -0.25, 0.1), 0.08 * slim, 0.03, n1, Tag::Neck);
    }
    s.fold(nb.lerp(mid, 0.4), mid - nb, 0.6);
    s.fold(mid.lerp(top, 0.6), top - mid, 0.42);

    let skull = Skull { wide: 1.0, rough: true, eye: 0.043 };
    let mut face = Frame::new(top, 8.0, 1.6 * (0.7 + 0.3 * sh.snout), sh.snout);
    face.tall = 1.3;
    face.broad = [1.7, 1.2];
    head_of(s, sh, face, head, &skull);

    // --- tail: `tail=` stretches it from the hip
    let tail: [(f32, f32, f32, f32); 7] = [
        (0.0, 3.2, 0.54, 0.76),
        (-0.9, 3.2, 0.41, 0.64),
        (-1.9, 3.17, 0.3, 0.48),
        (-3.0, 3.11, 0.21, 0.32),
        (-4.2, 3.04, 0.135, 0.19),
        (-5.4, 2.97, 0.072, 0.095),
        (-6.6, 2.93, 0.012, 0.016),
    ];
    let at = |i: usize| {
        let (z, y, w, h) = tail[i];
        ring(up(3.2) + (y - 3.2) * sh.tail, z * sh.tail, w * slim, h * slim)
    };
    let mut bone = hips;
    for i in 0..6 {
        if i > 0 {
            bone = s.bone(&format!("Tail{i}"), Some(bone), at(i).c);
        }
        s.span(at(i), at(i + 1), 0.08, bone, Tag::Tail);
        s.spine.push((at(i).c, at(i).h, bone));
    }
    let tail1 = s.bones.iter().position(|b| b.name == "Tail1").unwrap_or(hips);
    for sx in [1.0f32, -1.0] {
        // the big thigh puller that runs from the leg deep into the tail
        let a = p(sx * 0.3 * thick, 2.9, -0.15);
        let b = v3(sx * 0.1, at(2).c.y - 0.1, -2.3 * sh.tail);
        s.limb(a, 0.32 * thick, b, 0.1, 0.1, tail1, Tag::Tail);
    }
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
    let (hip, knee, ankle, ball) = (q(0.52, 2.85, 0.1), q(0.66, 1.9, 0.82), q(0.62, 0.92, 0.02), q(0.64, 0.23, 0.36));
    let thigh = s.bone(&format!("{side}Thigh"), Some(hips), hip);
    let shin = s.bone(&format!("{side}Shin"), Some(thigh), knee);
    let foot = s.bone(&format!("{side}Foot"), Some(shin), ankle);
    let toes = s.bone(&format!("{side}Toes"), Some(foot), ball);
    s.muscle(q(0.5, 3.45, -0.15), knee, 0.34 * t, 0.64 * t, 0.1, thigh, Tag::Leg);
    s.limb(q(0.55, 3.2, 0.55), 0.28 * t, knee, 0.2, 0.06, thigh, Tag::Leg);
    s.limb(q(0.4, 3.02, -0.34), 0.3 * t, q(0.62, 1.75, 0.45), 0.15, 0.16, thigh, Tag::Leg);
    s.oval(knee, knee - ankle, v3(0.19, 0.2, 0.22), 0.06, shin, Tag::Leg);
    s.limb(knee, 0.19, ankle, 0.115, 0.07, shin, Tag::Shank);
    s.muscle(q(0.64, 1.95, 0.5), q(0.62, 1.2, 0.02), 0.23 * t, 0.35 * t, 0.045, shin, Tag::Shank);
    s.muscle(q(0.66, 1.8, 0.82), q(0.63, 1.15, 0.3), 0.13 * t, 0.16 * t, 0.035, shin, Tag::Shank);
    // flesh behind the knee closes the hollow between thigh and calf
    s.muscle(q(0.6, 2.05, 0.28), q(0.62, 1.4, 0.22), 0.15 * t, 0.2 * t, 0.1, shin, Tag::Shank);
    // the two thigh bellies over the hip and along the front, with a furrow between them
    s.muscle(q(0.72, 3.1, 0.3), q(0.76, 2.0, 0.78), 0.1 * t, 0.2 * t, 0.035, thigh, Tag::Leg);
    s.muscle(q(0.7, 3.05, -0.35), q(0.74, 1.95, 0.42), 0.1 * t, 0.19 * t, 0.035, thigh, Tag::Leg);
    // achilles tendon standing off the bone, ankle knob
    s.limb(q(0.62, 1.46, 0.16), 0.085, q(0.62, 0.96, -0.14), 0.065, 0.09, shin, Tag::Shank);
    s.limb(q(0.63, 1.5, 0.34), 0.11, q(0.62, 1.04, -0.02), 0.07, 0.1, shin, Tag::Shank);
    s.oval(q(0.62, 0.93, -0.03), ankle - ball, v3(0.14, 0.15, 0.18), 0.05, foot, Tag::Shank);
    s.limb(ankle, 0.135, ball, 0.125, 0.07, foot, Tag::Foot);
    s.limb(q(0.62, 0.86, -0.12), 0.055, q(0.64, 0.3, 0.18), 0.05, 0.05, foot, Tag::Foot);
    let out = v3(sx, 0.0, 0.0);
    let furrows: [(&[(f32, f32)], usize, Tag); 3] = [
        (&[(3.42, 0.02), (3.0, 0.14), (2.55, 0.36), (2.12, 0.66)], thigh, Tag::Leg),
        (&[(3.3, -0.36), (2.85, -0.14), (2.45, 0.1), (2.05, 0.46)], thigh, Tag::Leg),
        (&[(1.78, 0.6), (1.5, 0.36), (1.25, 0.14), (1.05, 0.04)], shin, Tag::Shank),
    ];
    for (path, bone, tag) in furrows {
        let path: Vec<V3> = path.iter().map(|&(y, z)| q(0.55, y, z)).collect();
        s.groove(&path, out, 0.09, 0.035, bone, tag);
    }
    s.fold(knee, ankle - knee, 0.3);
    s.fold(ankle, ball - ankle, 0.22);
    s.fold(ball, ball - ankle, 0.19);
    s.oval(q(0.64, 0.14, 0.34), v3(0.0, 0.0, 1.0), v3(0.17, 0.125, 0.22), 0.07, toes, Tag::Pad);
    // three toes, each two knuckled sections with a pad under each
    for (mx, mz, tx, tz) in [(0.64, 0.74, 0.64, 1.07), (0.86, 0.64, 1.06, 0.86), (0.44, 0.67, 0.3, 0.92)] {
        let (m, tip) = (q(mx, 0.155, mz), q(tx, 0.1, tz));
        let from = ball.lerp(m, 0.15);
        s.limb(from, 0.115, m, 0.085, 0.035, toes, Tag::Foot);
        s.limb(m, 0.09, tip, 0.062, 0.02, toes, Tag::Foot);
        for (a, b, r) in [(from, m, 0.08f32), (m, tip, 0.064)] {
            let c = a.lerp(b, 0.55);
            s.oval(v3(c.x, r * 0.95, c.z), b - a, v3(r, r * 0.9, r * 1.9), 0.015, toes, Tag::Pad);
        }
        let dir = v3(tip.x - m.x, 0.0, tip.z - m.z).norm();
        let end = v3(tip.x, 0.0, tip.z) + dir * 0.21;
        s.shell("claws", parts::claw(tip, dir + v3(0.0, 0.1, 0.0), end, 0.06), Paint::Claw, Some(toes));
    }
    // the little inner toe that never touches the ground
    let (a, b) = (q(0.5, 0.6, 0.16), q(0.45, 0.45, 0.3));
    s.limb(a, 0.085, b, 0.05, 0.04, foot, Tag::Foot);
    s.shell("claws", parts::claw(b, b - a, q(0.43, 0.32, 0.39), 0.034), Paint::Claw, Some(foot));
    s.focus(q(0.64, 0.2, 0.6), 0.65, 2.5);
}

fn arm_of(s: &mut Sculpt, sh: &Shape, sx: f32, side: &str, chest: usize, p: &dyn Fn(f32, f32, f32) -> V3) {
    let t = sh.bulk.sqrt();
    let w = sh.bulk - 1.0;
    let q = |x: f32, y: f32, z: f32| p(sx * (x + 0.45 * w), y, z);
    let (shoulder, elbow, wrist) = (q(0.52, 2.55, 2.3), q(0.7, 2.02, 2.14), q(0.64, 1.9, 2.6));
    let upper = s.bone(&format!("{side}UpperArm"), Some(chest), shoulder);
    let fore = s.bone(&format!("{side}Forearm"), Some(upper), elbow);
    let hand = s.bone(&format!("{side}Hand"), Some(fore), wrist);
    let fingers = s.bone(&format!("{side}Fingers"), Some(hand), q(0.63, 1.83, 2.72));
    s.limb(shoulder, 0.17 * t, elbow, 0.085, 0.06, upper, Tag::Leg);
    s.muscle(q(0.62, 2.5, 2.4), q(0.72, 2.08, 2.24), 0.085, 0.12 * t, 0.035, upper, Tag::Leg);
    s.limb(elbow, 0.095, wrist, 0.06, 0.035, fore, Tag::Leg);
    s.muscle(q(0.7, 2.04, 2.2), q(0.66, 1.93, 2.48), 0.08, 0.095, 0.03, fore, Tag::Leg);
    s.limb(wrist, 0.07, q(0.63, 1.83, 2.72), 0.058, 0.02, hand, Tag::Foot);
    s.fold(elbow, wrist - elbow, 0.13);
    for (x, y) in [(0.69f32, 1.76f32), (0.55, 1.72)] {
        let (a, b) = (q(0.63, 1.83, 2.72), q(x, y, 2.9));
        s.limb(a, 0.045, b, 0.033, 0.012, fingers, Tag::Foot);
        s.shell("claws", parts::claw(b, b - a, b + v3(0.0, -0.11, 0.1), 0.03), Paint::Claw, Some(fingers));
    }
    s.focus(q(0.64, 1.9, 2.6), 0.4, 2.0);
}

/// How one theropod skull differs from another.
pub(super) struct Skull {
    /// width of the head as a share of the tyrant's
    pub wide: f32,
    /// bumps along the snout and hornlets over the eyes
    pub rough: bool,
    /// eyeball radius as a share of the head length
    pub eye: f32,
}

pub(super) fn head_of(s: &mut Sculpt, sh: &Shape, h: Frame, head: usize, form: &Skull) {
    let l = h.len;
    let wd = form.wide;
    let jaw_t = sh.jaw.clamp(0.3, 1.8);
    s.head = Some((h, head));
    let side = v3(1.0, 0.0, 0.0);
    let r = |u: f32, w: f32, hh: f32| (w * l * wd * h.broad_at(u), hh * l * h.tall);
    let oval = |u: f32, x: f32, y: f32, z: f32| v3(x * l * wd * h.broad_at(u), y * l * h.tall, z * l);
    let section = |a: V3, (aw, ah): (f32, f32), b: V3, (bw, bh): (f32, f32)| {
        (Ring { c: a, w: aw, h: ah }, Ring { c: b, w: bw, h: bh })
    };
    // skull: braincase, orbit region, deep snout, blunt nose
    s.oval(h.p(0.15, 0.015, 0.0), h.f, oval(0.15, 0.165, 0.165, 0.2), 0.05 * l, head, Tag::Head);
    let (a, b) = section(h.p(0.2, 0.0, 0.0), r(0.2, 0.15, 0.15), h.p(0.43, 0.005, 0.0), r(0.43, 0.13, 0.14));
    s.span(a, b, 0.05 * l, head, Tag::Head);
    let (a, b) = section(h.p(0.43, 0.0, 0.0), r(0.43, 0.122, 0.135), h.p(0.68, -0.012, 0.0), r(0.68, 0.098, 0.112));
    s.span(a, b, 0.04 * l, head, Tag::Snout);
    let (a, b) = section(h.p(0.68, -0.012, 0.0), r(0.68, 0.098, 0.112), h.p(0.9, -0.02, 0.0), r(0.9, 0.08, 0.09));
    s.span(a, b, 0.03 * l, head, Tag::Snout);
    s.oval(h.p(0.9, -0.012, 0.0), h.f, oval(0.9, 0.085, 0.095, 0.085), 0.03 * l, head, Tag::Snout);
    // rough ridge along the top of the snout
    s.limb(h.p(0.34, 0.132, 0.0), h.d(0.033), h.p(0.85, 0.078, 0.0), h.d(0.024), 0.025 * l, head, Tag::Snout);
    for (i, u) in [0.48f32, 0.6, 0.72].into_iter().enumerate().filter(|_| form.rough) {
        let c = h.p(u, 0.135 - 0.016 * i as f32, 0.0);
        s.oval(c, h.f, v3(0.03 * l, 0.022 * l, 0.035 * l), 0.012 * l, head, Tag::Snout);
    }
    for sx in [1.0f32, -1.0] {
        // jaw muscles behind the eye, brow shelf, hornlet, cheek bone
        let sx = sx * wd;
        s.oval(h.p(0.11, -0.025, sx * 0.11), h.f, v3(0.085 * l, 0.14 * l, 0.13 * l), 0.03 * l, head, Tag::Head);
        s.limb(
            h.p(0.23, 0.11, sx * 0.108),
            h.d(0.044),
            h.p(0.45, 0.1, sx * 0.104),
            h.d(0.03),
            0.055 * l,
            head,
            Tag::Head,
        );
        if form.rough {
            let c = h.p(0.29, 0.147, sx * 0.108);
            s.oval(c, h.f + h.u * 0.4, v3(0.032 * l, 0.036 * l, 0.075 * l), 0.038 * l, head, Tag::Head);
        }
        s.limb(
            h.p(0.13, -0.06, sx * 0.15),
            h.d(0.043),
            h.p(0.5, -0.066, sx * 0.108),
            h.d(0.03),
            0.018 * l,
            head,
            Tag::Head,
        );
        s.limb(
            h.p(0.5, -0.066, sx * 0.108),
            h.d(0.026),
            h.p(0.84, -0.07, sx * 0.062),
            h.d(0.02),
            0.02 * l,
            head,
            Tag::Snout,
        );
    }
    // --- lower jaw, hanging a little open
    let hinge = h.p(0.1, -0.1, 0.0);
    let jaw = s.bone("Jaw", Some(head), hinge);
    let mut j = Frame::new(hinge, 20.0, l, h.snout);
    (j.tall, j.broad) = (h.tall, h.broad);
    let jr = |u: f32, w: f32, hh: f32| (w * l * jaw_t * wd * h.broad_at(u), hh * l * jaw_t * h.tall);
    let (a, b) = section(j.p(0.0, 0.0, 0.0), jr(0.0, 0.13, 0.085), j.p(0.3, -0.012, 0.0), jr(0.3, 0.108, 0.085));
    s.span(a, b, 0.012 * l, jaw, Tag::Jaw);
    let (a, b) = section(j.p(0.3, -0.012, 0.0), jr(0.3, 0.108, 0.085), j.p(0.77, 0.0, 0.0), jr(0.77, 0.06, 0.05));
    s.span(a, b, 0.012 * l, jaw, Tag::Jaw);
    s.oval(
        j.p(0.76, -0.008, 0.0),
        j.f,
        v3(0.058 * l * jaw_t * wd * h.broad_at(0.76), 0.052 * l * jaw_t * h.tall, 0.055 * l),
        0.012 * l,
        jaw,
        Tag::Jaw,
    );
    for sx in [1.0f32, -1.0] {
        let (a, b) = (j.p(0.02, -0.035, sx * wd * 0.085), j.p(0.45, -0.045, sx * wd * 0.055));
        s.limb(a, h.d(0.05) * jaw_t, b, h.d(0.028) * jaw_t, 0.015 * l, jaw, Tag::Jaw);
    }
    s.limb(j.p(0.02, -0.05, 0.0), h.d(0.085), h.p(-0.12, -0.16, 0.0), h.d(0.11), 0.06 * l, head, Tag::Neck);
    // the mouth: a slit cut from the corner to the tip, then tongue and lips put back
    let along = (h.f * 0.975 - h.u * 0.22).norm();
    let gape = v3(0.24 * l * wd * h.broad_at(0.5), 0.026 * l, 0.31 * l);
    s.cut(Prim::oval(h.p(0.6, -0.14, 0.0), along, gape, 0.01 * l, head, Tag::Mouth));
    s.late(Prim::cone(
        j.p(0.22, -0.005, 0.0),
        j.p(0.62, 0.035, 0.0),
        h.d(0.036),
        h.d(0.018),
        0.55,
        0.012 * l,
        jaw,
        Tag::Tongue,
    ));
    for sx in [wd, -wd] {
        let upper = [
            (0.36, -0.108, 0.128),
            (0.55, -0.112, 0.103),
            (0.75, -0.112, 0.083),
            (0.9, -0.106, 0.052),
            (0.96, -0.1, 0.0),
        ];
        for w in upper.windows(2) {
            let (a, b) = (h.p(w[0].0, w[0].1, sx * w[0].2), h.p(w[1].0, w[1].1, sx * w[1].2));
            s.late(Prim::cone(a, b, h.d(0.014), h.d(0.013), 1.0, 0.03 * l, head, Tag::Lip));
            // the gum ridge the teeth stand in
            let in_ = |p: (f32, f32, f32)| h.p(p.0, p.1 - 0.012, sx * p.2 * 0.84);
            s.late(Prim::cone(in_(w[0]), in_(w[1]), h.d(0.017), h.d(0.015), 1.0, 0.012 * l, head, Tag::Gum));
        }
        let lower = [(0.33, 0.012, 0.092), (0.55, 0.035, 0.07), (0.72, 0.036, 0.052), (0.81, 0.032, 0.0)];
        for w in lower.windows(2) {
            let (a, b) = (j.p(w[0].0, w[0].1, sx * w[0].2 * jaw_t), j.p(w[1].0, w[1].1, sx * w[1].2 * jaw_t));
            s.late(Prim::cone(a, b, h.d(0.012), h.d(0.011), 1.0, 0.025 * l, jaw, Tag::Lip));
            let in_ = |p: (f32, f32, f32)| j.p(p.0, p.1 + 0.008, sx * p.2 * jaw_t * 0.8);
            s.late(Prim::cone(in_(w[0]), in_(w[1]), h.d(0.015), h.d(0.013), 1.0, 0.012 * l, jaw, Tag::Gum));
        }
    }
    if sh.jaw > 0.05 {
        let upper = [
            [0.4, -0.125, 0.113],
            [0.55, -0.13, 0.098],
            [0.75, -0.128, 0.076],
            [0.91, -0.118, 0.043],
            [0.95, -0.115, 0.012],
        ];
        parts::teeth(s, &h, &upper.map(|[u, v, w]| [u, v, w * wd]), 11, -0.1, head);
        let lower = [[0.4, 0.015, 0.072], [0.55, 0.035, 0.056], [0.72, 0.038, 0.042], [0.8, 0.035, 0.014]];
        parts::teeth(s, &j, &lower.map(|[u, v, w]| [u, v, w * wd]), 10, 0.064, jaw);
    }
    // --- eyes, nostrils and the hollow in front of the eye
    parts::eyes(s, &h, 0.335, 0.06, h.d(form.eye), Pupil::Slit, head);
    for sx in [1.0f32, -1.0] {
        if let Some(at) = s.hit(h.p(0.57, 0.025, 0.0), side * sx, l) {
            s.cut(Prim::oval(
                at + side * (sx * 0.012 * l),
                h.f - h.u * 0.15,
                v3(0.022 * l, 0.045 * l, 0.11 * l),
                0.07 * l,
                head,
                Tag::Head,
            ));
        }
        parts::nostril(s, &h, h.p(0.87, 0.04, 0.0), side * sx + h.u * 0.35, h.d(0.026), head);
    }
    s.fold(h.p(0.06, -0.1, 0.0), h.f, h.d(0.2));
    s.focus(h.p(0.5, -0.06, 0.0), 0.75 * l, 6.0);
}
