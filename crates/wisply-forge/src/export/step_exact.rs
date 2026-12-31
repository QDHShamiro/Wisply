//! Exact boundary solids of Forge bodies: extruded and revolved profiles of lines and arcs,
//! rounded boxes, and straight holes and pockets cut along one axis.

use super::step::{Curve, Edge, Face, P, Solid, Surf, add, cross, dot, mm, mul, norm, point_mm, sub};
use crate::exact::{CHORD, point_in_poly, wall};
use crate::math::{V3, Xf, v3};
use crate::scene::{Body, Item2, Op, Part, Prim, Shape2, Shape2Item};
use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

type Q = [f64; 2];

/// Lengths below this are nothing (mm).
const EPS: f64 = 1e-3;
/// Up to this `seg=` a cylinder is meant as a prism (`seg=6` = a hex nut).
const PRISM_SEG: u32 = 12;

/// A piece of a 2D outline.
#[derive(Clone, Debug)]
enum Seg {
    Line(Q, Q),
    /// centre, radius, start angle, signed sweep (+ = counter-clockwise)
    Arc(Q, f64, f64, f64),
    /// a whole circle (counter-clockwise?)
    Circle(Q, f64, bool),
}

type Loop = Vec<Seg>;

fn on(c: Q, r: f64, a: f64) -> Q {
    [c[0] + r * a.cos(), c[1] + r * a.sin()]
}

impl Seg {
    fn start(&self) -> Q {
        match self {
            Seg::Line(a, _) => *a,
            Seg::Arc(c, r, a, _) => on(*c, *r, *a),
            Seg::Circle(c, r, _) => [c[0] + r, c[1]],
        }
    }
    fn end(&self) -> Q {
        match self {
            Seg::Line(_, b) => *b,
            Seg::Arc(c, r, a, d) => on(*c, *r, a + d),
            Seg::Circle(..) => self.start(),
        }
    }
    fn rev(&self) -> Seg {
        match self {
            Seg::Line(a, b) => Seg::Line(*b, *a),
            Seg::Arc(c, r, a, d) => Seg::Arc(*c, *r, a + d, -d),
            Seg::Circle(c, r, ccw) => Seg::Circle(*c, *r, !ccw),
        }
    }
    /// Move by an isometry given as image of the origin and of the two axes.
    fn map(&self, f: &impl Fn(Q) -> Q) -> Seg {
        let o = f([0.0, 0.0]);
        let (ex, ey) = (f([1.0, 0.0]), f([0.0, 1.0]));
        let (ux, uy) = ([ex[0] - o[0], ex[1] - o[1]], [ey[0] - o[0], ey[1] - o[1]]);
        let flip = ux[0] * uy[1] - ux[1] * uy[0] < 0.0;
        match self {
            Seg::Line(a, b) => Seg::Line(f(*a), f(*b)),
            Seg::Arc(c, r, a, d) => {
                let (c2, s) = (f(*c), f(on(*c, *r, *a)));
                Seg::Arc(c2, *r, (s[1] - c2[1]).atan2(s[0] - c2[0]), if flip { -d } else { *d })
            }
            Seg::Circle(c, r, ccw) => Seg::Circle(f(*c), *r, *ccw != flip),
        }
    }
}

fn reversed(l: &Loop) -> Loop {
    l.iter().rev().map(Seg::rev).collect()
}

/// Straight outline through points; double points dropped.
fn lines(p: &[Q]) -> Loop {
    let far = |a: Q, b: Q| (a[0] - b[0]).hypot(a[1] - b[1]) > EPS;
    let mut v: Vec<Q> = Vec::new();
    for q in p {
        if v.last().is_none_or(|l| far(*l, *q)) {
            v.push(*q);
        }
    }
    while v.len() > 1 && !far(v[0], v[v.len() - 1]) {
        v.pop();
    }
    (0..v.len()).map(|i| Seg::Line(v[i], v[(i + 1) % v.len()])).collect()
}

/// The outline as points (circles in steps of 5 degrees).
fn sample(l: &Loop) -> Vec<Q> {
    let mut v = Vec::new();
    for s in l {
        let (c, r, a, d) = match s {
            Seg::Line(a, _) => {
                v.push(*a);
                continue;
            }
            Seg::Arc(c, r, a, d) => (c, r, *a, *d),
            Seg::Circle(c, r, ccw) => (c, r, 0.0, if *ccw { TAU } else { -TAU }),
        };
        let n = (d.abs() / (PI / 36.0)).ceil().max(1.0);
        for i in 0..n as usize {
            v.push(on(*c, *r, a + d * i as f64 / n));
        }
    }
    v
}

fn area(p: &[Q]) -> f64 {
    let n = p.len();
    (0..n).map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1]).sum::<f64>() / 2.0
}

/// Outline with the material on its left: `ccw` for outer loops, clockwise for holes.
fn turned(l: Loop, ccw: bool) -> Loop {
    if (area(&sample(&l)) > 0.0) == ccw { l } else { reversed(&l) }
}

fn inside(p: Q, poly: &[Q]) -> bool {
    let f = |q: Q| [q[0] as f32, q[1] as f32];
    let poly: Vec<[f32; 2]> = poly.iter().map(|q| f(*q)).collect();
    point_in_poly(f(p), &poly)
}

/// Smallest distance between two sampled outlines (0 when they cross).
fn gap(a: &[Q], b: &[Q]) -> f64 {
    let d = |p: Q, a: Q, b: Q| {
        let (e, w) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
        let t = ((w[0] * e[0] + w[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]).max(1e-300)).clamp(0.0, 1.0);
        (w[0] - e[0] * t).hypot(w[1] - e[1] * t)
    };
    let side = |a: Q, b: Q, p: Q| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let mut m = f64::MAX;
    for i in 0..a.len() {
        let (p, q) = (a[i], a[(i + 1) % a.len()]);
        for j in 0..b.len() {
            let (r, s) = (b[j], b[(j + 1) % b.len()]);
            if side(p, q, r) * side(p, q, s) < 0.0 && side(r, s, p) * side(r, s, q) < 0.0 {
                return 0.0;
            }
            m = m.min(d(p, r, s)).min(d(r, p, q));
        }
    }
    m
}

/// Largest sagitta error of [`sample`]: outlines closer than this may touch.
fn slack(l: &Loop) -> f64 {
    l.iter()
        .map(|s| if let Seg::Arc(_, r, ..) | Seg::Circle(_, r, _) = s { r * 0.001 } else { 0.0 })
        .fold(EPS, f64::max)
}

/// Round (or chamfer) the straight corners where `ok`, with the same limits as the mesher.
fn fillet(l: &Loop, r: f64, chamfer: bool, ok: impl Fn(Q) -> bool) -> Loop {
    let n = l.len();
    if r <= EPS || n < 3 {
        return l.clone();
    }
    // per corner (start of segment i): tangent points and arc
    let corner = |i: usize| -> Option<(Q, Q, Seg)> {
        let (Seg::Line(pp, pc), Seg::Line(_, pn)) = (&l[(i + n - 1) % n], &l[i]) else { return None };
        if !ok(*pc) {
            return None;
        }
        let (e1, e2) = ([pp[0] - pc[0], pp[1] - pc[1]], [pn[0] - pc[0], pn[1] - pc[1]]);
        let (l1, l2) = (e1[0].hypot(e1[1]), e2[0].hypot(e2[1]));
        let (u, w) = ([e1[0] / l1, e1[1] / l1], [e2[0] / l2, e2[1] / l2]);
        let alpha = (u[0] * w[0] + u[1] * w[1]).clamp(-1.0, 1.0).acos();
        if !(0.05..=2.8).contains(&alpha) {
            return None;
        }
        let t = (r / (alpha / 2.0).tan()).min(0.49 * l1.min(l2));
        let rad = t * (alpha / 2.0).tan();
        if rad < 2.0 * EPS {
            return None;
        }
        let (t1, t2) = ([pc[0] + u[0] * t, pc[1] + u[1] * t], [pc[0] + w[0] * t, pc[1] + w[1] * t]);
        if chamfer {
            return Some((t1, t2, Seg::Line(t1, t2)));
        }
        let bis = [u[0] + w[0], u[1] + w[1]];
        let k = rad / (alpha / 2.0).sin() / bis[0].hypot(bis[1]);
        let c = [pc[0] + bis[0] * k, pc[1] + bis[1] * k];
        let a = (t1[1] - c[1]).atan2(t1[0] - c[0]);
        let mut d = (t2[1] - c[1]).atan2(t2[0] - c[0]) - a;
        if d > PI {
            d -= TAU;
        } else if d < -PI {
            d += TAU;
        }
        Some((t1, t2, Seg::Arc(c, rad, a, d)))
    };
    let cs: Vec<_> = (0..n).map(corner).collect();
    let mut out = Vec::new();
    for i in 0..n {
        if let Some((_, _, s)) = &cs[i] {
            out.push(s.clone());
        }
        match &l[i] {
            Seg::Line(a, b) => {
                let a = cs[i].as_ref().map_or(*a, |c| c.1);
                let b = cs[(i + 1) % n].as_ref().map_or(*b, |c| c.0);
                if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9 {
                    out.push(Seg::Line(a, b));
                }
            }
            s => out.push(s.clone()),
        }
    }
    out
}

/// Outline of one 2D item (mm, scaled); arcs only survive an even scale.
fn item(it: &Shape2Item, s: Q) -> Option<Loop> {
    let even = (s[0] / s[1] - 1.0).abs() < 1e-4;
    let k = s[0];
    let l: Loop = match &it.item {
        Item2::Circle { r } if even => vec![Seg::Circle([0.0, 0.0], mm(*r) * k, true)],
        Item2::Rounded { w, h, r } if even && *r > 1e-6 => {
            let (w, h) = (mm(*w) * k / 2.0, mm(*h) * k / 2.0);
            let r = (mm(*r) * k).min(w).min(h);
            let (x, y) = (w - r, h - r);
            let mut v = Vec::new();
            let c = [[x, -y], [x, y], [-x, y], [-x, -y]];
            for i in 0..4 {
                let a = Seg::Arc(c[i], r, (i as f64 - 1.0) * FRAC_PI_2, FRAC_PI_2);
                let next = on(c[(i + 1) % 4], r, i as f64 * FRAC_PI_2);
                let end = a.end();
                v.push(a);
                if (next[0] - end[0]).hypot(next[1] - end[1]) > EPS {
                    v.push(Seg::Line(end, next));
                }
            }
            v
        }
        Item2::Circle { .. } | Item2::Rounded { .. } => return None,
        _ => {
            // straight items: placed by the item itself
            let p: Vec<Q> = it.polygon(8).iter().map(|q| [mm(q[0]) * s[0], mm(q[1]) * s[1]]).collect();
            let l = lines(&p);
            return (l.len() >= 3).then_some(l);
        }
    };
    let (sn, cs) = (it.rot as f64).to_radians().sin_cos();
    let at = [mm(it.at[0]) * k, mm(it.at[1]) * k];
    Some(l.iter().map(|g| g.map(&|p| [at[0] + p[0] * cs - p[1] * sn, at[1] + p[0] * sn + p[1] * cs])).collect())
}

/// A right-handed frame in print space.
#[derive(Clone, Copy, Debug)]
struct Frame {
    o: P,
    x: P,
    y: P,
    z: P,
}

impl Frame {
    fn at(&self, p: Q, h: f64) -> P {
        add(self.o, add(add(mul(self.x, p[0]), mul(self.y, p[1])), mul(self.z, h)))
    }
    fn dir(&self, p: Q) -> P {
        add(mul(self.x, p[0]), mul(self.y, p[1]))
    }
}

/// Where a body copy sits: origin, unit axes (print space) and scale per local axis.
struct Place {
    o: P,
    ax: [P; 3],
    s: [f64; 3],
}

impl Place {
    /// `None` for a sheared copy.
    fn new(c: &Xf, shift: V3) -> Option<Place> {
        let col = |v: V3| {
            let d = c.dir(v);
            [d.x as f64, -d.z as f64, d.y as f64]
        };
        let raw = [col(v3(1.0, 0.0, 0.0)), col(v3(0.0, 1.0, 0.0)), col(v3(0.0, 0.0, 1.0))];
        let s = raw.map(|a| dot(a, a).sqrt());
        if s.iter().any(|x| *x < 1e-6) {
            return None;
        }
        // f32 leaves 4e-8 where a right angle means 0
        let snap = |a: P| norm(a.map(|x| if x.abs() < 1e-6 { 0.0 } else { x }));
        let u = [0, 1, 2].map(|i| snap(mul(raw[i], 1.0 / s[i])));
        if dot(u[0], u[1]).abs().max(dot(u[1], u[2]).abs()).max(dot(u[0], u[2]).abs()) > 1e-4 {
            return None;
        }
        let y = norm(sub(u[1], mul(u[0], dot(u[0], u[1]))));
        let z = cross(u[0], y);
        let z = if dot(z, u[2]) < 0.0 { mul(z, -1.0) } else { z };
        let round = |x: f64| if (x - 1.0).abs() < 1e-5 { 1.0 } else { x };
        Some(Place { o: point_mm(c.t + shift), ax: [u[0], y, z], s: s.map(round) })
    }
    /// Frame with x and y on the local axes `i` and `j`; z completes it (it may point against the
    /// third local axis of a mirrored copy, which is fine for shapes centred on z).
    fn frame(&self, i: usize, j: usize) -> Frame {
        Frame { o: self.o, x: self.ax[i], y: self.ax[j], z: cross(self.ax[i], self.ax[j]) }
    }
    /// Frame around the local Y axis (shapes of revolution).
    fn about_y(&self) -> Frame {
        Frame { o: self.o, x: self.ax[0], y: cross(self.ax[1], self.ax[0]), z: self.ax[1] }
    }
    fn even(&self, i: usize, j: usize) -> bool {
        (self.s[i] / self.s[j] - 1.0).abs() < 1e-4
    }
}

/// A straight body: outline, holes, and its extent along z.
#[derive(Clone, Debug)]
struct Prism {
    outer: Loop,
    holes: Vec<Loop>,
    lo: f64,
    hi: f64,
}

/// A side wall: an outline with the material on its left between two heights.
struct Wall {
    l: Loop,
    lo: f64,
    hi: f64,
}

/// A flat face at one end of walls: (wall, at its top?, outline direction kept?), outer ring first.
struct Cap {
    up: bool,
    z: f64,
    rings: Vec<(usize, bool, bool)>,
}

fn build(f: &Frame, walls: &[Wall], caps: &[Cap], mat: usize) -> Solid {
    let mut s = Solid { closed: true, mat, ..Default::default() };
    let mut faces = Vec::new();
    // ring edges of every wall: [bottom, top], each with the direction of travel
    let mut rings: Vec<[Vec<(usize, bool)>; 2]> = Vec::new();
    for w in walls {
        let n = w.l.len();
        let base = s.verts.len();
        for h in [w.lo, w.hi] {
            s.verts.extend(w.l.iter().map(|g| f.at(g.start(), h)));
        }
        let mut ring = [Vec::new(), Vec::new()];
        for (t, h) in [w.lo, w.hi].into_iter().enumerate() {
            for (i, g) in w.l.iter().enumerate() {
                let (a, b) = (base + t * n + i, base + t * n + (i + 1) % n);
                let circle = |c: &Q, r: &f64| Curve::Circle { c: f.at(*c, h), n: f.z, x: f.x, r: *r };
                let (e, fwd) = match g {
                    Seg::Line(..) => (Edge { a, b, curve: Curve::Line }, true),
                    Seg::Arc(c, r, _, d) if *d > 0.0 => (Edge { a, b, curve: circle(c, r) }, true),
                    Seg::Arc(c, r, ..) => (Edge { a: b, b: a, curve: circle(c, r) }, false),
                    Seg::Circle(c, r, ccw) => (Edge { a, b, curve: circle(c, r) }, *ccw),
                };
                s.edges.push(e);
                ring[t].push((s.edges.len() - 1, fwd));
            }
        }
        let up: Vec<usize> = (0..n)
            .map(|i| {
                s.edges.push(Edge { a: base + i, b: base + n + i, curve: Curve::Line });
                s.edges.len() - 1
            })
            .collect();
        for (i, g) in w.l.iter().enumerate() {
            let (bot, top) = (ring[0][i], ring[1][i]);
            let lp = vec![bot, (up[(i + 1) % n], true), (top.0, !top.1), (up[i], false)];
            let (surf, same) = match g {
                Seg::Line(a, b) => {
                    let d = norm(f.dir([b[0] - a[0], b[1] - a[1]]));
                    (Surf::Plane { o: f.at(*a, w.lo), n: norm(cross(d, f.z)), x: d }, true)
                }
                Seg::Arc(c, r, _, d) => (Surf::Cyl { o: f.at(*c, w.lo), n: f.z, x: f.x, r: *r }, *d > 0.0),
                Seg::Circle(c, r, ccw) => (Surf::Cyl { o: f.at(*c, w.lo), n: f.z, x: f.x, r: *r }, *ccw),
            };
            faces.push(Face { surf, same, loops: vec![lp], mat });
        }
        rings.push(ring);
    }
    for c in caps {
        let loops = c
            .rings
            .iter()
            .map(|(w, top, keep)| {
                let r = &rings[*w][usize::from(*top)];
                if *keep { r.clone() } else { r.iter().rev().map(|(e, d)| (*e, !d)).collect() }
            })
            .collect();
        let n = if c.up { f.z } else { mul(f.z, -1.0) };
        faces.push(Face { surf: Surf::Plane { o: f.at([0.0, 0.0], c.z), n, x: f.x }, same: true, loops, mat });
    }
    s.shells.push(faces);
    s
}

/// The straight cut `[lo, hi]` of an outline that lies inside the body's outline.
struct Cut {
    l: Loop,
    poly: Vec<Q>,
    lo: f64,
    hi: f64,
}

/// Walls and flat faces of `p` with straight cuts. `None` when the cuts do something else than
/// clean holes, pockets and steps.
fn drill(p: &Prism, cuts: Vec<Cut>) -> Option<(Vec<Wall>, Vec<Cap>)> {
    let outer = sample(&p.outer);
    let own: Vec<Vec<Q>> = p.holes.iter().map(sample).collect();
    let mut cuts: Vec<Cut> = cuts.into_iter().filter(|c| c.hi > p.lo + EPS && c.lo < p.hi - EPS).collect();
    let mut kept: Vec<Cut> = Vec::new();
    cuts.sort_by(|a, b| area(&b.poly).abs().total_cmp(&area(&a.poly).abs()));
    for mut c in cuts {
        let s = slack(&c.l).max(slack(&p.outer));
        let g = gap(&c.poly, &outer);
        if !inside(c.poly[0], &outer) {
            if g > s && !inside(outer[0], &c.poly) {
                continue; // beside the body
            }
            return None;
        }
        if g <= s {
            return None;
        }
        let mut gone = false;
        for (h, hl) in own.iter().zip(&p.holes) {
            if gap(&c.poly, h) <= s.max(slack(hl)) || inside(h[0], &c.poly) {
                return None;
            }
            gone |= inside(c.poly[0], h);
        }
        if gone {
            continue;
        }
        if c.lo <= p.lo + EPS {
            c.lo = p.lo;
        }
        if c.hi >= p.hi - EPS {
            c.hi = p.hi;
        }
        if c.lo > p.lo && c.hi < p.hi {
            return None; // a closed cavity
        }
        kept.push(c);
    }
    // nesting: bigger outlines come first
    let mut walls = vec![Wall { l: p.outer.clone(), lo: p.lo, hi: p.hi }];
    walls.extend(p.holes.iter().map(|h| Wall { l: h.clone(), lo: p.lo, hi: p.hi }));
    let mut bottom = Cap { up: false, z: p.lo, rings: (0..walls.len()).map(|w| (w, false, false)).collect() };
    let mut top = Cap { up: true, z: p.hi, rings: (0..walls.len()).map(|w| (w, true, true)).collect() };
    let mut floors: Vec<Cap> = Vec::new();
    // (cut, wall, floor of a blind cut)
    let mut done: Vec<(Cut, usize, Option<usize>)> = Vec::new();
    for c in kept {
        let mut parent: Option<usize> = None;
        for (i, (d, ..)) in done.iter().enumerate() {
            if inside(c.poly[0], &d.poly) {
                if gap(&c.poly, &d.poly) <= slack(&c.l).max(slack(&d.l)) {
                    return None;
                }
                parent = Some(i); // the last one is the smallest
            } else if gap(&c.poly, &d.poly) <= slack(&c.l).max(slack(&d.l)) {
                return None;
            }
        }
        let (open_lo, open_hi) = (c.lo <= p.lo, c.hi >= p.hi);
        let w = walls.len();
        let (mut lo, mut hi) = (c.lo, c.hi);
        let mut in_bottom = open_lo;
        let mut in_top = open_hi;
        if let Some(i) = parent {
            let (d, _, floor) = &done[i];
            let Some(fl) = *floor else { continue }; // inside a through hole: nothing left to cut
            let from_top = d.hi >= p.hi;
            let reaches = if from_top { c.lo < d.lo - EPS } else { c.hi > d.hi + EPS };
            if (from_top && !open_hi) || (!from_top && !open_lo) {
                // from the other side: joined only when it breaks through the floor
                let meets = if from_top { c.hi >= d.lo - EPS } else { c.lo <= d.hi + EPS };
                if !meets {
                    return None;
                }
            } else if !reaches {
                continue; // shallower than the pocket around it
            }
            if from_top {
                hi = d.lo;
                in_top = false;
            } else {
                lo = d.hi;
                in_bottom = false;
            }
            floors[fl].rings.push((w, from_top, from_top));
        }
        if in_bottom {
            bottom.rings.push((w, false, false));
        }
        if in_top {
            top.rings.push((w, true, true));
        }
        walls.push(Wall { l: turned(c.l.clone(), false), lo, hi });
        let mut floor = None;
        if !open_lo && lo > p.lo {
            floors.push(Cap { up: true, z: lo, rings: vec![(w, false, false)] });
            floor = Some(floors.len() - 1);
        } else if !open_hi && hi < p.hi && parent.is_none_or(|i| done[i].0.lo <= p.lo) {
            floors.push(Cap { up: false, z: hi, rings: vec![(w, true, true)] });
            floor = Some(floors.len() - 1);
        }
        done.push((c, w, floor));
    }
    let mut caps = vec![bottom, top];
    caps.append(&mut floors);
    Some((walls, caps))
}

fn plain(p: &Prism, f: &Frame, mat: usize) -> Option<Solid> {
    let (w, c) = drill(p, Vec::new())?;
    Some(build(f, &w, &c, mat))
}

/// Revolve a closed profile (r, h) around the frame's z axis.
fn revolve(f: &Frame, prof: &Loop, mat: usize) -> Option<Solid> {
    let mut s = Solid { closed: true, mat, ..Default::default() };
    let minus_y = mul(f.y, -1.0);
    if let [Seg::Circle(c, r, _)] = prof[..] {
        if c[0] <= r + EPS {
            return None;
        }
        let v = [c[0] + r, 0.0];
        s.verts.push(f.at(v, c[1]));
        let (o, m) = (f.at([0.0, 0.0], c[1]), f.at([c[0], 0.0], c[1]));
        s.edges.push(Edge { a: 0, b: 0, curve: Curve::Circle { c: o, n: f.z, x: f.x, r: c[0] + r } });
        s.edges.push(Edge { a: 0, b: 0, curve: Curve::Circle { c: m, n: minus_y, x: f.x, r } });
        let surf = Surf::Torus { o, n: f.z, x: f.x, big: c[0], r };
        s.shells.push(vec![Face {
            surf,
            same: true,
            loops: vec![vec![(0, true), (1, true), (0, false), (1, false)]],
            mat,
        }]);
        return Some(s);
    }
    // arcs whose torus would cut itself become short cones
    let mut prof2: Loop = Vec::new();
    for g in prof {
        match g {
            Seg::Arc(c, r, a, d) if c[0].abs() > EPS && c[0] <= r + EPS => {
                let n = (d.abs() / 0.15).ceil().max(2.0);
                let p: Vec<Q> = (0..=n as usize).map(|i| on(*c, *r, a + d * i as f64 / n)).collect();
                prof2.extend(p.windows(2).map(|w| Seg::Line(w[0], w[1])));
            }
            Seg::Circle(..) => return None,
            g => prof2.push(g.clone()),
        }
    }
    let n = prof2.len();
    let pts: Vec<Q> = prof2.iter().map(|g| g.start()).map(|p| [if p[0] < EPS { 0.0 } else { p[0] }, p[1]]).collect();
    let axis = |i: usize| pts[i][0] == 0.0;
    s.verts = pts.iter().map(|p| f.at([p[0], 0.0], p[1])).collect();
    let mut rim = vec![usize::MAX; n];
    for i in (0..n).filter(|i| !axis(*i)) {
        let c = Curve::Circle { c: f.at([0.0, 0.0], pts[i][1]), n: f.z, x: f.x, r: pts[i][0] };
        s.edges.push(Edge { a: i, b: i, curve: c });
        rim[i] = s.edges.len() - 1;
    }
    let mut faces = Vec::new();
    for (i, g) in prof2.iter().enumerate() {
        let j = (i + 1) % n;
        if axis(i) && axis(j) && matches!(g, Seg::Line(..)) {
            continue;
        }
        let (a, b) = (pts[i], pts[j]);
        let (dr, dh) = (b[0] - a[0], b[1] - a[1]);
        let o = |h: f64| f.at([0.0, 0.0], h);
        if matches!(g, Seg::Line(..)) && dh.abs() < 1e-6 {
            // a flat ring or disc; the bigger circle is the outer bound
            let nn = if dr > 0.0 { mul(f.z, -1.0) } else { f.z };
            let mut loops: Vec<(f64, Vec<(usize, bool)>)> = Vec::new();
            if !axis(i) {
                loops.push((a[0], vec![(rim[i], true)]));
            }
            if !axis(j) {
                loops.push((b[0], vec![(rim[j], false)]));
            }
            loops.sort_by(|p, q| q.0.total_cmp(&p.0));
            let loops = loops.into_iter().map(|l| l.1).collect();
            faces.push(Face { surf: Surf::Plane { o: o(a[1]), n: nn, x: f.x }, same: true, loops, mat });
            continue;
        }
        let (curve, surf, same, fwd) = match g {
            Seg::Line(..) if dr.abs() < 1e-6 => {
                (Curve::Line, Surf::Cyl { o: o(a[1].min(b[1])), n: f.z, x: f.x, r: a[0] }, dh > 0.0, true)
            }
            Seg::Line(..) => {
                // the wide end is the origin, the axis points to where it grows
                let (wide, up) = if dr > 0.0 { (b, dh > 0.0) } else { (a, dh < 0.0) };
                let nn = if up { f.z } else { mul(f.z, -1.0) };
                let half = (dr.abs() / dh.abs()).atan();
                (Curve::Line, Surf::Cone { o: o(wide[1]), n: nn, x: f.x, r: wide[0], a: half }, dh > 0.0, true)
            }
            Seg::Arc(c, r, _, d) => {
                let m = f.at([c[0], 0.0], c[1]);
                let curve = Curve::Circle { c: m, n: minus_y, x: f.x, r: *r };
                let surf = if c[0].abs() <= EPS {
                    Surf::Sphere { o: m, n: f.z, x: f.x, r: *r }
                } else {
                    Surf::Torus { o: o(c[1]), n: f.z, x: f.x, big: c[0], r: *r }
                };
                (curve, surf, *d > 0.0, *d > 0.0)
            }
            Seg::Circle(..) => return None,
        };
        let (ea, eb) = if fwd { (i, j) } else { (j, i) };
        s.edges.push(Edge { a: ea, b: eb, curve });
        let seam = s.edges.len() - 1;
        let mut lp = Vec::new();
        if !axis(i) {
            lp.push((rim[i], true));
        }
        lp.push((seam, fwd));
        if !axis(j) {
            lp.push((rim[j], false));
        }
        lp.push((seam, !fwd));
        faces.push(Face { surf, same, loops: vec![lp], mat });
    }
    s.shells.push(faces);
    prune(&mut s);
    Some(s)
}

/// Drop vertices no edge uses (profile corners on the axis between two flat pieces).
fn prune(s: &mut Solid) {
    let mut map = vec![usize::MAX; s.verts.len()];
    let mut verts = Vec::new();
    for e in s.edges.iter_mut() {
        for v in [&mut e.a, &mut e.b] {
            if map[*v] == usize::MAX {
                map[*v] = verts.len();
                verts.push(s.verts[*v]);
            }
            *v = map[*v];
        }
    }
    s.verts = verts;
}

/// A box with rounded edges: 6 planes, 12 quarter cylinders, 8 sphere corners.
fn round_box(p: &Place, h: P, r: f64, mat: usize) -> Solid {
    let mut s = Solid { closed: true, mat, ..Default::default() };
    let sg = |c: usize, k: usize| if c >> k & 1 == 1 { 1.0 } else { -1.0 };
    let at = |q: P| add(p.o, add(add(mul(p.ax[0], q[0]), mul(p.ax[1], q[1])), mul(p.ax[2], q[2])));
    let core = |c: usize| at([0, 1, 2].map(|k| sg(c, k) * (h[k] - r)));
    for c in 0..8 {
        for k in 0..3 {
            s.verts.push(at([0, 1, 2].map(|j| sg(c, j) * if j == k { h[j] } else { h[j] - r })));
        }
    }
    let mut known: HashMap<(usize, usize), usize> = HashMap::new();
    // edge a -> b; `arc` = corner whose centre the edge turns around
    let mut edge = |s: &mut Solid, a: usize, b: usize, arc: Option<usize>| -> (usize, bool) {
        if let Some(e) = known.get(&(a, b)) {
            return (*e, true);
        }
        if let Some(e) = known.get(&(b, a)) {
            return (*e, false);
        }
        let curve = match arc {
            None => Curve::Line,
            Some(c) => {
                let (da, db) = (norm(sub(s.verts[a], core(c))), norm(sub(s.verts[b], core(c))));
                Curve::Circle { c: core(c), n: norm(cross(da, db)), x: da, r }
            }
        };
        s.edges.push(Edge { a, b, curve });
        known.insert((a, b), s.edges.len() - 1);
        (s.edges.len() - 1, true)
    };
    let mut faces = Vec::new();
    // counter-clockwise seen from `out`
    let turn = |s: &Solid, mut v: Vec<(usize, usize)>, out: P| {
        let q: Vec<P> = v.iter().map(|(c, k)| s.verts[c * 3 + k]).collect();
        if dot(cross(sub(q[1], q[0]), sub(q[2], q[0])), out) < 0.0 {
            v.reverse();
        }
        v
    };
    let mut face = |s: &mut Solid, v: Vec<(usize, usize)>, out: P, surf: Surf| {
        let v = turn(s, v, out);
        let lp = (0..v.len())
            .map(|i| {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                edge(s, a.0 * 3 + a.1, b.0 * 3 + b.1, (a.0 == b.0).then_some(a.0))
            })
            .collect();
        faces.push(Face { surf, same: true, loops: vec![lp], mat });
    };
    for k in 0..3 {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        for side in 0..2usize {
            let c = |a: usize, b: usize| side << k | a << i | b << j;
            let out = mul(p.ax[k], if side == 1 { 1.0 } else { -1.0 });
            let v = [c(0, 0), c(1, 0), c(1, 1), c(0, 1)].map(|c| (c, k)).to_vec();
            let o = s.verts[c(0, 0) * 3 + k];
            face(&mut s, v, out, Surf::Plane { o, n: out, x: p.ax[i] });
        }
        // the four edges along axis k
        for a in 0..2usize {
            for b in 0..2usize {
                let c = |t: usize| t << k | a << i | b << j;
                let out = add(mul(p.ax[i], sg(c(0), i)), mul(p.ax[j], sg(c(0), j)));
                let v = vec![(c(0), i), (c(0), j), (c(1), j), (c(1), i)];
                face(&mut s, v, out, Surf::Cyl { o: core(c(0)), n: p.ax[k], x: p.ax[i], r });
            }
        }
    }
    for c in 0..8 {
        let out = [0, 1, 2].map(|k| mul(p.ax[k], sg(c, k)));
        let out = add(add(out[0], out[1]), out[2]);
        let surf = Surf::Sphere { o: core(c), n: p.ax[2], x: p.ax[0], r };
        face(&mut s, vec![(c, 0), (c, 1), (c, 2)], out, surf);
    }
    s.shells.push(faces);
    s
}

/// A body copy as straight prisms; `along` picks the direction (boxes have three).
fn prisms(b: &Body, p: &Place, along: Option<P>) -> Option<(Frame, Vec<Prism>)> {
    let s = p.s;
    let fits = |f: &Frame| along.is_none_or(|a| dot(a, f.z).abs() > 1.0 - 1e-8);
    let one = |outer: Loop, h: f64| Prism { outer: turned(outer, true), holes: Vec::new(), lo: -h / 2.0, hi: h / 2.0 };
    match &b.prim {
        Prim::Box { w, h, d } => {
            let e = [mm(*w) * s[0], mm(*h) * s[1], mm(*d) * s[2]];
            // up first: the usual direction of a hole
            [1, 2, 0].into_iter().find_map(|k| {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                let f = p.frame(i, j);
                let (x, y) = (e[i] / 2.0, e[j] / 2.0);
                fits(&f).then(|| (f, vec![one(lines(&[[-x, -y], [x, -y], [x, y], [-x, y]]), e[k])]))
            })
        }
        Prim::Cyl { r, h } => {
            let f = p.about_y();
            if !fits(&f) || !p.even(0, 2) {
                return None;
            }
            let r = mm(*r) * s[0];
            let l = match b.seg {
                Some(n) if n <= PRISM_SEG => {
                    lines(&(0..n.max(3)).map(|i| on([0.0; 2], r, TAU * i as f64 / n.max(3) as f64)).collect::<Vec<_>>())
                }
                _ => vec![Seg::Circle([0.0; 2], r, true)],
            };
            Some((f, vec![one(l, mm(*h) * s[1])]))
        }
        Prim::Tube { r, t, h } if b.seg.is_none_or(|n| n > PRISM_SEG) => {
            let f = p.about_y();
            if !fits(&f) || !p.even(0, 2) {
                return None;
            }
            let mut q = one(vec![Seg::Circle([0.0; 2], mm(*r) * s[0], true)], mm(*h) * s[1]);
            q.holes.push(vec![Seg::Circle([0.0; 2], mm(*r - *t) * s[0], false)]);
            Some((f, vec![q]))
        }
        Prim::Wedge { w, h, d } => {
            let f = p.frame(1, 2);
            if !fits(&f) {
                return None;
            }
            let (y, z) = (mm(*h) * s[1] / 2.0, mm(*d) * s[2] / 2.0);
            Some((f, vec![one(lines(&[[-y, -z], [y, -z], [-y, z]]), mm(*w) * s[0])]))
        }
        Prim::Ext { shape, h } => {
            let f = p.frame(0, 1);
            if !fits(&f) {
                return None;
            }
            if !crate::region::simple(shape, 72, false) {
                let loops = crate::region::exact_loops(shape, b.seg.unwrap_or(72) as usize, false)?;
                let at = |q: &[f32; 2]| [mm(q[0]) * s[0], mm(q[1]) * s[1]];
                let ring = |l: &Vec<[f32; 2]>| lines(&l.iter().map(at).collect::<Vec<_>>());
                let outer = |l: &&Vec<[f32; 2]>| crate::scene::signed_area(l) > 0.0;
                let mut out: Vec<Prism> = loops.iter().filter(outer).map(|l| one(ring(l), mm(*h) * s[2])).collect();
                for l in loops.iter().filter(|l| !outer(l)) {
                    let owner = loops.iter().filter(outer).position(|o| point_in_poly(l[0], o));
                    if let Some(o) = owner.and_then(|k| out.get_mut(k)) {
                        o.holes.push(turned(ring(l), false));
                    }
                }
                return Some((f, out));
            }
            let round = shape.items.iter().any(|i| matches!(i.item, Item2::Circle { .. } | Item2::Rounded { .. }));
            if round && b.seg.is_some_and(|n| n <= PRISM_SEG) {
                return None;
            }
            let h = mm(*h) * s[2];
            let get = |op: Op| -> Option<Vec<Loop>> {
                shape.items.iter().filter(|i| i.op == op).map(|i| item(i, [s[0], s[1]])).collect()
            };
            let (adds, subs) = (get(Op::Add)?, get(Op::Sub)?);
            let mut out: Vec<Prism> = adds.into_iter().map(|l| one(l, h)).collect();
            for l in subs {
                let q = sample(&l)[0];
                if let Some(o) = out.iter_mut().find(|o| inside(q, &sample(&o.outer))) {
                    o.holes.push(turned(l, false));
                }
            }
            Some((f, out))
        }
        _ => None,
    }
}

/// The profile (r, h) of a body of revolution about its local Y (torus: Z), in mm before scale.
fn profile(b: &Body) -> Option<Loop> {
    let (r_edge, chamfer) = if b.bevel > 0.0 { (b.bevel, true) } else { (b.round, false) };
    let off = |p: Q| p[0] > EPS;
    let cut = |l: Loop, max: f32| fillet(&l, mm(r_edge.min(max)), chamfer, off);
    Some(match &b.prim {
        Prim::Sphere { r } => {
            let r = mm(*r);
            vec![Seg::Arc([0.0; 2], r, -FRAC_PI_2, PI), Seg::Line([0.0, r], [0.0, -r])]
        }
        Prim::Capsule { r, h } => {
            let (r, c) = (mm(*r), (mm(*h) / 2.0 - mm(*r)).max(0.0));
            if c <= EPS {
                vec![Seg::Arc([0.0; 2], r, -FRAC_PI_2, PI), Seg::Line([0.0, r], [0.0, -r])]
            } else {
                vec![
                    Seg::Arc([0.0, -c], r, -FRAC_PI_2, FRAC_PI_2),
                    Seg::Line([r, -c], [r, c]),
                    Seg::Arc([0.0, c], r, 0.0, FRAC_PI_2),
                    Seg::Line([0.0, c + r], [0.0, -c - r]),
                ]
            }
        }
        Prim::Cyl { r, h } => {
            let (a, y) = (mm(*r), mm(*h) / 2.0);
            cut(lines(&[[0.0, -y], [a, -y], [a, y], [0.0, y]]), (r * 0.999).min(h * 0.499))
        }
        Prim::Cone { r1, r2, h } => {
            let (a, c, y) = (mm(*r1), mm(*r2), mm(*h) / 2.0);
            cut(lines(&[[0.0, -y], [a, -y], [c, y], [0.0, y]]), r1.max(*r2).min(*h) * 0.45)
        }
        Prim::Tube { r, t, h } => {
            let (a, i, y) = (mm(*r), mm(*r - *t), mm(*h) / 2.0);
            cut(lines(&[[i, -y], [a, -y], [a, y], [i, y]]), (t * 0.499).min(h * 0.499))
        }
        Prim::Torus { big, r } => vec![Seg::Circle([mm(*big), 0.0], mm(*r), true)],
        Prim::Lathe { shape } => {
            let [it] = &shape.items[..] else { return None };
            if it.op != Op::Add || !crate::region::simple(shape, 24, true) {
                return None;
            }
            let l = turned(item(it, [1.0, 1.0])?, true);
            fillet(&l, mm(r_edge), chamfer, off)
        }
        _ => return None,
    })
}

/// Arcs as short lines, for a profile that is squashed: an ellipse has no surface of its own here.
/// The poles and the widest place stay where they are.
fn flat_arcs(l: Loop) -> Loop {
    let mut out = Loop::new();
    for g in l {
        match g {
            Seg::Arc(c, r, a, d) => {
                let n = (d.abs() / (PI / 32.0) - 1e-6).ceil().max(2.0) as usize;
                let p: Vec<Q> = (0..=n).map(|i| on(c, r, a + d * i as f64 / n as f64)).collect();
                out.extend(p.windows(2).map(|w| Seg::Line(w[0], w[1])));
            }
            g => out.push(g),
        }
    }
    out
}

/// Does a copy of `cut` reach into this copy of `b`? (bounding boxes)
fn touches(b: &Body, c: &Xf, cut: &Body, k: &Xf) -> bool {
    let (p, q) = (b.prim.local_bounds().transform(c), cut.prim.local_bounds().transform(k));
    (0..3).all(|i| p.min[i] < q.max[i] - 1e-6 && q.min[i] < p.max[i] - 1e-6)
}

/// All copies of body `i` as exact solids, holes and pockets cut in. `None` = mesh it.
pub fn body(part: &Part, i: usize, unit: f32, shift: V3, mat: usize) -> Option<Vec<Solid>> {
    let b = &part.bodies[i];
    if b.taper != 1.0 || b.subd > 0 {
        return None;
    }
    let edge = b.round.max(b.bevel);
    let smax = b.copies.iter().map(|c| c.scale_range().1).fold(1e-6f32, f32::max);
    // like the mesher: an invisible round on profiles and wedges is dropped, thin plates stay sharp
    let thin = |s: &Shape2, h: f32| {
        let (mn, mx) = s.bounds();
        wall(s) < (mx[0] - mn[0]).max(mx[1] - mn[1]).max(h) / 40.0
    };
    let sharp = match &b.prim {
        Prim::Wedge { .. } => edge <= CHORD * unit / smax,
        Prim::Ext { shape, h } => edge <= CHORD * unit / smax || thin(shape, *h),
        _ => edge <= 1e-6,
    };
    let mut out = Vec::new();
    for c in &b.copies {
        let p = Place::new(c, shift)?;
        let cutters: Vec<(&Body, &Xf)> = part
            .bodies
            .iter()
            .filter(|k| k.op == Op::Sub)
            .flat_map(|k| k.copies.iter().map(move |x| (k, x)))
            .filter(|(k, x)| touches(b, c, k, x))
            .collect();
        if !cutters.is_empty() {
            if !sharp {
                return None;
            }
            out.extend(cut(b, &p, &cutters, shift, mat)?);
            continue;
        }
        if let Prim::Box { w, h, d } = &b.prim
            && !sharp
        {
            let half = [mm(*w) * p.s[0] / 2.0, mm(*h) * p.s[1] / 2.0, mm(*d) * p.s[2] / 2.0];
            if b.bevel > 0.0 || !p.even(0, 1) || !p.even(1, 2) {
                return None; // chamfers are flat faces already
            }
            let r = (mm(b.round) * p.s[0]).min(half[0].min(half[1]).min(half[2]) - 5.0 * EPS);
            out.push(round_box(&p, half, r, mat));
            continue;
        }
        let straight = match &b.prim {
            Prim::Cyl { .. } => sharp && b.seg.is_some_and(|n| n <= PRISM_SEG),
            Prim::Tube { .. } => false,
            _ => sharp,
        };
        if straight && let Some((f, v)) = prisms(b, &p, None) {
            for q in &v {
                out.push(plain(q, &f, mat)?);
            }
            continue;
        }
        if b.seg.is_some_and(|n| n <= PRISM_SEG) {
            return None;
        }
        let l = profile(b)?;
        let torus = matches!(b.prim, Prim::Torus { .. });
        // a torus stands in the XY plane: its axis is the local Z; a ball turns around any axis
        let ball = matches!(b.prim, Prim::Sphere { .. });
        let (f, r, h) = if torus || (ball && !p.even(0, 2) && p.even(0, 1)) {
            (p.frame(0, 1), 0, 2)
        } else if ball && !p.even(0, 2) && p.even(1, 2) {
            (Frame { o: p.o, x: p.ax[1], y: cross(p.ax[0], p.ax[1]), z: p.ax[0] }, 1, 0)
        } else {
            (p.about_y(), 0, 1)
        };
        if !p.even(r, 3 - r - h) || (torus && !p.even(r, h)) {
            return None;
        }
        let k = [p.s[r], p.s[h]];
        let l = if p.even(r, h) { l } else { flat_arcs(l) };
        let l: Loop = l
            .iter()
            .map(|g| match g {
                Seg::Line(a, b) => Seg::Line([a[0] * k[0], a[1] * k[1]], [b[0] * k[0], b[1] * k[1]]),
                Seg::Arc(c, r, a, d) => Seg::Arc([c[0] * k[0], c[1] * k[0]], r * k[0], *a, *d),
                Seg::Circle(c, r, d) => Seg::Circle([c[0] * k[0], c[1] * k[0]], r * k[0], *d),
            })
            .collect();
        out.push(revolve(&f, &l, mat)?);
    }
    Some(out)
}

/// One straight body minus straight cutters along the same axis.
fn cut(b: &Body, p: &Place, cutters: &[(&Body, &Xf)], shift: V3, mat: usize) -> Option<Vec<Solid>> {
    let places: Vec<(&Body, Place)> =
        cutters.iter().map(|(k, x)| Some((*k, Place::new(x, shift)?))).collect::<Option<_>>()?;
    if places.iter().any(|(k, _)| k.taper != 1.0 || k.subd > 0 || k.round.max(k.bevel) > 1e-6) {
        return None;
    }
    // a box can be drilled along three axes: take the one all cutters share
    let axes: Vec<Option<P>> = match b.prim {
        Prim::Box { .. } => vec![Some(p.ax[1]), Some(p.ax[2]), Some(p.ax[0])],
        _ => vec![None],
    };
    'axis: for a in axes {
        let Some((f, bodies)) = prisms(b, p, a) else { continue };
        let mut tools: Vec<Cut> = Vec::new();
        for (k, q) in &places {
            let Some((g, v)) = prisms(k, q, Some(f.z)) else { continue 'axis };
            let flat = |u: Q| {
                let d = sub(g.at(u, 0.0), f.o);
                [dot(d, f.x), dot(d, f.y)]
            };
            let z = |h: f64| dot(sub(g.at([0.0, 0.0], h), f.o), f.z);
            for t in &v {
                if !t.holes.is_empty() {
                    continue 'axis;
                }
                let l: Loop = t.outer.iter().map(|s| s.map(&flat)).collect();
                let (u, w) = (z(t.lo), z(t.hi));
                tools.push(Cut { poly: sample(&l), l, lo: u.min(w), hi: u.max(w) });
            }
        }
        let mut out = Vec::new();
        for q in &bodies {
            let mine = tools.iter().map(|t| Cut { l: t.l.clone(), poly: t.poly.clone(), lo: t.lo, hi: t.hi }).collect();
            let Some((w, c)) = drill(q, mine) else { continue 'axis };
            out.push(build(&f, &w, &c, mat));
        }
        return Some(out);
    }
    None
}
