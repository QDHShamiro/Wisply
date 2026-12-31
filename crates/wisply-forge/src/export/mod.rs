//! Exporters (GLB, FBX, OBJ+MTL, STL, 3MF, STEP, HTML viewer) and their readers for the round-trip tests.

pub mod fbx;
pub mod glb;
pub mod html;
pub mod json;
mod lights;
pub mod obj;
pub mod step;
mod step_exact;
mod step_facet;
pub mod step_read;
pub mod stl;
pub mod threemf;
pub mod zip;

use crate::math::V3;
use crate::mesh::Mesh;
use crate::pipeline::Model;
use crate::tex::Tex;
use std::path::Path;

/// Write `model` to `path`; the format comes from the extension. Returns a warning, if any.
pub fn write(model: &Model, texs: &[Option<Tex>], path: &Path) -> Result<Option<String>, String> {
    let mut warn = None;
    let ext = crate::pipeline::ext_of(path);
    let bytes = match ext.as_str() {
        "glb" => glb::write(model, texs),
        "fbx" => {
            let files = tex_files(model, texs, path)?;
            fbx::write(model, &files)
        }
        "obj" => {
            let files = tex_files(model, texs, path)?;
            let (obj, mtl) = obj::write(model, &files, &stem(path));
            crate::write_file(&path.with_extension("mtl"), mtl.as_ref()).map_err(|e| e.to_string())?;
            obj
        }
        "html" => html::write(model, texs),
        "stl" => stl::write(model),
        "3mf" => threemf::write(model),
        "step" | "stp" => {
            let (bytes, w) = step::write(model);
            warn = w;
            bytes
        }
        _ => return Err(format!("unknown format '.{ext}'")),
    };
    crate::write_file(path, &bytes).map_err(|e| e.to_string())?;
    Ok(warn)
}

/// Coarser LOD copies and colliders are for games: in a file to print or cut they would lie inside the part.
pub fn game_only(name: &str) -> bool {
    let coarse = |k: &str| k != "0" && k.parse::<u32>().is_ok();
    name.starts_with("UCX_") || name.rsplit_once("_LOD").is_some_and(|(_, k)| coarse(k))
}

/// The name of a part in a file to print or cut.
pub fn plain_name(name: &str) -> &str {
    name.strip_suffix("_LOD0").unwrap_or(name)
}

pub fn stem(p: &Path) -> String {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string()
}

/// File names of the texture PNGs of one material (written next to the model).
#[derive(Clone, Debug, Default)]
pub struct TexFiles {
    pub base: Option<String>,
    pub orm: Option<String>,
    pub nrm: Option<String>,
    pub emit: Option<String>,
}

/// Write the texture PNGs next to `path` and return their (relative) file names per material.
pub fn tex_files(model: &Model, texs: &[Option<Tex>], path: &Path) -> Result<Vec<TexFiles>, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let st = stem(path);
    let mut out = Vec::with_capacity(model.mats.len());
    for (i, m) in model.mats.iter().enumerate() {
        let Some(Some(t)) = texs.get(i) else {
            out.push(TexFiles::default());
            continue;
        };
        let png = t.png();
        let w = |suffix: &str, data: &[u8]| -> Result<String, String> {
            let name = format!("{st}_{}_{suffix}.png", m.key);
            crate::write_file(&dir.join(&name), data).map_err(|e| e.to_string())?;
            Ok(name)
        };
        out.push(TexFiles {
            base: Some(w("base", &png.base)?),
            orm: Some(w("orm", &png.orm)?),
            nrm: Some(w("normal", &png.nrm)?),
            emit: match &png.emit {
                Some(e) => Some(w("emit", e)?),
                None => None,
            },
        });
    }
    Ok(out)
}

/// Per-vertex tangents (xyz, w = handedness) from positions, normals and UVs.
/// `flip_v`: the UVs are written as (u, -v) (glTF), which flips the handedness.
pub fn tangents(m: &Mesh, flip_v: bool) -> Vec<[f32; 4]> {
    let n = m.pos.len();
    let mut t = vec![V3::ZERO; n];
    let mut b = vec![V3::ZERO; n];
    for c in m.idx.chunks_exact(3) {
        let (i0, i1, i2) = (c[0] as usize, c[1] as usize, c[2] as usize);
        let (p0, p1, p2) = (m.pos[i0], m.pos[i1], m.pos[i2]);
        let sv = if flip_v { -1.0 } else { 1.0 };
        let (u0, v0) = (m.uv[i0][0], m.uv[i0][1] * sv);
        let (u1, v1) = (m.uv[i1][0], m.uv[i1][1] * sv);
        let (u2, v2) = (m.uv[i2][0], m.uv[i2][1] * sv);
        let (e1, e2) = (p1 - p0, p2 - p0);
        let (du1, dv1, du2, dv2) = (u1 - u0, v1 - v0, u2 - u0, v2 - v0);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-12 {
            continue;
        }
        let r = 1.0 / det;
        let tu = (e1 * dv2 - e2 * dv1) * r;
        let tv = (e2 * du1 - e1 * du2) * r;
        for i in [i0, i1, i2] {
            t[i] += tu;
            b[i] += tv;
        }
    }
    (0..n)
        .map(|i| {
            let nn = m.nrm[i];
            let mut tt = t[i] - nn * nn.dot(t[i]);
            if tt.len() < 1e-9 {
                // any perpendicular
                let a = if nn.x.abs() < 0.9 { V3 { x: 1.0, y: 0.0, z: 0.0 } } else { V3 { x: 0.0, y: 1.0, z: 0.0 } };
                tt = a - nn * nn.dot(a);
            }
            let tt = tt.norm();
            // the normal map's +Y is "up" in the image = towards smaller v in glTF, larger v otherwise
            let up = if flip_v { -b[i] } else { b[i] };
            let w = if nn.cross(tt).dot(up) < 0.0 { -1.0 } else { 1.0 };
            [tt.x, tt.y, tt.z, w]
        })
        .collect()
}
