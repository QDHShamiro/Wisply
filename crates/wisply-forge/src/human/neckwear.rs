//! What lies round the neck: the shirt collar with the knot of a tie, and the collar and lapels of
//! a suit jacket. Both are laid on the finished cloth, one half the mirror image of the other.

use crate::math::{V3, v3};
use crate::mesh::Mesh;
use std::f32::consts::{FRAC_PI_2, PI};

/// Half the width of a suit jacket's opening, `y` metres above the neck joint: the V closes at
/// the top button.
pub(super) fn suit_opening(y: f32) -> f32 {
    0.086 * ((y + 0.28) / 0.28).clamp(0.0, 1.0)
}

/// Where the neck stands: `side`, up and `fwd` from the middle of the neck at the joint.
pub(super) struct Frame {
    neck: V3,
    fwd: V3,
    side: V3,
    /// the middle of the neck, in front of the joint
    middle: f32,
}

impl Frame {
    /// From the points of the neck itself; none if there are none at the joint.
    pub fn of(ring: &[V3], neck: V3, fwd: V3, side: V3) -> Option<Frame> {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for &q in ring.iter().filter(|q| (**q - neck).y.abs() < 0.035) {
            let d = (q - neck).dot(fwd);
            (lo, hi) = (lo.min(d), hi.max(d));
        }
        (lo <= hi).then_some(Frame { neck, fwd, side, middle: (lo + hi) * 0.5 })
    }

    fn turned(&self, d: V3) -> V3 {
        v3(d.dot(self.side), d.y, d.dot(self.fwd))
    }

    fn local(&self, q: V3) -> V3 {
        self.turned(q - self.neck) - v3(0.0, 0.0, self.middle)
    }

    fn world(&self, q: V3) -> V3 {
        self.neck + self.side * q.x + self.fwd * (q.z + self.middle) + v3(0.0, q.y, 0.0)
    }

    /// How far the neckline has come down at angle `a` from the front, `r` out.
    fn dip(&self, a: f32, r: f32) -> f32 {
        0.045 * ((self.middle + a.cos() * r) / 0.08).clamp(0.0, 1.0)
    }
}

/// A point `r` out from the axis at angle `a` from the front.
fn polar(a: f32, r: f32, y: f32) -> V3 {
    v3(a.sin() * r, y, a.cos() * r)
}

/// Meshes round the neck as triangles in its frame.
struct Shell {
    tris: Vec<[V3; 3]>,
}

impl Shell {
    fn new(worn: &[&Mesh], f: &Frame) -> Shell {
        let tris = worn
            .iter()
            .flat_map(|m| m.idx.as_chunks::<3>().0.iter().map(|t| t.map(|i| f.local(m.pos[i as usize]))))
            .filter(|t| t.iter().any(|q| q.y.abs() < 0.13 && q.x.hypot(q.z) < 0.2))
            .collect();
        Shell { tris }
    }

    /// The outermost cloth within `reach` of the axis at height `y`, towards angle `a` on either
    /// side: the farther of the two, so that both halves can be the same.
    fn out(&self, a: f32, y: f32, reach: f32) -> Option<f32> {
        let mut far = None;
        for t in &self.tris {
            if t.iter().all(|q| q.y < y) || t.iter().all(|q| q.y > y) {
                continue;
            }
            // the triangle cut at height y is a line: where does the ray cross it
            let mut cut = [(0.0f32, 0.0f32); 2];
            let mut n = 0;
            for k in 0..3 {
                let (p, q) = (t[k], t[(k + 1) % 3]);
                if (p.y > y) != (q.y > y) && n < 2 {
                    let u = (y - p.y) / (q.y - p.y);
                    cut[n] = (p.x + (q.x - p.x) * u, p.z + (q.z - p.z) * u);
                    n += 1;
                }
            }
            if n < 2 {
                continue;
            }
            for (s, c) in [(a.sin(), a.cos()), (-a.sin(), a.cos())] {
                // across the ray, and along it
                let across = |p: (f32, f32)| p.0 * c - p.1 * s;
                let (d0, d1) = (across(cut[0]), across(cut[1]));
                if (d0 > 0.0) == (d1 > 0.0) {
                    continue;
                }
                let u = d0 / (d0 - d1);
                let at = (cut[0].0 + (cut[1].0 - cut[0].0) * u, cut[0].1 + (cut[1].1 - cut[0].1) * u);
                let r = at.0 * s + at.1 * c;
                if r > 0.0 && r < reach && far.is_none_or(|m| r > m) {
                    far = Some(r);
                }
            }
        }
        far
    }

    /// The height of the cloth `r` out from the axis towards angle `a`, the higher of both sides.
    fn height(&self, a: f32, r: f32) -> Option<f32> {
        let mut high: Option<f32> = None;
        for (x, z) in [(a.sin() * r, a.cos() * r), (-a.sin() * r, a.cos() * r)] {
            for [p, q, s] in &self.tris {
                let det = (q.x - p.x) * (s.z - p.z) - (s.x - p.x) * (q.z - p.z);
                if det.abs() < 1e-10 {
                    continue;
                }
                let u = ((x - p.x) * (s.z - p.z) - (s.x - p.x) * (z - p.z)) / det;
                let v = ((q.x - p.x) * (z - p.z) - (x - p.x) * (q.z - p.z)) / det;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    let y = p.y + (q.y - p.y) * u + (s.y - p.y) * v;
                    high = Some(high.map_or(y, |h| h.max(y)));
                }
            }
        }
        high
    }
}

/// Take the corners out of a row of values that is mirrored at both ends.
fn soften(v: &mut [f32], times: usize) {
    let last = v.len() - 1;
    for _ in 0..times {
        let old = v.to_vec();
        for i in 0..=last {
            let before = old[if i == 0 { 1.min(last) } else { i - 1 }];
            let after = old[if i == last { last.saturating_sub(1) } else { i + 1 }];
            v[i] = (before + 2.0 * old[i] + after) * 0.25;
        }
    }
}

/// A strip from one half's columns of points: the other half is its mirror image, and both share
/// the last column in the middle of the back. Smooth normals, `out` tells which side they are on,
/// and uvs in metres along and across.
fn strip(half: &[Vec<V3>], f: &Frame, out: &dyn Fn(V3) -> V3) -> Mesh {
    let (n, w) = (half.len(), half[0].len());
    let mirrored = half.iter().rev().skip(1).map(|c| c.iter().map(|q| v3(-q.x, q.y, q.z)).collect::<Vec<V3>>());
    let cols: Vec<Vec<V3>> = half.iter().cloned().chain(mirrored).collect();
    let total = cols.len();
    // the side the normals are on, judged where the strip is widest: the next to last row
    let normal = |i: usize, j: usize| {
        let along = cols[(i + 1).min(total - 1)][j] - cols[i.saturating_sub(1)][j];
        let across = cols[i][(j + 1).min(w - 1)] - cols[i][j.saturating_sub(1)];
        along.cross(across).norm()
    };
    let probe = (n / 2, w - 2);
    let flip = normal(probe.0, probe.1).dot(out(cols[probe.0][probe.1])) < 0.0;
    let mut m = Mesh::default();
    let mut u = 0.0;
    for i in 0..total {
        if i > 0 {
            u += (cols[i][w / 2] - cols[i - 1][w / 2]).len();
        }
        let mut v = 0.0;
        for j in 0..w {
            if j > 0 {
                v += (cols[i][j] - cols[i][j - 1]).len();
            }
            let nn = if flip { normal(i, j) * -1.0 } else { normal(i, j) };
            m.pos.push(f.world(cols[i][j]));
            m.nrm.push(f.side * nn.x + f.fwd * nn.z + v3(0.0, nn.y, 0.0));
            m.uv.push([u, v]);
        }
    }
    for i in 0..total as u32 - 1 {
        for j in 0..w as u32 - 1 {
            let a = i * w as u32 + j;
            let b = a + w as u32;
            for t in [[a, b, a + 1], [a + 1, b, b + 1]] {
                let [p, q, r] = t.map(|k| m.pos[k as usize]);
                let lit = t.iter().fold(V3::ZERO, |s, &k| s + m.nrm[k as usize]);
                m.idx.extend(if (q - p).cross(r - p).dot(lit) >= 0.0 { t } else { [t[0], t[2], t[1]] });
            }
        }
    }
    m
}

/// A shirt collar: a stand close round the neck and two leaves folded down from it onto the shirt,
/// each with a point beside the middle in front; and the knot of a tie that sits between them.
/// `skin` is the neck, `cloth` the shirt, `rise` the height of the neckline at the back.
pub(super) fn collar(f: &Frame, skin: &[&Mesh], cloth: &[&Mesh], rise: f32) -> (Mesh, Mesh) {
    const COLS: usize = 13;
    // the leaves begin beside the knot, their points lie further out
    const GAP: f32 = 0.17;
    const SPREAD: f32 = 0.52;
    let (neck, shirt) = (Shell::new(skin, f), Shell::new(&[skin, cloth].concat(), f));
    let angle = |i: usize, from: f32| from + (PI - from) * i as f32 / (COLS - 1) as f32;
    let row = |r: &dyn Fn(usize) -> f32| {
        let mut v: Vec<f32> = (0..COLS).map(r).collect();
        soften(&mut v, 2);
        v
    };
    let line = |i: usize| rise - 0.005 - f.dip(angle(i, GAP), 0.055);
    let foot = row(&|i| neck.out(angle(i, GAP), line(i), 0.085).unwrap_or(0.058));
    let top = row(&|i| neck.out(angle(i, GAP), line(i) + 0.026, 0.08).unwrap_or(0.056));
    let drop = |i: usize| {
        let u = (i as f32 / (COLS - 1) as f32 * 1.8).min(1.0);
        0.054 - 0.018 * u * u * (3.0 - 2.0 * u)
    };
    // the leaf lies on the shirt, but never flares further than a hand's breadth of cloth would
    let lies = |i: usize, a: f32, y: f32, clear: f32| {
        shirt.out(a, y, top[i] + 0.035).unwrap_or(0.0).max(top[i] + clear) + 0.0045
    };
    let mid = row(&|i| {
        let a = (angle(i, GAP) + angle(i, SPREAD)) * 0.5;
        lies(i, a, line(i) + 0.028 - drop(i) * 0.5, 0.006)
    });
    let edge = row(&|i| lies(i, angle(i, SPREAD), line(i) + 0.028 - drop(i), 0.006));
    // beside the neck the shoulder rises under the leaf, which then ends on it
    let bed = Shell::new(cloth, f);
    let rest = |r: &[f32], share: f32, clear: f32| {
        row(&|i| {
            let (a, b) = (angle(i, GAP), angle(i, SPREAD));
            let y = line(i) + 0.028 - drop(i) * share;
            // a leaf between two of its columns must clear the cloth too
            let near = [-0.12, 0.0, 0.12].map(|t| bed.height(a + (b - a) * share + t, r[i]));
            near.iter().flatten().fold(y, |m, &h| m.max((h + clear).min(line(i) + 0.026)))
        })
    };
    let (mid_y, edge_y) = (rest(&mid, 0.5, 0.006), rest(&edge, 1.0, 0.004));
    let half: Vec<Vec<V3>> = (0..COLS)
        .map(|i| {
            let (a, b, y) = (angle(i, GAP), angle(i, SPREAD), line(i));
            vec![
                polar(a, foot[i] + 0.003, y - 0.002),
                polar(a, top[i] + 0.003, y + 0.024),
                polar(a, top[i] + 0.006, y + 0.028),
                polar(a + (b - a) * 0.1, top[i] + 0.0095, y + 0.024),
                polar((a + b) * 0.5, mid[i], mid_y[i]),
                polar(b, edge[i], edge_y[i]),
            ]
        })
        .collect();
    let m = strip(&half, f, &|q| v3(q.x, 0.0, q.z));
    let y = rise - 0.028;
    let r = shirt.out(0.0, y - 0.012, 0.09).unwrap_or(0.06).max(top[0]) + 0.002;
    (m, knot(f, y, r))
}

/// The blade of a tie, hanging on the finished shirt from behind the knot down to `low`. With a
/// `tip` it ends there in a point, without one it goes on under the jacket.
pub(super) fn blade(worn: &[&Mesh], f: &Frame, rise: f32, low: f32, tip: bool) -> Mesh {
    // (across, off the cloth): the edges are turned in, and a dimple runs down from the knot
    const WIDE: [(f32, f32); 7] =
        [(-0.94, 0.0005), (-1.0, 0.003), (-0.5, 0.006), (0.0, 0.0065), (0.5, 0.006), (1.0, 0.003), (0.94, 0.0005)];
    const ROWS: usize = 12;
    let cloth = Front::new(worn, f);
    let high = rise - 0.046;
    let point = if tip { 0.034 } else { 0.0 };
    let rows: Vec<(f32, f32)> = (0..ROWS)
        .map(|i| {
            let y = high + (low + point - high) * i as f32 / (ROWS - 1) as f32;
            (y, 0.0095 + 0.027 * ((high - y) / 0.36).clamp(0.0, 1.0).powf(0.8))
        })
        .chain(tip.then_some((low, 0.002)))
        .collect();
    // how far forward the shirt is in the middle and at the edges, without its small dents
    let mut last = cloth.both(0.0, -0.1).map_or(0.08, |h| h.0);
    let mut lies = |x: f32| {
        let mut z: Vec<f32> = rows
            .iter()
            .map(|&(y, w)| {
                last = cloth.both(x * w, y).map_or(last, |h| h.0);
                last
            })
            .collect();
        soften(&mut z, 2);
        z
    };
    let (mut middle, mut edge) = (lies(0.0), lies(1.0));
    // where a dent was smoothed away or the shirt bulges between two points, the blade is lifted
    let over: Vec<f32> = rows
        .iter()
        .enumerate()
        .map(|(i, &(y, w))| {
            let mut up = 0.0f32;
            for x in [0.0, 0.35, 0.7, 1.0] {
                for dy in [-0.012, 0.0, 0.012] {
                    let here = middle[i] + (edge[i] - middle[i]).min(0.0) * x * x;
                    up = up.max(cloth.both(x * w, y + dy).map_or(0.0, |h| h.0 - here));
                }
            }
            up.min(0.02)
        })
        .collect();
    for i in 0..rows.len() {
        let up = over[i.saturating_sub(1)..(i + 2).min(over.len())].iter().fold(0.0f32, |m, &v| m.max(v));
        middle[i] += up;
        edge[i] += up;
    }
    let mut m = Mesh::default();
    for (i, &(y, w)) in rows.iter().enumerate() {
        let dimple = 0.004 * (1.0 - (high - y) / 0.09).clamp(0.0, 1.0);
        for (x, lift) in WIDE {
            let z = middle[i] + (edge[i] - middle[i]).min(0.0) * x * x;
            let q = v3(x * w, y, z + lift - if x == 0.0 { dimple } else { 0.0 });
            let n = v3(x * 0.45, 0.0, 1.0).norm();
            m.pos.push(f.world(q));
            m.nrm.push(f.side * n.x + f.fwd * n.z);
            m.uv.push([0.5 + q.x, 0.5 + y]);
        }
    }
    let across = WIDE.len() as u32;
    for i in 0..rows.len() as u32 - 1 {
        for k in 0..across - 1 {
            let a = i * across + k;
            m.idx.extend_from_slice(&[a, a + across, a + 1, a + 1, a + across, a + across + 1]);
        }
    }
    m
}

/// The knot of a tie: a wedge with a rounded front, wider at the top, `r` out at height `y`.
fn knot(f: &Frame, y: f32, r: f32) -> Mesh {
    let mut m = Mesh::default();
    const ROUND: [(f32, f32); 6] = [(-1.0, 0.0), (-0.9, 0.7), (-0.35, 1.0), (0.35, 1.0), (0.9, 0.7), (1.0, 0.0)];
    for (dy, wide, deep) in
        [(0.004, 0.012, 0.004), (0.0, 0.0145, 0.010), (-0.026, 0.0095, 0.0085), (-0.029, 0.008, 0.004)]
    {
        for (x, z) in ROUND {
            let p = v3(x * wide, y + dy, r + z * deep);
            let up = if dy > 0.0 {
                0.9
            } else if dy < -0.027 {
                -0.9
            } else {
                0.0
            };
            let n = v3(x * 0.8, up, 0.3 + z).norm();
            m.pos.push(f.world(p));
            m.nrm.push(f.side * n.x + f.fwd * n.z + v3(0.0, n.y, 0.0));
            m.uv.push([0.5 + p.x, 0.5 + dy]);
        }
    }
    for j in 0..3u32 {
        for k in 0..5u32 {
            let a = j * 6 + k;
            m.idx.extend_from_slice(&[a, a + 6, a + 1, a + 1, a + 6, a + 7]);
        }
    }
    for k in 1..5u32 {
        m.idx.extend_from_slice(&[0, k, k + 1, 18, 18 + k + 1, 18 + k]);
    }
    m
}

/// The front of the jacket seen along `fwd`, with the vertex normals.
struct Front {
    tris: Vec<[(V3, V3); 3]>,
}

impl Front {
    fn new(worn: &[&Mesh], f: &Frame) -> Front {
        let tris = worn
            .iter()
            .flat_map(|m| {
                m.idx
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.map(|i| (f.local(m.pos[i as usize]), f.turned(m.nrm[i as usize]))))
            })
            .filter(|t| t.iter().any(|(q, _)| q.z > -f.middle && q.y < 0.06 && q.y > -0.6))
            .collect();
        Front { tris }
    }

    /// The foremost point behind (x, y) and its smooth normal; none where the cloth turns away
    /// over the shoulder, or a strip laid there would stand up as a spike.
    fn hit(&self, x: f32, y: f32) -> Option<(f32, V3)> {
        let mut best: Option<(f32, V3)> = None;
        for [a, b, c] in &self.tris {
            let (p, q, r) = (a.0, b.0, c.0);
            let area = (q.x - p.x) * (r.y - p.y) - (r.x - p.x) * (q.y - p.y);
            if area.abs() < 1e-9 {
                continue;
            }
            let u = ((q.x - x) * (r.y - y) - (r.x - x) * (q.y - y)) / area;
            let v = ((r.x - x) * (p.y - y) - (p.x - x) * (r.y - y)) / area;
            let w = 1.0 - u - v;
            if u >= -1e-4 && v >= -1e-4 && w >= -1e-4 {
                let z = p.z * u + q.z * v + r.z * w;
                if best.is_none_or(|m| z > m.0) {
                    best = Some((z, (a.1 * u + b.1 * v + c.1 * w).norm()));
                }
            }
        }
        best.filter(|h| h.1.z > 0.35)
    }

    /// The same for both halves of the jacket at once, `x` out from the middle: the foremost of the
    /// two and the mean normal, so that what lies on them is a mirror image.
    fn both(&self, x: f32, y: f32) -> Option<(f32, V3)> {
        let (right, left) = (self.hit(x, y), self.hit(-x, y));
        let flip = |n: V3| v3(-n.x, n.y, n.z);
        match (right, left) {
            (Some(r), Some(l)) => Some((r.0.max(l.0), (r.1 + flip(l.1)).norm())),
            (Some(r), None) => Some(r),
            (None, Some(l)) => Some((l.0, flip(l.1))),
            (None, None) => None,
        }
    }
}

/// Across the strip of a lapel: how far out, and how far it stands off the cloth. It rolls over at
/// the opening, so the jacket's own cut edge is out of sight behind it.
const ACROSS: [(f32, f32); 4] = [(0.0, 0.0030), (0.3, 0.0048), (0.7, 0.0036), (1.0, 0.0022)];

/// Points on the cloth with its normals, from the inner edge of the strip to the outer one.
type Column = Vec<(V3, V3)>;

/// Turn the inner edge of a column in behind the cloth.
fn rolled(col: &Column) -> Vec<V3> {
    let (p, n) = col[0];
    let away = (col[1].0 - p).norm();
    let mut out = vec![p - away * 0.003 - n * 0.004];
    out.extend(col.iter().zip(ACROSS).map(|(&(p, n), (_, lift))| p + n * lift));
    out
}

/// The columns of a jacket's collar from angle `turn` round to the middle of the back: from the
/// edge of its neckline down over the shoulder.
fn behind(worn: &[&Mesh], f: &Frame, rise: f32, turn: f32) -> Vec<Column> {
    let mut half = Vec::with_capacity(9);
    let shell = Shell::new(worn, f);
    const BACK: usize = 9;
    let angle = |i: usize| turn + (PI - turn) * (i + 1) as f32 / BACK as f32;
    const STEP: f32 = 0.004;
    let start: Vec<f32> = (0..BACK)
        .map(|i| {
            let from = rise + 0.008 - f.dip(angle(i), 0.085);
            (0..14).map(|k| from - 0.003 * k as f32).find(|&y| shell.out(angle(i), y, 0.16).is_some()).unwrap_or(from)
        })
        .collect();
    let mut level = start;
    soften(&mut level, 2);
    for i in 0..BACK {
        let a = angle(i);
        // the outline of the cloth in the plane at this angle, step by step downwards
        let mut line: Vec<(f32, f32)> = Vec::new();
        for k in 0..18 {
            let y = level[i] - STEP * k as f32;
            let last = line.last().map_or(0.0, |p| p.0);
            // never back in: under the collar the cloth only goes out and down
            line.push((shell.out(a, y, 0.19).unwrap_or(last).max(last), y));
        }
        if line[0].0 == 0.0 {
            let first = line.iter().map(|p| p.0).find(|&r| r > 0.0).unwrap_or(0.09);
            line.iter_mut().for_each(|p| p.0 = p.0.max(first));
        }
        let col: Column = ACROSS
            .iter()
            .map(|&(across, _)| {
                let mut left = 0.042 * across;
                let mut k = 0;
                loop {
                    let (p, q) = (line[k], line[k + 1]);
                    let (dr, dy) = (q.0 - p.0, q.1 - p.1);
                    let long = dr.hypot(dy);
                    if left <= long || k + 2 == line.len() {
                        let u = (left / long).min(1.0);
                        let n = polar(a, -dy / long, 0.0) + v3(0.0, dr / long, 0.0);
                        return (polar(a, p.0 + dr * u, p.1 + dy * u), n);
                    }
                    left -= long;
                    k += 1;
                }
            })
            .collect();
        half.push(col);
    }
    half
}

/// The collar and the lapels of a suit jacket as one band: round the neck, a notch, then down the
/// V to a point at the button. `rise` is the height of the jacket's neckline at the back.
pub(super) fn lapels(worn: &[&Mesh], f: &Frame, rise: f32) -> Mesh {
    let cloth = Front::new(worn, f);
    // (height, width) from the button up to the notch and the end of the collar
    const ROWS: [(f32, f32); 18] = [
        (-0.268, 0.001),
        (-0.245, 0.011),
        (-0.220, 0.020),
        (-0.205, 0.025),
        (-0.190, 0.029),
        (-0.175, 0.033),
        (-0.160, 0.037),
        (-0.147, 0.040),
        (-0.135, 0.043),
        (-0.122, 0.046),
        (-0.110, 0.049),
        (-0.097, 0.052),
        (-0.085, 0.055),
        (-0.073, 0.057),
        (-0.063, 0.057),
        (-0.056, 0.030),
        (-0.049, 0.041),
        (-0.036, 0.040),
    ];
    let mut half: Vec<Column> = Vec::new();
    let mut turn = FRAC_PI_2;
    for (y, wide) in ROWS {
        let col: Column = ACROSS
            .iter()
            .map(|&(across, _)| {
                let x = suit_opening(y) - 0.002 + wide * across;
                // past the jacket's own edge or over the shoulder there is no cloth: the point comes
                // down and in until it lies on some
                (0..12)
                    .find_map(|down| {
                        let y = y - 0.006 * down as f32;
                        let inward = if y > -0.04 { 0.005 * down as f32 } else { -0.002 * down as f32 };
                        let x = (x - inward).max(0.0);
                        cloth.both(x, y).map(|h| (v3(x, y, h.0), h.1))
                    })
                    .unwrap_or_else(|| {
                        let h = cloth.both(x, -0.1).unwrap_or((0.08, v3(0.0, 0.0, 1.0)));
                        (v3(x, y, h.0), h.1)
                    })
            })
            .collect();
        turn = col[0].0.x.atan2(col[0].0.z);
        half.push(col);
    }
    half.extend(behind(worn, f, rise, turn));
    // the two were laid on the cloth in different ways: above the notch they run into each other
    let last = half.len() - 1;
    for _ in 0..3 {
        let old = half.clone();
        for i in ROWS.len() - 1..last {
            for j in 0..ACROSS.len() {
                half[i][j].0 = (old[i - 1][j].0 + old[i][j].0 * 2.0 + old[i + 1][j].0) * 0.25;
                half[i][j].1 = (old[i - 1][j].1 + old[i][j].1 * 2.0 + old[i + 1][j].1).norm();
            }
        }
    }
    let half: Vec<Vec<V3>> = half.iter().map(rolled).collect();
    strip(&half, f, &|q| v3(q.x, 0.05, q.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pipe round the axis, `r` wide, from `lo` up to `hi`.
    fn pipe(r: f32, lo: f32, hi: f32) -> Mesh {
        let mut m = Mesh::default();
        for i in 0..=48 {
            let a = PI * 2.0 * i as f32 / 48.0;
            for y in [lo, hi] {
                m.pos.push(polar(a, r, y));
                m.nrm.push(polar(a, 1.0, 0.0));
                m.uv.push([0.0; 2]);
            }
        }
        for i in 0..48u32 {
            let a = i * 2;
            m.idx.extend_from_slice(&[a, a + 2, a + 1, a + 1, a + 2, a + 3]);
        }
        m
    }

    fn frame() -> Frame {
        Frame { neck: V3::ZERO, fwd: v3(0.0, 0.0, 1.0), side: v3(1.0, 0.0, 0.0), middle: 0.0 }
    }

    #[test]
    fn a_collar_lies_close_round_the_neck_and_is_mirrored() {
        let (neck, shirt) = (pipe(0.06, -0.1, 0.1), pipe(0.075, -0.2, -0.02));
        let (m, knot) = collar(&frame(), &[&neck], &[&shirt], 0.02);
        let far = |q: &V3| q.x.hypot(q.z);
        let (lo, hi) = m.pos.iter().map(far).fold((f32::MAX, 0.0f32), |s, r| (s.0.min(r), s.1.max(r)));
        assert!(lo > 0.0615 && lo < 0.066, "{lo} from the axis");
        assert!(hi < 0.09, "{hi} from the axis");
        for q in &m.pos {
            assert!(m.pos.iter().any(|p| (*p - v3(-q.x, q.y, q.z)).len() < 1e-5), "{q:?} has no twin");
        }
        // the leaves look outwards, the knot lies in front of the neck
        assert!(m.pos.iter().zip(&m.nrm).filter(|(p, _)| far(p) > 0.07).all(|(p, n)| n.dot(*p) > 0.0));
        assert!(knot.pos.iter().all(|q| q.z > 0.055));
    }

    #[test]
    fn a_tie_hangs_in_front_of_the_shirt_and_ends_in_a_point() {
        let m = blade(&[&pipe(0.11, -0.6, 0.03)], &frame(), 0.02, -0.4, true);
        // 6.5 mm thick, and lifted a little where its width changes
        assert!(m.pos.iter().all(|q| q.z > 0.1 && q.z < 0.1225), "off the cloth");
        let wide = |lo: f32, hi: f32| m.pos.iter().filter(|q| q.y >= lo && q.y <= hi).fold(0.0f32, |w, q| w.max(q.x));
        assert!(wide(-0.1, 0.1) < wide(-0.38, -0.3) && wide(-0.401, -0.399) < 0.003);
        // all but the edges, which are turned in behind the blade
        for t in m.idx.as_chunks::<3>().0.iter().filter(|t| t.iter().all(|i| !matches!(i % 7, 0 | 6))) {
            let [p, q, r] = t.map(|i| m.pos[i as usize]);
            assert!((q - p).cross(r - p).z > -1e-7, "a triangle looks backwards");
        }
    }

    #[test]
    fn lapels_go_all_the_way_round_the_neck() {
        // a chest wide enough for the lapels, 12 cm to either side
        let m = lapels(&[&pipe(0.15, -0.4, 0.03)], &frame(), 0.03);
        assert!(m.pos.iter().any(|q| q.z < -0.14 && q.x.abs() < 1e-4), "nothing behind the neck");
        assert!(m.pos.iter().any(|q| q.z > 0.14 && q.y < -0.25), "nothing at the button");
        // the inner edge is rolled in behind the cloth
        assert!(m.pos.iter().all(|q| q.x.hypot(q.z) > 0.135 && q.x.hypot(q.z) < 0.16), "off the cloth");
    }
}
