//! Reading other people's meshes (`mesh "crate.glb"` shape, `wisply-forge doctor`): GLB and OBJ
//! into triangle soups with their node transforms applied, plus the checks of `doctor`.

use crate::export::json::{self, J};
use crate::math::{V3, v3};
use crate::mesh::Raw;
use std::path::Path;

/// One mesh of a file, in file (world) coordinates.
#[derive(Clone, Debug, Default)]
pub struct ImpMesh {
    pub name: String,
    pub raw: Raw,
    pub has_nrm: bool,
    pub has_uv: bool,
    pub mat: Option<usize>,
    /// node scale had a negative or very uneven axis
    pub odd_scale: bool,
    /// vertices equal to another one in position, normal and UV (useless splits)
    pub dups: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ImpFile {
    pub meshes: Vec<ImpMesh>,
    pub mats: Vec<String>,
    /// materials that point to a texture/image that is missing
    pub missing_tex: Vec<String>,
    /// primitives without a material
    pub no_mat: usize,
}

pub fn read_file(path: &Path) -> Result<ImpFile, String> {
    let b = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("glb") => read_glb(&b),
        Some("obj") => Ok(read_obj(&String::from_utf8_lossy(&b))),
        _ => Err("only .glb and .obj can be read".into()),
    }
}

fn u32le(b: &[u8], o: usize) -> Result<u32, String> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| "truncated".to_string())
}

fn num(j: &J, k: &str) -> usize {
    j.get(k).map(|x| x.num()).unwrap_or(0.0) as usize
}

/// Read accessor `i` as rows of `n` floats (positions) or as indices (n = 1, any int type).
fn accessor(j: &J, bin: &[u8], i: usize) -> Result<Vec<f32>, String> {
    let a = j.get("accessors").map(|v| v.arr()).unwrap_or(&[]).get(i).ok_or("bad accessor")?;
    let count = num(a, "count");
    let comps = match a.get("type").map(|t| t.str()) {
        Some("VEC3") => 3,
        Some("VEC2") => 2,
        Some("VEC4") => 4,
        _ => 1,
    };
    let ct = num(a, "componentType");
    let size = match ct {
        5126 | 5125 => 4,
        5123 | 5122 => 2,
        _ => 1,
    };
    let Some(view) = a.get("bufferView").map(|v| v.num() as usize) else {
        return Ok(vec![0.0; count * comps]);
    };
    let v = j.get("bufferViews").map(|v| v.arr()).unwrap_or(&[]).get(view).ok_or("bad bufferView")?;
    let stride = num(v, "byteStride").max(comps * size);
    let base = num(v, "byteOffset") + num(a, "byteOffset");
    let mut out = Vec::with_capacity(count * comps);
    for e in 0..count {
        for c in 0..comps {
            let o = base + e * stride + c * size;
            let s = bin.get(o..o + size).ok_or("accessor outside the buffer")?;
            out.push(match ct {
                5126 => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                5125 => u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32,
                5123 => u16::from_le_bytes([s[0], s[1]]) as f32,
                5122 => i16::from_le_bytes([s[0], s[1]]) as f32,
                _ => s[0] as f32,
            });
        }
    }
    Ok(out)
}

type M4 = [[f32; 4]; 4];

fn node_matrix(n: &J) -> M4 {
    let m = n.get("matrix").map(|m| m.arr()).unwrap_or(&[]);
    if m.len() == 16 {
        let mut r = [[0.0; 4]; 4];
        for (c, col) in m.chunks(4).enumerate() {
            for (rr, v) in col.iter().enumerate() {
                r[rr][c] = v.num() as f32;
            }
        }
        return r;
    }
    let g = |k: &str, d: &[f32]| -> Vec<f32> {
        n.get(k)
            .map(|v| v.arr().iter().map(|x| x.num() as f32).collect())
            .filter(|v: &Vec<f32>| v.len() == d.len())
            .unwrap_or(d.to_vec())
    };
    let (t, q, s) = (g("translation", &[0.0; 3]), g("rotation", &[0.0, 0.0, 0.0, 1.0]), g("scale", &[1.0; 3]));
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut m = [[0.0; 4]; 4];
    for i in 0..3 {
        for k in 0..3 {
            m[i][k] = r[i][k] * s[k];
        }
        m[i][3] = t[i];
    }
    m[3][3] = 1.0;
    m
}

fn mul(a: &M4, b: &M4) -> M4 {
    let mut m = [[0.0; 4]; 4];
    for i in 0..4 {
        for k in 0..4 {
            m[i][k] = (0..4).map(|j| a[i][j] * b[j][k]).sum();
        }
    }
    m
}

pub fn read_glb(b: &[u8]) -> Result<ImpFile, String> {
    if b.get(0..4) != Some(b"glTF") {
        return Err("not a glTF binary (.glb)".into());
    }
    let jl = u32le(b, 12)? as usize;
    let js = std::str::from_utf8(b.get(20..20 + jl).ok_or("truncated json")?).map_err(|e| e.to_string())?;
    let j = json::parse(js)?;
    let bin: &[u8] = if 20 + jl + 8 <= b.len() {
        let bl = u32le(b, 20 + jl)? as usize;
        b.get(28 + jl..28 + jl + bl).ok_or("truncated bin")?
    } else {
        &[]
    };
    let arr = |k: &str| j.get(k).map(|v| v.arr()).unwrap_or(&[]);
    let mut f = ImpFile::default();
    let (images, textures) = (arr("images").len(), arr("textures"));
    for m in arr("materials") {
        f.mats.push(m.get("name").map(|n| n.str().to_string()).unwrap_or_default());
        let pbr = m.get("pbrMetallicRoughness");
        let refs = [
            pbr.and_then(|p| p.get("baseColorTexture")),
            pbr.and_then(|p| p.get("metallicRoughnessTexture")),
            m.get("normalTexture"),
            m.get("occlusionTexture"),
            m.get("emissiveTexture"),
        ];
        for t in refs.into_iter().flatten() {
            let ti = num(t, "index");
            let src = textures.get(ti).and_then(|t| t.get("source")).map(|s| s.num() as usize);
            if src.is_none_or(|s| s >= images) {
                f.missing_tex.push(f.mats.last().cloned().unwrap_or_default());
            }
        }
    }
    let nodes = arr("nodes");
    let meshes = arr("meshes");
    let scene = j.get("scene").map(|s| s.num() as usize).unwrap_or(0);
    let roots: Vec<usize> = arr("scenes")
        .get(scene)
        .and_then(|s| s.get("nodes"))
        .map(|n| n.arr().iter().map(|x| x.num() as usize).collect())
        .unwrap_or_else(|| (0..nodes.len()).collect());
    let ident: M4 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
    let mut stack: Vec<(usize, M4, usize)> = roots.into_iter().map(|r| (r, ident, 0)).collect();
    while let Some((ni, parent, depth)) = stack.pop() {
        let Some(n) = nodes.get(ni) else { continue };
        if depth > 64 {
            return Err("node tree too deep (loop?)".into());
        }
        let m = mul(&parent, &node_matrix(n));
        for c in n.get("children").map(|c| c.arr()).unwrap_or(&[]) {
            stack.push((c.num() as usize, m, depth + 1));
        }
        let Some(mi) = n.get("mesh").map(|x| x.num() as usize) else { continue };
        let Some(mesh) = meshes.get(mi) else { continue };
        let sx: Vec<f32> = (0..3).map(|c| v3(m[0][c], m[1][c], m[2][c]).len()).collect();
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        let odd =
            det < 0.0 || sx.iter().cloned().fold(0.0, f32::max) > 1.5 * sx.iter().cloned().fold(f32::MAX, f32::min);
        let name =
            n.get("name").or_else(|| mesh.get("name")).map(|s| s.str().to_string()).unwrap_or(format!("mesh{mi}"));
        for p in mesh.get("primitives").map(|p| p.arr()).unwrap_or(&[]) {
            if p.get("mode").is_some_and(|m| m.num() as u32 != 4) {
                continue;
            }
            let at = p.get("attributes");
            let Some(pi) = at.and_then(|a| a.get("POSITION")).map(|x| x.num() as usize) else { continue };
            let pos = accessor(&j, bin, pi)?;
            let mut raw = Raw {
                pos: pos
                    .chunks(3)
                    .map(|q| {
                        let (x, y, z) = (q[0], q[1], q[2]);
                        v3(
                            m[0][0] * x + m[0][1] * y + m[0][2] * z + m[0][3],
                            m[1][0] * x + m[1][1] * y + m[1][2] * z + m[1][3],
                            m[2][0] * x + m[2][1] * y + m[2][2] * z + m[2][3],
                        )
                    })
                    .collect(),
                tri: Vec::new(),
            };
            let idx: Vec<u32> = match p.get("indices") {
                Some(i) => accessor(&j, bin, i.num() as usize)?.into_iter().map(|v| v as u32).collect(),
                None => (0..raw.pos.len() as u32).collect(),
            };
            let np = raw.pos.len() as u32;
            raw.tri = idx.chunks_exact(3).filter(|t| t.iter().all(|&i| i < np)).map(|t| [t[0], t[1], t[2]]).collect();
            if det < 0.0 {
                raw.tri.iter_mut().for_each(|t| t.swap(1, 2));
            }
            let attr = |k: &str| -> Result<Vec<f32>, String> {
                match at.and_then(|a| a.get(k)) {
                    Some(i) => accessor(&j, bin, i.num() as usize),
                    None => Ok(Vec::new()),
                }
            };
            let (nrm, uv) = (attr("NORMAL")?, attr("TEXCOORD_0")?);
            let dups = count_dups(&raw.pos, |i| {
                let n = nrm.get(i * 3..i * 3 + 3).map(|n| [n[0], n[1], n[2]]).unwrap_or_default();
                let t = uv.get(i * 2..i * 2 + 2).map(|t| [t[0], t[1]]).unwrap_or_default();
                [n[0], n[1], n[2], t[0], t[1]]
            });
            let mat = p.get("material").map(|x| x.num() as usize);
            f.no_mat += usize::from(mat.is_none());
            f.meshes.push(ImpMesh {
                name: name.clone(),
                raw,
                has_nrm: at.and_then(|a| a.get("NORMAL")).is_some(),
                has_uv: at.and_then(|a| a.get("TEXCOORD_0")).is_some(),
                mat,
                odd_scale: odd,
                dups,
            });
        }
    }
    Ok(f)
}

/// Wavefront OBJ: `v`, `vn`, `vt`, `f` (polygons are fanned), `o`/`g` start a new mesh.
pub fn read_obj(s: &str) -> ImpFile {
    let mut f = ImpFile::default();
    let mut pos: Vec<V3> = Vec::new();
    let (mut any_n, mut any_t) = (false, false);
    let mut cur = ImpMesh { name: "obj".into(), ..Default::default() };
    let mut map: std::collections::HashMap<usize, u32> = Default::default();
    let flush =
        |cur: &mut ImpMesh, f: &mut ImpFile, map: &mut std::collections::HashMap<usize, u32>, n: bool, t: bool| {
            if !cur.raw.tri.is_empty() {
                cur.has_nrm = n;
                cur.has_uv = t;
                cur.dups = count_dups(&cur.raw.pos, |_| [0.0; 5]);
                f.meshes.push(std::mem::take(cur));
            }
            map.clear();
        };
    for line in s.lines() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("v") => {
                let v: Vec<f32> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                if v.len() == 3 {
                    pos.push(v3(v[0], v[1], v[2]));
                }
            }
            Some("vn") => any_n = true,
            Some("vt") => any_t = true,
            Some("o") | Some("g") => {
                flush(&mut cur, &mut f, &mut map, any_n, any_t);
                cur.name = w.next().unwrap_or("obj").to_string();
            }
            Some("f") => {
                let ids: Vec<u32> = w
                    .filter_map(|x| x.split('/').next()?.parse::<i64>().ok())
                    .filter_map(|i| {
                        let i = if i < 0 { pos.len() as i64 + i } else { i - 1 };
                        let i = usize::try_from(i).ok().filter(|&i| i < pos.len())?;
                        Some(*map.entry(i).or_insert_with(|| {
                            cur.raw.pos.push(pos[i]);
                            cur.raw.pos.len() as u32 - 1
                        }))
                    })
                    .collect();
                for k in 1..ids.len().saturating_sub(1) {
                    cur.raw.tri.push([ids[0], ids[k], ids[k + 1]]);
                }
            }
            _ => {}
        }
    }
    flush(&mut cur, &mut f, &mut map, any_n, any_t);
    f.no_mat = 0;
    f
}

/// Vertices whose position (1 µm) and extra attributes equal an earlier vertex.
fn count_dups(pos: &[V3], extra: impl Fn(usize) -> [f32; 5]) -> usize {
    let mut seen = std::collections::HashSet::new();
    let q = |v: f32, k: f32| (v * k).round() as i64;
    pos.iter()
        .enumerate()
        .filter(|(i, p)| {
            let e = extra(*i);
            let key = [
                q(p.x, 1e6),
                q(p.y, 1e6),
                q(p.z, 1e6),
                q(e[0], 1e3),
                q(e[1], 1e3),
                q(e[2], 1e3),
                q(e[3], 1e4),
                q(e[4], 1e4),
            ];
            !seen.insert(key)
        })
        .count()
}

/// Clean a mesh: drop NaN and zero-area triangles, weld duplicate points.
/// Returns (cleaned, dropped triangles, welded points).
pub fn clean(raw: &Raw) -> (Raw, usize, usize) {
    let ok = |p: V3| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
    let mut r = raw.clone();
    let n0 = r.tri.len();
    let size = r.bounds().size().max_elem().max(1e-6);
    r.tri.retain(|t| {
        let (a, b, c) = (r.pos[t[0] as usize], r.pos[t[1] as usize], r.pos[t[2] as usize]);
        ok(a) && ok(b) && ok(c) && (b - a).cross(c - a).len() > 1e-10 * size * size
    });
    let dropped = n0 - r.tri.len();
    // drop unused (and NaN) points
    let mut map = vec![u32::MAX; r.pos.len()];
    let mut pos = Vec::new();
    for t in r.tri.iter_mut() {
        for i in t.iter_mut() {
            if map[*i as usize] == u32::MAX {
                map[*i as usize] = pos.len() as u32;
                pos.push(r.pos[*i as usize]);
            }
            *i = map[*i as usize];
        }
    }
    r.pos = pos;
    let p0 = r.pos.len();
    r.weld();
    let welded = p0.saturating_sub(r.pos.len());
    (r, dropped, welded)
}

/// One finding of `doctor`.
#[derive(Clone, Debug)]
pub struct Finding {
    pub code: &'static str,
    pub msg: String,
    pub fixable: bool,
}

/// Check a file for what breaks it in Unity/Unreal/Godot.
pub fn doctor(f: &ImpFile) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut add = |code, msg: String, fixable| out.push(Finding { code, msg, fixable });
    if f.meshes.is_empty() {
        add("empty", "no triangle meshes in the file".into(), false);
        return out;
    }
    let mut all = Raw::default();
    for m in &f.meshes {
        all.append(&m.raw);
    }
    let finite: Vec<V3> =
        all.pos.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite()).collect();
    if finite.len() < all.pos.len() {
        add("nan", format!("{} points are NaN/infinite", all.pos.len() - finite.len()), true);
    }
    let bb = Raw { pos: finite, tri: vec![] }.bounds();
    let size = bb.size().max_elem();
    if size > 100.0 {
        add(
            "scale",
            format!("model is {size:.0} m big: probably centimetres or millimetres (Unity: 1 unit = 1 m)"),
            true,
        );
    } else if size < 0.02 {
        add("scale", format!("model is only {size:.4} m big: probably exported in kilometres or a wrong unit"), true);
    }
    for m in &f.meshes {
        let (c, dropped, _) = clean(&m.raw);
        let welded = m.dups;
        if dropped > 0 {
            add("degenerate", format!("{}: {dropped} zero-area or broken triangles", m.name), true);
        }
        // a few equal points are harmless; many mean the mesh was never welded
        if welded > 2.max(m.raw.pos.len() / 100) {
            add("duplicates", format!("{}: {welded} duplicate vertices (unwelded seams)", m.name), true);
        }
        let open = open_edges(&c);
        if open > 0 {
            let simple = fill_holes(&mut c.clone()) > 0;
            add(
                "open",
                format!("{}: {open} open or non-manifold edges (holes, light leaks, no MeshCollider)", m.name),
                simple,
            );
        }
        if c.tri.len() > 50_000 {
            add("tris", format!("{}: {} triangles (game budget per mesh ~15k)", m.name, c.tri.len()), false);
        }
        if !m.has_nrm {
            add("normals", format!("{}: no normals (shading is computed on import)", m.name), true);
        }
        if !m.has_uv {
            add("uv", format!("{}: no UVs (textures and lightmaps cannot be used)", m.name), true);
        }
        if m.odd_scale {
            add(
                "transform",
                format!("{}: negative or uneven node scale (flipped normals, odd colliders)", m.name),
                true,
            );
        }
        let zf = coplanar_overlaps(&c);
        if zf > 0 {
            add("zfight", format!("{}: {zf} triangles lie on top of others (z-fighting flicker)", m.name), true);
        }
    }
    if f.no_mat > 0 {
        add("material", format!("{} mesh parts without a material (show as pink/grey)", f.no_mat), true);
    }
    for m in &f.missing_tex {
        add("texture", format!("material '{m}' points to a missing texture"), false);
    }
    out
}

/// `doctor --fix`: one clean node per mesh (welded, no broken or doubled triangles, transforms
/// applied, metres, standing on y = 0, normals and UVs, a material per mesh). Returns the
/// model and what was changed.
pub fn fix(f: &ImpFile) -> (crate::pipeline::Model, Vec<String>) {
    use crate::pipeline::{Model, Node, Prim3};
    let mut done = Vec::new();
    let mut all = Raw::default();
    let mut parts = Vec::new();
    for m in &f.meshes {
        let (mut c, dropped, _) = clean(&m.raw);
        let n0 = c.tri.len();
        drop_twins(&mut c);
        if dropped + n0 - c.tri.len() > 0 {
            done.push(format!("{}: removed {} broken/doubled triangles", m.name, dropped + n0 - c.tri.len()));
        }
        let holes = fill_holes(&mut c);
        if holes > 0 {
            done.push(format!("{}: closed {holes} holes", m.name));
        }
        if c.is_closed() {
            c.orient_outward();
        }
        all.append(&c);
        parts.push((m.name.clone(), c, m.mat));
    }
    let b = all.bounds();
    let size = b.size().max_elem();
    let k = if size > 100.0 {
        if size > 20_000.0 { 0.001 } else { 0.01 }
    } else if size < 0.02 && size > 0.0 {
        1000.0
    } else {
        1.0
    };
    if k != 1.0 {
        done.push(format!("scaled by {k} (was {size:.3} m)"));
    }
    let base = v3(b.center().x, b.min.y, b.center().z);
    let mut mats = Vec::new();
    let mut mat_of: std::collections::HashMap<Option<usize>, usize> = Default::default();
    let mut nodes = Vec::new();
    let mut bounds = crate::math::Aabb::EMPTY;
    let mut used = std::collections::HashMap::<String, usize>::new();
    for (name, mut c, mat) in parts {
        for p in c.pos.iter_mut() {
            *p = (*p - base) * k;
        }
        let pb = c.bounds();
        bounds = bounds.union(&pb);
        let pivot = v3(pb.center().x, pb.min.y, pb.center().z);
        for p in c.pos.iter_mut() {
            *p = *p - pivot;
        }
        let mi = *mat_of.entry(mat).or_insert_with(|| {
            let name = mat.and_then(|i| f.mats.get(i)).filter(|n| !n.is_empty()).cloned();
            let mut m = crate::material::resolve(&crate::scene::MatSpec {
                base: crate::scene::MatBase::Color([0.7, 0.7, 0.7]),
                rough: Some(0.7),
                ..Default::default()
            });
            m.key = name.unwrap_or_else(|| format!("mat{}", mats.len()));
            mats.push(m);
            mats.len() - 1
        });
        let n = used.entry(name.clone()).or_default();
        *n += 1;
        let name = if *n > 1 { format!("{name}_{n}") } else { name };
        nodes.push(Node {
            name,
            parent: None,
            pos: pivot,
            closed: c.is_closed(),
            prims: vec![Prim3 { mat: mi, mesh: crate::mesh::finalize(&c, 40.0, 1.0) }],
            sdf: false,
            skin: None,
        });
    }
    if f.meshes.iter().any(|m| !m.has_nrm || !m.has_uv) {
        done.push("added normals and box-projected UVs".into());
    }
    if f.no_mat > 0 {
        done.push(format!("gave {} parts a material", f.no_mat));
    }
    if f.meshes.iter().any(|m| m.odd_scale) {
        done.push("applied node transforms (scale 1, no mirroring)".into());
    }
    let model = Model { name: "fixed".into(), nodes, mats, bounds, shift: V3::ZERO, lightmap: None, cad: None };
    (model, done)
}

/// `wisply-forge doctor file [--fix -o out]`: the report text and whether the file (or the
/// written fix) is clean.
pub fn doctor_cmd(path: &Path, fix_out: Option<&Path>) -> Result<(String, bool), String> {
    let f = read_file(path)?;
    let found = doctor(&f);
    let tris: usize = f.meshes.iter().map(|m| m.raw.tri.len()).sum();
    let mut out =
        format!("{}: {} meshes, {tris} triangles, {} problems\n", path.display(), f.meshes.len(), found.len());
    for x in &found {
        out += &format!("  {:<10} {}{}\n", x.code, x.msg, if x.fixable { "" } else { "  (not fixable automatically)" });
    }
    let Some(o) = fix_out else {
        return Ok((out, found.is_empty()));
    };
    let (model, done) = fix(&f);
    let (texs, _) = crate::tex::bake_all(&model.mats, Path::new("."));
    crate::export::write(&model, &texs, o).map_err(|e| format!("cannot write {}: {e}", o.display()))?;
    for d in &done {
        out += &format!("  fixed      {d}\n");
    }
    let left = if crate::pipeline::ext_of(o) == "glb" {
        let again = doctor(&read_file(o)?);
        out += &format!("{}: {} problems left\n", o.display(), again.len());
        for x in &again {
            out += &format!("  {:<10} {}\n", x.code, x.msg);
        }
        again.len()
    } else {
        out += &format!("wrote {}\n", o.display());
        found.iter().filter(|x| !x.fixable).count()
    };
    Ok((out, left == 0))
}

/// Edges without exactly one reverse partner.
pub fn open_edges(r: &Raw) -> usize {
    let mut cnt: std::collections::HashMap<(u32, u32), i32> = Default::default();
    for t in &r.tri {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *cnt.entry((a, b)).or_default() += 1;
        }
    }
    cnt.iter().filter(|((a, b), n)| cnt.get(&(*b, *a)).copied().unwrap_or(0) != **n).count()
}

/// Triangles that have a twin with the same corners (any order): drawn twice, they flicker.
pub fn coplanar_overlaps(r: &Raw) -> usize {
    let mut seen: std::collections::HashMap<[u32; 3], usize> = Default::default();
    for t in &r.tri {
        let mut k = *t;
        k.sort_unstable();
        *seen.entry(k).or_default() += 1;
    }
    seen.values().filter(|&&n| n > 1).map(|n| n - 1).sum()
}

/// Close simple holes: every loop of border edges gets a fan around its centre.
/// Returns the number of holes closed (borders that are not simple loops stay open).
pub fn fill_holes(r: &mut Raw) -> usize {
    let mut cnt: std::collections::HashMap<(u32, u32), i32> = Default::default();
    for t in &r.tri {
        for k in 0..3 {
            *cnt.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    let mut next: std::collections::HashMap<u32, u32> = Default::default();
    for (&(a, b), &n) in &cnt {
        if n == 1 && !cnt.contains_key(&(b, a)) && next.insert(a, b).is_some() {
            return 0; // a point on two borders: not a simple hole
        }
    }
    let mut filled = 0;
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    for s in starts {
        let mut lp = vec![s];
        let mut cur = s;
        while let Some(&n) = next.get(&cur) {
            next.remove(&cur);
            if n == s {
                break;
            }
            lp.push(n);
            cur = n;
        }
        if lp.len() < 3 || cur == s && lp.len() == 1 {
            continue;
        }
        let c = lp.iter().fold(V3::ZERO, |a, &i| a + r.pos[i as usize]) * (1.0 / lp.len() as f32);
        r.pos.push(c);
        let ci = r.pos.len() as u32 - 1;
        for k in 0..lp.len() {
            let (a, b) = (lp[k], lp[(k + 1) % lp.len()]);
            r.tri.push([b, a, ci]);
        }
        filled += 1;
    }
    filled
}

/// Remove triangles that duplicate another one (keep the first).
pub fn drop_twins(r: &mut Raw) {
    let mut seen = std::collections::HashSet::new();
    r.tri.retain(|t| {
        let mut k = *t;
        k.sort_unstable();
        seen.insert(k)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBE: &str = "o box\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\n\
        f 1 4 3 2\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";

    #[test]
    fn obj_cube_reads_closed_and_doctor_finds_each_problem() {
        let f = read_obj(CUBE);
        assert_eq!(f.meshes.len(), 1);
        assert_eq!(f.meshes[0].raw.tri.len(), 12);
        assert_eq!(open_edges(&f.meshes[0].raw), 0);
        let codes = |f: &ImpFile| doctor(f).iter().map(|x| x.code).collect::<Vec<_>>();
        assert_eq!(codes(&f), vec!["normals", "uv"]);
        // 1) centimetres
        let big: String = CUBE
            .lines()
            .map(|l| match l.strip_prefix("v ") {
                Some(v) => format!(
                    "v {}\n",
                    v.split(' ').map(|x| (x.parse::<f32>().unwrap() * 300.0).to_string()).collect::<Vec<_>>().join(" ")
                ),
                None => format!("{l}\n"),
            })
            .collect();
        let cm = read_obj(&big);
        assert!(codes(&cm).contains(&"scale"), "{:?}", codes(&cm));
        // 2) a hole
        let hole = read_obj(&CUBE.replace("f 4 1 5 8\n", ""));
        assert!(codes(&hole).contains(&"open"));
        // 3) a zero-area triangle and 4) a doubled face
        let bad = read_obj(&format!("{CUBE}f 1 1 2\nf 1 4 3 2\n"));
        let c = codes(&bad);
        assert!(c.contains(&"degenerate") && c.contains(&"zfight"), "{c:?}");
        // 5) unwelded duplicate points
        let dup = read_obj(&format!("{CUBE}v 0 0 0\nv 1 0 0\nv 1 0 1\nf 9 10 11\n"));
        assert!(codes(&dup).contains(&"duplicates"), "{:?}", codes(&dup));
        // fixing: clean + twin removal leaves a closed cube
        let (mut c, dropped, _) = clean(&bad.meshes[0].raw);
        drop_twins(&mut c);
        assert!(dropped >= 1 && open_edges(&c) == 0, "{dropped} {}", open_edges(&c));
    }
}
