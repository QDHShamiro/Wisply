//! Wavefront OBJ + MTL (metres, Y-up), one `o` group per part, PBR extension keys in the MTL.

use super::TexFiles;
use crate::material::lin_to_srgb;
use crate::pipeline::Model;
use std::fmt::Write;

fn f(x: f32) -> String {
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.into() }
}

/// Returns (obj bytes, mtl bytes). `stem` = file stem, used for `mtllib`.
pub fn write(model: &Model, files: &[TexFiles], stem: &str) -> (Vec<u8>, Vec<u8>) {
    let mut o = String::with_capacity(1 << 16);
    let _ = writeln!(o, "# Wisply Forge\nmtllib {stem}.mtl");
    let mut base = 1usize;
    for (i, n) in model.nodes.iter().enumerate() {
        let _ = writeln!(o, "o {}", n.name);
        for p in model.prims(i).iter() {
            for q in &p.mesh.pos {
                let w = *q + n.pos;
                let _ = writeln!(o, "v {} {} {}", f(w.x), f(w.y), f(w.z));
            }
            for u in &p.mesh.uv {
                let _ = writeln!(o, "vt {} {}", f(u[0]), f(u[1]));
            }
            for nn in &p.mesh.nrm {
                let nn = nn.norm();
                let _ = writeln!(o, "vn {} {} {}", f(nn.x), f(nn.y), f(nn.z));
            }
            let _ = writeln!(o, "usemtl {}", model.mats[p.mat].key);
            for c in p.mesh.idx.chunks_exact(3) {
                let (a, b, d) = (c[0] as usize + base, c[1] as usize + base, c[2] as usize + base);
                let _ = writeln!(o, "f {a}/{a}/{a} {b}/{b}/{b} {d}/{d}/{d}");
            }
            base += p.mesh.pos.len();
        }
    }
    let mut m = String::new();
    let _ = writeln!(m, "# Wisply Forge");
    for (i, mat) in model.mats.iter().enumerate() {
        let c = [lin_to_srgb(mat.base[0]), lin_to_srgb(mat.base[1]), lin_to_srgb(mat.base[2])];
        let _ = writeln!(m, "\nnewmtl {}", mat.key);
        let _ = writeln!(m, "Kd {} {} {}", f(c[0]), f(c[1]), f(c[2]));
        let _ = writeln!(m, "Ks 0.2 0.2 0.2\nNs {}", f((1.0 - mat.rough.clamp(0.0, 1.0)) * 500.0 + 4.0));
        let _ = writeln!(m, "Pr {}\nPm {}", f(mat.rough.clamp(0.0, 1.0)), f(mat.metal.clamp(0.0, 1.0)));
        let e = mat.emissive;
        if e[0] + e[1] + e[2] > 0.0 {
            let _ = writeln!(m, "Ke {} {} {}", f(e[0].min(1.0)), f(e[1].min(1.0)), f(e[2].min(1.0)));
        }
        if mat.base[3] < 0.999 {
            let _ = writeln!(m, "d {}", f(mat.base[3]));
        }
        if let Some(t) = files.get(i) {
            if let Some(b) = &t.base {
                let _ = writeln!(m, "map_Kd {b}");
            }
            if let Some(n) = &t.nrm {
                let _ = writeln!(m, "norm {n}\nmap_Bump {n}");
            }
            if let Some(r) = &t.orm {
                let _ = writeln!(m, "map_Pr -imfchan g {r}\nmap_Pm -imfchan b {r}");
            }
            if let Some(e) = &t.emit {
                let _ = writeln!(m, "map_Ke {e}");
            }
        }
    }
    (o.into_bytes(), m.into_bytes())
}

/// Count faces and vertices of an OBJ (for tests).
pub fn count(obj: &str) -> (usize, usize) {
    let f = obj.lines().filter(|l| l.starts_with("f ")).count();
    let v = obj.lines().filter(|l| l.starts_with("v ")).count();
    (f, v)
}
