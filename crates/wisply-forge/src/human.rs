//! Parametric people. The base is the CC0 MakeHuman hm08 mesh (packed into `human.bin` by
//! tools/human_pack.py): macro targets (sex, age, muscle, weight, height, proportions, ethnic mix)
//! are mixed with piecewise-linear weights, regional targets come in as `morph` lines. The 53-bone
//! game rig is fitted from the joint cubes, the arms are posed (T-pose by default), clothes are cut
//! from the body by bone region (a person is never built bare) and the bones get Unity-Humanoid
//! names. `game` quality is decimated to a triangle budget.

use crate::math::{V3, v3};
use crate::mesh::Mesh;
use std::path::PathBuf;
use std::sync::OnceLock;

mod cloth;
mod decimate;
pub mod face;
mod hair;
mod wear;
use cloth::{bun, clip_mesh, cloth, drape, lathe, lens, loosen, strip, vertex_normals};
pub use decimate::decimate_mesh;
pub use wear::SHOES;

/// Game triangle budget of one person at `--lod` detail 1.
pub const GAME_TRIS: usize = 14000;

struct BoneDef {
    name: String,
    parent: i16,
    head: Vec<u16>,
    tail: Vec<u16>,
}

struct Target {
    name: String,
    idx: Vec<u16>,
    d: Vec<[i16; 3]>,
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

fn load(bytes: &[u8]) -> Result<Asset, String> {
    if bytes.len() < 8 || &bytes[..4] != b"FHUZ" {
        return Err("human.bin: wrong file".into());
    }
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&bytes[8..]), &mut raw)
        .map_err(|e| format!("human.bin: {e}"))?;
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
    let ntg = r.u32()? as usize;
    let mut targets = Vec::with_capacity(ntg);
    for _ in 0..ntg {
        let name = r.name()?;
        let n = r.var()? as usize;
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
        targets.push(Target { name, idx, d });
    }
    Ok(Asset { pos, uv, faces, bones, vw, targets })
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
                return load(&b);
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
        let mut grid: std::collections::HashMap<(i32, i32, i32), Vec<u32>> = std::collections::HashMap::new();
        for (i, p) in self.ref_pos.iter().enumerate() {
            grid.entry(key(*p)).or_default().push(i as u32);
        }
        pts.iter()
            .map(|&p| {
                let (cx, cy, cz) = key(p);
                let mut best = (f32::MAX, 0usize);
                for r in 1..8 {
                    for dx in -r..=r {
                        for dy in -r..=r {
                            for dz in -r..=r {
                                if let Some(l) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                                    for &i in l {
                                        let d = (self.ref_pos[i as usize] - p).len();
                                        if d < best.0 {
                                            best = (d, i as usize);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if best.0 < (r - 1) as f32 * cell {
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
    let a = asset()?;
    let nv = a.pos.len();
    // 1. shape: macro targets, then morphs
    let tw = token_weights(spec);
    let mut acc = vec![[0f32; 3]; nv];
    let mut add = |t: &Target, w: f32| {
        if w.abs() < 1e-4 {
            return;
        }
        let s = w * TARGET_SCALE;
        for (k, &v) in t.idx.iter().enumerate() {
            let d = t.d[k];
            let x = &mut acc[v as usize];
            x[0] += d[0] as f32 * s;
            x[1] += d[1] as f32 * s;
            x[2] += d[2] as f32 * s;
        }
    };
    for t in &a.targets {
        if let Some(w) = macro_weight(&t.name, &tw) {
            add(t, w);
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
            add(&a.targets[i], w.clamp(-1.5, 1.5));
        }
    }
    let mut pos: Vec<V3> = a.pos.iter().zip(&acc).map(|(p, d)| *p + v3(d[0], d[1], d[2])).collect();
    // 2. weights per vertex (helpers without weights take the nearest weighted vertex)
    let mut vw: Vec<Vec<(u16, f32)>> = a.vw.clone();
    {
        let weighted: Vec<usize> = (0..nv).filter(|&v| !vw[v].is_empty()).collect();
        let r = Skin { bones: Vec::new(), ref_pos: weighted.iter().map(|&v| pos[v]).collect(), ref_w: Vec::new() };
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
        // a jacket or coat reaches over the hips (not around the thighs)
        let hem = if (top == "jacket" || top == "coat") && !c.contains("thigh") { waist - 0.11 } else { waist - 0.05 };
        // an open jacket or coat shows a shirt up to a collar around the neck
        let open_neck = (top == "jacket" || top == "coat") && pos[v].y - neck.y < 0.03;
        // a high collar closes the neckline
        let high = spec.collar.is_some() && pos[v].y - neck.y < 0.03;
        let torso = !limb && pos[v].y > hem && (!collar(v) || open_neck || high);
        match top {
            "tank" => torso || (!limb && pos[v].y > waist && strap(v)),
            // a crop top ends under the ribs and leaves the midriff bare
            "crop" => (torso && pos[v].y > waist + 0.09) || (!limb && pos[v].y > waist && strap(v)),
            "longsleeve" | "shirt" | "jacket" | "coat" => torso || c == "upperarm" || (c == "lowerarm" && t < 0.93),
            _ => torso || (c == "upperarm" && t < 0.5),
        }
    };
    // a boot shaft reaches half up the calf (trousers are tucked in), a shoe covers the ankle
    let shaft = if spec.shoes == "boot" { 0.5 } else { 0.9 };
    let in_bottom = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        let hips = is(v, &["pelvis", "spine_01", "spine_02"]) && pos[v].y < waist + 0.03;
        match bottom {
            "shorts" => hips || (c == "thigh" && t < 0.6),
            "skirt" | "longskirt" | "gown" => hips || (c == "thigh" && t < 0.25),
            _ => hips || c == "thigh" || (c == "calf" && t < shaft),
        }
    };
    let in_shoe = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        c == "foot" || c == "ball" || (c == "calf" && t >= shaft)
    };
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
    // the face of a photo on the front of the head: its own piece with the photo texture
    let mut face_tex = None;
    let mut face_f: Vec<&[(u16, u16); 4]> = Vec::new();
    let mut face_fr = None;
    if let Some((path, pts)) = &spec.face {
        match face::FacePhoto::load(&dir.join(path), *pts) {
            Ok(ph) => {
                let ecs: Vec<V3> = [G_EYE_L, G_EYE_R]
                    .iter()
                    .map(|&g| {
                        let vs: Vec<u16> = face_list(g).flat_map(&corners).map(|x| x.0).collect();
                        mean(&pos, &vs)
                    })
                    .collect();
                let up = v3(0.0, 1.0, 0.0);
                let fr =
                    face::Frame { c: eye_c, right: up.cross(fwd), up, fwd, ipd: (ecs[0] - ecs[1]).len().max(0.01) };
                let on_face = |v: usize| (class[v].0 == "head" || class[v].0.contains("jaw")) && fr.inside(pos[v]);
                (face_f, body) = body.into_iter().partition(|c| all(c, &on_face));
                face_tex = Some((256, face::texture(&ph, spec.skin, 256)));
                face_fr = Some(fr);
            }
            Err(e) => warns.push(format!("face photo \"{path}\": {e} - face ignored")),
        }
    }
    pieces.push(Piece {
        pattern: None,
        what: "skin",
        color: spec.skin,
        rough: 0.55,
        double_sided: false,
        mesh: make_mesh(a, &pos, &nrm, &body, 0.0),
    });
    if let Some(fr) = face_fr {
        let mut m = make_mesh(a, &pos, &nrm, &face_f, 0.0);
        m.uv = m.pos.iter().map(|&p| fr.uv(p)).collect();
        pieces.push(Piece { pattern: None, what: "face", color: [1.0; 3], rough: 0.55, double_sided: false, mesh: m });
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
    drape(&mut cp, &tf, chest, fwd, side);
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
                let w = 0.10 * ((d.y + 0.28) / 0.28).clamp(0.0, 1.0);
                if d.y > -0.28 { d.dot(side).abs() - w } else { 1.0 }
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
        if suit {
            // lapels: a raised band along the V, a shade darker so the fold reads
            let band = |q: V3| {
                let d = q - neck;
                if d.y < -0.25 { -1.0 } else { vline(q) * (0.035 - vline(q)) }
            };
            let (lapel, _) = clip_mesh(&make_mesh(a, &cp, &cn, &tf, off_top + 0.006), &band);
            let lc = [top_col[0] * 0.7, top_col[1] * 0.7, top_col[2] * 0.7];
            pieces.push(Piece { pattern: None, what: "lapel", color: lc, rough: 0.7, double_sided: true, mesh: lapel });
        }
        let (_, shirt) = clip_mesh(&make_mesh(a, &cp, &cn, &tf, 0.006), &vline);
        let tline = |q: V3| {
            let d = q - neck;
            let w = if d.y > -0.05 { 0.016 + (d.y + 0.05) * 0.1 } else { 0.011 + 0.008 * ((-0.05 - d.y) / 0.25) };
            d.dot(side).abs() - w
        };
        match spec.tie {
            Some(tc) => {
                let (shirt, _) = clip_mesh(&shirt, &tline);
                pieces.push(Piece {
                    pattern: None,
                    what: "inner",
                    color: spec.inner_col,
                    rough: 0.8,
                    double_sided: true,
                    mesh: shirt,
                });
                let (_, tie) = clip_mesh(&make_mesh(a, &cp, &cn, &tf, 0.009), &|q| vline(q).max(tline(q)));
                pieces.push(Piece { pattern: None, what: "tie", color: tc, rough: 0.6, double_sided: true, mesh: tie });
            }
            None => pieces.push(Piece {
                pattern: None,
                what: "inner",
                color: spec.inner_col,
                rough: 0.8,
                double_sided: true,
                mesh: shirt,
            }),
        }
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
    let bf = pick(&bi_);
    let bottom_col = if top == "dress" { top_col } else { spec.bottom_col };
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
        loosen(&mut cp, &bv, &legs, mid, side, k0, k1);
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
        "longskirt" => Some(("skirt", bottom_col, waist - 0.02, 0.09, 0.08, 1.2)),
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
        let mut m = lathe(&pos, &trunk, y0, y1, flare, pw, fwd, side);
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
        pieces.push(Piece { pattern: None, what, color: col, rough: 0.85, double_sided: true, mesh: m });
    }
    // trims: a stand collar, sleeve cuffs, a belt
    let widen = |mut m: Mesh, by: f32| {
        let c = m.pos.iter().fold(V3::ZERO, |s, q| s + *q) / m.pos.len().max(1) as f32;
        for q in m.pos.iter_mut() {
            let d = v3(q.x - c.x, 0.0, q.z - c.z);
            *q += d.norm() * by;
        }
        m
    };
    if let Some(cc) = spec.collar {
        let nv: Vec<usize> = body_verts.iter().copied().filter(|&v| class[v].0 == "neck_01").collect();
        let m = lathe(&pos, &nv, neck.y + 0.055, neck.y - 0.01, 0.0, 1.0, fwd, side);
        pieces.push(Piece {
            pattern: None,
            what: "collar",
            color: cc,
            rough: 0.7,
            double_sided: true,
            mesh: widen(m, -0.004),
        });
    }
    if let Some(bc) = spec.belt {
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
        let zone = |q: V3| {
            arms.iter()
                .map(|&(h, t)| {
                    let d = t - h;
                    let u = ((q - h).dot(d) / d.dot(d).max(1e-9)).clamp(0.0, 1.0);
                    if (q - (h + d * u)).len() < 0.09 { u - 0.8 } else { -1.0 }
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
            color: bottom_col,
            rough: 0.85,
            double_sided: true,
            mesh: make_mesh(a, &pos, &sn, &sk, 0.006),
        });
    }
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
            let calf: Vec<V3> = (0..nv).filter(|&v| mine(v) && leg(v)).map(|v| pos[v]).collect();
            if calf.len() > 8 {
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
    // hair
    let rel = |v: usize| {
        let d = pos[v] - eye_c;
        (d.y, d.dot(fwd), d.dot(side))
    };
    // the hairline arches up over the middle of the forehead (a flat line reads as a fringe)
    let line = |x: f32| 0.05 + 0.028 * (1.0 - (x / 0.06).powi(2)).max(0.0);
    let headish = |v: usize| class[v].0 == "head" || class[v].0.contains("jaw") || class[v].0 == "neck_01";
    if spec.hair != "bald" {
        // a cap cut from the scalp: above the brows at the front, lower at the sides and back
        let scalp = |v: usize| {
            let (y, z, x) = rel(v);
            // the low back stays clear of the ears (it read as headphones)
            let ear = x.abs() > 0.062 && y < 0.03 && z > -0.075;
            class[v].0 == "head" && (y > line(x) || (y > 0.015 && z < 0.0) || (y > -0.04 && z < -0.035 && !ear))
        };
        let cap: Vec<&[(u16, u16); 4]> = face_list(G_BODY).filter(|c| all(c, &scalp)).collect();
        let mut m = if spec.hair == "curly" {
            // a soft volume covered with curls
            let (cp, _) = cloth(&pos, &cap, 6);
            let cn = vertex_normals(&cp, cap.iter().copied());
            let mut shell = make_mesh(a, &cp, &cn, &cap, 0.024);
            let c = hair::curls(&shell, 0.017);
            shell.append(&c);
            shell
        } else if matches!(spec.hair.as_str(), "ponytail" | "braid") {
            // pulled back tight
            make_mesh(a, &pos, &nrm, &cap, 0.004)
        } else if spec.hair == "short" {
            // volume on top, close at the nape and over the ears
            let mut hp = pos.clone();
            for c in &cap {
                for &(v, _) in c.iter().filter(|x| x.0 != 0xFFFF) {
                    let v = v as usize;
                    let t = 0.005 + 0.018 * ((rel(v).0 - 0.02) / 0.09).clamp(0.0, 1.0);
                    hp[v] = pos[v] + nrm[v] * t;
                }
            }
            let (hp, hn) = cloth(&hp, &cap, 3);
            make_mesh(a, &hp, &hn, &cap, 0.0)
        } else {
            make_mesh(a, &pos, &nrm, &cap, 0.007)
        };
        if matches!(spec.hair.as_str(), "long" | "shoulder" | "ponytail" | "braid") {
            // hair that hangs rests on the head, the neck, the back and the clothes on them
            let hv: Vec<usize> = body_verts.iter().copied().filter(|&v| class[v].0 == "head").collect();
            let hc = hv.iter().fold(V3::ZERO, |s, &v| s + pos[v]) / hv.len().max(1) as f32;
            let crown = hv.iter().map(|&v| pos[v].y).fold(eye_c.y, f32::max);
            let hf = hair::HeadFrame { c: v3(hc.x, eye_c.y, hc.z), fwd, side, crown, neck: neck.y };
            let near = |p: V3| {
                let d = p - hf.c;
                let h = d - v3(0.0, d.y, 0.0);
                h.len() < 0.17 && p.y < crown + 0.01
            };
            let arm = |v: usize| {
                let c = &class[v].0;
                ["arm", "hand", "thumb", "index", "middle", "ring", "pinky"].iter().any(|k| c.contains(k))
            };
            let mut pts: Vec<V3> =
                body_verts.iter().copied().filter(|&v| !arm(v) && near(pos[v])).map(|v| pos[v]).collect();
            for p in pieces.iter().filter(|p| !matches!(p.what, "skin" | "face" | "eye" | "iris" | "pupil")) {
                pts.extend(p.mesh.pos.iter().copied().filter(|&q| near(q)));
            }
            let rad = hair::Radial::new(&pts, &hf, neck.y - 0.5);
            match spec.hair.as_str() {
                "long" => m.append(&hair::curtain(&rad, &hf, neck.y - 0.46)),
                "shoulder" => m.append(&hair::curtain(&rad, &hf, neck.y - 0.07)),
                h => m.append(&hair::tail(&rad, &hf, h == "braid")),
            }
        }
        if spec.hair == "bun" {
            m.append(&bun(&pos, &head, &bi, s, fwd));
        }
        pieces.push(Piece {
            pattern: None,
            what: "hair",
            color: spec.hair_col,
            rough: 0.7,
            double_sided: true,
            mesh: m,
        });
    }
    // beard: cheeks below the cheekbones, moustache and chin; the lips stay free
    if spec.beard != "none" {
        let low = if spec.beard == "full" { -0.165 } else { -0.13 };
        let zone = |v: usize| {
            let (y, z, x) = rel(v);
            headish(v) && z > -0.06 && x.abs() < 0.09 && y < -0.02 && y > low - 0.03
        };
        let bf: Vec<&[(u16, u16); 4]> = face_list(G_BODY).filter(|c| all(c, &zone)).collect();
        let (off, it) = match spec.beard.as_str() {
            "stubble" => (0.0015, 0),
            "short" => (0.005, 2),
            _ => (0.011, 5),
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
        let (beard, _) = clip_mesh(&make_mesh(a, &bp, &bn, &bf, off), &edge);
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
        let hole = if spec.glasses == "sun" { 0.0 } else { 0.8 };
        let mut m = Mesh::default();
        let mid = (ecs[0] + ecs[1]) * 0.5 + fwd * 0.022 + up * 0.004;
        for &c in &ecs {
            let lc = c + fwd * 0.022;
            m.append(&lens(lc, 0.025, 0.019, hole, side, up, fwd));
            let out = if (c - mid).dot(side) > 0.0 { side } else { side * -1.0 };
            m.append(&strip(lc + out * 0.025, c + out * 0.035 - fwd * 0.07, up, 0.004, out));
        }
        m.append(&strip(mid - side * 0.012, mid + side * 0.012, up, 0.004, fwd));
        pieces.push(Piece {
            pattern: None,
            what: "glasses",
            color: spec.glasses_col,
            rough: 0.2,
            double_sided: true,
            mesh: m,
        });
    }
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
                "skin" | "face" | "eye" | "iris" | "pupil" | "glasses" | "beard" => {}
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
            let f = wear::BagFrame { fwd, side, hip: hip.y, waist, chest: chest.y, neck };
            let (body, strap) = wear::bag(&on_body, &f, &axis);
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
    // eyes: sclera, iris, pupil by the angle from the view direction
    let mut eye = [Vec::new(), Vec::new(), Vec::new()];
    for g in [G_EYE_L, G_EYE_R] {
        let fl: Vec<&[(u16, u16); 4]> = face_list(g).collect();
        let vs: Vec<u16> = fl.iter().flat_map(|c| corners(c)).map(|x| x.0).collect();
        let c = mean(&pos, &vs);
        for f in fl {
            let cs = corners(f);
            let m = cs.iter().fold(V3::ZERO, |s, x| s + pos[x.0 as usize]) / cs.len() as f32;
            let k = (m - c).norm().dot(fwd);
            eye[if k > 0.975 {
                2
            } else if k > 0.86 {
                1
            } else {
                0
            }]
            .push(f);
        }
    }
    let en = vertex_normals(&pos, a.faces.iter().filter(|(g, _)| *g == G_EYE_L || *g == G_EYE_R).map(|(_, c)| c));
    for (k, (what, col)) in
        [("eye", [0.92, 0.9, 0.86]), ("iris", spec.eyes_col), ("pupil", [0.02, 0.02, 0.02])].into_iter().enumerate()
    {
        pieces.push(Piece {
            pattern: None,
            what,
            color: col,
            rough: 0.15,
            double_sided: false,
            mesh: make_mesh(a, &pos, &en, &eye[k], 0.0),
        });
    }
    pieces.retain(|p| !p.mesh.idx.is_empty());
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
    let mut skin = Skin { bones, ref_pos, ref_w };
    if let Some(hb) = skin.bones.iter().position(|b| b.name == "Head") {
        for p in pieces.iter().filter(|p| matches!(p.what, "eye" | "iris" | "pupil" | "glasses")) {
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
    // 10. game budget
    if let Some(budget) = budget {
        // small parts stay as they are; the big ones share what is left (a few passes, because
        // the decimator stops early on thin parts)
        for _ in 0..4 {
            let total: usize = pieces.iter().map(|p| p.mesh.tri_count()).sum();
            if total <= budget {
                break;
            }
            let small: usize = pieces.iter().map(|p| p.mesh.tri_count()).filter(|&n| n <= 200).sum();
            let keep = (budget.saturating_sub(small) as f32 / (total - small).max(1) as f32).clamp(0.05, 1.0);
            for p in pieces.iter_mut() {
                let n = p.mesh.tri_count();
                if n > 200 {
                    p.mesh = decimate_mesh(&p.mesh, ((n as f32 * keep * 0.97) as usize).max(60));
                }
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
            "top" | "coat" => top_p,
            "bottom" | "skirt" | "gown" => bottom_p,
            _ => None,
        };
        if p.pattern.is_some() {
            metric_uv(&mut p.mesh);
        }
    }
    for p in &pieces {
        if p.mesh.pos.iter().any(|q| !q.x.is_finite() || !q.y.is_finite() || !q.z.is_finite()) {
            return Err(format!("human: {} has broken vertices", p.what));
        }
    }
    Ok(Person { pieces, face_tex, skin, height })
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
    let s = Skin { bones: Vec::new(), ref_pos: refs.to_vec(), ref_w: w };
    // indices above u16 range are not needed here: the base has < 65536 vertices
    s.weights_for(pts).iter().map(|w| w[0].0 as usize).collect()
}

fn make_mesh(a: &Asset, pos: &[V3], nrm: &[V3], faces: &[&[(u16, u16); 4]], off: f32) -> Mesh {
    let mut m = Mesh::default();
    let mut map: std::collections::HashMap<(u16, u16), u32> = std::collections::HashMap::new();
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
    let mut count = std::collections::HashMap::new();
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
