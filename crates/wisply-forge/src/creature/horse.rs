//! Horse: 2.4 m nose to dock, withers 1.6 m. Muscle groups, hock and tendons, cannon bones,
//! fetlocks and hooves, a long head with ears, mane and tail as locks of hair.

use super::field::{Prim, Tag};
use super::hair::{curve, jitter, lock};
use super::parts::{self, Pupil};
use super::sculpt::{Frame, Paint, Ring, Sculpt, Shape, ring};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

/// Height below which `leg=` stretches.
const BELLY_Y: f32 = 1.0;

pub(super) fn build(s: &mut Sculpt, sh: &Shape) {
    let up = |y: f32| if y < BELLY_Y { y * sh.leg } else { y + BELLY_Y * (sh.leg - 1.0) };
    let p = |x: f32, y: f32, z: f32| v3(x, up(y), z);
    let w = sh.bulk;

    let root = s.bone("Root", None, V3::ZERO);
    let hips = s.bone("Hips", Some(root), p(0.0, 1.3, 0.02));
    let spine = s.bone("Spine", Some(hips), p(0.0, 1.3, 0.45));
    let chest = s.bone("Chest", Some(spine), p(0.0, 1.3, 0.85));

    // --- barrel: quarters, belly, heart girth, front
    let tr = |y: f32, z: f32, hw: f32, hh: f32| -> Ring { ring(up(y), z, hw * w, hh * w.sqrt()) };
    let rear = tr(1.3, -0.1, 0.22, 0.22);
    let flank = tr(1.25, 0.18, 0.26, 0.27);
    let belly = tr(1.18, 0.55, 0.295, 0.335);
    let girth = tr(1.2, 0.9, 0.245, 0.36);
    let front = tr(1.22, 1.08, 0.19, 0.27);
    s.span(rear, flank, 0.1, hips, Tag::Torso);
    s.span(flank, belly, 0.1, spine, Tag::Torso);
    s.span(belly, girth, 0.1, chest, Tag::Torso);
    s.span(girth, front, 0.08, chest, Tag::Torso);
    s.oval(p(0.0, 1.452, 0.0), v3(0.0, -0.12, 1.0), v3(0.19 * w, 0.085, 0.3), 0.14, hips, Tag::Torso);
    s.oval(p(0.0, 1.475, 0.86), v3(0.0, -0.3, 1.0), v3(0.065, 0.085, 0.26), 0.15, chest, Tag::Torso);
    s.limb(p(0.0, 1.4, 0.15), 0.07, p(0.0, 1.4, 0.75), 0.065, 0.09, spine, Tag::Torso);
    s.oval(p(0.0, 1.03, 1.1), v3(0.0, 0.0, 1.0), v3(0.17 * w, 0.17, 0.14), 0.08, chest, Tag::Torso);

    // --- neck
    let nb = p(0.0, 1.34, 1.06);
    let neck = |y: f32, z: f32| nb + (p(0.0, y, z) - nb) * sh.neck;
    let (mid, poll) = (neck(1.66, 1.33), neck(1.9, 1.5));
    let n1 = s.bone("Neck1", Some(chest), nb);
    let n2 = s.bone("Neck2", Some(n1), mid);
    let head = s.bone("Head", Some(n2), poll);
    let t = w.sqrt();
    let base = Ring { c: nb, w: 0.14 * t, h: 0.25 * t };
    let middle = Ring { c: mid, w: 0.085 * t, h: 0.17 * t };
    s.span(base, middle, 0.09, n1, Tag::Neck);
    s.span(middle, Ring { c: poll, w: 0.072 * t, h: 0.105 * t }, 0.06, n2, Tag::Neck);
    // the crest on top and the muscle that runs from behind the jaw to the point of the shoulder
    s.limb(p(0.0, 1.55, 0.98), 0.055, poll + v3(0.0, 0.03, -0.05), 0.035, 0.07, n1, Tag::Neck);
    for sx in [1.0f32, -1.0] {
        let a = poll + v3(sx * 0.055, -0.13, -0.02);
        s.limb(a, 0.045, p(sx * 0.14 * w, 1.13, 1.18), 0.07, 0.04, n1, Tag::Neck);
    }
    s.spine.extend([
        (girth.c, girth.h, chest),
        (base.c, base.h, n1),
        (middle.c, middle.h, n2),
        (poll, 0.105 * t, head),
    ]);
    s.fold(nb.lerp(mid, 0.1), mid - nb, 0.2);

    head_of(s, sh, Frame::new(poll, 50.0, 0.62 * (0.75 + 0.25 * sh.snout), sh.snout), head);

    // --- tail: a short dock under a fall of hair
    let t1 = s.bone("Tail1", Some(hips), p(0.0, 1.43, -0.24));
    let dock_mid = p(0.0, 1.43, -0.24) + v3(0.0, -0.1, -0.13) * sh.tail;
    let dock_end = dock_mid + v3(0.0, -0.17, -0.05) * sh.tail;
    let t2 = s.bone("Tail2", Some(t1), dock_mid);
    let t3 = s.bone("Tail3", Some(t2), dock_end);
    s.limb(p(0.0, 1.43, -0.22), 0.07, dock_mid, 0.05, 0.05, t1, Tag::Tail);
    s.limb(dock_mid, 0.05, dock_end, 0.028, 0.02, t2, Tag::Tail);
    tail_hair(s, p(0.0, 1.43, -0.26), dock_mid, dock_end, up(1.3) * 0.82 * sh.tail.min(1.2), [t1, t2, t3]);

    for (sx, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let q = |x: f32, y: f32, z: f32| p(sx * x, y, z);
        hind_leg(s, sh, side, hips, &q);
        front_leg(s, sh, side, chest, &q);
    }
    if sh.mane {
        mane(s, poll, mid, nb);
    }
}

/// Cannon, fetlock, pastern and hoof, shared by all four legs.
fn lower_leg(s: &mut Sculpt, joint: V3, fetlock: V3, coronet: V3, foot: usize, toes: usize) {
    s.limb(joint, 0.05, fetlock, 0.04, 0.025, foot, Tag::Shank);
    // flexor tendons stand behind the cannon bone
    let back = v3(0.0, 0.0, -0.042);
    s.limb(
        joint + back + v3(0.0, -0.04, 0.0),
        0.022,
        fetlock + back * 0.8 + v3(0.0, 0.04, 0.0),
        0.022,
        0.014,
        foot,
        Tag::Shank,
    );
    s.oval(fetlock, joint - fetlock, v3(0.052, 0.068, 0.058), 0.02, foot, Tag::Shank);
    s.limb(fetlock, 0.044, coronet, 0.047, 0.018, toes, Tag::Foot);
    s.oval(fetlock + v3(0.0, -0.035, -0.035), coronet - fetlock, v3(0.03, 0.03, 0.035), 0.02, toes, Tag::Foot);
    let toe = v3(coronet.x, 0.012, coronet.z + 0.045);
    s.limb(coronet + v3(0.0, -0.012, 0.004), 0.054, toe, 0.074, 0.006, toes, Tag::Hoof);
    s.cut(Prim::oval(v3(coronet.x, -0.2, toe.z), v3(0.0, 0.0, 1.0), v3(0.16, 0.2, 0.16), 0.004, toes, Tag::Hoof));
    s.fold(fetlock, coronet - fetlock, 0.06);
}

fn hind_leg(s: &mut Sculpt, sh: &Shape, side: &str, hips: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let w = sh.bulk;
    let (hip, stifle, hock) = (q(0.16, 1.24, 0.0), q(0.2, 0.93, 0.19), q(0.17, 0.6, -0.15));
    let (fetlock, coronet) = (q(0.165, 0.19, -0.11), q(0.165, 0.09, -0.04));
    let thigh = s.bone(&format!("{side}Thigh"), Some(hips), hip);
    let shin = s.bone(&format!("{side}Shin"), Some(thigh), stifle);
    let foot = s.bone(&format!("{side}Foot"), Some(shin), hock);
    let toes = s.bone(&format!("{side}Toes"), Some(foot), fetlock);
    // gluteals over the croup, hamstrings down the back, quadriceps in front
    s.muscle(q(0.13 * w, 1.43, 0.06), q(0.22 * w, 1.1, -0.14), 0.13 * w, 0.19, 0.1, thigh, Tag::Leg);
    s.muscle(q(0.11 * w, 1.47, -0.24), q(0.17, 0.78, -0.16), 0.105 * w, 0.15, 0.04, thigh, Tag::Leg);
    s.muscle(q(0.17 * w, 1.38, 0.1), q(0.21 * w, 0.92, 0.17), 0.095 * w, 0.13, 0.045, thigh, Tag::Leg);
    s.limb(hip, 0.14 * w, stifle, 0.095, 0.08, thigh, Tag::Leg);
    // closes the gap between quadriceps and hamstrings above the stifle
    s.limb(q(0.165, 1.13, -0.04), 0.11 * w, q(0.18, 0.9, 0.02), 0.075, 0.05, thigh, Tag::Leg);
    s.oval(stifle, stifle - hip, v3(0.075, 0.085, 0.09), 0.04, shin, Tag::Leg);
    // gaskin, then the hock with its point
    s.limb(stifle, 0.095, hock, 0.052, 0.04, shin, Tag::Shank);
    s.muscle(q(0.18, 0.98, -0.02), q(0.17, 0.68, -0.14), 0.065 * w, 0.085, 0.035, shin, Tag::Shank);
    s.limb(q(0.17, 0.85, -0.2), 0.035, q(0.17, 0.64, -0.215), 0.024, 0.025, shin, Tag::Shank);
    s.oval(hock, v3(0.0, 1.0, 0.0), v3(0.05, 0.07, 0.085), 0.022, foot, Tag::Shank);
    s.oval(hock + v3(0.0, 0.045, -0.06), v3(0.0, 0.8, -0.6), v3(0.028, 0.03, 0.055), 0.022, foot, Tag::Shank);
    s.fold(hock, fetlock - hock, 0.085);
    s.fold(stifle, hock - stifle, 0.13);
    lower_leg(s, hock, fetlock, coronet, foot, toes);
    s.focus(q(0.165, 0.12, -0.06), 0.16, 2.5);
}

fn front_leg(s: &mut Sculpt, sh: &Shape, side: &str, chest: usize, q: &dyn Fn(f32, f32, f32) -> V3) {
    let w = sh.bulk;
    let (shoulder, elbow, knee) = (q(0.16, 1.1, 1.13), q(0.17, 0.9, 0.97), q(0.15, 0.52, 1.02));
    let (fetlock, coronet) = (q(0.15, 0.19, 1.02), q(0.15, 0.09, 1.09));
    let upper = s.bone(&format!("{side}UpperArm"), Some(chest), shoulder);
    let fore = s.bone(&format!("{side}Forearm"), Some(upper), elbow);
    let hand = s.bone(&format!("{side}Hand"), Some(fore), knee);
    let fingers = s.bone(&format!("{side}Fingers"), Some(hand), fetlock);
    // shoulder blade with its muscle, point of shoulder, triceps
    s.muscle(q(0.13 * w, 1.46, 0.87), q(0.18 * w, 1.1, 1.14), 0.085 * w, 0.14, 0.085, upper, Tag::Leg);
    s.limb(q(0.16 * w, 1.42, 0.91), 0.022, q(0.21 * w, 1.14, 1.13), 0.03, 0.07, upper, Tag::Leg);
    s.oval(shoulder, elbow - shoulder, v3(0.085, 0.085, 0.095), 0.04, upper, Tag::Leg);
    s.muscle(q(0.16 * w, 1.24, 0.9), elbow, 0.09 * w, 0.14, 0.035, upper, Tag::Leg);
    s.limb(shoulder, 0.1 * w, elbow, 0.09, 0.05, upper, Tag::Leg);
    s.oval(q(0.17, 0.95, 0.91), v3(0.0, -0.5, 1.0), v3(0.045, 0.055, 0.075), 0.025, fore, Tag::Leg);
    s.limb(elbow, 0.092, knee, 0.05, 0.035, fore, Tag::Shank);
    s.muscle(q(0.17, 0.92, 1.03), q(0.155, 0.64, 1.035), 0.062 * w, 0.075, 0.03, fore, Tag::Shank);
    s.oval(knee, v3(0.0, 1.0, 0.0), v3(0.058, 0.075, 0.062), 0.018, hand, Tag::Shank);
    s.fold(knee, fetlock - knee, 0.075);
    s.fold(elbow, knee - elbow, 0.12);
    lower_leg(s, knee, fetlock, coronet, hand, fingers);
    s.focus(q(0.15, 0.12, 1.07), 0.16, 2.5);
}

fn head_of(s: &mut Sculpt, sh: &Shape, h: Frame, head: usize) {
    let l = h.len;
    let jaw_t = sh.jaw.clamp(0.4, 1.6);
    s.head = Some((h, head));
    let section = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l, h: hh * l };
    // skull and forehead, then the long face and the soft muzzle
    s.oval(h.p(0.14, -0.02, 0.0), h.f, v3(0.14 * l, 0.15 * l, 0.17 * l), 0.04 * l, head, Tag::Head);
    s.span(section(0.14, -0.01, 0.15, 0.14), section(0.42, -0.015, 0.128, 0.13), 0.05 * l, head, Tag::Head);
    s.span(section(0.42, -0.015, 0.108, 0.125), section(0.72, -0.02, 0.078, 0.102), 0.05 * l, head, Tag::Snout);
    s.span(section(0.72, -0.02, 0.078, 0.102), section(0.93, -0.015, 0.084, 0.095), 0.035 * l, head, Tag::Snout);
    s.oval(h.p(0.93, 0.0, 0.0), h.f, v3(0.09 * l, 0.085 * l, 0.075 * l), 0.03 * l, head, Tag::Snout);
    // flat nasal bone
    s.limb(h.p(0.3, 0.105, 0.0), h.d(0.035), h.p(0.82, 0.06, 0.0), h.d(0.028), 0.03 * l, head, Tag::Snout);
    for sx in [1.0f32, -1.0] {
        // big round jaw, facial crest, brow bone over the eye, swell of the nostril
        s.oval(h.p(0.19, -0.125, sx * 0.075), h.f, v3(0.065 * l, 0.14 * l, 0.165 * l), 0.04 * l, head, Tag::Head);
        s.limb(
            h.p(0.3, -0.035, sx * 0.135),
            h.d(0.022),
            h.p(0.54, -0.055, sx * 0.098),
            h.d(0.015),
            0.022 * l,
            head,
            Tag::Head,
        );
        s.limb(
            h.p(0.25, 0.085, sx * 0.108),
            h.d(0.026),
            h.p(0.43, 0.055, sx * 0.112),
            h.d(0.02),
            0.05 * l,
            head,
            Tag::Head,
        );
        s.oval(h.p(0.92, 0.028, sx * 0.058), h.f, v3(0.045 * l, 0.045 * l, 0.058 * l), 0.022 * l, head, Tag::Snout);
    }
    // --- lower jaw with chin and lips
    let hinge = h.p(0.16, -0.14, 0.0);
    let jaw = s.bone("Jaw", Some(head), hinge);
    let js = |u: f32, v: f32, hw: f32, hh: f32| Ring { c: h.p(u, v, 0.0), w: hw * l * jaw_t, h: hh * l * jaw_t };
    s.span(js(0.2, -0.17, 0.085, 0.085), js(0.55, -0.142, 0.055, 0.052), 0.03 * l, jaw, Tag::Jaw);
    s.span(js(0.55, -0.142, 0.055, 0.052), js(0.85, -0.112, 0.055, 0.038), 0.02 * l, jaw, Tag::Jaw);
    s.oval(h.p(0.84, -0.13, 0.0), h.f, v3(0.05 * l, 0.038 * l, 0.06 * l), 0.025 * l, jaw, Tag::Jaw);
    for sx in [1.0f32, -1.0] {
        // the parting of the lips
        let line = [(0.99, -0.052, 0.012), (0.93, -0.078, 0.07), (0.8, -0.092, 0.082)];
        for pair in line.windows(2) {
            let (a, b) = (h.p(pair[0].0, pair[0].1, sx * pair[0].2), h.p(pair[1].0, pair[1].1, sx * pair[1].2));
            s.cut(Prim::cone(a, b, h.d(0.011), h.d(0.01), 0.7, 0.012 * l, head, Tag::Lip));
        }
    }
    // --- eyes under heavy lids, nostrils, ears
    parts::eyes(s, &h, 0.35, 0.028, h.d(0.042), Pupil::Bar, head);
    for sx in [1.0f32, -1.0] {
        let out = v3(sx, 0.0, 0.0);
        let dir = (out * 0.8 + h.f * 0.5 + h.u * 0.2).norm();
        parts::nostril(s, &h, h.p(0.9, 0.025, 0.0), dir, h.d(0.034), head);
        let root = h.p(0.075, 0.085, sx * 0.095);
        let ear_dir = (v3(sx * 0.3, 1.0, 0.0) + h.f * 0.2).norm();
        let ear = s.bone(if sx > 0.0 { "EarLeft" } else { "EarRight" }, Some(head), root);
        let tip = root + ear_dir * h.d(0.29);
        let belly = root + ear_dir * h.d(0.14);
        s.limb(root, h.d(0.047), belly, h.d(0.054), 0.025 * l, ear, Tag::Ear);
        s.limb(belly, h.d(0.054), tip, h.d(0.008), 0.008 * l, ear, Tag::Ear);
        // hollow, open to the front
        let open = (v3(sx * 0.4, 0.0, 0.0) + v3(0.0, 0.0, 1.0)).norm();
        s.cut(Prim::oval(
            belly + open * h.d(0.052),
            ear_dir,
            v3(0.03 * l, 0.042 * l, 0.11 * l),
            0.008 * l,
            ear,
            Tag::Ear,
        ));
    }
    s.focus(h.p(0.5, -0.04, 0.0), 0.62 * l, 4.5);
    s.focus(h.p(0.0, 0.2, 0.0), 0.3 * l, 4.5);
}

/// Locks falling from the crest of the neck to one side, and a forelock between the ears.
fn mane(s: &mut Sculpt, poll: V3, mid: V3, base: V3) {
    let mut m = Mesh::default();
    let count = 62;
    let up = v3(0.0, 1.0, 0.0);
    let side = v3(1.0, 0.0, 0.0);
    for i in 0..count {
        let t = i as f32 / (count - 1) as f32;
        // along the neck axis, from just behind the poll to the withers
        let c = if t < 0.45 { poll.lerp(mid, t / 0.45) } else { mid.lerp(base, (t - 0.45) / 0.55) };
        let c = c + v3(0.0, -0.02, 0.0);
        // every seventh lock hangs loose: longer, thinner and off the neck
        let loose = if i % 7 == 3 { 1.0 } else { 0.0 };
        // very uneven ends, running out short towards the withers: even locks end in steps
        let run_out = 1.0 - 0.6 * ((t - 0.7) / 0.3).max(0.0);
        let fall = (0.11 + 0.24 * jitter(i, 1) + 0.05 * (std::f32::consts::PI * t).sin() + 0.1 * loose) * run_out;
        let lean = v3(0.0, 0.0, -0.05 - 0.03 * jitter(i, 2));
        // points around the neck from the top ridge down the left side
        let mut path = Vec::new();
        let mut last = None;
        for (k, deg) in [-12.0f32, 10.0, 34.0, 56.0].into_iter().enumerate() {
            let a = deg.to_radians();
            let dir = up * a.cos() + side * a.sin();
            let Some(hit) = s.hit(c, dir, 1.0) else { break };
            let q = hit + dir * (0.014 + 0.005 * k as f32) + lean * (k as f32 / 3.0);
            last = Some(q);
            path.push(q);
        }
        let Some(end) = last else { continue };
        path.push(end + v3(0.015 + 0.012 * jitter(i, 3) + 0.03 * loose, -fall * 0.5, -0.03 + 0.025 * jitter(i, 14)));
        path.push(end + v3(0.02 + 0.02 * jitter(i, 4) + 0.06 * loose, -fall, -0.06 + 0.05 * jitter(i, 5)));
        let width = (0.02 + 0.008 * jitter(i, 6)) * (1.0 - 0.6 * loose);
        m.append(&lock(&path, width, v3(0.0, 0.0, 1.0)));
    }
    s.shell("mane", m, Paint::Mane, None);
    let Some((h, head)) = s.head else { return };
    let mut f = Mesh::default();
    for i in 0..7 {
        let x = (i as f32 - 3.0) / 3.0;
        let root = h.p(0.04, 0.14, x * 0.045);
        let Some(on) = s.hit(h.p(0.3, -0.02, x * 0.075 + 0.012 * jitter(i, 7)), h.u, h.len) else { continue };
        let end = on + h.u * h.d(0.02) + h.f * h.d(0.08 * jitter(i, 8));
        f.append(&lock(&curve(root, h.p(0.14, 0.23, x * 0.07), end, 5), h.d(0.035), v3(1.0, 0.0, 0.0)));
    }
    s.shell("mane", f, Paint::Mane, Some(head));
}

/// A fall of long locks from the dock.
fn tail_hair(s: &mut Sculpt, top: V3, mid: V3, end: V3, len: f32, bones: [usize; 3]) {
    let mut upper = Mesh::default();
    let mut lower = Mesh::default();
    for i in 0..40 {
        let t = (i % 10) as f32 / 9.0;
        let ring = i as f32 * 2.4;
        let along = if t < 0.5 { top.lerp(mid, t * 2.0) } else { mid.lerp(end, t * 2.0 - 1.0) };
        let out = v3(ring.cos() * 0.035, 0.0, ring.sin() * 0.03);
        let start = along + out;
        let fall = len * (0.62 + 0.38 * t) * (0.9 + 0.1 * jitter(i, 9));
        let bend = start + v3(ring.cos() * 0.08, -fall * 0.3, -0.13 - 0.03 * jitter(i, 10));
        let tip = start + v3(ring.cos() * 0.07 + 0.03 * jitter(i, 11), -fall, -0.1 + 0.06 * jitter(i, 12));
        let target = if i % 2 == 0 { &mut upper } else { &mut lower };
        target.append(&lock(&curve(start, bend, tip, 7), 0.028 + 0.008 * jitter(i, 13), v3(1.0, 0.0, 0.0)));
    }
    s.shell("tail", upper, Paint::Mane, Some(bones[1]));
    s.shell("tail", lower, Paint::Mane, Some(bones[2]));
}
