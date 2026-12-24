//! What makes a road read as a street: lamps, bins, signs, benches, bollards on the pavement,
//! drains and manholes in the carriageway, zebra stripes before every crossing.

use super::road::{ASPHALT_TOP, KERB_W, Road};
use crate::lang::kit::building::geo::Kit;
use crate::math::{V3, v3};

/// Cap on each kind of thing, whatever the road length.
const MAX_EACH: usize = 400;

/// A place beside a road: `u` along it, `y` up, `v` towards its middle.
#[derive(Clone, Copy)]
struct Spot {
    o: [f32; 2],
    d: [f32; 2],
    side: f32,
}

impl Spot {
    fn p(&self, u: f32, y: f32, v: f32) -> V3 {
        let n = [-self.d[1] * self.side, self.d[0] * self.side];
        v3(self.o[0] + self.d[0] * u - n[0] * v, y, self.o[1] + self.d[1] * u - n[1] * v)
    }

    fn cube(&self, k: &mut Kit, part: &'static str, mat: &str, u: (f32, f32), y: (f32, f32), v: (f32, f32)) {
        let q = |y: f32| [self.p(u.0, y, v.0), self.p(u.1, y, v.0), self.p(u.1, y, v.1), self.p(u.0, y, v.1)];
        let (a, b) = (q(y.0), q(y.1));
        k.block(part, mat, [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]);
    }

    fn rod(&self, k: &mut Kit, part: &'static str, mat: &str, a: [f32; 3], b: [f32; 3], r: f32) {
        k.rod(part, mat, self.p(a[0], a[1], a[2]), self.p(b[0], b[1], b[2]), r, 8);
    }
}

const POLE: &str = "#3d444a metal=0.7 rough=0.5";

fn lamp(k: &mut Kit, s: &Spot, y: f32) {
    k.cone("lamp_posts", POLE, s.p(0.0, y - 0.01, 0.0), s.p(0.0, y + 0.5, 0.0), 0.14, 0.09, 10);
    k.cone("lamp_posts", POLE, s.p(0.0, y + 0.48, 0.0), s.p(0.0, y + 3.9, 0.0), 0.075, 0.055, 10);
    let arm = [[0.0, y + 3.88, 0.0], [0.0, y + 4.28, 0.18], [0.0, y + 4.44, 0.52], [0.0, y + 4.42, 0.86]];
    for w in arm.windows(2) {
        s.rod(k, "lamp_posts", POLE, w[0], w[1], 0.042);
    }
    s.cube(k, "lamp_heads", POLE, (-0.17, 0.17), (y + 4.36, y + 4.47), (0.72, 1.24));
    s.cube(k, "lamp_heads", POLE, (-0.11, 0.11), (y + 4.47, y + 4.52), (0.8, 1.14));
    s.cube(k, "glow", "#ffe2a8 emit=2.5", (-0.12, 0.12), (y + 4.33, y + 4.361), (0.82, 1.18));
}

fn bin(k: &mut Kit, s: &Spot, y: f32) {
    let green = "#2f5a43 rough=0.55";
    k.cone("bins", green, s.p(0.0, y + 0.08, 0.0), s.p(0.0, y + 0.86, 0.0), 0.2, 0.24, 14);
    k.cone("bin_rims", POLE, s.p(0.0, y + 0.84, 0.0), s.p(0.0, y + 0.92, 0.0), 0.26, 0.26, 14);
    k.cone("bins", green, s.p(0.0, y + 0.919, 0.0), s.p(0.0, y + 1.03, 0.0), 0.23, 0.09, 14);
    k.rod("bin_rims", POLE, s.p(0.0, y - 0.01, 0.0), s.p(0.0, y + 0.1, 0.0), 0.06, 8);
    for i in 0..10 {
        let t = i as f32 / 10.0 * std::f32::consts::TAU;
        let (a, b) = (s.p(0.205 * t.cos(), y + 0.14, 0.205 * t.sin()), s.p(0.245 * t.cos(), y + 0.8, 0.245 * t.sin()));
        k.rod("bin_rims", POLE, a, b, 0.012, 5);
    }
}

/// A sign on a pole: a round one, a warning triangle or a name plate, by `kind`.
fn sign(k: &mut Kit, s: &Spot, y: f32, kind: usize) {
    s.rod(k, "sign_posts", "#9aa0a4 metal=0.8 rough=0.4", [0.0, y - 0.01, 0.0], [0.0, y + 2.5, 0.0], 0.032);
    let top = y + 2.5;
    // the face looks along the road, towards who is coming
    match kind % 3 {
        0 => {
            k.rod("sign_red", "#b3261e rough=0.4", s.p(-0.05, top, 0.0), s.p(-0.035, top, 0.0), 0.33, 20);
            k.rod("sign_white", "#f4f2ea rough=0.4", s.p(-0.062, top, 0.0), s.p(-0.049, top, 0.0), 0.255, 20);
            for (part, a, b) in [("3", -0.13, -0.03), ("0", 0.03, 0.13)] {
                // 30: two rings of a zone sign, the first one open
                let y0 = top - 0.11;
                let bar = |k: &mut Kit, v: (f32, f32), h: (f32, f32)| {
                    s.cube(k, "sign_black", "#16181a rough=0.5", (-0.07, -0.061), h, v);
                };
                bar(k, (a, b), (y0 + 0.19, y0 + 0.22));
                bar(k, (a, b), (y0, y0 + 0.03));
                bar(k, (a, a + 0.03), (y0 + 0.03, y0 + 0.19));
                if part == "3" {
                    bar(k, (a + 0.03, b), (y0 + 0.095, y0 + 0.125));
                } else {
                    bar(k, (b - 0.03, b), (y0 + 0.03, y0 + 0.19));
                }
            }
        }
        1 => {
            let tri = |k: &mut Kit, part: &'static str, mat: &str, u: (f32, f32), r: f32| {
                let c =
                    |u: f32| [s.p(u, top - r * 0.5, -r * 0.87), s.p(u, top - r * 0.5, r * 0.87), s.p(u, top + r, 0.0)];
                let (a, b) = (c(u.0), c(u.1));
                k.block(part, mat, [a[0], a[1], a[2], a[2], b[0], b[1], b[2], b[2]]);
            };
            tri(k, "sign_red", "#b3261e rough=0.4", (-0.05, -0.035), 0.44);
            tri(k, "sign_white", "#f4f2ea rough=0.4", (-0.062, -0.049), 0.3);
            s.cube(k, "sign_black", "#16181a rough=0.5", (-0.07, -0.061), (top - 0.03, top + 0.14), (-0.024, 0.024));
            s.cube(k, "sign_black", "#16181a rough=0.5", (-0.07, -0.061), (top - 0.1, top - 0.055), (-0.024, 0.024));
        }
        _ => {
            s.cube(k, "sign_white", "#f4f2ea rough=0.4", (-0.02, 0.02), (top - 0.08, top + 0.16), (-0.45, 0.45));
            s.cube(k, "sign_blue", "#1f4a86 rough=0.4", (-0.026, 0.026), (top - 0.05, top + 0.13), (-0.42, 0.42));
            for i in 0..6 {
                let v = -0.34 + 0.12 * i as f32;
                s.cube(k, "sign_white", "#f4f2ea rough=0.4", (-0.031, 0.031), (top + 0.0, top + 0.08), (v, v + 0.07));
            }
        }
    }
}

fn bench(k: &mut Kit, s: &Spot, y: f32) {
    let wood = "#8a5f3a rough=0.7";
    for u in [-0.75, 0.75] {
        s.cube(k, "bench_legs", POLE, (u - 0.03, u + 0.03), (y - 0.01, y + 0.42), (-0.2, -0.14));
        s.cube(k, "bench_legs", POLE, (u - 0.03, u + 0.03), (y - 0.01, y + 0.42), (0.16, 0.22));
        s.cube(k, "bench_legs", POLE, (u - 0.03, u + 0.03), (y + 0.36, y + 0.419), (-0.139, 0.159));
        s.rod(k, "bench_legs", POLE, [u, y + 0.38, -0.17], [u, y + 0.86, -0.3], 0.022);
    }
    for i in 0..4 {
        let v = -0.19 + 0.11 * i as f32;
        s.cube(k, "bench_slats", wood, (-0.85, 0.85), (y + 0.42, y + 0.455), (v, v + 0.09));
    }
    for i in 0..3 {
        let h = y + 0.57 + 0.11 * i as f32;
        let v = -0.21 - 0.028 * i as f32;
        s.cube(k, "bench_slats", wood, (-0.85, 0.85), (h, h + 0.085), (v - 0.035, v));
    }
}

fn drain(k: &mut Kit, s: &Spot) {
    let y = ASPHALT_TOP;
    let iron = "#24272a metal=0.8 rough=0.6";
    s.cube(k, "drains", iron, (-0.28, -0.24), (y - 0.01, y + 0.008), (-0.15, 0.15));
    s.cube(k, "drains", iron, (0.24, 0.28), (y - 0.01, y + 0.008), (-0.15, 0.15));
    for i in 0..6 {
        let v = -0.15 + 0.056 * i as f32;
        s.cube(k, "drains", iron, (-0.239, 0.239), (y - 0.01, y + 0.007), (v, v + 0.024));
    }
}

fn manhole(k: &mut Kit, s: &Spot) {
    let y = ASPHALT_TOP;
    k.rod("manholes", "#3a3d40 metal=0.8 rough=0.6", s.p(0.0, y - 0.02, 0.0), s.p(0.0, y + 0.006, 0.0), 0.36, 20);
    k.rod("manholes", "#2a2d30 metal=0.8 rough=0.7", s.p(0.0, y - 0.019, 0.0), s.p(0.0, y + 0.008, 0.0), 0.28, 20);
    for i in -2i32..=2 {
        let v = i as f32 * 0.09;
        let half = (0.25f32 * 0.25 - v * v).max(0.0).sqrt();
        s.cube(k, "manholes", "#3a3d40 metal=0.8 rough=0.6", (-half, half), (y, y + 0.01), (v - 0.0154, v + 0.0154));
    }
}

/// Distance in the plan from `p` to the leg a -> b.
fn to_leg(p: [f32; 2], a: [f64; 2], b: [f64; 2]) -> f32 {
    let (a, b) = ([a[0] as f32, a[1] as f32], [b[0] as f32, b[1] as f32]);
    let d = [b[0] - a[0], b[1] - a[1]];
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
    (p[0] - a[0] - d[0] * t).hypot(p[1] - a[1] - d[1] * t)
}

/// True if `p` keeps clear of every carriageway (and its kerb) by `room`.
fn free(roads: &[Road], p: [f32; 2], room: f32) -> bool {
    roads.iter().all(|r| r.pts.windows(2).all(|s| to_leg(p, s[0], s[1]) >= (r.w / 2.0 + KERB_W) as f32 + room))
}

/// Where along the leg a -> b (metres from a) other roads cross it, with their width.
fn crossings(roads: &[Road], me: usize, a: [f64; 2], b: [f64; 2]) -> Vec<(f32, f32)> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let len = d[0].hypot(d[1]);
    let mut out = Vec::new();
    for r in roads.iter().enumerate().filter(|r| r.0 != me).map(|r| r.1) {
        for s in r.pts.windows(2) {
            let e = [s[1][0] - s[0][0], s[1][1] - s[0][1]];
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() < 1e-6 {
                continue;
            }
            let c = [s[0][0] - a[0], s[0][1] - a[1]];
            let t = (c[0] * e[1] - c[1] * e[0]) / den;
            let u = (c[0] * d[1] - c[1] * d[0]) / den;
            if (-0.02..=1.02).contains(&t) && (-0.02..=1.02).contains(&u) {
                out.push(((t * len) as f32, r.w as f32));
            }
        }
    }
    out
}

fn zebra(k: &mut Kit, s: &Spot, width: f32) {
    let y = ASPHALT_TOP;
    let n = ((width - 0.4) / 0.9).floor().max(1.0) as usize;
    let start = -(n as f32 * 0.9 - 0.45) / 2.0;
    for i in 0..n {
        let v = start + 0.9 * i as f32;
        s.cube(k, "zebra", "#ecebe2 rough=0.7", (-1.25, 1.25), (y - 0.01, y + 0.005), (v, v + 0.45));
    }
}

/// Everything that stands on or lies in the roads; `walk_top` is the pavement's height.
pub(super) fn furnish(roads: &[Road], walk_top: f32) -> Kit {
    let mut k = Kit::default();
    let mut count = [0usize; 6];
    let mut guarded: Vec<[f32; 2]> = Vec::new();
    for (i, r) in roads.iter().enumerate().filter(|(_, r)| r.props) {
        let w = r.w as f32;
        for (leg, pt) in r.pts.windows(2).enumerate() {
            let a = [pt[0][0] as f32, pt[0][1] as f32];
            let d = [(pt[1][0] - pt[0][0]) as f32, (pt[1][1] - pt[0][1]) as f32];
            let len = d[0].hypot(d[1]);
            let d = [d[0] / len, d[1] / len];
            // a spot `u` metres along the leg, `off` metres from the middle
            let spot = |u: f32, side: f32, off: f32| Spot {
                o: [a[0] + d[0] * u - d[1] * side * off, a[1] + d[1] * u + d[0] * side * off],
                d,
                side,
            };
            for (at, other) in crossings(roads, i, pt[0], pt[1]) {
                for dir in [-1.0f32, 1.0] {
                    let u = at + dir * (other / 2.0 + 2.6);
                    if u > 1.3 && u < len - 1.3 && count[0] < MAX_EACH {
                        zebra(&mut k, &spot(u, 1.0, 0.0), w);
                        count[0] += 1;
                    }
                }
            }
            let mut u = 7.0;
            while u < len - 1.0 && count[1] < MAX_EACH {
                let s = spot(u, if count[1] % 2 == 0 { 1.0 } else { -1.0 }, w / 2.0 - 0.22);
                drain(&mut k, &s);
                count[1] += 1;
                if count[1] % 2 == 0 {
                    manhole(&mut k, &spot(u + 3.0, 1.0, w * 0.22));
                }
                u += 11.0;
            }
            if r.walk < 0.8 {
                continue;
            }
            let near = w / 2.0 + KERB_W as f32 + 0.32;
            let far = w / 2.0 + KERB_W as f32 + r.walk as f32 - 0.4;
            let mut u = 4.0 + 3.0 * (leg % 2) as f32;
            while u < len - 1.0 && count[2] < MAX_EACH {
                let side = if count[2] % 2 == 0 { 1.0 } else { -1.0 };
                let s = spot(u, side, near);
                if free(roads, s.o, 0.25) {
                    lamp(&mut k, &s, walk_top);
                }
                if count[2] % 2 == 0 {
                    let s = spot(u + 1.1, side, near);
                    if free(roads, s.o, 0.25) {
                        bin(&mut k, &s, walk_top);
                    }
                }
                if count[2] % 3 == 1 && r.walk >= 1.4 {
                    let s = spot(u + 5.0, side, far);
                    if u + 6.0 < len && free(roads, s.o, 0.5) {
                        bench(&mut k, &s, walk_top);
                    }
                }
                count[2] += 1;
                u += 12.0;
            }
            for (j, (u, side)) in [(2.2f32, -1.0f32), (len - 2.2, 1.0)].into_iter().enumerate() {
                let s = spot(u, side, near);
                if len > 8.0 && count[3] < MAX_EACH && free(roads, s.o, 0.25) {
                    sign(&mut k, &s, walk_top, count[3] + j);
                    count[3] += 1;
                }
            }
        }
        // bollards guard the pavement corners at each crossing
        for pt in r.pts.windows(2) {
            let len = (pt[1][0] - pt[0][0]).hypot(pt[1][1] - pt[0][1]) as f32;
            let d = [(pt[1][0] - pt[0][0]) as f32 / len, (pt[1][1] - pt[0][1]) as f32 / len];
            for (at, other) in crossings(roads, i, pt[0], pt[1]) {
                for (dir, side) in [(-1.0f32, 1.0f32), (-1.0, -1.0), (1.0, 1.0), (1.0, -1.0)] {
                    let u = at + dir * (other / 2.0 + KERB_W as f32 + 0.45);
                    let off = w / 2.0 + KERB_W as f32 + 0.45;
                    let o = [
                        pt[0][0] as f32 + d[0] * u - d[1] * side * off,
                        pt[0][1] as f32 + d[1] * u + d[0] * side * off,
                    ];
                    // both roads of a crossing meet the same corner: one bollard is enough
                    let taken = guarded.iter().any(|g: &[f32; 2]| (g[0] - o[0]).hypot(g[1] - o[1]) < 0.3);
                    if !taken && r.walk >= 0.8 && count[4] < MAX_EACH && u > 0.0 && u < len && free(roads, o, 0.2) {
                        guarded.push(o);
                        let s = Spot { o, d, side };
                        k.cone(
                            "bollards",
                            POLE,
                            s.p(0.0, walk_top - 0.01, 0.0),
                            s.p(0.0, walk_top + 0.8, 0.0),
                            0.07,
                            0.055,
                            10,
                        );
                        k.blob("bollards", POLE, s.p(0.0, walk_top + 0.83, 0.0), 0.075);
                        count[4] += 1;
                    }
                }
            }
        }
    }
    k
}

#[cfg(test)]
mod tests {
    use super::*;

    fn road(pts: &[[f64; 2]]) -> Road {
        Road { pts: pts.to_vec(), w: 6.0, walk: 2.0, kerb: 0.12, lines: true, mat: "asphalt".into(), props: true }
    }

    #[test]
    fn nothing_stands_on_a_carriageway() {
        let roads = [road(&[[-40.0, 0.0], [40.0, 0.0]]), road(&[[0.0, -40.0], [0.0, 40.0]])];
        let k = furnish(&roads, 0.14);
        for name in ["lamp_posts", "bins", "bench_legs", "sign_posts", "bollards"] {
            let part = k.parts.iter().find(|p| p.0 == name).unwrap_or_else(|| panic!("no {name}"));
            for p in &part.2.pos {
                // lamp arms may reach over the road, high up
                assert!(p.y > 2.0 || (p.x.abs() > 3.15 && p.z.abs() > 3.15), "{name} at {p:?}");
            }
        }
        // zebras before and after the crossing on both roads
        assert!(k.parts.iter().any(|p| p.0 == "zebra" && p.2.pos.iter().any(|q| q.x > 4.0)));
        assert!(k.parts.iter().any(|p| p.0 == "zebra" && p.2.pos.iter().any(|q| q.z < -4.0)));
    }
}
