//! Exact (analytic) meshing of primitives: every body becomes its own closed shell.

use crate::math::{V3, v3};
use crate::mesh::{Raw, cube};
use crate::scene::{Body, Item2, Op, Prim, Shape2, signed_area};

/// sin/cos in degrees, exact at multiples of 90.
pub fn sincos_deg(a: f32) -> (f32, f32) {
    let r = a.rem_euclid(360.0);
    if r == 0.0 {
        return (0.0, 1.0);
    }
    if r == 90.0 {
        return (1.0, 0.0);
    }
    if r == 180.0 {
        return (0.0, -1.0);
    }
    if r == 270.0 {
        return (-1.0, 0.0);
    }
    a.to_radians().sin_cos()
}

/// Automatic segment count for a circle of radius r in a model whose longest side is `unit`.
/// Chord error relative to the model (like screen size): the flat between two segments may deviate
/// from the true circle by at most ~0.35 % of the model, so small knobs get few sides, big drums more.
pub fn auto_seg(r: f32, detail: f32, unit: f32) -> u32 {
    // seen from near, a corner shows long before it does on a whole model
    let near = if detail >= 2.0 {
        3.0
    } else if detail >= 0.9 {
        // a wheel, a ring or a mug shows its corners at the outline, a screw head does not
        let s = r / unit.max(1e-6);
        1.0 + ((s - 0.01) / 0.02).clamp(0.0, 1.0) + 0.9 * ((s - 0.07) / 0.15).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let e = CHORD * unit.max(1e-6) / (detail.max(0.1) * near);
    let x = (1.0 - e / r.max(1e-9)).clamp(-1.0, 1.0);
    let n = std::f32::consts::PI / x.acos().max(1e-3);
    // very coarse levels (`--lod` 2+, lowpoly) may go down to a hexagon
    if detail < 0.45 {
        return ((n / 2.0).round() as u32 * 2).clamp(6, 96);
    }
    let (low, top) = if detail >= 2.0 { (20, 160) } else { (8, 96) };
    ((n / 4.0).round() as u32 * 4).clamp(low, top)
}

/// Smooth a closed profile with Catmull-Rom spans (photo detail): spans between two corners that
/// turn less than 35° get up to `k` extra points (one per 1/48 of the profile height); sharp
/// corners and spans on the axis stay as they are.
pub fn smooth_profile(p: &[[f32; 2]], k: usize) -> Vec<[f32; 2]> {
    let n = p.len();
    if n < 4 {
        return p.to_vec();
    }
    let at = |i: isize| p[i.rem_euclid(n as isize) as usize];
    let smooth = |i: isize| {
        let (a, b, c) = (at(i - 1), at(i), at(i + 1));
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
        lu > 1e-9 && lv > 1e-9 && (u[0] * v[0] + u[1] * v[1]) / (lu * lv) > 35f32.to_radians().cos()
    };
    let (y0, y1) = p.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q[1]), b.max(q[1])));
    let (x1, _) = p.iter().fold((f32::MIN, 0.0), |(a, b), q| (a.max(q[0]), b));
    let target = ((y1 - y0).max(x1) / 48.0).max(1e-6);
    let mut out = Vec::with_capacity(n * (k + 1));
    for i in 0..n as isize {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        out.push(p1);
        let on_axis = p1[0].abs() < 1e-7 && p2[0].abs() < 1e-7;
        if on_axis || !(smooth(i) || smooth(i + 1)) {
            continue;
        }
        // a sharp end keeps its tangent along the span
        let q0 = if smooth(i) { p0 } else { [2.0 * p1[0] - p2[0], 2.0 * p1[1] - p2[1]] };
        let q3 = if smooth(i + 1) { p3 } else { [2.0 * p2[0] - p1[0], 2.0 * p2[1] - p1[1]] };
        let span = (p2[0] - p1[0]).hypot(p2[1] - p1[1]);
        let kk = ((span / target).ceil() as usize).saturating_sub(1).min(k);
        for s in 1..=kk {
            let t = s as f32 / (kk + 1) as f32;
            let (t2, t3) = (t * t, t * t * t);
            let c = |a: f32, b: f32, cc: f32, d: f32| {
                0.5 * (2.0 * b
                    + (-a + cc) * t
                    + (2.0 * a - 5.0 * b + 4.0 * cc - d) * t2
                    + (-a + 3.0 * b - 3.0 * cc + d) * t3)
            };
            let x = c(q0[0], p1[0], p2[0], q3[0]).max(0.0);
            out.push([x, c(q0[1], p1[1], p2[1], q3[1])]);
        }
    }
    out
}

/// Allowed chord error of circles as a share of the model size (see `auto_seg`).
pub const CHORD: f32 = 0.0035;

/// Arc steps per 90 degrees for a rounding radius, from the same chord error as `auto_seg`
/// (a bit tighter: edge highlights show facets earlier than silhouettes). 1 step = a chamfer,
/// which the weighted normals shade like a small round.
pub fn round_steps(r: f32, detail: f32, unit: f32) -> u32 {
    if r <= 0.0 {
        return 1;
    }
    let e = 0.6 * CHORD * unit.max(1e-6) / detail.max(0.1);
    let half = (1.0 - e / r).clamp(-1.0, 1.0).acos().max(1e-3);
    (std::f32::consts::FRAC_PI_2 / (2.0 * half)).ceil().clamp(1.0, 8.0) as u32
}

/// How far an outline or a path may move without anyone seeing it: a small part of the chord error of circles.
fn blur(detail: f32, unit: f32) -> f32 {
    0.12 * CHORD * unit.max(1e-6) / (detail.max(0.1) * if detail >= 2.0 { 3.0 } else { 1.0 })
}

/// The points of a line that it needs to stay within `e` of where it was (Douglas-Peucker). Corners stay.
fn thin_out(p: &[V3], closed: bool, e: f32) -> Vec<V3> {
    let n = p.len();
    if n < 3 {
        return p.to_vec();
    }
    let at = |i: usize| p[i % n];
    let mut keep = vec![false; n + 1];
    // a loop is split at the point that is farthest from its start
    let far = (0..n).max_by(|&a, &b| (p[a] - p[0]).len().total_cmp(&(p[b] - p[0]).len())).unwrap_or(0);
    let mut todo = if closed { vec![(0, far), (far, n)] } else { vec![(0, n - 1)] };
    for &(a, b) in &todo {
        (keep[a], keep[b]) = (true, true);
    }
    while let Some((a, b)) = todo.pop() {
        let (from, d) = (at(a), at(b) - at(a));
        let off = |i: usize| {
            let q = at(i) - from;
            (q - d * (q.dot(d) / d.dot(d).max(1e-18)).clamp(0.0, 1.0)).len()
        };
        let Some((i, o)) = (a + 1..b).map(|i| (i, off(i))).max_by(|x, y| x.1.total_cmp(&y.1)) else { continue };
        if o > e {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    (0..n).filter(|&i| keep[i]).map(at).collect()
}

/// A drawn curve (a gear, a bottle) without the points that nobody can see at this size.
fn thin_loop(p: Vec<[f32; 2]>, e: f32) -> Vec<[f32; 2]> {
    if p.len() <= 12 {
        return p;
    }
    let line: Vec<V3> = p.iter().map(|q| v3(q[0], q[1], 0.0)).collect();
    let got: Vec<[f32; 2]> = thin_out(&line, true, e).iter().map(|q| [q.x, q.y]).collect();
    // two sides that nearly touch may cross now: then every point stays
    if got.len() < 3 || crosses(&got) { p } else { got }
}

/// The shape with thinned drawn outlines; circles and other round forms get their points later.
fn thin_shape(shape: &Shape2, e: f32) -> Shape2 {
    let mut shape = shape.clone();
    for it in &mut shape.items {
        if let Item2::Poly(p) = &mut it.item {
            *p = thin_loop(std::mem::take(p), e);
        }
    }
    shape
}

/// Does a closed outline cut itself?
fn crosses(p: &[[f32; 2]]) -> bool {
    let n = p.len();
    let side = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    (0..n).any(|i| {
        let (a, b) = (p[i], p[(i + 1) % n]);
        (i + 2..n).filter(|j| (j + 1) % n != i).any(|j| {
            let (c, d) = (p[j], p[(j + 1) % n]);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        })
    })
}

/// Mesh a primitive in local space. `None` = needs the SDF mesher (e.g. rounded wedge).
/// `unit` is the model's longest side in this body's local units (sets the circle segments).
pub fn shell(prim: &Prim, round: f32, bevel: f32, seg: Option<u32>, detail: f32, unit: f32) -> Option<Raw> {
    let (mut rr, steps) = if bevel > 0.0 { (bevel, 1) } else { (round, round_steps(round, detail, unit)) };
    // a round below the chord tolerance is invisible; on wedges and extrusions it would cost the SDF path
    if matches!(prim, Prim::Wedge { .. } | Prim::Ext { .. }) && rr <= CHORD * unit / detail.max(0.1) {
        rr = 0.0;
    }
    let mut raw = match prim {
        Prim::Box { w, h, d } => rounded_box(v3(w / 2.0, h / 2.0, d / 2.0), rr, steps),
        Prim::Plane { w, d } => cube(v3(w / 2.0, 0.001, d / 2.0)),
        Prim::Sphere { r } => {
            let n = seg.unwrap_or_else(|| auto_seg(*r, detail, unit));
            let half = (n / 2).max(4);
            let mut prof = vec![[0.0, -r]];
            for i in 1..half {
                let (s, c) = sincos_deg(-90.0 + 180.0 * i as f32 / half as f32);
                prof.push([r * c, r * s]);
            }
            prof.push([0.0, *r]);
            lathe(&prof, n)
        }
        Prim::Cyl { r, h } => {
            let n = seg.unwrap_or_else(|| auto_seg(*r, detail, unit));
            let prof = vec![[0.0, -h / 2.0], [*r, -h / 2.0], [*r, h / 2.0], [0.0, h / 2.0]];
            lathe(&fillet(&prof, rr.min(*r * 0.999).min(h * 0.499), steps, |p| p[0] > 1e-7), n)
        }
        Prim::Cone { r1, r2, h } => {
            let n = seg.unwrap_or_else(|| auto_seg(r1.max(*r2), detail, unit));
            let mut prof = vec![[0.0, -h / 2.0]];
            if *r1 > 0.0 {
                prof.push([*r1, -h / 2.0]);
            }
            if *r2 > 0.0 {
                prof.push([*r2, h / 2.0]);
            }
            prof.push([0.0, h / 2.0]);
            let lim = r1.max(*r2).min(*h) * 0.45;
            lathe(&fillet(&prof, rr.min(lim), steps, |p| p[0] > 1e-7), n)
        }
        Prim::Capsule { r, h } => {
            let n = seg.unwrap_or_else(|| auto_seg(*r, detail, unit));
            let c = (h / 2.0 - r).max(0.0);
            let q = (n / 4).max(2);
            let mut prof = vec![[0.0, -c - r]];
            for i in 1..=q {
                let (s, co) = sincos_deg(-90.0 + 90.0 * i as f32 / q as f32);
                prof.push([r * co, -c + r * s]);
            }
            for i in 0..q {
                let (s, co) = sincos_deg(90.0 * i as f32 / q as f32);
                prof.push([r * co, c + r * s]);
            }
            prof.push([0.0, c + r]);
            lathe(&prof, n)
        }
        Prim::Torus { big, r } => {
            let n = seg.unwrap_or_else(|| auto_seg(*big + r, detail, unit));
            // a multiple of 4, so that the ring is as thick as written
            let m = (auto_seg(*r, detail, unit) * 3 / 4).max(8).next_multiple_of(4);
            let prof: Vec<[f32; 2]> = (0..m)
                .map(|i| {
                    let (s, c) = sincos_deg(360.0 * i as f32 / m as f32);
                    [big + r * c, r * s]
                })
                .collect();
            // a torus stands in the XY plane (axis Z), like a wheel or a mug handle
            let mut t = lathe(&prof, n);
            t.transform(&crate::math::Xf::rot_x(90.0));
            t
        }
        Prim::Tube { r, t, h } => {
            let n = seg.unwrap_or_else(|| auto_seg(*r, detail, unit));
            let ri = r - t;
            let prof = vec![[ri, -h / 2.0], [*r, -h / 2.0], [*r, h / 2.0], [ri, h / 2.0]];
            lathe(&fillet(&prof, rr.min(t * 0.499).min(h * 0.499), steps, |_| true), n)
        }
        Prim::Wedge { w, h, d } => {
            if rr > 0.0 {
                // the side view (z, y) as an outline, extruded along the width
                let (y, z) = (h / 2.0, d / 2.0);
                let side = [vec![[-z, -y], [z, -y], [-z, y]]];
                let mut out = rounded_ext(&side, *w, rr, steps, 0.75)?;
                for p in out.pos.iter_mut() {
                    *p = v3(p.z, p.y, p.x);
                }
                out
            } else {
                wedge(*w, *h, *d)
            }
        }
        Prim::Ext { shape, h } => {
            let shape = &thin_shape(shape, blur(detail, unit));
            let (mn, mx) = shape.bounds();
            let big = (mx[0] - mn[0]).max(mx[1] - mn[1]);
            let cs = seg.unwrap_or_else(|| auto_seg(big * 0.25, detail, unit).max(16));
            // rounded edges are built exactly where the outline has room for them. Otherwise the shape goes
            // the SDF way, except a curved plate thinner than a few grid cells: it would tear there
            let chunky = rr > 0.0 && wall(shape) >= big.max(*h) / 40.0;
            let simple = crate::region::simple(shape, cs as usize, false);
            if !simple || rr > 0.0 {
                let loops = if simple {
                    let turned = |i: &crate::scene::Shape2Item| {
                        let mut l = i.polygon(cs as usize);
                        if (signed_area(&l) > 0.0) != (i.op == Op::Add) {
                            l.reverse();
                        }
                        l
                    };
                    shape.items.iter().map(turned).collect()
                } else {
                    crate::region::loops(shape, cs as usize, grid2(detail), false)
                };
                let mut out = Raw::default();
                for o in loops.iter().filter(|l| signed_area(l) > 0.0) {
                    let mut own = vec![o.clone()];
                    own.extend(loops.iter().filter(|l| signed_area(l) < 0.0 && point_in_poly(l[0], o)).cloned());
                    let round =
                        if rr > 0.0 { rounded_ext(&own, *h, rr, steps, if chunky { 0.75 } else { 0.2 }) } else { None };
                    match round {
                        Some(r) => out.append(&r),
                        None if chunky => return None,
                        None => out.append(&extrude_poly(o, &own[1..], *h)),
                    }
                }
                out
            } else {
                extrude(shape, *h, cs)
            }
        }
        Prim::Sweep { shape, path, closed } => {
            let (mn, mx) = shape.bounds();
            let cs = seg.unwrap_or_else(|| auto_seg((mx[0] - mn[0]).max(mx[1] - mn[1]) * 0.5, detail, unit).max(8));
            let e = blur(detail, unit).min(0.02 * (mx[0] - mn[0]).min(mx[1] - mn[1]));
            return Some(crate::sweep::sweep(shape, &thin_out(path, *closed, e), *closed, cs as usize));
        }
        Prim::Mesh(m) => return Some((*m.0).clone()),
        Prim::Lathe { shape } => {
            let n = seg.unwrap_or_else(|| {
                let (_, mx) = shape.bounds();
                auto_seg(mx[0].abs(), detail, unit)
            });
            let loops: Vec<Vec<[f32; 2]>> = if crate::region::simple(shape, 24, true) {
                shape.items.iter().map(|it| it.polygon(24)).collect()
            } else {
                crate::region::loops(shape, 24, grid2(detail), true)
            };
            let mut out = Raw::default();
            for p in &loops {
                let p = if rr > 0.0 { fillet(p, rr, steps, |q| q[0] > 1e-7) } else { p.clone() };
                let p = if detail >= 2.0 { smooth_profile(&p, 3) } else { p };
                out.append(&lathe_open(&thin_loop(p, blur(detail, unit)), n));
            }
            if out.volume() < 0.0 {
                for t in out.tri.iter_mut() {
                    t.swap(1, 2);
                }
            }
            out.weld();
            return Some(out);
        }
    };
    raw.weld();
    raw.orient_outward();
    Some(raw)
}

/// Radius that sets the circle segments of a body turned around its local Y.
pub fn round_radius(prim: &Prim) -> Option<f32> {
    match prim {
        Prim::Sphere { r } | Prim::Cyl { r, .. } | Prim::Capsule { r, .. } | Prim::Tube { r, .. } => Some(*r),
        Prim::Cone { r1, r2, .. } => Some(r1.max(*r2)),
        Prim::Lathe { shape } => Some(shape.bounds().1[0].abs()),
        _ => None,
    }
}

/// Mesh of a body in its own space: shell, taper and subdivision. `unit` is the longest side of
/// the whole model; a bevel wins over a round.
pub fn body(b: &Body, round: f32, bevel: f32, seg: Option<u32>, detail: f32, unit: f32) -> Option<Raw> {
    let unit = unit / b.scale_max();
    let round = if bevel > 0.0 { 0.0 } else { round };
    let mut got = if b.subd > 0 { None } else { shell(&b.prim, round, bevel, seg, detail, unit) };
    if got.is_none() && (b.taper != 1.0 || b.subd > 0) {
        // a taper needs the exact mesh: it wins over the round; subdivision starts from the
        // sharp cage (it rounds every edge by itself)
        got = shell(&b.prim, 0.0, 0.0, seg, detail, unit);
    }
    let mut s = got?;
    if b.taper != 1.0 {
        taper(&mut s, &b.prim, b.taper);
    }
    Some(if b.subd > 0 { crate::subd::catmull_clark(&s, b.subd) } else { s })
}

/// Rounded (or bevelled with steps=1) box: a sphere split into octants, pushed out to the core box.
pub fn rounded_box(h: V3, r: f32, steps: u32) -> Raw {
    let r = r.min(h.x).min(h.y).min(h.z);
    if r <= 1e-6 {
        return cube(h);
    }
    let c = v3(h.x - r, h.y - r, h.z - r);
    let k = steps.max(1);
    let cols = 4 * (k + 1);
    let rows = 2 * (k + 1);
    let mut pos = Vec::with_capacity((cols * rows) as usize);
    for j in 0..rows {
        let (hemi, s) = (j / (k + 1), j % (k + 1));
        let sy = if hemi == 0 { -1.0 } else { 1.0 };
        let th = if hemi == 0 { -90.0 + 90.0 * s as f32 / k as f32 } else { 90.0 * s as f32 / k as f32 };
        let (st, ct) = sincos_deg(th);
        for i in 0..cols {
            let (q, s2) = (i / (k + 1), i % (k + 1));
            let ph = q as f32 * 90.0 + 90.0 * s2 as f32 / k as f32;
            let (sp, cp) = sincos_deg(ph);
            let (sx, sz) = match q {
                0 => (1.0, 1.0),
                1 => (-1.0, 1.0),
                2 => (-1.0, -1.0),
                _ => (1.0, -1.0),
            };
            pos.push(v3(sx * c.x + r * ct * cp, sy * c.y + r * st, sz * c.z + r * ct * sp));
        }
    }
    let id = |j: u32, i: u32| j * cols + (i % cols);
    let mut tri = Vec::new();
    for j in 0..rows - 1 {
        for i in 0..cols {
            let (a, b, cc, d) = (id(j, i), id(j, i + 1), id(j + 1, i + 1), id(j + 1, i));
            tri.push([a, b, cc]);
            tri.push([a, cc, d]);
        }
    }
    for i in 1..cols - 1 {
        tri.push([id(0, 0), id(0, i + 1), id(0, i)]);
        tri.push([id(rows - 1, 0), id(rows - 1, i), id(rows - 1, i + 1)]);
    }
    let mut raw = Raw { pos, tri };
    raw.weld();
    raw.orient_outward();
    raw
}

/// Revolve a closed 2D loop (x = radius, y = height) around Y.
/// 2D-boolean grid resolution (cells on the longer side) for a detail level.
fn grid2(detail: f32) -> usize {
    (128.0 * detail.clamp(0.5, 2.5)) as usize
}

pub fn lathe(prof: &[[f32; 2]], seg: u32) -> Raw {
    let mut raw = lathe_open(prof, seg);
    raw.orient_outward();
    raw
}

/// Revolve a closed profile around Y; winding follows the profile orientation.
pub fn lathe_open(prof: &[[f32; 2]], seg: u32) -> Raw {
    let n = seg.max(3);
    let m = prof.len() as u32;
    let mut pos = Vec::with_capacity((m * n) as usize);
    for p in prof {
        let r = if p[0].abs() < 1e-7 { 0.0 } else { p[0] };
        for j in 0..n {
            let (s, c) = sincos_deg(360.0 * j as f32 / n as f32);
            pos.push(v3(r * c, p[1], -r * s));
        }
    }
    let mut tri = Vec::with_capacity((2 * m * n) as usize);
    for i in 0..m {
        let i2 = (i + 1) % m;
        for j in 0..n {
            let j2 = (j + 1) % n;
            let (a, b, c, d) = (i * n + j, i * n + j2, i2 * n + j2, i2 * n + j);
            tri.push([a, b, c]);
            tri.push([a, c, d]);
        }
    }
    let mut raw = Raw { pos, tri };
    raw.weld();
    raw
}

/// Round the corners of a closed polyline (only where `ok(corner)`).
/// Narrow a body along its local Y: at the top it is `k` times as wide as at the bottom. An `ext`
/// keeps its profile and only its extrusion depth (Z) narrows; other shapes narrow in X and Z.
pub fn taper(raw: &mut Raw, prim: &Prim, k: f32) {
    let (y0, y1) = raw.pos.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    if y1 - y0 < 1e-9 {
        return;
    }
    let ext = matches!(prim, Prim::Ext { .. });
    for p in raw.pos.iter_mut() {
        let s = 1.0 + (k - 1.0) * (p.y - y0) / (y1 - y0);
        p.z *= s;
        if !ext {
            p.x *= s;
        }
    }
}

/// Typical wall thickness of a 2D shape: 2 * area / perimeter of its thinnest added item
/// (exact for a long strip, half the side for a square).
pub fn wall(shape: &Shape2) -> f32 {
    shape
        .items
        .iter()
        .filter(|it| it.op == crate::scene::Op::Add)
        .map(|it| {
            let p = it.polygon(24);
            let per: f32 = (0..p.len())
                .map(|i| {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    (b[0] - a[0]).hypot(b[1] - a[1])
                })
                .sum();
            2.0 * crate::scene::signed_area(&p).abs() / per.max(1e-9)
        })
        .fold(f32::MAX, f32::min)
}

pub fn fillet(p: &[[f32; 2]], r: f32, steps: u32, ok: impl Fn(&[f32; 2]) -> bool) -> Vec<[f32; 2]> {
    if r <= 1e-6 || p.len() < 3 {
        return p.to_vec();
    }
    let n = p.len();
    let mut out = Vec::new();
    for i in 0..n {
        let pc = p[i];
        let pp = p[(i + n - 1) % n];
        let pn = p[(i + 1) % n];
        if !ok(&pc) {
            out.push(pc);
            continue;
        }
        let sub = |a: [f32; 2], b: [f32; 2]| [a[0] - b[0], a[1] - b[1]];
        let len = |a: [f32; 2]| (a[0] * a[0] + a[1] * a[1]).sqrt();
        let (e1, e2) = (sub(pp, pc), sub(pn, pc));
        let (l1, l2) = (len(e1), len(e2));
        if l1 < 1e-7 || l2 < 1e-7 {
            out.push(pc);
            continue;
        }
        let u = [e1[0] / l1, e1[1] / l1];
        let w = [e2[0] / l2, e2[1] / l2];
        let cosa = (u[0] * w[0] + u[1] * w[1]).clamp(-1.0, 1.0);
        let alpha = cosa.acos();
        // nearly straight (turn < 20°): a round adds nothing but tiny steps
        if alpha > 2.8 || alpha < 0.05 {
            out.push(pc);
            continue;
        }
        let half = alpha / 2.0;
        let mut t = r / half.tan();
        let tmax = 0.49 * l1.min(l2);
        if t > tmax {
            t = tmax;
        }
        let rad = t * half.tan();
        let bis = [u[0] + w[0], u[1] + w[1]];
        let bl = len(bis);
        let cdist = rad / half.sin();
        let c = [pc[0] + bis[0] / bl * cdist, pc[1] + bis[1] / bl * cdist];
        let t1 = [pc[0] + u[0] * t, pc[1] + u[1] * t];
        let t2 = [pc[0] + w[0] * t, pc[1] + w[1] * t];
        let a1 = (t1[1] - c[1]).atan2(t1[0] - c[0]);
        let a2 = (t2[1] - c[1]).atan2(t2[0] - c[0]);
        let mut da = a2 - a1;
        while da > std::f32::consts::PI {
            da -= std::f32::consts::TAU;
        }
        while da < -std::f32::consts::PI {
            da += std::f32::consts::TAU;
        }
        let k = steps.max(1) as f32 * (da.abs() / std::f32::consts::FRAC_PI_2).max(0.5);
        // one flat face over a sharp tip would cut the tip off
        let least = if da.abs() > 1.75 { 2.0 } else { 1.0 };
        let k = k.round().max(least) as u32;
        for s in 0..=k {
            let a = a1 + da * s as f32 / k as f32;
            out.push([c[0] + rad * a.cos(), c[1] + rad * a.sin()]);
        }
    }
    out
}

fn wedge(w: f32, h: f32, d: f32) -> Raw {
    // cross-section in YZ: full height at the back (-z), sloping to the front (+z)
    let (x, y, z) = (w / 2.0, h / 2.0, d / 2.0);
    let pos = vec![v3(-x, -y, -z), v3(-x, -y, z), v3(-x, y, -z), v3(x, -y, -z), v3(x, -y, z), v3(x, y, -z)];
    let tri = vec![[0, 2, 1], [3, 4, 5], [0, 1, 4], [0, 4, 3], [0, 3, 5], [0, 5, 2], [1, 2, 5], [1, 5, 4]];
    let mut r = Raw { pos, tri };
    r.orient_outward();
    r
}

/// Extrude a 2D shape (XY) along Z, centred. Each `+` item is its own shell; `-` items are holes.
pub fn extrude(shape: &Shape2, h: f32, circle_seg: u32) -> Raw {
    let mut out = Raw::default();
    let holes: Vec<Vec<[f32; 2]>> =
        shape.items.iter().filter(|i| i.op == Op::Sub).map(|i| i.polygon(circle_seg as usize)).collect();
    for it in shape.items.iter().filter(|i| i.op == Op::Add) {
        let seg = circle_seg as usize;
        let outer = it.polygon(seg);
        let mine: Vec<Vec<[f32; 2]>> = holes.iter().filter(|hl| point_in_poly(hl[0], &outer)).cloned().collect();
        out.append(&extrude_poly(&outer, &mine, h));
    }
    out
}

pub fn point_in_poly(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Outline points above which an exact rounding is not tried (its checks look at every pair of edges).
const ROUND_MAX: usize = 1200;

/// Extrude loops (outer counter-clockwise first, holes clockwise) with rounded edges: the outward
/// corners of the outline become arcs, the rims at both ends quarter circles. Where the radius does
/// not fit it shrinks, down to `least` of the wish; `None` = not even that fits.
fn rounded_ext(loops: &[Vec<[f32; 2]>], h: f32, r: f32, steps: u32, least: f32) -> Option<Raw> {
    if loops.iter().map(Vec::len).sum::<usize>() > ROUND_MAX {
        return None;
    }
    let fits = r.min(h * 0.499);
    let tries = [1.0, 0.75, 0.5, 0.35, 0.2].iter().filter(|k| fits * **k >= r * least * 0.999);
    tries.map(|k| fits * k).find_map(|r| {
        // corner arcs a little wider than the rim, so that the rim does not end in a point
        let rim: Vec<Vec<[f32; 2]>> = loops.iter().map(|l| round_corners(l, r * 1.15, steps)).collect();
        let top: Vec<Vec<[f32; 2]>> = rim.iter().map(|l| inset(l, r)).collect::<Option<_>>()?;
        for (i, a) in top.iter().enumerate() {
            if loop_crosses(a, a) || top[..i].iter().any(|b| loop_crosses(a, b)) {
                return None;
            }
        }
        Some(rims(&rim, &top, h, r, steps))
    })
}

/// Round the outward corners of a loop that has the material on its left.
fn round_corners(l: &[[f32; 2]], r: f32, steps: u32) -> Vec<[f32; 2]> {
    let n = l.len();
    let turn = |i: usize| {
        let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
        let (u, w) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
        (u[0] * w[1] - u[1] * w[0]).atan2(u[0] * w[0] + u[1] * w[1])
    };
    // less than 30 degrees is a step of a curve, not a corner
    let key = |p: &[f32; 2]| (p[0].to_bits(), p[1].to_bits());
    let sharp: std::collections::HashSet<(u32, u32)> = (0..n).filter(|i| turn(*i) > 0.52).map(|i| key(&l[i])).collect();
    fillet(l, r, steps, |p| sharp.contains(&key(p)))
}

/// The loop moved into the material by `d`, point by point. `None` when an edge would turn round.
fn inset(l: &[[f32; 2]], d: f32) -> Option<Vec<[f32; 2]>> {
    let n = l.len();
    let dir = |i: usize| {
        let (a, b) = (l[i % n], l[(i + 1) % n]);
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let s = x.hypot(y);
        (s > 1e-7).then_some([x / s, y / s])
    };
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (dir(i + n - 1)?, dir(i)?);
        let m = [-(a[1] + b[1]), a[0] + b[0]];
        let k = m[0] * -b[1] + m[1] * b[0]; // 1 + cos of the turn
        if k < 0.15 {
            return None;
        }
        out.push([l[i][0] + m[0] / k * d, l[i][1] + m[1] / k * d]);
    }
    let kept = |i: usize| {
        let (a, b, e) = (out[i], out[(i + 1) % n], dir(i).unwrap_or_default());
        (b[0] - a[0]) * e[0] + (b[1] - a[1]) * e[1] > 0.0
    };
    (0..n).all(kept).then_some(out)
}

/// Do two loops cross? A loop against itself leaves out neighbouring edges.
fn loop_crosses(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    let (n, m, own) = (a.len(), b.len(), std::ptr::eq(a, b));
    (0..n).any(|i| {
        let (p, q) = (a[i], a[(i + 1) % n]);
        let (lo, hi) = ([p[0].min(q[0]), p[1].min(q[1])], [p[0].max(q[0]), p[1].max(q[1])]);
        (if own { i + 2 } else { 0 }..m).any(|j| {
            let (s, t) = (b[j], b[(j + 1) % m]);
            if own && (j + 1) % m == i {
                return false;
            }
            let far = (0..2).any(|k| s[k].max(t[k]) < lo[k] || s[k].min(t[k]) > hi[k]);
            !far && seg_cross(p, q, s, t)
        })
    })
}

/// Walls, quarter round rims and caps between the outline `rim` and its inset `top`.
fn rims(rim: &[Vec<[f32; 2]>], top: &[Vec<[f32; 2]>], h: f32, r: f32, steps: u32) -> Raw {
    let (a, b): (Vec<_>, Vec<_>) = (rim.concat(), top.concat());
    let np = a.len() as u32;
    // rings from the lower cap to the upper one: how far in (0 to 1) and how high
    let quarter = (0..=steps).map(|k| sincos_deg(90.0 * k as f32 / steps as f32));
    let up: Vec<(f32, f32)> = quarter.map(|(s, c)| (1.0 - c, h / 2.0 - r + r * s)).collect();
    let rings: Vec<(f32, f32)> = up.iter().rev().map(|(k, z)| (*k, -z)).chain(up.iter().copied()).collect();
    let mut out = Raw::default();
    for (k, z) in &rings {
        out.pos.extend(a.iter().zip(&b).map(|(p, q)| v3(p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k, *z)));
    }
    let last = (rings.len() as u32 - 1) * np;
    for t in triangulate(top) {
        out.tri.push([t[0], t[2], t[1]]);
        out.tri.push([t[0] + last, t[1] + last, t[2] + last]);
    }
    for ring in 0..rings.len() as u32 - 1 {
        let mut base = ring * np;
        for l in rim {
            let n = l.len() as u32;
            for i in 0..n {
                let (p, q) = (base + i, base + (i + 1) % n);
                out.tri.push([p, q, q + np]);
                out.tri.push([p, q + np, p + np]);
            }
            base += n;
        }
    }
    out
}

fn extrude_poly(outer: &[[f32; 2]], holes: &[Vec<[f32; 2]>], h: f32) -> Raw {
    let mut outer = outer.to_vec();
    if signed_area(&outer) < 0.0 {
        outer.reverse();
    }
    let mut loops = vec![outer];
    for hl in holes {
        let mut hl = hl.clone();
        if signed_area(&hl) > 0.0 {
            hl.reverse();
        }
        loops.push(hl);
    }
    let pts: Vec<[f32; 2]> = loops.iter().flatten().copied().collect();
    let np = pts.len() as u32;
    let mut pos = Vec::with_capacity(pts.len() * 2);
    for p in &pts {
        pos.push(v3(p[0], p[1], -h / 2.0));
    }
    for p in &pts {
        pos.push(v3(p[0], p[1], h / 2.0));
    }
    let mut tri = Vec::new();
    let caps = triangulate(&loops);
    for t in &caps {
        tri.push([t[0] + np, t[1] + np, t[2] + np]);
        tri.push([t[0], t[2], t[1]]);
    }
    let mut base = 0u32;
    for l in &loops {
        let n = l.len() as u32;
        for i in 0..n {
            let a = base + i;
            let b = base + (i + 1) % n;
            tri.push([a, b, b + np]);
            tri.push([a, b + np, a + np]);
        }
        base += n;
    }
    let mut r = Raw { pos, tri };
    r.weld();
    r.orient_outward();
    r
}

/// Ear-clipping triangulation of an outer loop (CCW) with holes (CW). Indices refer to the
/// concatenated loop points.
pub fn triangulate(loops: &[Vec<[f32; 2]>]) -> Vec<[u32; 3]> {
    let mut pts: Vec<[f32; 2]> = Vec::new();
    let mut starts = Vec::new();
    for l in loops {
        starts.push(pts.len());
        pts.extend_from_slice(l);
    }
    // merged index ring
    let mut ring: Vec<usize> = (0..loops[0].len()).collect();
    let mut hole_ids: Vec<usize> = (1..loops.len()).collect();
    // bridge holes, rightmost first
    hole_ids.sort_by(|a, b| {
        let ma = loops[*a].iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let mb = loops[*b].iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        mb.partial_cmp(&ma).unwrap_or(std::cmp::Ordering::Equal)
    });
    for hid in hole_ids {
        let hl = &loops[hid];
        let st = starts[hid];
        let (hi, _) =
            hl.iter().enumerate().fold((0, f32::MIN), |acc, (i, p)| if p[0] > acc.1 { (i, p[0]) } else { acc });
        let hp = hl[hi];
        // nearest ring vertex whose bridge crosses no edge
        let mut best: Option<(f32, usize)> = None;
        for (ri, &v) in ring.iter().enumerate() {
            let q = pts[v];
            let d = (q[0] - hp[0]).powi(2) + (q[1] - hp[1]).powi(2);
            if best.is_some_and(|(bd, _)| d >= bd) {
                continue;
            }
            let mut clear = true;
            for k in 0..ring.len() {
                let (a, b) = (pts[ring[k]], pts[ring[(k + 1) % ring.len()]]);
                if ring[k] == v || ring[(k + 1) % ring.len()] == v {
                    continue;
                }
                if seg_cross(hp, q, a, b) {
                    clear = false;
                    break;
                }
            }
            if clear {
                for k in 0..hl.len() {
                    let (a, b) = (hl[k], hl[(k + 1) % hl.len()]);
                    if k == hi || (k + 1) % hl.len() == hi {
                        continue;
                    }
                    if seg_cross(hp, q, a, b) {
                        clear = false;
                        break;
                    }
                }
            }
            if clear {
                best = Some((d, ri));
            }
        }
        let ri = best.map(|b| b.1).unwrap_or(0);
        let mut ins = Vec::with_capacity(hl.len() + 2);
        for k in 0..=hl.len() {
            ins.push(st + (hi + k) % hl.len());
        }
        ins.push(ring[ri]);
        ring.splice(ri + 1..ri + 1, ins);
    }
    // ear clipping
    let mut out = Vec::new();
    let mut guard = 0;
    while ring.len() > 3 && guard < 100_000 {
        guard += 1;
        let n = ring.len();
        let mut clipped = false;
        for i in 0..n {
            let (ia, ib, ic) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let cr = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if cr <= 1e-12 {
                continue;
            }
            let mut inside = false;
            for &v in &ring {
                if v == ia || v == ib || v == ic {
                    continue;
                }
                let p = pts[v];
                if (p == a) || (p == b) || (p == c) {
                    continue;
                }
                if in_tri(p, a, b, c) {
                    inside = true;
                    break;
                }
            }
            if !inside {
                out.push([ia as u32, ib as u32, ic as u32]);
                ring.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // degenerate: clip the flattest corner anyway
            let (ia, ib, ic) = (ring[n - 1], ring[0], ring[1]);
            out.push([ia as u32, ib as u32, ic as u32]);
            ring.remove(0);
        }
    }
    if ring.len() == 3 {
        out.push([ring[0] as u32, ring[1] as u32, ring[2] as u32]);
    }
    out
}

fn in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let s = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    s(a, b, p) >= 0.0 && s(b, c, p) >= 0.0 && s(c, a, p) >= 0.0
}

pub(crate) fn seg_cross(p1: [f32; 2], p2: [f32; 2], q1: [f32; 2], q2: [f32; 2]) -> bool {
    let s = |p: [f32; 2], q: [f32; 2], r: [f32; 2]| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let d1 = s(q1, q2, p1);
    let d2 = s(q1, q2, p2);
    let d3 = s(p1, p2, q1);
    let d4 = s(p1, p2, q2);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Shape2Item;

    fn check(p: Prim, round: f32) -> Raw {
        let r = shell(&p, round, 0.0, None, 1.0, 1.0).expect("exact");
        assert!(r.is_closed(), "{p:?} not closed");
        assert!(r.volume() > 0.0, "{p:?}");
        r
    }

    #[test]
    fn points_nobody_sees_are_left_out() {
        let round =
            |r| Shape2 { items: vec![Shape2Item { op: Op::Add, item: Item2::Circle { r }, at: [0.0; 2], rot: 0.0 }] };
        let tris = |p: Prim, detail| {
            let r = shell(&p, 0.0, 0.0, None, detail, 1.0).expect("exact");
            assert!(r.is_closed() && r.volume() > 0.0);
            r.tri_count()
        };
        // a guitar string is one straight piece, a hanging cable still hangs
        let (a, b) = (v3(0.0, 0.0, 0.0), v3(0.0, 0.8, 0.1));
        let cable =
            |sag| Prim::Sweep { shape: round(0.0006), path: crate::sweep::cable_path(a, b, sag, 64), closed: false };
        assert_eq!(tris(cable(0.0), 1.0), 28);
        let hangs = thin_out(&crate::sweep::cable_path(a, b, 0.2, 64), false, blur(1.0, 1.0));
        assert!((8..40).contains(&hangs.len()), "{}", hangs.len());
        // corners of a frame stay where they are, in a loop too
        let mut frame = Vec::new();
        for (p, q) in
            [([0.0, 0.0], [1.0, 0.0]), ([1.0, 0.0], [1.0, 0.5]), ([1.0, 0.5], [0.0, 0.5]), ([0.0, 0.5], [0.0, 0.0])]
        {
            frame.extend(
                (0..8).map(|i| i as f32 / 8.0).map(|t| v3(p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, 0.0)),
            );
        }
        assert_eq!(thin_out(&frame, true, 1e-5).len(), 4);
        // small teeth on a big machine are simple, a gear on its own keeps its flanks
        let gear = |m: f32| crate::gear::Gear {
            kind: crate::gear::Kind::Outer,
            teeth: 46,
            module: m,
            width: 0.01,
            helix: 0.0,
        };
        let ext = |m: f32| Prim::Ext {
            shape: Shape2 {
                items: vec![Shape2Item { op: Op::Add, item: Item2::Poly(gear(m).outline()), at: [0.0; 2], rot: 0.0 }],
            },
            h: 0.01,
        };
        let (small, big, near) = (tris(ext(0.0026), 1.0), tris(ext(0.02), 1.0), tris(ext(0.0026), 2.0));
        assert!(small < 1400 && small * 2 < big && small < near, "{small} {big} {near}");
    }

    #[test]
    fn all_closed() {
        assert_eq!(check(Prim::Box { w: 1.0, h: 1.0, d: 1.0 }, 0.0).tri_count(), 12);
        let rb = check(Prim::Box { w: 1.0, h: 0.5, d: 0.3 }, 0.05);
        let v = rb.volume();
        assert!(v < 0.15 && v > 0.14, "{v}");
        let bev = shell(&Prim::Box { w: 1.0, h: 1.0, d: 1.0 }, 0.0, 0.1, None, 1.0, 1.0).expect("b");
        assert!(bev.is_closed());
        assert_eq!(bev.tri_count(), 44, "bevelled box tris");
        let s = check(Prim::Sphere { r: 1.0 }, 0.0);
        assert!((s.volume() - 4.18879).abs() < 0.2);
        check(Prim::Cyl { r: 0.2, h: 1.0 }, 0.0);
        check(Prim::Cyl { r: 0.2, h: 1.0 }, 0.03);
        check(Prim::Cone { r1: 0.3, r2: 0.0, h: 0.5 }, 0.0);
        check(Prim::Cone { r1: 0.3, r2: 0.1, h: 0.5 }, 0.02);
        check(Prim::Capsule { r: 0.1, h: 0.5 }, 0.0);
        check(Prim::Torus { big: 0.3, r: 0.05 }, 0.0);
        check(Prim::Tube { r: 0.3, t: 0.02, h: 0.4 }, 0.005);
        check(Prim::Wedge { w: 1.0, h: 0.5, d: 0.4 }, 0.0);
        check(Prim::Plane { w: 2.0, d: 2.0 }, 0.0);
        let sh = Shape2 {
            items: vec![
                Shape2Item { op: Op::Add, item: Item2::Rect { w: 1.0, h: 1.0 }, at: [0.0, 0.0], rot: 0.0 },
                Shape2Item { op: Op::Sub, item: Item2::Circle { r: 0.2 }, at: [0.1, 0.0], rot: 0.0 },
            ],
        };
        let e = check(Prim::Ext { shape: sh.clone(), h: 0.1 }, 0.0);
        let hole = std::f32::consts::PI * 0.04 * 0.1;
        assert!((e.volume() - (0.1 - hole)).abs() < 0.003, "{}", e.volume());
        let l = check(Prim::Lathe { shape: sh }, 0.0);
        assert!(l.volume() > 0.0, "lathe with a hole is traced in 2D");
        let ring = Shape2 {
            items: vec![Shape2Item { op: Op::Add, item: Item2::Rect { w: 0.2, h: 0.5 }, at: [0.4, 0.0], rot: 0.0 }],
        };
        check(Prim::Lathe { shape: ring }, 0.02);
    }

    #[test]
    fn rounded_extrusions_are_exact() {
        let poly = |p: Vec<[f32; 2]>| Shape2 {
            items: vec![Shape2Item { op: Op::Add, item: Item2::Poly(p), at: [0.0, 0.0], rot: 0.0 }],
        };
        // a bent leg with a notch below: small rounds on a concave outline
        let leg = poly(vec![
            [0.0, 0.105],
            [0.0, 0.062],
            [0.03, 0.062],
            [0.1375, 0.045],
            [0.25, 0.018],
            [0.262, 0.026],
            [0.25, 0.034],
            [0.1375, 0.072],
            [0.03, 0.105],
        ]);
        let plain = check(Prim::Ext { shape: leg.clone(), h: 0.026 }, 0.0);
        let r = check(Prim::Ext { shape: leg, h: 0.026 }, 0.004);
        let (a, b) = (plain.bounds(), r.bounds());
        // the tip has 67 degrees: an arc of radius r ends r * (1 / sin(33.7) - 1) before it, 3.7 mm here
        assert!((a.size() - b.size()).len() < 4e-3, "same size {:?} {:?}", a.size(), b.size());
        assert!(r.volume() < plain.volume() && r.volume() > plain.volume() * 0.9);
        assert!(r.tri_count() < 400, "{}", r.tri_count());
        // the known volume: a square plate, all edges rounded, against the rounded box
        let sq = poly(vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]);
        let e = shell(&Prim::Ext { shape: sq, h: 0.4 }, 0.05, 0.0, None, 4.0, 1.0).expect("exact");
        let c = shell(&Prim::Box { w: 1.0, h: 1.0, d: 0.4 }, 0.05, 0.0, None, 4.0, 1.0).expect("exact");
        assert!((e.volume() - c.volume()).abs() < 0.001, "{} {}", e.volume(), c.volume());
        // a hole gets its own rim and stays a hole; a rounded wedge is exact too
        let mut holed = poly(vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]);
        holed.items.push(Shape2Item { op: Op::Sub, item: Item2::Circle { r: 0.2 }, at: [0.1, 0.0], rot: 0.0 });
        let v = check(Prim::Ext { shape: holed, h: 0.1 }, 0.02).volume();
        assert!(v < 0.0875 && v > 0.083, "{v}");
        let w = check(Prim::Wedge { w: 1.0, h: 0.5, d: 0.4 }, 0.03);
        assert!(w.volume() < 0.1 && w.volume() > 0.09 && (w.bounds().size() - v3(1.0, 0.5, 0.4)).len() < 0.1);
        // no room for the round in a star with sharp thin points: not exact, never broken
        let star = |i: usize| {
            let (s, c) = sincos_deg(i as f32 * 18.0);
            let r = if i.is_multiple_of(2) { 0.5 } else { 0.1 };
            [r * c, r * s]
        };
        let star = poly((0..20).map(star).collect());
        if let Some(r) = shell(&Prim::Ext { shape: star, h: 0.4 }, 0.08, 0.0, None, 1.0, 1.0) {
            assert!(r.is_closed());
        }
    }

    #[test]
    fn rounded_thin_plate_stays_whole() {
        // a 1.4 cm curved strip, 0.6 m long, rounded: must stay one exact closed shell
        let mut up = Vec::new();
        let mut dn = Vec::new();
        for i in 0..=20 {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 20.0);
            let (s, c) = a.sin_cos();
            up.push([0.307 * c, 0.3 + 0.307 * s]);
            dn.push([0.293 * c, 0.3 + 0.293 * s]);
        }
        dn.reverse();
        up.extend(dn);
        let sh = Shape2 {
            items: vec![crate::scene::Shape2Item {
                op: crate::scene::Op::Add,
                item: crate::scene::Item2::Poly(up),
                at: [0.0, 0.0],
                rot: 0.0,
            }],
        };
        assert!((wall(&sh) - 0.014).abs() < 0.003, "wall {}", wall(&sh));
        let r = shell(&Prim::Ext { shape: sh, h: 0.6 }, 0.004, 0.0, None, 2.0, 0.6).expect("exact path");
        assert!(r.is_closed(), "closed");
        // a chunky block is exact too: a little less than its 4 litres, and never the slow way
        let sq = Shape2 {
            items: vec![crate::scene::Shape2Item {
                op: crate::scene::Op::Add,
                item: crate::scene::Item2::Poly(vec![[0.0, 0.0], [0.2, 0.0], [0.2, 0.2], [0.0, 0.2]]),
                at: [0.0, 0.0],
                rot: 0.0,
            }],
        };
        let r = shell(&Prim::Ext { shape: sq, h: 0.1 }, 0.004, 0.0, None, 2.0, 0.2).expect("exact path");
        assert!(r.is_closed() && r.volume() < 0.004 && r.volume() > 0.00395, "{}", r.volume());
    }

    #[test]
    fn taper_narrows_the_top() {
        let mut r = rounded_box(v3(0.5, 0.5, 0.5), 0.0, 1);
        taper(&mut r, &Prim::Box { w: 1.0, h: 1.0, d: 1.0 }, 0.5);
        let top: Vec<_> = r.pos.iter().filter(|p| p.y > 0.49).collect();
        assert!(top.iter().all(|p| p.x.abs() <= 0.2501 && p.z.abs() <= 0.2501), "top narrowed");
        assert!(r.pos.iter().filter(|p| p.y < -0.49).any(|p| p.x.abs() > 0.49), "bottom kept");
        assert!(r.is_closed());
        // in a scene: `taper` parses and the part stays closed
        let src = "part a\n  ext \"poly 0,0 0.4,0 0.4,0.6 0,0.6\" 0.5 taper 0.6\n  box 0.2 taper=2 at 1 0 0\n";
        let r = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(r.diags.iter().all(|d| !d.is_error()), "{:?}", r.diags.iter().map(|d| &d.msg).collect::<Vec<_>>());
        let b = &r.scene.parts[0].bodies;
        assert!((b[0].taper - 0.6).abs() < 1e-6 && (b[1].taper - 2.0).abs() < 1e-6);
    }

    #[test]
    fn smooth_profile_keeps_corners() {
        // a square stays a square, a soft polygon gets points between its corners
        let sq = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert_eq!(smooth_profile(&sq, 3), sq);
        let soft: Vec<[f32; 2]> = (0..12)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 12.0;
                [1.0 + 0.5 * a.cos(), 0.5 * a.sin()]
            })
            .collect();
        let s = smooth_profile(&soft, 3);
        assert_eq!(s.len(), 48);
        for q in &s {
            let r = (q[0] - 1.0).hypot(q[1]);
            assert!((r - 0.5).abs() < 0.01, "on the circle: {r}");
        }
    }

    #[test]
    fn star_extrude() {
        let sh = Shape2 {
            items: vec![Shape2Item {
                op: Op::Add,
                item: Item2::Star { n: 5, r1: 0.5, r2: 0.2 },
                at: [0.0, 0.0],
                rot: 0.0,
            }],
        };
        let e = check(Prim::Ext { shape: sh, h: 0.1 }, 0.0);
        assert_eq!(e.tri_count(), 8 * 2 + 10 * 2);
    }
}
