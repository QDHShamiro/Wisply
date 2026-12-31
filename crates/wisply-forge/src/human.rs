//! Parametric people. The base is the CC0 MakeHuman hm08 mesh (packed into `human.bin` by
//! tools/human_pack.py): macro targets (sex, age, muscle, weight, height, proportions, ethnic mix)
//! are mixed with piecewise-linear weights, regional targets come in as `morph` lines. The 53-bone
//! game rig is fitted from the joint cubes, the arms are posed (T-pose by default), clothes are cut
//! from the body by bone region (a person is never built bare) and the bones get Unity-Humanoid
//! names. `game` quality is decimated to a triangle budget.

use crate::math::{V3, v3};
use crate::mesh::Mesh;
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::OnceLock;

mod bake;
mod cap;
mod cloth;
mod decimate;
mod edges;
mod express;
pub mod face;
mod hair;
mod hairdo;
mod hairtex;
mod hang;
mod head;
mod knees;
mod locks;
mod marks;
mod morph;
mod neckwear;
mod pose;
mod reflow;
mod sew;
pub mod shape;
mod shoulder;
mod skinpaint;
mod tailor;
mod wear;
use cloth::{clip_mesh, cloth, drape, lathe, lens, loosen, strip, vertex_normals};
pub use decimate::decimate_mesh;
pub use morph::SkinExtra;
pub use wear::SHOES;

/// Game triangle budget of one person at `--lod` detail 1.
pub const GAME_TRIS: usize = 14000;

struct BoneDef {
    name: String,
    parent: i16,
    head: Vec<u16>,
    tail: Vec<u16>,
}

/// One target. A person uses about forty of the 790, so each is unpacked when it is first asked for.
struct Target {
    name: String,
    n: usize,
    /// bytes unpacked, and where it lies in the file
    raw: usize,
    at: std::ops::Range<usize>,
}

/// The vertices a target moves and how far.
#[derive(Default)]
struct Moves {
    idx: Vec<u16>,
    d: Vec<[i16; 3]>,
}

fn moves(b: &[u8], n: usize) -> Result<Moves, String> {
    let mut r = Rd { b, o: 0 };
    let mut idx = Vec::with_capacity(n);
    let mut last = -1i64;
    for _ in 0..n {
        last += r.var()? as i64 + 1;
        idx.push(last as u16);
    }
    let mut d = vec![[0i16; 3]; n];
    for k in 0..3 {
        for x in d.iter_mut() {
            x[k] = r.zz()? as i16;
        }
    }
    Ok(Moves { idx, d })
}

/// The packed base: metres, Y up, front +Z, feet near y = -0.85.
pub struct Asset {
    pos: Vec<V3>,
    uv: Vec<[f32; 2]>,
    /// (group, 4 corners of (vertex, uv)); a 4th vertex of 0xFFFF = triangle
    faces: Vec<(u8, [(u16, u16); 4])>,
    bones: Vec<BoneDef>,
    /// per vertex: (bone, weight)
    vw: Vec<Vec<(u16, f32)>>,
    targets: Vec<Target>,
    /// the file, for the targets not asked for yet, and those that were
    file: Vec<u8>,
    read: Vec<OnceLock<Moves>>,
}

impl Asset {
    fn moves(&self, target: usize) -> &Moves {
        self.read[target].get_or_init(|| {
            let t = &self.targets[target];
            unpack(&self.file[t.at.clone()], t.raw).and_then(|b| moves(&b, t.n)).unwrap_or_default()
        })
    }

    fn named(&self, target: &str) -> Option<&Moves> {
        self.targets.iter().position(|t| t.name == target).map(|i| self.moves(i))
    }
}

/// The decoder of the PNG reader: several times faster than the one of the ZIP files.
fn unpack(b: &[u8], raw: usize) -> Result<Vec<u8>, String> {
    fdeflate::decompress_to_vec_bounded(b, raw).map_err(|_| "human.bin is damaged".into())
}

const G_BODY: u8 = 0;
const G_EYE_L: u8 = 1;
const G_EYE_R: u8 = 2;
const G_SKIRT: u8 = 5;
const TARGET_SCALE: f32 = 1.0 / 2000.0;

struct Rd<'a> {
    b: &'a [u8],
    o: usize,
}

impl Rd<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.o..self.o + n).ok_or("human.bin is truncated")?;
        self.o += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(self.u16()? as i16)
    }
    fn u32(&mut self) -> Result<u32, String> {
        let s = self.take(4)?;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn name(&mut self) -> Result<String, String> {
        let n = self.u8()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn var(&mut self) -> Result<u64, String> {
        let mut v = 0u64;
        let mut sh = 0;
        loop {
            let b = self.u8()?;
            v |= ((b & 0x7F) as u64) << sh;
            if b & 0x80 == 0 {
                return Ok(v);
            }
            sh += 7;
            if sh > 63 {
                return Err("bad varint in human.bin".into());
            }
        }
    }
    fn zz(&mut self) -> Result<i64, String> {
        let v = self.var()?;
        Ok(((v >> 1) as i64) ^ -((v & 1) as i64))
    }
}

fn load(file: Vec<u8>) -> Result<Asset, String> {
    if !file.starts_with(b"FHU2") {
        return Err("human.bin: wrong file".into());
    }
    // the index: the mesh, then every target with its name, both packed behind it in this order
    let mut r = Rd { b: &file, o: 4 };
    let (base, mut end, count) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
    let mut targets = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        let (name, n, raw) = (r.name()?, r.u16()? as usize, r.u32()? as usize);
        let from = end;
        end += r.u32()? as usize;
        targets.push(Target { name, n, raw, at: from..end });
    }
    let start = r.o;
    if file.len() != start + end {
        return Err("human.bin is truncated".into());
    }
    let packed = targets.first().map_or(end, |t| t.at.start);
    for t in &mut targets {
        t.at = start + t.at.start..start + t.at.end;
    }
    let raw = unpack(&file[start..start + packed], base)?;
    let mut r = Rd { b: &raw, o: 0 };
    if r.take(4)? != b"FHUM" || r.u32()? != 1 {
        return Err("human.bin: unknown version".into());
    }
    let nv = r.u32()? as usize;
    let mut pos = Vec::with_capacity(nv);
    for _ in 0..nv {
        pos.push(v3(r.f32()?, r.f32()?, r.f32()?));
    }
    let nt = r.u32()? as usize;
    let mut uv = Vec::with_capacity(nt);
    for _ in 0..nt {
        uv.push([r.f32()?, r.f32()?]);
    }
    let nf = r.u32()? as usize;
    let mut faces = Vec::with_capacity(nf);
    for _ in 0..nf {
        let g = r.u8()?;
        let mut c = [(0u16, 0u16); 4];
        for x in c.iter_mut() {
            *x = (r.u16()?, r.u16()?);
        }
        faces.push((g, c));
    }
    let nb = r.u32()? as usize;
    let mut bones = Vec::with_capacity(nb);
    for _ in 0..nb {
        let name = r.name()?;
        let parent = r.i16()?;
        let mut ends = [Vec::new(), Vec::new()];
        for e in ends.iter_mut() {
            let n = r.u16()? as usize;
            for _ in 0..n {
                e.push(r.u16()?);
            }
        }
        let _roll = r.f32()?;
        let [head, tail] = ends;
        bones.push(BoneDef { name, parent, head, tail });
    }
    let mut vw = vec![Vec::new(); nv];
    for b in 0..nb {
        let n = r.u32()? as usize;
        for _ in 0..n {
            let v = r.u16()? as usize;
            let w = r.u16()? as f32 / 65535.0;
            if v < nv && w > 0.0 {
                vw[v].push((b as u16, w));
            }
        }
    }
    let read = targets.iter().map(|_| OnceLock::new()).collect();
    Ok(Asset { pos, uv, faces, bones, vw, targets, file, read })
}

fn asset_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("FORGE_HUMAN") {
        v.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent()
    {
        v.push(d.join("human.bin"));
        v.push(d.join("assets").join("human.bin"));
    }
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("human.bin"));
    v
}

/// Length and time of the base data in use (a part of every stored person's key).
pub fn asset_stamp() -> Option<String> {
    asset_paths().iter().find_map(|p| std::fs::metadata(p).ok()).map(|m| crate::store::stamp(&m))
}

/// The base data, loaded once (`human.bin` next to the exe, `FORGE_HUMAN` overrides).
pub fn asset() -> Result<&'static Asset, String> {
    static A: OnceLock<Result<Asset, String>> = OnceLock::new();
    A.get_or_init(|| {
        for p in asset_paths() {
            if let Ok(b) = std::fs::read(&p) {
                return load(b);
            }
        }
        Err("human.bin not found next to the exe (or set FORGE_HUMAN=path)".into())
    })
    .as_ref()
    .map_err(|e| e.clone())
}

// ---------------------------------------------------------------- spec

#[derive(Clone, Debug, PartialEq)]
pub struct HumanSpec {
    pub name: String,
    pub line: usize,
    /// body height sole to crown in metres (hair and shoes come on top)
    pub height: f32,
    /// 0 = female, 1 = male
    pub male: f32,
    pub age: f32,
    pub muscle: f32,
    pub weight: f32,
    pub prop: f32,
    /// african, asian, caucasian mix (normalised)
    pub mix: [f32; 3],
    pub skin: [f32; 3],
    /// `skin=` was written: a photo then does not choose the tone
    pub skin_set: bool,
    /// one of `pose::POSES`, empty for the T-pose
    pub pose: String,
    /// one of `express::MOODS`, empty for a resting face
    pub mood: String,
    pub hair: String,
    pub hair_col: [f32; 3],
    pub top: String,
    pub top_col: [f32; 3],
    pub top_pat: String,
    pub bottom_pat: String,
    pub bottom: String,
    pub bottom_col: [f32; 3],
    pub shoes_col: [f32; 3],
    /// shoe|sneaker|dress|boot|flat
    pub shoes: String,
    /// a chain around the neck (colour, long)
    pub necklace: Option<([f32; 3], bool)>,
    /// a bow in the hair or at the neck (colour, at the neck)
    pub bow: Option<([f32; 3], bool)>,
    /// a crossbody bag
    pub bag: Option<[f32; 3]>,
    pub eyes_col: [f32; 3],
    /// none|stubble|short|full
    pub beard: String,
    pub beard_col: [f32; 3],
    /// none|beanie
    pub hat: String,
    pub hat_col: [f32; 3],
    /// none|sun|clear
    pub glasses: String,
    pub glasses_col: [f32; 3],
    /// the shirt that shows in the open front of a jacket or coat
    pub inner_col: [f32; 3],
    pub tie: Option<[f32; 3]>,
    /// a high stand collar around the neck (the top closes up to it)
    pub collar: Option<[f32; 3]>,
    /// bands at the ends of long sleeves
    pub cuffs: Option<[f32; 3]>,
    /// a band around the waist
    pub belt: Option<[f32; 3]>,
    /// arm angle below horizontal in degrees (0 = T-pose, 80 = hanging)
    pub arms: f32,
    /// leg spread in degrees per leg (0 = as modelled)
    pub legs: f32,
    pub morphs: Vec<(String, f32)>,
    pub at: V3,
    pub turn: f32,
    /// `face=photo.png@lx,ly,rx,ry,mx,my`: photo path (beside the .forge) and the eye/mouth points
    pub face: Option<(String, [f32; 6])>,
}

impl Default for HumanSpec {
    fn default() -> Self {
        HumanSpec {
            name: "person".into(),
            line: 1,
            height: 1.75,
            male: 1.0,
            age: 30.0,
            muscle: 0.5,
            weight: 0.5,
            prop: 0.5,
            mix: [1.0 / 3.0; 3],
            skin: [0.80, 0.62, 0.52],
            hair: "short".into(),
            hair_col: [0.23, 0.16, 0.11],
            top: "tshirt".into(),
            top_col: [0.23, 0.37, 0.56],
            top_pat: String::new(),
            bottom_pat: String::new(),
            bottom: "pants".into(),
            bottom_col: [0.18, 0.2, 0.25],
            shoes_col: [0.13, 0.13, 0.13],
            shoes: "shoe".into(),
            necklace: None,
            bow: None,
            bag: None,
            eyes_col: [0.35, 0.27, 0.19],
            beard: "none".into(),
            beard_col: [0.23, 0.16, 0.11],
            hat: "none".into(),
            hat_col: [0.25, 0.28, 0.22],
            glasses: "none".into(),
            glasses_col: [0.06, 0.06, 0.07],
            inner_col: [0.92, 0.92, 0.9],
            skin_set: false,
            pose: String::new(),
            mood: String::new(),
            tie: None,
            collar: None,
            cuffs: None,
            belt: None,
            arms: 0.0,
            legs: 0.0,
            morphs: Vec::new(),
            at: V3::ZERO,
            turn: 0.0,
            face: None,
        }
    }
}

pub const HAIRS: &[&str] = &["short", "long", "shoulder", "ponytail", "braid", "bun", "curly", "bald"];
pub const TOPS: &[&str] = &["tshirt", "longsleeve", "tank", "crop", "dress", "shirt", "jacket", "coat", "frock"];
pub const BOTTOMS: &[&str] = &["pants", "jeans", "skinny", "shorts", "skirt", "longskirt", "gown"];
/// fabric patterns for `top=` and `bottom=` (`top=coat:#222:pinstripe`)
pub const PATTERNS: &[&str] = &["plain", "pinstripe", "plaid", "denim", "knit", "linen", "leather"];
pub const BEARDS: &[&str] = &["none", "stubble", "short", "full"];
pub const HATS: &[&str] = &["none", "beanie"];
pub const GLASSES: &[&str] = &["none", "sun", "clear"];

/// Piecewise-linear interpolation weights of `x` over increasing `anchors` (clamped).
fn interp(x: f32, anchors: &[f32]) -> Vec<f32> {
    let n = anchors.len();
    let mut w = vec![0.0; n];
    let x = x.clamp(anchors[0], anchors[n - 1]);
    let mut i = 1;
    while i < n - 1 && x > anchors[i] {
        i += 1;
    }
    let t = (x - anchors[i - 1]) / (anchors[i] - anchors[i - 1]).max(1e-9);
    w[i - 1] = 1.0 - t;
    w[i] = t;
    w
}

/// MakeHuman age value (0..1) of an age in years: 11 y = 0.1875, 25 y = 0.5, 90 y = 1.
fn age_value(years: f32) -> f32 {
    if years <= 25.0 {
        0.1875 + (years.max(11.0) - 11.0) / 14.0 * 0.3125
    } else {
        (0.5 + (years - 25.0) / 65.0 * 0.5).min(1.0)
    }
}

/// Weight of every variation token for this spec.
fn token_weights(s: &HumanSpec) -> Vec<(&'static str, f32)> {
    let mut t = vec![("female", 1.0 - s.male.clamp(0.0, 1.0)), ("male", s.male.clamp(0.0, 1.0)), ("baby", 0.0)];
    let a = interp(age_value(s.age), &[0.1875, 0.5, 1.0]);
    t.extend([("child", a[0]), ("young", a[1]), ("old", a[2])]);
    let m = interp(s.muscle, &[0.0, 0.5, 1.0]);
    t.extend([("minmuscle", m[0]), ("averagemuscle", m[1]), ("maxmuscle", m[2])]);
    let w = interp(s.weight, &[0.0, 0.5, 1.0]);
    t.extend([("minweight", w[0]), ("averageweight", w[1]), ("maxweight", w[2])]);
    let h = interp(s.height_value(), &[0.0, 0.5, 1.0]);
    t.extend([("minheight", h[0]), ("maxheight", h[2])]);
    let p = interp(s.prop, &[0.0, 0.5, 1.0]);
    t.extend([("uncommonproportions", p[0]), ("idealproportions", p[2])]);
    let sum: f32 = s.mix.iter().map(|x| x.max(0.0)).sum();
    let mix = if sum > 1e-6 { s.mix.map(|x| x.max(0.0) / sum) } else { [1.0 / 3.0; 3] };
    t.extend([("african", mix[0]), ("asian", mix[1]), ("caucasian", mix[2])]);
    t
}

impl HumanSpec {
    /// The macro height value: tall people get the long-limbed shape, short ones the compact one.
    /// The exact size comes from scaling afterwards.
    fn height_value(&self) -> f32 {
        let avg = 1.62 + 0.14 * self.male.clamp(0.0, 1.0);
        (0.5 + (self.height - avg) / 0.5).clamp(0.0, 1.0)
    }
}

/// Weight of a macro target, None when it is a regional target.
fn macro_weight(name: &str, tw: &[(&str, f32)]) -> Option<f32> {
    let mut w = 1.0;
    for tok in name.split('-') {
        if tok == "universal" {
            continue;
        }
        w *= tw.iter().find(|(k, _)| *k == tok)?.1;
    }
    Some(w)
}

const POS_ENDS: &[&str] = &["incr", "up", "out", "forward", "convex", "uncompress", "max"];
const NEG_ENDS: &[&str] = &["decr", "down", "in", "backward", "concave", "compress", "min"];

/// Targets and weights of one `morph name value`: an exact target name takes the value as weight;
/// a name without its end (`nose-scale-vert`) picks the `-incr` side for positive values and the
/// `-decr` side for negative ones; without `l-`/`r-` both sides are set.
fn morph_targets(a: &Asset, name: &str, val: f32) -> Vec<(usize, f32)> {
    let name = name.to_ascii_lowercase();
    if let Some(i) = a.targets.iter().position(|t| t.name == name) {
        return vec![(i, val)];
    }
    let ends = if val >= 0.0 { POS_ENDS } else { NEG_ENDS };
    let mut out = Vec::new();
    for pre in [name.clone(), format!("l-{name}"), format!("r-{name}")] {
        for e in ends {
            let full = format!("{pre}-{e}");
            if let Some(i) = a.targets.iter().position(|t| t.name == full) {
                out.push((i, val.abs()));
                break;
            }
        }
    }
    out
}

/// The male base face is so smooth that it reads as a woman with short hair: a grown man gets
/// a wider jaw, a squarer head and a heavier brow, an old one a stronger chin too. A face from a
/// photo is left to the photo.
fn mannish(s: &HumanSpec) -> Vec<(&'static str, f32)> {
    let grown = s.male.clamp(0.0, 1.0) * crate::math::smoothstep(13.0, 19.0, s.age);
    if grown <= 0.0 || s.face.is_some() {
        return Vec::new();
    }
    let old = crate::math::smoothstep(50.0, 75.0, s.age);
    [
        ("chin-bones", 0.6),
        ("chin-width", 0.4),
        ("chin-height", 0.25),
        ("head-square", 0.35),
        ("eyebrows-trans", -0.45),
        ("chin-prominent", 0.3 * old),
    ]
    .map(|(n, v)| (n, v * grown))
    .to_vec()
}

/// The youngest body in the set is eleven years old, and scaled down it reads as a small grown-up:
/// a younger child gets a bigger head on narrower shoulders, a short nose, full cheeks and a
/// small chin.
fn childish(s: &HumanSpec) -> Vec<(&'static str, f32)> {
    let young = 1.0 - crate::math::smoothstep(9.0, 15.0, s.age);
    if young <= 0.0 || s.face.is_some() {
        return Vec::new();
    }
    [
        ("head-scale-vert", 0.45),
        ("head-scale-horiz", 0.4),
        ("head-scale-depth", 0.35),
        ("nose-scale-vert", -0.55),
        ("nose-scale-depth", -0.3),
        ("cheek-volume", 0.6),
        ("chin-height", -0.45),
        ("chin-width", -0.4),
        ("mouth-scale-horiz", -0.2),
        ("measure-shoulder-dist", -0.7),
    ]
    .map(|(n, v)| (n, v * young))
    .to_vec()
}

/// Names a `morph` line can use (regional targets with their end cut off).
pub fn morph_names() -> Vec<String> {
    let Ok(a) = asset() else { return Vec::new() };
    let mut v: Vec<String> = a
        .targets
        .iter()
        .filter(|t| macro_weight(&t.name, &[]).is_none())
        .map(|t| {
            let n = t.name.trim_start_matches("l-").trim_start_matches("r-");
            match n.rsplit_once('-') {
                Some((h, e)) if POS_ENDS.contains(&e) || NEG_ENDS.contains(&e) => h.to_string(),
                _ => n.to_string(),
            }
        })
        .filter(|n: &String| {
            // the age/sex/build/ethnic blend targets are set by the human options, not by `morph`
            let mac = ["african-", "asian-", "caucasian-", "female-", "male-", "universal-"];
            !mac.iter().any(|p| n.starts_with(p)) && !n.contains("muscle-") && !n.contains("weight-")
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

// ---------------------------------------------------------------- skin

/// Bones and weights of a skinned node. Weights are looked up by the nearest reference vertex,
/// so meshes that were decimated or subdivided afterwards still get the right bones.
#[derive(Clone, Debug)]
pub struct Skin {
    pub bones: Vec<SkinBone>,
    pub ref_pos: Vec<V3>,
    pub ref_w: Vec<[(u16, f32); 4]>,
    /// pose and face shapes of a person
    pub extra: SkinExtra,
}

#[derive(Clone, Debug)]
pub struct SkinBone {
    pub name: String,
    pub parent: Option<usize>,
    /// joint position in node space
    pub head: V3,
}

/// Same bones (names, parents, joint positions): LOD meshes of one person share a skeleton.
pub fn same_rig(a: &Skin, b: &Skin) -> bool {
    a.bones.len() == b.bones.len()
        && a.bones
            .iter()
            .zip(&b.bones)
            .all(|(x, y)| x.name == y.name && x.parent == y.parent && (x.head - y.head).len() < 1e-4)
}

impl Skin {
    /// Up to 4 normalised bone weights for each point (node space), by the nearest reference vertex.
    pub fn weights_for(&self, pts: &[V3]) -> Vec<[(u16, f32); 4]> {
        let cell = 0.03f32;
        let key = |p: V3| ((p.x / cell).floor() as i32, (p.y / cell).floor() as i32, (p.z / cell).floor() as i32);
        let mut grid: crate::math::FastMap<(i32, i32, i32), Vec<u32>> = Default::default();
        for (i, p) in self.ref_pos.iter().enumerate() {
            grid.entry(key(*p)).or_default().push(i as u32);
        }
        pts.iter()
            .map(|&p| {
                let (cx, cy, cz) = key(p);
                // nearest first; of equally near ones the first in the order of ring, cell and index
                let mut best = (f32::MAX, 0usize, (0i32, 0, 0, 0));
                for r in 1..8i32 {
                    let mut look = |dx: i32, dy: i32, dz: i32| {
                        // no point of a cell is nearer than its box
                        let gap = |x: f32, c: i32| (c as f32 * cell - x).max(x - (c + 1) as f32 * cell).max(0.0);
                        let off = v3(gap(p.x, cx + dx), gap(p.y, cy + dy), gap(p.z, cz + dz));
                        if off.len() > best.0 + 1e-4 {
                            return;
                        }
                        for &i in grid.get(&(cx + dx, cy + dy, cz + dz)).into_iter().flatten() {
                            let d = (self.ref_pos[i as usize] - p).len();
                            if d < best.0 || d == best.0 && (r, dx, dy, dz) < best.2 {
                                best = (d, i as usize, (r, dx, dy, dz));
                            }
                        }
                    };
                    if r == 1 {
                        // the own cell first: it soon leaves most of the others out
                        look(0, 0, 0);
                    }
                    for (dx, dy) in (-r..=r).flat_map(|x| (-r..=r).map(move |y| (x, y))) {
                        // the cells further in were looked at in the round before
                        let rim = r == 1 || dx.abs() == r || dy.abs() == r;
                        for dz in (-r..=r).step_by(if rim { 1 } else { 2 * r as usize }) {
                            if (dx, dy, dz) != (0, 0, 0) {
                                look(dx, dy, dz);
                            }
                        }
                    }
                    // everything nearer than this lies in the cells seen so far
                    if best.0 < r as f32 * cell * 0.999 {
                        break;
                    }
                }
                self.ref_w.get(best.1).copied().unwrap_or([(0, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)])
            })
            .collect()
    }
}

/// Unity-Humanoid (Mixamo style) name of a MakeHuman game-rig bone.
fn unity_name(n: &str) -> String {
    let (base, side) = match n.strip_suffix("_l") {
        Some(b) => (b, "Left"),
        None => match n.strip_suffix("_r") {
            Some(b) => (b, "Right"),
            None => (n, ""),
        },
    };
    let fixed = match base {
        "Root" => "Root",
        "pelvis" => "Hips",
        "spine_01" => "Spine",
        "spine_02" => "Spine1",
        "spine_03" => "Spine2",
        "neck_01" => "Neck",
        "head" => "Head",
        "clavicle" => "Shoulder",
        "upperarm" => "Arm",
        "lowerarm" => "ForeArm",
        "hand" => "Hand",
        "thigh" => "UpLeg",
        "calf" => "Leg",
        "foot" => "Foot",
        "ball" => "ToeBase",
        _ => "",
    };
    if !fixed.is_empty() {
        return format!("{side}{fixed}");
    }
    // fingers: index_01 -> LeftHandIndex1
    if let Some((f, k)) = base.split_once('_') {
        let mut c = f.chars();
        let cap: String = c.next().map(|x| x.to_ascii_uppercase()).into_iter().chain(c).collect();
        return format!("{side}Hand{cap}{}", k.trim_start_matches('0'));
    }
    format!("{side}{base}")
}

// ---------------------------------------------------------------- build

/// One output surface of a person.
pub struct Piece {
    pub what: &'static str,
    /// texture preset of a patterned fabric; the mesh then has UVs in metres
    pub pattern: Option<&'static str>,
    pub color: [f32; 3],
    pub rough: f32,
    pub double_sided: bool,
    pub mesh: Mesh,
}

pub struct Person {
    pub pieces: Vec<Piece>,
    /// the texture of the `face` piece (size, RGBA8 sRGB)
    pub face_tex: Option<(usize, Vec<u8>)>,
    /// baked textures, by the `what` of the piece that wears them
    pub texs: Vec<(&'static str, crate::tex::Tex)>,
    pub skin: Skin,
    /// body height sole to crown after scaling (metres)
    pub height: f32,
}

type M3 = [[f32; 3]; 3];

fn mat_apply(m: &M3, p: V3) -> V3 {
    v3(
        m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z,
        m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z,
        m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z,
    )
}

/// Rotation taking unit vector a onto unit vector b (Rodrigues).
fn arc(a: V3, b: V3) -> M3 {
    let v = a.cross(b);
    let c = a.dot(b);
    if c > 0.99999 {
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    }
    let k = 1.0 / (1.0 + c).max(1e-6);
    [
        [1.0 - k * (v.y * v.y + v.z * v.z), k * v.x * v.y - v.z, k * v.x * v.z + v.y],
        [k * v.x * v.y + v.z, 1.0 - k * (v.x * v.x + v.z * v.z), k * v.y * v.z - v.x],
        [k * v.x * v.z - v.y, k * v.y * v.z + v.x, 1.0 - k * (v.x * v.x + v.y * v.y)],
    ]
}

fn mean(pos: &[V3], idx: &[u16]) -> V3 {
    let mut s = V3::ZERO;
    for &i in idx {
        s += pos[i as usize];
    }
    s / idx.len().max(1) as f32
}

/// Build one person. `budget` = max triangles (None = full detail).
pub fn build(spec: &HumanSpec, budget: Option<usize>, warns: &mut Vec<String>) -> Result<Person, String> {
    build_at(spec, std::path::Path::new("."), budget, warns)
}

/// `build` with the folder that relative photo paths start from.
pub fn build_at(
    spec: &HumanSpec,
    dir: &std::path::Path,
    budget: Option<usize>,
    warns: &mut Vec<String>,
) -> Result<Person, String> {
    let mut clock = crate::math::Clock::new(&spec.name);
    let a = asset()?;
    clock.mark("asset");
    let nv = a.pos.len();
    // 1. shape: macro targets, then morphs
    let tw = token_weights(spec);
    let mut acc = vec![[0f32; 3]; nv];
    let mut add = |target: usize, w: f32| {
        if w.abs() < 1e-4 {
            return;
        }
        let s = w * TARGET_SCALE;
        let m = a.moves(target);
        for (&v, d) in m.idx.iter().zip(&m.d) {
            let x = &mut acc[v as usize];
            x[0] += d[0] as f32 * s;
            x[1] += d[1] as f32 * s;
            x[2] += d[2] as f32 * s;
        }
    };
    for (i, t) in a.targets.iter().enumerate() {
        if let Some(w) = macro_weight(&t.name, &tw) {
            add(i, w);
        }
    }
    for (name, val) in mannish(spec).into_iter().chain(childish(spec)) {
        for (i, w) in morph_targets(a, name, val) {
            add(i, w);
        }
    }
    for (name, val) in &spec.morphs {
        let ts = morph_targets(a, name, *val);
        if ts.is_empty() {
            let names = morph_names();
            let near = crate::diag::nearest(name, names.iter().map(|s| s.as_str())).unwrap_or("nose-scale-vert");
            warns.push(format!("morph '{name}' unknown, ignored (did you mean '{near}'?)"));
        }
        for (i, w) in ts {
            add(i, w.clamp(-1.5, 1.5));
        }
    }
    let mut pos: Vec<V3> = a.pos.iter().zip(&acc).map(|(p, d)| *p + v3(d[0], d[1], d[2])).collect();
    clock.mark("shape");
    // 2. weights per vertex (helpers without weights take the nearest weighted vertex)
    let mut vw: Vec<Vec<(u16, f32)>> = a.vw.clone();
    {
        let weighted: Vec<usize> = (0..nv).filter(|&v| !vw[v].is_empty()).collect();
        let r = Skin {
            bones: Vec::new(),
            ref_pos: weighted.iter().map(|&v| pos[v]).collect(),
            ref_w: Vec::new(),
            extra: Default::default(),
        };
        let missing: Vec<usize> = (0..nv).filter(|&v| vw[v].is_empty()).collect();
        if !missing.is_empty() && !weighted.is_empty() {
            let near = nearest_index(&r.ref_pos, &missing.iter().map(|&v| pos[v]).collect::<Vec<_>>());
            for (k, &v) in missing.iter().enumerate() {
                vw[v] = vw[weighted[near[k]]].clone();
            }
        }
    }
    // 3. joints
    let nb = a.bones.len();
    let mut head: Vec<V3> = a.bones.iter().map(|b| mean(&pos, &b.head)).collect();
    let mut tail: Vec<V3> = a.bones.iter().map(|b| mean(&pos, &b.tail)).collect();
    let bi = |n: &str| a.bones.iter().position(|b| b.name == n);
    let chains: Vec<([V3; 3], Vec<f32>, Vec<bool>)> = ["l", "r"]
        .iter()
        .filter_map(|sd| {
            let [thigh, calf, foot, ball] = ["thigh", "calf", "foot", "ball"].map(|n| bi(&format!("{n}_{sd}")));
            let chain = [thigh, calf, foot, ball];
            let share: Vec<f32> = vw
                .iter()
                .map(|w| w.iter().filter(|x| chain.contains(&Some(x.0 as usize))).map(|x| x.1).sum::<f32>())
                .collect();
            // the clothes helpers stand off the leg and would falsify its middle
            let mut body = vec![false; nv];
            for (_, c) in a.faces.iter().filter(|f| f.0 == G_BODY) {
                for x in c.iter().filter(|x| x.0 != 0xFFFF) {
                    body[x.0 as usize] = true;
                }
            }
            Some(([head[thigh?], head[calf?], tail[calf?]], share, body))
        })
        .collect();
    let joints = knees::straighten(&mut pos, &chains);
    head = a.bones.iter().map(|b| mean(&pos, &b.head)).collect();
    tail = a.bones.iter().map(|b| mean(&pos, &b.tail)).collect();
    for (sd, at) in ["l", "r"].iter().zip(joints) {
        if let (Some((x, z)), Some(thigh), Some(calf)) = (at, bi(&format!("thigh_{sd}")), bi(&format!("calf_{sd}"))) {
            (tail[thigh].x, head[calf].x) = (x, x);
            (tail[thigh].z, head[calf].z) = (z, z);
        }
    }
    // 4. pose: rotate each arm (and optionally leg) chain rigidly about its root joint
    let mut chain_rot: Vec<Option<(M3, V3)>> = vec![None; nb];
    let descendants = |root: usize| -> Vec<usize> {
        let mut out = vec![root];
        let mut k = 0;
        while k < out.len() {
            let p = out[k];
            for (c, b) in a.bones.iter().enumerate() {
                if b.parent == p as i16 {
                    out.push(c);
                }
            }
            k += 1;
        }
        out
    };
    for (side, sx) in [("l", 1.0f32), ("r", -1.0f32)] {
        if let Some(u) = bi(&format!("upperarm_{side}")) {
            let d = (tail[u] - head[u]).norm();
            let ang = spec.arms.clamp(-30.0, 89.0).to_radians();
            let t = v3(sx * ang.cos(), -ang.sin(), d.z * 0.3).norm();
            let m = arc(d, t);
            for b in descendants(u) {
                chain_rot[b] = Some((m, head[u]));
            }
        }
        if spec.legs.abs() > 0.01
            && let Some(u) = bi(&format!("thigh_{side}"))
        {
            let d = (tail[u] - head[u]).norm();
            let r = (sx * spec.legs.clamp(-20.0, 45.0)).to_radians();
            let t = v3(d.x * r.cos() - d.y * r.sin(), d.x * r.sin() + d.y * r.cos(), d.z).norm();
            let m = arc(d, t);
            for b in descendants(u) {
                chain_rot[b] = Some((m, head[u]));
            }
        }
    }
    let pose = |p: V3, w: &[(u16, f32)]| -> V3 {
        let mut s = V3::ZERO;
        let mut tot = 0.0;
        for &(b, x) in w {
            let q = match &chain_rot[b as usize] {
                Some((m, c)) => mat_apply(m, p - *c) + *c,
                None => p,
            };
            s += q * x;
            tot += x;
        }
        if tot > 1e-6 { s / tot } else { p }
    };
    for v in 0..nv {
        pos[v] = pose(pos[v], &vw[v]);
    }
    for b in 0..nb {
        if let Some((m, c)) = chain_rot[b] {
            head[b] = mat_apply(&m, head[b] - c) + c;
            tail[b] = mat_apply(&m, tail[b] - c) + c;
        }
    }
    clock.mark("pose");
    // 5. scale to the body height, feet on y = 0, centred on the pelvis
    let body_verts: Vec<usize> = {
        let mut used = vec![false; nv];
        for (g, c) in &a.faces {
            if *g == G_BODY {
                for &(v, _) in c {
                    if v != 0xFFFF {
                        used[v as usize] = true;
                    }
                }
            }
        }
        (0..nv).filter(|&v| used[v]).collect()
    };
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for &v in &body_verts {
        lo = lo.min(pos[v].y);
        hi = hi.max(pos[v].y);
    }
    let s = spec.height.clamp(0.5, 2.6) / (hi - lo).max(0.1);
    let pelvis = bi("pelvis").map(|p| head[p]).unwrap_or(V3::ZERO);
    let o = v3(pelvis.x, lo, pelvis.z);
    let rot = spec.turn.to_radians();
    let (sn, cs) = (rot.sin(), rot.cos());
    let place = |p: V3| -> V3 {
        let q = (p - o) * s;
        v3(q.x * cs + q.z * sn, q.y, -q.x * sn + q.z * cs)
    };
    for p in pos.iter_mut() {
        *p = place(*p);
    }
    for b in 0..nb {
        head[b] = place(head[b]);
        tail[b] = place(tail[b]);
    }
    let fwd = v3(sn, 0.0, cs);
    // 6. vertex normals over the body
    let nrm = vertex_normals(&pos, a.faces.iter().filter(|(g, _)| *g == G_BODY).map(|(_, c)| c));
    // 7. regions: dominant bone and the position along it
    let class: Vec<(String, f32)> = (0..nv)
        .map(|v| {
            let Some(&(b, _)) = vw[v].iter().max_by(|x, y| x.1.total_cmp(&y.1)) else {
                return (String::new(), 0.0);
            };
            let b = b as usize;
            let d = tail[b] - head[b];
            let t = ((pos[v] - head[b]).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0);
            let n = a.bones[b].name.trim_end_matches("_l").trim_end_matches("_r");
            (n.to_string(), t)
        })
        .collect();
    // the waist line; top and bottom overlap around it so no skin shows between them
    let waist = match bi("spine_01") {
        Some(q) => head[q].y,
        None => 0.58 * spec.height,
    };
    let knee = bi("calf_l").map(|c| head[c].y).unwrap_or(0.28 * spec.height);
    let eye_c = {
        let vs: Vec<u16> = a
            .faces
            .iter()
            .filter(|(g, _)| *g == G_EYE_L || *g == G_EYE_R)
            .flat_map(|(_, c)| c.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0))
            .collect();
        mean(&pos, &vs)
    };
    let side = v3(cs, 0.0, -sn);
    let is = |v: usize, names: &[&str]| names.contains(&class[v].0.as_str());
    // a clean round neckline, lower at the front
    let neck = bi("neck_01").map(|n| head[n]).unwrap_or(v3(0.0, 0.82 * spec.height, 0.0));
    // a frock coat is a coat whose tails end at mid-thigh
    let frock = spec.top == "frock";
    let top = if frock { "coat" } else { spec.top.as_str() };
    // a tank has a wide neckline and shoulder straps; sleeved tops a closer one
    let neck_r = if matches!(top, "tank" | "crop" | "dress") { 0.11 } else { 0.085 };
    let collar = |v: usize| {
        let d = pos[v] - neck;
        let zf = (d.dot(fwd) / 0.08).clamp(0.0, 1.0);
        d.y > -0.015 - 0.045 * zf && v3(d.x, 0.0, d.z).len() < neck_r
    };
    let strap = |v: usize| {
        let d = pos[v] - neck;
        collar(v) && (d.dot(side).abs() - 0.07).abs() < 0.018 && d.y < 0.06
    };
    let bottom = spec.bottom.as_str();
    let in_top = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        let limb = c.contains("arm")
            || c == "hand"
            || c.contains("thumb")
            || c.contains("index")
            || c.contains("middle")
            || c.contains("ring")
            || c.contains("pinky")
            || c == "head"
            || c.contains("eye")
            || c.contains("jaw");
        // a jacket or coat reaches over the hips
        let hem = if top == "jacket" || top == "coat" { waist - 0.11 } else { waist - 0.05 };
        // a ring of faces beyond each edge: `edges` cuts the garment back to a clean line
        let hem = hem - 0.04;
        // an open jacket or coat shows a shirt up to a collar around the neck
        let open_neck = (top == "jacket" || top == "coat") && pos[v].y - neck.y < 0.03;
        // a high collar closes the neckline
        let high = spec.collar.is_some() && pos[v].y - neck.y < 0.03;
        let round = !matches!(top, "tank" | "crop" | "dress");
        let torso = !limb && pos[v].y > hem && (!collar(v) || open_neck || high || (round && pos[v].y - neck.y < 0.03));
        let torso = torso && !(c == "thigh" && t > 0.4);
        match top {
            "tank" => torso || (!limb && pos[v].y > waist && strap(v)),
            // a crop top ends under the ribs and leaves the midriff bare
            "crop" => (torso && pos[v].y > waist + 0.09) || (!limb && pos[v].y > waist && strap(v)),
            "longsleeve" | "shirt" | "jacket" | "coat" => torso || c == "upperarm" || c == "lowerarm",
            _ => torso || (c == "upperarm" && t < 0.65),
        }
    };
    // a boot shaft reaches half up the calf (trousers are tucked in), a shoe covers the ankle
    let skirted = matches!(bottom, "skirt" | "longskirt" | "gown" | "shorts");
    let shaft = if spec.shoes == "boot" { 0.5 } else { 0.9 };
    let in_bottom = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        let hips = is(v, &["pelvis", "spine_01", "spine_02"]) && pos[v].y < waist + 0.06;
        match bottom {
            "shorts" => hips || (c == "thigh" && t < 0.7),
            "skirt" | "longskirt" | "gown" => hips || (c == "thigh" && t < 0.25),
            // long trousers reach over the shoe: ending higher leaves a ring of bare ankle
            _ => hips || c == "thigh" || (c == "calf" && t < 1.1),
        }
    };
    let in_shoe = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        c == "foot" || c == "ball" || (c == "calf" && t >= shaft)
    };
    // landmarks of the face and hands, for textures, hair, teeth and face shapes
    let joint0 = |n: &str| bi(n).map_or(V3::ZERO, |b| head[b]);
    let built = marks::Built { a, pos: &pos, head: &head, tail: &tail, fwd, side, dorsal: head::dorsal(&joint0) };
    let mut marks = built.marks();
    clock.mark("regions");
    // 8. pieces
    let mut pieces: Vec<Piece> = Vec::new();
    let face_list = |g: u8| a.faces.iter().filter(move |(fg, _)| *fg == g).map(|(_, c)| c);
    let corners = |c: &[(u16, u16); 4]| -> Vec<(u16, u16)> { c.iter().copied().filter(|x| x.0 != 0xFFFF).collect() };
    let all = |c: &[(u16, u16); 4], f: &dyn Fn(usize) -> bool| corners(c).iter().all(|x| f(x.0 as usize));
    let in_top_d = |v: usize| in_top(v);
    let in_bottom_d = |v: usize| in_bottom(v);
    let in_shoe_d = |v: usize| in_shoe(v);
    // garments as clean face sets: small islands at the borders go back to the skin
    let bodyf: Vec<&[(u16, u16); 4]> = face_list(G_BODY).collect();
    let garment = |f: &dyn Fn(usize) -> bool| -> Vec<usize> {
        let sel: Vec<usize> = (0..bodyf.len()).filter(|&i| all(bodyf[i], f)).collect();
        drop_islands(&sel, &bodyf, nv, 0.04)
    };
    let (ti, bi_, si) = (garment(&in_top_d), garment(&in_bottom_d), garment(&in_shoe_d));
    let mut used = vec![false; bodyf.len()];
    for &i in ti.iter().chain(&bi_).chain(&si) {
        used[i] = true;
    }
    let mut body: Vec<&[(u16, u16); 4]> = (0..bodyf.len()).filter(|&i| !used[i]).map(|i| bodyf[i]).collect();
    // skin goes on under the edges that get cut back, so no gap opens there
    let short_sleeves = !matches!(top, "longsleeve" | "shirt" | "jacket" | "coat");
    let under_edge = |v: usize| {
        let (c, t) = (class[v].0.as_str(), class[v].1);
        let d = pos[v] - neck;
        // no further out: skin on the shoulder swings through the cloth when the arm comes down
        (d.y > -0.09 && v3(d.x, 0.0, d.z).len() < neck_r + 0.008)
            || (c == "lowerarm" && t > 0.85)
            || (short_sleeves && c == "upperarm" && t > 0.35)
            || (bottom == "shorts" && c == "thigh" && t > 0.5)
            // boots under long trousers need none: the cloth covers the whole leg
            || (c == "calf" && t > shaft - 0.06 && (skirted || shaft > 0.6))
            || (top == "crop" && pos[v].y > waist && pos[v].y < waist + 0.14 && c.starts_with("spine"))
    };
    body.extend(
        (0..bodyf.len())
            .filter(|&i| used[i] && !si.contains(&i) && corners(bodyf[i]).iter().any(|x| under_edge(x.0 as usize)))
            .map(|i| bodyf[i]),
    );
    // the head is its own piece (its own, sharper texture); a photo covers the face part of it
    // the neck is painted with the head: one tone, one texture, no seam under the chin
    let headish =
        |v: usize| class[v].0 == "head" || class[v].0.contains("jaw") || (class[v].0 == "neck_01" && pos[v].y > neck.y);
    type Faces<'a> = Vec<&'a [(u16, u16); 4]>;
    let (mut head_f, body): (Faces, Faces) = std::mem::take(&mut body).into_iter().partition(|c| all(c, &headish));
    let mut face_tex = None;
    let mut face_f: Faces = Vec::new();
    let mut shot = None;
    let mut skin_col = spec.skin;
    if let Some((path, pts)) = &spec.face {
        match face::FacePhoto::load(&dir.join(path), *pts) {
            Ok(ph) => {
                if !spec.skin_set {
                    // the photo chooses the tone of the whole body, within what skin can be
                    let c = skinpaint::photo_tone(&ph);
                    let l = (0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]).max(0.02);
                    skin_col = c.map(|x| (x * l.clamp(0.22, 0.85) / l).min(1.0));
                }
                let on_face = |v: usize| {
                    let (x, y, z) = marks.plane(pos[v]);
                    face::ell(x, y) < 1.0 && z > -0.03
                };
                (face_f, head_f) = head_f.into_iter().partition(|c| all(c, &on_face));
                let tex = face::texture(&ph, skin_col, 256);
                shot = Some(skinpaint::Shot { size: 256, px: tex.clone() });
                face_tex = Some((256, tex));
            }
            Err(e) => warns.push(format!("face photo \"{path}\": {e} - face ignored")),
        }
    }
    for (what, f) in [("skin", &body), ("head", &head_f), ("face", &face_f)] {
        let mesh = make_mesh(a, &pos, &nrm, f, 0.0);
        pieces.push(Piece { pattern: None, what, color: skin_col, rough: 0.55, double_sided: false, mesh });
    }
    let pick = |ix: &[usize]| -> Vec<&[(u16, u16); 4]> { ix.iter().map(|&i| bodyf[i]).collect() };
    let top_col = spec.top_col;
    let tf = pick(&ti);
    // tailored cloth stands off the body; a coat is heavier still
    let off_top = match top {
        "jacket" => 0.018,
        "coat" => 0.022,
        _ => 0.007,
    };
    let (mut cp, _) = cloth(&pos, &tf, 12);
    let chest = bi("spine_03").map(|b| head[b]).unwrap_or(v3(0.0, 0.72 * spec.height, 0.0));
    let reach = bi("upperarm_l").map(|b| (head[b] - chest).dot(side).abs()).unwrap_or(0.1 * spec.height);
    drape(&mut cp, &tf, chest, fwd, side, reach);
    let cn = vertex_normals(&cp, tf.iter().copied());
    // a jacket or coat is open in a V down the chest: the shirt (and a tie) show there
    if top == "jacket" || top == "coat" {
        // a suit jacket (with a tie) is open in a V down the chest, a casual one stays open to the
        // hem; the shirt shows there, cut along clean lines
        let suit = spec.tie.is_some();
        let vline = |q: V3| {
            let d = q - neck;
            if d.dot(fwd) <= 0.0 {
                return 1.0;
            }
            if suit {
                if d.y > -0.28 { d.dot(side).abs() - neckwear::suit_opening(d.y) } else { 1.0 }
            } else {
                // zipped up from the hem, open at the collar
                d.dot(side).abs() - (0.012 + 0.07 * ((d.y + 0.16) / 0.16).clamp(0.0, 1.0))
            }
        };
        let (jacket, _) = clip_mesh(&make_mesh(a, &cp, &cn, &tf, off_top), &vline);
        pieces.push(Piece {
            pattern: None,
            what: "top",
            color: top_col,
            rough: 0.85,
            double_sided: true,
            mesh: jacket,
        });
        // the shirt goes on under the edge of the jacket, or skin shows between the two
        let (_, shirt) = clip_mesh(&make_mesh(a, &cp, &cn, &tf, 0.006), &|q| vline(q) - 0.022);
        pieces.push(Piece {
            pattern: None,
            what: "inner",
            color: spec.inner_col,
            rough: 0.8,
            double_sided: true,
            mesh: shirt,
        });
    } else {
        pieces.push(Piece {
            pattern: None,
            what: "top",
            color: top_col,
            rough: 0.85,
            double_sided: true,
            mesh: make_mesh(a, &cp, &cn, &tf, off_top),
        });
    }
    clock.mark("p-top");
    let bf = pick(&bi_);
    let bottom_col = spec.bottom_col;
    let (mut cp, _) = cloth(&pos, &bf, 16);
    // trousers hang straight from the hips instead of hugging the legs
    let legs: Vec<(V3, V3)> = ["l", "r"]
        .iter()
        .filter_map(|sd| Some((head[bi(&format!("thigh_{sd}"))?], tail[bi(&format!("calf_{sd}"))?])))
        .collect();
    let (k0, k1) = match bottom {
        "jeans" => (0.95, 0.35),
        "shorts" => (1.05, 0.3),
        // tailored suit trousers fall straighter and narrower
        _ if spec.tie.is_some() => (0.95, 0.42),
        _ => (1.0, 0.3),
    };
    if legs.len() == 2 && bottom != "skinny" {
        let mut bv: Vec<usize> = bf.iter().flat_map(|c| corners(c)).map(|x| x.0 as usize).collect();
        bv.sort_unstable();
        bv.dedup();
        let mid = (legs[0].0 + legs[1].0) * 0.5;
        loosen(&mut cp, &bf, &bv, &legs, mid, side, k0, k1);
    }
    let (cp, cn) = cloth(&cp, &bf, 3);
    pieces.push(Piece {
        pattern: None,
        what: "bottom",
        color: bottom_col,
        rough: 0.85,
        double_sided: true,
        mesh: make_mesh(a, &cp, &cn, &bf, 0.005),
    });
    clock.mark("p-bottom");
    // long skirts and coat tails: surfaces of revolution around the trunk and legs
    let armish = |v: usize| {
        let c = &class[v].0;
        c.contains("arm")
            || c == "hand"
            || c.contains("thumb")
            || c.contains("index")
            || c.contains("middle")
            || c.contains("ring")
            || c.contains("pinky")
            || c == "head"
            || c.contains("eye")
            || c.contains("jaw")
    };
    let trunk: Vec<usize> = body_verts.iter().copied().filter(|&v| !armish(v)).collect();
    let long = match bottom {
        "gown" => Some(("gown", bottom_col, waist - 0.02, 0.015, 0.30, 2.2)),
        "longskirt" => Some(("skirt", bottom_col, waist - 0.02, 0.09, 0.11, 1.2)),
        _ => None,
    };
    for (what, col, y0, y1, flare, pw) in long.into_iter().chain((top == "coat").then_some((
        "coat",
        top_col,
        waist + 0.03,
        if frock { knee + 0.16 } else { knee - 0.04 },
        0.03,
        1.0,
    ))) {
        let shape = if what == "coat" { lathe } else { hang::skirt };
        let mut m = shape(&pos, &trunk, y0, y1, flare, pw, fwd, side);
        // a little more room, or hips and the shirt tucked under it poke through
        for i in 0..m.pos.len() {
            let out = v3(m.nrm[i].x, 0.0, m.nrm[i].z).norm();
            m.pos[i] += out * 0.005;
        }
        if what == "coat" {
            // buttoned over the hips, the tails part below in a widening gap
            let y_open = waist - 0.2;
            m = clip_mesh(&m, &|q: V3| {
                let d = v3(q.x, 0.0, q.z);
                let ang = d.dot(fwd).atan2(d.dot(side).abs());
                let thr = 1.62 - 0.4 * ((y_open - q.y) / 0.3).clamp(0.0, 1.0);
                (thr - ang) * 0.1
            })
            .0;
        }
        if what != "coat" {
            // tucked in: under the closed waist the shirt is unseen and would only break through
            for p in pieces.iter_mut().filter(|p| p.what == "top") {
                p.mesh = clip_mesh(&p.mesh, &|q: V3| q.y - (y0 - 0.004)).0;
            }
        }
        pieces.push(Piece { pattern: None, what, color: col, rough: 0.85, double_sided: true, mesh: m });
    }
    let bones = |names: [&str; 2]| -> Vec<(V3, V3)> {
        names.iter().filter_map(|n| bi(n)).map(|b| (head[b], tail[b])).collect()
    };
    let lines = edges::Lines {
        neck,
        fwd,
        neck_r,
        round_neck: !matches!(top, "tank" | "crop" | "dress"),
        closed: !matches!(top, "tank" | "crop" | "dress" | "jacket" | "coat"),
        hem: match top {
            "jacket" | "coat" => waist - 0.11,
            "crop" => waist + 0.09,
            "tank" => waist - 0.05,
            "dress" => -1.0,
            _ => waist - 0.05,
        },
        waist: waist + 0.025,
        sleeve: match short_sleeves {
            true => (bones(["upperarm_l", "upperarm_r"]), 0.5),
            false => (bones(["lowerarm_l", "lowerarm_r"]), 0.93),
        },
        leg: match bottom {
            "shorts" => (bones(["thigh_l", "thigh_r"]), 0.6),
            "skirt" | "longskirt" | "gown" => (Vec::new(), 1.0),
            _ => (bones(["calf_l", "calf_r"]), 0.99),
        },
    };
    clock.mark("p-long");
    // a casual jacket or coat closes up into a low collar, open in front
    let rise = match top {
        _ if spec.collar.is_some() => 0.03,
        "jacket" | "coat" => 0.02,
        _ => -0.012,
    };
    lines.cut(&mut pieces, rise);
    // cloth is smoothed flat over the chest: the skin under it moves in so it cannot show through
    for p in pieces.iter_mut().filter(|p| matches!(p.what, "skin" | "head")) {
        lines.tuck(&mut p.mesh, rise);
    }
    // trims: sleeve cuffs, a belt
    let widen = |mut m: Mesh, by: f32| {
        let c = m.pos.iter().fold(V3::ZERO, |s, q| s + *q) / m.pos.len().max(1) as f32;
        for q in m.pos.iter_mut() {
            let d = v3(q.x - c.x, 0.0, q.z - c.z);
            *q += d.norm() * by;
        }
        m
    };
    // under a suit jacket the belt stands out through the cloth as two slabs
    if let Some(bc) = spec.belt.filter(|_| spec.tie.is_none() || !matches!(top, "jacket" | "coat")) {
        let m = lathe(&pos, &trunk, waist + 0.025, waist - 0.015, 0.0, 1.0, fwd, side);
        pieces.push(Piece {
            pattern: None,
            what: "belt",
            color: bc,
            rough: 0.6,
            double_sided: true,
            mesh: widen(m, 0.007),
        });
    }
    if let Some(kc) = spec.cuffs.filter(|_| matches!(top, "longsleeve" | "shirt" | "jacket" | "coat")) {
        let arms: Vec<(V3, V3)> =
            ["lowerarm_l", "lowerarm_r"].iter().filter_map(|n| bi(n)).map(|b| (head[b], tail[b])).collect();
        // the last part of each forearm sleeve
        // under a suit only a finger's breadth of the shirt looks out
        let from = if spec.tie.is_some() && top == "jacket" { 0.93 } else { 0.8 };
        let zone = |q: V3| {
            arms.iter()
                .map(|&(h, t)| {
                    let d = t - h;
                    let u = ((q - h).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0);
                    if (q - (h + d * u)).len() < 0.09 { u - from } else { -1.0 }
                })
                .fold(-1.0f32, f32::max)
        };
        let mut cuffs = Mesh::default();
        for p in pieces.iter_mut().filter(|p| p.what == "top") {
            let (k, rest) = clip_mesh(&p.mesh, &zone);
            p.mesh = rest;
            cuffs.append(&k);
        }
        pieces.push(Piece { pattern: None, what: "cuff", color: kc, rough: 0.7, double_sided: true, mesh: cuffs });
    }
    if (bottom == "skirt" || top == "dress") && long.is_none() {
        let sk: Vec<&[(u16, u16); 4]> =
            face_list(G_SKIRT).filter(|c| corners(c).iter().all(|x| pos[x.0 as usize].y > knee + 0.03)).collect();
        let sn = vertex_normals(&pos, sk.iter().copied());
        pieces.push(Piece {
            pattern: None,
            what: "skirt",
            color: if top == "dress" { top_col } else { bottom_col },
            rough: 0.85,
            double_sided: true,
            mesh: make_mesh(a, &pos, &sn, &sk, 0.006),
        });
    }
    clock.mark("p-trims");
    // shoes: one lofted shoe per foot over the points the shoe faces cover
    {
        let mut on = vec![false; nv];
        for &i in &si {
            for x in corners(bodyf[i]) {
                on[x.0 as usize] = true;
            }
        }
        let kind = spec.shoes.as_str();
        let sc = spec.shoes_col;
        let lum = 0.3 * sc[0] + 0.59 * sc[1] + 0.11 * sc[2];
        let sole_col = match kind {
            "sneaker" if lum > 0.8 => [0.82, 0.82, 0.8],
            "sneaker" => [0.93, 0.93, 0.91],
            "dress" | "flat" => sc.map(|x| x * 0.55),
            _ => [0.09, 0.08, 0.075],
        };
        let lace_col =
            if kind == "sneaker" { if lum > 0.8 { [0.95; 3] } else { [0.92, 0.92, 0.9] } } else { sc.map(|x| x * 0.6) };
        let (mut up, mut so, mut la) = (Mesh::default(), Mesh::default(), Mesh::default());
        for sd in ["_l", "_r"] {
            let (Some(fb), Some(bb)) = (bi(&format!("foot{sd}")), bi(&format!("ball{sd}"))) else { continue };
            let other =
                bi(&format!("foot{}", if sd == "_l" { "_r" } else { "_l" })).map(|o| head[o]).unwrap_or(head[fb]);
            let mine = |v: usize| on[v] && (pos[v] - head[fb]).len() <= (pos[v] - other).len();
            // a boot shaft is a tube of its own around the calf, the shoe is lofted over the foot
            let leg = |v: usize| class[v].0 == "calf" && class[v].1 < 0.9;
            let pts: Vec<V3> = (0..nv).filter(|&v| mine(v) && !leg(v)).map(|v| pos[v]).collect();
            if pts.len() < 8 {
                continue;
            }
            let mut calf: Vec<V3> = (0..nv).filter(|&v| mine(v) && leg(v)).map(|v| pos[v]).collect();
            if calf.len() > 8 {
                // under long trousers the shaft lies closer, so it cannot come through the cloth
                if !skirted {
                    let mid = calf.iter().fold(V3::ZERO, |m, p| m + *p) / calf.len() as f32;
                    for p in &mut calf {
                        let out = v3(p.x - mid.x, 0.0, p.z - mid.z);
                        *p = *p - out.norm() * out.len().min(0.008);
                    }
                }
                up.append(&wear::shaft(&calf));
            }
            let shoe = wear::shoe(&pts, head[bb] - head[fb], kind);
            up.append(&shoe.upper);
            so.append(&shoe.sole);
            la.append(&shoe.laces);
        }
        let rough = if kind == "dress" { 0.32 } else { 0.62 };
        pieces.push(Piece { pattern: None, what: "shoes", color: sc, rough, double_sided: false, mesh: up });
        pieces.push(Piece { pattern: None, what: "sole", color: sole_col, rough: 0.8, double_sided: false, mesh: so });
        if !la.pos.is_empty() {
            pieces.push(Piece {
                pattern: None,
                what: "laces",
                color: lace_col,
                rough: 0.85,
                double_sided: false,
                mesh: la,
            });
        }
    }
    clock.mark("p-shoes");
    // hair: a cap with a natural hairline and clumps over it
    let rel = |v: usize| {
        let d = pos[v] - eye_c;
        (d.y, d.dot(fwd), d.dot(side))
    };
    let headish = |v: usize| class[v].0 == "head" || class[v].0.contains("jaw") || class[v].0 == "neck_01";
    let skull_pts: Vec<V3> = body_verts.iter().copied().filter(|&v| class[v].0 == "head").map(|v| pos[v]).collect();
    let skull = locks::Skull::new(&skull_pts, marks.mid_eyes(), fwd, side);
    let mut hair_tex = None;
    if spec.hair != "bald" {
        let scalp_faces: Vec<&[(u16, u16); 4]> =
            face_list(G_BODY).filter(|c| all(c, &|v| class[v].0 == "head" || class[v].0.contains("jaw"))).collect();
        let scalp = hairdo::Scalp { a, pos: &pos, nrm: &nrm, faces: scalp_faces, sk: skull.clone() };
        // hair that hangs rests on the neck, the back and the clothes on them
        let near = |p: V3| {
            let d = p - skull.centre;
            (d.x * d.x + d.z * d.z).sqrt() < 0.19 && p.y < skull.centre.y + 0.2
        };
        let arm = |v: usize| {
            let c = &class[v].0;
            ["arm", "hand", "thumb", "index", "middle", "ring", "pinky"].iter().any(|k| c.contains(k))
        };
        let mut pts: Vec<V3> =
            body_verts.iter().copied().filter(|&v| !arm(v) && near(pos[v])).map(|v| pos[v]).collect();
        for p in pieces.iter().filter(|p| !matches!(p.what, "skin" | "head" | "face")) {
            pts.extend(p.mesh.pos.iter().copied().filter(|&q| near(q)));
        }
        // the hair is not decimated afterwards, so a game model builds it coarser from the start
        let detail = budget.map_or(1.0, |b| 0.6 * (b as f32 / GAME_TRIS as f32).clamp(0.4, 1.0));
        let (m, tex) = hairdo::build(&scalp, spec, &pts, neck.y, detail);
        hair_tex = Some(tex);
        pieces.push(Piece {
            pattern: None,
            what: "hair",
            color: spec.hair_col,
            rough: 0.55,
            double_sided: true,
            mesh: m,
        });
    }
    clock.mark("p-hair");
    // beard: cheeks below the cheekbones, moustache and chin; the lips stay free
    if spec.beard != "none" && spec.beard != "stubble" {
        let low = if spec.beard == "full" { -0.165 } else { -0.13 };
        let zone = |v: usize| {
            let (y, z, x) = rel(v);
            headish(v) && z > -0.06 && x.abs() < 0.09 && y < -0.02 && y > low - 0.03
        };
        let bf: Vec<&[(u16, u16); 4]> = face_list(G_BODY).filter(|c| all(c, &zone)).collect();
        let (off, it) = match spec.beard.as_str() {
            "short" => (0.0035, 2),
            _ => (0.009, 5),
        };
        let (bp, _) = cloth(&pos, &bf, it);
        let bn = vertex_normals(&bp, bf.iter().copied());
        // inside > 0: below a line that dips under the nose, above the neck line, off the lips
        let edge = |q: V3| {
            let d = q - eye_c;
            let (y, z, x) = (d.y, d.dot(fwd), d.dot(side));
            // sideburns at the ears, down to the mouth corners, a moustache over the lip
            let top = (-0.06 + 1.5 * (x.abs() - 0.03)).clamp(-0.05, 0.0);
            let lips = if z > 0.0 {
                (((x / 0.025).powi(2) + ((y + 0.072) / 0.011).powi(2)).sqrt() - 1.0) * 0.011
            } else {
                1.0
            };
            (top - y).min(y - low).min(lips).min(z + 0.045).min(0.085 - x.abs())
        };
        let (mut beard, _) = clip_mesh(&make_mesh(a, &bp, &bn, &bf, off), &edge);
        locks::drop_uvs(&mut beard, eye_c.y, eye_c.y - 0.2);
        pieces.push(Piece {
            pattern: None,
            what: "beard",
            color: spec.beard_col,
            rough: 0.8,
            double_sided: true,
            mesh: beard,
        });
    }
    // a knitted beanie over the crown, down to the brows and over the tops of the ears
    if spec.hat == "beanie" {
        let crown = |v: usize| {
            let (y, z, _) = rel(v);
            class[v].0 == "head" && (y > 0.032 || (y > -0.01 && z < -0.03))
        };
        let hf: Vec<&[(u16, u16); 4]> = face_list(G_BODY).filter(|c| all(c, &crown)).collect();
        let (hp, _) = cloth(&pos, &hf, 8);
        let hn = vertex_normals(&hp, hf.iter().copied());
        let off = if spec.hair == "curly" { 0.036 } else { 0.02 };
        pieces.push(Piece {
            pattern: None,
            what: "hat",
            color: spec.hat_col,
            rough: 0.9,
            double_sided: true,
            mesh: make_mesh(a, &hp, &hn, &hf, off),
        });
    }
    if spec.glasses != "none" {
        let up = v3(0.0, 1.0, 0.0);
        let ecs: Vec<V3> = [G_EYE_L, G_EYE_R]
            .iter()
            .map(|&g| {
                let vs: Vec<u16> = face_list(g).flat_map(&corners).map(|x| x.0).collect();
                mean(&pos, &vs)
            })
            .collect();
        let hole = if spec.glasses == "sun" { 0.0 } else { 0.88 };
        let mut m = Mesh::default();
        // in front of the brow, which would cut the rings open
        let mid = (ecs[0] + ecs[1]) * 0.5 + fwd * 0.031 + up * 0.004;
        for &c in &ecs {
            let lc = c + fwd * 0.031;
            m.append(&lens(lc, 0.025, 0.019, hole, side, up, fwd));
            let out = if (c - mid).dot(side) > 0.0 { side } else { side * -1.0 };
            // a hinge beside the rim, then along the temple to the ear
            let hinge = lc + out * 0.037 - fwd * 0.008;
            m.append(&strip(lc + out * 0.0245, hinge, up, 0.0026, fwd));
            m.append(&strip(hinge, c + out * 0.047 - fwd * 0.078 + up * 0.007, up, 0.0026, out));
        }
        m.append(&strip(mid - side * 0.012, mid + side * 0.012, up, 0.0026, fwd));
        // as far forward as the brow and cheeks need: 2 mm clear, or the rims dive into the skin
        let mut push = 0.0f32;
        for g in m.pos.iter().filter(|g| (**g - mid).dot(fwd) > -0.01) {
            for q in &skull_pts {
                let d = *q - *g;
                if d.dot(side).abs() < 0.007 && d.y.abs() < 0.007 {
                    push = push.max(d.dot(fwd) + 0.002);
                }
            }
        }
        for g in m.pos.iter_mut() {
            *g += fwd * push.min(0.02);
        }
        pieces.push(Piece {
            pattern: None,
            what: "glasses",
            color: spec.glasses_col,
            rough: 0.2,
            double_sided: true,
            mesh: m,
        });
    }
    clock.mark("p-beard");
    // worn on top: a necklace, a bow, a bag; they lie on the body and the clothes
    if spec.necklace.is_some() || spec.bow.is_some() || spec.bag.is_some() {
        let limb = |v: usize| {
            let c = &class[v].0;
            ["arm", "hand", "thumb", "index", "middle", "ring", "pinky"].iter().any(|k| c.contains(k))
        };
        let mut cloth_pts: Vec<V3> = body_verts.iter().copied().filter(|&v| !limb(v)).map(|v| pos[v]).collect();
        let mut hair_pts: Vec<V3> =
            body_verts.iter().copied().filter(|&v| class[v].0 == "head").map(|v| pos[v]).collect();
        for p in &pieces {
            match p.what {
                "hair" => hair_pts.extend_from_slice(&p.mesh.pos),
                "skin" | "head" | "face" | "glasses" | "beard" => {}
                _ => cloth_pts.extend_from_slice(&p.mesh.pos),
            }
        }
        let on_body = wear::Surface { pts: &cloth_pts };
        if let Some((col, long)) = spec.necklace {
            let m = wear::necklace(&on_body, neck, fwd, side, long);
            pieces.push(Piece {
                pattern: None,
                what: "necklace",
                color: col,
                rough: 0.3,
                double_sided: false,
                mesh: m,
            });
        }
        if let Some((col, at_neck)) = spec.bow {
            let m = if at_neck {
                let c = on_body.project(v3(neck.x, neck.y + 0.015, neck.z), fwd, 0.004);
                wear::bow(c + fwd * 0.009, fwd, side, 0.75)
            } else {
                let on_head = wear::Surface { pts: &hair_pts };
                let c = on_head.project(v3(eye_c.x, eye_c.y + 0.04, eye_c.z) - fwd * 0.03, fwd * -1.0, 0.004);
                wear::bow(c - fwd * 0.009, fwd * -1.0, side, 1.0)
            };
            pieces.push(Piece { pattern: None, what: "bow", color: col, rough: 0.7, double_sided: false, mesh: m });
        }
        if let Some(col) = spec.bag {
            let hip = bi("pelvis").map(|b| head[b]).unwrap_or(v3(neck.x, waist - 0.1, neck.z));
            let axis = |y: f32| {
                let t = ((y - hip.y) / (neck.y - hip.y).max(0.1)).clamp(0.0, 1.0);
                let c = hip.lerp(neck, t);
                v3(c.x, y, c.z)
            };
            let f = wear::BagFrame { fwd, side, hip: hip.y, chest: chest.y, neck, cross: lines.neck_r + 0.03 };
            // the strap lies on the shoulder: the head must not catch it
            let below: Vec<V3> = cloth_pts.iter().copied().filter(|q| q.y < neck.y + 0.01).collect();
            let (body, strap) = wear::bag(&wear::Surface { pts: &below }, &f, &axis);
            pieces.push(Piece { pattern: None, what: "bag", color: col, rough: 0.55, double_sided: false, mesh: body });
            pieces.push(Piece {
                pattern: None,
                what: "strap",
                color: col.map(|x| x * 0.8),
                rough: 0.6,
                double_sided: false,
                mesh: strap,
            });
        }
    }
    clock.mark("p-worn");
    // eyes (the front of the two balls, iris and glint are painted), lashes, teeth and tongue
    let eye_f: Vec<&[(u16, u16); 4]> = [G_EYE_L, G_EYE_R].into_iter().flat_map(face_list).collect();
    let en = vertex_normals(&pos, eye_f.iter().copied());
    let eyes = marks::eye_uvs(&make_mesh(a, &pos, &en, &eye_f, 0.0), &marks);
    pieces.push(Piece { pattern: None, what: "eye", color: [1.0; 3], rough: 0.08, double_sided: false, mesh: eyes });
    let lash = spec.hair_col.map(|x| x * 0.3);
    let lashes = marks::lashes(&marks, spec.male);
    pieces.push(Piece { pattern: None, what: "lash", color: lash, rough: 0.6, double_sided: true, mesh: lashes });
    let [upper, lower, tongue] = express::mouth_parts(&marks);
    for (what, color, mesh) in [
        ("teeth", [0.82, 0.79, 0.72], upper),
        ("teeth_low", [0.8, 0.77, 0.7], lower),
        ("tongue", [0.5, 0.22, 0.22], tongue),
    ] {
        pieces.push(Piece { pattern: None, what, color, rough: 0.35, double_sided: false, mesh });
    }
    pieces.retain(|p| !p.mesh.idx.is_empty());
    clock.mark("pieces");
    // 9. skin reference: every built vertex keeps the weights of its source vertex
    let mut ref_pos = Vec::new();
    let mut ref_w = Vec::new();
    for v in &body_verts {
        ref_pos.push(pos[*v]);
        ref_w.push(top4(&vw[*v]));
    }
    let order = topo_order(&a.bones.iter().map(|b| b.parent).collect::<Vec<_>>());
    let mut new_of = vec![0usize; nb];
    for (k, &b) in order.iter().enumerate() {
        new_of[b] = k;
    }
    for w in ref_w.iter_mut() {
        for x in w.iter_mut() {
            x.0 = new_of[x.0 as usize] as u16;
        }
    }
    let bones: Vec<SkinBone> = order
        .iter()
        .map(|&b| {
            let d = &a.bones[b];
            let parent = if d.parent >= 0 { Some(new_of[d.parent as usize]) } else { None };
            let h = if d.name == "Root" { V3::ZERO } else { head[b] };
            SkinBone { name: unity_name(&d.name), parent, head: h }
        })
        .collect();
    // eyes ride on the head bone
    let mut skin = Skin { bones, ref_pos, ref_w, extra: Default::default() };
    if let Some(hb) = skin.bones.iter().position(|b| b.name == "Head") {
        for p in
            pieces.iter().filter(|p| matches!(p.what, "eye" | "lash" | "teeth" | "teeth_low" | "tongue" | "glasses"))
        {
            for q in &p.mesh.pos {
                skin.ref_pos.push(*q);
                skin.ref_w.push([(hb as u16, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
            }
        }
    }
    // the lower part of a gown sways with the hips (it is too far from the legs to borrow theirs)
    if let Some(hb) = skin.bones.iter().position(|b| b.name == "Hips") {
        for p in pieces.iter().filter(|p| p.what == "gown") {
            for q in p.mesh.pos.iter().filter(|q| q.y < waist - 0.2) {
                skin.ref_pos.push(*q);
                skin.ref_w.push([(hb as u16, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
            }
        }
    }
    // a tie needs a collar to go round: without a colour of its own it is the shirt's
    let collar_col = spec.collar.or(match top {
        "jacket" | "coat" => spec.tie.map(|_| spec.inner_col),
        "shirt" => Some(top_col),
        _ => None,
    });
    // a sweater ends in a ribbed band at the neck
    let knitted = spec.top_pat == "knit" && lines.round_neck && lines.closed && collar_col.is_none();
    clock.mark("skin reference");
    // 10. game budget
    if let Some(budget) = budget {
        // a far level of detail: nobody sees lids and lips there, so they are reduced too
        let far = budget < GAME_TRIS * 3 / 4;
        // the rims of the cloth and its buttons come after the decimation
        let budget = budget.saturating_sub(tailor::reserve(&pieces));
        // the lips and lids are set aside: decimated, the face falls apart there first
        let feature = |q: V3| {
            !far && ((q - marks.mouth).len() < marks.lips.0 * 1.15
                || marks.eye.iter().any(|e| {
                    let d = q - *e;
                    // and the lid up to the brow, which turns into streaks when cut coarse
                    let lid = d.y > 0.0 && d.y < marks.eye_r * 2.0 && d.dot(side).abs() < marks.eye_r * 1.6;
                    d.len() < marks.eye_r * 1.45 || (lid && d.dot(fwd) > -marks.eye_r)
                }))
        };
        let mut aside = Vec::new();
        for (i, p) in pieces.iter_mut().enumerate().filter(|(_, p)| matches!(p.what, "head" | "face")) {
            let [rest, kept] = decimate::split(&p.mesh, &feature);
            p.mesh = rest;
            aside.push((i, kept));
        }
        // the cuffs and the neckline too: a thin sleeve end with three or four sides cuts into the
        // wrist. The shoulders are cut down on their own, less than the rest: whole they starve the
        // arms below them
        for (i, p) in pieces.iter_mut().enumerate().filter(|(_, p)| !far && matches!(p.what, "top" | "inner" | "lapel"))
        {
            let [rest, mut kept] = decimate::split(&p.mesh, &|q| lines.near_cuff(q) || lines.near_neck(q));
            // down to the armpit: one long triangle across it folds into a flap when the arm hangs
            let [rest, shoulders] = decimate::split(&rest, &|q| lines.by_shoulder(q, 0.2));
            kept.append(&decimate_mesh(&shoulders, shoulders.tri_count() * 3 / 5));
            p.mesh = rest;
            aside.push((i, kept));
        }
        // rims, buttons, the collar and the lapels are added afterwards
        let suit = top == "jacket" && spec.tie.is_some();
        let late = 60
            + if suit { 600 } else { 0 }
            + if collar_col.is_some() { 360 } else { 0 }
            + if spec.tie.is_some() { 150 } else { 0 }
            + if knitted { 180 } else { 0 };
        let budget = budget.saturating_sub(aside.iter().map(|a| a.1.tri_count()).sum::<usize>() + late);
        // small parts, the eyes and the hair stay as they are; the big ones share what is left,
        // the head and the bare skin keeping more (a few passes: the decimator stops early on
        // thin parts)
        let fixed = |p: &Piece| {
            let small = matches!(p.what, "eye" | "lash" | "teeth" | "teeth_low" | "tongue");
            p.what == "hair"
                || (matches!(p.what, "lapel" | "necklace" | "strap") && !far)
                || p.mesh.tri_count() <= if far { 60 } else { 200 }
                || (small && !far)
        };
        let weight = |what: &str| match what {
            "head" | "face" => 1.5,
            "skin" => 1.5,
            // the folds of a skirt vanish first
            "skirt" | "gown" => 1.4,
            _ => 1.0,
        };
        for _ in 0..6 {
            let total: usize = pieces.iter().map(|p| p.mesh.tri_count()).sum();
            if total <= budget {
                break;
            }
            let kept: usize = pieces.iter().filter(|p| fixed(p)).map(|p| p.mesh.tri_count()).sum();
            let room = budget.saturating_sub(kept) as f32 * 0.96;
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..20 {
                let k = (lo + hi) * 0.5;
                let sum: f32 = pieces
                    .iter()
                    .filter(|p| !fixed(p))
                    .map(|p| p.mesh.tri_count() as f32 * (k * weight(p.what)).min(1.0))
                    .sum();
                if sum > room { hi = k } else { lo = k }
            }
            pieces.par_iter_mut().filter(|p| !fixed(p)).for_each(|p| {
                let n = p.mesh.tri_count();
                let keep = (lo * weight(p.what)).clamp(0.04, 1.0);
                p.mesh = decimate_mesh(&p.mesh, ((n as f32 * keep) as usize).max(60));
            });
        }
        for (i, kept) in aside {
            pieces[i].mesh.append(&kept);
        }
    }
    lines.fit_cuffs(&mut pieces);
    lines.even_edges(&mut pieces, rise);
    if lines.closed {
        let worn: Vec<Mesh> =
            pieces.iter().filter(|p| matches!(p.what, "top" | "inner")).map(|p| p.mesh.clone()).collect();
        let worn: Vec<&Mesh> = worn.iter().collect();
        for p in pieces.iter_mut().filter(|p| matches!(p.what, "skin" | "head")) {
            let near = |q: V3| (q - neck).y > -0.12 && v3(q.x - neck.x, 0.0, q.z - neck.z).len() < lines.neck_r + 0.05;
            // straight in towards the neck: pulled downwards, skin would slide past the rim
            wear::under(&mut p.mesh, &worn, near, |q| v3(neck.x, q.y.min(neck.y), neck.z));
        }
    }
    if knitted && let Some(i) = pieces.iter().position(|p| p.what == "top") {
        let band = lines.neckband(&pieces[i].mesh, rise).map(|mut mesh| {
            let bare: Vec<&Mesh> =
                pieces.iter().filter(|p| matches!(p.what, "skin" | "head")).map(|p| &p.mesh).collect();
            wear::over(&mut mesh, &bare, |q| v3(neck.x, q.y.min(neck.y), neck.z));
            Piece {
                pattern: Some("fabric_wool"),
                what: "neckband",
                color: top_col.map(|x| x * 0.9),
                rough: 0.85,
                double_sided: true,
                mesh,
            }
        });
        pieces.extend(band);
    }
    if let Some(i) = pieces.iter().position(|p| p.what == "strap") {
        let mut strap = std::mem::take(&mut pieces[i].mesh);
        let worn: Vec<&Mesh> = pieces
            .iter()
            .filter(|p| matches!(p.what, "top" | "inner" | "pants" | "skirt" | "gown"))
            .map(|p| &p.mesh)
            .collect();
        wear::over(&mut strap, &worn, |q| v3(neck.x, q.y.min(chest.y), neck.z));
        pieces[i].mesh = strap;
    }
    edges::under_shoes(&mut pieces);
    // what lies round the neck goes on the finished cloth: cut from the finer body a lapel sinks into
    // the jacket and flaps off it, and the decimation tears a collar's edges
    let suit = top == "jacket" && spec.tie.is_some();
    let open = matches!(top, "jacket" | "coat");
    let tie = spec.tie.filter(|_| open || collar_col.is_some());
    if collar_col.is_some() || tie.is_some() {
        // the neck itself, without the shoulder muscles
        let close = 0.072 * spec.height / 1.7;
        let ring: Vec<V3> = body_verts
            .iter()
            .map(|&v| pos[v])
            .filter(|q| (q.y - neck.y).abs() < 0.08 && v3(q.x - neck.x, 0.0, q.z - neck.z).len() < close)
            .collect();
        if let Some(f) = neckwear::Frame::of(&ring, neck, fwd, side) {
            let worn = |names: &[&str]| -> Vec<&Mesh> {
                pieces.iter().filter(|p| names.contains(&p.what)).map(|p| &p.mesh).collect()
            };
            // the collar sits where the neckline under it is cut
            let collar = collar_col.map(|color| {
                let (mesh, knot) = if open {
                    neckwear::collar(&f, &worn(&["head", "skin"]), &worn(&["inner"]), rise - 0.012)
                } else {
                    neckwear::collar(&f, &worn(&["head", "skin"]), &worn(&["top"]), rise)
                };
                (Piece { pattern: None, what: "collar", color, rough: 0.7, double_sided: true, mesh }, knot)
            });
            let lapels = suit.then(|| neckwear::lapels(&worn(&["top"]), &f, rise));
            let tie = tie.map(|color| {
                let mesh = if open {
                    neckwear::blade(&worn(&["inner"]), &f, rise - 0.012, -0.3, false)
                } else {
                    // down to the belt
                    neckwear::blade(&worn(&["top"]), &f, rise, waist - neck.y - 0.01, true)
                };
                Piece { pattern: None, what: "tie", color, rough: 0.6, double_sided: true, mesh }
            });
            let knot = collar.map(|(piece, knot)| {
                pieces.push(piece);
                knot
            });
            if let Some(mut tie) = tie {
                knot.iter().for_each(|k| tie.mesh.append(k));
                pieces.push(tie);
            }
            if let Some(mesh) = lapels {
                let color = top_col.map(|x| x * 0.86);
                pieces.push(Piece { pattern: None, what: "lapel", color, rough: 0.7, double_sided: true, mesh });
            }
        }
    }
    // the soles stand on the floor
    let floor = pieces.iter().flat_map(|p| p.mesh.pos.iter().map(|q| q.y)).fold(0f32, f32::min);
    if floor < -1e-4 {
        let dy = v3(0.0, -floor, 0.0);
        for p in pieces.iter_mut() {
            p.mesh.pos.iter_mut().for_each(|q| *q += dy);
        }
        skin.ref_pos.iter_mut().for_each(|q| *q += dy);
        skin.bones.iter_mut().filter(|b| b.name != "Root").for_each(|b| b.head += dy);
    }
    let height = (hi - lo) * s;
    // patterned fabric: the texture preset and UVs in metres, wrapped around the body
    let preset = |p: &str| -> Option<&'static str> {
        Some(match p {
            "pinstripe" => "pinstripe",
            "plaid" => "plaid",
            "denim" => "denim",
            "knit" => "fabric_wool",
            "linen" => "fabric_linen",
            "leather" => "leather",
            _ => return None,
        })
    };
    let (top_p, bottom_p) = (preset(&spec.top_pat), preset(&spec.bottom_pat));
    for p in pieces.iter_mut() {
        p.pattern = match p.what {
            "neckband" => continue,
            "top" | "coat" => top_p,
            "bottom" | "skirt" | "gown" => bottom_p,
            _ => None,
        };
        if p.pattern.is_some() {
            metric_uv(&mut p.mesh);
        }
    }
    clock.mark("budget");
    // 11. sewing: rims, buttons and a zip, then the baked cloth textures
    let lift = v3(0.0, (-floor).max(0.0), 0.0);
    let joint = |n: &str| bi(n).map(|b| head[b] + lift);
    let cut = tailor::Cut {
        top: &spec.top,
        bottom,
        tie: spec.tie.is_some(),
        top_col,
        body: tailor::body_of(&joint, fwd, waist + lift.y, height),
    };
    let mut texs = tailor::finish(&mut pieces, &cut, 1024);
    clock.mark("cloth painted");
    // 12. the head: skin, eye and hair textures, then face shapes, the mood and the pose
    marks.shift(lift);
    let beard = (spec.beard != "none").then_some((spec.beard_col, spec.beard.as_str()));
    let mut skull = skull;
    skull.centre += lift;
    skull.eye += lift;
    let flesh = skinpaint::Flesh {
        marks: &marks,
        base: skin_col,
        male: spec.male,
        age: spec.age,
        hair: spec.hair_col,
        beard,
        shot,
        scalp: (spec.hair != "bald").then_some(&skull),
    };
    texs.extend(head::paint(&mut pieces, &flesh, &skinpaint::Eyes { marks: &marks, iris: spec.eyes_col }));
    if let Some(t) = hair_tex {
        texs.push(("hair", t));
    }
    if spec.beard == "short" || spec.beard == "full" {
        texs.push(("beard", locks::texture(spec.beard_col, 0.0)));
    }
    clock.mark("head painted");
    // the lips part between the points of the upper and the lower lip
    let lip = |name: &str| -> Vec<V3> {
        let Some(m) = a.named(name) else { return Vec::new() };
        m.idx.iter().map(|&i| pos[i as usize] + lift).collect()
    };
    let (upper, lower) = (lip("mouth-upperlip-volume-incr"), lip("mouth-lowerlip-volume-incr"));
    let closed = {
        let mut parts: Vec<(&'static str, &mut Mesh)> = pieces.iter_mut().map(|p| (p.what, &mut p.mesh)).collect();
        express::close(&express::Head { marks: &marks, upper: &upper, lower: &lower }, &mut parts)
    };
    let face_of = express::Head { marks: &marks, upper: &closed.0, lower: &closed.1 };
    let shapes: Vec<Option<Vec<Vec<V3>>>> = pieces.iter().map(|p| express::deltas(&face_of, p.what, &p.mesh)).collect();
    let mut parts: Vec<(&'static str, &mut Mesh)> = pieces.iter_mut().map(|p| (p.what, &mut p.mesh)).collect();
    express::apply(&face_of, &express::mood(&spec.mood), &mut parts);
    clock.mark("face shapes");
    // sitting and kneeling, the cloth lies on the thighs instead of hanging from the hips
    if !matches!(spec.pose.as_str(), "sit" | "kneel") {
        hang::weigh(&mut skin, &pieces, waist);
    }
    let turns = if spec.pose.is_empty() {
        Vec::new()
    } else {
        skin.extra.pose = spec.pose.clone();
        pose::apply(&spec.pose, &mut pieces, &mut skin, side, fwd)
    };
    shoulder::weld_normals(&mut pieces);
    for (i, (p, d)) in pieces.iter().zip(&shapes).enumerate() {
        let Some(d) = d else { continue };
        for (k, &q) in p.mesh.pos.iter().enumerate() {
            let turn = turns.get(i).and_then(|t| t.get(k));
            let delta: [V3; 8] = std::array::from_fn(|s| turn.map_or(d[s][k], |&r| crate::anim::rotate(r, d[s][k])));
            if delta.iter().any(|v| v.len() > 1e-5) {
                skin.extra.at.push(q);
                skin.extra.delta.push(delta);
            }
        }
    }
    for p in &pieces {
        if p.mesh.pos.iter().any(|q| !q.x.is_finite() || !q.y.is_finite() || !q.z.is_finite()) {
            return Err(format!("human: {} has broken vertices", p.what));
        }
    }
    clock.mark("posed");
    Ok(Person { pieces, face_tex, texs, skin, height })
}

/// Parent-first order of a bone forest.
fn topo_order(parent: &[i16]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut done = vec![false; parent.len()];
    while out.len() < parent.len() {
        let before = out.len();
        for i in 0..parent.len() {
            if !done[i] && (parent[i] < 0 || done[parent[i] as usize]) {
                done[i] = true;
                out.push(i);
            }
        }
        if out.len() == before {
            for (i, d) in done.iter_mut().enumerate() {
                if !*d {
                    *d = true;
                    out.push(i);
                }
            }
        }
    }
    out
}

fn top4(w: &[(u16, f32)]) -> [(u16, f32); 4] {
    let mut v = w.to_vec();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v.truncate(4);
    let s: f32 = v.iter().map(|x| x.1).sum();
    let mut out = [(0u16, 0.0f32); 4];
    for (k, x) in v.iter().enumerate() {
        out[k] = (x.0, if s > 0.0 { x.1 / s } else { 0.0 });
    }
    if s <= 0.0 {
        out[0].1 = 1.0;
    }
    out
}

fn nearest_index(refs: &[V3], pts: &[V3]) -> Vec<usize> {
    let w: Vec<[(u16, f32); 4]> = (0..refs.len()).map(|i| [(i as u16, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]).collect();
    let s = Skin { bones: Vec::new(), ref_pos: refs.to_vec(), ref_w: w, extra: Default::default() };
    // indices above u16 range are not needed here: the base has < 65536 vertices
    s.weights_for(pts).iter().map(|w| w[0].0 as usize).collect()
}

fn make_mesh(a: &Asset, pos: &[V3], nrm: &[V3], faces: &[&[(u16, u16); 4]], off: f32) -> Mesh {
    let mut m = Mesh::default();
    let mut map: crate::math::FastMap<(u16, u16), u32> = Default::default();
    let mut vid = |v: u16, t: u16, m: &mut Mesh| -> u32 {
        *map.entry((v, t)).or_insert_with(|| {
            let n = nrm[v as usize];
            m.pos.push(pos[v as usize] + n * off);
            m.nrm.push(n);
            let uv = a.uv.get(t as usize).copied().unwrap_or([0.0, 0.0]);
            m.uv.push(uv);
            m.pos.len() as u32 - 1
        })
    };
    for c in faces {
        let cs: Vec<(u16, u16)> = c.iter().copied().filter(|x| x.0 != 0xFFFF).collect();
        let ids: Vec<u32> = cs.iter().map(|&(v, t)| vid(v, t, &mut m)).collect();
        for k in 1..ids.len() - 1 {
            m.idx.extend_from_slice(&[ids[0], ids[k], ids[k + 1]]);
        }
    }
    m
}

/// UVs in metres for a fabric texture, v up: on the front half u is plain x, so stripes hang
/// straight seen from the front (also over shoulders and sleeves); from the sides on the depth is
/// added, and the seam sits at the back centre.
fn metric_uv(m: &mut Mesh) {
    let n = m.pos.len().max(1) as f32;
    let c = m.pos.iter().fold(V3::ZERO, |s, &q| s + q) / n;
    m.uv = m
        .pos
        .iter()
        .map(|q| {
            let x = q.x - c.x;
            [x.signum() * (x.abs() + (c.z - q.z).max(0.0)), -q.y]
        })
        .collect();
}

/// Keep only the connected parts of a face selection that hold at least `frac` of its faces.
fn drop_islands(sel: &[usize], faces: &[&[(u16, u16); 4]], nv: usize, frac: f32) -> Vec<usize> {
    let mut par: Vec<usize> = (0..nv).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for &i in sel {
        let c: Vec<usize> = faces[i].iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0 as usize).collect();
        for w in 1..c.len() {
            let (ra, rb) = (find(&mut par, c[0]), find(&mut par, c[w]));
            par[ra] = rb;
        }
    }
    let root: Vec<usize> = sel.iter().map(|&i| find(&mut par, faces[i][0].0 as usize)).collect();
    let mut count: crate::math::FastMap<usize, usize> = Default::default();
    for r in &root {
        *count.entry(*r).or_insert(0usize) += 1;
    }
    let min = (sel.len() as f32 * frac) as usize;
    sel.iter().zip(&root).filter(|(_, r)| count[r] >= min).map(|(i, _)| *i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_takes_the_weights_of_the_nearest_reference_vertex() {
        // points spread over a few cells, some twice: then the first of them counts
        let at = |k: u32| {
            let f = |s: u32| (crate::math::hash32(k * 3 + s) % 1000) as f32 * 0.0002;
            v3(f(0), f(1), f(2))
        };
        let mut ref_pos: Vec<V3> = (0..300).map(at).collect();
        ref_pos.extend_from_within(0..100);
        let ref_w = (0..400u16).map(|i| [(i, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]).collect();
        let s = Skin { bones: Vec::new(), ref_pos, ref_w, extra: Default::default() };
        let pts: Vec<V3> = (1000..1500).map(at).chain((0..100).map(at)).chain([v3(0.31, 0.1, 0.1)]).collect();
        for (p, w) in pts.iter().zip(s.weights_for(&pts)) {
            let best = (0..300).min_by(|&a, &b| (s.ref_pos[a] - *p).len().total_cmp(&(s.ref_pos[b] - *p).len()));
            assert_eq!(Some(w[0].0 as usize), best, "{p:?}");
        }
    }

    #[test]
    fn interp_weights() {
        assert_eq!(interp(0.25, &[0.0, 0.5, 1.0]), vec![0.5, 0.5, 0.0]);
        assert_eq!(interp(2.0, &[0.0, 0.5, 1.0]), vec![0.0, 0.0, 1.0]);
        assert!((age_value(25.0) - 0.5).abs() < 1e-6);
        assert_eq!(unity_name("upperarm_l"), "LeftArm");
        assert_eq!(unity_name("index_02_r"), "RightHandIndex2");
        assert_eq!(unity_name("pelvis"), "Hips");
    }

    #[test]
    fn a_face_photo_becomes_a_textured_face_piece() {
        if asset().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join("forge_face_piece");
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(64, 64, image::Rgba([120, 100, 90, 255])).save(dir.join("p.png")).unwrap();
        let spec = HumanSpec { face: Some(("p.png".into(), [0.4, 0.4, 0.6, 0.4, 0.5, 0.65])), ..Default::default() };
        let mut w = Vec::new();
        let p = build_at(&spec, &dir, None, &mut w).unwrap();
        assert!(w.is_empty(), "{w:?}");
        let face = p.pieces.iter().find(|x| x.what == "face").expect("face piece");
        assert!(face.mesh.tri_count() > 300, "face tris {}", face.mesh.tri_count());
        assert!(face.mesh.uv.iter().all(|u| (0.0..=1.0).contains(&u[0]) && (0.0..=1.0).contains(&u[1])));
        assert_eq!(p.face_tex.as_ref().map(|t| t.1.len()), Some(256 * 256 * 4));
        // without the photo there is no face piece and the skin keeps every face
        let mut w2 = Vec::new();
        let q = build_at(
            &HumanSpec { face: Some(("missing.png".into(), [0.4, 0.4, 0.6, 0.4, 0.5, 0.65])), ..Default::default() },
            &dir,
            None,
            &mut w2,
        )
        .unwrap();
        assert!(q.pieces.iter().all(|x| x.what != "face") && w2.iter().any(|m| m.contains("face ignored")));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn boots_a_necklace_a_bow_and_a_bag_are_built() {
        if asset().is_err() {
            return;
        }
        let spec = HumanSpec {
            shoes: "boot".into(),
            necklace: Some(([0.8, 0.7, 0.3], true)),
            bow: Some(([0.7, 0.1, 0.1], false)),
            bag: Some([0.4, 0.25, 0.15]),
            hair: "ponytail".into(),
            ..Default::default()
        };
        let mut w = Vec::new();
        let p = build(&spec, Some(GAME_TRIS), &mut w).expect("build");
        for need in ["shoes", "sole", "necklace", "bow", "bag", "strap"] {
            assert!(p.pieces.iter().any(|x| x.what == need), "missing {need}");
        }
        // the boot shaft reaches up the calf
        let top = p
            .pieces
            .iter()
            .filter(|x| x.what == "shoes")
            .flat_map(|x| x.mesh.pos.iter().map(|q| q.y))
            .fold(0f32, f32::max);
        assert!(top > 0.2, "boot top {top}");
        // the hair bow sits behind the head
        let bow = &p.pieces.iter().find(|x| x.what == "bow").expect("bow").mesh;
        let by = bow.pos.iter().map(|q| q.y).sum::<f32>() / bow.pos.len() as f32;
        assert!(by > 1.5, "bow at {by}");
        let tris: usize = p.pieces.iter().map(|x| x.mesh.tri_count()).sum();
        assert!(tris <= GAME_TRIS, "game tris {tris}");
    }

    #[test]
    fn person_has_height_bones_and_clothes() {
        if asset().is_err() {
            eprintln!("human.bin missing - skipped");
            return;
        }
        for (male, h) in [(1.0, 1.82), (0.0, 1.64)] {
            let spec = HumanSpec { male, height: h, ..Default::default() };
            let mut w = Vec::new();
            let p = build(&spec, None, &mut w).expect("build");
            assert!((p.height - h).abs() < 0.005, "height {} vs {h}", p.height);
            let skin = p.pieces.iter().find(|x| x.what == "skin").unwrap();
            let (lo, hi) = skin.mesh.pos.iter().fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q.y), a.1.max(q.y)));
            // the person stands on the shoe soles: lifted by about a sole
            assert!(lo > 0.005 && hi < h + 0.035, "skin {lo}..{hi}");
            let floor = p.pieces.iter().flat_map(|x| x.mesh.pos.iter().map(|q| q.y)).fold(f32::MAX, f32::min);
            assert!(floor.abs() < 1e-3, "floor {floor}");
            for need in ["top", "bottom", "shoes", "sole", "laces", "hair"] {
                assert!(p.pieces.iter().any(|x| x.what == need), "missing {need}");
            }
            assert_eq!(p.skin.bones.len(), 53);
            for n in ["Hips", "Spine", "Head", "LeftArm", "RightForeArm", "LeftUpLeg", "RightFoot"] {
                assert!(p.skin.bones.iter().any(|b| b.name == n), "bone {n}");
            }
            // T-pose: hands about as high as the shoulders
            let y = |n: &str| p.skin.bones.iter().find(|b| b.name == n).unwrap().head.y;
            assert!((y("LeftHand") - y("LeftArm")).abs() < 0.06, "arm not level");
            let g = build(&spec, Some(GAME_TRIS), &mut w).unwrap();
            let tris: usize = g.pieces.iter().map(|x| x.mesh.tri_count()).sum();
            assert!(tris <= 15000, "game tris {tris}");
        }
    }

    #[test]
    fn clip_follows_the_line() {
        let m = Mesh {
            pos: vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)],
            nrm: vec![v3(0.0, 0.0, 1.0); 3],
            uv: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            idx: vec![0, 1, 2],
        };
        let (a, b) = clip_mesh(&m, &|q| q.x - 0.5);
        let area = |m: &Mesh| {
            m.idx
                .chunks(3)
                .map(|t| {
                    (m.pos[t[1] as usize] - m.pos[t[0] as usize])
                        .cross(m.pos[t[2] as usize] - m.pos[t[0] as usize])
                        .len()
                        * 0.5
                })
                .sum::<f32>()
        };
        assert!((area(&a) - 0.125).abs() < 1e-5 && (area(&b) - 0.375).abs() < 1e-5);
        assert!(a.pos.iter().all(|q| q.x >= 0.5 - 1e-6) && b.pos.iter().all(|q| q.x <= 0.5 + 1e-6));
    }

    #[test]
    fn suit_gown_and_face_extras() {
        if asset().is_err() {
            return;
        }
        let has = |p: &Person, w: &str| p.pieces.iter().any(|x| x.what == w && !x.mesh.idx.is_empty());
        let mut w = Vec::new();
        // a suit: open jacket over a shirt and a tie, loose trousers, a beard, glasses, a beanie
        let suit = HumanSpec {
            top: "jacket".into(),
            tie: Some([0.1, 0.1, 0.1]),
            beard: "full".into(),
            glasses: "clear".into(),
            hat: "beanie".into(),
            ..Default::default()
        };
        let p = build(&suit, None, &mut w).unwrap();
        for need in ["top", "lapel", "inner", "tie", "bottom", "beard", "glasses", "hat"] {
            assert!(has(&p, need), "missing {need}");
        }
        // a pinstriped coat: the texture preset, and UVs in metres where the front's u is plain x
        let pin =
            HumanSpec { top: "coat".into(), top_pat: "pinstripe".into(), tie: Some([0.1; 3]), ..Default::default() };
        let q = build(&pin, None, &mut w).unwrap();
        for what in ["top", "coat"] {
            let pc = q.pieces.iter().find(|x| x.what == what).unwrap();
            assert_eq!(pc.pattern, Some("pinstripe"), "{what}");
            let (lo, hi) = pc.mesh.uv.iter().fold((f32::MAX, f32::MIN), |(a, b), t| (a.min(t[0]), b.max(t[0])));
            assert!(hi - lo > 0.5 && hi - lo < 3.0, "{what} u span {}", hi - lo);
        }
        assert!(q.pieces.iter().filter(|x| x.what == "bottom" || x.what == "inner").all(|x| x.pattern.is_none()));
        // trims: a collar at the neck, a belt at the waist, cuffs at the ends of the sleeves; a frock
        // coat ends above a coat's hem
        let trims = HumanSpec {
            top: "frock".into(),
            collar: Some([1.0; 3]),
            cuffs: Some([1.0; 3]),
            belt: Some([0.1; 3]),
            arms: 80.0,
            ..Default::default()
        };
        let t = build(&trims, None, &mut w).unwrap();
        let ys = |pp: &Person, what: &str| {
            let m = &pp.pieces.iter().find(|x| x.what == what).unwrap_or_else(|| panic!("no {what}")).mesh;
            assert!(!m.idx.is_empty(), "{what} empty");
            m.pos.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.y), b.max(q.y)))
        };
        let (h, (c0, _), (b0, b1), (k0, k1)) = (trims.height, ys(&t, "collar"), ys(&t, "belt"), ys(&t, "cuff"));
        assert!(c0 > 0.78 * h, "collar at {c0}");
        assert!(b0 > 0.5 * h && b1 < 0.7 * h, "belt {b0}..{b1}");
        assert!(k1 < 0.75 * h && k0 > 0.35 * h, "cuffs {k0}..{k1}");
        assert!(ys(&t, "coat").0 > ys(&q, "coat").0 + 0.1, "frock shorter than coat");
        // trousers hang loose: at the shin clearly wider than the leg inside
        let width = |what: &str, y: f32| {
            let m = &p.pieces.iter().find(|x| x.what == what).unwrap().mesh;
            m.pos.iter().filter(|q| (q.y - y).abs() < 0.02).fold(0f32, |m, q| m.max(q.x.abs()))
        };
        assert!(
            width("bottom", 0.3) > width("skin", 0.3) + 0.012,
            "pants {} legs {}",
            width("bottom", 0.3),
            width("skin", 0.3)
        );
        // a gown reaches the floor and is far wider than the hips
        let gown = HumanSpec {
            male: 0.0,
            height: 1.64,
            top: "longsleeve".into(),
            bottom: "gown".into(),
            ..Default::default()
        };
        let g = build(&gown, Some(GAME_TRIS), &mut w).unwrap();
        let gm = &g.pieces.iter().find(|x| x.what == "gown").expect("gown").mesh;
        let lo = gm.pos.iter().fold(f32::MAX, |m, q| m.min(q.y));
        let wide = gm.pos.iter().fold(0f32, |m, q| m.max(q.x.abs()));
        assert!(lo < 0.03 && wide > 0.35, "gown lo {lo} wide {wide}");
        let tris: usize = g.pieces.iter().map(|x| x.mesh.tri_count()).sum();
        assert!(tris <= 15000, "game tris {tris}");
        assert!(w.is_empty(), "{w:?}");
    }
}

#[cfg(test)]
mod export_tests {
    use crate::export::json;

    #[test]
    fn human_exports_a_skin_in_glb_and_fbx() {
        if super::asset().is_err() {
            return;
        }
        let (m, d) = crate::pipeline::build_model("h.forge", "model h\nhuman a height=1.7 female\n");
        let m = m.unwrap_or_else(|| panic!("{d:?}"));
        // GLB: one skin with 53 joints, every vertex weighted to 1
        let b = crate::export::glb::write(&m, &[]);
        let jl = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
        let j = json::parse(std::str::from_utf8(&b[20..20 + jl]).unwrap()).unwrap();
        let skins = j.get("skins").map(|s| s.arr().len()).unwrap_or(0);
        assert_eq!(skins, 1);
        let joints = j.get("skins").unwrap().arr()[0].get("joints").unwrap().arr().len();
        assert_eq!(joints, 53);
        let prim = &j.get("meshes").unwrap().arr()[0].get("primitives").unwrap().arr()[0];
        assert!(prim.get("attributes").unwrap().get("JOINTS_0").is_some());
        let sk = m.nodes[0].skin.as_ref().unwrap();
        for p in &m.nodes[0].prims {
            for w in sk.weights_for(&p.mesh.pos) {
                let t: f32 = w.iter().map(|x| x.1).sum();
                assert!((t - 1.0).abs() < 1e-3, "weights sum {t}");
            }
        }
        // FBX: LimbNodes, a skin, clusters and a bind pose
        let doc = crate::export::fbx::document(&m, &[]);
        let obj = doc.iter().find(|n| n.name == "Objects").unwrap();
        let limbs = obj
            .children("Model")
            .filter(|n| matches!(n.props.get(2), Some(crate::export::fbx::Prop::Str(s)) if s == b"LimbNode"))
            .count();
        assert_eq!(limbs, 53);
        assert!(obj.children("Deformer").count() > 40);
        assert_eq!(obj.children("Pose").count(), 1);
    }
}
