//! The two armoured plant eaters. Triceratops: horned skull with a neck frill and a beak.
//! Stegosaurus: two rows of back plates, a tiny head and four tail spikes.

use super::field::{Prim, Tag};
use super::longneck::foot_of;
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

struct Plan {
    /// trunk rings rear to front: (y, z, half width, half height)
    trunk: [[f32; 4]; 4],
    /// neck base, middle, top
    neck: [[f32; 4]; 3],
    /// tail rings from the hip: (y, z, half width, half height)
    tail: [[f32; 4]; 6],
    hind: [[f32; 3]; 4],
    front: [[f32; 3]; 4],
    /// radius of thigh, upper arm and foot
    girth: [f32; 3],
}

const TRICERATOPS: Plan = Plan {
    trunk: [[2.4, -0.05, 0.6, 0.68], [2.05, 0.95, 0.9, 0.95], [1.92, 1.95, 0.76, 0.86], [2.05, 2.6, 0.48, 0.6]],
    neck: [[2.1, 2.55, 0.46, 0.56], [2.25, 2.95, 0.38, 0.45], [2.35, 3.25, 0.36, 0.4]],
    tail: [
        [2.4, -0.05, 0.6, 0.68],
        [2.22, -0.85, 0.38, 0.46],
        [1.92, -1.65, 0.24, 0.29],
        [1.6, -2.4, 0.15, 0.17],
        [1.38, -3.1, 0.085, 0.095],
        [1.3, -3.7, 0.012, 0.014],
    ],
    hind: [[0.55, 2.2, 0.0], [0.7, 1.35, 0.4], [0.66, 0.6, -0.02], [0.66, 0.24, 0.12]],
    front: [[0.62, 1.75, 2.1], [0.9, 1.12, 1.78], [0.78, 0.55, 2.08], [0.76, 0.22, 2.18]],
    girth: [0.42, 0.34, 0.33],
};

const STEGOSAURUS: Plan = Plan {
    trunk: [[2.6, -0.05, 0.5, 0.66], [2.25, 0.85, 0.74, 0.88], [1.78, 1.8, 0.54, 0.68], [1.6, 2.4, 0.33, 0.44]],
    neck: [[1.62, 2.35, 0.3, 0.42], [1.44, 2.95, 0.19, 0.24], [1.4, 3.45, 0.14, 0.16]],
    tail: [
        [2.6, -0.05, 0.5, 0.66],
        [2.52, -0.95, 0.32, 0.43],
        [2.28, -1.9, 0.21, 0.27],
        [2.02, -2.8, 0.14, 0.17],
        [1.86, -3.65, 0.09, 0.11],
        [1.86, -4.5, 0.03, 0.035],
    ],
    hind: [[0.48, 2.3, 0.0], [0.6, 1.45, 0.36], [0.58, 0.6, -0.04], [0.58, 0.23, 0.1]],
    front: [[0.45, 1.45, 2.1], [0.66, 0.92, 1.86], [0.6, 0.45, 2.12], [0.6, 0.18, 2.22]],
    girth: [0.36, 0.24, 0.27],
};

pub(super) fn build_triceratops(s: &mut Sculpt, sh: &Shape) {
    let top = body(s, sh, &TRICERATOPS);
    tri_head(s, sh, top.0, top.1);
}

pub(super) fn build_stegosaurus(s: &mut Sculpt, sh: &Shape) {
    let top = body(s, sh, &STEGOSAURUS);
    small_head(s, sh, top.0, top.1);
    plates(s);
    tail_spikes(s);
}

/// Trunk, neck, tail and legs; returns where the head sits and its bone.
fn body(s: &mut Sculpt, sh: &Shape, plan: &Plan) -> (V3, usize) {
    let low = plan.hind[1][1];
    let up = |y: f32| if y < low { y * sh.leg } else { y + low * (sh.leg - 1.0) };
    let (w, t) = (sh.bulk, sh.bulk.sqrt());
    let of = |r: [f32; 4], k: f32| -> Ring { ring(up(r[0]), r[1], r[2] * k, r[3] * k.sqrt()) };
    let tr = |i: usize| of(plan.trunk[i], w);

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), tr(0).c);
    let spine = s.bone("Spine", Some(hips), tr(1).c);
    let chest = s.bone("Chest", Some(spine), tr(2).c);
    for (i, bone) in [hips, spine, chest].into_iter().enumerate() {
        s.span(tr(i), tr(i + 1), 0.25, bone, Tag::Torso);
    }
    let [rear, girth] = [tr(0), tr(2)];
    for sx in [1.0f32, -1.0] {
        // hip crest and shoulder
        s.limb(
            v3(sx * rear.w * 0.42, rear.c.y + rear.h * 0.82, -0.45),
            0.15,
            v3(sx * rear.w * 0.5, rear.c.y + rear.h * 0.75, 0.55),
            0.13,
            0.18,
            hips,
            Tag::Torso,
        );
        s.muscle(
            v3(sx * girth.w * 0.8, girth.c.y + girth.h * 0.65, girth.c.z - 0.25),
            v3(sx * girth.w * 0.92, girth.c.y - girth.h * 0.3, girth.c.z + 0.35),
            0.18,
            0.34,
            0.14,
            chest,
            Tag::Torso,
        );
    }

    let nk = |i: usize| {
        let r = of(plan.neck[i], t);
        let base = v3(0.0, up(plan.neck[0][0]), plan.neck[0][1]);
        Ring { c: base + (r.c - base) * sh.neck, ..r }
    };
    let n1 = s.bone("Neck1", Some(chest), nk(0).c);
    let n2 = s.bone("Neck2", Some(n1), nk(1).c);
    let head = s.bone("Head", Some(n2), nk(2).c);
    s.span(nk(0), nk(1), 0.16, n1, Tag::Neck);
    s.span(nk(1), nk(2), 0.1, n2, Tag::Neck);
    s.fold(nk(0).c.lerp(nk(1).c, 0.4), nk(1).c - nk(0).c, nk(0).h * 1.1);

    let ta = |i: usize| {
        let r = of(plan.tail[i], t);
        let root = v3(0.0, up(plan.tail[0][0]), plan.tail[0][1]);
        Ring { c: root + (r.c - root) * sh.tail, ..r }
    };
    let mut bone = hips;
    for i in 0..5 {
        if i > 0 {
            bone = s.bone(&format!("Tail{i}"), Some(bone), ta(i).c);
        }
        s.span(ta(i), ta(i + 1), 0.12, bone, Tag::Tail);
        s.spine.push((ta(i).c, ta(i).h, bone));
    }
    let tail1 = s.bones.iter().position(|b| b.name == "Tail1").unwrap_or(hips);
    for sx in [1.0f32, -1.0] {
        let a = v3(sx * 0.3 * w, ta(0).c.y - 0.35, -0.2);
        s.limb(a, plan.girth[0] * 0.75, v3(sx * 0.08, ta(2).c.y - 0.05, ta(2).c.z), 0.1, 0.14, tail1, Tag::Tail);
    }
    s.spine.reverse();
    s.spine.extend([
        (rear.c, rear.h, hips),
        (tr(1).c, tr(1).h, spine),
        (girth.c, girth.h, chest),
        (nk(0).c, nk(0).h, n1),
        (nk(1).c, nk(1).h, n2),
    ]);

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let q = |p: [f32; 3]| v3(sx * p[0] * w, up(p[1]), p[2]);
        limb_of(s, plan, sx, side, hips, plan.hind.map(q), true, t);
        limb_of(s, plan, sx, side, chest, plan.front.map(q), false, t);
    }
    (nk(2).c, head)
}

#[allow(clippy::too_many_arguments)]
fn limb_of(s: &mut Sculpt, plan: &Plan, sx: f32, side: &str, parent: usize, p: [V3; 4], hind: bool, t: f32) {
    let names = if hind { ["Thigh", "Shin", "Foot", "Toes"] } else { ["UpperArm", "Forearm", "Hand", "Fingers"] };
    let [top, mid, low, ball] = p;
    let a = s.bone(&format!("{side}{}", names[0]), Some(parent), top);
    let b = s.bone(&format!("{side}{}", names[1]), Some(a), mid);
    let c = s.bone(&format!("{side}{}", names[2]), Some(b), low);
    let d = s.bone(&format!("{side}{}", names[3]), Some(c), ball);
    let r = plan.girth[if hind { 0 } else { 1 }] * t;
    let foot = plan.girth[2] * t;
    s.muscle(top + v3(0.0, r * 1.1, -r * 0.3), mid, r * 0.95, r * 1.5, r * 0.45, a, Tag::Leg);
    s.limb(top, r, mid, r * 0.72, r * 0.4, a, Tag::Leg);
    s.oval(mid, mid - low, v3(r * 0.7, r * 0.75, r * 0.85), r * 0.3, b, Tag::Leg);
    s.limb(mid, r * 0.75, low, r * 0.55, r * 0.3, b, Tag::Shank);
    s.muscle(mid.lerp(low, 0.05), mid.lerp(low, 0.7), r * 0.5, r * 0.68, r * 0.2, b, Tag::Shank);
    s.limb(low, r * 0.6, ball, foot * 0.7, r * 0.25, c, Tag::Foot);
    s.fold(mid, low - mid, r * 1.3);
    s.fold(low, ball - low, r);
    foot_of(s, sx, ball, foot, if hind { 4 } else { 3 }, d);
    s.focus(v3(ball.x, ball.y, ball.z + foot * 0.6), foot * 1.6, 1.8);
}

/// A hooked beak at the front of a head.
fn beak(s: &mut Sculpt, h: &Frame, from: f32, w: f32, head: usize, jaw: usize) {
    let l = h.len;
    s.limb(h.p(from, -0.02, 0.0), h.d(w), h.p(from + 0.1, -0.055, 0.0), h.d(w * 0.6), 0.015 * l, head, Tag::Beak);
    s.limb(
        h.p(from + 0.1, -0.055, 0.0),
        h.d(w * 0.6),
        h.p(from + 0.13, -0.13, 0.0),
        h.d(w * 0.12),
        0.01 * l,
        head,
        Tag::Beak,
    );
    s.limb(
        h.p(from - 0.04, -0.15, 0.0),
        h.d(w * 0.55),
        h.p(from + 0.07, -0.13, 0.0),
        h.d(w * 0.18),
        0.01 * l,
        jaw,
        Tag::Beak,
    );
}

/// The mouth line along both cheeks, back from the beak.
fn mouth(s: &mut Sculpt, h: &Frame, from: f32, to: f32, side: f32, v: f32, head: usize) {
    let l = h.len;
    for sx in [1.0f32, -1.0] {
        let line = [(from, v - 0.02, side * 0.5), ((from + to) * 0.5, v - 0.005, side * 0.85), (to, v, side)];
        for w in line.windows(2) {
            let (a, b) = (h.p(w[0].0, w[0].1, sx * w[0].2), h.p(w[1].0, w[1].1, sx * w[1].2));
            s.cut(Prim::cone(a, b, h.d(0.014), h.d(0.014), 0.55, 0.01 * l, head, Tag::Lip));
        }
    }
}

fn tri_head(s: &mut Sculpt, sh: &Shape, top: V3, head: usize) {
    let h = Frame::new(top, 26.0, 1.95 * (0.75 + 0.25 * sh.snout), sh.snout);
    let l = h.len;
    s.head = Some((h, head));
    let section = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l, h: hh * l };
    s.oval(h.p(0.18, 0.0, 0.0), h.f, v3(0.21 * l, 0.19 * l, 0.22 * l), 0.05 * l, head, Tag::Head);
    s.span(section(0.22, -0.01, 0.19, 0.17), section(0.58, -0.035, 0.12, 0.14), 0.05 * l, head, Tag::Head);
    s.span(section(0.58, -0.035, 0.12, 0.14), section(0.84, -0.055, 0.065, 0.1), 0.04 * l, head, Tag::Snout);
    for sx in [1.0f32, -1.0] {
        // brow boss under the horn, pointed cheek
        s.limb(
            h.p(0.22, 0.14, sx * 0.14),
            h.d(0.06),
            h.p(0.44, 0.11, sx * 0.13),
            h.d(0.045),
            0.03 * l,
            head,
            Tag::Head,
        );
        s.limb(
            h.p(0.3, -0.1, sx * 0.17),
            h.d(0.06),
            h.p(0.26, -0.22, sx * 0.22),
            h.d(0.016),
            0.025 * l,
            head,
            Tag::Head,
        );
        s.oval(h.p(0.14, -0.1, sx * 0.13), h.f, v3(0.08 * l, 0.12 * l, 0.14 * l), 0.03 * l, head, Tag::Head);
    }
    let hinge = h.p(0.14, -0.14, 0.0);
    let jaw = s.bone("Jaw", Some(head), hinge);
    let jaw_t = sh.jaw.clamp(0.4, 1.6);
    let js = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l * jaw_t, h: hh * l * jaw_t };
    s.span(js(0.18, -0.19, 0.12, 0.07), js(0.55, -0.175, 0.085, 0.06), 0.02 * l, jaw, Tag::Jaw);
    s.span(js(0.55, -0.175, 0.085, 0.06), js(0.82, -0.155, 0.045, 0.045), 0.02 * l, jaw, Tag::Jaw);
    beak(s, &h, 0.84, 0.07, head, jaw);
    mouth(s, &h, 0.85, 0.34, 0.13, -0.125, head);
    // the frill: a broad bony shield rising from the back of the skull
    let normal = (h.f * 0.55 + h.u * 0.83).norm();
    let c = h.p(-0.04, 0.2, 0.0);
    let back = (-h.f * 0.83 + h.u * 0.55).norm();
    s.l.add.push(Prim::oval(c, normal, v3(0.46 * l, 0.36 * l, 0.04 * l), 0.05 * l, head, Tag::Frill));
    s.limb(h.p(0.2, 0.12, 0.0), h.d(0.11), c, h.d(0.05), 0.06 * l, head, Tag::Frill);
    let mut knobs = Mesh::default();
    for i in 0..11 {
        let a = (-20.0f32 + 22.0 * i as f32).to_radians();
        let side = v3(1.0, 0.0, 0.0);
        let up = if normal.cross(side).norm().dot(back) < 0.0 {
            -normal.cross(side).norm()
        } else {
            normal.cross(side).norm()
        };
        let out = side * a.cos() + up * a.sin();
        let rim = c + side * (a.cos() * 0.44 * l) + up * (a.sin() * 0.34 * l);
        knobs.append(&parts::thorn(
            rim - out * h.d(0.04),
            rim + out * h.d(0.025),
            rim + out * h.d(0.085) + normal * h.d(0.015),
            h.d(0.035),
            6,
            3,
        ));
    }
    s.shell("horns", knobs, Paint::Horn, Some(head));
    let size = sh.horns;
    if size > 0.01 {
        let mut m = Mesh::default();
        for sx in [1.0f32, -1.0] {
            let base = h.p(0.33, 0.13, sx * 0.13);
            let mid = base + (h.u * 0.34 + h.f * 0.12 + v3(sx * 0.07, 0.0, 0.0)) * (l * 0.75 * size);
            let tip = base + (h.u * 0.48 + h.f * 0.58 + v3(sx * 0.11, 0.0, 0.0)) * (l * 0.75 * size);
            m.append(&parts::thorn(base, mid, tip, h.d(0.062), 9, 9));
        }
        let nose = h.p(0.74, 0.06, 0.0);
        let tip = nose + (h.u * 0.2 + h.f * 0.03) * (l * size);
        m.append(&parts::thorn(nose, nose + h.u * (l * 0.13 * size), tip, h.d(0.052), 8, 5));
        s.shell("horns", m, Paint::Horn, Some(head));
    }
    parts::eyes(s, &h, 0.36, 0.035, h.d(0.031), Pupil::Round, head);
    nostril(s, &h, 0.74, -0.02, head);
    s.focus(h.p(0.45, 0.0, 0.0), 0.62 * l, 4.0);
}

fn nostril(s: &mut Sculpt, h: &Frame, u: f32, v: f32, head: usize) {
    let l = h.len;
    for sx in [1.0f32, -1.0] {
        if let Some(at) = s.hit(h.p(u, v, 0.0), v3(sx, 0.0, 0.0), l) {
            s.cut(Prim::oval(at, h.f, v3(0.025 * l, 0.035 * l, 0.055 * l), 0.012 * l, head, Tag::Nose));
        }
    }
}

fn small_head(s: &mut Sculpt, sh: &Shape, top: V3, head: usize) {
    let h = Frame::new(top, 16.0, 0.66 * (0.75 + 0.25 * sh.snout), sh.snout);
    let l = h.len;
    s.head = Some((h, head));
    let section = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l, h: hh * l };
    s.oval(h.p(0.22, 0.0, 0.0), h.f, v3(0.19 * l, 0.18 * l, 0.25 * l), 0.06 * l, head, Tag::Head);
    s.span(section(0.3, -0.01, 0.17, 0.155), section(0.82, -0.05, 0.095, 0.095), 0.06 * l, head, Tag::Snout);
    for sx in [1.0f32, -1.0] {
        s.limb(
            h.p(0.24, 0.13, sx * 0.13),
            h.d(0.05),
            h.p(0.46, 0.09, sx * 0.12),
            h.d(0.035),
            0.03 * l,
            head,
            Tag::Head,
        );
    }
    let jaw = s.bone("Jaw", Some(head), h.p(0.2, -0.12, 0.0));
    let jaw_t = sh.jaw.clamp(0.4, 1.6);
    let js = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l * jaw_t, h: hh * l * jaw_t };
    s.span(js(0.22, -0.16, 0.12, 0.065), js(0.8, -0.155, 0.065, 0.045), 0.02 * l, jaw, Tag::Jaw);
    beak(s, &h, 0.82, 0.095, head, jaw);
    mouth(s, &h, 0.86, 0.36, 0.13, -0.115, head);
    parts::eyes(s, &h, 0.36, 0.045, h.d(0.055), Pupil::Round, head);
    nostril(s, &h, 0.78, -0.01, head);
    s.focus(h.p(0.5, -0.02, 0.0), 0.65 * l, 6.0);
}

/// Two staggered rows of flat diamond plates from the neck to the middle of the tail.
fn plates(s: &mut Sculpt) {
    // the spine list runs tail to head; skip the thin end of the tail, which carries spikes
    let line: Vec<(V3, f32, usize)> = s.spine.iter().skip(2).copied().collect();
    let total: f32 = line.windows(2).map(|w| (w[1].0 - w[0].0).len()).sum();
    let count = 17;
    let up = v3(0.0, 1.0, 0.0);
    for i in 0..count {
        let f = (i as f32 + 0.5) / count as f32;
        let mut left = f * total;
        let mut at = None;
        for w in line.windows(2) {
            let d = (w[1].0 - w[0].0).len();
            if left <= d {
                let t = left / d.max(1e-6);
                at = Some((w[0].0.lerp(w[1].0, t), w[0].1 + (w[1].1 - w[0].1) * t, (w[1].0 - w[0].0).norm(), w[1].2));
                break;
            }
            left -= d;
        }
        let Some((c, r, dir, bone)) = at else { continue };
        // biggest over the hips
        let size = 0.2 + 0.56 * (-((f - 0.48) / 0.26).powi(2)).exp();
        let sx = if i % 2 == 0 { 1.0 } else { -1.0 };
        let lean = (up + v3(sx * 0.22, 0.0, 0.0)).norm();
        let Some(top) = s.hit(c, (up + v3(sx * 0.35, 0.0, 0.0)).norm(), r * 4.0 + 0.5) else { continue };
        let base = top - lean * (0.22 * size);
        let shape = [(0.0f32, 0.3f32), (0.28, 0.42), (0.52, 0.55), (0.78, 0.36), (1.0, 0.05)];
        let path: Vec<(V3, f32, f32)> = shape
            .map(|(t, wide)| {
                (base + lean * (t * size * 1.25) - dir * (0.1 * size * t), size * 0.055 * (1.0 - 0.7 * t), size * wide)
            })
            .to_vec();
        s.shell("spikes", parts::tube(&path, 8, Some(v3(1.0, 0.0, 0.0))), Paint::Mark, Some(bone));
    }
}

fn tail_spikes(s: &mut Sculpt) {
    let Some(&(_, _, bone)) = s.spine.first() else { return };
    let end = s.spine.first().map_or(V3::ZERO, |x| x.0);
    let mut m = Mesh::default();
    for sx in [1.0f32, -1.0] {
        for (ahead, len) in [(0.35f32, 0.85f32), (-0.2, 0.7)] {
            let base = end + v3(sx * 0.03, 0.0, ahead);
            let dir = v3(sx * 0.72, 0.56, -0.42).norm();
            m.append(&parts::thorn(
                base,
                base + dir * (0.55 * len) + v3(0.0, 0.05, 0.0),
                base + dir * len,
                0.075,
                8,
                7,
            ));
        }
    }
    s.shell("horns", m, Paint::Horn, Some(bone));
}
