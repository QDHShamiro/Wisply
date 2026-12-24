//! Flat shapes in the plan (x, z): convex polygons cut apart and raised into one closed solid.
//! Roads that cross become disjoint pieces, so no two faces of a town ever lie on each other.

use crate::math::{V3, v3};
use crate::mesh::Raw;
use std::collections::{HashMap, HashSet};

pub(super) type P = [f64; 2];
/// Convex, counter-clockwise in (x, z).
pub(super) type Poly = Vec<P>;

const SNAP: f64 = 2e-4;

pub(super) fn area(p: &[P]) -> f64 {
    let n = p.len();
    (0..n).map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1]).sum::<f64>() / 2.0
}

/// The same corners in counter-clockwise order.
pub(super) fn turned_left(mut p: Poly) -> Poly {
    if area(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// Positive left of the line a -> b.
fn side(a: P, b: P, q: P) -> f64 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    (dx * (q[1] - a[1]) - dz * (q[0] - a[0])) / dx.hypot(dz).max(1e-12)
}

/// The part of `p` on one side of the line a -> b (`sign` 1 = left).
fn clip(p: &[P], a: P, b: P, sign: f64) -> Poly {
    let mut out = Vec::new();
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        let (du, dv) = (side(a, b, u) * sign, side(a, b, v) * sign);
        if du >= -1e-9 {
            out.push(u);
        }
        if (du > 1e-9 && dv < -1e-9) || (du < -1e-9 && dv > 1e-9) {
            let t = du / (du - dv);
            out.push([u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t]);
        }
    }
    out
}

fn bounds(p: &[P]) -> [f64; 4] {
    p.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, q| {
        [b[0].min(q[0]), b[1].max(q[0]), b[2].min(q[1]), b[3].max(q[1])]
    })
}

/// `p` without the convex polygon `q`, as disjoint convex pieces.
pub(super) fn subtract(p: &[P], q: &[P]) -> Vec<Poly> {
    let (a, b) = (bounds(p), bounds(q));
    if a[1] <= b[0] + SNAP || b[1] <= a[0] + SNAP || a[3] <= b[2] + SNAP || b[3] <= a[2] + SNAP {
        return vec![p.to_vec()];
    }
    let mut rest = p.to_vec();
    let mut out = Vec::new();
    for i in 0..q.len() {
        let (u, v) = (q[i], q[(i + 1) % q.len()]);
        let piece = clip(&rest, u, v, -1.0);
        if piece.len() > 2 && area(&piece) > 1e-6 {
            out.push(piece);
        }
        rest = clip(&rest, u, v, 1.0);
        if rest.len() < 3 {
            break;
        }
    }
    // nothing in common: keep `p` in one piece
    if rest.len() < 3 || area(&rest) <= 1e-6 {
        return vec![p.to_vec()];
    }
    out
}

/// What is left of each polygon of `add` after removing `holes` and everything added before it.
/// `None` when the pieces get out of hand.
pub(super) fn disjoint(add: &[Poly], holes: &[Poly], max: usize) -> Option<Vec<Poly>> {
    let mut out = Vec::new();
    for (i, p) in add.iter().enumerate() {
        let mut pieces = vec![p.clone()];
        for q in holes.iter().chain(&add[..i]) {
            pieces = pieces.iter().flat_map(|x| subtract(x, q)).collect();
            if pieces.len() > max {
                return None;
            }
        }
        out.extend(pieces);
        if out.len() > max {
            return None;
        }
    }
    Some(out)
}

/// Corner points shared between pieces.
#[derive(Default)]
struct Weld {
    pts: Vec<P>,
    cells: HashMap<(i64, i64), u32>,
}

impl Weld {
    fn id(&mut self, p: P) -> u32 {
        let (x, z) = ((p[0] / SNAP).round() as i64, (p[1] / SNAP).round() as i64);
        for dx in -1..=1 {
            for dz in -1..=1 {
                if let Some(&i) = self.cells.get(&(x + dx, z + dz)) {
                    return i;
                }
            }
        }
        let i = self.pts.len() as u32;
        self.pts.push(p);
        self.cells.insert((x, z), i);
        i
    }
}

/// A corner of one piece in the middle of a neighbour's edge splits that edge too.
fn split_edges(rings: &mut [Vec<u32>], pts: &[P]) {
    let mut by_x: Vec<u32> = (0..pts.len() as u32).collect();
    by_x.sort_by(|&a, &b| pts[a as usize][0].total_cmp(&pts[b as usize][0]).then(a.cmp(&b)));
    let x_of = |i: u32| pts[i as usize][0];
    for r in rings.iter_mut() {
        let mut full = Vec::with_capacity(r.len());
        for k in 0..r.len() {
            let (ia, ib) = (r[k], r[(k + 1) % r.len()]);
            let (a, b) = (pts[ia as usize], pts[ib as usize]);
            full.push(ia);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let len2 = dx * dx + dz * dz;
            let from = by_x.partition_point(|&i| x_of(i) < a[0].min(b[0]) - SNAP);
            let mut on: Vec<(f64, u32)> = by_x[from..]
                .iter()
                .take_while(|&&i| x_of(i) <= a[0].max(b[0]) + SNAP)
                .filter(|&&i| i != ia && i != ib)
                .filter_map(|&i| {
                    let q = pts[i as usize];
                    let t = ((q[0] - a[0]) * dx + (q[1] - a[1]) * dz) / len2;
                    (t > 0.0 && t < 1.0 && side(a, b, q).abs() < 1.5 * SNAP).then_some((t, i))
                })
                .collect();
            on.sort_by(|a, b| a.0.total_cmp(&b.0));
            full.extend(on.into_iter().map(|p| p.1));
        }
        *r = full;
    }
}

/// The pieces as loops of shared corner numbers.
fn rings_of(pieces: &[Poly], w: &mut Weld) -> Vec<Vec<u32>> {
    pieces
        .iter()
        .map(|p| {
            let mut r: Vec<u32> = p.iter().map(|q| w.id(*q)).collect();
            r.dedup();
            while r.len() > 1 && r.first() == r.last() {
                r.pop();
            }
            r
        })
        .filter(|r| r.len() > 2)
        .collect()
}

/// Forget points only internal pieces used.
fn compact(pos: &[V3], mut tri: Vec<[u32; 3]>) -> Raw {
    let mut map = vec![u32::MAX; pos.len()];
    let mut used = Vec::new();
    for i in tri.iter_mut().flatten() {
        let k = *i as usize;
        if map[k] == u32::MAX {
            map[k] = used.len() as u32;
            used.push(pos[k]);
        }
        *i = map[k];
    }
    Raw { pos: used, tri }
}

/// The disjoint pieces raised from `y0` to `y1` as one watertight mesh: walls only where no
/// neighbour piece continues.
pub(super) fn extrude(pieces: &[Poly], y0: f32, y1: f32) -> Raw {
    let mut w = Weld::default();
    let mut rings = rings_of(pieces, &mut w);
    split_edges(&mut rings, &w.pts);
    let edges: HashSet<(u32, u32)> =
        rings.iter().flat_map(|r| (0..r.len()).map(|k| (r[k], r[(k + 1) % r.len()]))).collect();
    let n = w.pts.len() as u32;
    let mut pos = Vec::new();
    for y in [y1, y0] {
        pos.extend(w.pts.iter().map(|p| v3(p[0] as f32, y, p[1] as f32)));
    }
    let mut tri = Vec::new();
    for r in &rings {
        // a fan from the middle copes with corners that lie on a straight edge
        let c = r.iter().fold([0.0; 2], |c, &i| {
            let p = w.pts[i as usize];
            [c[0] + p[0] / r.len() as f64, c[1] + p[1] / r.len() as f64]
        });
        let top = pos.len() as u32;
        pos.push(v3(c[0] as f32, y1, c[1] as f32));
        pos.push(v3(c[0] as f32, y0, c[1] as f32));
        for k in 0..r.len() {
            let (a, b) = (r[k], r[(k + 1) % r.len()]);
            tri.push([top, b, a]);
            tri.push([top + 1, n + a, n + b]);
            if !edges.contains(&(b, a)) {
                tri.push([a, b, n + b]);
                tri.push([a, n + b, n + a]);
            }
        }
    }
    compact(&pos, tri)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, x1: f64, z0: f64, z1: f64) -> Poly {
        vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
    }

    fn volume(m: &Raw) -> f64 {
        let p = |i: u32| m.pos[i as usize];
        m.tri.iter().map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))) as f64 / 6.0).sum()
    }

    /// Every edge is walked once in each direction.
    fn closed(m: &Raw) -> bool {
        let mut n: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &m.tri {
            for k in 0..3 {
                *n.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
            }
        }
        n.iter().all(|(&(a, b), &c)| c == 1 && n.get(&(b, a)) == Some(&1))
    }

    #[test]
    fn crossing_strips_become_one_closed_solid() {
        let strips = [rect(-20.0, 20.0, -3.0, 3.0), rect(-3.0, 3.0, -20.0, 20.0)];
        let pieces = disjoint(&strips, &[], 100).unwrap();
        let total: f64 = pieces.iter().map(|p| area(p)).sum();
        assert!((total - (2.0 * 240.0 - 36.0)).abs() < 1e-6, "{total}");
        let m = extrude(&pieces, 0.0, 0.5);
        assert!(closed(&m), "open edges");
        assert!((volume(&m) - total * 0.5).abs() < 1e-2, "{}", volume(&m));
    }

    #[test]
    fn a_hole_takes_exactly_its_area() {
        let got = disjoint(&[rect(0.0, 10.0, 0.0, 10.0)], &[rect(2.0, 4.0, 3.0, 7.0)], 100).unwrap();
        assert!((got.iter().map(|p| area(p)).sum::<f64>() - 92.0).abs() < 1e-9);
        assert!(closed(&extrude(&got, 0.0, 1.0)));
    }
}
