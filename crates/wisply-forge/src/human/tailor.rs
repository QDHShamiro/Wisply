//! The finishing of a dressed person: rims, buttons and zip as geometry, then one baked texture
//! set per garment.

use super::Piece;
use super::bake::bake;
use super::reflow;
use super::sew::{Body, Edges, Garment, buttons, fabric_of, open_edges, rim, zip};
use super::wear::Surface;
use crate::math::{V3, clamp01, v3};
use crate::mesh::Mesh;
use crate::tex::Tex;

/// Pieces that are sewn cloth; each gets a rim (where it has openings) and a texture.
const CLOTH: &[&str] = &["top", "bottom", "inner", "lapel", "tie", "skirt", "gown", "coat", "collar", "cuff", "belt"];
/// The ones whose border shows the thickness of the cloth.
const RIMMED: &[&str] = &["top", "bottom", "skirt", "gown", "coat", "lapel", "cuff", "collar"];

pub(super) struct Cut<'a> {
    pub top: &'a str,
    pub bottom: &'a str,
    /// a tie makes it a tailored suit
    pub tie: bool,
    pub top_col: [f32; 3],
    pub body: Body,
}

/// Triangles the rims will add, to keep them within the budget.
pub(super) fn reserve(pieces: &[Piece]) -> usize {
    pieces.iter().filter(|p| RIMMED.contains(&p.what)).map(|p| open_edges(&p.mesh).len() * 2).sum::<usize>() + 300
}

/// Everything that makes the cut pieces look sewn. Call after they have their final triangles.
pub(super) fn finish(pieces: &mut Vec<Piece>, cut: &Cut<'_>, cap: usize) -> Vec<(&'static str, Tex)> {
    // hems are measured from the cut edges, so these are taken before the rims close them
    let edges: Vec<(&'static str, Edges)> =
        pieces.iter().filter(|p| CLOTH.contains(&p.what)).map(|p| (p.what, Edges::of(&[&p.mesh]))).collect();
    trim(pieces, cut);
    paint(pieces, cut, edges, cap)
}

/// Buttons, a zip and rims.
fn trim(pieces: &mut Vec<Piece>, cut: &Cut<'_>) {
    let b = &cut.body;
    let k = b.k;
    let coat = cut.top == "coat" || cut.top == "frock";
    // corners alone are too sparse after decimation: a button would find only the back
    let mut pts: Vec<V3> = Vec::new();
    for p in pieces.iter().filter(|p| matches!(p.what, "top" | "coat" | "lapel")) {
        pts.extend_from_slice(&p.mesh.pos);
        for t in p.mesh.idx.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| p.mesh.pos[t[k] as usize]);
            pts.extend([(a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5, (a + b + c) * (1.0 / 3.0)]);
        }
    }
    let on = Surface { pts: &pts };
    let shade = |c: [f32; 3], f: f32| c.map(|v| clamp01(v * f));
    let lum = 0.3 * cut.top_col[0] + 0.59 * cut.top_col[1] + 0.11 * cut.top_col[2];
    let mut extra: Vec<(&'static str, [f32; 3], f32, Mesh)> = Vec::new();
    let row = |y0: f32, y1: f32, n: usize| -> Vec<f32> {
        (0..n).map(|i| y0 + (y1 - y0) * i as f32 / (n.max(2) - 1) as f32).collect()
    };
    // a tie hangs over the buttons of a shirt
    if cut.top == "shirt" && !cut.tie {
        let col = if lum > 0.6 { shade(cut.top_col, 0.55) } else { [0.88, 0.86, 0.8] };
        let ys = row(b.neck.y - 0.055 * k, b.waist + 0.055 * k, 6);
        extra.push(("button", col, 0.35, buttons(&on, b, &ys, 0.0, 0.0065 * k)));
    }
    if cut.top == "jacket" && cut.tie {
        let ys = row(b.neck.y - 0.30 * k, b.neck.y - 0.39 * k, 2);
        extra.push(("button", shade(cut.top_col, 0.45), 0.3, buttons(&on, b, &ys, 0.004, 0.0105 * k)));
    }
    if coat {
        let ys = row(b.chest.y - 0.02 * k, b.waist - 0.06 * k, 4);
        extra.push(("button", shade(cut.top_col, 0.4), 0.3, buttons(&on, b, &ys, 0.022, 0.012 * k)));
    }
    if cut.top == "jacket" && !cut.tie {
        // along the opening of the front, which widens towards the collar
        let neck_y = b.neck.y;
        let gap = move |y: f32| 0.015 + 0.07 * clamp01((y - neck_y + 0.16) / 0.16);
        let m = zip(&on, b, b.waist - 0.09 * k, neck_y - 0.035, &gap);
        extra.push(("zip", [0.66, 0.66, 0.68], 0.3, m));
    }
    // jeans and trousers close with a button in the waistband
    if matches!(cut.bottom, "jeans" | "pants" | "shorts" | "skinny") && matches!(cut.top, "tshirt" | "tank" | "crop") {
        let pts: Vec<V3> =
            pieces.iter().filter(|p| p.what == "bottom").flat_map(|p| p.mesh.pos.iter().copied()).collect();
        let m = buttons(&Surface { pts: &pts }, b, &[b.waist + 0.004], 0.0, 0.008 * k);
        extra.push(("zip", [0.72, 0.6, 0.38], 0.35, m));
    }
    for p in pieces.iter_mut().filter(|p| RIMMED.contains(&p.what)) {
        let thick = if p.what == "coat" || (p.what == "top" && matches!(cut.top, "jacket" | "coat" | "frock")) {
            0.0060
        } else {
            0.0038
        };
        rim(&mut p.mesh, thick);
    }
    for (what, color, rough, mesh) in extra {
        if !mesh.idx.is_empty() {
            pieces.push(Piece { what, pattern: None, color, rough, double_sided: false, mesh });
        }
    }
}

/// Stretch the UVs of a mesh over the whole square (with a thin margin), keeping the aspect.
pub(super) fn fill_square(m: &mut Mesh) {
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    for t in &m.uv {
        for i in 0..2 {
            lo[i] = lo[i].min(t[i]);
            hi[i] = hi[i].max(t[i]);
        }
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if !(span > 1e-6 && span.is_finite()) {
        return;
    }
    let k = 0.99 / span;
    for t in &mut m.uv {
        *t = [(t[0] - lo[0]) * k + 0.005, (t[1] - lo[1]) * k + 0.005];
    }
}

/// Area of a mesh in square metres.
fn area(m: &Mesh) -> f32 {
    m.idx
        .chunks_exact(3)
        .map(|c| {
            let [a, b, d] = [0, 1, 2].map(|k| m.pos[c[k] as usize]);
            (b - a).cross(d - a).len() * 0.5
        })
        .sum()
}

/// Texture side for a surface: about one texel per 1.6 mm, a power of two up to `cap`.
pub(super) fn side_for(m: &Mesh, cap: usize) -> usize {
    let want = (area(m).max(0.0).sqrt() / 0.0011) as usize;
    want.clamp(64, cap).next_power_of_two().min(cap)
}

/// One texture per cloth piece. Pieces with a fabric pattern keep their preset material.
fn paint(
    pieces: &mut [Piece],
    cut: &Cut<'_>,
    edges: Vec<(&'static str, Edges)>,
    cap: usize,
) -> Vec<(&'static str, Tex)> {
    let mut out: Vec<(&'static str, Tex)> = Vec::new();
    for (what, edges) in edges {
        let Some(p) = pieces.iter_mut().find(|p| p.what == what) else { continue };
        if p.pattern.is_some() || out.iter().any(|(w, _)| *w == what) {
            continue;
        }
        fill_square(&mut p.mesh);
        let g = Garment {
            body: cut.body,
            bones: cut.body.bones(),
            fabric: fabric_of(p.what, cut.top, cut.bottom, cut.tie),
            what: p.what,
            kind: match p.what {
                "bottom" => cut.bottom,
                "skirt" if cut.top != "dress" => cut.bottom,
                _ => cut.top,
            },
            color: p.color,
            edges,
        };
        let side = side_for(&p.mesh, cap);
        reflow::unsqueeze(&mut p.mesh, side);
        out.push((p.what, bake(&[&p.mesh], side, p.color, &g)));
    }
    out
}

/// The joints a garment is cut to, from a bone lookup by name.
pub(super) fn body_of(joint: &dyn Fn(&str) -> Option<V3>, fwd: V3, waist: f32, height: f32) -> Body {
    let side = v3(fwd.z, 0.0, -fwd.x);
    let at = |n: &str, y: f32| joint(n).unwrap_or(v3(0.0, y * height, 0.0));
    let pair = |n: &str, y: f32| [at(&format!("{n}_l"), y), at(&format!("{n}_r"), y)];
    Body {
        side,
        fwd,
        neck: at("neck_01", 0.82),
        chest: at("spine_03", 0.72),
        waist,
        shoulder: pair("upperarm", 0.8),
        elbow: pair("lowerarm", 0.63),
        wrist: pair("hand", 0.47),
        hip: pair("thigh", 0.52),
        knee: pair("calf", 0.28),
        ankle: pair("foot", 0.05),
        k: height / 1.7,
    }
}
