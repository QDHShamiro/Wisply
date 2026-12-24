//! Does it stand: centre of mass from the densities of its materials, the footprint it
//! rests on, the angle and the push that tip it over.

use super::solid::{P3, Solid};

const G: f64 = 9.81;

/// Volume, mass and centre of mass of the union of all shells.
#[derive(Clone, Copy, Debug)]
pub struct Mass {
    /// m3
    pub volume: f64,
    /// kg
    pub mass: f64,
    pub com: P3,
}

/// Measured through 400 x 400 lines; `rho(tri)` is the density of the body owning a triangle.
pub fn mass(solid: &Solid, rho: impl Fn(u32) -> f64) -> Mass {
    let (lo, hi) = (solid.min(), solid.max());
    let line = |a: usize| (0..=200).map(|i| lo[a] + (hi[a] - lo[a]) * i as f64 / 200.0).collect::<Vec<_>>();
    let (x, y) = (line(0), line(1));
    let (mut volume, mut mass, mut moment) = (0.0, 0.0, [0.0; 3]);
    if !solid.tri.is_empty() {
        solid.columns(&x, &y, 2, |i, j, area, a, b, tri| {
            let v = area * (b - a);
            let m = v * rho(tri);
            volume += v;
            mass += m;
            moment[0] += m * (x[i] + x[i + 1]) / 2.0;
            moment[1] += m * (y[j] + y[j + 1]) / 2.0;
            moment[2] += m * (a + b) / 2.0;
        });
    }
    let com = if mass > 0.0 { moment.map(|v| v / mass) } else { [0.0; 3] };
    Mass { volume, mass, com }
}

#[derive(Clone, Debug)]
pub struct Stand {
    pub mass: f64,
    /// height of the centre of mass above the floor, m
    pub com_height: f64,
    pub com: P3,
    /// distance from the point below the centre of mass to the nearest tipping edge, m
    /// (negative: it is outside the footprint and the model falls)
    pub margin: f64,
    /// tilt that makes it fall, degrees, in the weakest direction
    pub angle: f64,
    /// horizontal force at the top that tips it, N
    pub push: f64,
    pub height: f64,
    /// where it tips to: "front", "back", "left", "right"
    pub towards: &'static str,
    /// rests on a point or a line only
    pub rocks: bool,
}

/// Convex hull in the floor plane, counter clockwise (Andrew).
fn hull(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let turn = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(p.len() * 2);
    for pass in 0..2 {
        let start = out.len();
        let mut add = |q: [f64; 2]| {
            while out.len() >= start + 2 && turn(out[out.len() - 2], out[out.len() - 1], q) <= 1e-12 {
                out.pop();
            }
            out.push(q);
        };
        if pass == 0 {
            p.iter().for_each(|&q| add(q));
        } else {
            p.iter().rev().for_each(|&q| add(q));
        }
        out.pop();
    }
    out
}

pub fn run(solid: &Solid, m: Mass) -> Option<Stand> {
    if solid.tri.is_empty() || m.mass <= 0.0 {
        return None;
    }
    let floor = solid.min()[1];
    let height = solid.max()[1] - floor;
    let near = (height * 0.002).max(5e-4).min(height * 0.05);
    let feet: Vec<[f64; 2]> =
        solid.tri.iter().flatten().filter(|p| p[1] - floor <= near).map(|p| [p[0], p[2]]).collect();
    let h = hull(feet);
    let c = [m.com[0], m.com[2]];
    let com_height = (m.com[1] - floor).max(1e-9);
    let area: f64 = (0..h.len()).map(|i| h[i][0] * h[(i + 1) % h.len()][1] - h[(i + 1) % h.len()][0] * h[i][1]).sum();
    let rocks = h.len() < 3 || area.abs() < 1e-10;
    // (margin, outward direction) of the weakest edge
    let mut weakest = (f64::INFINITY, [0.0, 1.0]);
    for i in 0..h.len() {
        let (a, b) = (h[i], h[(i + 1) % h.len()]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let l = e[0].hypot(e[1]);
        if l <= 0.0 {
            continue;
        }
        let out = [e[1] / l, -e[0] / l];
        let d = -((c[0] - a[0]) * out[0] + (c[1] - a[1]) * out[1]);
        if d < weakest.0 {
            weakest = (d, out);
        }
    }
    let mut margin = if weakest.0.is_finite() { weakest.0 } else { 0.0 };
    if rocks {
        margin = margin.min(0.0);
    }
    let d = weakest.1;
    let towards = match (d[0].abs() > d[1].abs(), d[0] > 0.0, d[1] > 0.0) {
        (true, true, _) => "right",
        (true, false, _) => "left",
        (false, _, true) => "front",
        (false, _, false) => "back",
    };
    Some(Stand {
        mass: m.mass,
        com_height,
        com: m.com,
        margin,
        angle: (margin.max(0.0) / com_height).atan().to_degrees(),
        push: m.mass * G * margin.max(0.0) / height.max(1e-9),
        height,
        towards,
        rocks,
    })
}
