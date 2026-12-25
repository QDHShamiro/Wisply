//! Dog, cat and cow from one four-legged mammal plan: a table of joints and sizes per species,
//! then paws or hooves, a head with ears and a tail.

use super::field::{Prim, Tag};
use super::hair::{curve, jitter, lock};
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use crate::math::{V3, smoothstep, v3};
use crate::mesh::Mesh;

/// The head of one species, shares of the head length.
struct Face {
    len: f32,
    down: f32,
    /// half width and half height of the skull
    skull: [f32; 2],
    /// where the muzzle starts, its half width and height, and at its end
    stop: f32,
    muzzle: [f32; 2],
    nose: [f32; 2],
    /// size of the bare nose tip
    tip: f32,
    eye: [f32; 3],
    pupil: Pupil,
    /// how far the face reaches in front of the eyes (a cat's is short)
    reach: f32,
    /// a brow ridge over the eye
    brow: bool,
    /// half length of the round back of the skull
    crown: f32,
    /// how far the muzzle drops below the forehead (the stop of a dog)
    dip: f32,
    /// size of the cheek pads
    cheek: f32,
    /// ear: root (u, v, w), direction (out, up, forward), length, half width
    ear: ([f32; 3], [f32; 3], f32, f32),
}

/// One species: points are (half spread x, height y, forward z) in metres.
struct Plan {
    /// trunk rings, rear to front: (y, z, half width, half height)
    trunk: [[f32; 4]; 4],
    /// neck base, middle, top: (y, z, half width, half height)
    neck: [[f32; 4]; 3],
    /// hip, knee, hock, ball of the foot
    hind: [[f32; 3]; 4],
    /// shoulder, elbow, wrist, ball of the foot
    front: [[f32; 3]; 4],
    /// radius at thigh, shank, foot; upper arm, forearm, foot
    girth: [f32; 6],
    hoof: bool,
    claws: bool,
    /// paw size as a multiple of the foot radius
    paw: f32,
    /// tail points (y, z) from the root, radius at the root and tip
    tail: [[f32; 2]; 4],
    tail_r: [f32; 2],
    /// how much thicker the fur stands in the middle of the tail
    bush: f32,
    face: Face,
}

/// Shepherd dog, withers height H = 0.65 m: level back, narrow chest down to the elbow, tucked
/// belly, legs H/9 wide, a head 0.4 H long with upright ears and a bushy tail to the hock.
fn dog() -> Plan {
    Plan {
        trunk: [
            [0.548, -0.02, 0.097, 0.103],
            [0.56, 0.15, 0.07, 0.09],
            [0.482, 0.33, 0.089, 0.178],
            [0.508, 0.44, 0.068, 0.14],
        ],
        neck: [[0.546, 0.43, 0.07, 0.125], [0.63, 0.488, 0.053, 0.086], [0.702, 0.532, 0.048, 0.06]],
        hind: [[0.066, 0.52, 0.0], [0.08, 0.34, 0.075], [0.07, 0.17, -0.055], [0.07, 0.045, -0.02]],
        front: [[0.07, 0.46, 0.44], [0.074, 0.325, 0.39], [0.067, 0.12, 0.42], [0.066, 0.046, 0.445]],
        girth: [0.07, 0.033, 0.024, 0.06, 0.031, 0.024],
        hoof: false,
        claws: true,
        paw: 1.3,
        tail: [[0.575, -0.07], [0.49, -0.165], [0.365, -0.232], [0.235, -0.272]],
        tail_r: [0.031, 0.006],
        bush: 1.8,
        face: Face {
            len: 0.3,
            down: 10.0,
            skull: [0.3, 0.27],
            stop: 0.5,
            muzzle: [0.18, 0.21],
            nose: [0.112, 0.145],
            tip: 1.0,
            eye: [0.43, 0.085, 0.058],
            pupil: Pupil::Round,
            reach: 0.85,
            brow: true,
            crown: 0.27,
            dip: 0.035,
            cheek: 1.0,
            ear: ([0.15, 0.165, 0.18], [0.24, 1.0, 0.05], 0.35, 0.13),
        },
    }
}

/// Cat, H = 0.29 m: a head 0.4 H wide with a small muzzle and upright ears set wide, chest
/// 0.45 H, body 1.35 H, a tail 1.0 H long that runs on level from the back.
fn cat() -> Plan {
    Plan {
        trunk: [
            [0.236, -0.01, 0.048, 0.056],
            [0.23, 0.085, 0.046, 0.054],
            [0.224, 0.2, 0.054, 0.066],
            [0.236, 0.268, 0.046, 0.055],
        ],
        neck: [[0.25, 0.265, 0.045, 0.056], [0.268, 0.282, 0.041, 0.05], [0.284, 0.298, 0.039, 0.045]],
        hind: [[0.038, 0.222, 0.0], [0.049, 0.146, 0.046], [0.045, 0.07, -0.038], [0.045, 0.019, -0.012]],
        front: [[0.038, 0.2, 0.258], [0.044, 0.136, 0.228], [0.04, 0.052, 0.248], [0.04, 0.019, 0.263]],
        girth: [0.029, 0.0136, 0.0112, 0.0235, 0.0132, 0.0112],
        hoof: false,
        claws: false,
        paw: 1.45,
        tail: [[0.268, -0.045], [0.2, -0.092], [0.142, -0.15], [0.158, -0.236]],
        tail_r: [0.019, 0.01],
        bush: 1.0,
        face: Face {
            len: 0.138,
            down: 6.0,
            skull: [0.385, 0.355],
            stop: 0.74,
            muzzle: [0.19, 0.15],
            nose: [0.1, 0.08],
            tip: 0.75,
            eye: [0.47, 0.055, 0.08],
            pupil: Pupil::Slit,
            reach: 0.76,
            brow: false,
            crown: 0.31,
            dip: 0.0,
            cheek: 1.3,
            ear: ([0.17, 0.24, 0.24], [0.42, 1.0, 0.1], 0.34, 0.165),
        },
    }
}

fn cow() -> Plan {
    Plan {
        bush: 1.0,
        trunk: [[1.24, -0.03, 0.27, 0.24], [1.14, 0.3, 0.31, 0.36], [1.08, 0.75, 0.33, 0.46], [1.13, 1.04, 0.23, 0.34]],
        neck: [[1.18, 1.05, 0.17, 0.3], [1.29, 1.31, 0.12, 0.18], [1.39, 1.5, 0.11, 0.12]],
        hind: [[0.2, 1.15, 0.0], [0.25, 0.82, 0.18], [0.22, 0.52, -0.11], [0.21, 0.16, -0.06]],
        front: [[0.21, 0.98, 1.08], [0.23, 0.74, 0.95], [0.19, 0.42, 1.0], [0.19, 0.16, 1.0]],
        girth: [0.16, 0.065, 0.052, 0.13, 0.068, 0.052],
        hoof: true,
        claws: false,
        paw: 1.0,
        tail: [[1.42, -0.27], [1.12, -0.37], [0.72, -0.38], [0.42, -0.37]],
        tail_r: [0.05, 0.022],
        face: Face {
            len: 0.56,
            down: 42.0,
            skull: [0.21, 0.19],
            stop: 0.45,
            muzzle: [0.15, 0.14],
            nose: [0.175, 0.13],
            tip: 1.0,
            eye: [0.3, 0.045, 0.045],
            pupil: Pupil::Bar,
            reach: 1.0,
            brow: true,
            crown: 0.27,
            dip: 0.0,
            cheek: 1.0,
            ear: ([0.1, 0.07, 0.18], [1.0, 0.1, 0.05], 0.36, 0.1),
        },
    }
}

pub(super) fn build_dog(s: &mut Sculpt, sh: &Shape) {
    body(s, sh, &dog());
}

pub(super) fn build_cat(s: &mut Sculpt, sh: &Shape) {
    // a house cat stands low: the legs of the plan at four fifths
    body(s, &Shape { leg: sh.leg * 0.8, ..sh.clone() }, &cat());
    whiskers(s);
    if sh.breed.ruff {
        ruff(s);
    }
}

pub(super) fn build_cow(s: &mut Sculpt, sh: &Shape) {
    body(s, sh, &cow());
    cow_extras(s, sh);
}

fn body(s: &mut Sculpt, sh: &Shape, plan: &Plan) {
    let low = plan.hind[0][1] * 0.82;
    let up = |y: f32| if y < low { y * sh.leg } else { y + low * (sh.leg - 1.0) };
    let w = sh.bulk;
    let t = sh.bulk.sqrt();
    let height = plan.trunk[0][0];
    let k = 0.075 * height;
    let tr = |i: usize| -> Ring {
        let [y, z, hw, hh] = plan.trunk[i];
        ring(up(y), z, hw * w, hh * t)
    };

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), tr(0).c);
    let spine = s.bone("Spine", Some(hips), tr(1).c);
    let chest = s.bone("Chest", Some(spine), tr(2).c);
    for (i, bone) in [hips, spine, chest].into_iter().enumerate() {
        s.span(tr(i), tr(i + 1), k, bone, Tag::Torso);
    }
    // croup, withers and breast bone
    let [rear, loin, girth, front] = [tr(0), tr(1), tr(2), tr(3)];
    let dog = plan.face.pupil == Pupil::Round;
    s.oval(
        rear.c + v3(0.0, rear.h * 0.45, -0.1 * rear.h),
        v3(0.0, -0.1, 1.0),
        v3(rear.w * 0.8, rear.h * 0.45, rear.h * 1.1),
        k,
        hips,
        Tag::Torso,
    );
    s.limb(
        rear.c + v3(0.0, rear.h * 0.62, 0.0),
        rear.h * 0.32,
        girth.c + v3(0.0, girth.h * 0.66, -0.02 * height),
        girth.h * 0.26,
        k,
        spine,
        Tag::Torso,
    );
    let keel = if dog {
        v3(front.w * 0.6, front.h * 0.5, front.h * 0.36)
    } else {
        v3(front.w * 0.8, front.h * 0.6, front.h * 0.5)
    };
    s.oval(front.c + v3(0.0, -front.h * 0.6, 0.02 * height), v3(0.0, 0.0, 1.0), keel, k, chest, Tag::Torso);
    let _ = loin;

    // --- neck: `neck=` stretches it from its base
    let nk = |i: usize| -> Ring {
        let [y, z, hw, hh] = plan.neck[i];
        let base = v3(0.0, up(plan.neck[0][0]), plan.neck[0][1]);
        Ring { c: base + (v3(0.0, up(y), z) - base) * sh.neck, w: hw * t, h: hh * t }
    };
    let n1 = s.bone("Neck1", Some(chest), nk(0).c);
    let n2 = s.bone("Neck2", Some(n1), nk(1).c);
    let head = s.bone("Head", Some(n2), nk(2).c);
    s.span(nk(0), nk(1), k, n1, Tag::Neck);
    s.span(nk(1), nk(2), k * 0.7, n2, Tag::Neck);
    for sx in [1.0f32, -1.0] {
        // the muscle from behind the ear to the shoulder
        let a = nk(2).c + v3(sx * nk(2).w * 0.6, -nk(2).h * 0.4, 0.0);
        let b = v3(sx * plan.front[0][0] * w, up(plan.front[0][1]), plan.front[0][2]);
        let (top, foot) = if dog { (0.42, 0.34) } else { (0.55, 0.55) };
        s.limb(a, nk(2).w * top, b, nk(0).w * foot, k * 0.6, n1, Tag::Neck);
        if dog {
            // the shoulder blade and its point: the forelegs start under them
            let blade = v3(sx * 0.055 * w, up(0.61), 0.345);
            let point = v3(sx * 0.092 * w, up(0.46), 0.455);
            s.muscle(blade, point, 0.026 * t, 0.05 * t, k * 0.45, chest, Tag::Torso);
            s.oval(point, v3(0.0, 0.0, 1.0), v3(0.028, 0.036, 0.032) * t, k * 0.35, chest, Tag::Torso);
        }
    }
    if dog {
        // the arched crest of the neck, from behind the ears to the withers
        let ridge = [
            nk(2).c + v3(0.0, nk(2).h * 0.45, -0.012),
            nk(1).c + v3(0.0, nk(1).h * 0.72, -0.016),
            nk(0).c + v3(0.0, nk(0).h * 0.56, -0.055),
        ];
        s.limb(ridge[0], 0.026 * t, ridge[1], 0.036 * t, k * 0.6, n2, Tag::Neck);
        s.limb(ridge[1], 0.036 * t, ridge[2], 0.03 * t, k * 0.6, n1, Tag::Neck);
    }
    s.spine.extend([(girth.c, girth.h, chest), (nk(0).c, nk(0).h, n1), (nk(1).c, nk(1).h, n2)]);
    // a skin fold reads as a seam in fur: only the cow has them
    if plan.hoof {
        s.fold(nk(0).c.lerp(nk(1).c, 0.2), nk(1).c - nk(0).c, nk(0).h * 0.8);
    }
    head_of(s, sh, plan, nk(2).c, head);
    tail_of(s, sh, plan, &up, hips);

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let q = |p: [f32; 3]| v3(sx * p[0] * w, up(p[1]), p[2]);
        leg(s, plan, side, hips, q(plan.hind[0]), [q(plan.hind[1]), q(plan.hind[2]), q(plan.hind[3])], t, true);
        leg(s, plan, side, chest, q(plan.front[0]), [q(plan.front[1]), q(plan.front[2]), q(plan.front[3])], t, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn leg(s: &mut Sculpt, plan: &Plan, side: &str, parent: usize, top: V3, joints: [V3; 3], t: f32, hind: bool) {
    let [mid, low, ball] = joints;
    let names = if hind { ["Thigh", "Shin", "Foot", "Toes"] } else { ["UpperArm", "Forearm", "Hand", "Fingers"] };
    let a = s.bone(&format!("{side}{}", names[0]), Some(parent), top);
    let b = s.bone(&format!("{side}{}", names[1]), Some(a), mid);
    let c = s.bone(&format!("{side}{}", names[2]), Some(b), low);
    let d = s.bone(&format!("{side}{}", names[3]), Some(c), ball);
    let g = plan.girth;
    let (r0, r1, r2) = if hind { (g[0] * t, g[1] * t, g[2] * t) } else { (g[3] * t, g[4] * t, g[5] * t) };
    let k = r1 * 1.1;
    // upper part: the big muscle, wider along the body than across it
    let lift = (mid - top).len() * 0.28;
    s.muscle(top + v3(0.0, lift, if hind { -r0 * 0.5 } else { -r0 * 0.3 }), mid, r0 * 0.85, r0 * 1.45, k, a, Tag::Leg);
    s.limb(top, r0, mid, r1 * 1.5, k, a, Tag::Leg);
    let knee = if plan.hoof { 1.0 } else { 0.8 };
    s.oval(mid, mid - low, v3(r1 * 1.3, r1 * 1.4, r1 * 1.5) * knee, k * 0.6, b, Tag::Leg);
    s.limb(mid, r1 * 1.5, low, r1 * 0.85, k * 0.6, b, Tag::Shank);
    s.muscle(mid.lerp(low, 0.02), mid.lerp(low, 0.6), r1 * 1.05, r1 * 1.55, k * 0.5, b, Tag::Shank);
    // the point of the hock or elbow
    let back = v3(0.0, 0.0, -r1);
    let knob = if hind { low } else { mid };
    s.oval(
        knob + back * 0.45 + v3(0.0, r1 * 0.45, 0.0),
        v3(0.0, 1.0, -0.4),
        v3(r1 * 0.5 * knee, r1 * 0.55 * knee, r1 * 0.85),
        k * 0.6,
        if hind { c } else { b },
        Tag::Shank,
    );
    s.limb(low, r1 * 0.9, ball, r2, k * 0.5, c, Tag::Shank);
    let heel = if plan.hoof { 1.0 } else { 0.72 };
    s.oval(low, mid - low, v3(r1, r1, r1 * 1.15) * heel, k * 0.4, c, Tag::Shank);
    if plan.hoof {
        s.fold(mid, low - mid, r1 * 2.0);
        s.fold(low, ball - low, r1 * 1.5);
        hoof(s, ball, r2, d);
    } else {
        paw(s, plan.claws, ball, r2 * plan.paw, d);
    }
    s.focus(v3(ball.x, ball.y, ball.z + r2), r2 * 3.5, 2.2);
}

/// Cloven hoof under a fetlock.
fn hoof(s: &mut Sculpt, fetlock: V3, r: f32, bone: usize) {
    let coronet = v3(fetlock.x, fetlock.y * 0.55, fetlock.z + r * 0.9);
    s.oval(fetlock, v3(0.0, 1.0, 0.0), v3(r * 1.15, r * 1.3, r * 1.2), r * 0.5, bone, Tag::Foot);
    s.limb(fetlock, r * 0.95, coronet, r, r * 0.4, bone, Tag::Foot);
    let toe = v3(coronet.x, r * 0.25, coronet.z + r);
    s.limb(coronet, r * 1.1, toe, r * 1.45, r * 0.15, bone, Tag::Hoof);
    s.cut(Prim::oval(
        v3(coronet.x, -3.0 * r, toe.z),
        v3(0.0, 0.0, 1.0),
        v3(3.5 * r, 3.0 * r, 3.5 * r),
        r * 0.05,
        bone,
        Tag::Hoof,
    ));
    // the cleft between the two claws
    s.cut(Prim::oval(
        v3(coronet.x, r * 0.5, toe.z + r * 1.3),
        v3(0.0, 0.0, 1.0),
        v3(r * 0.14, r * 1.4, r * 1.5),
        r * 0.2,
        bone,
        Tag::Hoof,
    ));
    s.fold(fetlock, coronet - fetlock, r * 1.4);
}

fn paw(s: &mut Sculpt, claws: bool, ball: V3, r: f32, bone: usize) {
    let c = v3(ball.x, r * 0.8, ball.z + r * 0.3);
    s.oval(c, v3(0.0, 0.0, 1.0), v3(r * 1.2, r * 0.85, r * 1.35), r * 0.5, bone, Tag::Foot);
    s.oval(c - v3(0.0, r * 0.45, r * 0.4), v3(0.0, 0.0, 1.0), v3(r * 0.85, r * 0.35, r * 0.8), r * 0.3, bone, Tag::Pad);
    let mut m = Mesh::default();
    for i in 0..4 {
        let x = i as f32 - 1.5;
        let fwd = r * (1.12 - 0.17 * x.abs());
        let toe = v3(c.x + x * r * 0.44, r * 0.46, c.z + fwd);
        s.oval(toe, v3(x * 0.04, -0.2, 1.0), v3(r * 0.27, r * 0.4, r * 0.45), r * 0.14, bone, Tag::Foot);
        if claws {
            let base = toe + v3(0.0, r * 0.1, r * 0.34);
            m.append(&parts::thorn(
                base,
                base + v3(0.0, 0.0, r * 0.17),
                v3(base.x, r * 0.16, base.z + r * 0.2),
                r * 0.075,
                5,
                3,
            ));
        }
    }
    s.shell("claws", m, Paint::Claw, Some(bone));
}

fn head_of(s: &mut Sculpt, sh: &Shape, plan: &Plan, top: V3, head: usize) {
    let face = &plan.face;
    let h = Frame::new(top, face.down, face.len * (0.75 + 0.25 * sh.snout), sh.snout * face.reach);
    let l = h.len;
    let jaw_t = sh.jaw.clamp(0.4, 1.6);
    s.head = Some((h, head));
    let [sw, sh2] = face.skull;
    let [mw, mh] = face.muzzle;
    let [nw, nh] = face.nose;
    let st = face.stop;
    let dip = face.dip;
    let cat = face.pupil == Pupil::Slit;
    // cranium, forehead, muzzle
    s.oval(h.p(0.24, 0.01, 0.0), h.f, v3(sw * l, sh2 * l, face.crown * l), 0.07 * l, head, Tag::Head);
    let section = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l, h: hh * l };
    s.span(section(0.3, -0.02, sw * 0.82, sh2 * 0.85), section(st, -0.045 - dip, mw, mh), 0.07 * l, head, Tag::Head);
    s.span(section(st, -0.045 - dip, mw, mh), section(0.9, -0.055 - dip, nw, nh), 0.05 * l, head, Tag::Snout);
    for sx in [1.0f32, -1.0] {
        // cheek, brow and the whisker pad
        let pad = face.cheek * l;
        s.oval(h.p(0.36, -0.08, sx * sw * 0.55), h.f, v3(0.1 * pad, 0.12 * pad, 0.18 * l), 0.05 * l, head, Tag::Head);
        if face.brow {
            let (a, b) = (
                h.p(face.eye[0] - 0.14, face.eye[1] + face.eye[2] * 1.4, sx * sw * 0.5),
                h.p(face.eye[0] + 0.06, face.eye[1] + face.eye[2] * 1.1, sx * sw * 0.4),
            );
            s.limb(a, h.d(0.03), b, h.d(0.024), 0.07 * l, head, Tag::Head);
        }
        s.oval(
            h.p(0.84, -0.095 - dip, sx * nw * 0.55),
            h.f,
            v3(nw * 0.55 * l, nh * 0.6 * l, 0.11 * l),
            0.03 * l,
            head,
            Tag::Snout,
        );
    }
    let dog = face.pupil == Pupil::Round;
    if dog {
        // the angle of the jaw: it stands out below the neck and draws the throat line
        for sx in [1.0f32, -1.0] {
            s.oval(h.p(0.3, -0.13, sx * sw * 0.52), h.f, v3(0.07 * l, 0.09 * l, 0.13 * l), 0.025 * l, head, Tag::Head);
        }
    }
    if cat {
        // nose bridge, cheeks and the two whisker pads: without them the face is a ball
        s.limb(h.p(0.5, 0.045, 0.0), h.d(0.07), h.p(0.95, -0.02, 0.0), h.d(0.036), 0.05 * l, head, Tag::Head);
        for sx in [1.0f32, -1.0] {
            let cheek = v3(0.11 * l, 0.1 * l, 0.15 * l);
            s.oval(h.p(0.42, -0.12, sx * 0.25), h.f, cheek, 0.045 * l, head, Tag::Head);
            let pad = v3(0.088 * l, 0.07 * l, 0.085 * l);
            s.oval(h.p(0.92, -0.098, sx * 0.074), h.f, pad, 0.022 * l, head, Tag::Snout);
        }
    }
    // the bare nose
    let tip = if cat {
        0.99
    } else if dog {
        1.035
    } else {
        0.97
    };
    s.oval(
        h.p(tip, -0.035 - dip, 0.0),
        h.f,
        v3(nw * 0.62 * l, nh * 0.5 * l, if dog { 0.026 } else { 0.038 } * l) * face.tip,
        0.018 * l,
        head,
        Tag::Nose,
    );
    for sx in [1.0f32, -1.0] {
        if cat {
            break;
        }
        let dir = v3(sx * 0.6, 0.0, 0.0) + h.f * 0.8;
        if let Some(at) = s.hit(h.p(0.9, -0.03 - dip, sx * nw * 0.3), dir.norm(), l) {
            s.cut(Prim::oval(
                at,
                dir,
                v3(0.022 * l, 0.028 * l, 0.045 * l) * if dog { 0.95 } else { 1.0 },
                0.008 * l,
                head,
                Tag::Nose,
            ));
        }
    }
    // --- lower jaw
    let hinge = h.p(0.26, -0.13, 0.0);
    let jaw = s.bone("Jaw", Some(head), hinge);
    let low = -0.045 - dip - mh * 0.9;
    let js = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l * jaw_t, h: hh * l * jaw_t };
    s.span(js(0.3, -0.15, sw * 0.45, 0.075), js(0.62, low, mw * 0.72, 0.055), 0.025 * l, jaw, Tag::Jaw);
    s.span(js(0.62, low, mw * 0.72, 0.055), js(0.88, low + 0.012, nw * 0.62, 0.035), 0.015 * l, jaw, Tag::Jaw);
    if cat {
        let chin = v3(0.072 * l, 0.048 * l, 0.07 * l);
        s.oval(h.p(0.84, -0.19, 0.0), h.f, chin, 0.02 * l, jaw, Tag::Jaw);
    }
    for sx in [1.0f32, -1.0] {
        let long = [
            (0.97, -0.085 - dip, 0.01),
            (0.9, low + 0.052, nw * 0.72),
            (0.68, low + 0.065, mw * 0.86),
            (if dog { 0.46 } else { 0.52 }, low + 0.075, mw * 0.9),
        ];
        if cat {
            // from under the nose down and a little out, laid onto the pads and the chin
            let line: Vec<V3> = [(-0.095, 0.003), (-0.135, 0.005), (-0.157, 0.036), (-0.157, 0.064)]
                .iter()
                .filter_map(|&(v, w)| s.hit(h.p(0.6, v, sx * w), h.f, l))
                .collect();
            for w in line.windows(2) {
                s.cut(Prim::cone(w[0], w[1], h.d(0.008), h.d(0.007), 1.0, 0.006 * l, head, Tag::Lip));
            }
            continue;
        }
        for w in long.windows(2) {
            let (a, b) = (h.p(w[0].0, w[0].1, sx * w[0].2), h.p(w[1].0, w[1].1, sx * w[1].2));
            let r = if dog { 1.3 } else { 1.0 };
            s.cut(Prim::cone(a, b, h.d(0.012) * r, h.d(0.011) * r, 0.6, 0.012 * l, head, Tag::Lip));
        }
    }
    let [eu, ev, er] = face.eye;
    let er = er * sh.breed.eye;
    if cat || dog {
        parts::almond_eyes(
            s,
            &h,
            [eu, ev],
            h.d(er),
            face.pupil,
            head,
            if cat { &parts::CAT_EYE } else { &parts::DOG_EYE },
        );
    } else {
        parts::eyes(s, &h, eu, ev, h.d(er), face.pupil, head);
    }
    ears(s, sh, &h, face, head);
    s.focus(h.p(0.55, -0.02, 0.0), 0.65 * l, 5.0);
    s.focus(h.p(0.15, 0.35, 0.0), 0.35 * l, 3.0);
}

fn ears(s: &mut Sculpt, sh: &Shape, h: &Frame, face: &Face, head: usize) {
    let l = h.len;
    let ([u, v, w], [out, rise, fwd], length, half) = face.ear;
    if face.pupil != Pupil::Bar {
        return pricked_ears(s, sh, h, face, head);
    }
    let waist = 0.82;
    for sx in [1.0f32, -1.0] {
        let root = h.p(u, v, sx * w);
        let dir = (v3(sx * out, rise, 0.0) + h.f * fwd).norm();
        let ear = s.bone(if sx > 0.0 { "EarLeft" } else { "EarRight" }, Some(head), root);
        let belly = root + dir * h.d(length * 0.42);
        let tip = root + dir * h.d(length);
        // flat: wide across, thin front to back
        let flat = |a: V3, ra: f32, b: V3, rb: f32| Prim::cone(a, b, ra, rb, 0.55, 0.025 * l, ear, Tag::Ear);
        s.l.add.push(flat(root, h.d(half), belly, h.d(half * waist)));
        s.l.add.push(flat(belly, h.d(half * waist), tip, h.d(half * 0.1)));
        let front = (v3(sx * 0.3, -0.1, 0.0) + h.f).norm();
        s.cut(Prim::oval(
            belly + front * h.d(half * 0.75),
            dir,
            v3(half * 0.67 * waist * l, half * 0.55 * waist * l, length * 0.38 * l),
            0.008 * l,
            ear,
            Tag::Ear,
        ));
    }
}

/// Upright ears of a dog or cat: thin triangles whose open side looks ahead and a little outward.
fn pricked_ears(s: &mut Sculpt, sh: &Shape, h: &Frame, face: &Face, head: usize) {
    let l = h.len;
    let ([u, v, w], [out, rise, fwd], length, half) = face.ear;
    let [long, round] = sh.breed.ear;
    let length = length * long;
    let blunt = |pointed: f32, blunt: f32| pointed + (blunt - pointed) * round;
    let thick = 0.043 * l;
    for sx in [1.0f32, -1.0] {
        let root = h.p(u, v, sx * w);
        let dir = (v3(sx * out, rise, 0.0) + h.f * fwd).norm();
        let ear = s.bone(if sx > 0.0 { "EarLeft" } else { "EarRight" }, Some(head), root);
        let open = (v3(sx * 0.42, 0.0, 0.0) + h.f).norm();
        let open = (open - dir * open.dot(dir)).norm();
        let at = |t: f32| root + dir * (t * length * l);
        // (share of the length, half width, half thickness): widest low down, then straight to the tip
        let shape = [
            (-0.1, 0.8, 1.35),
            (0.24, 1.0, 1.1),
            (0.55, blunt(0.7, 0.98), 0.85),
            (0.84, blunt(0.31, 0.78), 0.6),
            (1.0, blunt(0.1, 0.5), 0.42),
        ];
        for (i, p) in shape.windows(2).enumerate() {
            let [(ta, wa, da), (tb, wb, db)] = [p[0], p[1]].map(|(t, w, d)| (t, w * half * l, d * thick));
            let flat = ((da + db) / (wa + wb)).min(1.0);
            let k = if i == 0 { 0.05 * l } else { 0.012 * l };
            let blade = Prim::cone(at(ta), at(tb), (wa * da).sqrt(), (wb * db).sqrt(), flat, k, ear, Tag::Ear);
            s.l.add.push(blade.turned(open));
        }
        s.focus(at(0.5), 0.62 * length * l, 6.0);
        for (t, wide, long) in [(0.38, 0.7, 0.26), (0.6, 0.42, 0.26)] {
            let r = v3(wide * half * l, 1.2 * thick, long * length * l);
            s.cut(Prim::oval(at(t) + open * (1.0 * thick), dir, r, 0.012 * l, ear, Tag::Ear).turned(open));
        }
    }
}

fn tail_of(s: &mut Sculpt, sh: &Shape, plan: &Plan, up: &dyn Fn(f32) -> f32, hips: usize) {
    let at = |i: usize| {
        let root = v3(0.0, up(plan.tail[0][0]), plan.tail[0][1]);
        let p = v3(0.0, up(plan.tail[i][0]), plan.tail[i][1]);
        root + (p - root) * sh.tail
    };
    let [r0, r1] = plan.tail_r;
    let r = |i: usize| r0 + (r1 - r0) * i as f32 / 3.0;
    // one smooth curve through the four points (`u` = 0..3), so no joint shows as a kink
    let point = |i: i32| match i {
        -1 => at(0) * 2.0 - at(1),
        4 => at(3) * 2.0 - at(2),
        _ => at(i as usize),
    };
    let spine = |u: f32| {
        let i = (u.max(0.0) as i32).min(2);
        let t = u - i as f32;
        let [a, b, c, d] = [point(i - 1), point(i), point(i + 1), point(i + 2)];
        let bend = a * 2.0 - b * 5.0 + c * 4.0 - d;
        let turn = b * 3.0 - a - c * 3.0 + d;
        (b * 2.0 + (c - a) * t + bend * (t * t) + turn * (t * t * t)) * 0.5
    };
    // thickest in the first half and out to a soft point; a smooth tail only narrows at the end
    let full = |u: f32| {
        let x = u / 3.0;
        if plan.bush <= 1.0 {
            return (r0 + (r1 - r0) * x) * (1.0 - 0.35 * smoothstep(0.85, 1.0, x));
        }
        let peak = r0 * plan.bush;
        if x < 0.4 {
            r0 + (peak - r0) * smoothstep(0.0, 0.4, x)
        } else {
            let out = (x - 0.4) / 0.6;
            r1 + (peak - r1) * (1.0 - out * out)
        }
    };
    // the extra fur hangs on the underside: the top line stays that of the bare tail
    let centre = |u: f32| {
        let along = (spine(u + 0.05) - spine(u - 0.05)).norm();
        let under = v3(0.0, along.z, -along.y);
        let core = r0 + (r1 - r0) * u / 3.0;
        spine(u) + under * (full(u) - core).max(0.0)
    };
    let mut bone = hips;
    for i in 0..3 {
        bone = s.bone(&format!("Tail{}", i + 1), Some(bone), at(i));
        if plan.hoof {
            s.limb(at(i), r(i), at(i + 1), r(i + 1), r(1) * 0.6, bone, Tag::Tail);
            continue;
        }
        for j in 0..3 {
            let (a, b) = (i as f32 + j as f32 / 3.0, i as f32 + (j + 1) as f32 / 3.0);
            let k = if i + j == 0 { r(1) * 0.6 } else { full(b) * 0.15 };
            s.limb(centre(a), full(a), centre(b), full(b), k, bone, Tag::Tail);
        }
    }
    s.tail_end = Some(at(3));
}

fn whiskers(s: &mut Sculpt) {
    let Some((h, head)) = s.head else { return };
    let mut m = Mesh::default();
    for sx in [1.0f32, -1.0] {
        for i in 0..3 {
            // the root sits inside the whisker pad, so no hair hangs in the air
            let root = h.p(0.84, -0.075 - 0.028 * i as f32, sx * 0.09);
            let end = root + v3(sx * h.d(0.6), h.d(0.06 - 0.09 * i as f32), 0.0) - h.f * h.d(0.12);
            let mid = root.lerp(end, 0.5) + h.f * h.d(0.1);
            m.append(&parts::tube(
                &curve(root, mid, end, 5)
                    .iter()
                    .enumerate()
                    .map(|(k, p)| {
                        let r = h.d(0.006) * (1.0 - k as f32 / 6.0);
                        (*p, r, r)
                    })
                    .collect::<Vec<_>>(),
                3,
                None,
            ));
        }
    }
    s.shell("whiskers", m, Paint::Tooth, Some(head));
}

/// A lion's mane: rings of locks from around the face down to the shoulders, and the tuft of the tail.
fn ruff(s: &mut Sculpt) {
    let Some((h, _)) = s.head else { return };
    let l = h.len;
    let find = |s: &Sculpt, n: &str| s.bones.iter().position(|b| b.name == n).map(|i| (i, s.bones[i].head));
    let (Some((n1, base)), Some((tail, from))) = (find(s, "Neck1"), find(s, "Tail3")) else { return };
    // fur stands thick under the locks, so none of them bridges a gap
    let (top, low) = (h.p(0.12, -0.06, 0.0), base + v3(0.0, -0.05 * l, 0.02 * l));
    s.limb(top, 0.4 * l, low, 0.5 * l, 0.12 * l, n1, Tag::Neck);
    let mut m = Mesh::default();
    let left = v3(1.0, 0.0, 0.0);
    let rings = 7usize;
    for j in 0..rings {
        // finer beside the face, where a camera comes close
        let (count, wide) = if j < 3 { (38usize, 0.058) } else { (20, 0.1) };
        let t = j as f32 / (rings - 1) as f32;
        // around the face first, then along the neck
        let c = h.p(0.36, -0.06, 0.0).lerp(low - (top - low).norm() * (0.1 * l), t);
        let axis = (h.f * (1.0 - t) + (top - low).norm() * t).norm();
        let up = axis.cross(left);
        let up = if up.y < 0.0 { up * -1.0 } else { up };
        for i in 0..count {
            let id = j * 40 + i;
            let a = (i as f32 + 0.5 * (j % 2) as f32 + 0.35 * jitter(id, 21)) / count as f32 * std::f32::consts::TAU;
            let out = (up * a.cos() + left * a.sin()).norm();
            // over the forehead the hair line lies further back than beside the cheeks
            let start = c - axis * ((0.1 * a.cos().max(0.0) + 0.05 * jitter(id, 23)) * l);
            let Some(on) = s.hit(start, out, 2.0 * l) else { continue };
            // the hair around the face stands off, that of the neck lies and hangs
            // lower on the crown, so the ears look out
            let stand = (0.3 - 0.16 * t + 0.07 * jitter(id, 24)) * (1.0 - 0.5 * a.cos().max(0.0));
            let long = (0.6 + 0.3 * t + 0.16 * jitter(id, 22)) * l;
            let drop = v3(0.05 * jitter(id, 25), -1.0, 0.0) * (0.25 + 0.75 * t) + left * (0.18 * jitter(id, 26));
            let back = axis * -1.0;
            let bend = on + out * (1.5 * stand * l) + back * (0.32 * long);
            let end = on + out * (0.7 * stand * l) + back * (0.86 * long) + drop * (0.45 * long);
            let path = curve(on - out * (0.05 * l), bend, end, 5);
            m.append(&lock(&path, wide * (1.0 + 0.3 * jitter(id, 27)) * l, axis.cross(out).norm()));
        }
    }
    s.shell("mane", m, Paint::Mane, None);
    let Some(end) = s.tail_end else { return };
    let along = (end - from).norm();
    let mut tuft = Mesh::default();
    for i in 0..10 {
        let a = i as f32 * 2.4;
        let side = (left * a.cos() + along.cross(left) * a.sin()).norm();
        let to = end + along * (l * (0.42 + 0.1 * jitter(i, 41))) + side * (0.05 * l);
        let path =
            curve(end - along * (0.12 * l) + side * (0.03 * l), end + along * (0.1 * l) + side * (0.16 * l), to, 5);
        tuft.append(&lock(&path, 0.07 * l, along.cross(side)));
    }
    s.shell("mane", tuft, Paint::Mane, Some(tail));
}

/// Udder, horns, hip bones, dewlap and the tail tuft of a cow.
fn cow_extras(s: &mut Sculpt, sh: &Shape) {
    let w = sh.bulk;
    let lift = 0.94 * (sh.leg - 1.0);
    let find = |s: &Sculpt, n: &str| s.bones.iter().position(|b| b.name == n).unwrap_or(0);
    let (hips, chest, neck) = (find(s, "Hips"), find(s, "Chest"), find(s, "Neck1"));
    for sx in [1.0f32, -1.0] {
        s.limb(
            v3(sx * 0.2 * w, 1.39 + lift, 0.08),
            0.05,
            v3(sx * 0.08, 1.42 + lift, -0.22),
            0.04,
            0.16,
            hips,
            Tag::Torso,
        );
    }
    if sh.breed.udder {
        s.oval(v3(0.0, 0.74 + lift, 0.17), v3(0.0, 0.0, 1.0), v3(0.17 * w, 0.13, 0.2), 0.07, hips, Tag::Udder);
        for (x, z) in [(0.085f32, 0.09f32), (-0.085, 0.09), (0.085, 0.27), (-0.085, 0.27)] {
            s.limb(v3(x, 0.66 + lift, z), 0.028, v3(x * 1.1, 0.55 + lift, z), 0.018, 0.015, hips, Tag::Udder);
        }
    }
    // the loose skin hanging from throat to breast
    s.limb(v3(0.0, 1.14 + lift, 1.4), 0.04, v3(0.0, 0.73 + lift, 1.14), 0.06, 0.08, neck, Tag::Neck);
    s.limb(v3(0.0, 0.73 + lift, 1.14), 0.06, v3(0.0, 0.66 + lift, 0.82), 0.05, 0.1, chest, Tag::Torso);
    let size = sh.horns;
    if let Some((h, head)) = s.head
        && size > 0.01
    {
        let mut m = Mesh::default();
        for sx in [1.0f32, -1.0] {
            let base = h.p(0.13, 0.13, sx * 0.13);
            let mid = base + v3(sx * h.d(0.34), h.d(0.02), 0.0) * size;
            let tip = base + (v3(sx * h.d(0.4), h.d(0.27), 0.0) + h.f * h.d(0.1)) * size;
            m.append(&parts::thorn(base, mid, tip, h.d(0.055), 8, 8));
        }
        s.shell("horns", m, Paint::Horn, Some(head));
    }
    let tail3 = find(s, "Tail3");
    let end = s.bones[tail3].head + v3(0.0, -0.28 * sh.tail, 0.0);
    let mut tuft = Mesh::default();
    for i in 0..12 {
        let a = i as f32 * 2.4;
        let out = v3(a.cos(), 0.0, a.sin());
        let from = end + v3(0.0, 0.06, 0.0) + out * 0.02;
        let to = end + v3(0.0, -0.24 - 0.06 * jitter(i, 41), 0.0) + out * 0.045;
        tuft.append(&lock(&curve(from, end + out * 0.075, to, 5), 0.02, out.cross(v3(0.0, 1.0, 0.0))));
    }
    s.shell("mane", tuft, Paint::Mane, Some(tail3));
}
