//! Shapes that are nearly where they belong: a slanted brace that stops short of what it shall hold, a lamp
//! head that opens back into its arm, a screen that lies inside its case. What was done is told in a few words.

use crate::math::{Aabb, V3, Xf, v3};
use crate::scene::{Op, Part, Prim, Scene};

/// More shapes than this are a scene, not a thing: left alone.
const MOST: usize = 4000;

pub fn aim(scene: &mut Scene) -> Vec<String> {
    let shapes: usize = scene.parts.iter().flat_map(|p| &p.bodies).map(|b| b.copies.len()).sum();
    if !scene.humans.is_empty() || !scene.creatures.is_empty() || shapes > MOST {
        return Vec::new();
    }
    let mut said = Vec::new();
    braces(scene, &mut said);
    shades(scene, &mut said);
    screens(scene, &mut said);
    said
}

/// One added shape in its place.
struct Solid<'a> {
    part: usize,
    body: usize,
    copy: usize,
    prim: &'a Prim,
    at: Xf,
}

fn solids(scene: &Scene) -> Vec<Solid<'_>> {
    let mut out = Vec::new();
    for (part, p) in scene.parts.iter().enumerate() {
        for (body, b) in p.bodies.iter().enumerate().filter(|(_, b)| b.op == Op::Add) {
            out.extend(b.copies.iter().enumerate().map(|(copy, at)| Solid {
                part,
                body,
                copy,
                prim: &b.prim,
                at: *at,
            }));
        }
    }
    out
}

fn column(x: &Xf, j: usize) -> V3 {
    v3(x.m[0][j], x.m[1][j], x.m[2][j])
}

impl Solid<'_> {
    /// Is the point inside, or nearer than `tol`? Boxes and rounds are exact, the rest is its box.
    fn holds(&self, p: V3, tol: f32) -> bool {
        let own = self.prim.local_bounds();
        let d = p - self.at.apply(V3::ZERO);
        // the columns are at right angles, so each gives its own coordinate
        let mut q = [0.0; 3];
        let mut slack = [0.0; 3];
        for j in 0..3 {
            let c = column(&self.at, j);
            let len = c.len().max(1e-6);
            q[j] = d.dot(c) / (len * len);
            slack[j] = tol / len;
        }
        let inside = (0..3).all(|j| q[j] >= own.min.arr()[j] - slack[j] && q[j] <= own.max.arr()[j] + slack[j]);
        let round = match *self.prim {
            Prim::Cyl { r, .. } | Prim::Tube { r, .. } => q[0].hypot(q[2]) <= r + slack[0],
            Prim::Sphere { r } => (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt() <= r + slack[0],
            _ => true,
        };
        inside && round
    }
}

/// A long thin body at a slant whose end stops short: it grows until it runs into what it points at.
fn braces(scene: &mut Scene, said: &mut Vec<String>) {
    let all = solids(scene);
    let around: Vec<Aabb> = all.iter().map(|s| s.prim.local_bounds().transform(&s.at)).collect();
    let ground = around.iter().fold(f32::MAX, |g, b| g.min(b.min.y));
    let moving = |p: usize| scene.motion.joints.iter().any(|j| j.part == scene.parts[p].name);
    let mut longer: Vec<(usize, usize, usize, Xf)> = Vec::new();
    for s in all.iter().take(MOST) {
        if !matches!(s.prim, Prim::Box { .. } | Prim::Cyl { .. } | Prim::Capsule { .. }) || moving(s.part) {
            continue;
        }
        let part = &scene.parts[s.part];
        let name = part.name.to_ascii_lowercase();
        if part.of.is_some() || part.blend > 0.0 || ["hand", "needle", "antenna"].iter().any(|w| name.contains(w)) {
            continue;
        }
        let own = s.prim.local_bounds().size().arr();
        let len = [0, 1, 2].map(|j| own[j] * column(&s.at, j).len());
        let j = (0..3).max_by(|&a, &b| len[a].total_cmp(&len[b])).unwrap_or(1);
        let thick = (0..3).filter(|&k| k != j).map(|k| len[k]).fold(0.0, f32::max);
        let u = column(&s.at, j).norm();
        // a good way off every axis
        if thick * 5.0 > len[j] || u.abs().max_elem() > 0.97 {
            continue;
        }
        let tol = thick * 0.05;
        let centre = s.at.apply(s.prim.local_bounds().center());
        // only what lies along the grown brace can hold it: a mast has hundreds of them
        let reach = u * (len[j] * 0.75);
        let mut way = Aabb::EMPTY;
        way.add(centre - reach);
        way.add(centre + reach);
        let way = way.grow(tol * 2.0);
        let near: Vec<&Solid> = all
            .iter()
            .zip(&around)
            .filter(|(o, b)| {
                (o.part, o.body, o.copy) != (s.part, s.body, s.copy)
                    && (0..3).all(|i| b.min.arr()[i] <= way.max.arr()[i] && b.max.arr()[i] >= way.min.arr()[i])
            })
            .map(|(o, _)| o)
            .collect();
        let held = |p: V3| p.y <= ground + tol || near.iter().any(|o| o.holds(p, tol));
        // how far each end is from holding on; `None`: it points at nothing
        let gap = |e: f32| {
            (0..=48).map(|i| len[j] * 0.25 * i as f32 / 48.0).find(|&t| held(centre + u * (e * (len[j] / 2.0 + t))))
        };
        let (Some(a), Some(b)) = (gap(-1.0), gap(1.0)) else { continue };
        if a.max(b) < thick * 0.1 {
            continue;
        }
        // a little further, so that they meet with a face and not with an edge
        let more = |g: f32| if g > 0.0 { g + thick * 0.5 } else { 0.0 };
        let (a, b) = (more(a), more(b));
        let grow = (len[j] + a + b) / len[j];
        let mut x = s.at;
        for row in &mut x.m {
            row[j] *= grow;
        }
        x.t = V3::ZERO;
        x.t = centre + u * ((b - a) / 2.0) - x.apply(s.prim.local_bounds().center());
        longer.push((s.part, s.body, s.copy, x));
    }
    drop(all);
    let mut told = Vec::new();
    for (p, b, c, x) in longer {
        let part = &mut scene.parts[p];
        part.bodies[b].copies[c] = x;
        let note = format!("{} {} longer, so that both ends hold on", part.bodies[b].line, part.name);
        if !told.contains(&note) {
            told.push(note);
        }
    }
    said.extend(told);
}

const SHADES: [&str; 6] = ["lamp", "shade", "head", "light", "lantern", "spot"];

/// A lamp head or shade whose wide end is on its support, and nothing at the narrow end, is turned round.
fn shades(scene: &mut Scene, said: &mut Vec<String>) {
    let mut turn: Vec<(usize, usize)> = Vec::new();
    let all = solids(scene);
    for s in &all {
        let Prim::Cone { r1, r2, h } = *s.prim else { continue };
        let name = scene.parts[s.part].name.to_ascii_lowercase();
        if !SHADES.iter().any(|w| name.contains(w)) || r1.max(r2) < r1.min(r2) * 1.5 || s.copy > 0 {
            continue;
        }
        let y = column(&s.at, 1);
        let wide = y.norm() * if r2 > r1 { 1.0 } else { -1.0 };
        // open downwards is how lamps are
        if wide.y < -0.85 {
            continue;
        }
        let centre = s.at.apply(V3::ZERO);
        let end = |e: f32| centre + wide * (e * h * y.len() * 0.55);
        let tol = r1.max(r2) * 0.08;
        let touched = |p: V3| all.iter().any(|o| o.part != s.part && o.holds(p, tol));
        if touched(end(1.0)) && !touched(end(-1.0)) {
            turn.push((s.part, s.body));
        }
    }
    drop(all);
    for (p, b) in turn {
        let part = &mut scene.parts[p];
        // the cut that hollows it turns with it
        let at = part.bodies[b].copies[0].apply(V3::ZERO);
        let reach = part.bodies[b].prim.local_bounds().size().max_elem() * 0.5;
        for (k, body) in part.bodies.iter_mut().enumerate() {
            let same = body.copies.first().is_some_and(|c| (c.apply(V3::ZERO) - at).len() < reach);
            if let Prim::Cone { r1, r2, .. } = &mut body.prim
                && (k == b || (body.op != Op::Add && same))
            {
                std::mem::swap(r1, r2);
            }
        }
        part.of = None;
        said.push(format!("{} {} turned round, it opened into its arm", part.bodies[b].line, part.name));
    }
}

const FACES: [&str; 9] = ["screen", "display", "monitor", "label", "sign", "poster", "keypad", "dial", "logo"];

/// A screen or a label that lies wholly inside its case comes out to the nearer face.
fn screens(scene: &mut Scene, said: &mut Vec<String>) {
    let boxed = |p: &Part, b: usize, c: usize| p.bodies[b].prim.local_bounds().transform(&p.bodies[b].copies[c]);
    let all = solids(scene);
    let mut out: Vec<(usize, usize, usize, V3, usize)> = Vec::new();
    for s in &all {
        let name = scene.parts[s.part].name.to_ascii_lowercase();
        if !FACES.iter().any(|w| name.contains(w)) || scene.parts[s.part].of.is_some() {
            continue;
        }
        let me = boxed(&scene.parts[s.part], s.body, s.copy);
        let size = me.size().arr();
        let k = (0..3).min_by(|&a, &b| size[a].total_cmp(&size[b])).unwrap_or(2);
        if (0..3).any(|i| i != k && size[k] * 3.0 > size[i]) {
            continue;
        }
        let cover = all.iter().find(|o| {
            let case = &scene.parts[o.part];
            let around = boxed(case, o.body, o.copy);
            let holds = |i: usize| {
                around.min.arr()[i] <= me.min.arr()[i] + 1e-3 && around.max.arr()[i] >= me.max.arr()[i] - 1e-3
            };
            // a case with a hole there shows what is in it
            let cut = case.bodies.iter().enumerate().any(|(b, body)| {
                body.op != Op::Add
                    && (0..body.copies.len()).any(|c| {
                        let hole = boxed(case, b, c);
                        (0..3).all(|i| hole.min.arr()[i] < me.max.arr()[i] && hole.max.arr()[i] > me.min.arr()[i])
                    })
            });
            o.part != s.part && matches!(o.prim, Prim::Box { .. }) && (0..3).all(holds) && !cut
        });
        let Some(o) = cover else { continue };
        let around = boxed(&scene.parts[o.part], o.body, o.copy);
        let way = if me.center().arr()[k] >= around.center().arr()[k] {
            around.max.arr()[k] + 0.001 - me.max.arr()[k]
        } else {
            around.min.arr()[k] - 0.001 - me.min.arr()[k]
        };
        if way.abs() < around.size().arr()[k] * 0.6 {
            let mut by = [0.0; 3];
            by[k] = way;
            out.push((s.part, s.body, s.copy, V3::from(by), o.part));
        }
    }
    drop(all);
    for (p, b, c, by, case) in out {
        let case = scene.parts[case].name.clone();
        let part = &mut scene.parts[p];
        part.bodies[b].copies[c].t += by;
        let cm = (by.len() * 1000.0).round() / 10.0;
        said.push(format!("{} {} {} cm out of {case}", part.bodies[b].line, part.name, crate::lang::fmt_num(cm)));
    }
}
