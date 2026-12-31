//! `joint` lines as an AI writes them, made to work: a name that means a whole `def` or used model, all the
//! copies of a part, two doors written as one part, a hinge without axis, a point in the air, a lid that opens
//! into its box, a handle that stays behind. What was done is told in a few words.

use crate::math::{Aabb, V3, Xf, v3};
use crate::motion::{Line, Spot, Word, part_box};
use crate::scene::{Body, Op, Part, Scene};
use std::collections::HashSet;

/// Parts a name stands for that is not the name of one part: the calls of a `def`, the places of a `use`.
pub type Groups = Vec<(String, Vec<String>)>;

/// A joint that a line means for one more copy of its part.
#[derive(Clone, Copy, Debug)]
pub struct Copy {
    /// middle of the part the line was written for, and of this copy
    pub from: V3,
    pub to: V3,
    /// this copy is the mirror image (left and right)
    pub mirrored: bool,
}

fn meets(a: &Aabb, b: &Aabb) -> bool {
    (0..3).all(|k| a.min.arr()[k] <= b.max.arr()[k] && b.min.arr()[k] <= a.max.arr()[k])
}

/// Most parts one part is split into.
const MAX_SPLIT: usize = 64;

/// The lines with the names of real parts: one line per part that shall move.
pub fn prepare(scene: &mut Scene, lines: Vec<Line>, groups: &Groups, said: &mut Vec<String>) -> Vec<Line> {
    if !scene.humans.is_empty() || !scene.creatures.is_empty() {
        return lines;
    }
    let named: HashSet<String> = lines.iter().map(|l| l.part.clone()).collect();
    let mut out: Vec<Line> = Vec::new();
    for mut l in lines {
        for name in l.with.iter_mut().chain(l.to_part.iter_mut()) {
            if let Some(t) = targets(scene, groups, name).and_then(|t| t.first().cloned()) {
                *name = t;
            }
        }
        let mut all = match targets(scene, groups, &l.part) {
            Some(t) => {
                if t[0] != l.part {
                    said.push(format!("{} joint {} means {}", l.line, l.part, few(&t)));
                }
                t
            }
            // no such part: the line is told about later
            None => {
                out.push(l);
                continue;
            }
        };
        // `part wheel` in a `for`, a def called twice: the joint means every one of them
        let base = all[0].clone();
        if all.len() == 1 {
            let copies = if l.row.is_empty() { copies_of(scene, &base) } else { l.row.clone() };
            let more: Vec<String> = copies.into_iter().filter(|n| !named.contains(n)).collect();
            if !more.is_empty() {
                said.push(format!("{} joint {} also moves {}", l.line, l.part, few(&more)));
                all.extend(more);
            }
        }
        // two doors or four wheels written as one part turn each on its own
        let mut split = Vec::new();
        for name in all {
            let parts = split_part(scene, &name, &l);
            if parts.len() > 1 {
                said.push(format!("{} {name} is now {}, each moves by itself", l.line, few(&parts)));
            }
            split.extend(parts);
        }
        let centre = |n: &str| scene.parts.iter().find(|p| p.name == n).map(|p| part_box(p).center());
        let Some(first) = centre(&split[0]) else {
            out.push(l);
            continue;
        };
        // the side the line names belongs to the part on that side
        let want = match l.at {
            Some(Spot::Side(s)) => s[0] as f32,
            _ => 0.0,
        };
        let lead = if split.len() == 2 {
            let other = centre(&split[1]).unwrap_or(first);
            let side = if want == 0.0 && l.at.is_none() { -1.0 } else { want };
            usize::from(mirror_images(first, other) && (other.x - first.x) * side > 0.0)
        } else {
            0
        };
        let from = centre(&split[lead]).unwrap_or(first);
        for (k, name) in split.iter().enumerate() {
            let to = centre(name).unwrap_or(from);
            let mirrored = k != lead && mirror_images(from, to);
            let copy = (k != lead).then_some(Copy { from, to, mirrored });
            out.push(Line { part: name.clone(), copy, ..l.clone() });
        }
    }
    drop_doubles(&mut out, said);
    out
}

fn mirror_images(a: V3, b: V3) -> bool {
    let tol = (a.x - b.x).abs() * 0.02 + 1e-4;
    (a.x - b.x).abs() > 1e-3 && (a.y - b.y).abs() < tol && (a.z - b.z).abs() < tol
}

fn few(names: &[String]) -> String {
    let more = if names.len() > 4 { format!(" and {} more", names.len() - 4) } else { String::new() };
    names[..names.len().min(4)].join(" ") + &more
}

/// The parts a name means; `None`: nothing, or nobody knows which.
fn targets(scene: &Scene, groups: &Groups, name: &str) -> Option<Vec<String>> {
    let has = |n: &str| scene.parts.iter().any(|p| p.name == n);
    if has(name) {
        return Some(vec![name.to_string()]);
    }
    let low = name.to_ascii_lowercase();
    let same = |a: &str| a.eq_ignore_ascii_case(name);
    // the root of every call of a def or place of a used model
    let calls: Vec<&Vec<String>> = groups.iter().filter(|g| same(&g.0)).map(|g| &g.1).collect();
    if !calls.is_empty() {
        let roots: Vec<String> = calls
            .iter()
            .filter_map(|c| {
                c.iter().find(|n| {
                    let p = scene.parts.iter().find(|p| p.name == **n);
                    p.is_some_and(|p| p.parent.as_ref().is_none_or(|q| !c.contains(q)))
                })
            })
            .cloned()
            .collect();
        if !roots.is_empty() {
            return Some(roots);
        }
    }
    let one = |f: &dyn Fn(&str) -> bool| {
        let mut hit = scene.parts.iter().map(|p| p.name.as_str()).filter(|n| f(&n.to_ascii_lowercase()));
        match (hit.next(), hit.next()) {
            (Some(n), None) => Some(vec![n.to_string()]),
            (Some(n), Some(_)) => {
                // the copies of one part are one answer
                let first = n.to_string();
                let copies = copies_of(scene, &first);
                let all = scene.parts.iter().filter(|p| f(&p.name.to_ascii_lowercase()));
                all.clone().all(|p| p.name == first || copies.contains(&p.name)).then(|| vec![first])
            }
            _ => None,
        }
    };
    let single = low.strip_suffix('s').unwrap_or(&low).to_string();
    one(&|n| n == low)
        .or_else(|| one(&|n| n == single || n == format!("{low}s")))
        .or_else(|| one(&|n| n.ends_with(&format!("_{low}"))))
        .or_else(|| one(&|n| n.starts_with(&format!("{single}_"))))
}

/// `name_2`, `name_3` .. made by the same line of the text.
fn copies_of(scene: &Scene, name: &str) -> Vec<String> {
    let Some(p) = scene.parts.iter().find(|p| p.name == name) else { return Vec::new() };
    let number = |n: &str| {
        let r = n.strip_prefix(name).and_then(|r| r.strip_prefix('_'));
        r.is_some_and(|k| !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit()))
    };
    let mine = scene.parts.iter().filter(|q| q.line == p.line && q.file == p.file && number(&q.name));
    mine.map(|q| q.name.clone()).collect()
}

/// A part that is several separate equal things (`mirror x`, `rep`, two equal boxes apart) becomes several
/// parts, when they cannot move as one. Returns the names, one if it stays.
fn split_part(scene: &mut Scene, name: &str, l: &Line) -> Vec<String> {
    let keep = vec![name.to_string()];
    if !matches!(l.word, Word::Hinge | Word::Spin) || l.with.is_some() || l.by.is_some() {
        return keep;
    }
    let Some(i) = scene.parts.iter().position(|p| p.name == name) else { return keep };
    let p = &scene.parts[i];
    if p.of.is_some() || p.blend > 0.0 {
        return keep;
    }
    // (body, copy, box) of everything that is added
    let mut items: Vec<(usize, usize, Aabb)> = Vec::new();
    for (b, body) in p.bodies.iter().enumerate().filter(|(_, b)| b.op == Op::Add) {
        for (c, x) in body.copies.iter().enumerate() {
            items.push((b, c, body.prim.local_bounds().transform(x)));
        }
    }
    if items.len() < 2 || items.len() > 400 {
        return keep;
    }
    let near = part_box(p).size().max_elem() * 0.02;
    let mut up: Vec<usize> = (0..items.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    // `doors` made of two: they touch in the middle and are two all the same
    let near = if items.len() == 2 && opens(name) && name.ends_with('s') { -near * 0.25 } else { near };
    for a in 0..items.len() {
        for b in 0..a {
            if meets(&items[a].2.grow(near), &items[b].2) {
                let (x, y) = (root(&mut up, a), root(&mut up, b));
                up[x.max(y)] = x.min(y);
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for k in 0..items.len() {
        let r = root(&mut up, k);
        match groups.iter_mut().find(|g| g.0 == r) {
            Some(g) => g.1.push(k),
            None => groups.push((r, vec![k])),
        }
    }
    if groups.len() < 2 || groups.len() > MAX_SPLIT {
        return keep;
    }
    let boxed = |g: &[usize]| g.iter().fold(Aabb::EMPTY, |a, &k| a.union(&items[k].2));
    let boxes: Vec<Aabb> = groups.iter().map(|g| boxed(&g.1)).collect();
    let size = boxes[0].size();
    let alike = |b: &Aabb| (b.size() - size).abs().max_elem() < size.max_elem() * 0.02;
    if !boxes.iter().all(alike) || groups.iter().any(|g| g.1.len() != groups[0].1.len()) {
        return keep;
    }
    // things on one axle turn as one
    let thin = |s: V3| {
        let a = s.arr();
        (0..3).rev().min_by(|&i, &k| a[i].total_cmp(&(a[k] * 0.999))).unwrap_or(2)
    };
    let axis = match l.axis {
        Some(a) => Some(l.outer.dir(a).norm()),
        None if l.word == Word::Spin => Some([v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)][thin(size)]),
        None => None,
    };
    if let Some(a) = axis {
        let off = |b: &Aabb| {
            let d = b.center() - boxes[0].center();
            (d - a * d.dot(a)).len()
        };
        if boxes.iter().all(|b| off(b) < size.max_elem() * 0.05) {
            return keep;
        }
    }
    let whole: Part = scene.parts[i].clone();
    let taken: HashSet<String> = scene.parts.iter().map(|p| p.name.clone()).collect();
    let mut names = Vec::new();
    let mut made = Vec::new();
    let mut n = 1;
    for (g, zone) in groups.iter().zip(&boxes) {
        let name = if names.is_empty() {
            whole.name.clone()
        } else {
            loop {
                n += 1;
                let s = format!("{}_{n}", whole.name);
                if !taken.contains(&s) {
                    break s;
                }
            }
        };
        let bodies: Vec<Body> = (0..whole.bodies.len())
            .filter_map(|b| {
                let body = &whole.bodies[b];
                let copies: Vec<Xf> = if body.op == Op::Add {
                    g.1.iter().filter(|&&k| items[k].0 == b).map(|&k| body.copies[items[k].1]).collect()
                } else {
                    let local = body.prim.local_bounds();
                    body.copies.iter().filter(|c| meets(&local.transform(c), zone)).copied().collect()
                };
                (!copies.is_empty()).then(|| Body { copies, ..body.clone() })
            })
            .collect();
        names.push(name.clone());
        made.push(Part { name, bodies, pivot: None, ..whole.clone() });
    }
    scene.parts.splice(i..=i, made);
    names
}

/// Two lines for the same move of a part add up to twice the way: the later one counts.
fn drop_doubles(lines: &mut Vec<Line>, said: &mut Vec<String>) {
    let same = |a: &Line, b: &Line| {
        let axis = match (a.axis, b.axis) {
            (Some(x), Some(y)) => x.dot(y).abs() > 0.99,
            _ => true,
        };
        a.part == b.part && a.word == b.word && a.clip == b.clip && axis && a.word != Word::Link
    };
    let mut k = 0;
    while k < lines.len() {
        match lines[k + 1..].iter().find(|b| same(&lines[k], b)) {
            Some(later) => {
                said.push(format!("{} joint {} counts, not the one of line {}", later.line, later.part, lines[k].line));
                lines.remove(k);
            }
            None => k += 1,
        }
    }
}

const UNIT: [V3; 3] = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];

/// Names of things that open.
const OPENS: [&str; 9] = ["door", "lid", "flap", "hatch", "cover", "gate", "shutter", "window", "tuer"];

pub fn opens(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    OPENS.iter().any(|w| n.contains(w))
}

fn drops(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["flap", "hatch", "tailgate"].iter().any(|w| n.contains(w))
}

/// The thinnest side of a plate, if it is one.
fn plate(s: V3) -> Option<usize> {
    let a = s.arr();
    let thin = (0..3).min_by(|&i, &k| a[i].total_cmp(&a[k])).unwrap_or(2);
    (0..3).all(|k| k == thin || a[thin] * 2.5 < a[k]).then_some(thin)
}

/// The side of the box a hinge point lies on, sideways first.
fn side_of(b: &Aabb, p: V3) -> Option<(usize, f32)> {
    let (c, s) = (b.center().arr(), b.size().arr());
    let rel = |k: usize| (p.arr()[k] - c[k]) / (s[k] / 2.0).max(1e-4);
    [0, 2, 1].into_iter().filter(|&k| rel(k).abs() > 0.7).map(|k| (k, rel(k).signum())).next()
}

/// The axis of a hinge that names none: it lies along the edge the part hangs on. `side` = that edge,
/// `None` = none named. Returns the axis and the edge to take when none was named.
pub fn hinge_axis(name: &str, b: &Aabb, side: Option<[i8; 3]>, point: Option<V3>) -> (V3, Option<[i8; 3]>) {
    let s = b.size().arr();
    let named =
        side.and_then(|s| [0, 2, 1].into_iter().find(|&k| s[k] != 0)).or(point.and_then(|p| Some(side_of(b, p)?.0)));
    match named {
        // hung above or below: it swings around a level axis
        Some(1) => (if s[2] > s[0] { UNIT[2] } else { UNIT[0] }, None),
        // at a side edge: a flat lid turns around that edge, a door stands on it
        Some(a) => {
            let level = 2 - a;
            (if s[1] < 0.8 * s[level] { UNIT[level] } else { UNIT[1] }, None)
        }
        // a lid that lies flat opens at its back
        None if point.is_none() && opens(name) && plate(b.size()) == Some(1) => (UNIT[0], Some([0, 0, -1])),
        // a wide flap in a front folds down
        None if point.is_none() && drops(name) && plate(b.size()) == Some(2) && s[0] > s[1] * 1.2 => {
            (UNIT[0], Some([0, -1, 0]))
        }
        None => (UNIT[1], None),
    }
}

/// A door or lid with an axis through its thin side would turn inside its own plane.
pub fn in_plane(name: &str, b: &Aabb, axis: V3, side: Option<[i8; 3]>) -> bool {
    let thin = plate(b.size());
    let edge = side.is_some_and(|s| thin.is_some_and(|t| (0..3).any(|k| k != t && s[k] != 0)));
    opens(name) && edge && thin.is_some_and(|t| axis.arr()[t].abs() > 0.9)
}

/// Does the axis through `at` pass the box by this much or more?
pub fn misses(b: &Aabb, at: V3, axis: V3) -> f32 {
    let along = (0..3).max_by(|&i, &k| axis.arr()[i].abs().total_cmp(&axis.arr()[k].abs())).unwrap_or(1);
    let gap = |k: usize| (b.min.arr()[k] - at.arr()[k]).max(at.arr()[k] - b.max.arr()[k]).max(0.0);
    (0..3).filter(|&k| k != along).map(|k| gap(k).powi(2)).sum::<f32>().sqrt()
}

fn boxes(p: &Part) -> impl Iterator<Item = Aabb> + '_ {
    let added = p.bodies.iter().filter(|b| b.op == Op::Add);
    added.flat_map(|b| b.copies.iter().map(move |c| b.prim.local_bounds().transform(c)))
}

/// Is `p` the part `root` or does it hang on it?
fn hangs(scene: &Scene, p: &Part, root: &str) -> bool {
    let mut cur = Some(p.name.as_str());
    for _ in 0..32 {
        let Some(n) = cur else { break };
        if n == root {
            return true;
        }
        cur = scene.parts.iter().find(|q| q.name == n).and_then(|q| q.parent.as_deref());
    }
    false
}

/// Which part of the moving one is inside the standing ones after turning it by `deg`.
fn inside(moving: &[V3], still: &[Aabb], x: &Xf) -> f32 {
    let hit = moving.iter().filter(|p| {
        let q = x.apply(**p);
        still.iter().any(|b| b.dist(q) <= 0.0)
    });
    hit.count() as f32 / moving.len().max(1) as f32
}

/// Sample points of a part, and the boxes of all that stands still.
fn around(scene: &Scene, part: &str, movers: &HashSet<&str>) -> Option<(Vec<V3>, Vec<Aabb>)> {
    let me = scene.parts.iter().find(|p| p.name == part)?;
    let mut pts = Vec::new();
    for b in boxes(me).take(24) {
        for i in 0..125 {
            let f = |k: usize| (k as f32 + 0.5) / 5.0;
            let s = b.size();
            pts.push(b.min + v3(s.x * f(i % 5), s.y * f(i / 5 % 5), s.z * f(i / 25)));
        }
    }
    let unit = part_box(me).size().max_elem();
    let still = scene.parts.iter().filter(|p| !hangs(scene, p, part) && !movers.contains(p.name.as_str()));
    let still: Vec<Aabb> = still.flat_map(boxes).map(|b| b.grow(-unit * 0.01)).take(2000).collect();
    (!pts.is_empty() && !still.is_empty()).then_some((pts, still))
}

/// A lid or door that turns into what it belongs to, while the other way is free, turns the other way.
pub fn open_outward(scene: &mut Scene, first: usize, said: &mut Vec<String>) {
    let movers: HashSet<String> = scene.motion.joints.iter().map(|j| j.part.clone()).collect();
    let movers: HashSet<&str> = movers.iter().map(String::as_str).collect();
    for k in first..scene.motion.joints.len() {
        let j = &scene.motion.joints[k];
        let crate::motion::Drive::To { from, to, once } = j.drive else { continue };
        let Some(p) = scene.parts.iter().find(|p| p.name == j.part) else { continue };
        if j.slide {
            // a drawer that is pushed further in
            let n = p.name.to_ascii_lowercase();
            if (n.contains("drawer") || n.contains("tray")) && j.axis.z * (to - from) < 0.0 {
                said.push(format!("{} {} slides out to the front", j.line, j.part));
                scene.motion.joints[k].axis = -scene.motion.joints[k].axis;
            }
            continue;
        }
        let b = part_box(p);
        if !opens(&p.name) && plate(b.size()).is_none() {
            continue;
        }
        let Some((pts, still)) = around(scene, &j.part, &movers) else { continue };
        let half = (to - from) * 0.5;
        let pen = |deg: f32| inside(&pts, &still, &crate::motion::about(j.at, j.axis, deg));
        let (ahead, back) = (pen(from + half), pen(from - half));
        if ahead > 0.15 && back < ahead * 0.4 {
            said.push(format!("{} {} opens the other way, it went into the rest", j.line, j.part));
            scene.motion.joints[k].drive = crate::motion::Drive::To { from, to: from - (to - from), once };
        }
    }
}

/// `lid_bands` on `lid`, `door_glass_2` on `door_2`: named after the moving part and fixed to it.
fn dresses(name: &str, mover: &str) -> bool {
    const DRESS: [&str; 36] = [
        "band", "strap", "trim", "rim", "edge", "panel", "glass", "window", "pane", "cushion", "pad", "slat", "spoke",
        "hub", "tire", "tyre", "nail", "rivet", "stud", "screw", "bolt", "plate", "front", "face", "label", "sign",
        "logo", "text", "number", "lock", "hasp", "inlay", "stripe", "board", "plank", "lining",
    ];
    let number = |w: &str| !w.is_empty() && w.bytes().all(|c| c.is_ascii_digit());
    let base = mover.rsplit_once('_').filter(|(_, k)| number(k)).map_or(mover, |(b, _)| b);
    let rest = name.strip_prefix(base).and_then(|r| r.strip_prefix('_'));
    rest.is_some_and(|r| r.split('_').any(|w| DRESS.contains(&w.strip_suffix('s').unwrap_or(w))))
}

/// Handles, knobs and trim on a moving part go with it.
pub fn take_along(scene: &mut Scene, first: usize, said: &mut Vec<String>) {
    const SMALL: [&str; 6] = ["handle", "knob", "grip", "pull", "latch", "button"];
    let movers: Vec<(String, u32)> = scene.motion.joints[first..].iter().map(|j| (j.part.clone(), j.line)).collect();
    for i in 0..scene.parts.len() {
        let p = &scene.parts[i];
        let n = p.name.to_ascii_lowercase();
        let small = SMALL.iter().any(|w| n.contains(w));
        let trim = |m: &str| dresses(&n, &m.to_ascii_lowercase());
        let still = !small && !movers.iter().any(|m| trim(&m.0));
        if p.parent.is_some() || still || movers.iter().any(|m| m.0 == p.name) {
            continue;
        }
        let mine = part_box(p);
        let near = mine.size().max_elem() * 0.15 + 0.004;
        let on = movers.iter().filter_map(|(m, line)| {
            let q = scene.parts.iter().find(|q| q.name == *m)?;
            let big = part_box(q);
            let most = if trim(m) { 1.2 } else { 0.6 };
            let fits = (small || trim(m)) && mine.size().max_elem() < big.size().max_elem() * most;
            // lying against it, its middle over the face
            let over = (0..3).filter(|&k| (big.min.arr()[k]..=big.max.arr()[k]).contains(&mine.center().arr()[k]));
            (fits && over.count() >= 2 && boxes(q).any(|b| meets(&b.grow(near), &mine))).then_some((m, line))
        });
        let mut on = on;
        if let (Some((m, line)), None) = (on.next(), on.next()) {
            said.push(format!("{line} {} moves with {m}", p.name));
            let m = m.clone();
            scene.parts[i].parent = Some(m);
        }
    }
}

/// A seat between two frames that swing alike stands still in the air: (line, part, the two).
pub fn left_behind(scene: &Scene, first: usize) -> Vec<(u32, String, String, String)> {
    let joints = &scene.motion.joints;
    let low = scene.parts.iter().map(|p| part_box(p).min.y).fold(f32::MAX, f32::min);
    let moves = |p: &Part| joints.iter().any(|j| hangs(scene, p, &j.part));
    let mut found = Vec::new();
    for p in scene.parts.iter().take(400) {
        let mine = part_box(p);
        let near = mine.size().max_elem() * 0.01 + 0.002;
        if p.parent.is_some() || moves(p) || mine.is_empty() || mine.min.y <= low + near {
            continue;
        }
        let touches = |q: &Part| boxes(q).any(|b| boxes(p).any(|m| meets(&b.grow(near), &m)));
        if scene.parts.iter().any(|q| q.name != p.name && !moves(q) && touches(q)) {
            continue;
        }
        let on: Vec<_> = joints[first.min(joints.len())..]
            .iter()
            .filter(|j| scene.parts.iter().any(|q| q.name == j.part && touches(q)))
            .collect();
        // two that move as one: what lies on both belongs to them
        let as_one = |a: &crate::motion::Joint, b: &crate::motion::Joint| {
            let same = matches!((&a.drive, &b.drive), (crate::motion::Drive::To { to: x, .. }, crate::motion::Drive::To { to: y, .. }) if x == y);
            same && a.slide == b.slide && a.clip == b.clip && (a.axis - b.axis).len() < 1e-3
        };
        if let Some((a, b)) =
            on.iter().enumerate().find_map(|(i, a)| on[i + 1..].iter().find(|b| as_one(a, b)).map(|b| (a, b)))
        {
            found.push((a.line, p.name.clone(), a.part.clone(), b.part.clone()));
        }
    }
    found.truncate(3);
    found
}
