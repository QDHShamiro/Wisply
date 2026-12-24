//! Involute gears and racks (20 degree pressure angle) as 2D outlines, the way two of them mesh
//! (ratio, turn of the second one so that teeth meet gaps) and how deep they cut into each other.
//! The root of a tooth is the path of the cutter's corner, so small gears are undercut like real ones.

use crate::exact::{point_in_poly, triangulate};
use crate::math::{V3, Xf, v3};
use crate::mesh::Raw;
use std::f64::consts::PI;

const ALPHA: f64 = 20.0 * PI / 180.0;
/// Tooth height above and below the pitch line, in modules.
const ADD: f64 = 1.0;
const DED: f64 = 1.25;
/// Play of a pair of teeth along the pitch line, in modules (half of it on each gear).
pub const BACKLASH: f64 = 0.05;
/// Points per flank of the involute and of the root curve.
const FLANK: usize = 6;
const ROOT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Outer,
    /// teeth on the inside of a ring
    Inner,
    Rack,
}

/// What a `gear` or `rack` line makes, kept with its body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    pub kind: Kind,
    pub teeth: u32,
    pub module: f32,
    pub width: f32,
    /// degrees at the pitch circle
    pub helix: f32,
}

impl Gear {
    /// Pitch radius (a rack has none).
    pub fn radius(&self) -> f32 {
        self.module * self.teeth as f32 / 2.0
    }
    pub fn pitch(&self) -> f32 {
        self.module * PI as f32
    }
    /// Teeth as outline; for a ring the outline of the hole.
    pub fn outline(&self) -> Vec<[f32; 2]> {
        match self.kind {
            Kind::Rack => rack(self.teeth, self.module as f64, 0.0),
            k => teeth(self.teeth, self.module as f64, k == Kind::Inner),
        }
    }
    /// `spokes=n`: the openings between hub, rim and `n` spokes; none when there is no room for them.
    pub fn pockets(&self, n: u32, bore: f32) -> Vec<Vec<[f32; 2]>> {
        use std::f32::consts::PI;
        let r = self.radius();
        let out = r - 1.25 * self.module - (2.2 * self.module).max(0.06 * r);
        let hub = (bore * 1.9).max(0.2 * r);
        let step = PI / n as f32;
        let wide = (0.13 * r).min(1.1 * hub * step.sin());
        // half the opening as an angle, so that a spoke is equally wide all the way
        let half = |q: f32| step - (wide / (2.0 * q)).asin();
        if out - hub < 0.2 * r {
            return Vec::new();
        }
        let soft = |q: f32, most: f32| (0.25 * (out - hub)).min(most * half(q) * q);
        let (fo, fi) = (soft(out, 0.5), soft(hub, 0.9));
        let at = |q: f32, a: f32| [q * a.cos(), q * a.sin()];
        let round = |a: [f32; 2], c: [f32; 2], b: [f32; 2]| {
            (0..=5).map(move |i| {
                let k = i as f32 / 5.0;
                [0, 1].map(|j| a[j] * (1.0 - k) * (1.0 - k) + c[j] * 2.0 * k * (1.0 - k) + b[j] * k * k)
            })
        };
        // one side (angle > 0) from the middle of the rim to the middle of the hub, then its mirror image back
        let (ao, ai) = (half(out), half(hub));
        let mut side: Vec<[f32; 2]> = (0..6).map(|i| at(out, (ao - fo / out) * i as f32 / 6.0)).collect();
        side.extend(round(at(out, ao - fo / out), at(out, ao), at(out - fo, half(out - fo))));
        side.extend(round(at(hub + fi, half(hub + fi)), at(hub, ai), at(hub, ai - fi / hub)));
        side.extend((0..3).rev().map(|i| at(hub, (ai - fi / hub) * i as f32 / 3.0)));
        let back: Vec<[f32; 2]> = side[1..side.len() - 1].iter().rev().map(|p| [p[0], -p[1]]).collect();
        side.extend(back);
        let turned = |k: u32| {
            let (s, c) = (step * (2 * k + 1) as f32).sin_cos();
            side.iter().map(|p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c]).collect()
        };
        (0..n).map(turned).collect()
    }
}

fn inv(a: f64) -> f64 {
    a.tan() - a
}

/// Half the angle of a tooth at radius `rho`.
fn half_angle(rho: f64, r: f64, m: f64, play: f64, inner: bool) -> f64 {
    let rb = r * ALPHA.cos();
    let involute = |p: f64| PI * m / 4.0 / r + play + inv(ALPHA) - inv((rb / p.max(rb)).acos());
    if inner {
        return involute(rho);
    }
    // the corner of the straight cutter, DED below the pitch line, seen from the gear
    let deep = r - DED * m;
    let u = (rho * rho - deep * deep).max(0.0).sqrt();
    let corner = (PI * m / 4.0 + DED * m * ALPHA.tan()) / r + play - ((u / deep).atan() - u / r);
    let reach = r * ALPHA.sin() - DED * m / ALPHA.sin();
    let form = if reach > 0.0 { rb.hypot(reach) } else { rb };
    if rho < form { corner } else { involute(rho).min(corner) }
}

/// Outline of the teeth, counter-clockwise; the middle of tooth 0 is on +X. `inner`: the hole of a
/// ring, whose gaps are the teeth of this outline.
fn teeth(z: u32, m: f64, inner: bool) -> Vec<[f32; 2]> {
    let r = m * z as f64 / 2.0;
    let rb = r * ALPHA.cos();
    let play = BACKLASH * m / 4.0 / r * if inner { 1.0 } else { -1.0 };
    let (root, mut tip) = if inner { ((r - ADD * m).max(rb), r + DED * m) } else { (r - DED * m, r + ADD * m) };
    let half = |p: f64| half_angle(p, r, m, play, inner);
    // few teeth end in a point: stop where the tip is still 0.2 modules wide
    while half(tip) * tip < 0.1 * m && tip > r {
        tip -= 0.02 * m;
    }
    let mut radii = Vec::new();
    if !inner {
        let mid = rb.max(root + 0.45 * m).min(r);
        for i in 0..ROOT {
            // closer together at the bottom, where the curve turns
            let k = i as f64 / ROOT as f64;
            radii.push(root + (mid - root) * k * k);
        }
        radii.extend((0..=FLANK).map(|i| mid + (tip - mid) * i as f64 / FLANK as f64));
    } else {
        radii.extend((0..=FLANK).map(|i| root + (tip - root) * i as f64 / FLANK as f64));
    }
    let flank: Vec<(f64, f64)> = radii.iter().map(|&p| (p, half(p).min(PI / z as f64))).collect();
    let mut out = Vec::with_capacity(z as usize * flank.len() * 2);
    for t in 0..z {
        let mid = 2.0 * PI * t as f64 / z as f64;
        let point = |(p, a): (f64, f64)| [(p * (mid + a).cos()) as f32, (p * (mid + a).sin()) as f32];
        out.extend(flank.iter().map(|&(p, a)| point((p, -a))));
        out.extend(flank.iter().rev().map(|&(p, a)| point((p, a))));
    }
    out
}

/// A straight rack along X, teeth up, pitch line on y = 0, `base` under the gaps (0 = one module).
pub fn rack(z: u32, m: f64, base: f64) -> Vec<[f32; 2]> {
    let pitch = PI * m;
    let half = pitch / 4.0 - BACKLASH * m / 4.0;
    let (up, down) = (half - ADD * m * ALPHA.tan(), half + DED * m * ALPHA.tan());
    let end = z as f64 * pitch / 2.0;
    let low = -DED * m - if base > 0.0 { base } else { m };
    let mut out = vec![[-end, low], [end, low]];
    for i in (0..z).rev() {
        let x = (i as f64 - (z as f64 - 1.0) / 2.0) * pitch;
        out.extend([[x + down, -DED * m], [x + up, ADD * m], [x - up, ADD * m], [x - down, -DED * m]]);
    }
    // the corners over the ends of the bar
    out.insert(2, [end, -DED * m]);
    out.push([-end, -DED * m]);
    out.dedup();
    out.into_iter().map(|p| [p[0] as f32, p[1] as f32]).collect()
}

/// Rotation around Z from the middle to the ends of a helical gear, in degrees per metre.
pub fn twist(g: &Gear) -> f32 {
    if g.kind == Kind::Rack { 0.0 } else { (g.helix.to_radians().tan() / g.radius()).to_degrees() }
}

/// Outline and holes extruded along Z with a twist (helical gears); the middle layer is untwisted.
pub fn twisted(loops: &[Vec<[f32; 2]>], w: f32, deg_per_m: f32) -> Raw {
    let steps = ((deg_per_m * w).abs() / 4.0).ceil().clamp(1.0, 64.0) as u32;
    let flat: Vec<[f32; 2]> = loops.iter().flatten().copied().collect();
    let n = flat.len() as u32;
    let mut raw = Raw::default();
    for i in 0..=steps {
        let z = w * (i as f32 / steps as f32 - 0.5);
        let x = Xf::rot_z(deg_per_m * z);
        raw.pos.extend(flat.iter().map(|p| x.apply(v3(p[0], p[1], z))));
    }
    for t in triangulate(loops) {
        raw.tri.push([t[0], t[2], t[1]]);
        raw.tri.push(t.map(|i| i + n * steps));
    }
    let mut base = 0;
    for l in loops {
        let k = l.len() as u32;
        for s in 0..steps {
            for i in 0..k {
                let (a, b) = (base + i + s * n, base + (i + 1) % k + s * n);
                raw.tri.push([a, b, b + n]);
                raw.tri.push([a, b + n, a + n]);
            }
        }
        base += k;
    }
    raw.weld();
    raw.orient_outward();
    raw
}

/// A gear in the model: where its body put it.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub gear: Gear,
    pub at: V3,
    /// unit axis (local Z)
    pub axis: V3,
    /// unit direction of tooth 0 (local X)
    pub zero: V3,
    /// where the teeth of a rack point (local Y)
    pub up: V3,
    /// size of the body's own scale
    pub scale: f32,
}

impl Placed {
    pub fn new(gear: Gear, x: &Xf) -> Placed {
        let [zero, up, axis] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].map(|d| x.dir(d));
        let scale = zero.len();
        Placed { gear, at: x.apply(V3::ZERO), axis: axis.norm(), zero: zero.norm(), up: up.norm(), scale }
    }
    /// The same gear after a turn around its axis (degrees) or, a rack, a way along itself (metres).
    pub fn moved(&self, by: f32) -> Placed {
        if self.gear.kind == Kind::Rack {
            return Placed { at: self.at + self.zero * by, ..*self };
        }
        let (s, c) = by.to_radians().sin_cos();
        let turn = |v: V3| v * c + self.axis.cross(v) * s;
        Placed { zero: turn(self.zero), up: turn(self.up), ..*self }
    }
    pub fn module(&self) -> f32 {
        self.gear.module * self.scale
    }
    pub fn radius(&self) -> f32 {
        self.gear.radius() * self.scale
    }
}

/// How `b` follows `a`.
#[derive(Clone, Copy, Debug)]
pub struct Mesh {
    /// turn of b per turn of a around their own axes; for a rack metres per degree (and back)
    pub ratio: f32,
    /// b has to be turned (degrees) or, a rack, moved along itself (metres) by this first
    pub phase: f32,
    /// from the pitch line where it should be: > 0 is too far apart
    pub gap: f32,
    /// distance of the centres (or centre and pitch line) that is right
    pub want: f32,
}

/// Do these two run together, and how? The text says why not.
pub fn mesh(a: &Placed, b: &Placed) -> Result<Mesh, String> {
    let (ma, mb) = (a.module(), b.module());
    if (ma / mb - 1.0).abs() > 0.01 {
        return Err(format!("the modules differ ({ma} and {mb} m), such teeth never fit"));
    }
    if a.axis.dot(b.axis).abs() < 0.999 {
        return Err("their axes are not parallel; only gears side by side run together".into());
    }
    let same = a.axis.dot(b.axis).signum();
    let between = b.at - a.at;
    let flat = between - a.axis * between.dot(a.axis);
    match (a.gear.kind, b.gear.kind) {
        (Kind::Rack, Kind::Rack) => Err("two racks cannot drive each other".into()),
        (Kind::Inner, Kind::Inner) => Err("two rings cannot drive each other".into()),
        (Kind::Rack, _) => {
            let m = mesh(b, a)?;
            let r = b.radius();
            // the gear is turned to the rack instead
            let slide = Mesh { ratio: 1.0 / m.ratio, ..m };
            Ok(Mesh { phase: -(m.phase * m.ratio.signum() / r).to_degrees(), ..slide })
        }
        (Kind::Inner, Kind::Rack) => Err("a rack does not run inside a ring".into()),
        (_, Kind::Rack) => {
            let up = b.up;
            let dist = -flat.dot(up);
            let r = a.radius();
            // the contact is straight below the gear: it moves with axis x (-up)
            let v = a.axis.cross(-up) * r;
            let along = v.dot(b.zero).signum() * r.to_radians();
            // where the tooth of a next to the contact is, and the gap of the rack next to it
            let off = angle(-up, a.zero, a.axis) / 360.0 * a.gear.teeth as f32;
            let tooth = (off - off.round()) * a.gear.pitch() * a.scale;
            let contact = (a.at - b.at).dot(b.zero) + tooth * v.dot(b.zero).signum();
            let pitch = b.gear.pitch() * b.scale;
            let first = if b.gear.teeth.is_multiple_of(2) { 0.0 } else { 0.5 };
            let k = contact / pitch - first;
            Ok(Mesh { ratio: along, phase: (k - k.round()) * pitch, gap: dist - r, want: r })
        }
        (ka, kb) => {
            let (za, zb) = (a.gear.teeth as f32, b.gear.teeth as f32);
            let ring = ka == Kind::Inner || kb == Kind::Inner;
            let want = if ring { (a.radius() - b.radius()).abs() } else { a.radius() + b.radius() };
            let dir = if flat.len() > 1e-9 { flat.norm() } else { a.zero };
            // from each centre to the contact
            let (to_a, to_b) = match (ka, kb) {
                (Kind::Inner, _) => (dir, dir),
                (_, Kind::Inner) => (-dir, -dir),
                _ => (dir, -dir),
            };
            let turn = if ring { 1.0 } else { -1.0 };
            // teeth away from the contact, counted around the axis of a
            let off = angle(to_a, a.zero, a.axis) / 360.0 * za;
            let have = angle(to_b, b.zero, a.axis) / 360.0 * zb;
            // an outer tooth stands in the gap; the outline of a ring already is the gap
            let need = turn * off + if ring { 0.0 } else { 0.5 };
            let step = need - have;
            let phase = (step - step.round()) * 360.0 / zb * same;
            let gap = if ring { want - flat.len() } else { flat.len() - want };
            Ok(Mesh { ratio: turn * za / zb * same, phase, gap, want })
        }
    }
}

/// Angle from `from` to `to` around `axis` in degrees.
fn angle(from: V3, to: V3, axis: V3) -> f32 {
    axis.dot(from.cross(to)).atan2(from.dot(to)).to_degrees()
}

/// Deepest cut of the teeth of one into the other, in metres, over the way of one tooth. `b` is
/// already in phase; `ratio` as in [`Mesh`].
pub fn depth(a: &Placed, b: &Placed, ratio: f32) -> f32 {
    let steps = 12;
    let (oa, ob) = (a.gear.outline(), b.gear.outline());
    // everything in the plane of a
    let (ex, ey) = (a.zero, a.axis.cross(a.zero));
    let flat = |p: V3| [(p - a.at).dot(ex), (p - a.at).dot(ey)];
    let put = |g: &Placed, o: &[[f32; 2]], way: f32| -> Vec<[f32; 2]> {
        let g = g.moved(way);
        o.iter().map(|p| flat(g.at + g.zero * (p[0] * g.scale) + g.up * (p[1] * g.scale))).collect()
    };
    let one = if a.gear.kind == Kind::Rack { a.gear.pitch() * a.scale } else { 360.0 / a.gear.teeth as f32 };
    let mut worst = 0.0f32;
    for i in 0..steps {
        let way = one * i as f32 / steps as f32;
        let (pa, pb) = (put(a, &oa, way), put(b, &ob, way * ratio));
        let inside =
            |g: &Placed, poly: &[[f32; 2]], p: [f32; 2]| point_in_poly(p, poly) != (g.gear.kind == Kind::Inner);
        for (g, poly, other) in [(a, &pa, &pb), (b, &pb, &pa)] {
            for p in near(g, poly, a.module() * 3.0, other) {
                if inside(g, poly, p) {
                    worst = worst.max(border(poly, p));
                }
            }
        }
    }
    worst
}

/// The points of `other` that can touch the teeth of `g`.
fn near(g: &Placed, poly: &[[f32; 2]], reach: f32, other: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if g.gear.kind == Kind::Rack {
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in poly {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k] - reach);
                hi[k] = hi[k].max(p[k] + reach);
            }
        }
        return other.iter().copied().filter(|p| (0..2).all(|k| p[k] >= lo[k] && p[k] <= hi[k])).collect();
    }
    let n = poly.len() as f32;
    let c = poly.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    let r = g.radius();
    other.iter().copied().filter(|p| ((p[0] - c[0]).hypot(p[1] - c[1]) - r).abs() < reach).collect()
}

/// Distance of a point to the outline.
fn border(poly: &[[f32; 2]], p: [f32; 2]) -> f32 {
    let mut best = f32::MAX;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0] * d[0] + d[1] * d[1];
        let k = if l > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min((a[0] + d[0] * k - p[0]).hypot(a[1] + d[1] * k - p[1]));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(kind: Kind, teeth: u32) -> Gear {
        Gear { kind, teeth, module: 0.002, width: 0.01, helix: 0.0 }
    }
    fn put(g: Gear, x: f32, y: f32, rot: f32) -> Placed {
        Placed::new(g, &Xf::translate(v3(x, y, 0.0)).then(&Xf::rot_z(rot)))
    }

    /// Turns b by the phase and measures how deep the pair cuts.
    fn run(a: Placed, b: Placed) -> (Mesh, f32) {
        let m = mesh(&a, &b).unwrap();
        (m, depth(&a, &b.moved(m.phase), m.ratio))
    }

    #[test]
    fn pairs_mesh_without_cutting() {
        for (za, zb) in [(20, 40), (17, 23), (8, 30), (12, 12), (6, 50), (31, 10)] {
            for (rot, dir) in [(0.0, 0.0f32), (3.7, 50.0), (-11.0, 200.0)] {
                let c = 0.001 * (za + zb) as f32;
                let (s, k) = dir.to_radians().sin_cos();
                let b = put(gear(Kind::Outer, zb), c * k, c * s, 5.0);
                let (m, d) = run(put(gear(Kind::Outer, za), 0.0, 0.0, rot), b);
                assert!((m.ratio + za as f32 / zb as f32).abs() < 1e-6);
                assert!(m.gap.abs() < 1e-6);
                assert!(d < 0.00002, "{za}/{zb} rot {rot} dir {dir}: {d}");
            }
        }
    }

    #[test]
    fn a_wrong_phase_or_distance_cuts() {
        let c = 0.06;
        let a = put(gear(Kind::Outer, 20), 0.0, 0.0, 0.0);
        let b = put(gear(Kind::Outer, 40), c, 0.0, 0.0);
        assert!(depth(&a, &b, -0.5) > 0.0002);
        let (_, d) = run(a, put(gear(Kind::Outer, 40), c * 0.95, 0.0, 0.0));
        assert!(d > 0.0002, "{d}");
        let (m, d) = run(a, put(gear(Kind::Outer, 40), c * 1.05, 0.0, 0.0));
        assert!(m.gap > 0.0029 && d == 0.0, "{} {d}", m.gap);
    }

    #[test]
    fn ring_and_rack() {
        let (m, d) = run(put(gear(Kind::Outer, 18), 0.0, 0.0, 2.0), put(gear(Kind::Inner, 60), -0.042, 0.0, 1.0));
        assert!((m.ratio - 0.3).abs() < 1e-6 && m.gap.abs() < 1e-6 && d < 0.00002, "{m:?} {d}");
        let (m, d) = run(put(gear(Kind::Inner, 60), 0.0, 0.0, 2.0), put(gear(Kind::Outer, 18), 0.0, 0.042, 1.0));
        assert!((m.ratio - 60.0 / 18.0).abs() < 1e-5 && d < 0.00002, "{m:?} {d}");
        for teeth in [11, 14] {
            let r = put(gear(Kind::Rack, teeth), 0.003, -0.02, 0.0);
            let g = put(gear(Kind::Outer, 20), 0.0, 0.0, 4.0);
            let (m, d) = run(g, r);
            assert!((m.ratio - 0.02f32.to_radians()).abs() < 1e-7 && d < 0.00002, "{m:?} {d}");
            let (m, d) = run(r, g);
            assert!((m.ratio - 1.0 / 0.02f32.to_radians()).abs() < 1e-2 && d < 0.00002, "{m:?} {d}");
        }
    }

    #[test]
    fn outline_has_the_right_size() {
        for z in [6, 9, 20, 80] {
            let g = gear(Kind::Outer, z);
            let r: Vec<f32> = g.outline().iter().map(|p| p[0].hypot(p[1])).collect();
            let (lo, hi) = r.iter().fold((f32::MAX, 0.0f32), |s, r| (s.0.min(*r), s.1.max(*r)));
            assert!((lo - (g.radius() - 0.0025)).abs() < 1e-6);
            assert!(hi <= g.radius() + 0.002 + 1e-6 && hi > g.radius() + 0.001);
            assert!(crate::scene::signed_area(&g.outline()) > 0.0);
        }
    }

    #[test]
    fn helical_gear_is_closed() {
        let g = Gear { helix: 20.0, ..gear(Kind::Outer, 24) };
        let hole = crate::scene::ngon(24, 0.004, 0.0).into_iter().rev().collect();
        let raw = twisted(&[g.outline(), hole], g.width, twist(&g));
        assert!(raw.is_closed() && raw.volume() > 0.0);
    }
}
