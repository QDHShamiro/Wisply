//! A standing bird of prey, 0.8 m: hooked beak, folded wings with long flight feathers, a tail
//! fan, scaly legs and four taloned toes.

use super::field::{Prim, Tag};
use super::hair::{curve, jitter, lock};
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

pub(super) fn build(s: &mut Sculpt, sh: &Shape) {
    let w = sh.bulk;
    let t = sh.bulk.sqrt();
    // `leg=` lengthens the bare legs and lifts the body
    let lift = 0.13 * (sh.leg - 1.0);
    let p = |x: f32, y: f32, z: f32| v3(x, y + lift, z);

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), p(0.0, 0.29, -0.02));
    let spine = s.bone("Spine", Some(hips), p(0.0, 0.33, 0.04));
    let chest = s.bone("Chest", Some(spine), p(0.0, 0.37, 0.09));
    // an upright egg: belly, breast and back
    let ring = |y: f32, z: f32, hw: f32, hh: f32| Ring { c: p(0.0, y, z), w: hw * w, h: hh * t };
    s.span(ring(0.25, -0.11, 0.045, 0.05), ring(0.3, -0.01, 0.098, 0.105), 0.04, hips, Tag::Torso);
    s.span(ring(0.3, -0.01, 0.098, 0.105), ring(0.39, 0.09, 0.095, 0.108), 0.04, spine, Tag::Torso);
    s.span(ring(0.39, 0.09, 0.095, 0.108), ring(0.46, 0.14, 0.06, 0.07), 0.04, chest, Tag::Torso);

    let nb = p(0.0, 0.45, 0.13);
    let top = nb + (p(0.0, 0.555, 0.19) - nb) * sh.neck;
    let n1 = s.bone("Neck1", Some(chest), nb);
    let head = s.bone("Head", Some(n1), top);
    s.span(
        Ring { c: nb, w: 0.062 * t, h: 0.072 * t },
        Ring { c: top, w: 0.044 * t, h: 0.046 * t },
        0.025,
        n1,
        Tag::Neck,
    );
    head_of(s, sh, Frame::new(top, 8.0, 0.13, sh.snout), head);

    s.bone("Tail1", Some(hips), p(0.0, 0.26, -0.11));
    s.spine.extend([
        (p(0.0, 0.27, -0.06), 0.08, hips),
        (p(0.0, 0.34, 0.04), 0.105, spine),
        (p(0.0, 0.42, 0.11), 0.09, chest),
    ]);
    tail_feathers(s, sh, p(0.0, 0.265, -0.09));

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        leg(s, side, hips, &|x: f32, y: f32, z: f32| v3(sx * x, y + if y > 0.2 { lift } else { y / 0.2 * lift }, z), t);
        wing(s, sx, side, chest, &|x: f32, y: f32, z: f32| p(sx * x * w, y, z));
    }
}

fn leg(s: &mut Sculpt, side: &str, hips: usize, q: &dyn Fn(f32, f32, f32) -> V3, t: f32) {
    let (hip, knee, ankle, ball) =
        (q(0.052, 0.29, -0.02), q(0.058, 0.215, 0.055), q(0.052, 0.12, -0.005), q(0.054, 0.022, 0.025));
    let thigh = s.bone(&format!("{side}Thigh"), Some(hips), hip);
    let shin = s.bone(&format!("{side}Shin"), Some(thigh), knee);
    let foot = s.bone(&format!("{side}Foot"), Some(shin), ankle);
    let toes = s.bone(&format!("{side}Toes"), Some(foot), ball);
    // feathered trousers, then the bare tarsus
    s.limb(hip, 0.042 * t, knee, 0.033 * t, 0.02, thigh, Tag::Leg);
    s.limb(knee, 0.034 * t, ankle, 0.014, 0.012, shin, Tag::Leg);
    s.limb(ankle, 0.0125, ball, 0.012, 0.004, foot, Tag::Beak);
    s.oval(ball, v3(0.0, 0.0, 1.0), v3(0.018, 0.013, 0.02), 0.006, toes, Tag::Beak);
    for (dx, dz) in [(0.0f32, 0.062f32), (0.034, 0.045), (-0.034, 0.045), (0.004, -0.04)] {
        let x = if ball.x < 0.0 { -dx } else { dx };
        let tip = v3(ball.x + x, 0.0085, ball.z + dz);
        s.limb(ball, 0.0095, tip, 0.008, 0.002, toes, Tag::Beak);
        let dir = v3(x, 0.0, dz).norm();
        let claw = parts::claw(tip, dir + v3(0.0, 0.35, 0.0), v3(tip.x, 0.0, tip.z) + dir * 0.022, 0.0055);
        s.shell("claws", claw, Paint::Claw, Some(toes));
    }
    s.focus(ball, 0.05, 2.5);
}

/// The folded wing: shoulder, elbow back, wrist forward under the breast, primaries backwards.
fn wing(s: &mut Sculpt, sx: f32, side: &str, chest: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let (shoulder, elbow, wrist, tip) =
        (q(0.07, 0.43, 0.09), q(0.096, 0.37, -0.01), q(0.094, 0.36, 0.08), q(0.07, 0.29, -0.08));
    let upper = s.bone(&format!("{side}UpperArm"), Some(chest), shoulder);
    let fore = s.bone(&format!("{side}Forearm"), Some(upper), elbow);
    let hand = s.bone(&format!("{side}Hand"), Some(fore), wrist);
    s.limb(shoulder, 0.036, elbow, 0.026, 0.012, upper, Tag::Frill);
    s.limb(shoulder, 0.03, wrist, 0.022, 0.012, fore, Tag::Frill);
    s.oval(
        (shoulder + tip) * 0.5 + v3(sx * 0.012, 0.0, 0.0),
        tip - shoulder,
        v3(0.022, 0.058, 0.13),
        0.012,
        fore,
        Tag::Frill,
    );
    let mut long = Mesh::default();
    for i in 0..9 {
        let f = i as f32 / 8.0;
        let root = shoulder.lerp(tip, 0.25 + 0.55 * f) + v3(sx * 0.026, -0.04 * f + 0.012, 0.0);
        let end = q(0.045 - 0.028 * f, 0.215 + 0.075 * (1.0 - f) + 0.006 * jitter(i, 51), -0.2 - 0.12 * f);
        long.append(&lock(
            &curve(root, root.lerp(end, 0.5) + v3(sx * 0.028, 0.008, 0.0), end, 5),
            0.022,
            v3(0.0, 1.0, 0.0),
        ));
    }
    s.shell("feathers", long, Paint::Mane, Some(hand));
}

fn tail_feathers(s: &mut Sculpt, sh: &Shape, root: V3) {
    let bone = s.bones.iter().position(|b| b.name == "Tail1").unwrap_or(0);
    let mut m = Mesh::default();
    for i in 0..9 {
        let x = (i as f32 - 4.0) / 4.0;
        let from = root + v3(x * 0.022, -0.004 * x.abs(), 0.0);
        let end = root + v3(x * 0.075, -0.09 - 0.008 * x.abs(), -0.25 + 0.03 * x.abs()) * sh.tail;
        m.append(&lock(&curve(from, from.lerp(end, 0.5) + v3(0.0, 0.012, 0.0), end, 6), 0.024, v3(1.0, 0.0, 0.0)));
    }
    s.shell("feathers", m, Paint::Mane, Some(bone));
}

fn head_of(s: &mut Sculpt, sh: &Shape, h: Frame, head: usize) {
    let l = h.len;
    s.head = Some((h, head));
    s.oval(h.p(0.22, 0.02, 0.0), h.f, v3(0.3 * l, 0.29 * l, 0.36 * l), 0.1 * l, head, Tag::Head);
    for sx in [1.0f32, -1.0] {
        // the brow that gives a raptor its stern look
        s.limb(h.p(0.22, 0.2, sx * 0.19), h.d(0.075), h.p(0.54, 0.14, sx * 0.14), h.d(0.05), 0.04 * l, head, Tag::Head);
    }
    let jaw = s.bone("Jaw", Some(head), h.p(0.3, -0.1, 0.0));
    let k = |v: f32| v * l;
    // upper beak: deep at the base, hooking down past the lower one
    s.limb(h.p(0.48, 0.01, 0.0), k(0.135), h.p(0.77, -0.01, 0.0), k(0.092), 0.04 * l, head, Tag::Beak);
    s.limb(h.p(0.77, -0.01, 0.0), k(0.092), h.p(0.91, -0.08, 0.0), k(0.05), 0.02 * l, head, Tag::Beak);
    s.limb(h.p(0.91, -0.08, 0.0), k(0.05), h.p(0.9, -0.19, 0.0), k(0.013), 0.01 * l, head, Tag::Beak);
    let drop = 0.03 * (sh.jaw - 1.0).clamp(-0.5, 1.0);
    s.limb(h.p(0.45, -0.11, 0.0), k(0.07), h.p(0.79, -0.115 - drop, 0.0), k(0.035), 0.01 * l, jaw, Tag::Beak);
    for sx in [1.0f32, -1.0] {
        let (a, b) = (h.p(0.48, -0.075, sx * 0.14), h.p(0.87, -0.095, sx * 0.04));
        s.cut(Prim::cone(a, b, k(0.022), k(0.018), 0.5, 0.01 * l, head, Tag::Lip));
        if let Some(at) = s.hit(h.p(0.6, 0.045, 0.0), v3(sx, 0.0, 0.0), l) {
            s.cut(Prim::oval(at, h.f, v3(0.03 * l, 0.028 * l, 0.055 * l), 0.012 * l, head, Tag::Nose));
        }
    }
    parts::eyes(s, &h, 0.38, 0.065, h.d(0.092), Pupil::Round, head);
    s.focus(h.p(0.55, 0.0, 0.0), 0.75 * l, 5.0);
}
