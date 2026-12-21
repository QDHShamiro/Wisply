//! Parametric people. The base is the CC0 MakeHuman hm08 mesh (packed into `human.bin` by
//! tools/human_pack.py): macro targets (sex, age, muscle, weight, height, proportions, ethnic mix)
//! are mixed with piecewise-linear weights, regional targets come in as `morph` lines. The 53-bone
//! game rig is fitted from the joint cubes, the arms are posed (T-pose by default), clothes are cut
//! from the body by bone region (a person is never built bare) and the bones get Unity-Humanoid
//! names. `game` quality is decimated to a triangle budget.

use crate::math::{v3, V3};
use crate::mesh::{Mesh, Raw};
use std::path::PathBuf;
use std::sync::OnceLock;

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
const G_HAIR: u8 = 3;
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
    pub bottom: String,
    pub bottom_col: [f32; 3],
    pub shoes_col: [f32; 3],
    pub eyes_col: [f32; 3],
    /// arm angle below horizontal in degrees (0 = T-pose, 80 = hanging)
    pub arms: f32,
    /// leg spread in degrees per leg (0 = as modelled)
    pub legs: f32,
    pub morphs: Vec<(String, f32)>,
    pub at: V3,
    pub turn: f32,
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
            bottom: "pants".into(),
            bottom_col: [0.18, 0.2, 0.25],
            shoes_col: [0.13, 0.13, 0.13],
            eyes_col: [0.35, 0.27, 0.19],
            arms: 0.0,
            legs: 0.0,
            morphs: Vec::new(),
            at: V3::ZERO,
            turn: 0.0,
        }
    }
}

pub const HAIRS: &[&str] = &["short", "long", "bun", "bald"];
pub const TOPS: &[&str] = &["tshirt", "longsleeve", "tank", "dress", "shirt", "jacket"];
pub const BOTTOMS: &[&str] = &["pants", "shorts", "skirt"];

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
    pub color: [f32; 3],
    pub rough: f32,
    pub double_sided: bool,
    pub mesh: Mesh,
}

pub struct Person {
    pub pieces: Vec<Piece>,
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
    let collar = |v: usize| {
        let d = pos[v] - neck;
        let zf = (d.dot(fwd) / 0.08).clamp(0.0, 1.0);
        d.y > -0.015 - 0.045 * zf && v3(d.x, 0.0, d.z).len() < 0.11
    };
    let top = spec.top.as_str();
    let bottom = spec.bottom.as_str();
    let in_top = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        let limb = c.contains("arm") || c == "hand" || c.contains("thumb") || c.contains("index") || c.contains("middle")
            || c.contains("ring") || c.contains("pinky") || c == "head" || c.contains("eye") || c.contains("jaw");
        let torso = !limb && pos[v].y > waist - 0.05 && !collar(v);
        match top {
            "tank" => torso,
            "longsleeve" | "shirt" | "jacket" => torso || c == "upperarm" || (c == "lowerarm" && t < 0.93),
            _ => torso || (c == "upperarm" && t < 0.5),
        }
    };
    let in_bottom = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        let hips = is(v, &["pelvis", "spine_01", "spine_02"]) && pos[v].y < waist + 0.03;
        match bottom {
            "shorts" => hips || (c == "thigh" && t < 0.6),
            "skirt" => hips || (c == "thigh" && t < 0.25),
            _ => hips || c == "thigh" || (c == "calf" && t < 0.9),
        }
    };
    let in_shoe = |v: usize| -> bool {
        let (c, t) = (&class[v].0, class[v].1);
        c == "foot" || c == "ball" || (c == "calf" && t >= 0.9)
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
    let body: Vec<&[(u16, u16); 4]> = (0..bodyf.len()).filter(|&i| !used[i]).map(|i| bodyf[i]).collect();
    pieces.push(Piece { what: "skin", color: spec.skin, rough: 0.55, double_sided: false, mesh: make_mesh(a, &pos, &nrm, &body, 0.0) });
    let pick = |ix: &[usize]| -> Vec<&[(u16, u16); 4]> { ix.iter().map(|&i| bodyf[i]).collect() };
    let top_col = spec.top_col;
    let tf = pick(&ti);
    let off_top = if top == "jacket" { 0.016 } else { 0.007 };
    pieces.push(Piece { what: "top", color: top_col, rough: 0.85, double_sided: true, mesh: make_mesh(a, &pos, &nrm, &tf, off_top) });
    let bf = pick(&bi_);
    let bottom_col = if top == "dress" { top_col } else { spec.bottom_col };
    pieces.push(Piece { what: "bottom", color: bottom_col, rough: 0.85, double_sided: true, mesh: make_mesh(a, &pos, &nrm, &bf, 0.004) });
    if bottom == "skirt" || top == "dress" {
        let sk: Vec<&[(u16, u16); 4]> =
            face_list(G_SKIRT).filter(|c| corners(c).iter().all(|x| pos[x.0 as usize].y > knee + 0.03)).collect();
        let sn = vertex_normals(&pos, sk.iter().copied());
        pieces.push(Piece { what: "skirt", color: bottom_col, rough: 0.85, double_sided: true, mesh: make_mesh(a, &pos, &sn, &sk, 0.006) });
    }
    let sf = pick(&si);
    pieces.push(Piece { what: "shoes", color: spec.shoes_col, rough: 0.6, double_sided: true, mesh: make_mesh(a, &pos, &nrm, &sf, 0.009) });
    // hair
    if spec.hair != "bald" {
        // a cap cut from the scalp: above the brows at the front, lower at the sides and back
        let rel = |v: usize| {
            let d = pos[v] - eye_c;
            (d.y, d.dot(fwd), d.dot(side))
        };
        let scalp = |v: usize| {
            let (y, z, _) = rel(v);
            class[v].0 == "head" && (y > 0.05 || (y > 0.015 && z < 0.0) || (y > -0.04 && z < -0.035))
        };
        let cap: Vec<&[(u16, u16); 4]> = face_list(G_BODY).filter(|c| all(c, &scalp)).collect();
        let mut m = make_mesh(a, &pos, &nrm, &cap, 0.007);
        match spec.hair.as_str() {
            "long" => {
                // the long-hair helper without the strands that hang over the face and chest
                let keep = |v: usize| {
                    let (y, z, x) = rel(v);
                    !(z > -0.02 && x.abs() < 0.075 && y < 0.04) && !(z > 0.0 && y < -0.08)
                };
                let hf: Vec<&[(u16, u16); 4]> = face_list(G_HAIR).filter(|c| all(c, &keep)).collect();
                let hn = vertex_normals(&pos, hf.iter().copied());
                m.append(&make_mesh(a, &pos, &hn, &hf, 0.004));
            }
            "bun" => m.append(&bun(&pos, &head, &bi, s, fwd)),
            _ => {}
        }
        pieces.push(Piece { what: "hair", color: spec.hair_col, rough: 0.7, double_sided: true, mesh: m });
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
            eye[if k > 0.975 { 2 } else if k > 0.86 { 1 } else { 0 }].push(f);
        }
    }
    let en = vertex_normals(&pos, a.faces.iter().filter(|(g, _)| *g == G_EYE_L || *g == G_EYE_R).map(|(_, c)| c));
    for (k, (what, col)) in [("eye", [0.92, 0.9, 0.86]), ("iris", spec.eyes_col), ("pupil", [0.02, 0.02, 0.02])].into_iter().enumerate() {
        pieces.push(Piece { what, color: col, rough: 0.15, double_sided: false, mesh: make_mesh(a, &pos, &en, &eye[k], 0.0) });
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
        for p in pieces.iter().filter(|p| matches!(p.what, "eye" | "iris" | "pupil")) {
            for q in &p.mesh.pos {
                skin.ref_pos.push(*q);
                skin.ref_w.push([(hb as u16, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
            }
        }
    }
    // 10. game budget
    if let Some(budget) = budget {
        let total: usize = pieces.iter().map(|p| p.mesh.tri_count()).sum();
        if total > budget {
            let keep = budget as f32 / total as f32;
            for p in pieces.iter_mut() {
                let n = p.mesh.tri_count();
                if n > 200 {
                    p.mesh = decimate_mesh(&p.mesh, ((n as f32 * keep) as usize).max(60));
                }
            }
        }
    }
    let height = (hi - lo) * s;
    for p in &pieces {
        if p.mesh.pos.iter().any(|q| !q.x.is_finite() || !q.y.is_finite() || !q.z.is_finite()) {
            return Err(format!("human: {} has broken vertices", p.what));
        }
    }
    Ok(Person { pieces, skin, height })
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

fn vertex_normals<'a>(pos: &[V3], faces: impl Iterator<Item = &'a [(u16, u16); 4]>) -> Vec<V3> {
    let mut n = vec![V3::ZERO; pos.len()];
    for c in faces {
        let vs: Vec<usize> = c.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0 as usize).collect();
        for k in 1..vs.len() - 1 {
            let f = (pos[vs[k]] - pos[vs[0]]).cross(pos[vs[k + 1]] - pos[vs[0]]);
            for &v in &[vs[0], vs[k], vs[k + 1]] {
                n[v] += f;
            }
        }
    }
    n.iter().map(|x| if x.len() > 1e-12 { x.norm() } else { v3(0.0, 1.0, 0.0) }).collect()
}

/// Triangulated mesh of the faces, vertices split by uv, pushed out by `off` along the normals.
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

/// A bun on the back of the head.
fn bun(_pos: &[V3], head: &[V3], bi: &dyn Fn(&str) -> Option<usize>, _s: f32, fwd: V3) -> Mesh {
    let Some(h) = bi("head") else { return Mesh::default() };
    let c = head[h] + v3(0.0, 0.12, 0.0) - fwd * 0.09;
    let r = 0.045;
    let (nu, nv) = (12, 8);
    let mut m = Mesh::default();
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * i as f32 / nu as f32;
            let d = v3(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            m.pos.push(c + d * r);
            m.nrm.push(d);
            m.uv.push([i as f32 / nu as f32, j as f32 / nv as f32]);
        }
    }
    let w = (nu + 1) as u32;
    for j in 0..nv as u32 {
        for i in 0..nu as u32 {
            let a = j * w + i;
            m.idx.extend_from_slice(&[a, a + 1, a + w, a + 1, a + w + 1, a + w]);
        }
    }
    m
}

/// Quadric decimation of a uv-mapped mesh to about `target` triangles. Open borders and uv seams
/// stay where they are; seam corners pick the uv of their own side.
pub fn decimate_mesh(m: &Mesh, target: usize) -> Mesh {
    if m.tri_count() <= target {
        return m.clone();
    }
    // weld by position
    let mut wid = Vec::with_capacity(m.pos.len());
    let mut welded: Vec<V3> = Vec::new();
    let mut corners: Vec<Vec<u32>> = Vec::new();
    let mut seen: std::collections::HashMap<(i64, i64, i64), u32> = std::collections::HashMap::new();
    for (i, p) in m.pos.iter().enumerate() {
        let k = ((p.x as f64 * 1e6) as i64, (p.y as f64 * 1e6) as i64, (p.z as f64 * 1e6) as i64);
        let w = *seen.entry(k).or_insert_with(|| {
            welded.push(*p);
            corners.push(Vec::new());
            welded.len() as u32 - 1
        });
        corners[w as usize].push(i as u32);
        wid.push(w);
    }
    let tri: Vec<[u32; 3]> = m.idx.chunks_exact(3).map(|c| [wid[c[0] as usize], wid[c[1] as usize], wid[c[2] as usize]]).collect();
    // lock borders and seams
    let mut locked: Vec<bool> = corners.iter().map(|c| c.len() > 1).collect();
    let mut edges: std::collections::HashMap<(u32, u32), i32> = std::collections::HashMap::new();
    for t in &tri {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    for ((a, b), n) in edges {
        if n != 2 {
            locked[a as usize] = true;
            locked[b as usize] = true;
        }
    }
    let raw = Raw { pos: welded, tri };
    let run = |eps: f32| {
        let mut r = raw.clone();
        let keep = crate::sdf::decimate_locked(&mut r, eps, &locked);
        (r, keep)
    };
    let (mut lo, mut hi) = (1e-5f32, 0.05f32);
    let mut best = run(hi);
    for _ in 0..14 {
        let mid = (lo * hi).sqrt();
        let r = run(mid);
        if r.0.tri.len() > target {
            lo = mid;
        } else {
            hi = mid;
            best = r;
        }
        if hi / lo < 1.08 {
            break;
        }
    }
    let (r, keep) = best;
    // rebuild with uvs: a seam corner takes the source vertex whose uv is nearest the face's others
    let mut out = Mesh::default();
    let mut map: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut fn_acc = vec![V3::ZERO; r.pos.len()];
    for t in &r.tri {
        let f = (r.pos[t[1] as usize] - r.pos[t[0] as usize]).cross(r.pos[t[2] as usize] - r.pos[t[0] as usize]);
        for &v in t {
            fn_acc[v as usize] += f;
        }
    }
    for t in &r.tri {
        let srcs: Vec<&Vec<u32>> = t.iter().map(|&v| &corners[keep[v as usize] as usize]).collect();
        let single: Vec<[f32; 2]> = srcs.iter().filter(|c| c.len() == 1).map(|c| m.uv[c[0] as usize]).collect();
        let refuv = if single.is_empty() {
            m.uv[srcs[0][0] as usize]
        } else {
            let n = single.len() as f32;
            [single.iter().map(|u| u[0]).sum::<f32>() / n, single.iter().map(|u| u[1]).sum::<f32>() / n]
        };
        for (k, &v) in t.iter().enumerate() {
            let c = srcs[k];
            let src = *c
                .iter()
                .min_by(|&&x, &&y| {
                    let d = |i: u32| {
                        let u = m.uv[i as usize];
                        (u[0] - refuv[0]).powi(2) + (u[1] - refuv[1]).powi(2)
                    };
                    d(x).total_cmp(&d(y))
                })
                .unwrap_or(&c[0]);
            let id = *map.entry(src).or_insert_with(|| {
                out.pos.push(r.pos[v as usize]);
                let n = fn_acc[v as usize];
                out.nrm.push(if n.len() > 1e-12 { n.norm() } else { m.nrm[src as usize] });
                out.uv.push(m.uv[src as usize]);
                out.pos.len() as u32 - 1
            });
            out.idx.push(id);
        }
    }
    out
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
            assert!(lo > -0.01 && hi < h + 0.01);
            for need in ["top", "bottom", "shoes", "hair"] {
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
        let limbs = obj.children("Model").filter(|n| matches!(n.props.get(2), Some(crate::export::fbx::Prop::Str(s)) if s == b"LimbNode")).count();
        assert_eq!(limbs, 53);
        assert!(obj.children("Deformer").count() > 40);
        assert_eq!(obj.children("Pose").count(), 1);
    }
}
