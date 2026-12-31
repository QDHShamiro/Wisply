//! Hair the way games make it: a closed smooth cap a few millimetres off the scalp, the strands in a
//! texture with an alpha mask (`hairtex`), and cards bent along the head that soften the hairline
//! and the tips.

use super::bake::noise;
use super::hair::smooth;
use super::hairtex::{SHEET, column};
use super::locks::Skull;
use crate::math::FastMap;
use crate::math::{V3, clamp01};
use crate::mesh::Mesh;
use std::f32::consts::{PI, TAU};

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };
/// Directions of the radius grid: around the head and down from the top.
const NA: usize = 56;
const NT: usize = 28;
/// How far down from the top the grid reaches, radians.
const TH: f32 = 2.62;
/// Points of the rim.
const RIM: usize = 96;

/// The direction `th` down from the top of the head and `phi` around it (0 = front).
pub(super) fn dir(sk: &Skull, phi: f32, th: f32) -> V3 {
    UP * th.cos() + (sk.fwd * phi.cos() + sk.side * phi.sin()) * th.sin()
}

/// (phi, th) of a unit direction.
pub(super) fn angles(sk: &Skull, d: V3) -> (f32, f32) {
    (d.dot(sk.side).atan2(d.dot(sk.fwd)), d.y.clamp(-1.0, 1.0).acos())
}

/// Turn `v` around the unit `axis`.
pub(super) fn turn(v: V3, axis: V3, a: f32) -> V3 {
    v * a.cos() + axis.cross(v) * a.sin() + axis * (axis.dot(v) * (1.0 - a.cos()))
}

/// A point of the cap: its direction, its angle round the head and its ring.
#[derive(Clone, Copy)]
struct Point {
    d: V3,
    phi: f32,
    row: f32,
}

/// A triangle of the cap and whether it frays.
type Tri = ([usize; 3], bool);

/// Which triangle runs through an edge, by its first point.
struct Sides {
    head: Vec<u32>,
    /// for every side of every triangle: the next one from the same point, and where it goes
    next: Vec<(u32, u32)>,
}

impl Sides {
    fn new(points: usize, tris: &[Tri]) -> Sides {
        let mut head = vec![u32::MAX; points];
        let mut next = Vec::with_capacity(tris.len() * 3);
        for (t, _) in tris {
            for k in 0..3 {
                let at = next.len() as u32;
                next.push((std::mem::replace(&mut head[t[k]], at), t[(k + 1) % 3] as u32));
            }
        }
        Sides { head, next }
    }

    fn get(&self, a: usize, b: usize) -> Option<usize> {
        let mut k = self.head[a];
        while k != u32::MAX {
            let (next, to) = self.next[k as usize];
            if to as usize == b {
                return Some(k as usize / 3);
            }
            k = next;
        }
        None
    }
}

/// The triangles around each point.
struct Around {
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Around {
    fn new(points: usize, tris: &[Tri]) -> Around {
        let mut start = vec![0u32; points + 1];
        for v in tris.iter().flat_map(|t| t.0) {
            start[v + 1] += 1;
        }
        for v in 0..points {
            start[v + 1] += start[v];
        }
        let mut fill = start.clone();
        let mut list = vec![0u32; tris.len() * 3];
        for (i, (t, _)) in tris.iter().enumerate() {
            for &v in t {
                list[fill[v] as usize] = i as u32;
                fill[v] += 1;
            }
        }
        Around { start, list }
    }

    fn of(&self, v: usize) -> &[u32] {
        &self.list[self.start[v] as usize..self.start[v + 1] as usize]
    }
}

/// A card along the head from direction `a` to `b`.
pub(super) struct Card {
    pub a: V3,
    pub b: V3,
    /// height above the cap at root, middle and tip, metres
    pub extra: [f32; 3],
    pub width: f32,
    pub col: usize,
    pub segs: usize,
    /// how far one edge lifts off against the other from root to tip, metres
    pub twist: f32,
    /// sideways arc of the card, radians
    pub bow: f32,
}

/// The smooth head under the hair, how far the hair stands off it, and where it ends.
pub(super) struct Dome {
    pub sk: Skull,
    male: f32,
    /// distance of the hair from the skin away from the hairline, metres
    lift: f32,
    r: Vec<f32>,
    rim: Vec<f32>,
}

impl Dome {
    /// `tris` is the skin of the head.
    pub fn new(sk: &Skull, male: f32, lift: f32, tris: &[[V3; 3]]) -> Dome {
        let c = sk.centre;
        let mut raw: Vec<Option<f32>> = Vec::with_capacity(NA * NT);
        let seen: Vec<Seen> = tris.iter().map(|t| Seen::new(c, t)).collect();
        let mut row: Vec<(&Seen, &[V3; 3])> = Vec::new();
        for i in 0..NT {
            let th = TH * i as f32 / (NT - 1) as f32;
            row.clear();
            row.extend(seen.iter().zip(tris).filter(|(s, _)| (s.th - th).abs() <= s.wide));
            for j in 0..NA {
                let d = dir(sk, -PI + TAU * j as f32 / NA as f32, th);
                let near = row.iter().filter(|(s, _)| s.mid.dot(d) >= s.cos);
                let far = near.filter_map(|(_, t)| hit(c, d, t)).fold(0.0f32, f32::max);
                // ears, face and neck are no places for hair and would dent or bulge the cap
                raw.push((far > 0.0 && sk.line(c + d * far, male) > -0.012).then_some(far));
            }
        }
        let mut filled = raw.clone();
        while filled.iter().any(Option::is_none) {
            let old = filled.clone();
            let mut grew = false;
            for (k, v) in filled.iter_mut().enumerate() {
                if v.is_some() {
                    continue;
                }
                let near: Vec<f32> = neighbours(k).iter().filter_map(|&n| old[n]).collect();
                if !near.is_empty() {
                    *v = Some(near.iter().sum::<f32>() / near.len() as f32);
                    grew = true;
                }
            }
            if !grew {
                filled.iter_mut().for_each(|v| *v = v.or(Some(0.1 * sk.k)));
            }
        }
        let mut r: Vec<f32> = filled.into_iter().map(|v| v.unwrap_or(0.1 * sk.k)).collect();
        let blur = |r: &mut Vec<f32>| {
            let old = r.clone();
            for (k, v) in r.iter_mut().enumerate() {
                *v = old[k] * 0.5 + neighbours(k).iter().map(|&n| old[n]).sum::<f32>() * 0.125;
            }
            let top = r[..NA].iter().sum::<f32>() / NA as f32;
            r[..NA].iter_mut().for_each(|v| *v = top);
        };
        for _ in 0..3 {
            blur(&mut r);
        }
        // smoothing must not sink the cap into the skin
        for (v, raw) in r.iter_mut().zip(&raw) {
            if let Some(raw) = raw {
                *v = v.max(raw - 0.0012);
            }
        }
        blur(&mut r);
        let mut dome = Dome { sk: sk.clone(), male, lift, r, rim: Vec::new() };
        let mut rim: Vec<f32> = (0..RIM)
            .map(|k| {
                let phi = -PI + TAU * k as f32 / RIM as f32;
                let mut th = 0.05;
                while th < TH && sk.line(dome.at(dir(sk, phi, th), 0.0), male) > -0.003 {
                    th += 0.01;
                }
                th
            })
            .collect();
        let old = rim.clone();
        for (k, v) in rim.iter_mut().enumerate() {
            *v = 0.25 * old[(k + RIM - 1) % RIM] + 0.5 * old[k] + 0.25 * old[(k + 1) % RIM];
        }
        dome.rim = rim;
        dome
    }

    fn radius(&self, d: V3) -> f32 {
        let (phi, th) = angles(&self.sk, d);
        let i = (th / TH * (NT - 1) as f32).clamp(0.0, (NT - 1) as f32);
        let j = ((phi + PI) / TAU * NA as f32).rem_euclid(NA as f32);
        let (i0, j0) = (i.floor() as usize, j.floor() as usize);
        let (ti, tj) = (i - i0 as f32, j - j0 as f32);
        let at = |a: usize, b: usize| self.r[a.min(NT - 1) * NA + b % NA];
        let low = at(i0, j0) + (at(i0, j0 + 1) - at(i0, j0)) * tj;
        let high = at(i0 + 1, j0) + (at(i0 + 1, j0 + 1) - at(i0 + 1, j0)) * tj;
        low + (high - low) * ti
    }

    /// The point `off` above the skin in direction `d`.
    pub fn at(&self, d: V3, off: f32) -> V3 {
        self.sk.centre + d * (self.radius(d) + off)
    }

    /// Where the hair lies in direction `d`, plus `extra`: thin at the hairline, full above it.
    pub fn hair(&self, d: V3, extra: f32) -> V3 {
        let r = self.radius(d);
        let p = self.sk.centre + d * r;
        let full = smooth(0.0, 0.022, self.sk.line(p, self.male));
        let lumps = noise(p, 0.028, 5) * 0.0008;
        self.sk.centre + d * (r + (0.0012 + (self.lift - 0.0012 + lumps) * full + extra))
    }

    /// Smooth normal: the surface and the direction from the head's middle, half each.
    pub fn normal(&self, d: V3) -> V3 {
        let a = d.cross(if d.y.abs() < 0.9 { UP } else { self.sk.fwd }).norm();
        let b = d.cross(a);
        let span = |t: V3| self.at((d + t * 0.09).norm(), 0.0) - self.at((d - t * 0.09).norm(), 0.0);
        let n = span(a).cross(span(b));
        let n = if n.dot(d) < 0.0 { n * -1.0 } else { n };
        (n.norm() + d).norm()
    }

    /// How far down from the top the hair reaches at `phi`.
    pub fn rim(&self, phi: f32) -> f32 {
        let k = ((phi + PI) / TAU * RIM as f32).rem_euclid(RIM as f32);
        let (k0, t) = (k.floor() as usize % RIM, k - k.floor());
        self.rim[k0] + (self.rim[(k0 + 1) % RIM] - self.rim[k0]) * t
    }

    /// The cap: rings from the top to the rim, no edge much longer than `step`. `flow` is the
    /// direction the strands run towards or away from.
    pub fn cap(&self, step: f32, flow: V3) -> Mesh {
        let sk = &self.sk;
        let at = |phi: f32, t: f32| self.hair(dir(sk, phi, t * self.rim(phi)), 0.0);
        const FINE: usize = 240;
        let mut longest = 0.0f32;
        for k in 0..24 {
            let phi = -PI + TAU * k as f32 / 24.0;
            let len: f32 = (0..30).map(|i| (at(phi, (i + 1) as f32 / 30.0) - at(phi, i as f32 / 30.0)).len()).sum();
            longest = longest.max(len);
        }
        // every second ring is turned by half a point: the triangles come out near equal-sided, and
        // as few as their longest side allows
        let side = step * 1.25;
        let rings = ((longest / (side * 0.866)).ceil() as usize).max(6);
        // points of each ring as (phi, t), evenly spaced along it
        let mut ring: Vec<Vec<f32>> = vec![vec![0.0]];
        for i in 1..=rings {
            let t = i as f32 / rings as f32;
            let mut len = vec![0.0f32];
            let mut last = at(-PI, t);
            for k in 1..=FINE {
                let p = at(-PI + TAU * k as f32 / FINE as f32, t);
                len.push(len[k - 1] + (p - last).len());
                last = p;
            }
            let n = ((len[FINE] / side).ceil() as usize).max(6);
            let half = if i % 2 == 0 { 0.0 } else { 0.5 };
            let mut k = 0;
            ring.push(
                (0..n)
                    .map(|j| {
                        let want = len[FINE] * (j as f32 + half) / n as f32;
                        while k + 1 < FINE && len[k + 1] < want {
                            k += 1;
                        }
                        let part = (want - len[k]) / (len[k + 1] - len[k]).max(1e-6);
                        -PI + TAU * (k as f32 + part) / FINE as f32
                    })
                    .collect(),
            );
        }
        // points as (direction, angle round the head, on the rim or the pole), triangles with "frays"
        let mut pts: Vec<Point> = Vec::new();
        let start: Vec<usize> = (0..=rings)
            .map(|row| {
                let first = pts.len();
                for &phi in &ring[row] {
                    let t = row as f32 / rings as f32;
                    pts.push(Point { d: dir(sk, phi, t * self.rim(phi)), phi, row: row as f32 });
                }
                first
            })
            .collect();
        let at: Vec<V3> = pts.iter().map(|p| self.hair(p.d, 0.0)).collect();
        let mut tris: Vec<Tri> = Vec::new();
        for i in 1..=rings {
            let (a, c) = (&ring[i - 1], &ring[i]);
            // the two outer rows show the ragged end of the sheet, so the hairline frays
            let fray = i + 2 > rings;
            let corner = |row: usize, j: usize| start[row] + j % ring[row].len();
            if i == 1 {
                tris.extend((0..c.len()).map(|j| ([corner(0, 0), corner(1, j), corner(1, j + 1)], fray)));
                continue;
            }
            // zip the two rings by the shorter way across: where the rim drops steeply at the ear,
            // the same angle is far apart on two rings
            let place = |row: usize, j: usize| at[corner(row, j)];
            let (mut x, mut y) = (0, 0);
            while x < a.len() || y < c.len() {
                let take_outer = x >= a.len()
                    || (y < c.len()
                        && (place(i - 1, x) - place(i, y + 1)).len() <= (place(i - 1, x + 1) - place(i, y)).len());
                if take_outer {
                    tris.push(([corner(i - 1, x), corner(i, y), corner(i, y + 1)], fray));
                    y += 1;
                } else {
                    tris.push(([corner(i - 1, x), corner(i, y), corner(i - 1, x + 1)], fray));
                    x += 1;
                }
            }
        }
        self.even(&mut pts, at, &mut tris, step * 1.318);
        let e1 = flow.cross(if flow.y.abs() < 0.9 { UP } else { sk.fwd }).norm();
        let e2 = flow.cross(e1);
        let flow_uv = |d: V3| {
            let u = d.dot(e1).atan2(d.dot(e2)) / TAU * 2.0;
            let v = 0.98 - clamp01(d.dot(flow).clamp(-1.0, 1.0).acos() / 2.7) * 0.46;
            [u, v]
        };
        let mut b = Builder::default();
        for (t, fray) in tris {
            let mut uv = t.map(|k| {
                let Point { d, phi, row } = pts[k];
                if fray {
                    let turns = phi * 0.1 / 0.03;
                    let ping = (turns.rem_euclid(2.0) - 1.0).abs();
                    let back = (rings as f32 - row) / 2.0;
                    [column(SHEET, ping), 0.02 + 0.45 * back]
                } else {
                    flow_uv(d)
                }
            });
            if !fray {
                // the pole has no direction of its own, and a triangle must not wrap round
                let pole = t.map(|k| pts[k].d.dot(flow).abs() > 0.9995);
                let first = (0..3).find(|&k| !pole[k]).unwrap_or(0);
                let near = uv[first][0];
                for (k, q) in uv.iter_mut().enumerate() {
                    q[0] += ((near - q[0]) / 2.0).round() * 2.0;
                    if pole[k] {
                        q[0] = near;
                    }
                }
            }
            let ids: [u32; 3] = std::array::from_fn(|k| {
                let d = pts[t[k]].d;
                b.vertex(t[k] as u32, uv[k], || (self.hair(d, 0.0), self.normal(d)))
            });
            b.triangle(ids);
        }
        b.mesh
    }

    /// Short edges for few triangles: the longer diagonal of two triangles is swapped for the
    /// shorter one, what is still longer than `long` is split in the middle, and short edges are
    /// drawn together where nothing gets longer than that.
    fn even(&self, pts: &mut Vec<Point>, mut at: Vec<V3>, tris: &mut Vec<Tri>, long: f32) {
        let c = self.sk.centre;
        let out = |at: &[V3], [x, y, z]: [usize; 3]| (at[y] - at[x]).cross(at[z] - at[x]).dot(at[x] - c);
        // all wound the same way, so that an edge is run through once in each direction
        for (t, _) in tris.iter_mut() {
            if out(&at, *t) < 0.0 {
                t.swap(1, 2);
            }
        }
        let flip = |at: &[V3], tris: &mut Vec<Tri>| {
            for _ in 0..8 {
                let side = Sides::new(at.len(), tris);
                let mut turned = false;
                let mut done = vec![false; tris.len()];
                for i in 0..tris.len() {
                    for k in 0..3 {
                        let (t, fray) = tris[i];
                        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                        // the fraying rows carry their own piece of the sheet and stay as they are
                        if done[i] || fray {
                            continue;
                        }
                        let Some(j) = side.get(b, a) else { continue };
                        if done[j] || tris[j].1 {
                            continue;
                        }
                        let Some(&d) = tris[j].0.iter().find(|&&v| v != a && v != b) else { continue };
                        if (at[c] - at[d]).len() + 1e-5 < (at[a] - at[b]).len()
                            && out(at, [a, d, c]) > 0.0
                            && out(at, [d, b, c]) > 0.0
                            && side.get(c, d).is_none()
                            && side.get(d, c).is_none()
                        {
                            turned = true;
                            tris[i].0 = [a, d, c];
                            tris[j].0 = [d, b, c];
                            done[i] = true;
                            done[j] = true;
                        }
                    }
                }
                if !turned {
                    break;
                }
            }
        };
        flip(&at, tris);
        for _ in 0..8 {
            let side = Sides::new(at.len(), tris);
            let mut over: Vec<(f32, usize, usize)> = Vec::new();
            for (t, _) in tris.iter() {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let len = (at[a] - at[b]).len();
                    // once for each edge, the open ones of the rim too
                    if len > long && (a < b || side.get(b, a).is_none()) {
                        over.push((len, a, b));
                    }
                }
            }
            if over.is_empty() {
                break;
            }
            over.sort_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
            let mut done = vec![false; tris.len()];
            for (_, a, b) in over {
                let both = [side.get(a, b).map(|i| (i, a, b)), side.get(b, a).map(|i| (i, b, a))];
                if both.iter().flatten().any(|x| done[x.0]) {
                    continue;
                }
                let new = pts.len();
                let (p, q) = (pts[a], pts[b]);
                let turn = (q.phi - p.phi + PI).rem_euclid(TAU) - PI;
                let d = ((at[a] + at[b]) * 0.5 - c).norm();
                pts.push(Point { d, phi: p.phi + turn * 0.5, row: (p.row + q.row) * 0.5 });
                at.push(self.hair(d, 0.0));
                for (i, x, y) in both.into_iter().flatten() {
                    let (t, fray) = tris[i];
                    let Some(&z) = t.iter().find(|&&v| v != x && v != y) else { continue };
                    tris[i].0 = [x, new, z];
                    tris.push(([new, y, z], fray));
                    done[i] = true;
                    done.push(true);
                }
            }
        }
        let mut still = 0;
        for _ in 0..40 {
            let around = Around::new(pts.len(), tris);
            // the pole, the rim and the fraying rows stay
            let mut free: Vec<bool> = pts.iter().map(|p| p.row > 0.0).collect();
            for (t, fray) in tris.iter() {
                for &v in t {
                    free[v] &= !fray;
                }
            }
            let swap = |t: [usize; 3], a: usize, b: usize| t.map(|v| if v == a { b } else { v });
            // may `a` be drawn to `b`? What is drawn together below touches no other one, so this
            // holds until then
            let fits = |a: usize, b: usize| {
                let ring = |v: usize| around.of(v).iter().flat_map(|&i| tris[i as usize].0).filter(move |&x| x != v);
                if ring(a).any(|v| v != b && (at[v] - at[b]).len() > long) {
                    return false;
                }
                // only the two points across the edge may be shared, else the surface pinches
                let mut shared = [usize::MAX; 3];
                let mut n = 0;
                for v in ring(a) {
                    if n < 3 && !shared[..n].contains(&v) && ring(b).any(|x| x == v) {
                        shared[n] = v;
                        n += 1;
                    }
                }
                n == 2
                    && around.of(a).iter().all(|&i| {
                        let t = tris[i as usize].0;
                        t.contains(&b) || out(&at, swap(t, a, b)) > 0.0
                    })
            };
            let mut short: Vec<(f32, usize, usize)> = Vec::new();
            for (t, _) in tris.iter() {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    for (a, b) in [(a, b), (b, a)] {
                        if free[a] && fits(a, b) {
                            short.push(((at[a] - at[b]).len(), a, b));
                        }
                    }
                }
            }
            short.sort_by(|x, y| x.0.total_cmp(&y.0).then((x.1, x.2).cmp(&(y.1, y.2))));
            let mut done = vec![false; tris.len()];
            let mut dead = vec![false; tris.len()];
            for (_, a, b) in short {
                if around.of(a).iter().chain(around.of(b)).any(|&i| done[i as usize]) {
                    continue;
                }
                for &i in around.of(a) {
                    let i = i as usize;
                    if tris[i].0.contains(&b) {
                        dead[i] = true;
                    } else {
                        tris[i].0 = swap(tris[i].0, a, b);
                    }
                }
                for &i in around.of(a).iter().chain(around.of(b)) {
                    done[i as usize] = true;
                }
            }
            let before = tris.len();
            let mut i = 0;
            tris.retain(|_| {
                i += 1;
                !dead[i - 1]
            });
            flip(&at, tris);
            // free points even out where that keeps every edge short, which frees the next ones
            let around = Around::new(pts.len(), tris);
            let mut corners: Vec<usize> = Vec::new();
            for v in 0..pts.len() {
                let on = around.of(v);
                if pts[v].row == 0.0 || on.is_empty() || on.iter().any(|&i| tris[i as usize].1) {
                    continue;
                }
                corners.clear();
                corners.extend(on.iter().flat_map(|&i| tris[i as usize].0).filter(|&x| x != v));
                let mid = corners.iter().fold(V3::ZERO, |s, &x| s + at[x]) * (1.0 / corners.len() as f32);
                let d = (mid - c).norm();
                let old = at[v];
                at[v] = self.hair(d, 0.0);
                if corners.iter().all(|&x| (at[x] - at[v]).len() <= long)
                    && on.iter().all(|&i| out(&at, tris[i as usize].0) > 0.0)
                {
                    pts[v].d = d;
                } else {
                    at[v] = old;
                }
            }
            flip(&at, tris);
            if tris.len() == before {
                still += 1;
                if still > 3 {
                    break;
                }
            } else {
                still = 0;
            }
        }
    }

    /// A card bent with the head, narrowing to its tip. Its normals are those of the cap under it,
    /// so that light runs over the cards as over one surface and not over separate plates.
    pub fn card(&self, m: &mut Mesh, c: &Card) {
        let segs = c.segs;
        let side = c.a.cross(c.b).norm();
        let path: Vec<V3> = (0..=segs)
            .map(|k| {
                let s = k as f32 / segs as f32;
                ((c.a * (1.0 - s) + c.b * s).norm() + side * (c.bow * (PI * s).sin())).norm()
            })
            .collect();
        let rows: Vec<[(V3, V3); 3]> = (0..=segs)
            .map(|k| {
                let d = path[k];
                let along = self.at(path[(k + 1).min(segs)], 0.0) - self.at(path[k.saturating_sub(1)], 0.0);
                let across = along.cross(d).norm();
                let s = k as f32 / segs as f32;
                let e = if s < 0.5 {
                    c.extra[0] + (c.extra[1] - c.extra[0]) * s * 2.0
                } else {
                    c.extra[1] + (c.extra[2] - c.extra[1]) * (s - 0.5) * 2.0
                };
                let half = c.width * 0.5 * (0.7 + 0.3 * (PI * s).sin()) * (1.0 - 0.55 * s * s);
                let centre = self.at(d, 0.0);
                [-1.0f32, 0.0, 1.0].map(|w| {
                    let q = (centre + across * (w * half) - self.sk.centre).norm();
                    let ridge = if w == 0.0 { 0.0009 } else { 0.0 };
                    let off = (e + ridge + w * c.twist * s).max(0.0002);
                    (self.hair(q, off), self.normal(q))
                })
            })
            .collect();
        strip(m, &rows, c.col);
    }
}

/// Triangles with shared corners: one vertex per point and uv.
#[derive(Default)]
struct Builder {
    mesh: Mesh,
    ids: FastMap<(u32, u32, u32), u32>,
}

impl Builder {
    fn vertex(&mut self, id: u32, uv: [f32; 2], make: impl FnOnce() -> (V3, V3)) -> u32 {
        let next = self.mesh.pos.len() as u32;
        let k = *self.ids.entry((id, uv[0].to_bits(), uv[1].to_bits())).or_insert(next);
        if k == next {
            let (p, n) = make();
            self.mesh.pos.push(p);
            self.mesh.nrm.push(n);
            self.mesh.uv.push(uv);
        }
        k
    }

    fn triangle(&mut self, t: [u32; 3]) {
        push_outward(&mut self.mesh, t);
    }
}

/// Add a triangle wound so that it faces the way its corners' normals point.
fn push_outward(m: &mut Mesh, t: [u32; 3]) {
    let [a, b, c] = t.map(|k| m.pos[k as usize]);
    let n = t.iter().fold(V3::ZERO, |s, &k| s + m.nrm[k as usize]);
    if (b - a).cross(c - a).dot(n) >= 0.0 {
        m.idx.extend_from_slice(&t);
    } else {
        m.idx.extend_from_slice(&[t[0], t[2], t[1]]);
    }
}

/// A card from rows of (point, normal) left, middle and right, root first.
pub(super) fn strip(m: &mut Mesh, rows: &[[(V3, V3); 3]], col: usize) {
    if rows.len() < 2 {
        return;
    }
    let base = m.pos.len() as u32;
    let n = rows.len() - 1;
    for (k, row) in rows.iter().enumerate() {
        let v = 0.495 - 0.48 * k as f32 / n as f32;
        for (i, &(p, nrm)) in row.iter().enumerate() {
            m.pos.push(p);
            m.nrm.push(nrm);
            m.uv.push([column(col, i as f32 * 0.5), v]);
        }
    }
    for k in 0..n as u32 {
        for i in 0..2 {
            let a = base + k * 3 + i;
            push_outward(m, [a, a + 3, a + 1]);
            push_outward(m, [a + 1, a + 3, a + 4]);
        }
    }
}

/// A triangle as seen from the middle of the head: its direction and how wide it looks.
struct Seen {
    mid: V3,
    /// angle of `mid` down from the top, and the widest angle from it to a corner
    th: f32,
    wide: f32,
    cos: f32,
}

impl Seen {
    fn new(c: V3, t: &[V3; 3]) -> Seen {
        let to = t.map(|p| (p - c).norm());
        let mid = (to[0] + to[1] + to[2]).norm();
        let wide = to.iter().map(|d| mid.dot(*d).clamp(-1.0, 1.0).acos()).fold(0.0f32, f32::max) + 0.02;
        // a triangle right at the middle is seen from everywhere
        let wide = if wide < 1.2 { wide } else { 4.0 };
        Seen { mid, th: mid.y.clamp(-1.0, 1.0).acos(), wide, cos: if wide < 1.2 { wide.cos() } else { -2.0 } }
    }
}

/// Distance along the ray at which it meets the triangle.
fn hit(o: V3, d: V3, t: &[V3; 3]) -> Option<f32> {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-10 {
        return None;
    }
    let s = o - t[0];
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    let at = e2.dot(q) / det;
    (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0002 && at > 0.0).then_some(at)
}

/// The four neighbours of a grid cell; around the head it wraps.
fn neighbours(k: usize) -> [usize; 4] {
    let (i, j) = (k / NA, k % NA);
    [i.saturating_sub(1) * NA + j, (i + 1).min(NT - 1) * NA + j, i * NA + (j + 1) % NA, i * NA + (j + NA - 1) % NA]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::human::hairtex::{STRANDS, WISP};
    use crate::math::v3;

    /// A round head of 10 cm radius, centre 8 cm behind the eyes.
    fn head() -> (Skull, Vec<[V3; 3]>) {
        let c = v3(0.0, 1.61, -0.08);
        let (nu, nv) = (48, 24);
        let at = |i: usize, j: usize| {
            let (a, b) = (PI * i as f32 / nv as f32, TAU * j as f32 / nu as f32);
            c + v3(a.sin() * b.sin(), a.cos(), a.sin() * b.cos()) * 0.1
        };
        let mut tris = Vec::new();
        for i in 0..nv {
            for j in 0..nu {
                tris.push([at(i, j), at(i + 1, j), at(i, j + 1)]);
                tris.push([at(i, j + 1), at(i + 1, j), at(i + 1, j + 1)]);
            }
        }
        let pts: Vec<V3> = tris.iter().flatten().copied().collect();
        (Skull::new(&pts, v3(0.0, 1.6, 0.0), v3(0.0, 0.0, 1.0), v3(1.0, 0.0, 0.0)), tris)
    }

    #[test]
    fn the_cap_is_closed_fine_and_off_the_skull() {
        let (sk, tris) = head();
        let dome = Dome::new(&sk, 1.0, 0.008, &tris);
        let m = dome.cap(0.0072, UP);
        assert!((1200..4200).contains(&m.tri_count()), "{}", m.tri_count());
        let long = m
            .idx
            .chunks_exact(3)
            .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .map(|(a, b)| (m.pos[a as usize] - m.pos[b as usize]).len())
            .fold(0.0f32, f32::max);
        assert!(long <= 0.0095, "an edge of {long}");
        // closed: every edge inside the cap belongs to two triangles, only the rim is open
        let key = |k: u32| {
            m.pos[k as usize].x.to_bits() as u64
                ^ (m.pos[k as usize].y.to_bits() as u64) << 21
                ^ (m.pos[k as usize].z.to_bits() as u64) << 42
        };
        let mut uses: FastMap<(u64, u64), u32> = FastMap::default();
        for t in m.idx.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (key(a), key(b));
                *uses.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let open: Vec<_> = uses.iter().filter(|(_, n)| **n == 1).collect();
        assert!((60..200).contains(&open.len()), "{} open edges", open.len());
        for p in &m.pos {
            assert!((*p - sk.centre).len() > 0.1, "in the head at {p:?}");
            let d = *p - sk.eye;
            assert!(!(d.z > -0.02 && d.x.abs() < 0.04 && d.y < 0.03), "on the face at {p:?}");
        }
    }

    #[test]
    fn cards_stay_above_the_skull_and_off_the_face() {
        let (sk, tris) = head();
        let dome = Dome::new(&sk, 1.0, 0.007, &tris);
        let mut m = Mesh::default();
        for k in 0..24 {
            let phi = -PI + TAU * (k as f32 + 0.5) / 24.0;
            let rim = dome.rim(phi);
            let col = STRANDS + k % 2;
            let long = Card {
                a: dir(&sk, phi, 0.2),
                b: dir(&sk, phi, rim),
                extra: [0.001, 0.002, 0.001],
                width: 0.024,
                col,
                segs: 4,
                twist: 0.002,
                bow: 0.1,
            };
            dome.card(&mut m, &long);
            let a = dir(&sk, phi, rim - 0.1);
            let b = dir(&sk, phi, rim + 0.05);
            dome.card(
                &mut m,
                &Card { a, b, extra: [0.0006; 3], width: 0.016, col: WISP, segs: 2, twist: 0.0, bow: 0.0 },
            );
        }
        assert_eq!(m.tri_count(), 24 * (16 + 8));
        for p in &m.pos {
            assert!((*p - sk.centre).len() > 0.1, "inside at {p:?}");
            let d = *p - sk.eye;
            assert!(!(d.z > -0.02 && d.x.abs() < 0.04 && d.y < 0.03), "on the face at {p:?}");
        }
        assert!(m.uv.iter().all(|u| (0.0..=1.0).contains(&u[0]) && (0.0..=0.5).contains(&u[1])));
    }
}
