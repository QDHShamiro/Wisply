//! Roads along points: asphalt, kerb, pavement and lane dashes. All roads of a model are cut
//! against each other, so crossings and T-junctions join without overlapping faces.

use super::flat::{self, P, Poly};
use crate::mesh::Raw;

pub(super) const KERB_W: f64 = 0.15;
pub(super) const ASPHALT_TOP: f32 = 0.03;
/// Layers reach into what they lie on, so no two faces share a plane.
const UNDER: f32 = -0.02;
const MAX_PIECES: usize = 6000;
const MAX_DASHES: usize = 5000;

pub(super) struct Road {
    pub pts: Vec<P>,
    pub w: f64,
    pub walk: f64,
    /// height of the kerb above the asphalt
    pub kerb: f32,
    pub lines: bool,
    pub mat: String,
    /// lamps, bins, signs and the rest
    pub props: bool,
}

impl Road {
    /// Half width including kerb and pavement.
    pub fn outer_half(&self) -> f64 {
        self.w / 2.0 + if self.walk > 0.0 { KERB_W + self.walk } else { 0.0 }
    }
}

fn dir(a: P, b: P) -> P {
    let (x, z) = (b[0] - a[0], b[1] - a[1]);
    let l = x.hypot(z).max(1e-12);
    [x / l, z / l]
}

fn off(p: P, d: P, k: f64) -> P {
    [p[0] + d[0] * k, p[1] + d[1] * k]
}

/// The strip of half width `half` along the points: one quad per leg and a wedge in each bend.
fn strip(pts: &[P], half: f64) -> Vec<Poly> {
    let mut out = Vec::new();
    for s in pts.windows(2) {
        let d = dir(s[0], s[1]);
        let n = [-d[1], d[0]];
        let quad = vec![off(s[0], n, half), off(s[0], n, -half), off(s[1], n, -half), off(s[1], n, half)];
        out.push(flat::turned_left(quad));
    }
    for s in pts.windows(3) {
        let (a, b) = (dir(s[0], s[1]), dir(s[1], s[2]));
        let turn = a[0] * b[1] - a[1] * b[0];
        if turn.abs() < 1e-6 {
            continue;
        }
        // the gap opens on the outer side of the bend
        let k = -turn.signum();
        let (m, n) = ([-a[1] * k, a[0] * k], [-b[1] * k, b[0] * k]);
        let p = s[1];
        let both = 1.0 + m[0] * n[0] + m[1] * n[1];
        let mut wedge = vec![p, off(p, m, half)];
        // a mitre, cut off where it would reach far out
        if both > 0.3 {
            wedge.push(off(p, [m[0] + n[0], m[1] + n[1]], half / both));
        }
        wedge.push(off(p, n, half));
        out.push(flat::turned_left(wedge));
    }
    out
}

/// Dashes of 2 m with 2 m gaps down the middle, none where another road comes in.
fn dashes(roads: &[Road]) -> Vec<Poly> {
    let near: Vec<Vec<Poly>> = roads.iter().map(|r| strip(&r.pts, r.w / 2.0 + 4.0)).collect();
    let mut out = Vec::new();
    for (i, r) in roads.iter().enumerate().filter(|(_, r)| r.lines) {
        let legs = r.pts.len() - 1;
        for (k, s) in r.pts.windows(2).enumerate() {
            let len = (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]);
            let lead = if k > 0 { r.w / 2.0 } else { 0.5 };
            let tail = if k + 1 < legs { r.w / 2.0 } else { 0.5 };
            let free = len - lead - tail;
            let n = (((free + 2.0) / 4.0).floor().max(0.0) as usize).min(MAX_DASHES);
            let d = dir(s[0], s[1]);
            let side = [-d[1], d[0]];
            let start = lead + (free - (4.0 * n as f64 - 2.0)) / 2.0;
            for j in 0..n {
                let a = off(s[0], d, start + 4.0 * j as f64);
                let b = off(a, d, 2.0);
                let dash = flat::turned_left(vec![
                    off(a, side, 0.06),
                    off(a, side, -0.06),
                    off(b, side, -0.06),
                    off(b, side, 0.06),
                ]);
                let whole = flat::area(&dash);
                let crossed = near
                    .iter()
                    .enumerate()
                    .filter(|(o, _)| *o != i)
                    .flat_map(|(_, q)| q)
                    .any(|q| flat::subtract(&dash, q).iter().map(|p| flat::area(p)).sum::<f64>() < whole - 1e-6);
                if !crossed && out.len() < MAX_DASHES {
                    out.push(dash);
                }
            }
        }
    }
    out
}

fn kerb_top(roads: &[Road]) -> f32 {
    ASPHALT_TOP + roads.iter().map(|r| r.kerb).fold(0.0, f32::max)
}

/// A centimetre under the kerb, so the two read apart.
pub(super) fn walk_top(roads: &[Road]) -> f32 {
    (kerb_top(roads) - 0.01).max(0.01)
}

/// (part name, material, mesh) of everything the roads are made of.
pub(super) fn build(roads: &[Road]) -> Result<Vec<(&'static str, String, Raw)>, &'static str> {
    let too_much = "the roads cross each other too often";
    let all = |f: &dyn Fn(&Road) -> Option<f64>| -> Vec<Poly> {
        roads.iter().filter_map(|r| f(r).map(|half| strip(&r.pts, half))).flatten().collect()
    };
    let lanes = all(&|r| Some(r.w / 2.0));
    let kerbs = all(&|r| (r.walk > 0.0).then_some(r.w / 2.0 + KERB_W));
    let walks = all(&|r| (r.walk > 0.0).then(|| r.outer_half()));
    let asphalt = flat::disjoint(&lanes, &[], MAX_PIECES).ok_or(too_much)?;
    let kerb = flat::disjoint(&kerbs, &lanes, MAX_PIECES).ok_or(too_much)?;
    let taken: Vec<Poly> = lanes.iter().chain(&kerbs).cloned().collect();
    let walk = flat::disjoint(&walks, &taken, MAX_PIECES).ok_or(too_much)?;
    let mat = roads.first().map_or_else(|| "asphalt".into(), |r| r.mat.clone());
    let kerb_top = kerb_top(roads);
    let layers = [
        ("road", mat, asphalt, UNDER, ASPHALT_TOP),
        ("road_kerb", "#b4b2ac".into(), kerb, UNDER, kerb_top),
        ("road_walk", "concrete".into(), walk, UNDER, walk_top(roads)),
        ("road_lines", "#e8e6da".into(), dashes(roads), ASPHALT_TOP - 0.01, ASPHALT_TOP + 0.004),
    ];
    Ok(layers
        .into_iter()
        .filter(|l| !l.2.is_empty())
        .map(|(name, mat, pieces, y0, y1)| (name, mat, flat::extrude(&pieces, y0, y1)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn road(pts: &[P]) -> Road {
        Road { pts: pts.to_vec(), w: 6.0, walk: 1.5, kerb: 0.12, lines: true, mat: "asphalt".into(), props: true }
    }

    fn top_area(m: &Raw) -> f64 {
        let p = |i: u32| m.pos[i as usize];
        let top = m.pos.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        m.tri
            .iter()
            .filter(|t| t.iter().all(|&i| (p(i).y - top).abs() < 1e-6))
            .map(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).y as f64 / 2.0)
            .sum()
    }

    #[test]
    fn a_crossing_counts_its_square_once() {
        let roads = [road(&[[-20.0, 0.0], [20.0, 0.0]]), road(&[[0.0, -20.0], [0.0, 20.0]])];
        let got = build(&roads).unwrap();
        let area = |name: &str| top_area(&got.iter().find(|g| g.0 == name).unwrap().2);
        assert!((area("road") - (2.0 * 240.0 - 36.0)).abs() < 0.01, "{}", area("road"));
        // two kerb lines of 0.15 per road, each interrupted by the other road's asphalt
        assert!((area("road_kerb") - (2.0 * 2.0 * 0.15 * 34.0 - 4.0 * 0.15 * 0.15)).abs() < 0.01);
    }

    #[test]
    fn a_bend_has_no_gap() {
        let got = build(&[road(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]])]).unwrap();
        // a mitred right angle covers exactly the length of its middle line times the width
        assert!((top_area(&got[0].2) - 120.0).abs() < 0.01, "{}", top_area(&got[0].2));
    }
}
