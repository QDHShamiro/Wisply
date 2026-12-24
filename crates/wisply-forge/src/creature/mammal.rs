//! Dog, cat and cow from one four-legged mammal plan: a table of joints and sizes per species,
//! then paws or hooves, a head with ears and a tail.

use super::field::{Prim, Tag};
use super::hair::{curve, jitter, lock};
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use crate::math::{V3, v3};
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
    eye: [f32; 3],
    pupil: Pupil,
    /// how far the face reaches in front of the eyes (a cat's is short)
    reach: f32,
    /// a brow ridge over the eye
    brow: bool,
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
    /// tail points (y, z) from the root, radius at the root and tip
    tail: [[f32; 2]; 4],
    tail_r: [f32; 2],
    face: Face,
}

fn dog() -> Plan {
    Plan {
        trunk: [
            [0.55, -0.02, 0.085, 0.095],
            [0.54, 0.15, 0.078, 0.088],
            [0.5, 0.34, 0.108, 0.15],
            [0.53, 0.47, 0.085, 0.12],
        ],
        neck: [[0.57, 0.46, 0.066, 0.1], [0.69, 0.57, 0.048, 0.068], [0.77, 0.65, 0.043, 0.052]],
        hind: [[0.072, 0.52, 0.0], [0.09, 0.34, 0.1], [0.08, 0.17, -0.08], [0.08, 0.036, -0.035]],
        front: [[0.072, 0.47, 0.45], [0.084, 0.33, 0.39], [0.075, 0.12, 0.425], [0.075, 0.036, 0.455]],
        girth: [0.062, 0.027, 0.02, 0.05, 0.029, 0.022],
        hoof: false,
        claws: true,
        tail: [[0.57, -0.08], [0.47, -0.21], [0.34, -0.28], [0.26, -0.39]],
        tail_r: [0.035, 0.012],
        face: Face {
            len: 0.25,
            down: 14.0,
            skull: [0.24, 0.21],
            stop: 0.46,
            muzzle: [0.135, 0.13],
            nose: [0.1, 0.095],
            eye: [0.43, 0.06, 0.052],
            pupil: Pupil::Round,
            reach: 1.0,
            brow: true,
            ear: ([0.14, 0.14, 0.17], [0.3, 1.0, 0.0], 0.4, 0.125),
        },
    }
}

fn cat() -> Plan {
    Plan {
        trunk: [
            [0.242, -0.01, 0.046, 0.054],
            [0.235, 0.07, 0.044, 0.05],
            [0.228, 0.165, 0.052, 0.064],
            [0.242, 0.228, 0.043, 0.052],
        ],
        neck: [[0.255, 0.225, 0.034, 0.045], [0.295, 0.262, 0.028, 0.034], [0.322, 0.29, 0.027, 0.03]],
        hind: [[0.036, 0.228, 0.0], [0.047, 0.15, 0.047], [0.043, 0.072, -0.038], [0.043, 0.017, -0.012]],
        front: [[0.036, 0.205, 0.218], [0.042, 0.14, 0.188], [0.038, 0.052, 0.208], [0.038, 0.017, 0.224]],
        girth: [0.031, 0.013, 0.011, 0.024, 0.014, 0.012],
        hoof: false,
        claws: false,
        tail: [[0.25, -0.05], [0.215, -0.14], [0.215, -0.24], [0.255, -0.33]],
        tail_r: [0.019, 0.012],
        face: Face {
            len: 0.105,
            down: 6.0,
            skull: [0.4, 0.33],
            stop: 0.62,
            muzzle: [0.25, 0.18],
            nose: [0.17, 0.12],
            eye: [0.6, 0.05, 0.082],
            pupil: Pupil::Slit,
            reach: 0.55,
            brow: false,
            ear: ([0.22, 0.22, 0.25], [0.4, 1.0, 0.1], 0.46, 0.18),
        },
    }
}

fn cow() -> Plan {
    Plan {
        trunk: [[1.24, -0.03, 0.27, 0.24], [1.14, 0.3, 0.31, 0.36], [1.08, 0.75, 0.33, 0.46], [1.13, 1.04, 0.23, 0.34]],
        neck: [[1.18, 1.05, 0.17, 0.3], [1.27, 1.32, 0.12, 0.2], [1.34, 1.52, 0.11, 0.14]],
        hind: [[0.2, 1.15, 0.0], [0.25, 0.82, 0.18], [0.22, 0.52, -0.11], [0.21, 0.16, -0.06]],
        front: [[0.21, 0.98, 1.08], [0.23, 0.74, 0.95], [0.19, 0.42, 1.0], [0.19, 0.16, 1.0]],
        girth: [0.16, 0.065, 0.052, 0.13, 0.068, 0.052],
        hoof: true,
        claws: false,
        tail: [[1.42, -0.27], [1.12, -0.37], [0.72, -0.38], [0.42, -0.37]],
        tail_r: [0.05, 0.022],
        face: Face {
            len: 0.56,
            down: 42.0,
            skull: [0.21, 0.19],
            stop: 0.45,
            muzzle: [0.15, 0.14],
            nose: [0.175, 0.13],
            eye: [0.3, 0.045, 0.045],
            pupil: Pupil::Bar,
            reach: 1.0,
            brow: true,
            ear: ([0.1, 0.07, 0.18], [1.0, 0.1, 0.05], 0.36, 0.1),
        },
    }
}

pub(super) fn build_dog(s: &mut Sculpt, sh: &Shape) {
    body(s, sh, &dog());
    bushy_tail(s, 0.035);
}

pub(super) fn build_cat(s: &mut Sculpt, sh: &Shape) {
    body(s, sh, &cat());
    whiskers(s);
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
    s.oval(
        front.c + v3(0.0, -front.h * 0.6, 0.02 * height),
        v3(0.0, 0.0, 1.0),
        v3(front.w * 0.8, front.h * 0.6, front.h * 0.5),
        k,
        chest,
        Tag::Torso,
    );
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
        s.limb(a, nk(2).w * 0.55, b, nk(0).w * 0.55, k * 0.6, n1, Tag::Neck);
    }
    s.spine.extend([(girth.c, girth.h, chest), (nk(0).c, nk(0).h, n1), (nk(1).c, nk(1).h, n2)]);
    s.fold(nk(0).c.lerp(nk(1).c, 0.2), nk(1).c - nk(0).c, nk(0).h * 0.8);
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
    s.oval(mid, mid - low, v3(r1 * 1.3, r1 * 1.4, r1 * 1.5), k * 0.6, b, Tag::Leg);
    s.limb(mid, r1 * 1.5, low, r1 * 0.85, k * 0.6, b, Tag::Shank);
    s.muscle(mid.lerp(low, 0.02), mid.lerp(low, 0.6), r1 * 1.05, r1 * 1.55, k * 0.5, b, Tag::Shank);
    // the point of the hock or elbow
    let back = v3(0.0, 0.0, -r1);
    let knob = if hind { low } else { mid };
    s.oval(
        knob + back * 0.45 + v3(0.0, r1 * 0.45, 0.0),
        v3(0.0, 1.0, -0.4),
        v3(r1 * 0.5, r1 * 0.55, r1 * 0.85),
        k * 0.6,
        if hind { c } else { b },
        Tag::Shank,
    );
    s.limb(low, r1 * 0.9, ball, r2, k * 0.5, c, Tag::Shank);
    s.oval(low, mid - low, v3(r1, r1, r1 * 1.15), k * 0.4, c, Tag::Shank);
    s.fold(mid, low - mid, r1 * 2.0);
    s.fold(low, ball - low, r1 * 1.5);
    if plan.hoof {
        hoof(s, ball, r2, d);
    } else {
        paw(s, plan.claws, ball, r2, d);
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
        let fwd = r * (1.45 - 0.22 * x.abs());
        let toe = v3(c.x + x * r * 0.56, r * 0.48, c.z + fwd);
        s.oval(toe, v3(x * 0.15, -0.2, 1.0), v3(r * 0.34, r * 0.44, r * 0.62), r * 0.12, bone, Tag::Foot);
        if claws {
            let base = toe + v3(0.0, r * 0.12, r * 0.45);
            m.append(&parts::thorn(
                base,
                base + v3(0.0, 0.0, r * 0.38),
                v3(base.x, r * 0.08, base.z + r * 0.45),
                r * 0.17,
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
    let cat = face.pupil == Pupil::Slit;
    // cranium, forehead, muzzle
    s.oval(h.p(0.24, 0.01, 0.0), h.f, v3(sw * l, sh2 * l, 0.27 * l), 0.07 * l, head, Tag::Head);
    let section = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l, h: hh * l };
    s.span(section(0.3, -0.02, sw * 0.82, sh2 * 0.85), section(st, -0.045, mw, mh), 0.07 * l, head, Tag::Head);
    s.span(section(st, -0.045, mw, mh), section(0.9, -0.055, nw, nh), 0.05 * l, head, Tag::Snout);
    for sx in [1.0f32, -1.0] {
        // cheek, brow and the whisker pad
        s.oval(h.p(0.36, -0.08, sx * sw * 0.55), h.f, v3(0.1 * l, 0.12 * l, 0.18 * l), 0.05 * l, head, Tag::Head);
        if face.brow {
            let (a, b) = (
                h.p(face.eye[0] - 0.14, face.eye[1] + face.eye[2] * 1.4, sx * sw * 0.5),
                h.p(face.eye[0] + 0.06, face.eye[1] + face.eye[2] * 1.1, sx * sw * 0.4),
            );
            s.limb(a, h.d(0.03), b, h.d(0.024), 0.07 * l, head, Tag::Head);
        }
        s.oval(
            h.p(0.84, -0.095, sx * nw * 0.55),
            h.f,
            v3(nw * 0.55 * l, nh * 0.6 * l, 0.11 * l),
            0.03 * l,
            head,
            Tag::Snout,
        );
    }
    // the bare nose
    let tip = if cat { 0.99 } else { 0.97 };
    s.oval(h.p(tip, -0.035, 0.0), h.f, v3(nw * 0.62 * l, nh * 0.5 * l, 0.06 * l), 0.018 * l, head, Tag::Nose);
    for sx in [1.0f32, -1.0] {
        let dir = v3(sx * 0.6, 0.0, 0.0) + h.f * 0.8;
        if let Some(at) = s.hit(h.p(0.9, -0.03, sx * nw * 0.3), dir.norm(), l) {
            s.cut(Prim::oval(at, dir, v3(0.022 * l, 0.028 * l, 0.045 * l), 0.008 * l, head, Tag::Nose));
        }
    }
    // --- lower jaw
    let hinge = h.p(0.26, -0.13, 0.0);
    let jaw = s.bone("Jaw", Some(head), hinge);
    let low = -0.045 - mh * 0.9;
    let js = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l * jaw_t, h: hh * l * jaw_t };
    s.span(js(0.3, -0.15, sw * 0.45, 0.075), js(0.62, low, mw * 0.72, 0.055), 0.025 * l, jaw, Tag::Jaw);
    s.span(js(0.62, low, mw * 0.72, 0.055), js(0.88, low + 0.012, nw * 0.62, 0.035), 0.015 * l, jaw, Tag::Jaw);
    for sx in [1.0f32, -1.0] {
        let line = [
            (0.97, -0.085, 0.01),
            (0.9, low + 0.052, nw * 0.72),
            (0.68, low + 0.065, mw * 0.86),
            (0.52, low + 0.075, mw * 0.9),
        ];
        for w in line.windows(2) {
            let (a, b) = (h.p(w[0].0, w[0].1, sx * w[0].2), h.p(w[1].0, w[1].1, sx * w[1].2));
            s.cut(Prim::cone(a, b, h.d(0.012), h.d(0.011), 0.6, 0.012 * l, head, Tag::Lip));
        }
    }
    parts::eyes(s, &h, face.eye[0], face.eye[1], h.d(face.eye[2]), face.pupil, head);
    ears(s, &h, face, head);
    s.focus(h.p(0.55, -0.02, 0.0), 0.65 * l, 5.0);
    s.focus(h.p(0.15, 0.35, 0.0), 0.35 * l, 3.0);
}

fn ears(s: &mut Sculpt, h: &Frame, face: &Face, head: usize) {
    let l = h.len;
    let ([u, v, w], [out, rise, fwd], length, half) = face.ear;
    for sx in [1.0f32, -1.0] {
        let root = h.p(u, v, sx * w);
        let dir = (v3(sx * out, rise, 0.0) + h.f * fwd).norm();
        let ear = s.bone(if sx > 0.0 { "EarLeft" } else { "EarRight" }, Some(head), root);
        let belly = root + dir * h.d(length * 0.42);
        let tip = root + dir * h.d(length);
        // flat: wide across, thin front to back
        let flat = |a: V3, ra: f32, b: V3, rb: f32| Prim::cone(a, b, ra, rb, 0.55, 0.025 * l, ear, Tag::Ear);
        s.l.add.push(flat(root, h.d(half), belly, h.d(half * 0.82)));
        s.l.add.push(flat(belly, h.d(half * 0.82), tip, h.d(half * 0.12)));
        let front = (v3(sx * 0.3, -0.1, 0.0) + h.f).norm();
        s.cut(Prim::oval(
            belly + front * h.d(half * 0.75),
            dir,
            v3(half * 0.55 * l, half * 0.45 * l, length * 0.38 * l),
            0.008 * l,
            ear,
            Tag::Ear,
        ));
    }
}

fn tail_of(s: &mut Sculpt, sh: &Shape, plan: &Plan, up: &dyn Fn(f32) -> f32, hips: usize) {
    let at = |i: usize| {
        let root = v3(0.0, up(plan.tail[0][0]), plan.tail[0][1]);
        let p = v3(0.0, up(plan.tail[i][0]), plan.tail[i][1]);
        root + (p - root) * sh.tail
    };
    let r = |i: usize| plan.tail_r[0] + (plan.tail_r[1] - plan.tail_r[0]) * i as f32 / 3.0;
    let mut bone = hips;
    for i in 0..3 {
        bone = s.bone(&format!("Tail{}", i + 1), Some(bone), at(i));
        s.limb(at(i), r(i), at(i + 1), r(i + 1), r(1) * 0.6, bone, Tag::Tail);
    }
}

/// Long hair hanging along the tail.
fn bushy_tail(s: &mut Sculpt, len: f32) {
    let tail: Vec<(V3, usize)> = (1..4)
        .filter_map(|i| s.bones.iter().position(|b| b.name == format!("Tail{i}")).map(|k| (s.bones[k].head, k)))
        .collect();
    let mut tail = tail;
    if let [.., (a, _), (b, bone)] = tail[..] {
        tail.push((b + (b - a), bone));
    }
    for (n, pair) in tail.windows(2).enumerate() {
        let (a, bone) = pair[0];
        let b = pair[1].0;
        let mut m = Mesh::default();
        let along = (b - a).norm();
        let side = v3(1.0, 0.0, 0.0);
        let cross = along.cross(side).norm();
        for i in 0..14 {
            let ang = i as f32 * 2.4;
            let out = side * ang.cos() + cross * ang.sin();
            let from = a.lerp(b, (i % 5) as f32 / 5.0) + out * (len * 0.5);
            let tip = from + along * (len * 3.2) + out * (len * (0.5 + 0.2 * jitter(i + n * 20, 31)));
            m.append(&lock(&curve(from, from + out * len + along * len, tip, 4), len * 0.55, out.cross(along)));
        }
        s.shell("mane", m, Paint::Skin, Some(bone));
    }
}

fn whiskers(s: &mut Sculpt) {
    let Some((h, head)) = s.head else { return };
    let mut m = Mesh::default();
    for sx in [1.0f32, -1.0] {
        for i in 0..3 {
            let root = h.p(0.9, -0.08 - 0.035 * i as f32, sx * 0.13);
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

/// Udder, horns, hip bones, dewlap and the tail tuft of a cow.
fn cow_extras(s: &mut Sculpt, sh: &Shape) {
    let w = sh.bulk;
    let lift = 0.94 * (sh.leg - 1.0);
    let find = |s: &Sculpt, n: &str| s.bones.iter().position(|b| b.name == n).unwrap_or(0);
    let (hips, chest, neck) = (find(s, "Hips"), find(s, "Chest"), find(s, "Neck1"));
    for sx in [1.0f32, -1.0] {
        s.limb(
            v3(sx * 0.24 * w, 1.43 + lift, 0.08),
            0.055,
            v3(sx * 0.09, 1.45 + lift, -0.22),
            0.045,
            0.09,
            hips,
            Tag::Torso,
        );
    }
    s.oval(v3(0.0, 0.74 + lift, 0.17), v3(0.0, 0.0, 1.0), v3(0.17 * w, 0.13, 0.2), 0.07, hips, Tag::Udder);
    for (x, z) in [(0.085f32, 0.09f32), (-0.085, 0.09), (0.085, 0.27), (-0.085, 0.27)] {
        s.limb(v3(x, 0.66 + lift, z), 0.028, v3(x * 1.1, 0.55 + lift, z), 0.018, 0.015, hips, Tag::Udder);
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
