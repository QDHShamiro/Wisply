//! Copies of one `use`d model or one repeated line share their meshes: a copy keeps only how it differs from the first
//! one, so GLB and FBX store the geometry once and memory does not grow with the copies.

use crate::math::{Aabb, V3, Xf, v3};
use crate::mesh::Mesh;
use crate::pipeline::{Model, Node, Prim3};
use crate::scene::{Body, Part, Prim, Scene};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A node that shows the meshes of node `of` (never itself a copy), each vertex moved by `xf`.
#[derive(Clone, Copy, Debug)]
pub struct Inst {
    pub of: usize,
    pub xf: Xf,
}

/// Which parts repeat an earlier one: (its index, the move from it to this one in scene space).
/// Only free-standing parts without motion share; parents would carry their turn to the children.
pub fn plan(scene: &Scene) -> Vec<Option<(usize, Xf)>> {
    let mut out = vec![None; scene.parts.len()];
    if !scene.motion.joints.is_empty() || !scene.photos.is_empty() {
        return out;
    }
    let parents: HashSet<&str> = scene.parts.iter().filter_map(|p| p.parent.as_deref()).collect();
    // only looked up, never walked: the order of a map must not reach the output
    let mut first: HashMap<(usize, u32), (usize, Xf)> = HashMap::new();
    for (i, p) in scene.parts.iter().enumerate() {
        let Some(o) = &p.of else { continue };
        if p.parent.is_some() || parents.contains(p.name.as_str()) || !sound(&o.at) {
            continue;
        }
        let key = (Arc::as_ptr(&o.part) as usize, o.unit.to_bits());
        match first.get(&key) {
            None => {
                first.insert(key, (i, o.at.inverse()));
            }
            Some(&(src, back)) => {
                let d = o.at.then(&back);
                if sound(&d) && trs(&d).is_some() {
                    out[i] = Some((src, d));
                }
            }
        }
    }
    repeats(scene, &parents, &mut out);
    out
}

/// Shapes one source line may have before further ones are no longer compared.
const MAX_SHAPES: usize = 64;

/// The same line run again (a `def` called twice, a loop) makes the same part somewhere else.
/// Lines written one by one never share, so a model without copies stays as it was.
fn repeats(scene: &Scene, parents: &HashSet<&str>, out: &mut [Option<(usize, Xf)>]) {
    let mut seen: HashMap<(&str, u32, &str), Vec<usize>> = HashMap::new();
    for (i, p) in scene.parts.iter().enumerate() {
        if p.of.is_some() || p.parent.is_some() || parents.contains(p.name.as_str()) || p.bodies.is_empty() {
            continue;
        }
        // `leg`, `leg_2`, `leg_3` are one name
        let base = match p.name.rsplit_once('_') {
            Some((b, n)) if !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()) => b,
            _ => &p.name,
        };
        let shapes = seen.entry((&*p.file, p.line, base)).or_default();
        let found = shapes.iter().find_map(|&k| moved_copy(&scene.parts[k], p).map(|d| (k, d)));
        match found {
            Some(hit) => out[i] = Some(hit),
            None if shapes.len() < MAX_SHAPES => shapes.push(i),
            None => {}
        }
    }
}

/// The move that turns part `a` into part `b`, if they differ in nothing else.
fn moved_copy(a: &Part, b: &Part) -> Option<Xf> {
    if a.bodies.len() != b.bodies.len() || a.blend != b.blend || a.detail != b.detail {
        return None;
    }
    let (first, other) = (a.bodies[0].copies.first()?, b.bodies.first()?.copies.first()?);
    let d = other.then(&first.inverse());
    if !sound(&d) || trs(&d).is_none() {
        return None;
    }
    let near = |x: &Xf, y: &Xf| {
        let turn = (0..3).all(|i| (0..3).all(|j| (x.m[i][j] - y.m[i][j]).abs() < 1e-4));
        turn && (x.t - y.t).len() < 1e-4 + 1e-6 * x.t.len()
    };
    let same = |p: &Body, q: &Body| {
        p.op == q.op
            && (p.round, p.bevel, p.seg, p.taper, p.subd) == (q.round, q.bevel, q.seg, q.taper, q.subd)
            && p.copies.len() == q.copies.len()
            && p.copies.iter().zip(&q.copies).all(|(x, y)| near(&d.then(x), y))
            && same_prim(&p.prim, &q.prim)
            && format!("{:?}", p.mat) == format!("{:?}", q.mat)
    };
    let alike = a.bodies.iter().zip(&b.bodies).all(|(p, q)| same(p, q));
    let pivot = match (a.pivot, b.pivot) {
        (Some(x), Some(y)) => (d.apply(x) - y).len() < 1e-4,
        (x, y) => x.is_none() && y.is_none(),
    };
    (alike && pivot && format!("{:?}", a.mat) == format!("{:?}", b.mat)).then_some(d)
}

fn same_prim(a: &Prim, b: &Prim) -> bool {
    match (a, b) {
        (Prim::Mesh(x), Prim::Mesh(y)) => Arc::ptr_eq(&x.0, &y.0) || (x.0.tri == y.0.tri && x.0.pos == y.0.pos),
        (Prim::Mesh(_), _) | (_, Prim::Mesh(_)) => false,
        _ => format!("{a:?}") == format!("{b:?}"),
    }
}

fn sound(x: &Xf) -> bool {
    let d = x.det();
    d.is_finite() && d.abs() > 1e-9 && x.t.arr().iter().all(|v| v.is_finite())
}

/// Translation, rotation and scale of a transform; `None` if it shears (file formats cannot say it).
pub struct Trs {
    pub t: V3,
    pub q: [f32; 4],
    pub s: V3,
}

pub fn trs(x: &Xf) -> Option<Trs> {
    let col = |j: usize| v3(x.m[0][j], x.m[1][j], x.m[2][j]);
    let mut c = [col(0), col(1), col(2)];
    let mut s = [c[0].len(), c[1].len(), c[2].len()];
    // NaN counts as too small
    if s.iter().any(|v| v.is_nan() || *v <= 1e-6) {
        return None;
    }
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        if c[a].dot(c[b]).abs() > 1e-4 * s[a] * s[b] {
            return None;
        }
    }
    if x.det() < 0.0 {
        // mirror the axis that points most backwards, so a plain mirror stays a plain mirror
        let lean = |j: usize| c[j].arr()[j] / s[j];
        let j = (0..3).min_by(|&a, &b| lean(a).total_cmp(&lean(b))).unwrap_or(0);
        s[j] = -s[j];
    }
    for j in 0..3 {
        c[j] = c[j] * (1.0 / s[j]);
    }
    // rotation matrix -> quaternion, from the largest diagonal term
    let m = |i: usize, j: usize| c[j].arr()[i];
    let tr = m(0, 0) + m(1, 1) + m(2, 2);
    let mut q = if tr > 0.0 {
        let w = (1.0 + tr).sqrt() / 2.0;
        [(m(2, 1) - m(1, 2)) / (4.0 * w), (m(0, 2) - m(2, 0)) / (4.0 * w), (m(1, 0) - m(0, 1)) / (4.0 * w), w]
    } else {
        let i = (0..3).max_by(|&a, &b| m(a, a).total_cmp(&m(b, b))).unwrap_or(0);
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let r = (1.0 + m(i, i) - m(j, j) - m(k, k)).max(1e-12).sqrt();
        let mut q = [0.0; 4];
        q[i] = r / 2.0;
        q[j] = (m(j, i) + m(i, j)) / (2.0 * r);
        q[k] = (m(k, i) + m(i, k)) / (2.0 * r);
        q[3] = (m(k, j) - m(j, k)) / (2.0 * r);
        q
    };
    let len = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    // tidy values, so a quarter turn reads as one
    q = q.map(|v| {
        let v = v / len;
        if v.abs() < 1e-6 { 0.0 } else { v }
    });
    let tidy = |v: f32| if (v.abs() - 1.0).abs() < 1e-6 { v.signum() } else { v };
    Some(Trs { t: x.t, q, s: v3(tidy(s[0]), tidy(s[1]), tidy(s[2])) })
}

/// A copy of `m` moved by `x`: normals follow, a mirrored one turns its triangles back outwards.
pub fn moved(m: &Mesh, x: &Xf) -> Mesh {
    let inv = x.inverse().m;
    let nrm = |n: &V3| {
        v3(
            inv[0][0] * n.x + inv[1][0] * n.y + inv[2][0] * n.z,
            inv[0][1] * n.x + inv[1][1] * n.y + inv[2][1] * n.z,
            inv[0][2] * n.x + inv[1][2] * n.y + inv[2][2] * n.z,
        )
        .norm()
    };
    let mut idx = m.idx.clone();
    if x.det() < 0.0 {
        idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
    }
    Mesh {
        pos: m.pos.iter().map(|p| x.apply(*p)).collect(),
        nrm: m.nrm.iter().map(nrm).collect(),
        uv: m.uv.clone(),
        idx,
    }
}

/// Bounds of node `i` in model space.
pub fn bounds(nodes: &[Node], i: usize) -> Aabb {
    let n = &nodes[i];
    let mut b = Aabb::EMPTY;
    match n.inst {
        None => {
            for p in &n.prims {
                let mut own = p.mesh.bounds();
                own.min += n.pos;
                own.max += n.pos;
                b = b.union(&own);
            }
        }
        Some(c) => {
            for p in nodes[c.of].prims.iter().flat_map(|p| &p.mesh.pos) {
                let q = c.xf.apply(*p) + n.pos;
                b = b.union(&Aabb { min: q, max: q });
            }
        }
    }
    b
}

impl Model {
    /// The meshes of node `i`, relative to its `pos`; a copy gets them made on the spot.
    pub fn prims(&self, i: usize) -> Cow<'_, [Prim3]> {
        match self.nodes[i].inst {
            None => Cow::Borrowed(&self.nodes[i].prims),
            Some(c) => Cow::Owned(
                self.nodes[c.of].prims.iter().map(|p| Prim3 { mat: p.mat, mesh: moved(&p.mesh, &c.xf) }).collect(),
            ),
        }
    }

    /// The meshes node `i` shares (its own, or those of the node it copies).
    pub fn source_prims(&self, i: usize) -> &[Prim3] {
        &self.nodes[self.nodes[i].inst.map_or(i, |c| c.of)].prims
    }

    /// The corners of node `i` relative to its `pos`; for a copy without making its meshes.
    pub fn corners(&self, i: usize) -> impl Iterator<Item = V3> + '_ {
        let xf = self.nodes[i].inst.map(|c| c.xf);
        let all = self.source_prims(i).iter().flat_map(|p| p.mesh.pos.iter());
        all.map(move |p| xf.map_or(*p, |x| x.apply(*p)))
    }

    /// Give every copy its own meshes (for work that paints each node on its own: light maps).
    pub fn unshare(&mut self) {
        for i in 0..self.nodes.len() {
            if self.nodes[i].inst.is_some() {
                self.nodes[i].prims = self.prims(i).into_owned();
                self.nodes[i].inst = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trs_gives_the_transform_back() {
        let cases = [
            Xf::rot_xyz(v3(0.0, 90.0, 0.0)),
            Xf::rot_xyz(v3(30.0, -40.0, 170.0)).then(&Xf::scale(v3(2.0, 0.5, 3.0))),
            Xf::scale(v3(-1.0, 1.0, 1.0)),
            Xf::rot_xyz(v3(0.0, 180.0, 0.0)).then(&Xf::scale(v3(1.0, 1.0, -1.0))),
            Xf::translate(v3(1.0, 2.0, 3.0)).then(&Xf::rot_xyz(v3(180.0, 0.0, 0.0))),
        ];
        for x in cases {
            let d = trs(&x).expect("no shear");
            let [qx, qy, qz, qw] = d.q;
            let turn = |p: V3| {
                let u = v3(qx, qy, qz);
                let t = u.cross(p) * 2.0;
                p + t * qw + u.cross(t)
            };
            for p in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.3, -0.2, 0.9)] {
                let got = turn(v3(p.x * d.s.x, p.y * d.s.y, p.z * d.s.z)) + d.t;
                assert!((got - x.apply(p)).len() < 1e-4, "{x:?} {got:?}");
            }
        }
        // a stretch after a turn shears
        assert!(trs(&Xf::scale(v3(2.0, 1.0, 1.0)).then(&Xf::rot_y(45.0))).is_none());
    }
}
