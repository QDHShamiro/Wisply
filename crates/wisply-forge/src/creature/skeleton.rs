//! From a body plan to a skeleton: the volume segments of the body field, the skin bones and the
//! places the extras (eyes, teeth, claws, horns, wings) attach to.

use super::field::{Seg, Tag};
use crate::human::SkinBone;
use crate::math::{V3, v3};

/// One leg (or arm) in the side plane: segment lengths, angles from straight down (+ = forward),
/// radii at the joints and at the tip.
#[derive(Clone, Debug)]
pub struct Leg {
    pub seg: [f32; 4],
    pub ang: [f32; 4],
    pub r: [f32; 5],
    /// toes (or fingers); 1 = one foot or hoof at the end
    pub toes: u8,
    /// sideways place of the joint as a share of the body radius there
    pub spread: f32,
    pub hoof: bool,
    /// thigh or shoulder muscle at the top of the leg, as a multiple of the top radius (1 = none)
    pub muscle: f32,
}

/// All sizes in metres; the whole plan is scaled to the wanted length afterwards.
#[derive(Clone, Debug)]
pub struct Plan {
    pub legs4: bool,
    /// hip to chest
    pub b: f32,
    /// chest above the hip (degrees) for two-legged animals
    pub pitch: f32,
    pub hip_r: f32,
    pub belly_r: f32,
    pub chest_r: f32,
    /// trunk height / width
    pub deep: f32,
    pub neck_len: f32,
    pub neck_r: [f32; 2],
    pub neck_up: f32,
    /// the neck is steeper at its base by this much (degrees)
    pub neck_bend: f32,
    pub neck_n: usize,
    pub neck_aspect: f32,
    pub head_len: f32,
    pub head_h: f32,
    pub head_w: f32,
    /// share of the head length that is snout
    pub snout: f32,
    /// snout tip radius as a share of the skull radius
    pub snout_tip: f32,
    pub jaw: f32,
    pub head_down: f32,
    pub tail_len: f32,
    pub tail_r: f32,
    pub tail_n: usize,
    pub tail_up: f32,
    pub tail_droop: f32,
    pub hind: Leg,
    pub front: Leg,
    pub ears: bool,
    /// brow ridge over the eyes and jaw muscle at the back of the skull (0 = none, 1 = strong)
    pub brow: f32,
    pub cheek: f32,
    /// withers / shoulder hump of four-legged animals (0 = none)
    pub withers: f32,
}

/// Where the extras attach.
#[derive(Clone, Debug, Default)]
pub struct Anchors {
    pub hip: V3,
    pub chest: V3,
    pub fwd: V3,
    /// skull from back to front, its radius, height and width
    pub skull: (V3, V3),
    pub head_dir: V3,
    pub head_up: V3,
    pub head_h: f32,
    pub head_w: f32,
    pub snout: (V3, V3, f32, f32),
    pub jaw: (V3, V3),
    /// toe and finger tips: point, direction, radius, bone
    pub tips: Vec<(V3, V3, f32, usize)>,
    /// spine from the head to the tail tip: axis point, radius, bone
    pub spine: Vec<(V3, f32, usize)>,
    pub tail_tip: V3,
    pub tail_bone: usize,
    pub neck_bones: Vec<usize>,
    pub head_bone: usize,
    pub jaw_bone: usize,
    pub chest_bone: usize,
}

pub struct Skeleton {
    pub segs: Vec<Seg>,
    pub bones: Vec<SkinBone>,
    pub at: Anchors,
}

fn dir_of(ang: f32, sx: f32, splay: f32) -> V3 {
    let a = ang.to_radians();
    v3(sx * splay, -a.cos(), a.sin()).norm()
}

/// Joint offsets of a leg from its top joint (last = tip of the middle toe).
fn leg_joints(l: &Leg, sx: f32) -> Vec<V3> {
    let mut p = vec![V3::ZERO];
    for k in 0..4 {
        let d = dir_of(l.ang[k], sx, 0.06);
        let q = p[k] + d * l.seg[k];
        p.push(q);
    }
    p
}

/// How far below its top joint a leg reaches the ground.
fn reach(l: &Leg) -> f32 {
    let j = leg_joints(l, 1.0);
    j.iter().zip(l.r.iter()).map(|(p, r)| -p.y + r).fold(0.0, f32::max)
}

struct Build {
    segs: Vec<Seg>,
    bones: Vec<SkinBone>,
}

impl Build {
    fn bone(&mut self, name: &str, parent: usize, head: V3) -> usize {
        self.bones.push(SkinBone { name: name.into(), parent: Some(parent), head });
        self.bones.len() - 1
    }
    #[allow(clippy::too_many_arguments)]
    fn seg(&mut self, a: V3, b: V3, ra: f32, rb: f32, aspect: f32, k: f32, bone: usize, tag: Tag) {
        self.segs.push(Seg::new(a, b, ra, rb, aspect, k, bone, tag));
    }

    /// A leg or arm from its top joint `j`; returns the tips.
    #[allow(clippy::too_many_arguments)]
    fn leg(&mut self, l: &Leg, j: V3, sx: f32, names: [&str; 4], parent: usize, tips: &mut Vec<(V3, V3, f32, usize)>) {
        let side = if sx > 0.0 { "Left" } else { "Right" };
        let p: Vec<V3> = leg_joints(l, sx).into_iter().map(|q| q + j).collect();
        let mut par = parent;
        let mut bone = [0usize; 4];
        for k in 0..4 {
            bone[k] = self.bone(&format!("{side}{}", names[k]), par, p[k]);
            par = bone[k];
        }
        for k in 0..3 {
            let kk = 0.3 * l.r[k + 1];
            self.seg(p[k], p[k + 1], l.r[k], l.r[k + 1], if k == 0 { 1.15 } else { 1.0 }, kk, bone[k], Tag::Leg);
        }
        if l.muscle > 1.0 {
            // haunch / shoulder: a deep, flat mass from inside the body down the upper leg
            let r0 = l.r[0];
            let top = j + v3(-sx * 0.3 * r0, 0.4 * r0, 0.0);
            let low = p[0].lerp(p[1], 0.6);
            let rl = (r0 + 0.6 * (l.r[1] - r0)) * (1.0 + 0.35 * (l.muscle - 1.0));
            self.seg(top, low, r0 * l.muscle, rl, 1.35, 0.4 * r0, bone[0], Tag::Leg);
        }
        for k in [1usize, 2, 3] {
            // knee, hock and fetlock show as a slight bulge
            let d = (p[(k + 1).min(4)] - p[k - 1]).norm();
            let r = l.r[k] * if k == 3 && l.hoof { 1.22 } else { 1.1 };
            self.seg(p[k] - d * (0.25 * r), p[k] + d * (0.25 * r), r, r * 0.95, 1.0, 0.5 * r, bone[k.min(3)], Tag::Leg);
        }
        let toe_dir = dir_of(l.ang[3], sx, 0.0);
        if l.toes <= 1 {
            let tag = if l.hoof { Tag::Hoof } else { Tag::Foot };
            let (ra, rb) = (l.r[3], l.r[4]);
            self.seg(p[3], p[4], ra, rb, 1.0, 0.25 * ra.min(rb), bone[3], tag);
            tips.push((p[4], toe_dir, rb, bone[3]));
        } else {
            let n = l.toes as f32;
            for t in 0..l.toes {
                let yaw = (t as f32 - (n - 1.0) / 2.0) * 0.42;
                let a = l.ang[3].to_radians();
                let d = v3(yaw.sin() * a.sin() + sx * 0.04, -a.cos(), yaw.cos() * a.sin()).norm();
                let len = l.seg[3] * if t as f32 == (n - 1.0) / 2.0 { 1.0 } else { 0.8 };
                let e = p[3] + d * len;
                self.seg(p[3], e, l.r[3] * 0.85, l.r[4], 1.0, 0.35 * l.r[4], bone[3], Tag::Foot);
                tips.push((e, d, l.r[4], bone[3]));
            }
        }
    }
}

pub fn build(pl: &Plan) -> Skeleton {
    let mut bd =
        Build { segs: Vec::new(), bones: vec![SkinBone { name: "Root".into(), parent: None, head: V3::ZERO }] };
    // trunk: hip and chest heights from the legs
    let hip_y = reach(&pl.hind) + 0.35 * pl.hip_r;
    let (hip, chest) = if pl.legs4 {
        let ch_y = reach(&pl.front) + 0.4 * pl.chest_r;
        let dy = (ch_y - hip_y).clamp(-0.8 * pl.b, 0.8 * pl.b);
        (v3(0.0, hip_y, 0.0), v3(0.0, hip_y + dy, (pl.b * pl.b - dy * dy).sqrt()))
    } else {
        let p = pl.pitch.to_radians();
        (v3(0.0, hip_y, 0.0), v3(0.0, hip_y + pl.b * p.sin(), pl.b * p.cos()))
    };
    let fwd = (chest - hip).norm();
    let up = v3(0.0, 1.0, 0.0);
    let hips = bd.bone("Hips", 0, hip);
    let mid = hip.lerp(chest, 0.5) - up * (0.1 * pl.belly_r);
    let spine = bd.bone("Spine", hips, mid);
    let chest_b = bd.bone("Chest", spine, chest);
    let rear = hip - fwd * (0.3 * pl.b);
    let front = chest + fwd * (0.35 * pl.chest_r);
    let d = pl.deep;
    bd.seg(rear, hip, pl.hip_r * 0.75, pl.hip_r, d, 0.4 * pl.hip_r, hips, Tag::Torso);
    bd.seg(hip, mid, pl.hip_r, pl.belly_r, d, 0.45 * pl.hip_r, hips, Tag::Torso);
    bd.seg(mid, chest, pl.belly_r, pl.chest_r, d, 0.45 * pl.chest_r, spine, Tag::Torso);
    bd.seg(chest, front, pl.chest_r, pl.chest_r * 0.8, d, 0.4 * pl.chest_r, chest_b, Tag::Torso);
    if pl.withers > 0.0 {
        // withers: the top of the shoulder blades over the chest
        let r = pl.withers * 0.42 * pl.chest_r;
        let w0 = chest - fwd * (0.45 * pl.b) + up * (0.55 * pl.chest_r * d);
        let w1 = chest + fwd * (0.1 * pl.chest_r) + up * (0.62 * pl.chest_r * d);
        bd.seg(w0, w1, r * 0.6, r, 0.8, 0.6 * r, chest_b, Tag::Torso);
    }
    let mut at = Anchors { hip, chest, fwd, chest_bone: chest_b, ..Default::default() };
    // neck
    let mut np = chest + fwd * (0.45 * pl.chest_r) + up * (0.3 * pl.chest_r * d.sqrt());
    let mut par = chest_b;
    let mut neck_pts = vec![(np, pl.neck_r[0])];
    for i in 0..pl.neck_n {
        let t = (i as f32 + 0.5) / pl.neck_n as f32;
        let a = (pl.neck_up + pl.neck_bend * (0.5 - t)).to_radians();
        let dn = (fwd * a.cos() + up * a.sin()).norm();
        let q = np + dn * (pl.neck_len / pl.neck_n as f32);
        let r0 = pl.neck_r[0] + (pl.neck_r[1] - pl.neck_r[0]) * (i as f32 / pl.neck_n as f32);
        let r1 = pl.neck_r[0] + (pl.neck_r[1] - pl.neck_r[0]) * ((i + 1) as f32 / pl.neck_n as f32);
        let b = bd.bone(&format!("Neck{}", i + 1), par, np);
        at.neck_bones.push(b);
        bd.seg(np, q, r0, r1, pl.neck_aspect, 0.45 * r1, b, Tag::Neck);
        par = b;
        np = q;
        neck_pts.push((np, r1));
    }
    // head: skull, snout and jaw
    let hd = pl.head_down.to_radians();
    let hdir = (fwd * hd.cos() - up * hd.sin()).norm();
    let hup = (up * hd.cos() + fwd * hd.sin()).norm();
    let head = bd.bone("Head", par, np);
    let asp = pl.head_h / pl.head_w;
    let sr = (pl.head_h * pl.head_w).sqrt() * 0.5;
    let s0 = np - hdir * (0.05 * pl.head_len) + hup * (0.05 * pl.head_h);
    let s1 = np + hdir * ((1.0 - pl.snout) * pl.head_len);
    bd.seg(s0, s1, sr * 0.95, sr, asp, 0.3 * sr, head, Tag::Head);
    let n0 = s1 - hdir * (0.1 * pl.head_len) - hup * (0.03 * pl.head_h);
    let n1 = np + hdir * pl.head_len - hup * (0.1 * pl.head_h);
    let tip_r = sr * pl.snout_tip;
    bd.seg(n0, n1, sr * 0.85, tip_r, asp * 0.95, 0.3 * tip_r.max(sr * 0.3), head, Tag::Snout);
    let hside = hdir.cross(hup).norm();
    for sx in [-1.0f32, 1.0] {
        let sd = hside * sx;
        if pl.brow > 0.0 {
            let r = pl.brow * 0.085 * pl.head_h.max(pl.head_w);
            let b0 = s0.lerp(s1, 0.42) + hup * (0.3 * pl.head_h) + sd * (0.26 * pl.head_w);
            let b1 = s0.lerp(s1, 0.8) + hup * (0.27 * pl.head_h) + sd * (0.3 * pl.head_w);
            bd.seg(b0, b1, r * 0.8, r, 1.0, 0.6 * r, head, Tag::Head);
        }
        if pl.cheek > 0.0 {
            let r = pl.cheek * 0.2 * pl.head_h;
            let c0 = s0 + hdir * (0.1 * pl.head_len) - hup * (0.25 * pl.head_h) + sd * (0.24 * pl.head_w);
            let c1 = s0.lerp(s1, 0.7) - hup * (0.3 * pl.head_h) + sd * (0.18 * pl.head_w);
            bd.seg(c0, c1, r, r * 0.55, 1.5, 0.6 * r, head, Tag::Head);
        }
        // nostril bump near the snout tip
        let nr = 0.32 * tip_r;
        let nc = n1 - hdir * (0.06 * pl.head_len + 0.4 * tip_r) + hup * (0.45 * tip_r) + sd * (0.42 * tip_r);
        bd.seg(nc - hdir * (0.5 * nr), nc + hdir * (0.5 * nr), nr, nr * 0.8, 1.0, 0.5 * nr, head, Tag::Snout);
    }
    let jaw_b = bd.bone("Jaw", head, np - hup * (0.2 * pl.head_h));
    let j0 = np + hdir * (0.12 * pl.head_len) - hup * (0.28 * pl.head_h);
    let j1 = n1 - hup * (0.22 * pl.head_h) - hdir * (0.04 * pl.head_len);
    let jr = sr * 0.55 * pl.jaw.max(0.2);
    bd.seg(j0, j1, jr, jr * 0.6, 0.9, 0.35 * jr, jaw_b, Tag::Jaw);
    if pl.ears {
        for sx in [-1.0f32, 1.0] {
            let side = hdir.cross(hup).norm() * sx;
            let e0 = s0 + hdir * (0.12 * pl.head_len) + hup * (0.35 * pl.head_h) + side * (0.3 * pl.head_w);
            let e1 = e0 + (hup * 0.9 + side * 0.25 - hdir * 0.15).norm() * (0.27 * pl.head_len);
            bd.seg(e0, e1, 0.07 * pl.head_len, 0.012 * pl.head_len, 0.45, 0.02 * pl.head_len, head, Tag::Ear);
        }
    }
    at.skull = (s0, s1);
    at.head_dir = hdir;
    at.head_up = hup;
    at.head_h = pl.head_h;
    at.head_w = pl.head_w;
    at.snout = (n0, n1, sr * 0.85, tip_r);
    at.jaw = (j0, j1);
    at.head_bone = head;
    at.jaw_bone = jaw_b;
    // tail
    let mut tp = rear + fwd * (0.1 * pl.hip_r);
    let mut par = hips;
    let mut tail_pts = Vec::new();
    for i in 0..pl.tail_n {
        let t0 = i as f32 / pl.tail_n as f32;
        let t1 = (i + 1) as f32 / pl.tail_n as f32;
        let a = (pl.tail_up - pl.tail_droop * (t0 + 0.5 / pl.tail_n as f32)).to_radians();
        let dt = (-fwd * a.cos() + up * a.sin()).norm();
        let q = tp + dt * (pl.tail_len / pl.tail_n as f32);
        let r = |t: f32| pl.tail_r * (1.0 - t).powf(1.15).max(0.05);
        let b = bd.bone(&format!("Tail{}", i + 1), par, tp);
        bd.seg(tp, q, r(t0), r(t1), 1.15, 0.45 * r(t1), b, Tag::Tail);
        tail_pts.push((q, r(t1), b));
        par = b;
        tp = q;
    }
    at.tail_tip = tp;
    at.tail_bone = par;
    // spine line for crests: head back to the tail tip
    for (i, &(p, r)) in neck_pts.iter().enumerate().rev() {
        let b = at.neck_bones.get(i.saturating_sub(1)).copied().unwrap_or(chest_b);
        at.spine.push((p, r, b));
    }
    for k in 1..=4 {
        let p = front.lerp(rear, k as f32 / 5.0);
        let r = if k <= 2 { pl.chest_r } else { pl.hip_r.max(pl.belly_r * 0.9) };
        at.spine.push((p, r, if k <= 2 { chest_b } else { hips }));
    }
    at.spine.extend(tail_pts);
    // legs and arms
    let mut tips = Vec::new();
    for sx in [1.0f32, -1.0] {
        let jh = hip + v3(sx * pl.hind.spread * pl.hip_r, -0.35 * pl.hip_r, 0.0);
        bd.leg(&pl.hind, jh, sx, ["Thigh", "Shin", "Foot", "Toes"], hips, &mut tips);
        if pl.legs4 {
            let jf = chest + v3(sx * pl.front.spread * pl.chest_r, -0.4 * pl.chest_r, 0.0);
            bd.leg(&pl.front, jf, sx, ["UpperArm", "Forearm", "Hand", "Fingers"], chest_b, &mut tips);
        } else {
            let ja = chest + fwd * (0.4 * pl.chest_r) + v3(sx * pl.front.spread * pl.chest_r, -0.45 * pl.chest_r, 0.0);
            bd.leg(&pl.front, ja, sx, ["UpperArm", "Forearm", "Hand", "Fingers"], chest_b, &mut tips);
        }
    }
    at.tips = tips;
    Skeleton { segs: bd.segs, bones: bd.bones, at }
}
