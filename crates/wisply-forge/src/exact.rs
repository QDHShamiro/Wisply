//! Exact (analytic) meshing of primitives: every body becomes its own closed shell.

use crate::math::{V3, v3};
use crate::mesh::{Raw, cube};
use crate::scene::{Op, Prim, Shape2, signed_area};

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
    let e = CHORD * unit.max(1e-6) / detail.max(0.1);
    let x = (1.0 - e / r.max(1e-9)).clamp(-1.0, 1.0);
    let n = std::f32::consts::PI / x.acos().max(1e-3);
    // very coarse levels (`--lod` 2+, lowpoly) may go down to a hexagon
    if detail < 0.45 {
        return ((n / 2.0).round() as u32 * 2).clamp(6, 96);
    }
    ((n / 4.0).round() as u32 * 4).clamp(8, 96)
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
            let m = ((auto_seg(*r, detail, unit) as f32 * 0.75) as u32).max(8);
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
                return None;
            }
            wedge(*w, *h, *d)
        }
        Prim::Ext { shape, h } => {
            if rr > 0.0 {
                return None;
            }
            let cs = seg.unwrap_or_else(|| {
                let (mn, mx) = shape.bounds();
                auto_seg((mx[0] - mn[0]).max(mx[1] - mn[1]) * 0.25, detail, unit).max(16)
            });
            if crate::region::simple(shape, cs as usize, false) {
                extrude(shape, *h, cs)
            } else {
                let loops = crate::region::contour(shape, cs as usize, grid2(detail), false);
                let mut out = Raw::default();
                for o in loops.iter().filter(|l| signed_area(l) > 0.0) {
                    let holes: Vec<Vec<[f32; 2]>> =
                        loops.iter().filter(|l| signed_area(l) < 0.0 && point_in_poly(l[0], o)).cloned().collect();
                    out.append(&extrude_poly(o, &holes, *h));
                }
                out
            }
        }
        Prim::Lathe { shape } => {
            let n = seg.unwrap_or_else(|| {
                let (_, mx) = shape.bounds();
                auto_seg(mx[0].abs(), detail, unit)
            });
            let loops: Vec<Vec<[f32; 2]>> = if crate::region::simple(shape, 24, true) {
                shape.items.iter().map(|it| it.polygon(24)).collect()
            } else {
                crate::region::contour(shape, 24, grid2(detail), true)
            };
            let mut out = Raw::default();
            for p in &loops {
                let p = if rr > 0.0 { fillet(p, rr, steps, |q| q[0] > 1e-7) } else { p.clone() };
                out.append(&lathe_open(&p, n));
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
        if alpha > 3.1 || alpha < 0.05 {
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
        let k = k.round().max(1.0) as u32;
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
    use crate::scene::{Item2, Shape2, Shape2Item};

    fn check(p: Prim, round: f32) -> Raw {
        let r = shell(&p, round, 0.0, None, 1.0, 1.0).expect("exact");
        assert!(r.is_closed(), "{p:?} not closed");
        assert!(r.volume() > 0.0, "{p:?}");
        r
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
