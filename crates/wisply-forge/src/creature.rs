//! Creatures: dinosaurs, mammals, birds and dragons. A species models its anatomy as bones and
//! volumes (`sculpt`); here that becomes a watertight mesh with a painted skin, small closed
//! shells (eyes, teeth, claws, horns) and a rig with animation clips.

mod beast;
mod bird;
pub mod breeds;
pub mod clips;
mod common;
mod dragon;
mod field;
mod hair;
mod horse;
pub mod joints;
mod kinds;
mod longneck;
mod mammal;
mod mesh;
mod parts;
mod raptor;
mod sculpt;
mod skin;
mod trex;
mod wing;

use field::{Body, Prim};
use kinds::{Kit, hex, kit, lin};
use sculpt::{Focus, Paint, Sculpt, Shape, Shell};
pub use skin::PATTERNS;
use skin::{Coat, Spot, srgb};

use crate::human::{Piece, Skin};
use crate::math::{Aabb, V3, smoothstep, v3};
use crate::mesh::{Mesh, Raw};
use rayon::prelude::*;
use std::sync::{Arc, Mutex};

/// Triangles of an animal for games. The relief of the coat is in the normal map, more triangles do
/// not show even close up.
pub const GAME_TRIS: usize = 8000;

pub const KINDS: [&str; 11] =
    ["trex", "raptor", "longneck", "horse", "dragon", "dog", "cat", "cow", "bird", "triceratops", "stegosaurus"];

/// One `creature` line.
#[derive(Clone, Debug)]
pub struct CreatureSpec {
    pub name: String,
    pub line: usize,
    pub kind: String,
    /// a lion is a `cat` with this
    pub breed: breeds::Breed,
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
            breed: breeds::PLAIN,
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
        "trex" | "t-rex" | "rex" | "tyrannosaurus" | "dino" | "dinosaur" | "theropod" | "allosaurus" => "trex",
        "raptor" | "velociraptor" | "deinonychus" | "utahraptor" => "raptor",
        "longneck" | "sauropod" | "brachio" | "brachiosaurus" | "diplodocus" | "apatosaurus" | "brontosaurus" => {
            "longneck"
        }
        "horse" | "pony" | "stallion" | "mare" => "horse",
        "dragon" | "wyvern" | "drake" => "dragon",
        "dog" | "puppy" | "hound" => "dog",
        "cat" | "kitten" => "cat",
        "cow" | "cattle" => "cow",
        "bird" | "eagle" | "hawk" | "falcon" => "bird",
        "triceratops" | "trike" => "triceratops",
        "stegosaurus" | "stego" => "stegosaurus",
        _ => return breeds::breed_of(&w).map(|b| b.kind),
    })
}

/// The word a `creature` line takes for `w`: the breed or the kind.
pub fn word_of(w: &str) -> Option<&'static str> {
    breeds::breed_of(w).map(|b| b.names[0]).or_else(|| kind_of(w))
}

/// The length the creature is built with: `length=` or the kind's real size.
pub fn real_length(spec: &CreatureSpec) -> f32 {
    if spec.length > 0.0 { spec.length.clamp(0.05, 200.0) } else { kit(kind_of(&spec.kind).unwrap_or("trex")).length }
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

/// The multipliers of the line, kept within what the anatomy survives (also turns NaN away).
fn shape_of(spec: &CreatureSpec, kit: &Kit) -> Shape {
    let f = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { 1.0 };
    let o = |v: Option<f32>, d: f32| v.map_or(d, |x| f(x, 0.0, 3.0));
    Shape {
        neck: f(spec.neck, 0.4, 2.5),
        tail: f(spec.tail, 0.25, 2.5),
        leg: f(spec.leg, 0.5, 2.0),
        bulk: f(spec.bulk, 0.6, 1.8),
        snout: f(spec.snout, 0.5, 1.8),
        jaw: f(spec.jaw, 0.0, 1.8),
        horns: o(spec.horns, kit.horns),
        crest: o(spec.crest, kit.crest),
        wings: o(spec.wings, kit.wings),
        mane: kit.mane || spec.mane.is_some(),
        wyvern: spec.legs == Some(2),
        breed: spec.breed,
    }
}

fn coat_of(spec: &CreatureSpec, kit: &Kit) -> Coat {
    let mut c = kit.coat.clone();
    if let Some(x) = spec.color {
        c.base = lin(x);
        if spec.belly.is_none() {
            c.belly = c.base.map(|v| (v * 1.6 + 0.08).min(1.0));
        }
    }
    if let Some(x) = spec.belly {
        c.belly = lin(x);
    }
    if let Some(x) = spec.mark {
        c.mark = lin(x);
    }
    if let Some(x) = spec.breed.beak {
        c.hoof = hex(x);
    }
    if let Some(p) = &spec.pattern {
        c.pattern = p.clone();
    }
    c
}

fn colour_of(paint: Paint, spec: &CreatureSpec, kit: &Kit, coat: &Coat) -> ([f32; 3], f32) {
    let pick = |a: Option<[f32; 3]>, b: [f32; 3]| a.map_or(b, lin);
    match paint {
        Paint::Eye => (pick(spec.eyes, kit.eye), 0.06),
        Paint::Pupil => ([0.003; 3], 0.06),
        Paint::Tooth => (hex("#cdbb8e"), 0.24),
        Paint::Claw => (kit.horn, 0.35),
        Paint::Horn => (pick(spec.horn_col, kit.horn), 0.45),
        Paint::Mane => (pick(spec.mane, kit.mane_col), 0.65),
        Paint::Rim => (coat.base.map(|x| x * 0.09), 0.5),
        Paint::Mark => (pick(spec.horn_col, coat.mark), 0.55),
        Paint::Web => (coat.base.map(|x| x * 0.55), 0.6),
        Paint::Skin => (coat.base.map(|x| x * 0.7), 0.68),
    }
}

fn piece(what: &'static str, color: [f32; 3], rough: f32, mesh: Mesh) -> Piece {
    // pieces carry sRGB colours like the person pieces
    let c = color.map(|x| if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 });
    Piece { what, pattern: None, color: c, rough, double_sided: false, mesh }
}

/// How much a place matters (1 = plain skin), strongest near a focus.
fn importance(focus: &[Focus], p: V3) -> f32 {
    focus.iter().fold(1.0, |w, f| w.max(1.0 + (f.weight - 1.0) * smoothstep(1.5 * f.r, 0.9 * f.r, (p - f.at).len())))
}

/// Thicken what is finer than the sampling grid, so no tail tip or ear falls apart.
fn thicken(prims: &mut [Prim], min: f32) {
    for p in prims {
        match &mut p.shape {
            field::Shape::Cone { ra, rb, su, .. } => {
                let m = min * su.max(1.0 / *su);
                *ra = ra.max(m);
                *rb = rb.max(m);
            }
            field::Shape::Oval { r, .. } => *r = r.max(V3::splat(min)),
        }
    }
}

/// What every detail level of one animal starts from.
struct Base {
    s: Sculpt,
    shells: Vec<Shell>,
    body: Body,
    raw: Raw,
    extent: f32,
    h: f32,
}

/// The last animal built: its far levels of detail are cut from the same mesh instead of being
/// sculpted again. The result is the same with or without it.
static LAST: Mutex<Option<(String, Arc<Base>)>> = Mutex::new(None);

/// `game`: the triangle budget of the nearest level, `None` for the full model.
fn base_of(spec: &CreatureSpec, kit: &Kit, game: Option<usize>) -> Arc<Base> {
    let key = format!("{:?}", (spec, game));
    if let Some((k, b)) = LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        && *k == key
    {
        return b.clone();
    }
    let shape = shape_of(spec, kit);
    let mut s = Sculpt::default();
    (kit.build)(&mut s, &shape);
    if !kit.own_horns {
        common::horns(&mut s, shape.horns);
    }
    common::crest(&mut s, shape.crest);
    // --- the sampling grid follows the size of the animal
    let bounds = s.l.add.iter().fold(Aabb::EMPTY, |b, p| b.union(&p.bounds()));
    let extent = bounds.size().max_elem().max(1e-3);
    let h = extent / if game.is_some() { 100.0 } else { 200.0 };
    thicken(&mut s.l.add, 0.55 * h);
    let body = Body::new(s.l.clone());
    // --- shells first: the body gets the triangles they leave over
    let shells = merge(std::mem::take(&mut s.shells));
    let target = game.map_or(70_000, |b| body_budget(b, &shells));
    let raw = body_mesh(&body, &s.focus, h, target);
    let base = Arc::new(Base { s, shells, body, raw, extent, h });
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, base.clone()));
    base
}

fn body_budget(budget: usize, shells: &[Shell]) -> usize {
    let taken: usize = shells.iter().map(|x| x.mesh.tri_count()).sum();
    budget.saturating_sub(taken).max(budget * 9 / 20).max(2000)
}

/// The smooth, closed body mesh, cut down to `target` triangles.
fn body_mesh(body: &Body, focus: &[Focus], h: f32, target: usize) -> Raw {
    let fine: Vec<mesh::Fine> = focus
        .iter()
        .map(|f| {
            let e = V3::splat(f.r);
            // a box refines whole slabs of the grid, so its cells are no finer than the low mesh can show
            mesh::Fine { lo: f.at - e, hi: f.at + e, h: (h / 1.6).min(f.r / 11.0) }
        })
        .collect();
    let prof = std::env::var_os("FORGE_PROF").is_some();
    let t = std::time::Instant::now();
    let mut raw = mesh::polygonize(body, h, &fine);
    if prof {
        eprintln!("creature polygonized {} triangles in {:?}", raw.tri.len(), t.elapsed());
    }
    mesh::simplify(&mut raw, target, &|p| importance(focus, p));
    if prof {
        eprintln!("creature simplified after {:?}", t.elapsed());
    }
    raw
}

/// Lay out the atlas and bake colour and the normals of the full surface onto the low mesh.
fn bake_skin(body: &Body, coat: &Coat, s: &Sculpt, low: &Mesh, res: usize, h: f32) -> Option<(Mesh, Vec<u8>, Vec<u8>)> {
    let l = coat.size;
    let e = 0.00045 * l;
    let density = |p: V3| importance(&s.focus, p).sqrt().min(2.9);
    let shade = |p: V3, n: V3| {
        let (mut q, mut real) = body.project(p, e, 2);
        if (q - p).len() > 2.0 * h {
            (q, real) = (p, n);
        }
        let prim = body.owner(q);
        let spot = Spot { p: q, n: real, prim };
        let ao = coat.occlusion(body, q, real);
        let col = coat.colour(&spot).map(|c| srgb(c * ao));
        let side = if real.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
        let t = real.cross(side).norm();
        let b = real.cross(t);
        let relief = coat.height4([q + t * e, q - t * e, q + b * e, q - b * e], &spot, &s.folds);
        let gx = (relief[0] - relief[1]) / (2.0 * e);
        let gy = (relief[2] - relief[3]) / (2.0 * e);
        (col, (real - t * gx - b * gy).norm())
    };
    crate::bake::paint_atlas_surface(low, res, &density, &shade)
}

/// Up to 4 bone weights: the volumes (and wing bones) a point lies closest to, blended over
/// `blend` metres.
fn weigh(s: &Sculpt, p: V3, blend: f32) -> [(u16, f32); 4] {
    let mut per = vec![f32::MAX; s.bones.len()];
    for q in s.l.add.iter().chain(&s.l.late) {
        per[q.bone] = per[q.bone].min(q.dist(p));
    }
    for &(a, b, r, bone) in &s.holders {
        let d = b - a;
        let t = ((p - a).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
        per[bone] = per[bone].min((p - (a + d * t)).len() - r);
    }
    let dmin = per.iter().copied().fold(f32::MAX, f32::min);
    let mut near: Vec<(usize, f32)> = per
        .iter()
        .enumerate()
        .map(|(b, d)| (b, (1.0 - (d - dmin) / blend).max(0.0).powi(2)))
        .filter(|x| x.1 > 0.0)
        .collect();
    near.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    near.truncate(4);
    let sum: f32 = near.iter().map(|x| x.1).sum::<f32>().max(1e-9);
    let mut out = [(0u16, 0.0f32); 4];
    for (i, (b, w)) in near.into_iter().enumerate() {
        out[i] = (b as u16, w / sum);
    }
    if out[0].1 == 0.0 {
        out[0].1 = 1.0;
    }
    out
}

/// One piece per material, in the order the shells first appear.
fn merge(shells: Vec<Shell>) -> Vec<Shell> {
    let mut out: Vec<Shell> = Vec::new();
    for sh in shells {
        match out.iter_mut().find(|x| x.what == sh.what && x.paint == sh.paint && x.bone == sh.bone) {
            Some(x) => x.mesh.append(&sh.mesh),
            None => out.push(sh),
        }
    }
    out
}

/// Stand the animal on the ground at its wanted size, then turn it.
fn place(pieces: &mut [Piece], skin: &mut Skin, scale: f32, turn: f32) {
    let bb = pieces.iter().fold(Aabb::EMPTY, |b, pc| b.union(&Aabb::from_points(&pc.mesh.pos)));
    let lift = if bb.is_empty() { 0.0 } else { -bb.min.y };
    let (sn, cs) = turn.to_radians().sin_cos();
    let rot = |n: V3| v3(n.x * cs + n.z * sn, n.y, -n.x * sn + n.z * cs);
    let at = |p: V3| rot(p + v3(0.0, lift, 0.0)) * scale;
    for pc in pieces.iter_mut() {
        pc.mesh.pos.iter_mut().for_each(|p| *p = at(*p));
        pc.mesh.nrm.iter_mut().for_each(|n| *n = rot(*n));
    }
    skin.ref_pos.iter_mut().for_each(|p| *p = at(*p));
    skin.bones.iter_mut().for_each(|b| b.head = at(b.head));
}

/// The bone names a creature will have, its number of legs and whether it is a bird, without building its surface.
pub(crate) fn bone_names(spec: &CreatureSpec) -> (Vec<String>, usize, bool) {
    let kind = kind_of(&spec.kind).unwrap_or("trex");
    let kit = kit(kind);
    let mut s = Sculpt::default();
    (kit.build)(&mut s, &shape_of(spec, &kit));
    (s.bones.into_iter().map(|b| b.name).collect(), kit.legs as usize, kind == "bird")
}

/// Build one creature. `budget` = max triangles (None = full detail).
pub fn build(spec: &CreatureSpec, budget: Option<usize>, warns: &mut Vec<String>) -> Result<Creature, String> {
    let kind = kind_of(&spec.kind).unwrap_or_else(|| {
        warns.push(format!("creature kind '{}' unknown, using trex (kinds: {})", spec.kind, KINDS.join("|")));
        "trex"
    });
    let kit = kit(kind);
    if spec.legs.is_some_and(|n| n != kit.legs) && kind != "dragon" {
        warns.push(format!(
            "creature {}: legs={} is fixed for {kind} (only the dragon takes legs=2)",
            spec.name, kit.legs
        ));
    }
    // same switch as the pipeline's: where the time of a build goes, on stderr only
    let prof = std::env::var_os("FORGE_PROF").is_some();
    let t0 = std::time::Instant::now();
    let step = |what: &str| {
        if prof {
            eprintln!("creature {kind} {what} {:?}", t0.elapsed());
        }
    };
    // a far level of detail has a smaller atlas and fewer triangles
    let coarse = budget.map_or(1.0, |b| (GAME_TRIS as f32 / b.max(1) as f32).sqrt().clamp(1.0, 2.0));
    let base = base_of(spec, &kit, budget.map(|b| b.max(GAME_TRIS)));
    let (s, body, extent, h) = (&base.s, &base.body, base.extent, base.h);
    step("sculpted and meshed");
    let mut raw = base.raw.clone();
    if let Some(b) = budget.filter(|b| *b < GAME_TRIS) {
        mesh::simplify(&mut raw, body_budget(b, &base.shells), &|p| importance(&s.focus, p));
    }
    step("level of detail");
    if !raw.is_closed() {
        warns.push(format!("creature {}: body shell not closed", spec.name));
    }
    let nrm: Vec<V3> = raw.pos.par_iter().map(|p| body.grad(*p, 0.3 * h).norm()).collect();
    let mut low = Mesh { pos: raw.pos, nrm, uv: Vec::new(), idx: Vec::new() };
    low.uv = vec![[0.0; 2]; low.pos.len()];
    low.idx = raw.tri.iter().flat_map(|t| t.iter().copied()).collect();
    let mut coat = coat_of(spec, &kit);
    coat.size = extent;
    coat.back = s.spine.first().map_or(0.0, |(c, h, _)| c.y + h);
    coat.neck_z = s.spine.get(1).map_or(0.0, |(c, _, _)| c.z);
    coat.tail_z = s.bones.iter().find(|b| b.name == "Tail1").map_or(f32::MIN, |b| b.head.z);
    coat.muzzle = s.head.map(|(h, _)| (h.p(1.0, -0.04, 0.0), h.d(0.36)));
    let res = match budget {
        Some(_) if coarse > 1.2 => 512,
        Some(_) => 1024,
        None => 2048,
    };
    let (body_piece, tex, nrm) = match bake_skin(body, &coat, s, &low, res, h) {
        Some((m, t, n)) => (m, Some((res, t)), Some(n)),
        None => {
            warns.push("creature texture: atlas did not fit, plain colour".into());
            (low, None, None)
        }
    };
    step("baked");
    // --- size, pieces, weights
    let mut z = body_piece.bounds();
    // a bird is measured to the end of its tail feathers
    for sh in base.shells.iter().filter(|sh| sh.what == "feathers") {
        sh.mesh.pos.iter().for_each(|p| z.add(*p));
    }
    let natural = (z.max.z - z.min.z).max(1e-3);
    let want = real_length(spec);
    let blend = 0.011 * extent;
    let mut pieces = vec![Piece {
        what: "body",
        pattern: None,
        color: [1.0, 1.0, 1.0],
        rough: match coat.cover {
            skin::Cover::Scales => 0.66,
            skin::Cover::Hide => 0.7,
            skin::Cover::Fur | skin::Cover::Feathers => 0.78,
        },
        double_sided: false,
        mesh: body_piece,
    }];
    let mut ref_pos = pieces[0].mesh.pos.clone();
    let mut ref_w: Vec<[(u16, f32); 4]> = ref_pos.par_iter().map(|p| weigh(s, *p, blend)).collect();
    for sh in &base.shells {
        let (col, rough) = colour_of(sh.paint, spec, &kit, &coat);
        for v in &sh.mesh.pos {
            ref_pos.push(*v);
            ref_w.push(match sh.bone {
                Some(b) => [(b as u16, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)],
                None => weigh(s, *v, blend * 0.6),
            });
        }
        pieces.push(piece(sh.what, col, rough, sh.mesh.clone()));
    }
    let mut skin = Skin { bones: s.bones.clone(), ref_pos, ref_w, extra: Default::default() };
    place(&mut pieces, &mut skin, want / natural, spec.turn);
    step("weighed");
    Ok(Creature { pieces, tex, nrm, skin, length: want })
}
