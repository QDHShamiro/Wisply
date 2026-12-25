//! Exact 2D booleans of outlines: every edge is cut where another one meets it, and only the pieces stay
//! that have the shape on one side and nothing on the other. Corners and straight edges keep their
//! coordinates to the last digit, so a wall with an arch cut into it is as wide as the file says.

use crate::scene::{Op, signed_area};
use std::collections::HashMap;

type P2 = [f32; 2];
type D2 = [f64; 2];

/// More edges than this are left to the traced outline.
const MAX_EDGES: usize = 20_000;

fn sub(a: D2, b: D2) -> D2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: D2, b: D2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: D2, b: D2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// Points closer than `tol` are one point; the first one keeps its place.
struct Points {
    tol: f64,
    at: Vec<D2>,
    cells: HashMap<(i64, i64), Vec<u32>>,
}

impl Points {
    fn id(&mut self, p: D2) -> u32 {
        let c = |v: f64| (v / (self.tol * 2.0)).floor() as i64;
        let (x, y) = (c(p[0]), c(p[1]));
        for i in x - 1..=x + 1 {
            for j in y - 1..=y + 1 {
                for &k in self.cells.get(&(i, j)).into_iter().flatten() {
                    let d = sub(self.at[k as usize], p);
                    if dot(d, d) <= self.tol * self.tol {
                        return k;
                    }
                }
            }
        }
        let k = self.at.len() as u32;
        self.at.push(p);
        self.cells.entry((x, y)).or_default().push(k);
        k
    }
}

/// One edge of an outline and the points that cut it.
struct Edge {
    a: u32,
    b: u32,
    lo: D2,
    hi: D2,
    cuts: Vec<(f64, u32)>,
}

/// Where `p` lies along the edge, if it lies on it and is none of its ends.
fn on_edge(at: &[D2], e: &Edge, p: u32, tol: f64) -> Option<f64> {
    if p == e.a || p == e.b {
        return None;
    }
    let (a, q) = (at[e.a as usize], at[p as usize]);
    let d = sub(at[e.b as usize], a);
    let l2 = dot(d, d);
    let t = dot(sub(q, a), d) / l2;
    (t > 0.0 && t < 1.0 && cross(d, sub(q, a)).abs() <= tol * l2.sqrt()).then_some(t)
}

/// Cuts both edges where they meet.
fn meet(pts: &mut Points, e: &mut [Edge], i: usize, j: usize) {
    let tol = pts.tol;
    let mut touch = false;
    for (i, j) in [(i, j), (j, i)] {
        for p in [e[j].a, e[j].b] {
            touch |= p == e[i].a || p == e[i].b;
            if let Some(t) = on_edge(&pts.at, &e[i], p, tol) {
                e[i].cuts.push((t, p));
                touch = true;
            }
        }
    }
    if touch {
        return;
    }
    let [a, b, c, d] = [e[i].a, e[i].b, e[j].a, e[j].b].map(|k| pts.at[k as usize]);
    let (r, s) = (sub(b, a), sub(d, c));
    let k = cross(r, s);
    if k == 0.0 {
        return;
    }
    let (t, u) = (cross(sub(c, a), s) / k, cross(sub(c, a), r) / k);
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) {
        return;
    }
    let p = pts.id([a[0] + r[0] * t, a[1] + r[1] * t]);
    for (i, t) in [(i, t), (j, u)] {
        if p != e[i].a && p != e[i].b {
            e[i].cuts.push((t, p));
        }
    }
}

/// An outline as the numbers of its points, with its box.
struct Ring {
    op: Op,
    at: Vec<D2>,
    lo: D2,
    hi: D2,
}

impl Ring {
    fn holds(&self, p: D2) -> bool {
        if p[0] < self.lo[0] || p[0] > self.hi[0] || p[1] < self.lo[1] || p[1] > self.hi[1] {
            return false;
        }
        let mut inside = false;
        let mut b = self.at[self.at.len() - 1];
        for &a in &self.at {
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                inside = !inside;
            }
            b = a;
        }
        inside
    }
}

fn holds(rings: &[Ring], p: D2) -> bool {
    rings.iter().fold(false, |s, r| match r.op {
        Op::Add => s || r.holds(p),
        Op::Sub => s && !r.holds(p),
        Op::Int => s && r.holds(p),
    })
}

/// A number that grows with the direction of `d`, 0..4 once around.
fn turn(d: D2) -> f64 {
    let s = d[1] / (d[0].abs() + d[1].abs());
    match (d[0] < 0.0, d[1] < 0.0) {
        (true, _) => 2.0 - s,
        (false, true) => 4.0 + s,
        _ => s,
    }
}

/// Closed loops of outlines that are added, cut and intersected in this order: outer loops
/// counter-clockwise, holes clockwise. `None` when the outlines are too tangled for it.
pub fn loops(items: &[(Op, Vec<P2>)]) -> Option<Vec<Vec<P2>>> {
    let all = || items.iter().flat_map(|(_, p)| p).map(|p| [p[0] as f64, p[1] as f64]);
    if all().count() > MAX_EDGES || all().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in all() {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let size = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let far = lo.iter().chain(&hi).fold(0.0f64, |m, v| m.max(v.abs()));
    let tol = (size * 1e-6).max(far * 2.5e-7);
    if size.is_nan() || size <= 0.0 {
        return None;
    }
    let mut pts = Points { tol, at: vec![], cells: HashMap::new() };
    let (mut rings, mut edges) = (vec![], vec![]);
    for (op, p) in items {
        let mut ids: Vec<u32> = p.iter().map(|p| pts.id([p[0] as f64, p[1] as f64])).collect();
        ids.dedup();
        while ids.len() > 1 && ids.first() == ids.last() {
            ids.pop();
        }
        if ids.len() < 3 {
            if *op == Op::Int {
                return Some(vec![]);
            }
            continue;
        }
        let at: Vec<D2> = ids.iter().map(|&i| pts.at[i as usize]).collect();
        let edge = |i: usize| (at[i], at[(i + 1) % at.len()]);
        for i in 0..at.len() {
            let (a, b) = edge(i);
            edges.push(Edge {
                a: ids[i],
                b: ids[(i + 1) % ids.len()],
                lo: [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol],
                hi: [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol],
                cuts: vec![],
            });
        }
        let least = |k: usize| at.iter().fold(f64::MAX, |m, p| m.min(p[k]));
        let most = |k: usize| at.iter().fold(f64::MIN, |m, p| m.max(p[k]));
        let (lo, hi) = ([least(0), least(1)], [most(0), most(1)]);
        rings.push(Ring { op: *op, at, lo, hi });
    }
    edges.sort_by(|a, b| a.lo[0].total_cmp(&b.lo[0]));
    for i in 0..edges.len() {
        for j in i + 1..edges.len() {
            if edges[j].lo[0] > edges[i].hi[0] {
                break;
            }
            if edges[j].lo[1] <= edges[i].hi[1] && edges[i].lo[1] <= edges[j].hi[1] {
                meet(&mut pts, &mut edges, i, j);
            }
        }
    }
    let mut pieces: Vec<(u32, u32)> = vec![];
    for e in &mut edges {
        e.cuts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut a = e.a;
        for b in e.cuts.iter().map(|c| c.1).chain([e.b]) {
            if a != b {
                pieces.push((a.min(b), a.max(b)));
            }
            a = b;
        }
    }
    pieces.sort_unstable();
    pieces.dedup();
    // the pieces that are an edge of the result, with the shape on their left
    let at = &pts.at;
    let mut out: Vec<Vec<(u32, bool)>> = vec![vec![]; at.len()];
    for (a, b) in pieces {
        let (p, q) = (at[a as usize], at[b as usize]);
        let d = sub(q, p);
        let k = tol * 3.0 / dot(d, d).sqrt();
        let side = |s: f64| holds(&rings, [(p[0] + q[0]) / 2.0 - d[1] * k * s, (p[1] + q[1]) / 2.0 + d[0] * k * s]);
        match (side(1.0), side(-1.0)) {
            (true, false) => out[a as usize].push((b, false)),
            (false, true) => out[b as usize].push((a, false)),
            _ => {}
        }
    }
    let mut found = vec![];
    for s in 0..out.len() {
        for first in 0..out[s].len() {
            if out[s][first].1 {
                continue;
            }
            let (mut v, mut k) = (s, first);
            let mut ring: Vec<D2> = vec![];
            loop {
                out[v][k].1 = true;
                ring.push(at[v]);
                let w = out[v][k].0 as usize;
                // where outlines touch in a point, the way on is the one that keeps the shape on the left
                let back = turn(sub(at[v], at[w]));
                let angle = |o: &(u32, bool)| {
                    let a = (back - turn(sub(at[o.0 as usize], at[w]))).rem_euclid(4.0);
                    if a < 1e-9 { 4.0 } else { a }
                };
                let next = (0..out[w].len()).min_by(|&a, &b| angle(&out[w][a]).total_cmp(&angle(&out[w][b])))?;
                if (w, next) == (s, first) {
                    break;
                }
                if out[w][next].1 {
                    return None;
                }
                (v, k) = (w, next);
            }
            let ring = straight(&ring, tol * 2.0);
            let round: f64 =
                (0..ring.len()).map(|i| sub(ring[(i + 1) % ring.len()], ring[i])).map(|d| dot(d, d).sqrt()).sum();
            let ring: Vec<P2> = ring.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
            if ring.len() >= 3 && signed_area(&ring).abs() as f64 > round * tol * 4.0 {
                found.push(ring);
            }
        }
    }
    Some(found)
}

/// Without the points in the middle of a straight edge.
fn straight(p: &[D2], tol: f64) -> Vec<D2> {
    let flat = |a: D2, b: D2, c: D2| {
        let (d, e) = (sub(c, a), sub(b, a));
        let l = dot(d, d).sqrt();
        l > 0.0 && cross(d, e).abs() <= tol * l && dot(d, e) >= 0.0 && dot(d, e) <= l * l
    };
    let mut out: Vec<D2> = vec![];
    for &q in p {
        while out.len() > 1 && flat(out[out.len() - 2], out[out.len() - 1], q) {
            out.pop();
        }
        out.push(q);
    }
    while out.len() > 3 && flat(out[out.len() - 2], out[out.len() - 1], out[0]) {
        out.pop();
    }
    if out.len() > 3 && flat(out[out.len() - 1], out[0], out[1]) {
        out.remove(0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    fn round(x: f32, y: f32, r: f32, n: usize) -> Vec<P2> {
        let at = |i: usize| (i as f32 / n as f32 * std::f32::consts::TAU).sin_cos();
        (0..n).map(|i| [x + r * at(i).1, y + r * at(i).0]).collect()
    }

    fn area(l: &[Vec<P2>]) -> f32 {
        l.iter().map(|l| signed_area(l)).sum()
    }

    #[test]
    fn a_cut_through_the_edge_keeps_every_other_corner() {
        let l = loops(&[(Op::Add, rect(-6.0, 0.0, 6.0, 4.0)), (Op::Sub, round(0.0, 0.0, 3.0, 64))]).unwrap();
        assert_eq!(l.len(), 1);
        for c in [[-6.0, 0.0], [6.0, 0.0], [6.0, 4.0], [-6.0, 4.0]] {
            assert!(l[0].contains(&c), "{c:?} is gone");
        }
        assert_eq!(l[0].len(), 4 + 33);
    }

    #[test]
    fn flush_outlines_become_one() {
        // side by side, one on the other, and a cut that ends flush with the edge
        let l = loops(&[(Op::Add, rect(0.0, 0.0, 0.3, 0.1)), (Op::Add, rect(0.3, 0.0, 0.7, 0.1))]).unwrap();
        assert_eq!(l, vec![rect(0.0, 0.0, 0.7, 0.1)]);
        let l = loops(&[(Op::Add, rect(0.0, 0.0, 1.0, 1.0)), (Op::Sub, rect(0.2, 0.5, 0.4, 1.0))]).unwrap();
        assert_eq!((l.len(), l[0].len()), (1, 8));
        assert!((area(&l) - 0.9).abs() < 1e-6);
        assert_eq!(loops(&[(Op::Add, rect(0.0, 0.0, 1.0, 1.0)), (Op::Sub, rect(0.0, 0.0, 1.0, 1.0))]), Some(vec![]));
    }

    #[test]
    fn a_frame_of_four_bars_has_a_hole() {
        let bars =
            [rect(0.0, 0.0, 1.0, 0.1), rect(0.0, 0.9, 1.0, 1.0), rect(0.0, 0.0, 0.1, 1.0), rect(0.9, 0.0, 1.0, 1.0)];
        let l = loops(&bars.map(|b| (Op::Add, b))).unwrap();
        assert_eq!(l.iter().map(|l| (l.len(), signed_area(l) > 0.0)).collect::<Vec<_>>(), [(4, true), (4, false)]);
        assert!((area(&l) - 0.36).abs() < 1e-6);
    }

    #[test]
    fn the_order_counts() {
        let [a, b] = [rect(0.0, 0.0, 1.0, 1.0), rect(0.5, 0.0, 1.5, 1.0)];
        let l = loops(&[(Op::Add, a.clone()), (Op::Sub, b.clone()), (Op::Add, rect(0.6, 0.2, 0.8, 0.4))]).unwrap();
        assert_eq!(l.len(), 2);
        assert!((area(&loops(&[(Op::Add, a), (Op::Int, b)]).unwrap()) - 0.5).abs() < 1e-6);
    }

    /// The loops hold the same points as the outlines they were made from.
    #[test]
    fn like_asking_every_outline() {
        let mut seed = 7u32;
        let mut rnd = |n: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % n
        };
        let mut tangled = 0;
        for case in 0..4000 {
            let items: Vec<(Op, Vec<P2>)> = (0..2 + rnd(5))
                .map(|i| {
                    let op = if i == 0 {
                        Op::Add
                    } else {
                        [Op::Add, Op::Sub, Op::Sub, Op::Int][rnd(if case % 3 == 0 { 4 } else { 3 }) as usize]
                    };
                    // a coarse grid, so that edges and corners meet often
                    let mut g = |n: u32| rnd(n) as f32 * 0.1;
                    let (x, y, w, h) = (g(12), g(12), g(8) + 0.1, g(8) + 0.1);
                    let p = match rnd(4) {
                        0 | 1 => rect(x, y, x + w, y + h),
                        2 => round(x, y, w, 8 + rnd(40) as usize),
                        _ => vec![[x, y], [x + w, y], [x, y + h]],
                    };
                    (op, p)
                })
                .collect();
            let Some(l) = loops(&items) else {
                tangled += 1;
                continue;
            };
            let ring = |op, p: &Vec<P2>| {
                let at: Vec<D2> = p.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
                Ring { op, at, lo: [f64::MIN; 2], hi: [f64::MAX; 2] }
            };
            let was: Vec<Ring> = items.iter().map(|(op, p)| ring(*op, p)).collect();
            let is: Vec<Ring> = l.iter().map(|p| ring(Op::Add, p)).collect();
            for i in 0..45 {
                for j in 0..45 {
                    let p = [-0.733 + i as f64 * 0.0717, -0.733 + j as f64 * 0.0717];
                    let odd = is.iter().filter(|r| r.holds(p)).count() % 2 == 1;
                    assert_eq!(holds(&was, p), odd, "case {case} at {p:?}: {items:?}");
                }
            }
        }
        assert!(tangled == 0, "{tangled} of 4000 not solved");
    }
}
