//! `decal`: a see-through picture projected onto a part. The part's triangles inside the
//! projector box are cut out, lifted a little along their normals and get picture coordinates,
//! so the decal follows any curve and never lies in the same plane as the surface.

mod paint;

use crate::diag::Diag;
use crate::material::{self, Material};
use crate::math::{V3, v3};
use crate::mesh::Mesh;
use crate::pipeline::{Node, Prim3};
use crate::scene::{MatBase, MatSpec, Scene};
use crate::tex::{Px, Tex};
use std::sync::Arc;

pub const MAX_DECALS: usize = 200;
const MAX_TRIS: usize = 20_000;
/// Gap to the surface in metres; later decals on the same part lie a little higher.
const LIFT: f32 = 0.0015;
const LIFT_STEP: f32 = 0.0006;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    Crack,
    Blood,
    Dirt,
    Poster,
    Sign,
    File,
}

#[derive(Clone, Debug)]
pub struct Decal {
    pub pattern: Pattern,
    /// words of a sign or poster, or the path of a picture
    pub text: String,
    /// name of the part it sticks to
    pub on: String,
    /// a point at or near the surface
    pub at: V3,
    /// width and height in metres
    pub size: [f32; 2],
    /// projection direction; without one the nearest surface decides
    pub dir: Option<V3>,
    /// which way the picture's top points
    pub up: V3,
    /// degrees around the surface normal
    pub rot: f32,
    pub seed: u32,
    pub color: Option<[f32; 3]>,
    pub line: u32,
    pub file: Arc<str>,
}

#[derive(Clone, Copy)]
struct Vert {
    p: V3,
    n: V3,
}

/// Where the projector stands: centre on the surface, right, up and outward.
struct Frame {
    c: V3,
    u: V3,
    v: V3,
    n: V3,
}

/// Triangles of node `i` in model coordinates.
fn triangles(nodes: &[Node], i: usize) -> Vec<[Vert; 3]> {
    let node = &nodes[i];
    let mut out = Vec::new();
    let source = node.inst.map_or(i, |c| c.of);
    for prim in &nodes[source].prims {
        let moved;
        let mesh = match &node.inst {
            Some(c) => {
                moved = crate::instance::moved(&prim.mesh, &c.xf);
                &moved
            }
            None => &prim.mesh,
        };
        out.extend(
            mesh.idx
                .chunks_exact(3)
                .map(|t| [0, 1, 2].map(|k| Vert { p: mesh.pos[t[k] as usize] + node.pos, n: mesh.nrm[t[k] as usize] })),
        );
    }
    out
}

fn face(t: &[Vert; 3]) -> V3 {
    (t[1].p - t[0].p).cross(t[2].p - t[0].p)
}

/// The point of the triangle closest to `p` (Ericson, Real-Time Collision Detection 5.1.5).
fn closest(p: V3, t: &[Vert; 3]) -> V3 {
    let (a, b, c) = (t[0].p, t[1].p, t[2].p);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / (d4 - d3 + (d5 - d6)));
    }
    let k = 1.0 / (va + vb + vc);
    a + ab * (vb * k) + ac * (vc * k)
}

/// Centre and outward direction of the projector.
fn aim(d: &Decal, tris: &[[Vert; 3]]) -> Option<(V3, V3)> {
    let solid = tris.iter().filter(|t| face(t).len() > 1e-10);
    if let Some(dir) = d.dir {
        let dir = dir.norm();
        // the hit nearest to the point, along the ray that meets the surface from its front
        let hit = solid.filter_map(|t| {
            let n = face(t).norm();
            let facing = n.dot(dir);
            if facing > -0.05 {
                return None;
            }
            let k = (t[0].p - d.at).dot(n) / facing;
            let q = d.at + dir * k;
            ((closest(q, t) - q).len() < 1e-4).then_some((k.abs(), q))
        });
        return hit.min_by(|a, b| a.0.total_cmp(&b.0)).map(|h| (h.1, dir * -1.0));
    }
    // nearest surface; on an edge the face that looks at the point wins
    let mut best: Option<(f32, f32, V3, V3)> = None;
    for t in solid {
        let (q, n) = (closest(d.at, t), face(t).norm());
        let dist = (d.at - q).len();
        let look = (d.at - q).norm().dot(n);
        let better = best.is_none_or(|b| dist < b.0 - 1e-4 || (dist < b.0 + 1e-4 && look > b.1));
        if better {
            best = Some((dist, look, q, n));
        }
    }
    best.map(|b| (b.2, b.3))
}

fn frame(d: &Decal, c: V3, n: V3) -> Frame {
    let mut up = d.up - n * d.up.dot(n);
    // a floor or ceiling: the top of the picture points away from the viewer (-Z)
    if up.len() < 0.05 {
        let ahead = v3(0.0, 0.0, if n.dot(d.up) > 0.0 { -1.0 } else { 1.0 });
        up = ahead - n * ahead.dot(n);
    }
    let up = up.norm();
    let right = up.cross(n);
    let (s, co) = d.rot.to_radians().sin_cos();
    Frame { c, u: right * co + up * s, v: up * co - right * s, n }
}

/// The part of a polygon where `f(vertex) <= limit`.
fn clip(p: &[Vert], f: impl Fn(&Vert) -> f32, limit: f32) -> Vec<Vert> {
    let mut out = Vec::with_capacity(p.len() + 1);
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (da, db) = (f(&a) - limit, f(&b) - limit);
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            let t = da / (da - db);
            out.push(Vert { p: a.p + (b.p - a.p) * t, n: a.n + (b.n - a.n) * t });
        }
    }
    out
}

/// The surface inside the projector box as a lifted mesh with picture coordinates.
fn project(d: &Decal, tris: &[[Vert; 3]], f: &Frame, lift: f32) -> Option<Mesh> {
    let [w, h] = d.size;
    let depth = (w.max(h) * 0.35).max(0.02);
    let mut m = Mesh { pos: Vec::new(), nrm: Vec::new(), uv: Vec::new(), idx: Vec::new() };
    for t in tris {
        // surfaces seen edge-on or from behind take no paint
        if face(t).norm().dot(f.n) < 0.2 {
            continue;
        }
        let mut p = t.to_vec();
        for (axis, half) in [(f.u, w / 2.0), (f.v, h / 2.0), (f.n, depth)] {
            for sign in [1.0, -1.0] {
                p = clip(&p, |q| (q.p - f.c).dot(axis) * sign, half);
            }
        }
        if p.len() < 3 {
            continue;
        }
        let first = m.pos.len() as u32;
        for q in &p {
            let n = q.n.norm();
            let off = q.p - f.c;
            m.pos.push(q.p + n * lift);
            m.nrm.push(n);
            // v points up in a mesh, the exporters and the renderer flip it
            m.uv.push([off.dot(f.u) / w + 0.5, off.dot(f.v) / h + 0.5]);
        }
        for k in 1..p.len() as u32 - 1 {
            m.idx.extend([first, first + k, first + k + 1]);
        }
        if m.idx.len() > MAX_TRIS * 3 {
            return None;
        }
    }
    Some(m)
}

fn picture(d: &Decal) -> Result<Tex, String> {
    let n = paint::N;
    let base = match d.pattern {
        Pattern::File => {
            let (w, h, px) = crate::tex::read_png_rgba(std::path::Path::new(&d.text))
                .map_err(|e| format!("cannot read picture '{}': {e}", d.text))?;
            let mut out = vec![0u8; n * n * 4];
            for y in 0..n {
                for x in 0..n {
                    let s = (y * h / n * w + x * w / n) * 4;
                    out[(y * n + x) * 4..(y * n + x) * 4 + 4].copy_from_slice(&px[s..s + 4]);
                }
            }
            out
        }
        p => paint::draw(p, &d.text, d.size[0] / d.size[1], d.seed, d.color),
    };
    let rough = if d.pattern == Pattern::Blood { 64 } else { 215 };
    let px = Px { base, orm: [255, rough, 0].repeat(n * n), nrm: [128, 128, 255].repeat(n * n), emit: None };
    Ok(Tex::new(n, true, px))
}

/// One material per different picture.
fn material(d: &Decal, mats: &mut Vec<Material>) -> Result<usize, String> {
    let key = format!(
        "decal_{:?}_{:08x}",
        d.pattern,
        crate::decal::stamp(&format!("{:?}|{}|{}|{:?}|{}", d.pattern, d.text, d.seed, d.color, d.size[0] / d.size[1]))
    )
    .to_lowercase();
    if let Some(i) = mats.iter().position(|m| m.key == key) {
        return Ok(i);
    }
    let spec = MatSpec { base: MatBase::Color([1.0, 1.0, 1.0]), ..Default::default() };
    let mut m = material::resolve(&spec);
    m.key = key;
    m.rough = if d.pattern == Pattern::Blood { 0.25 } else { 0.85 };
    m.textured = true;
    m.image = Some(picture(d)?);
    mats.push(m);
    Ok(mats.len() - 1)
}

/// FNV-1a, so equal pictures share a material name from run to run.
fn stamp(s: &str) -> u32 {
    s.bytes().fold(0x811c_9dc5, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Add a node per decal below the part it sticks to.
pub(crate) fn apply(scene: &Scene, nodes: &mut Vec<Node>, mats: &mut Vec<Material>, diags: &mut Vec<Diag>) {
    let parts = nodes.len();
    let mut on_part = vec![0usize; parts];
    for d in &scene.decals {
        let mut fail = |msg: String, hint: &str| diags.push(Diag::error(&d.file, d.line, 1, msg, hint));
        let Some(i) = nodes[..parts].iter().position(|n| n.name == d.on) else {
            fail(format!("no part named '{}' for the decal", d.on), "name a part of the model");
            continue;
        };
        let tris = triangles(nodes, i);
        let Some((c, n)) = aim(d, &tris) else {
            fail("the decal's direction misses the part".into(), "move at= in front of the surface or drop dir=");
            continue;
        };
        let lift = LIFT + LIFT_STEP * on_part[i].min(10) as f32;
        let Some(mut mesh) = project(d, &tris, &frame(d, c, n), lift) else {
            fail("the decal covers too many triangles".into(), "use a smaller size");
            continue;
        };
        if mesh.idx.is_empty() {
            fail("the decal does not reach any surface".into(), "move at= onto the part");
            continue;
        }
        let mat = match material(d, mats) {
            Ok(m) => m,
            Err(msg) => {
                fail(msg, "a PNG next to this file");
                continue;
            }
        };
        on_part[i] += 1;
        let pos = nodes[i].pos;
        mesh.pos.iter_mut().for_each(|p| *p = *p - pos);
        let suffix = if on_part[i] == 1 { String::new() } else { on_part[i].to_string() };
        nodes.push(Node {
            name: format!("{}_decal{suffix}", d.on),
            parent: Some(i),
            pos,
            prims: vec![Prim3 { mat, mesh }],
            closed: false,
            sdf: false,
            skin: None,
            inst: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decal(at: V3, size: f32) -> Decal {
        Decal {
            pattern: Pattern::Dirt,
            text: String::new(),
            on: "x".into(),
            at,
            size: [size, size],
            dir: None,
            up: v3(0.0, 1.0, 0.0),
            rot: 0.0,
            seed: 1,
            color: None,
            line: 1,
            file: "t".into(),
        }
    }

    /// A quarter cylinder of radius 1 around Y, looking outward.
    fn bend() -> Vec<[Vert; 3]> {
        let v = |k: usize, y: f32| {
            let a = k as f32 / 40.0 * std::f32::consts::FRAC_PI_2;
            let n = v3(a.sin(), 0.0, a.cos());
            Vert { p: n + v3(0.0, y, 0.0), n }
        };
        (0..40)
            .flat_map(|k| [[v(k, -1.0), v(k + 1, -1.0), v(k + 1, 1.0)], [v(k, -1.0), v(k + 1, 1.0), v(k, 1.0)]])
            .collect()
    }

    #[test]
    fn follows_the_curve_and_keeps_its_distance() {
        let tris = bend();
        let d = decal(v3(1.0, 0.0, 1.0), 0.6);
        let (c, n) = aim(&d, &tris).unwrap();
        let m = project(&d, &tris, &frame(&d, c, n), LIFT).unwrap();
        assert!(!m.idx.is_empty());
        for p in &m.pos {
            let r = p.x.hypot(p.z);
            // outside the facets (chord sag 0.3 mm inwards) and never far from them
            assert!(r > 1.0 + LIFT - 4e-4 && r < 1.0 + LIFT + 1e-4, "{r}");
        }
        assert!(m.uv.iter().all(|t| t[0] > -1e-3 && t[0] < 1.001 && t[1] > -1e-3 && t[1] < 1.001));
        let spread =
            m.pos.iter().map(|p| p.z).fold(f32::MIN, f32::max) - m.pos.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        assert!(spread > 0.15, "the decal must bend with the cylinder: {spread}");
    }
}
