//! The triangles of a model for the film renderer, and where their corners are at a given moment.

use super::Nature;
use super::motion::NodeMove;
use super::water::Waves;
use crate::math::{Aabb, V3, hash32, v3};
use crate::pipeline::{Model, Prim3};
use rayon::prelude::*;
use std::f32::consts::TAU;
use std::ops::Range;

/// What a triangle is drawn as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Solid,
    /// seen through
    Glass,
    Water(u16),
    Fall(u16),
}

pub struct Geo {
    pos: Vec<V3>,
    nrm: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
    pub tan: Vec<[f32; 4]>,
    /// bone weights of the vertices of skinned nodes
    weights: Vec<Vec<[(u16, f32); 4]>>,
    nodes: Vec<Range<usize>>,
    /// the water a node is the surface of
    wet: Vec<Option<usize>>,
    pub tri: Vec<[u32; 3]>,
    pub mat: Vec<u32>,
    pub kind: Vec<Kind>,
}

/// Corners and normals at one moment.
pub struct Pose {
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
}

/// Most triangles of a film.
pub const MAX_TRIS: usize = 6_000_000;

impl Geo {
    /// `moved`: the nodes whose skin is moved by its bones.
    pub fn new(model: &Model, n: &Nature, moved: &[usize]) -> Geo {
        let mut g = Geo {
            pos: Vec::new(),
            nrm: Vec::new(),
            uv: Vec::new(),
            tan: Vec::new(),
            weights: Vec::new(),
            nodes: Vec::new(),
            wet: Vec::new(),
            tri: Vec::new(),
            mat: Vec::new(),
            kind: Vec::new(),
        };
        let furry: Vec<Vec<usize>> = n.furs.iter().map(|f| super::motion::nodes_of(model, &f.target)).collect();
        for (i, node) in model.nodes.iter().enumerate() {
            // a copy has no meshes of its own: without this a film shows only the first of them
            let prims = model.prims(i);
            let start = g.pos.len();
            let water = n.water.iter().position(|w| w.node == node.name);
            let fall = n.falls.iter().position(|w| w.node == node.name);
            for p in prims.iter() {
                let base = g.pos.len() as u32;
                let m = &p.mesh;
                g.pos.extend(m.pos.iter().map(|v| *v + node.pos));
                g.nrm.extend_from_slice(&m.nrm);
                g.nrm.resize(g.pos.len(), v3(0.0, 1.0, 0.0));
                g.uv.extend_from_slice(&m.uv);
                g.uv.resize(g.pos.len(), [0.0; 2]);
                g.tan.extend(crate::export::tangents(m, true));
                g.tan.resize(g.pos.len(), [0.0; 4]);
                let kind = match (water, fall) {
                    (Some(i), _) => Kind::Water(i as u16),
                    (_, Some(i)) => Kind::Fall(i as u16),
                    _ if model.mats.get(p.mat).is_some_and(|m| m.base[3] < 0.999) => Kind::Glass,
                    _ => Kind::Solid,
                };
                for t in m.idx.chunks_exact(3) {
                    if t.iter().all(|&i| (i as usize) < m.pos.len()) {
                        g.tri.push([base + t[0], base + t[1], base + t[2]]);
                        g.mat.push(p.mat as u32);
                        g.kind.push(kind);
                    }
                }
            }
            for (k, f) in n.furs.iter().enumerate() {
                if furry[k].contains(&g.nodes.len()) {
                    g.coat(f, &prims, node.pos, hash32(f.seed ^ hash32(g.nodes.len() as u32)));
                }
            }
            g.nodes.push(start..g.pos.len());
            g.wet.push(water);
        }
        g.weights = model
            .nodes
            .par_iter()
            .enumerate()
            .map(|(i, node)| {
                match &node.skin {
                    Some(s) if moved.contains(&i) => {
                        // strands move with the skin they are next to
                        let pts: Vec<V3> = g.pos[g.nodes[i].clone()].iter().map(|p| *p - node.pos).collect();
                        s.weights_for(&pts)
                    }
                    _ => Vec::new(),
                }
            })
            .collect();
        g
    }

    /// Fur on the solid triangles of one node, which was just added.
    fn coat(&mut self, f: &super::Fur, prims: &[Prim3], at: V3, seed: u32) {
        for p in prims {
            let m = &p.mesh;
            let root = |i: u32| {
                let i = i as usize;
                super::fur::Root {
                    p: m.pos[i] + at,
                    n: m.nrm.get(i).copied().unwrap_or(v3(0.0, 1.0, 0.0)),
                    uv: m.uv.get(i).copied().unwrap_or([0.0; 2]),
                }
            };
            let tris: Vec<_> = m
                .idx
                .chunks_exact(3)
                .filter(|t| t.iter().all(|&i| (i as usize) < m.pos.len()))
                .map(|t| [root(t[0]), root(t[1]), root(t[2])])
                .collect();
            super::fur::grow(f, &tris, seed, |_, corners, faces| {
                if self.tri.len() + faces.len() > MAX_TRIS {
                    return;
                }
                let base = self.pos.len() as u32;
                for c in corners {
                    self.pos.push(c.p);
                    self.nrm.push(c.n);
                    self.uv.push(c.uv);
                    self.tan.push([0.0; 4]);
                }
                for t in faces {
                    self.tri.push([base + t[0], base + t[1], base + t[2]]);
                    self.mat.push(p.mat as u32);
                    self.kind.push(Kind::Solid);
                }
            });
        }
    }

    /// The room of all corners that are not water, over all the given moments.
    pub fn solid_bounds(&self, poses: &[Pose]) -> Aabb {
        let mut wet = vec![false; self.pos.len()];
        for (t, k) in self.tri.iter().zip(&self.kind) {
            if matches!(k, Kind::Water(_) | Kind::Fall(_)) {
                t.iter().for_each(|&i| wet[i as usize] = true);
            }
        }
        let mut b = Aabb::EMPTY;
        for p in poses {
            p.pos.iter().zip(&wet).filter(|x| !x.1).for_each(|x| b.add(*x.0));
        }
        b
    }

    /// Height of the flat bed close under each water (a flooded street), if it has one.
    pub fn beds(&self, waters: usize) -> Vec<Option<f32>> {
        const N: usize = 12;
        let of = |k: usize| self.kind.iter().zip(&self.tri).filter(move |x| *x.0 == Kind::Water(k as u16));
        (0..waters)
            .map(|k| {
                let mut room = Aabb::EMPTY;
                of(k).for_each(|(_, t)| t.iter().for_each(|&i| room.add(self.pos[i as usize])));
                if room.is_empty() {
                    return None;
                }
                let (size, top) = (room.size(), room.max.y);
                let mut high = vec![f32::NEG_INFINITY; N * N];
                for (t, _) in self.tri.iter().zip(&self.kind).filter(|x| *x.1 == Kind::Solid) {
                    let [a, b, c] = t.map(|i| self.pos[i as usize]);
                    let low = |f: fn(V3) -> f32| f(a).min(f(b)).min(f(c));
                    let most = |f: fn(V3) -> f32| f(a).max(f(b)).max(f(c));
                    let apart = low(|p| p.x) > room.max.x || most(|p| p.x) < room.min.x;
                    if apart || low(|p| p.z) > room.max.z || most(|p| p.z) < room.min.z || most(|p| p.y) > top {
                        continue;
                    }
                    let area = (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
                    if area.abs() < 1e-9 {
                        continue;
                    }
                    for (i, h) in high.iter_mut().enumerate() {
                        let x = room.min.x + size.x * ((i % N) as f32 + 0.5) / N as f32;
                        let z = room.min.z + size.z * ((i / N) as f32 + 0.5) / N as f32;
                        let u = ((x - a.x) * (c.z - a.z) - (z - a.z) * (c.x - a.x)) / area;
                        let v = ((b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x)) / area;
                        if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                            *h = h.max(a.y + (b.y - a.y) * u + (c.y - a.y) * v);
                        }
                    }
                }
                // the height most of the places share
                let near = |y: f32| high.iter().filter(|h| (**h - y).abs() < 0.01).count();
                let bed = high.iter().copied().filter(|h| h.is_finite()).max_by_key(|&y| near(y))?;
                (near(bed) * 5 >= N * N * 2).then_some(bed)
            })
            .collect()
    }

    /// Corners at second `t` of a film of `total` seconds.
    pub fn pose(&self, moves: &[NodeMove], waves: &[Waves], t: f32, total: f32) -> Pose {
        let mut pos = self.pos.clone();
        let mut nrm = self.nrm.clone();
        let mut ps: &mut [V3] = &mut pos;
        let mut ns: &mut [V3] = &mut nrm;
        let mut jobs = Vec::new();
        for (i, r) in self.nodes.iter().enumerate() {
            let (p, rest) = ps.split_at_mut(r.len());
            let (n, rest_n) = ns.split_at_mut(r.len());
            (ps, ns) = (rest, rest_n);
            jobs.push((i, p, n));
        }
        jobs.into_par_iter().for_each(|(i, pos, nrm)| {
            let m = &moves[i];
            if let Some(w) = self.wet[i].and_then(|k| waves.get(k)) {
                // the mesh is the surface at second 0
                for p in pos.iter_mut() {
                    p.y += w.at(p.x, p.z, t, false).0 - w.at(p.x, p.z, 0.0, false).0;
                }
            }
            if let Some(bones) = &m.bones {
                super::gait::bend(bones, &self.weights[i], pos, nrm);
            }
            if let Some(s) = m.sway {
                // one gust every few seconds, a whole number of them in the film
                let c = (total * 0.35).round().max(1.0);
                let a = t / total * TAU * c;
                for p in pos.iter_mut() {
                    let w = ((p.y - s.base) / s.height).clamp(0.0, 1.0);
                    let bend = s.amp * w * w;
                    let gust = (a + s.phase + (p.x + p.z) * 0.35).sin() + 0.35 * (3.0 * a + s.phase * 2.0 + p.x).sin();
                    let flutter = 0.12 * (9.0 * a + p.x * 23.0 + p.y * 17.0 + p.z * 29.0).sin();
                    p.x += bend * (gust + flutter);
                    p.z += bend * (0.45 * (a + s.phase + 1.3).sin() + flutter);
                    p.y += bend * flutter * 0.5;
                }
            }
            if m.rigid != crate::motion::Rigid::STILL {
                for (p, n) in pos.iter_mut().zip(nrm.iter_mut()) {
                    *p = m.rigid.apply(*p);
                    *n = crate::anim::rotate(m.rigid.q, *n);
                }
            }
        });
        Pose { pos, nrm }
    }
}
