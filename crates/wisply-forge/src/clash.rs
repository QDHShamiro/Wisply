//! Do moving parts cut into others? Points on the surface of each part are carried through the
//! motion and measured against the exact shape of the other. Gears that run together are checked
//! by their teeth ([`crate::gear::depth`]) and left out here.

use crate::diag::Diag;
use crate::gear;
use crate::lang::fmt_num;
use crate::math::{Aabb, V3};
use crate::motion::{Rig, Rigid, gears};
use crate::pipeline::Model;
use crate::scene::{Part, Scene};
use crate::sdf::Field;
use rayon::prelude::*;

const POINTS: usize = 600;
const WARNINGS: usize = 5;
/// Pairs times steps; more is thinned out.
const WORK: usize = 200_000;

struct Body<'a> {
    part: &'a Part,
    node: usize,
    mover: Option<usize>,
    pts: Vec<V3>,
    /// middle and reach of the points
    mid: V3,
    reach: f32,
    bounds: Aabb,
    /// the shape, if its numbers say it exactly
    field: Option<Field>,
    /// points and axes this part turns around
    axes: Vec<(V3, V3)>,
    gears: Vec<gear::Placed>,
}

struct Hit {
    depth: f32,
    t: f64,
}

/// Evenly spread points on the triangles of a part, always the same ones, and some corners.
fn points(model: &Model, node: usize) -> Vec<V3> {
    let n = &model.nodes[node];
    let at = n.pos - model.shift;
    let tris: Vec<[V3; 3]> = model
        .prims(node)
        .iter()
        .flat_map(|p| p.mesh.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| p.mesh.pos[t[k] as usize] + at)))
        .collect();
    let mut sum = 0.0f64;
    let ends: Vec<f64> = tris
        .iter()
        .map(|t| {
            sum += (t[1] - t[0]).cross(t[2] - t[0]).len() as f64;
            sum
        })
        .collect();
    let corners = POINTS / 3;
    let step = (tris.len() * 3).div_ceil(corners).max(1);
    let mut out: Vec<V3> = tris.iter().flatten().step_by(step).copied().collect();
    if sum <= 0.0 {
        return out;
    }
    // a low-discrepancy sequence: no two points close together
    let frac = |i: usize, k: f64| (0.5 + i as f64 * k).fract();
    for i in 0..POINTS - corners {
        let k = ends.partition_point(|e| *e < sum * (i as f64 + 0.5) / (POINTS - corners) as f64);
        let t = &tris[k.min(tris.len() - 1)];
        let (mut u, mut v) = (frac(i, 0.754_877_666) as f32, frac(i, 0.569_840_291) as f32);
        if u + v > 1.0 {
            (u, v) = (1.0 - u, 1.0 - v);
        }
        out.push(t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v);
    }
    out
}

/// Deepest point of `a` in `b` while they stand at `pa` and `pb`. Points at a pin or axle do not
/// count: there parts are meant to touch.
fn deep(a: &Body, b: &Body, pa: &Rigid, pb: &Rigid, pins: &[(V3, V3, f32)]) -> f32 {
    let Some(f) = &b.field else { return 0.0 };
    let to_b = pb.inverse().then(pa);
    if b.bounds.dist(to_b.apply(a.mid)) > a.reach {
        return 0.0;
    }
    let mut worst = 0.0f32;
    for p in &a.pts {
        let q = to_b.apply(*p);
        if b.bounds.dist(q) > 0.0 {
            continue;
        }
        let d = -f.dist(q);
        if d > worst && !pins.iter().any(|(at, axis, r)| near(q, *at, *axis, *r) || near(*p, *at, *axis, *r)) {
            worst = d;
        }
    }
    worst
}

fn near(p: V3, at: V3, axis: V3, r: f32) -> bool {
    let d = p - at;
    (d - axis * d.dot(axis)).len() < r
}

/// The zone around the joints of two parts where one sits in the other.
fn pins(a: &Body, b: &Body) -> Vec<(V3, V3, f32)> {
    let of = |x: &Body| {
        let zone = |&(at, axis): &(V3, V3)| {
            let r = x.pts.iter().map(|p| *p - at).map(|d| (d - axis * d.dot(axis)).len()).fold(0.0, f32::max);
            // the smallest side across the axis
            let s = x.bounds.size().arr();
            let small = (0..3).filter(|&k| axis.arr()[k].abs() < 0.9).map(|k| s[k]).fold(f32::MAX, f32::min);
            (at, axis, (small * 0.75).min(r * 0.25))
        };
        x.axes.iter().map(zone).collect::<Vec<_>>()
    };
    let mut v = of(a);
    v.extend(of(b));
    v
}

fn mm(v: f32) -> String {
    let v = v * 1000.0;
    fmt_num(if v >= 10.0 { v.round() } else { (v * 10.0).round() / 10.0 })
}

/// Warnings for parts that cut into each other while they move.
pub fn check(scene: &Scene, model: &Model, diags: &mut Vec<Diag>) {
    let m = &scene.motion;
    if m.joints.is_empty() {
        return;
    }
    // in scene coordinates, like the shapes
    let nodes: Vec<(&str, Option<usize>)> = model.nodes.iter().map(|n| (n.name.as_str(), n.parent)).collect();
    let rig = Rig::new(&nodes, m, V3::ZERO);
    let bodies: Vec<Body> = scene
        .parts
        .par_iter()
        .filter_map(|part| {
            let node = nodes.iter().position(|n| n.0 == part.name)?;
            let pts = points(model, node);
            let mut bounds = Aabb::EMPTY;
            pts.iter().for_each(|p| bounds.add(*p));
            if pts.is_empty() {
                return None;
            }
            let mid = bounds.center();
            let reach = pts.iter().map(|p| (*p - mid).len()).fold(0.0, f32::max);
            // a taper or a subdivided cage is not in the numbers
            let exact = part.bodies.iter().all(|b| b.taper == 1.0 && b.subd == 0);
            Some(Body {
                part,
                node,
                mover: rig.mover(node),
                mid,
                reach,
                bounds,
                field: exact.then(|| Field::from_part(part)),
                axes: rig.axes(node).collect(),
                gears: gears(part),
                pts,
            })
        })
        .collect();
    let runs = |a: &Body, b: &Body| a.gears.iter().any(|g| b.gears.iter().any(|h| gear::mesh(g, h).is_ok()));
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..bodies.len() {
        for j in 0..i {
            let (a, b) = (&bodies[j], &bodies[i]);
            if a.mover != b.mover && !runs(a, b) {
                pairs.push((j, i));
            }
        }
    }
    if pairs.is_empty() {
        return;
    }
    let mut found: Vec<Option<Hit>> = pairs.iter().map(|_| None).collect();
    // pulled apart, parts pass through each other: that is what the picture is for
    for (clip, _) in m.clips.iter().filter(|c| *c.0 != *crate::moves::EXPLODE_CLIP) {
        let most = (WORK / pairs.len()).clamp(12, 96);
        let steps = ((rig.way(clip) / 7.5).ceil() as usize).clamp(24, 96).min(most);
        let poses: Vec<(f64, Vec<Rigid>)> =
            (0..=steps).map(|i| i as f64 / steps as f64).map(|t| (t, rig.pose(clip, t))).collect();
        let hits: Vec<Option<Hit>> = pairs
            .par_iter()
            .map(|&(i, j)| {
                let (a, b) = (&bodies[i], &bodies[j]);
                let pins = pins(a, b);
                let both = |pa: &Rigid, pb: &Rigid| deep(a, b, pa, pb, &pins).max(deep(b, a, pb, pa, &pins));
                let size = a.bounds.size().max_elem().min(b.bounds.size().max_elem());
                // parts that already overlap where they were modelled are meant to
                let free = both(&Rigid::STILL, &Rigid::STILL) * 2.0 + (size * 0.005).clamp(0.0003, 0.005);
                let mut worst: Option<Hit> = None;
                for (t, p) in &poses {
                    let depth = both(&p[a.node], &p[b.node]);
                    if depth > worst.as_ref().map_or(free, |w| w.depth) {
                        worst = Some(Hit { depth, t: *t });
                    }
                }
                worst
            })
            .collect();
        for (f, h) in found.iter_mut().zip(hits) {
            if let Some(h) = h
                && f.as_ref().is_none_or(|f| h.depth > f.depth)
            {
                *f = Some(h);
            }
        }
    }
    let mut hits: Vec<(usize, Hit)> = found.into_iter().enumerate().filter_map(|(k, h)| Some((k, h?))).collect();
    hits.sort_by(|a, b| b.1.depth.total_cmp(&a.1.depth).then(a.0.cmp(&b.0)));
    let more = hits.len().saturating_sub(WARNINGS);
    for (n, (k, h)) in hits.into_iter().take(WARNINGS).enumerate() {
        let (a, b) = (&bodies[pairs[k].0], &bodies[pairs[k].1]);
        // the one that moves cuts the one that stands
        let (a, b) = if a.mover.is_some() { (a, b) } else { (b, a) };
        let own = a.mover.map_or(a.part.name.as_str(), |i| nodes[i].0);
        let joint = m.joints.iter().find(|j| j.part == own);
        let (file, line) = joint.map_or((&scene.file, 1), |j| (&j.file, j.line));
        let rest = if n + 1 == WARNINGS && more > 0 { format!(" (and {more} more pairs)") } else { String::new() };
        let hint = "leave a gap, move the joint (at=) or make its way shorter";
        diags.push(Diag::warn(
            file,
            line,
            format!(
                "{} cuts {} by {} mm at t={}{rest} | hint: {hint}",
                a.part.name,
                b.part.name,
                mm(h.depth),
                fmt_num((h.t * 100.0).round() as f32 / 100.0)
            ),
        ));
    }
}
