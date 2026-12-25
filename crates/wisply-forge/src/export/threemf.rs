//! 3MF (zip + XML): one object per part, millimetres, Z-up, colour per material.

use super::stl::to_print;
use crate::material::{Material, lin_to_srgb};
use crate::pipeline::Model;
use std::fmt::Write;

/// Colour of a material as sRGB 0..1 (formats without textures).
pub fn srgb_of(m: &Material) -> [f32; 3] {
    match m.preset {
        Some(p) if m.textured => match &m.spec.base {
            crate::scene::MatBase::Preset { color: Some(c), .. } => *c,
            _ => m.spec.tint.unwrap_or(p.c1),
        },
        _ => [lin_to_srgb(m.base[0]), lin_to_srgb(m.base[1]), lin_to_srgb(m.base[2])],
    }
}

fn color_of(m: &Material) -> String {
    let c = srgb_of(m);
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    format!("#{:02X}{:02X}{:02X}", b(c[0]), b(c[1]), b(c[2]))
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn g(x: f32) -> String {
    let s = format!("{x:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.into() }
}

pub fn model_xml(model: &Model) -> String {
    let mut x = String::with_capacity(1 << 16);
    x += "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n";
    let _ = writeln!(
        x,
        " <metadata name=\"Title\">{}</metadata>\n <metadata name=\"Application\">Wisply Forge</metadata>\n <resources>",
        xml_esc(&model.name)
    );
    x += "  <basematerials id=\"1\">\n";
    for m in &model.mats {
        let _ = writeln!(x, "   <base name=\"{}\" displaycolor=\"{}\"/>", xml_esc(&m.key), color_of(m));
    }
    x += "  </basematerials>\n";
    let mut ids = Vec::new();
    for (ni, n) in model.nodes.iter().enumerate() {
        let prims = model.prims(ni);
        if prims.is_empty() || super::game_only(&n.name) {
            continue;
        }
        let id = ni + 2;
        ids.push(id);
        let first = prims[0].mat;
        let _ = writeln!(
            x,
            "  <object id=\"{id}\" name=\"{}\" type=\"model\" pid=\"1\" pindex=\"{first}\">\n   <mesh>\n    <vertices>",
            xml_esc(super::plain_name(&n.name))
        );
        for p in prims.iter() {
            for q in &p.mesh.pos {
                let w = to_print(*q + n.pos);
                let _ = writeln!(x, "     <vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", g(w.x), g(w.y), g(w.z));
            }
        }
        x += "    </vertices>\n    <triangles>\n";
        let mut base = 0u32;
        for p in prims.iter() {
            for c in p.mesh.idx.chunks_exact(3) {
                let _ = writeln!(
                    x,
                    "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" pid=\"1\" p1=\"{}\"/>",
                    c[0] + base,
                    c[1] + base,
                    c[2] + base,
                    p.mat
                );
            }
            base += p.mesh.pos.len() as u32;
        }
        x += "    </triangles>\n   </mesh>\n  </object>\n";
    }
    x += " </resources>\n <build>\n";
    for id in ids {
        let _ = writeln!(x, "  <item objectid=\"{id}\"/>");
    }
    x += " </build>\n</model>\n";
    x
}

pub fn write(model: &Model) -> Vec<u8> {
    let ct = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
    let m = model_xml(model);
    super::zip::write(&[
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("3D/3dmodel.model", m.as_bytes()),
    ])
}

/// (triangles, objects, colours, size in mm) of a 3MF written by [`write`].
pub fn read(b: &[u8]) -> Result<(usize, usize, usize, [f32; 3]), String> {
    let files = super::zip::read(b)?;
    if !files.iter().any(|(n, _)| n == "[Content_Types].xml") || !files.iter().any(|(n, _)| n == "_rels/.rels") {
        return Err("missing package parts".into());
    }
    let (_, m) = files.iter().find(|(n, _)| n == "3D/3dmodel.model").ok_or("no 3D/3dmodel.model")?;
    let s = String::from_utf8_lossy(m);
    let tris = s.matches("<triangle ").count();
    let objs = s.matches("<object ").count();
    let cols = s.matches("displaycolor=").count();
    let mut mn = [f32::MAX; 3];
    let mut mx = [f32::MIN; 3];
    for l in s.lines().filter(|l| l.trim_start().starts_with("<vertex ")) {
        for (k, a) in ["x=\"", "y=\"", "z=\""].iter().enumerate() {
            if let Some(i) = l.find(a) {
                let rest = &l[i + 3..];
                let v: f32 = rest[..rest.find('"').unwrap_or(0)].parse().map_err(|_| "bad vertex")?;
                mn[k] = mn[k].min(v);
                mx[k] = mx[k].max(v);
            }
        }
    }
    Ok((tris, objs, cols, [mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]]))
}
