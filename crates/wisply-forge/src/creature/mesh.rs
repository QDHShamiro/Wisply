//! From the body field to a watertight game mesh: marching tetrahedra on a rectilinear grid that
//! is finer around head and feet (never leaves a hole or a doubled edge), then a quadric edge
//! collapse down to the triangle budget that spends more of it where the eye looks.

use super::field::Body;
use crate::math::{V3, v3};
use crate::mesh::Raw;
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// A box that wants cells of size `h`.
#[derive(Clone, Copy, Debug)]
pub struct Fine {
    pub lo: V3,
    pub hi: V3,
    pub h: f32,
}

/// Grid coordinates on one axis: `h` wide, narrower near the fine boxes, growing gently between.
fn axis(lo: f32, hi: f32, h: f32, fine: &[(f32, f32, f32)]) -> Vec<f32> {
    let step = |x: f32| fine.iter().fold(h, |s, &(a, b, hf)| s.min(hf + 0.35 * (a - x).max(x - b).max(0.0)));
    let mut out = vec![lo];
    let mut x = lo;
    while x < hi && out.len() < 1500 {
        let s = step(x);
        x += step(x + s).min(s);
        out.push(x);
    }
    out
}

const TETS: [[usize; 4]; 6] = [[0, 1, 3, 7], [0, 3, 2, 7], [0, 2, 6, 7], [0, 6, 4, 7], [0, 4, 5, 7], [0, 5, 1, 7]];

fn corner(q: usize) -> (usize, usize, usize) {
    (q & 1, (q >> 1) & 1, (q >> 2) & 1)
}

/// Sign of the volume of a tet of the unit cube.
fn tet_sign(t: &[usize; 4]) -> f32 {
    let p = t.map(|q| {
        let c = corner(q);
        v3(c.0 as f32, c.1 as f32, c.2 as f32)
    });
    (p[1] - p[0]).dot((p[2] - p[0]).cross(p[3] - p[0])).signum()
}

/// The surface of the field as a closed, outward-facing shell.
pub fn polygonize(body: &Body, h: f32, fine: &[Fine]) -> Raw {
    let b = body.bounds.grow(2.5 * h);
    let ax: [Vec<f32>; 3] = [0, 1, 2].map(|k| {
        let f: Vec<(f32, f32, f32)> = fine.iter().map(|f| (f.lo[k], f.hi[k], f.h)).collect();
        axis(b.min[k], b.max[k], h, &f)
    });
    let n = [ax[0].len(), ax[1].len(), ax[2].len()];
    let at = |i: usize, j: usize, k: usize| v3(ax[0][i], ax[1][j], ax[2][k]);
    let id = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
    // blocks of 4 cells: only those near the surface are sampled finely
    const B: usize = 4;
    let nb = [0, 1, 2].map(|k| (n[k] - 1).div_ceil(B));
    let blocks: Vec<(f32, bool)> = (0..nb[0] * nb[1] * nb[2])
        .into_par_iter()
        .map(|c| {
            let i = [c % nb[0], (c / nb[0]) % nb[1], c / (nb[0] * nb[1])];
            let lo = [0, 1, 2].map(|k| ax[k][i[k] * B]);
            let hi = [0, 1, 2].map(|k| ax[k][((i[k] + 1) * B).min(n[k] - 1)]);
            let (lo, hi) = (v3(lo[0], lo[1], lo[2]), v3(hi[0], hi[1], hi[2]));
            let d = body.dist((lo + hi) * 0.5);
            (d, d.abs() <= 0.8 * (hi - lo).len() + 0.5 * h)
        })
        .collect();
    let mut need = vec![false; n[0] * n[1] * n[2]];
    let mut val = vec![0.0f32; n[0] * n[1] * n[2]];
    let each_block = |f: &mut dyn FnMut(usize, [std::ops::RangeInclusive<usize>; 3])| {
        for c in 0..blocks.len() {
            let i = [c % nb[0], (c / nb[0]) % nb[1], c / (nb[0] * nb[1])];
            f(c, [0, 1, 2].map(|k| i[k] * B..=((i[k] + 1) * B).min(n[k] - 1)));
        }
    };
    each_block(&mut |c, [x, y, z]| {
        for k in z.clone() {
            for j in y.clone() {
                for i in x.clone() {
                    val[id(i, j, k)] = if blocks[c].0 < 0.0 { -1.0 } else { 1.0 };
                    need[id(i, j, k)] |= blocks[c].1;
                }
            }
        }
    });
    val.par_chunks_mut(n[0] * n[1]).enumerate().for_each(|(k, slice)| {
        for (s, v) in slice.iter_mut().enumerate() {
            if need[k * n[0] * n[1] + s] {
                let d = body.dist(at(s % n[0], s / n[0], k));
                // a sample exactly on the surface would fold two sheets into one point
                *v = if d == 0.0 { 1e-7 } else { d };
            }
        }
    });
    let signs: [f32; 6] = std::array::from_fn(|t| tet_sign(&TETS[t]));
    let mut raw = Raw::default();
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for k in 0..n[2] - 1 {
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let nodes: [usize; 8] = std::array::from_fn(|q| {
                    let c = corner(q);
                    id(i + c.0, j + c.1, k + c.2)
                });
                let inside = nodes.iter().filter(|&&x| val[x] < 0.0).count();
                if inside == 0 || inside == 8 {
                    continue;
                }
                let pos: [V3; 8] = std::array::from_fn(|q| {
                    let c = corner(q);
                    at(i + c.0, j + c.1, k + c.2)
                });
                for (ti, t) in TETS.iter().enumerate() {
                    // inside corners first; every swap turns the tet over
                    let mut v = *t;
                    let mut sign = signs[ti];
                    let mut m = 0;
                    for s in 0..4 {
                        if val[nodes[v[s]]] < 0.0 {
                            if s != m {
                                v.swap(s, m);
                                sign = -sign;
                            }
                            m += 1;
                        }
                    }
                    if m == 0 || m == 4 {
                        continue;
                    }
                    let mut cross = |a: usize, b: usize| -> u32 {
                        let (na, nb) = (nodes[v[a]], nodes[v[b]]);
                        let key = (na.min(nb) as u32, na.max(nb) as u32);
                        *edges.entry(key).or_insert_with(|| {
                            let (lo, hi) = if na < nb { (v[a], v[b]) } else { (v[b], v[a]) };
                            let (fa, fb) = (val[nodes[lo]], val[nodes[hi]]);
                            let s = (fa / (fa - fb)).clamp(0.04, 0.96);
                            raw.pos.push(pos[lo].lerp(pos[hi], s));
                            raw.pos.len() as u32 - 1
                        })
                    };
                    let tris: &[[u32; 3]] = &match m {
                        1 => vec![[cross(0, 1), cross(0, 2), cross(0, 3)]],
                        3 => vec![[cross(3, 0), cross(3, 1), cross(3, 2)]],
                        _ => {
                            let (ik, il, jl, jk) = (cross(0, 2), cross(0, 3), cross(1, 3), cross(1, 2));
                            vec![[ik, il, jl], [ik, jl, jk]]
                        }
                    };
                    for &[a, b, c] in tris {
                        raw.tri.push(if sign > 0.0 { [a, b, c] } else { [a, c, b] });
                    }
                }
            }
        }
    }
    raw
}

#[derive(Clone, Copy, Default)]
struct Quad([f64; 10]);

impl Quad {
    fn plane(n: V3, p: V3, w: f64) -> Quad {
        let (a, b, c) = (n.x as f64, n.y as f64, n.z as f64);
        let d = -(a * p.x as f64 + b * p.y as f64 + c * p.z as f64);
        Quad([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d].map(|x| x * w))
    }
    fn add(&mut self, o: &Quad) {
        for k in 0..10 {
            self.0[k] += o.0[k];
        }
    }
    fn err(&self, p: V3) -> f64 {
        let [a, b, c, d, e, f, g, h, i, j] = self.0;
        let (x, y, z) = (p.x as f64, p.y as f64, p.z as f64);
        x * (a * x + 2.0 * (b * y + c * z + d)) + y * (e * y + 2.0 * (f * z + g)) + z * (h * z + 2.0 * i) + j
    }
}

/// Collapse edges of a closed mesh until at most `target` triangles are left. `weight` says how
/// much a place matters: a high value keeps small triangles there.
pub fn simplify(raw: &mut Raw, target: usize, weight: &(dyn Fn(V3) -> f32 + Sync)) {
    let nv = raw.pos.len();
    let mut live = raw.tri.len();
    if live <= target {
        return;
    }
    let mut pos = std::mem::take(&mut raw.pos);
    let mut tris = std::mem::take(&mut raw.tri);
    let mut alive = vec![true; tris.len()];
    let w: Vec<f32> = pos.par_iter().map(|p| weight(*p)).collect();
    let mut q = vec![Quad::default(); nv];
    let mut faces: Vec<Vec<u32>> = vec![Vec::new(); nv];
    for (i, t) in tris.iter().enumerate() {
        let p = t.map(|v| pos[v as usize]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        let area = n.len();
        for &v in t {
            faces[v as usize].push(i as u32);
            if area > 1e-20 {
                q[v as usize].add(&Quad::plane(n / area, p[0], 1.0));
            }
        }
    }
    let mut stamp = vec![0u32; nv];
    // cost of an edge and the best place for the merged vertex
    let cost = |q: &[Quad], pos: &[V3], a: u32, b: u32| -> (u32, V3) {
        let (au, bu) = (a as usize, b as usize);
        let mut s = q[au];
        s.add(&q[bu]);
        let (pa, pb) = (pos[au], pos[bu]);
        let mut best = (f64::MAX, pa);
        for p in [(pa + pb) * 0.5, pa, pb] {
            let e = s.err(p);
            if e < best.0 {
                best = (e, p);
            }
        }
        let l = (pb - pa).dot(pb - pa);
        let c = (best.0.max(0.0) as f32 + 0.004 * l) * w[au].max(w[bu]);
        // non-negative floats sort like their bits
        (c.max(0.0).to_bits(), best.1)
    };
    let mut heap = BinaryHeap::with_capacity(tris.len() * 2);
    for t in &tris {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            if a < b {
                heap.push(Reverse((cost(&q, &pos, a, b).0, a, b, 0u32, 0u32)));
            }
        }
    }
    let mut seen = vec![0u32; nv];
    let mut tick = 0u32;
    while live > target {
        let Some(Reverse((_, a, b, sa, sb))) = heap.pop() else { break };
        let (au, bu) = (a as usize, b as usize);
        if stamp[au] != sa || stamp[bu] != sb {
            continue;
        }
        let shared = faces[au].iter().filter(|&&t| alive[t as usize] && tris[t as usize].contains(&b)).count();
        if shared != 2 {
            continue;
        }
        // link condition: the two ends share exactly the two opposite corners
        tick += 2;
        for &t in &faces[au] {
            if alive[t as usize] {
                for &x in &tris[t as usize] {
                    seen[x as usize] = tick - 1;
                }
            }
        }
        let mut common = 0;
        for &t in &faces[bu] {
            if alive[t as usize] {
                for &x in &tris[t as usize] {
                    if x != a && x != b && seen[x as usize] == tick - 1 {
                        seen[x as usize] = tick;
                        common += 1;
                    }
                }
            }
        }
        if common != 2 {
            continue;
        }
        let np = cost(&q, &pos, a, b).1;
        // no face may turn over
        let flips = [(a, b), (b, a)].iter().any(|&(v, other)| {
            faces[v as usize].iter().any(|&t| {
                let tt = tris[t as usize];
                if !alive[t as usize] || tt.contains(&other) {
                    return false;
                }
                let p = tt.map(|x| pos[x as usize]);
                let p2 = tt.map(|x| if x == v { np } else { pos[x as usize] });
                let n0 = (p[1] - p[0]).cross(p[2] - p[0]);
                let n1 = (p2[1] - p2[0]).cross(p2[2] - p2[0]);
                let e2: f32 = (0..3).map(|k| (p2[(k + 1) % 3] - p2[k]).dot(p2[(k + 1) % 3] - p2[k])).sum();
                let quality = 3.464 * n1.len() / e2.max(1e-30);
                n0.len() > 1e-12 && (n0.norm().dot(n1.norm()) < 0.25 || quality < 0.04)
            })
        });
        if flips {
            continue;
        }
        let moved = std::mem::take(&mut faces[bu]);
        faces[au].retain(|&t| alive[t as usize]);
        for t in moved {
            let tu = t as usize;
            if !alive[tu] {
                continue;
            }
            if tris[tu].contains(&a) {
                alive[tu] = false;
                live -= 1;
            } else {
                for x in tris[tu].iter_mut() {
                    if *x == b {
                        *x = a;
                    }
                }
                faces[au].push(t);
            }
        }
        faces[au].retain(|&t| alive[t as usize]);
        pos[au] = np;
        let qb = q[bu];
        q[au].add(&qb);
        stamp[au] += 1;
        stamp[bu] += 1;
        tick += 1;
        seen[au] = tick;
        for &t in &faces[au] {
            for &x in &tris[t as usize] {
                if seen[x as usize] != tick {
                    seen[x as usize] = tick;
                    let (c, _) = cost(&q, &pos, a, x);
                    heap.push(Reverse((c, a, x, stamp[au], stamp[x as usize])));
                }
            }
        }
    }
    let mut remap = vec![u32::MAX; nv];
    for (i, t) in tris.iter_mut().enumerate() {
        if !alive[i] {
            continue;
        }
        let mut nt = [0u32; 3];
        for (k, &v) in t.iter().enumerate() {
            if remap[v as usize] == u32::MAX {
                remap[v as usize] = raw.pos.len() as u32;
                raw.pos.push(pos[v as usize]);
            }
            nt[k] = remap[v as usize];
        }
        raw.tri.push(nt);
    }
    pos.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creature::field::{Layers, Prim, Tag};

    #[test]
    fn a_carved_blend_stays_closed_at_any_budget() {
        let mut l = Layers::default();
        let (a, b) = (v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        l.add.push(Prim::cone(a, b, 0.3, 0.2, 1.3, 0.1, 0, Tag::Torso));
        l.add.push(Prim::cone(b, v3(0.0, 0.6, 1.4), 0.2, 0.05, 1.0, 0.08, 0, Tag::Neck));
        // a thin slit and a socket: the places where grids like to pinch
        l.cut.push(Prim::oval(v3(0.0, 0.0, -0.2), v3(0.0, 0.0, 1.0), v3(0.5, 0.02, 0.3), 0.005, 0, Tag::Mouth));
        l.cut.push(Prim::oval(v3(0.27, 0.1, 0.5), v3(1.0, 0.0, 0.0), v3(0.08, 0.08, 0.08), 0.01, 0, Tag::Socket));
        let body = Body::new(l);
        let fine = [Fine { lo: v3(-0.4, -0.4, -0.3), hi: v3(0.4, 0.4, 0.2), h: 0.012 }];
        let mut r = polygonize(&body, 0.03, &fine);
        assert!(r.is_closed(), "shell not closed");
        assert!(r.volume() > 0.1, "volume {}", r.volume());
        let v0 = r.volume();
        simplify(&mut r, 1500, &|_| 1.0);
        assert!(r.tri_count() <= 1500, "{} tris", r.tri_count());
        assert!(r.is_closed(), "shell not closed after simplifying");
        assert!((r.volume() - v0).abs() < 0.03 * v0, "volume {} -> {}", v0, r.volume());
        // the vertical radius is the wider one
        let bb = r.bounds();
        assert!(bb.max.y > 0.3 && bb.max.x < 0.3, "{bb:?}");
    }
}
