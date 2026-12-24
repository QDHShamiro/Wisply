//! Creatures: dinosaurs, horses, dragons and the like from one kit. A body plan gives a skeleton,
//! the skeleton a smooth signed distance field that is meshed watertight, a painted skin texture
//! (scales, stripes, spots, fur) and a generic rig; eyes, teeth, claws, horns, spikes, mane and
//! wings are added as small closed shells.

mod coat;
mod extra;
mod field;
mod kinds;
mod skeleton;

pub use coat::PATTERNS;
use field::{Body, Seg};
use kinds::{hex, kit, lin};
use skeleton::{Leg, Plan};

use crate::human::{Piece, Skin, SkinBone};
use crate::math::{Aabb, V3, v3};
use crate::mesh::{Mesh, Raw};

pub const KINDS: [&str; 5] = ["trex", "raptor", "longneck", "horse", "dragon"];

/// One `creature` line.
#[derive(Clone, Debug)]
pub struct CreatureSpec {
    pub name: String,
    pub line: usize,
    pub kind: String,
    /// nose to tail tip in metres (0 = the kind's own size)
    pub length: f32,
    pub at: V3,
    pub turn: f32,
    /// multipliers of the kind's neck, tail and leg length, body bulk, snout and jaw
    pub neck: f32,
    pub tail: f32,
    pub leg: f32,
    pub bulk: f32,
    pub snout: f32,
    pub jaw: f32,
    pub horns: Option<f32>,
    pub crest: Option<f32>,
    pub wings: Option<f32>,
    pub legs: Option<u8>,
    pub color: Option<[f32; 3]>,
    pub belly: Option<[f32; 3]>,
    pub pattern: Option<String>,
    pub mark: Option<[f32; 3]>,
    pub mane: Option<[f32; 3]>,
    pub horn_col: Option<[f32; 3]>,
    pub eyes: Option<[f32; 3]>,
}

impl Default for CreatureSpec {
    fn default() -> Self {
        CreatureSpec {
            name: "creature".into(),
            line: 0,
            kind: "trex".into(),
            length: 0.0,
            at: V3::ZERO,
            turn: 0.0,
            neck: 1.0,
            tail: 1.0,
            leg: 1.0,
            bulk: 1.0,
            snout: 1.0,
            jaw: 1.0,
            horns: None,
            crest: None,
            wings: None,
            legs: None,
            color: None,
            belly: None,
            pattern: None,
            mark: None,
            mane: None,
            horn_col: None,
            eyes: None,
        }
    }
}

/// Kind name from a word (aliases: dino, sauropod, brachio, velociraptor, pony, wyvern ...).
pub fn kind_of(w: &str) -> Option<&'static str> {
    let w = w.to_ascii_lowercase();
    Some(match w.as_str() {
        "trex" | "t-rex" | "tyrannosaurus" | "dino" | "dinosaur" | "theropod" | "allosaurus" => "trex",
        "raptor" | "velociraptor" | "deinonychus" | "utahraptor" => "raptor",
        "longneck" | "sauropod" | "brachio" | "brachiosaurus" | "diplodocus" | "apatosaurus" | "brontosaurus" => {
            "longneck"
        }
        "horse" | "pony" | "stallion" | "mare" | "donkey" | "zebra" => "horse",
        "dragon" | "wyvern" | "drake" => "dragon",
        _ => return None,
    })
}

/// The length the creature is built with: `length=` or the kind's real size.
pub fn real_length(spec: &CreatureSpec) -> f32 {
    if spec.length > 0.0 { spec.length.clamp(0.05, 200.0) } else { kinds::kit(&spec.kind).length }
}

fn scale_leg(l: &mut Leg, k: f32) {
    l.seg = l.seg.map(|x| x * k);
    l.r = l.r.map(|x| x * k);
}

fn scale_plan(p: &mut Plan, k: f32) {
    for x in [
        &mut p.b,
        &mut p.hip_r,
        &mut p.belly_r,
        &mut p.chest_r,
        &mut p.neck_len,
        &mut p.head_len,
        &mut p.head_h,
        &mut p.head_w,
        &mut p.tail_len,
        &mut p.tail_r,
    ] {
        *x *= k;
    }
    p.neck_r = p.neck_r.map(|x| x * k);
    scale_leg(&mut p.hind, k);
    scale_leg(&mut p.front, k);
}

/// Nose to tail tip along z.
fn length_of(segs: &[Seg]) -> f32 {
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for s in segs {
        for p in [s.a, s.b] {
            lo = lo.min(p.z);
            hi = hi.max(p.z);
        }
    }
    hi - lo
}

/// A body part that is weighted to bones: a capsule or a body segment.
struct Holder {
    a: V3,
    b: V3,
    r: f32,
    bone: usize,
}

fn cap_dist(h: &Holder, p: V3) -> f32 {
    let d = h.b - h.a;
    let t = ((p - h.a).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
    (p - (h.a + d * t)).len() - h.r
}

/// Up to 4 bone weights by the nearest holders, blended over `blend` metres.
fn weigh(holders: &[Holder], p: V3, blend: f32) -> [(u16, f32); 4] {
    let ds: Vec<(f32, usize)> = holders.iter().map(|h| (cap_dist(h, p), h.bone)).collect();
    let dmin = ds.iter().map(|d| d.0).fold(f32::MAX, f32::min);
    let mut per: Vec<(usize, f32)> = Vec::new();
    for (d, b) in ds {
        let w = (1.0 - (d - dmin) / blend).max(0.0).powi(2);
        if w <= 0.0 {
            continue;
        }
        match per.iter_mut().find(|x| x.0 == b) {
            Some(x) => x.1 = x.1.max(w),
            None => per.push((b, w)),
        }
    }
    per.sort_by(|a, b| b.1.total_cmp(&a.1));
    per.truncate(4);
    let sum: f32 = per.iter().map(|x| x.1).sum::<f32>().max(1e-9);
    let mut out = [(0u16, 0.0f32); 4];
    for (i, (b, w)) in per.into_iter().enumerate() {
        out[i] = (b as u16, w / sum);
    }
    if out[0].1 == 0.0 {
        out[0].1 = 1.0;
    }
    out
}

pub struct Creature {
    pub pieces: Vec<Piece>,
    /// texture of the `body` piece (size, RGBA8 sRGB)
    pub tex: Option<(usize, Vec<u8>)>,
    /// tangent-space normal map of the body (RGB8, same size as `tex`)
    pub nrm: Option<Vec<u8>>,
    pub skin: Skin,
    pub length: f32,
}

fn piece(what: &'static str, color: [f32; 3], rough: f32, mesh: Mesh) -> Piece {
    // pieces carry sRGB colours like the person pieces
    let c = color.map(|x| if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 });
    Piece { what, pattern: None, color: c, rough, double_sided: false, mesh }
}

/// Build one creature. `budget` = max triangles (None = full detail).
pub fn build(spec: &CreatureSpec, budget: Option<usize>, warns: &mut Vec<String>) -> Result<Creature, String> {
    let kind = kind_of(&spec.kind).unwrap_or_else(|| {
        warns.push(format!("creature kind '{}' unknown, using trex (kinds: {})", spec.kind, KINDS.join("|")));
        "trex"
    });
    let mut k = kit(kind);
    let pl = &mut k.plan;
    // shape multipliers
    pl.neck_len *= spec.neck.clamp(0.2, 4.0);
    pl.tail_len *= spec.tail.clamp(0.1, 4.0);
    let lg = spec.leg.clamp(0.3, 3.0);
    pl.hind.seg = pl.hind.seg.map(|x| x * lg);
    pl.front.seg = pl.front.seg.map(|x| x * lg);
    let bulk = spec.bulk.clamp(0.4, 2.5);
    pl.hip_r *= bulk;
    pl.belly_r *= bulk;
    pl.chest_r *= bulk;
    pl.neck_r = pl.neck_r.map(|x| x * bulk.sqrt());
    pl.tail_r *= bulk.sqrt();
    pl.snout = (pl.snout * spec.snout.clamp(0.3, 2.0)).clamp(0.15, 0.8);
    pl.head_len *= 0.6 + 0.4 * spec.snout.clamp(0.3, 2.0);
    pl.jaw *= spec.jaw.clamp(0.0, 2.0);
    if let Some(n) = spec.legs {
        pl.legs4 = n >= 4;
        if n >= 4 && !k.plan.legs4 {
            k.plan.front = k.plan.hind.clone();
        }
    }
    // scale to the wanted length
    let want = if spec.length > 0.0 { spec.length.clamp(0.05, 200.0) } else { k.length };
    let first = skeleton::build(&k.plan);
    let s = want / length_of(&first.segs).max(1e-3);
    scale_plan(&mut k.plan, s);
    let sk = skeleton::build(&k.plan);
    let at = &sk.at;
    let mut segs = sk.segs.clone();
    // the grid: finer for photo quality; no part thinner than the cell
    let pre = Body::new(segs.clone());
    let ext = pre.bounds.size();
    let extent = ext.x.max(ext.y).max(ext.z);
    let h = extent / if budget.is_none() { 230.0 } else { 150.0 };
    for sg in segs.iter_mut() {
        let (ra, rb) = (sg.ra.max(0.75 * h), sg.rb.max(0.75 * h));
        if ra != sg.ra || rb != sg.rb {
            *sg = Seg::new(sg.a, sg.b, ra, rb, sg.aspect, sg.k.max(0.3 * h), sg.bone, sg.tag);
        }
    }
    let body = Body::new(segs);
    // --- extras
    let mut bones = sk.bones.clone();
    let mut holders: Vec<Holder> = Vec::new();
    let mut fixed: Vec<(usize, Mesh, &'static str, [f32; 3], f32)> = Vec::new(); // (bone, mesh, what, colour, rough)
    let mut free: Vec<(Mesh, &'static str, [f32; 3], f32)> = Vec::new();
    let side = at.head_dir.cross(at.head_up).norm();
    let (s0, s1) = at.skull;
    let lo = budget.is_some();
    // eyes high on the skull, a little behind its front end
    let eye_c = s0.lerp(s1, 0.62) + at.head_up * (0.18 * at.head_h);
    let eye_r = (0.075 * at.head_h.max(at.head_w)).max(0.6 * h).min(0.05 * extent);
    let eye_col = spec.eyes.map(lin).unwrap_or(k.eye);
    free.push((extra::eyes(&body, eye_c, side, eye_r), "eyes", eye_col, 0.15));
    // teeth along the upper jaw line
    if k.teeth > 0 && spec.jaw > 0.05 {
        let (_, n1, _, _) = at.snout;
        let a = s0.lerp(s1, 0.55) - at.head_up * (0.2 * at.head_h);
        let b = n1 - at.head_up * (0.12 * at.head_h);
        let n = if lo { (k.teeth * 2 / 3).max(4) } else { k.teeth };
        let len = 0.12 * at.head_h;
        fixed.push((at.head_bone, extra::teeth(&body, a, b, -at.head_up, side, len, n), "teeth", hex("#efe6cf"), 0.35));
    }
    // claws at the toe and finger tips
    if k.claws {
        let mut m = Mesh::default();
        for &(tip, d, r, _) in &at.tips {
            m.append(&extra::claw(tip, d, r.max(0.6 * h)));
        }
        free.push((m, "claws", k.horn, 0.4));
    }
    // horns from the back of the skull, curving back and out
    let horns = spec.horns.unwrap_or(k.horns);
    if horns > 0.01 {
        let mut m = Mesh::default();
        for sx in [-1.0f32, 1.0] {
            let base =
                s0 + at.head_dir * (0.1 * at.head_h) + at.head_up * (0.32 * at.head_h) + side * (sx * 0.3 * at.head_w);
            let dir = (at.head_up * 0.55 - at.head_dir * 0.75 + side * (sx * 0.3)).norm();
            let curl = (-at.head_up * 0.5 + side * (sx * 0.2)).norm();
            let len = horns * 1.6 * at.head_h;
            m.append(&extra::horn(base, dir, curl, len, 0.16 * at.head_h * horns.sqrt(), if lo { 8 } else { 12 }));
        }
        let col = spec.horn_col.map(lin).unwrap_or(k.horn);
        fixed.push((at.head_bone, m, "horns", col, 0.45));
    }
    // back spikes along the spine
    let crest = spec.crest.unwrap_or(k.crest);
    if crest > 0.01 {
        let back = -at.fwd;
        let spine: Vec<(V3, f32, usize)> = at.spine.to_vec();
        let m = extra::spikes(&body, &spine, back, crest);
        let col = spec.horn_col.map(lin).unwrap_or(k.coat.mark);
        free.push((m, "spikes", col, 0.5));
    }
    // mane and tail hair
    if k.mane || spec.mane.is_some() {
        let col = spec.mane.map(lin).unwrap_or(k.mane_col);
        // from the poll (behind the ears) down the neck to the withers
        let mut line: Vec<V3> = Vec::new();
        let poll = s0 + at.head_up * (0.2 * at.head_h);
        line.push(poll);
        for &(p, _, _) in at.spine.iter().take(k.plan.neck_n + 1) {
            line.push(p);
        }
        let mut fine = Vec::new();
        for w in line.windows(2) {
            for i in 0..3 {
                fine.push(w[0].lerp(w[1], i as f32 / 3.0));
            }
        }
        if let Some(l) = line.last() {
            fine.push(*l);
        }
        free.push((extra::mane(&body, &fine, 0.5 * k.plan.neck_r[1].max(k.plan.neck_r[0] * 0.6)), "mane", col, 0.7));
        if kind == "horse" {
            let tail_dir = -at.fwd;
            let top = at.tail_tip.lerp(at.hip, 0.2);
            let m = extra::tail_hair(top, tail_dir, 0.62 * at.hip.y.max(0.1), 1.7 * k.plan.tail_r);
            fixed.push((at.tail_bone, m, "tailhair", col, 0.7));
        }
    }
    // wings: arm bones from the shoulder, fingers fanning out, skin panels between them
    let wings = spec.wings.unwrap_or(k.wings);
    if wings > 0.01 {
        let u = k.plan.b * wings;
        let cr = k.plan.chest_r;
        let mut skin_m = Mesh::default();
        let mut bone_m = Mesh::default();
        for sx in [1.0f32, -1.0] {
            let sd = if sx > 0.0 { "Left" } else { "Right" };
            let sh = at.chest + v3(sx * 0.5 * cr, 0.6 * cr * k.plan.deep.sqrt(), -0.15 * cr);
            let el = sh + v3(sx * 0.8, 0.55, -0.3).norm() * (0.6 * u);
            let wr = el + v3(sx * 0.9, 0.3, 0.35).norm() * (0.85 * u);
            let fdir = [
                v3(sx * 0.55, 0.25, 0.8),
                v3(sx * 0.95, 0.12, 0.15),
                v3(sx * 0.75, -0.08, -0.6),
                v3(sx * 0.35, -0.15, -0.92),
            ];
            let flen = [1.1, 1.8, 1.6, 1.35];
            let tips: Vec<V3> = (0..4).map(|i| wr + fdir[i].norm() * (flen[i] * u)).collect();
            let anchor = at.hip.lerp(at.chest, 0.35) + v3(sx * 0.75 * k.plan.belly_r, 0.45 * k.plan.belly_r, 0.0);
            let b1 = bones.len();
            bones.push(SkinBone { name: format!("{sd}Wing1"), parent: Some(at.chest_bone), head: sh });
            bones.push(SkinBone { name: format!("{sd}Wing2"), parent: Some(b1), head: el });
            bones.push(SkinBone { name: format!("{sd}Wing3"), parent: Some(b1 + 1), head: wr });
            let br = 0.07 * u;
            holders.push(Holder { a: sh, b: el, r: br, bone: b1 });
            holders.push(Holder { a: el, b: wr, r: br, bone: b1 + 1 });
            for t in &tips {
                holders.push(Holder { a: wr, b: *t, r: br * 0.5, bone: b1 + 2 });
            }
            let ring = if lo { 6 } else { 10 };
            bone_m.append(&extra::tube(
                &[(sh, br * 1.3), (el, br), (wr, br * 0.8), (wr + (wr - el).norm() * (0.05 * u), 0.0)],
                ring,
                1.0,
                None,
            ));
            for t in &tips {
                let path: Vec<(V3, f32)> = (0..=4)
                    .map(|i| {
                        let f = i as f32 / 4.0;
                        (wr.lerp(*t, f), br * 0.55 * (1.0 - f * 0.85))
                    })
                    .collect();
                bone_m.append(&extra::tube(&path, ring - 2, 1.0, None));
            }
            // little claw on the thumb
            bone_m.append(&extra::claw(wr + fdir[0].norm() * (0.12 * u), fdir[0].norm(), br * 0.6));
            let th = 0.012 * u;
            let panels = [
                (wr, tips[0], tips[1], 0.1),
                (wr, tips[1], tips[2], 0.14),
                (wr, tips[2], tips[3], 0.14),
                (wr, tips[3], anchor, 0.12),
            ];
            for (ap, e0, e1, sc) in panels {
                skin_m.append(&extra::membrane(ap, e0, e1, sc, th));
            }
            skin_m.append(&extra::membrane(wr, anchor, el, 0.0, th));
            skin_m.append(&extra::membrane(el, anchor, sh, 0.0, th));
        }
        let mb = k.coat.base.map(|x| x * 0.55);
        free.push((skin_m, "wingskin", mb, 0.6));
        free.push((bone_m, "wingbone", k.coat.base, 0.5));
    }
    // --- body mesh
    let mut raw: Raw = body.mesh(h);
    let extra_tris: usize =
        fixed.iter().map(|f| f.1.tri_count()).sum::<usize>() + free.iter().map(|f| f.0.tri_count()).sum::<usize>();
    let (cap, eps0) = match budget {
        Some(b) => (b.saturating_sub(extra_tris.min(b / 3)).max(2000), 0.0015 * extent),
        None => (90_000, 0.0006 * extent),
    };
    let mut eps = eps0;
    let full = raw.clone();
    loop {
        crate::sdf::decimate(&mut raw, eps);
        if raw.tri_count() <= cap || eps > 0.05 * extent {
            break;
        }
        eps *= 1.6;
        raw = full.clone();
    }
    raw.weld();
    if !raw.is_closed() {
        warns.push(format!("creature {}: body shell not closed", spec.name));
    }
    let nrm: Vec<V3> = raw.pos.iter().map(|p| body.grad(*p, 0.5 * h).norm()).collect();
    let mut bm = Mesh { pos: raw.pos.clone(), nrm, uv: vec![[0.0; 2]; raw.pos.len()], idx: Vec::new() };
    bm.idx = raw.tri.iter().flat_map(|t| t.iter().copied()).collect();
    let mut cz = k.coat.clone();
    if let Some(c) = spec.color {
        cz.base = lin(c);
        if spec.belly.is_none() {
            cz.belly = cz.base.map(|x| (x * 1.6 + 0.08).min(1.0));
        }
    }
    if let Some(c) = spec.belly {
        cz.belly = lin(c);
    }
    if let Some(c) = spec.mark {
        cz.mark = lin(c);
    }
    if let Some(p) = &spec.pattern {
        cz.pattern = p.clone();
    }
    cz.size = want;
    let res = if budget.is_none() { 2048 } else { 1024 };
    let paint = |p: V3, n: V3| cz.rgb(&body, p, n);
    let relief = |p: V3, _n: V3| cz.height(&body, p);
    let (body_mesh, tex, nrm) = match crate::bake::paint_atlas_bump(&bm, res, &paint, Some((&relief, want * 0.0008))) {
        Some((m, t, n)) => (m, Some((res, t)), n),
        None => {
            warns.push("creature texture: atlas did not fit, plain colour".into());
            (bm, None, None)
        }
    };
    // too many extra triangles for the game budget: thin them out
    if let Some(b) = budget {
        let total = body_mesh.tri_count() + extra_tris;
        if total > b && extra_tris > 0 {
            let keep = (b.saturating_sub(body_mesh.tri_count()) as f32 / extra_tris as f32).clamp(0.2, 1.0);
            for f in fixed.iter_mut() {
                f.1 = crate::human::decimate_mesh(&f.1, (f.1.tri_count() as f32 * keep) as usize);
            }
            for f in free.iter_mut() {
                f.0 = crate::human::decimate_mesh(&f.0, (f.0.tri_count() as f32 * keep) as usize);
            }
        }
    }
    // --- weights
    for sg in &body.segs {
        let (_, _, r) = sg.nearest(sg.a.lerp(sg.b, 0.5));
        holders.push(Holder { a: sg.a, b: sg.b, r, bone: sg.bone });
    }
    let blend = 0.06 * extent.min(k.plan.b * 3.0);
    let mut pieces = vec![Piece {
        what: "body",
        pattern: None,
        color: [1.0, 1.0, 1.0],
        rough: if cz.scaly { 0.55 } else { 0.75 },
        double_sided: false,
        mesh: body_mesh,
    }];
    let mut ref_pos = Vec::new();
    let mut ref_w = Vec::new();
    for v in &pieces[0].mesh.pos {
        ref_pos.push(*v);
        ref_w.push(weigh(&holders, *v, blend));
    }
    for (bone, m, what, col, rough) in fixed {
        for v in &m.pos {
            ref_pos.push(*v);
            ref_w.push([(bone as u16, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
        }
        pieces.push(piece(what, col, rough, m));
    }
    for (m, what, col, rough) in free {
        for v in &m.pos {
            ref_pos.push(*v);
            ref_w.push(weigh(&holders, *v, blend * 0.5));
        }
        pieces.push(piece(what, col, rough, m));
    }
    // --- stand on the ground, turn
    let mut bb = Aabb::EMPTY;
    for pc in &pieces {
        bb = bb.union(&Aabb::from_points(&pc.mesh.pos));
    }
    let lift = -bb.min.y;
    let rot = spec.turn.to_radians();
    let (sn, cs) = (rot.sin(), rot.cos());
    let place = |p: V3| -> V3 {
        let q = p + v3(0.0, lift, 0.0);
        v3(q.x * cs + q.z * sn, q.y, -q.x * sn + q.z * cs)
    };
    let turn = |n: V3| v3(n.x * cs + n.z * sn, n.y, -n.x * sn + n.z * cs);
    for pc in pieces.iter_mut() {
        for p in pc.mesh.pos.iter_mut() {
            *p = place(*p);
        }
        for n in pc.mesh.nrm.iter_mut() {
            *n = turn(*n);
        }
    }
    for p in ref_pos.iter_mut() {
        *p = place(*p);
    }
    for b in bones.iter_mut() {
        b.head = place(b.head);
    }
    Ok(Creature { pieces, tex, nrm, skin: Skin { bones, ref_pos, ref_w }, length: want })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed(m: &Mesh) -> bool {
        crate::mesh::closed_tris(&m.pos, m.idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]))
    }

    #[test]
    fn every_kind_builds_a_closed_rigged_body_in_the_game_budget() {
        for kind in KINDS {
            let spec = CreatureSpec { kind: kind.into(), name: kind.into(), ..Default::default() };
            let mut w = Vec::new();
            let c = build(&spec, Some(crate::human::GAME_TRIS), &mut w).unwrap();
            let body = &c.pieces[0].mesh;
            assert!(closed(body), "{kind}: body not closed");
            let tris: usize = c.pieces.iter().map(|p| p.mesh.tri_count()).sum();
            assert!(tris <= crate::human::GAME_TRIS + 500, "{kind}: {tris} tris");
            let bb = Aabb::from_points(&body.pos);
            assert!(bb.min.y.abs() < 0.05 * c.length, "{kind}: floats {}", bb.min.y);
            let l = bb.size().z;
            assert!((l - c.length).abs() < 0.15 * c.length, "{kind}: length {l} vs {}", c.length);
            assert!(c.skin.bones.len() > 20, "{kind}: {} bones", c.skin.bones.len());
            assert_eq!(c.skin.ref_pos.len(), c.pieces.iter().map(|p| p.mesh.pos.len()).sum::<usize>());
            assert!(c.tex.is_some(), "{kind}: no texture");
            for p in &c.pieces {
                assert!(
                    p.mesh.pos.iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite()),
                    "{kind}: {} has NaN",
                    p.what
                );
            }
            for p in &c.pieces[1..] {
                assert!(closed(&p.mesh), "{kind}: {} not closed", p.what);
            }
        }
    }
}
