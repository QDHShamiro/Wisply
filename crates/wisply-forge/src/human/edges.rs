//! Clean garment edges. The faces of a garment end in steps of the base mesh, so each garment
//! takes a ring of faces more than it needs and is cut back along a smooth line.

use super::Piece;
use super::cloth::clip_mesh;
use crate::math::{V3, v3};
use crate::mesh::Mesh;

pub(super) struct Lines {
    pub neck: V3,
    pub fwd: V3,
    /// radius of the neck hole
    pub neck_r: f32,
    /// false for straps and dresses, whose neckline is shaped by their faces
    pub round_neck: bool,
    /// the top is closed below the neckline, so no skin shows under it
    pub closed: bool,
    /// lowest edge of the top
    pub hem: f32,
    /// upper edge of the trousers or the skirt
    pub waist: f32,
    /// sleeve bones and how far along them the sleeve ends
    pub sleeve: (Vec<(V3, V3)>, f32),
    /// leg bones and how far along them the trousers end
    pub leg: (Vec<(V3, V3)>, f32),
}

/// Positive up to `end` along a limb bone and everywhere away from the limb.
fn along(q: V3, bones: &[(V3, V3)], end: f32) -> f32 {
    let mut f = 1.0f32;
    for &(a, b) in bones {
        let d = b - a;
        let len2 = d.dot(d).max(1e-9);
        let u = (q - a).dot(d) / len2;
        if (q - (a + d * u.clamp(0.0, 1.0))).len() < 0.11 {
            f = f.min((end - u) * len2.sqrt());
        }
    }
    f
}

impl Lines {
    /// Positive outside the neck hole; `rise` is its height at the back.
    fn neckline(&self, q: V3, rise: f32) -> f32 {
        if !self.round_neck {
            return 1.0;
        }
        let d = q - self.neck;
        let front = (d.dot(self.fwd) / 0.08).clamp(0.0, 1.0);
        (rise - 0.045 * front - d.y).max(v3(d.x, 0.0, d.z).len() - self.neck_r)
    }

    /// On the neck hole's rim: a coarse cut turns the round line into saw teeth.
    pub fn near_neck(&self, q: V3) -> bool {
        let d = q - self.neck;
        self.round_neck && d.y > -0.1 && v3(d.x, 0.0, d.z).len() < self.neck_r + 0.012
    }

    /// Push skin that the cloth covers a little inwards: around the neck and at the ends of
    /// sleeves and trouser legs, where the skin goes on under the edge.
    pub fn tuck(&self, m: &mut Mesh, rise: f32) {
        for (p, n) in m.pos.iter_mut().zip(&m.nrm) {
            let d = *p - self.neck;
            if d.y > -0.16 && v3(d.x, 0.0, d.z).len() < self.neck_r + 0.06 {
                // fades in over the first centimetre below the neckline, so nothing shows a step
                let front = (d.dot(self.fwd) / 0.08).clamp(0.0, 1.0);
                let covered = ((rise - 0.045 * front - d.y) / 0.012).clamp(0.0, 1.0);
                *p = *p - *n * (0.011 * covered);
            }
            // under a sleeve the shoulder is drawn into shape with the cloth: keep the skin well below
            if self.sleeve.1 > 0.3 && self.near_shoulder(*p) && self.neckline(*p, rise) > 0.015 {
                *p = *p - *n * 0.006;
            }
            for (bones, end) in [(&self.sleeve.0, self.sleeve.1), (&self.leg.0, self.leg.1)] {
                for &(a, b) in bones {
                    let d = b - a;
                    let len2 = d.dot(d).max(1e-9);
                    let u = (*p - a).dot(d) / len2;
                    if u > end - 0.3 && u < end && (*p - (a + d * u.clamp(0.0, 1.0))).len() < 0.09 {
                        *p = *p - *n * (0.007 * ((end - u) * len2.sqrt() / 0.012).clamp(0.0, 1.0));
                    }
                }
            }
        }
    }

    /// Close round a shoulder joint.
    pub fn near_shoulder(&self, q: V3) -> bool {
        self.by_shoulder(q, 0.13)
    }

    /// Within `reach` of a shoulder joint.
    pub fn by_shoulder(&self, q: V3, reach: f32) -> bool {
        self.sleeve.0.iter().any(|&(a, b)| {
            // the sleeve bones are the forearms or the upper arms: step back to the joint
            let joint = if self.sleeve.1 > 0.8 { a - (b - a) } else { a };
            (q - joint).len() < reach
        })
    }

    /// The last stretch of a sleeve.
    pub fn near_cuff(&self, q: V3) -> bool {
        self.sleeve.0.iter().any(|&(a, b)| {
            let d = b - a;
            let u = (q - a).dot(d) / d.dot(d).max(1e-9);
            u > self.sleeve.1 - 0.16 && u < self.sleeve.1 + 0.05 && (q - (a + d * u.clamp(0.0, 1.0))).len() < 0.09
        })
    }

    /// Smoothing and decimation draw the thin end of a sleeve into the arm: keep every vertex
    /// there outside the skin of the wrist. Call after the decimation.
    pub fn fit_cuffs(&self, pieces: &mut [Piece]) {
        let end = self.sleeve.1;
        for &(a, b) in &self.sleeve.0 {
            let d = b - a;
            let len2 = d.dot(d).max(1e-9);
            let at = |q: V3| {
                let u = (q - a).dot(d) / len2;
                (u, q - (a + d * u.clamp(0.0, 1.0)))
            };
            // the widest skin in steps of a twentieth of the bone, from well inside the cuff on
            let mut wide = [0f32; 8];
            for p in pieces.iter().filter(|p| p.what == "skin") {
                for &q in &p.mesh.pos {
                    let (u, out) = at(q);
                    let k = ((u - end + 0.3) * 20.0).floor();
                    if (0.0..8.0).contains(&k) && out.len() < 0.06 {
                        wide[k as usize] = wide[k as usize].max(out.len());
                    }
                }
            }
            for p in pieces.iter_mut().filter(|p| matches!(p.what, "top" | "lapel")) {
                for q in &mut p.mesh.pos {
                    let (u, out) = at(*q);
                    if u > end - 0.3 && u < end + 0.05 && out.len() < 0.09 {
                        let k = (((u - end + 0.3) * 20.0).floor().max(0.0) as usize).min(7);
                        // an arm only gets thicker towards the elbow: the wrist under the cuff is the floor
                        let wrist = wide[4].max(wide[5]);
                        let room = wide[k].max(wrist) + 0.009;
                        if wrist > 0.0 && out.len() < room {
                            *q += out.norm() * (room - out.len());
                        }
                    }
                }
            }
        }
    }

    /// The cut runs over the faces of a coarse mesh and the decimation moves its points again, which
    /// shows as corners and teeth. Draw the neck edges onto one smooth closed curve, the same on
    /// both sides, and level the lower edge of the tops. Call after the decimation.
    pub fn even_edges(&self, pieces: &mut [Piece], rise: f32) {
        let side = v3(self.fwd.z, 0.0, -self.fwd.x).norm();
        for p in pieces.iter_mut().filter(|p| matches!(p.what, "top" | "inner")) {
            let rim = open_points(&p.mesh);
            if self.round_neck {
                // an inner shirt is cut a little lower than what is worn over it
                let rise = if p.what == "inner" { rise - 0.012 } else { rise };
                let on: Vec<usize> = (0..p.mesh.pos.len())
                    .filter(|&i| rim[i] && self.neckline(p.mesh.pos[i], rise).abs() < 0.014)
                    .collect();
                let turned = |q: V3| ((q - self.neck).dot(side), q.y - self.neck.y, (q - self.neck).dot(self.fwd));
                let ring: Vec<(f32, f32, f32)> = on.iter().map(|&i| turned(p.mesh.pos[i])).collect();
                if let Some(to) = round_ring(&ring) {
                    for (&i, (x, y, z)) in on.iter().zip(to) {
                        p.mesh.pos[i] = self.neck + side * x + self.fwd * z + v3(0.0, y, 0.0);
                    }
                }
            }
            let low = p.mesh.pos.iter().zip(&rim).filter(|x| *x.1).fold(f32::MAX, |m, x| m.min(x.0.y));
            let near: Vec<usize> = (0..p.mesh.pos.len()).filter(|&i| rim[i] && p.mesh.pos[i].y < low + 0.018).collect();
            let level = near.iter().map(|&i| p.mesh.pos[i].y).sum::<f32>() / near.len().max(1) as f32;
            for i in near {
                p.mesh.pos[i].y = level;
            }
        }
    }

    /// The ribbed band a knitted sweater ends in at the neck, standing on the rim of its neck hole.
    /// Its uv are metres with the ribs running up. None if the rim is not one ring.
    pub fn neckband(&self, top: &Mesh, rise: f32) -> Option<Mesh> {
        const AROUND: usize = 30;
        // from the rim up: (further in, higher up)
        const ROWS: [(f32, f32); 4] = [(-0.0035, -0.004), (-0.001, 0.005), (0.004, 0.0125), (0.008, 0.013)];
        let side = v3(self.fwd.z, 0.0, -self.fwd.x).norm();
        let rim = open_points(top);
        let mut ring: Vec<(f32, V3)> = (0..top.pos.len())
            .filter(|&i| rim[i] && self.neckline(top.pos[i], rise).abs() < 0.016)
            .map(|i| {
                let d = top.pos[i] - self.neck;
                (d.dot(side).atan2(d.dot(self.fwd)), top.pos[i])
            })
            .collect();
        ring.sort_by(|a, b| a.0.total_cmp(&b.0));
        ring.dedup_by(|a, b| (a.1 - b.1).len() < 1e-4);
        let turn = std::f32::consts::TAU;
        let gap = |i: usize| if i == 0 { ring[0].0 + turn - ring[ring.len() - 1].0 } else { ring[i].0 - ring[i - 1].0 };
        if ring.len() < 8 || (0..ring.len()).any(|i| gap(i) > 1.0) {
            return None;
        }
        let at = |angle: f32| {
            let i = ring.partition_point(|p| p.0 < angle);
            let (a, b) = (ring[(i + ring.len() - 1) % ring.len()], ring[i % ring.len()]);
            let span = (b.0 - a.0).rem_euclid(turn).max(1e-6);
            a.1.lerp(b.1, ((angle - a.0).rem_euclid(turn) / span).min(1.0))
        };
        let mut m = Mesh::default();
        let (mut along, mut last) = (0.0, at(-turn * 0.5));
        for k in 0..=AROUND {
            let p = at(turn * (k as f32 / AROUND as f32 - 0.5));
            along += (p - last).len();
            last = p;
            let inwards = v3(self.neck.x - p.x, 0.0, self.neck.z - p.z).norm();
            for (inner, up) in ROWS {
                m.pos.push(p + inwards * inner + v3(0.0, up, 0.0));
                m.nrm.push(V3::ZERO);
                m.uv.push([up, along]);
            }
        }
        let n = ROWS.len() as u32;
        for k in 0..AROUND as u32 {
            for r in 0..n - 1 {
                let (a, b) = (k * n + r, (k + 1) * n + r);
                m.idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
        let c = self.neck - v3(0.0, 0.05, 0.0);
        super::hair::orient(&mut m, &|_| c);
        super::hair::normals(&mut m);
        Some(m)
    }

    /// Cut every garment back to its edges. `rise` is how high the outer layer closes at the neck.
    pub fn cut(&self, pieces: &mut [Piece], rise: f32) {
        // under an untucked top the trousers end a little above its hem and lie further in, or they
        // come through it; a dress has no hem to hide them under
        let waist = if self.hem < self.waist && self.hem > self.waist - 0.2 { self.hem + 0.035 } else { self.waist };
        let waist = waist.min(self.waist);
        for p in pieces {
            if p.what == "bottom" && waist < self.waist {
                for (q, n) in p.mesh.pos.iter_mut().zip(&p.mesh.nrm) {
                    *q = *q - *n * (0.007 * ((q.y - self.hem + 0.008) / 0.012).clamp(0.0, 1.0));
                }
            }
            let keep: &dyn Fn(V3) -> f32 = match p.what {
                "skin" => &|q| {
                    // under a closed top the skin ends just below the neckline: coarse cloth cuts
                    // into skin that goes on further
                    let d = q - self.neck;
                    let buried = self.closed && d.y > -0.12 && v3(d.x, 0.0, d.z).len() < self.neck_r + 0.08;
                    let top = if buried { 0.006 - self.neckline(q, rise) } else { 1.0 };
                    // of the skin under a long sleeve only the last stretch is ever seen
                    if self.sleeve.1 <= 0.8 {
                        return top;
                    }
                    let past = along(q, &self.sleeve.0, self.sleeve.1 - 0.06);
                    top.min(if past >= 1.0 { 1.0 } else { -past })
                },
                "top" | "lapel" => {
                    &|q| self.neckline(q, rise).min(q.y - self.hem).min(along(q, &self.sleeve.0, self.sleeve.1))
                }
                "inner" => &|q| self.neckline(q, rise - 0.012).min(q.y - self.hem - 0.01),
                "bottom" => &|q| (waist - q.y).min(along(q, &self.leg.0, self.leg.1)),
                // the head reaches down into the collar too; only what lies under the height of the
                // neck hole goes, the jaw stays
                "head" if self.closed => &|q| {
                    let d = q - self.neck;
                    let front = (d.dot(self.fwd) / 0.08).clamp(0.0, 1.0);
                    d.y - (rise - 0.045 * front) + 0.006
                },
                _ => continue,
            };
            p.mesh = clip_mesh(&p.mesh, keep).0;
            if matches!(p.what, "top" | "inner") {
                relax_rim(&mut p.mesh, &|q| self.near_cuff(q));
            }
        }
    }
}
/// Which points lie on an open edge; points are welded by place, so a uv seam is no edge.
fn open_points(m: &Mesh) -> Vec<bool> {
    use std::collections::BTreeMap;
    let key = |p: V3| ((p.x * 1e5) as i64, (p.y * 1e5) as i64, (p.z * 1e5) as i64);
    let mut edges: BTreeMap<[(i64, i64, i64); 2], u32> = BTreeMap::new();
    for t in m.idx.as_chunks::<3>().0 {
        for k in 0..3 {
            let mut e = [key(m.pos[t[k] as usize]), key(m.pos[t[(k + 1) % 3] as usize])];
            e.sort_unstable();
            *edges.entry(e).or_default() += 1;
        }
    }
    let open: std::collections::BTreeSet<(i64, i64, i64)> =
        edges.iter().filter(|(e, n)| **n == 1 && e[0] != e[1]).flat_map(|(e, _)| *e).collect();
    m.pos.iter().map(|&p| open.contains(&key(p))).collect()
}

/// The points of a ring round a standing axis, as (side, up, front), moved onto the smoothest
/// mirrored curve through them: distance and height as a short cosine series of the angle from
/// the front. None if they are too few or do not go most of the way round.
fn round_ring(ring: &[(f32, f32, f32)]) -> Option<Vec<(f32, f32, f32)>> {
    const N: usize = 4;
    if ring.len() < 8 {
        return None;
    }
    let (lo, hi) = ring.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.2), m.1.max(p.2)));
    let cz = (lo + hi) * 0.5;
    let polar: Vec<(f32, f32, f32)> = ring.iter().map(|&(x, y, z)| (x.atan2(z - cz), x.hypot(z - cz), y)).collect();
    if !polar.iter().any(|p| p.0.abs() < 0.8) || !polar.iter().any(|p| p.0.abs() > 2.3) {
        return None;
    }
    // least squares for both series at once: the same matrix, two right sides
    let mut a = [[0.0f64; N + 2]; N];
    for &(angle, r, y) in &polar {
        let c: [f64; N] = std::array::from_fn(|k| f64::from((k as f32 * angle).cos()));
        for i in 0..N {
            for j in 0..N {
                a[i][j] += c[i] * c[j];
            }
            a[i][N] += c[i] * f64::from(r);
            a[i][N + 1] += c[i] * f64::from(y);
        }
    }
    for col in 0..N {
        if a[col][col].abs() < 1e-9 {
            return None;
        }
        for row in 0..N {
            if row != col {
                let f = a[row][col] / a[col][col];
                let pivot = a[col];
                for (v, p) in a[row].iter_mut().zip(pivot) {
                    *v -= f * p;
                }
            }
        }
    }
    let at = |angle: f32, side: usize| {
        (0..N).map(|k| (a[k][N + side] / a[k][k]) as f32 * (k as f32 * angle).cos()).sum::<f32>()
    };
    Some(
        polar
            .iter()
            .map(|&(angle, _, _)| {
                let r = at(angle, 0);
                (r * angle.sin(), at(angle, 1), cz + r * angle.cos())
            })
            .collect(),
    )
}

/// Cut coarse, a shoe's rim can end up inside the ankle: skin that has shoe just beneath it is
/// pulled in under the shoe.
pub(super) fn under_shoes(pieces: &mut [Piece]) {
    let shoes: Vec<[V3; 3]> = pieces
        .iter()
        .filter(|p| p.what == "shoes")
        .flat_map(|p| p.mesh.idx.as_chunks::<3>().0.iter().map(|t| t.map(|i| p.mesh.pos[i as usize])))
        .collect();
    let top = shoes.iter().flatten().fold(f32::MIN, |m, q| m.max(q.y));
    for p in pieces.iter_mut().filter(|p| p.what == "skin") {
        // the normals of the faces as cut: the smooth ones still lean as on the whole body
        let mut normals = vec![V3::ZERO; p.mesh.pos.len()];
        for t in p.mesh.idx.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| p.mesh.pos[i as usize]);
            for &i in t {
                normals[i as usize] += (b - a).cross(c - a);
            }
        }
        for (q, n) in p.mesh.pos.iter_mut().zip(&normals) {
            if q.y > top + 0.02 {
                continue;
            }
            // the farthest shoe wall within a centimetre or so, straight inwards
            let d = n.norm() * -1.0;
            let deep = shoes.iter().fold(0.0f32, |m, &[a, b, c]| {
                let (e1, e2) = (b - a, c - a);
                let h = d.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-12 {
                    return m;
                }
                let s = *q - a;
                let r = s.cross(e1);
                let (u, v, k) = (s.dot(h) / det, d.dot(r) / det, e2.dot(r) / det);
                if u >= -0.02 && v >= -0.02 && u + v <= 1.02 && k > 0.0 && k < 0.014 { m.max(k) } else { m }
            });
            if deep > 0.0 {
                *q += d * (deep + 0.002);
            }
        }
    }
}

/// Take the teeth out of a cut edge: each point of an open edge moves toward its two neighbours
/// along that edge. Points are welded by place, so uv seams do not split the edge. A step in and
/// a step back out, or every round opening would shrink onto the body; `hold` keeps points.
fn relax_rim(m: &mut Mesh, hold: &dyn Fn(V3) -> bool) {
    use std::collections::BTreeMap;
    let key = |p: V3| ((p.x * 1e5) as i64, (p.y * 1e5) as i64, (p.z * 1e5) as i64);
    let mut ids = BTreeMap::new();
    let weld: Vec<usize> = m
        .pos
        .iter()
        .map(|&p| {
            let n = ids.len();
            *ids.entry(key(p)).or_insert(n)
        })
        .collect();
    let mut at = vec![V3::ZERO; ids.len()];
    for (&w, &p) in weld.iter().zip(&m.pos) {
        at[w] = p;
    }
    let mut edges: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for t in m.idx.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (weld[t[k] as usize], weld[t[(k + 1) % 3] as usize]);
            if a != b {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut rim = vec![Vec::new(); at.len()];
    for (&(a, b), &n) in &edges {
        if n == 1 {
            rim[a].push(b);
            rim[b].push(a);
        }
    }
    for k in [0.5, -0.53].into_iter().cycle().take(40) {
        let next: Vec<V3> = (0..at.len())
            .map(|v| match rim[v][..] {
                [a, b] if !hold(at[v]) => at[v].lerp((at[a] + at[b]) * 0.5, k),
                _ => at[v],
            })
            .collect();
        at = next;
    }
    for (p, &w) in m.pos.iter_mut().zip(&weld) {
        *p = at[w];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ragged_neck_ring_becomes_smooth_and_mirrored() {
        let ragged: Vec<(f32, f32, f32)> = (0..40)
            .map(|i| {
                let a = -3.1 + 6.2 * i as f32 / 39.0;
                let r = 0.07 + if i % 2 == 0 { 0.006 } else { -0.006 };
                (r * a.sin(), -0.02 * a.cos(), r * a.cos())
            })
            .collect();
        let even = round_ring(&ragged).unwrap();
        for (p, q) in even.iter().zip(&ragged) {
            assert!((p.0.hypot(p.2) - 0.07).abs() < 0.003, "{p:?}");
            assert!((p.1 - q.1).abs() < 0.003);
        }
        assert!(round_ring(&ragged[..5]).is_none());
    }
}
