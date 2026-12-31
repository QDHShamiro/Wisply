//! What a look at the picture would show, said in words: pieces that hang in the air, parts nobody can
//! see, faces that flicker because two lie in one plane, and a size that is not the one the file asks
//! for. Works on the exact shapes, without a picture, so it costs the caller a line instead of an image.

use crate::diag::Diag;
use crate::lang::fmt_num;
use crate::material::resolve;
use crate::math::{Aabb, V3, Xf, v3};
use crate::pipeline::Model;
use crate::scene::{Body, MatBase, MatSpec, Op, Part, Prim, Scene};
use crate::sdf::{Leaf, leaf};
use std::collections::{HashMap, HashSet};

#[path = "settle.rs"]
mod settle;
pub use settle::{brief, settle, wrap};

/// Above this many pieces the checks are left out: a pair check of a whole city is not a quick look.
const MAX_PIECES: usize = 4000;
/// Things that hang in the air on purpose.
const AIRY: &[&str] = &[
    "air",
    "balloon",
    "beam",
    "bird",
    "bubble",
    "butterfly",
    "cloud",
    "drone",
    "drop",
    "fire",
    "flame",
    "float",
    "fly",
    "fog",
    "ghost",
    "halo",
    "hover",
    "insect",
    "leaf",
    "leaves",
    "light",
    "magic",
    "moon",
    "orbit",
    "particle",
    "petal",
    "planet",
    "rain",
    "ray",
    "smoke",
    "snow",
    "spark",
    "star",
    "steam",
    "sun",
    "ufo",
];

/// One placed shape of a part, with the cuts made into it.
struct Piece<'a> {
    part: usize,
    body: &'a Body,
    /// number of the body in its part and of the copy in its body
    no: (usize, usize),
    leaf: Leaf,
    cuts: Vec<Leaf>,
    at: &'a Xf,
    /// reach of the smooth blend of its part
    soft: f32,
}

impl Piece<'_> {
    /// A plain box that stands square: its bounds are its shape.
    fn block(&self) -> bool {
        matches!(self.body.prim, Prim::Box { .. })
            && self.cuts.is_empty()
            && self.soft == 0.0
            && self.body.subd == 0
            && crate::fit::square(self.at)
    }

    fn dist(&self, p: V3) -> f32 {
        self.cuts.iter().fold(self.leaf.dist(p), |d, c| d.max(if c.op == Op::Sub { -c.dist(p) } else { c.dist(p) }))
    }
    fn mat<'s>(&'s self, parts: &'s [Part]) -> &'s MatSpec {
        self.body.mat.as_ref().unwrap_or(&parts[self.part].mat)
    }
    /// Copies of one shape.
    fn same_line(&self, other: &Piece) -> bool {
        (self.part, self.no.0) == (other.part, other.no.0)
    }
}

/// `p` moved to where `d` is zero.
fn onto(d: &impl Fn(V3) -> f32, p: V3, h: f32) -> V3 {
    let v = d(p);
    if v <= 0.0 {
        return p;
    }
    let at = |x: f32, y: f32, z: f32| v3(x, y, z) * d(p + v3(x, y, z) * h);
    let g = at(1.0, -1.0, -1.0) + at(-1.0, -1.0, 1.0) + at(-1.0, 1.0, -1.0) + at(1.0, 1.0, 1.0);
    // halfway between two walls there is no direction, only rounding: down is the one people mean
    if g.len() < h { p + v3(0.0, -v, 0.0) } else { p - g.norm() * v }
}

/// Do two shapes come closer than `tol`? Walks from a few places to the nearer of the two in turn.
fn meet(a: &impl Fn(V3) -> f32, b: &impl Fn(V3) -> f32, zone: &Aabb, tol: f32) -> bool {
    let (c, s) = (zone.center(), zone.size());
    let h = (s.max_elem() * 1e-3).clamp(1e-5, 1e-3);
    (0..15).any(|i| {
        let corner = |k: usize| if i & k == 0 { -0.35 } else { 0.35 };
        let mut p = match i {
            0..8 => c + s.mul(v3(corner(1), corner(2), corner(4))),
            8 => c,
            _ => {
                let mut e = [0.0; 3];
                e[(i - 9) / 2] = if i % 2 == 0 { 0.49 } else { -0.49 };
                c + s.mul(V3::from(e))
            }
        };
        for _ in 0..16 {
            let (da, db) = (a(p), b(p));
            if da.max(db) <= tol * 0.5 {
                return true;
            }
            p = if da > db { onto(a, p, h) } else { onto(b, p, h) };
        }
        false
    })
}

fn both(a: &Aabb, b: &Aabb) -> Option<Aabb> {
    let c = Aabb { min: a.min.max(b.min), max: a.max.min(b.max) };
    (c.min.x <= c.max.x && c.min.y <= c.max.y && c.min.z <= c.max.z).then_some(c)
}

fn root(up: &mut [usize], mut i: usize) -> usize {
    while up[i] != i {
        up[i] = up[up[i]];
        i = up[i];
    }
    i
}

/// `3 mm`, `4.2 cm`, `1.35 m`
fn length(v: f32) -> String {
    let round = |x: f32, k: f32| fmt_num((x * k).round() / k);
    match v {
        v if v < 0.02 => format!("{} mm", round(v * 1000.0, 10.0)),
        v if v < 1.0 => format!("{} cm", round(v * 100.0, 10.0)),
        v => format!("{} m", round(v, 100.0)),
    }
}

/// A move as the three numbers of an `at`, small sideways parts left out.
fn moved(g: V3) -> String {
    let most = g.abs().max_elem();
    let one = |x: f32| if x.abs() < most * 0.05 { "0".into() } else { fmt_num((x * 1e4).round() / 1e4) };
    format!("{} {} {}", one(g.x), one(g.y), one(g.z))
}

/// All checks; the findings are warnings.
pub fn check(scene: &Scene, model: &Model, text: &str, diags: &mut Vec<Diag>) {
    size(scene, model, text, diags);
    ready(scene, model, diags);
    for (_, p) in emptied(scene, model) {
        let mut d = Diag::warn(&p.file, p.line, format!("the cuts took all of {} away", p.name));
        d.hint = "make them smaller or move them".into();
        diags.push(d);
    }
    let pieces = pieces_of(scene);
    if pieces.is_empty() {
        return;
    }
    let unit = model.bounds.size().max_elem();
    let nodes = nodes_of(model);
    floating(scene, model, &nodes, &pieces, unit, diags);
    hidden(scene, model, &nodes, &pieces, unit, diags);
    for (small, big, way) in flicker(scene, &pieces, unit, model.bounds.min.y - model.shift.y, 2) {
        let (small, big) = (&pieces[small], &pieces[big]);
        let (a, b) = (&scene.parts[small.part].name, &scene.parts[big.part].name);
        let msg = format!("{a} lies in one plane with {b} and will flicker");
        let mut d = Diag::warn(&small.body.file, small.body.line, msg);
        d.hint = format!("move it by {}", moved(way));
        diags.push(d);
    }
}

fn nodes_of(model: &Model) -> HashMap<&str, usize> {
    model.nodes.iter().enumerate().map(|(i, n)| (n.name.as_str(), i)).collect()
}

/// Parts whose own cuts took everything away.
fn emptied<'a>(scene: &'a Scene, model: &'a Model) -> impl Iterator<Item = (usize, &'a Part)> {
    let there = |i: &usize| model.corners(*i).next().is_some();
    let nodes: HashSet<&str> = (0..model.nodes.len()).filter(there).map(|i| model.nodes[i].name.as_str()).collect();
    let cut = |p: &Part| [Op::Add, Op::Sub].iter().all(|o| p.bodies.iter().any(|b| b.op == *o));
    scene.parts.iter().enumerate().filter(move |(_, p)| cut(p) && !nodes.contains(p.name.as_str()))
}

/// Every placed shape of the scene; none when there are too many for a quick look.
fn pieces_of(scene: &Scene) -> Vec<Piece<'_>> {
    let parts = &scene.parts;
    let count: usize = parts.iter().flat_map(|p| &p.bodies).filter(|b| b.op == Op::Add).map(|b| b.copies.len()).sum();
    if count > MAX_PIECES {
        return Vec::new();
    }
    let mut pieces: Vec<Piece> = Vec::with_capacity(count);
    for (pi, part) in parts.iter().enumerate() {
        let round = |b: &Body| if b.bevel > 0.0 { b.bevel } else { b.round };
        let cut = |(i, b): (usize, &'_ Body)| -> Vec<(usize, Leaf)> {
            b.copies.iter().map(|c| (i, leaf(&b.prim, round(b), c, b.op, i))).collect()
        };
        let cutters: Vec<(usize, Leaf)> =
            part.bodies.iter().enumerate().filter(|(_, b)| b.op != Op::Add).flat_map(cut).collect();
        for (bi, b) in part.bodies.iter().enumerate().filter(|(_, b)| b.op == Op::Add) {
            for (ci, at) in b.copies.iter().enumerate() {
                let mut leaf = leaf(&b.prim, round(b), at, b.op, bi);
                if let Prim::Sweep { shape, .. } = &b.prim {
                    leaf.slim(shape);
                }
                let near =
                    |c: &&(usize, Leaf)| c.0 > bi && (c.1.op == Op::Int || both(&c.1.bounds, &leaf.bounds).is_some());
                let cuts = cutters.iter().filter(near).map(|c| c.1.clone()).collect();
                pieces.push(Piece { part: pi, body: b, no: (bi, ci), leaf, cuts, at, soft: part.blend });
            }
        }
    }
    pieces
}

/// Someone who puts an animal or a person together from boxes most likely did not know that one line
/// makes it with skin, skeleton and clips.
fn ready(scene: &Scene, model: &Model, diags: &mut Vec<Diag>) {
    if !scene.humans.is_empty() || !scene.creatures.is_empty() {
        return;
    }
    let words = |s: &str| s.to_ascii_lowercase().split(['_', '-', ' ']).map(str::to_string).collect::<Vec<_>>();
    let title = words(&scene.name);
    // a figure that is meant to be made of blocks
    let toy = ["toy", "rocking", "push", "pull", "wooden", "plush", "robot", "statue", "figurine", "logo", "sign"];
    if title.iter().any(|w| toy.contains(&w.as_str())) {
        return;
    }
    // a street brings a `zebra`, and a model that was read in is no plain shape
    let drawn = |p: &Part| p.bodies.iter().any(|b| !matches!(b.prim, Prim::Mesh(_)));
    let parts: Vec<Vec<String>> =
        scene.parts.iter().map(|p| if drawn(p) { words(&p.name) } else { Vec::new() }).collect();
    let has = |of: &[&str]| parts.iter().flatten().any(|w| of.contains(&w.trim_end_matches('s')));
    if !has(&["leg", "paw", "hoof", "wing", "arm"]) {
        return;
    }
    let animal = |w: &String| crate::creature::word_of(w);
    let person = |w: &String| ["person", "human", "man", "woman", "boy", "girl"].contains(&w.as_str());
    // a dog house has legs too: it takes a head, or a part that is called like the animal
    let whole = |i: &usize| parts[*i].len() == 1 && (animal(&parts[*i][0]).is_some() || person(&parts[*i][0]));
    let own = (0..parts.len()).find(whole);
    let Some(line) = own.or_else(|| has(&["head", "snout"]).then_some(0)).map(|i| scene.parts[i].line) else { return };
    let called = || title.iter().chain(own.map(|i| &parts[i][0]));
    let s = model.bounds.size();
    let cm = |v: f32| fmt_num((v * 100.0).round() / 100.0);
    let (what, how) = if let Some(k) = called().find_map(animal) {
        // the size of the model, or of the animal when something else stands around it
        let long = if own.is_some() { String::new() } else { format!(" length={}", cm(s.x.max(s.z))) };
        (k, format!("creature {k}1 {k}{long}"))
    } else if called().any(person) {
        let tall = if own.is_some() { String::new() } else { format!(" height={}", cm(s.y)) };
        ("person", format!("human person1{tall}"))
    } else {
        return;
    };
    let mut d = Diag::warn(&scene.file, line, format!("a {what} made of plain shapes has no skeleton"));
    d.hint = format!("one line makes it with skin, bones and a walk: {how}");
    diags.push(d);
}

/// Points on the finished mesh of a part, in the coordinates of the scene.
fn mesh_points<'m>(model: &'m Model, node: usize) -> impl Iterator<Item = V3> + 'm {
    let at = model.nodes[node].pos - model.shift;
    model.corners(node).map(move |q| q + at)
}

/// Points on the edges and in the middle of the triangles of a part: a rod with both ends in something is seen between.
fn inner_points<'m>(model: &'m Model, node: usize, step: f32) -> impl Iterator<Item = V3> + 'm {
    let n = &model.nodes[node];
    let at = n.pos - model.shift;
    let xf = n.inst.map(|c| c.xf);
    model.source_prims(node).iter().flat_map(move |p| {
        p.mesh.idx.chunks_exact(3).flat_map(move |t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| {
                let q = p.mesh.pos[i as usize];
                xf.map_or(q, |x| x.apply(q)) + at
            });
            let edge = move |a: V3, b: V3| {
                let k = (((b - a).len() / step).ceil() as usize).clamp(2, 12);
                (1..k).map(move |i| a + (b - a) * (i as f32 / k as f32))
            };
            edge(a, b).chain(edge(b, c)).chain(edge(c, a)).chain([(a + b + c) * (1.0 / 3.0)])
        })
    })
}

/// Pieces that hold together and touch nothing that stands on the ground.
struct Loose {
    gap: f32,
    way: V3,
    /// the piece it misses; `None` = the ground
    to: Option<usize>,
    /// the way to a piece on the other side, when it hangs between two
    other: Option<V3>,
    group: Vec<usize>,
    /// the biggest piece of the group
    main: usize,
    /// so many parts
    names: usize,
}

fn floating(
    scene: &Scene,
    model: &Model,
    nodes: &HashMap<&str, usize>,
    pieces: &[Piece],
    unit: f32,
    diags: &mut Vec<Diag>,
) {
    let parts = &scene.parts;
    let mut edged = Vec::new();
    let mut found = loose(scene, model, nodes, pieces, unit, &mut edged);
    // two boxes that meet in a line or a corner look joined and are not
    let mut told = HashSet::new();
    edged.retain(|&(a, b)| told.insert((pieces[a].body.line, pieces[b].body.line)));
    for &(a, b) in edged.iter().take(3) {
        let (x, y) = (&pieces[a].leaf.bounds, &pieces[b].leaf.bounds);
        // into the other one, along the two directions in which they only meet
        let deep = |i: usize| {
            if x.max[i].min(y.max[i]) - x.min[i].max(y.min[i]) > touch(unit) {
                return 0.0;
            }
            let least = (x.max[i] - x.min[i]).min(y.max[i] - y.min[i]) * 0.25;
            if x.min[i] + x.max[i] < y.min[i] + y.max[i] { -least } else { least }
        };
        let body = pieces[a].body;
        let name = |i: usize| parts[pieces[i].part].name.as_str();
        let other = if pieces[a].part == pieces[b].part { "the rest" } else { name(b) };
        let mut d = Diag::warn(&body.file, body.line, format!("{} holds on {other} only along an edge", name(a)));
        d.hint = format!("move it by {}", moved(V3 { x: deep(0), y: deep(1), z: deep(2) }));
        diags.push(d);
    }
    // copies of one line are one mistake
    let mut lines = HashSet::new();
    found.retain(|f| lines.insert(pieces[f.main].body.line));
    let all = found.len();
    // and so are parts of one name that miss the same thing by the same way
    let mut same = HashSet::new();
    found.retain(|f| {
        let to = f.to.map(|j| pieces[j].part);
        same.insert((pieces[f.main].part, to, (f.gap / unit * 1e3).round() as i64))
    });
    found.truncate(3);
    let more = all - found.len();
    for f in found {
        let (p, body) = (&parts[pieces[f.main].part], pieces[f.main].body);
        let what = if f.names > 1 { format!("{} and {} more", p.name, f.names - 1) } else { p.name.clone() };
        if f.to.is_some_and(|j| pieces[f.main].same_line(&pieces[j])) {
            let mut d = Diag::warn(&body.file, body.line, format!("{what}: copies hang free, {} apart", length(f.gap)));
            d.hint = "put a bar under or behind all of them".into();
            diags.push(d);
            continue;
        }
        let to = f.to.map_or("the ground", |j| parts[pieces[j].part].name.as_str());
        // the loose piece and what it misses can be one part
        let same = f.names == 1 && to == p.name;
        let (what, to) = if same { (format!("a piece of {what}"), "the rest") } else { (what, to) };
        let mut d = Diag::warn(&body.file, body.line, format!("{what} floats {} off {to}", length(f.gap)));
        d.hint = format!("move it by {}", moved(f.way));
        if more > 0 && diags.iter().all(|d| !d.msg.ends_with("float too")) {
            d.msg += &format!("; {more} more float too");
        }
        diags.push(d);
    }
}

/// Boxes that share no more than an edge or a corner.
fn line_only(a: &Aabb, b: &Aabb, tol: f32) -> bool {
    (0..3).filter(|&i| a.max[i].min(b.max[i]) - a.min[i].max(b.min[i]) <= tol).count() >= 2
}

fn touch(unit: f32) -> f32 {
    (unit * 0.002).clamp(0.0002, 0.01)
}

/// The loose groups, the smallest gap first.
fn loose(
    scene: &Scene,
    model: &Model,
    nodes: &HashMap<&str, usize>,
    pieces: &[Piece],
    unit: f32,
    edged: &mut Vec<(usize, usize)>,
) -> Vec<Loose> {
    let parts = &scene.parts;
    let tol = touch(unit);
    let ground = model.bounds.min.y - model.shift.y;
    // read meshes and subdivided cages are only roughly known: they hold whatever is at their box
    let rough = |p: &Piece| matches!(p.body.prim, Prim::Mesh(_)) || p.body.subd > 0 || p.body.taper > 1.0;
    let mut moving: HashSet<&str> = scene.motion.joints.iter().map(|j| j.part.as_str()).collect();
    // what hangs on a moving part moves too; a parent stands before its children
    for p in parts {
        if p.parent.as_deref().is_some_and(|q| moving.contains(q)) {
            moving.insert(&p.name);
        }
    }
    let n = pieces.len();
    let mut up: Vec<usize> = (0..=n).collect(); // the last one is the ground
    // a lake, a river or a flood lies where the water is, and a boat stands on it
    for (i, p) in pieces.iter().enumerate() {
        let wet = matches!(&p.mat(parts).base, MatBase::Preset { name, .. } if name == "water");
        if wet && matches!(p.body.prim, Prim::Mesh(_)) {
            up[i] = n;
        }
    }
    // The finished mesh says what stands: its lowest corners belong to the nearest piece, however far a blend or
    // a rough surface moved them away from it.
    let mut from = 0;
    while from < n {
        let to = (from..n).find(|&i| pieces[i].part != pieces[from].part).unwrap_or(n);
        if let Some(&node) = nodes.get(parts[pieces[from].part].name.as_str()) {
            for q in mesh_points(model, node).filter(|q| q.y <= ground + tol) {
                if up[from..to].iter().all(|&u| u == n) {
                    break;
                }
                let mut best = (f32::MAX, from);
                for (i, p) in pieces.iter().enumerate().take(to).skip(from) {
                    let far = p.leaf.bounds.dist(q);
                    if far > best.0.max(tol) {
                        continue;
                    }
                    let d = p.dist(q);
                    if d <= tol {
                        up[i] = n;
                    }
                    if d < best.0 {
                        best = (d, i);
                    }
                }
                up[best.1] = n;
            }
        }
        from = to;
    }
    let mut order: Vec<usize> = (0..n).collect();
    let left = |i: usize| pieces[i].leaf.bounds.min.x;
    order.sort_by(|a, b| left(*a).total_cmp(&left(*b)));
    let reach = pieces.iter().map(|p| p.soft).fold(0.0, f32::max) + tol;
    for (k, &i) in order.iter().enumerate() {
        let a = &pieces[i];
        for &j in &order[k + 1..] {
            let b = &pieces[j];
            if b.leaf.bounds.min.x > a.leaf.bounds.max.x + reach {
                break;
            }
            let near = tol + if a.part == b.part { a.soft } else { a.soft.max(b.soft) * 0.25 };
            let Some(zone) = both(&a.leaf.bounds.grow(near * 0.5), &b.leaf.bounds.grow(near * 0.5)) else { continue };
            let (x, y) = (root(&mut up, i), root(&mut up, j));
            if x != y && (rough(a) || rough(b) || meet(&|q| a.dist(q), &|q| b.dist(q), &zone, near)) {
                if a.block() && b.block() && line_only(&a.leaf.bounds, &b.leaf.bounds, tol) {
                    edged.push((i, j));
                    continue;
                }
                up[x.min(y)] = x.max(y); // the ground is the highest number and stays the root
            }
        }
    }
    // an edge that something else holds as well is no fault; else it counts as contact and is told
    edged.retain_mut(|e| {
        let (x, y) = (root(&mut up, e.0), root(&mut up, e.1));
        if x == y {
            return false;
        }
        // the one that hangs on it comes first
        if x == n {
            *e = (e.1, e.0);
        }
        up[x.min(y)] = x.max(y);
        true
    });
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut of: HashMap<usize, usize> = HashMap::new();
    for i in 0..n {
        let r = root(&mut up, i);
        if r != n {
            let g = *of.entry(r).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[g].push(i);
        }
    }
    let airy = |i: usize| {
        let name = &parts[pieces[i].part].name.to_ascii_lowercase();
        moving.contains(parts[pieces[i].part].name.as_str())
            || name.split('_').any(|w| AIRY.contains(&w) || AIRY.contains(&w.trim_end_matches('s')))
            || pieces[i].mat(parts).emit.is_some_and(|e| e > 0.0)
    };
    // people and animals are not made of pieces: things in their hands are held
    let held: Vec<V3> = model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, m)| m.skin.is_some() || !parts.iter().any(|p| p.name == m.name))
        .flat_map(|(i, _)| mesh_points(model, i).step_by(7))
        .collect();
    // a wing that hangs in the air by itself holds nothing
    let loose: HashSet<usize> = groups.iter().filter(|g| g.iter().all(|&i| airy(i))).flatten().copied().collect();
    let mut found: Vec<Loose> = Vec::new();
    // many loose pieces are a swarm or an explosion, nobody forgot them
    if groups.len() > 40 {
        return found;
    }
    for g in &groups {
        if g.iter().all(|&i| airy(i)) {
            continue;
        }
        let own = |q: V3| g.iter().map(|&i| pieces[i].dist(q)).fold(f32::MAX, f32::min);
        if held.iter().any(|q| own(*q) < 0.01 + tol) {
            continue;
        }
        let mut bounds = Aabb::EMPTY;
        g.iter().for_each(|&i| bounds = bounds.union(&pieces[i].leaf.bounds));
        // what is really there after all cuts
        let skin = tol + g.iter().map(|&i| pieces[i].soft).fold(0.0, f32::max) * 0.25;
        let names: HashSet<usize> = g.iter().map(|&i| pieces[i].part).collect();
        let mut names: Vec<usize> = names.into_iter().collect();
        names.sort_unstable();
        let mut pts: Vec<V3> = names
            .iter()
            .filter_map(|p| nodes.get(parts[*p].name.as_str()))
            .flat_map(|k| mesh_points(model, *k))
            .filter(|q| bounds.dist(*q) <= skin && own(*q) < skin)
            .collect();
        if pts.is_empty() {
            continue;
        }
        let step = pts.len().div_ceil(600);
        pts = pts.into_iter().step_by(step).collect();
        let inside: HashSet<usize> = g.iter().copied().collect();
        let mut near: Vec<(f32, V3, usize)> = Vec::new();
        for (j, o) in pieces.iter().enumerate().filter(|(j, _)| !inside.contains(j) && !loose.contains(j)) {
            let far = near.last().filter(|_| near.len() == 4).map_or(f32::MAX, |l| l.0);
            if both(&o.leaf.bounds.grow(far.min(1e6)), &bounds).is_none() {
                continue;
            }
            let best = pts
                .iter()
                .filter(|q| o.leaf.bounds.dist(**q) < far)
                .map(|q| (o.dist(*q), *q))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((d, q)) = best.filter(|b| b.0 < far) {
                near.push((d, q, j));
                near.sort_by(|a, b| a.0.total_cmp(&b.0));
                near.truncate(4);
            }
        }
        let low = pts.iter().copied().min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_default();
        let mut best = (low.y - ground, v3(0.0, ground - low.y, 0.0), None);
        let mut ways: Vec<V3> = Vec::new();
        // a pipe is only known as a chain of balls: the points of its mesh say where it ends
        let pipe = g.iter().any(|&i| matches!(pieces[i].body.prim, Prim::Sweep { .. }));
        for (_, from, j) in near {
            let (mut p, h) = (from, (unit * 1e-4).max(1e-5));
            let mut q = onto(&|x| pieces[j].dist(x), p, h);
            for _ in 0..if pipe { 0 } else { 24 } {
                p = onto(&own, q, h);
                q = onto(&|x| pieces[j].dist(x), p, h);
            }
            let gap = (q - p).len();
            ways.push(q - p);
            if gap < best.0 {
                best = (gap, q - p, Some(j));
            }
        }
        if best.0 > tol {
            let big = |i: &usize| (pieces[*i].leaf.bounds.size().len() * 1e6) as u64;
            let main = g.iter().copied().max_by_key(big).unwrap_or(g[0]);
            let across = |w: &&V3| w.norm().dot(best.1.norm()) < -0.5;
            let other = ways.iter().filter(across).copied().min_by(|a, b| a.len().total_cmp(&b.len()));
            found.push(Loose {
                gap: best.0,
                way: best.1,
                to: best.2,
                other,
                group: g.clone(),
                main,
                names: names.len(),
            });
        }
    }
    found.sort_by(|a, b| a.gap.total_cmp(&b.gap));
    found
}

/// Parts and letters that lie completely inside something solid.
fn hidden(
    scene: &Scene,
    model: &Model,
    nodes: &HashMap<&str, usize>,
    pieces: &[Piece],
    unit: f32,
    diags: &mut Vec<Diag>,
) {
    let parts = &scene.parts;
    let eps = (unit * 1e-4).max(1e-5);
    let mut clear: HashMap<String, bool> = HashMap::new();
    let mut solid: Vec<&Piece> = Vec::new();
    for p in pieces {
        let spec = p.mat(parts);
        let see = *clear.entry(spec.key()).or_insert_with(|| resolve(spec).base[3] < 0.999);
        let exact = matches!(p.body.prim, Prim::Mesh(_) | Prim::Sweep { .. }) || p.body.subd > 0 || p.body.taper != 1.0;
        if !see && !exact {
            solid.push(p);
        }
    }
    let covers = |own: usize, q: V3| {
        solid.iter().find(|s| s.part != own && s.leaf.bounds.dist(q) <= 0.0 && s.dist(q) < -eps).map(|s| s.part)
    };
    let mut told = 0;
    for (pi, part) in parts.iter().enumerate() {
        let Some(&node) = nodes.get(part.name.as_str()) else { continue };
        let mut by = None;
        let all = mesh_points(model, node).all(|q| {
            by = covers(pi, q);
            by.is_some()
        }) && inner_points(model, node, unit * 0.02).all(|q| covers(pi, q).is_some());
        if let (true, Some(b)) = (all, by) {
            let msg = format!("{} is hidden inside {}", part.name, parts[b].name);
            let mut d = Diag::warn(&part.file, part.line, msg);
            d.hint = "move it out, cut a hole or leave it away".into();
            diags.push(d);
            told += 1;
        }
        if told == 2 {
            return;
        }
    }
    for (a, s, depth, way) in sunk(parts, pieces, &solid, eps).into_iter().take(2) {
        let (a, s) = (&pieces[a], &parts[s].name);
        let msg = format!("{} is sunk {} deep in {s}", parts[a.part].name, length(depth));
        let mut d = Diag::warn(&a.body.file, a.body.line, msg);
        d.hint = format!("move it by {}", moved(way));
        diags.push(d);
    }
}

/// Letters and flat signs sunk into the face they should stand on: the piece, the part it is in, how deep
/// and the way out. One for each line.
fn sunk(parts: &[Part], pieces: &[Piece], solid: &[&Piece], eps: f32) -> Vec<(usize, usize, f32, V3)> {
    let (mut lines, mut out) = (HashSet::new(), Vec::new());
    for (i, a) in pieces.iter().enumerate() {
        let Prim::Ext { h, .. } = &a.body.prim else { continue };
        if lines.contains(&a.body.line) {
            continue;
        }
        let box8 = a.body.prim.local_bounds();
        let corner = |i: usize| {
            let k = |b: usize, lo: f32, hi: f32| if i & b == 0 { lo } else { hi };
            v3(k(1, box8.min.x, box8.max.x), k(2, box8.min.y, box8.max.y), k(4, box8.min.z, box8.max.z))
        };
        let own = a.mat(parts).key();
        let by = solid.iter().find(|s| {
            s.mat(parts).key() != own
                && (0..8).all(|i| s.dist(a.at.apply(corner(i))) < -eps)
                && s.body.line != a.body.line
        });
        if let Some(s) = by {
            lines.insert(a.body.line);
            // out through the nearer of its two faces
            let depth = |z: f32| -s.dist(a.at.apply(v3(0.0, 0.0, z)));
            let (z, side) = if depth(h / 2.0) <= depth(-h / 2.0) { (h / 2.0, 1.0) } else { (-h / 2.0, -1.0) };
            let n = a.at.dir(v3(0.0, 0.0, side)).norm();
            out.push((i, s.part, depth(z), n * (depth(z) + a.at.dir(v3(0.0, 0.0, *h)).len() * 0.5)));
        }
    }
    out
}

/// The flat faces of a shape: middle, the two half sides and the normal, in its own coordinates.
fn faces(prim: &Prim) -> Vec<[V3; 4]> {
    let b = prim.local_bounds();
    let (c, s) = (b.center(), b.size() * 0.5);
    let axes: &[usize] = match prim {
        Prim::Box { .. } | Prim::Plane { .. } => &[0, 1, 2],
        Prim::Ext { .. } => &[2],
        Prim::Cyl { .. } | Prim::Cone { .. } | Prim::Tube { .. } => &[1],
        _ => &[],
    };
    let unit = |k: usize, v: f32| {
        let mut e = [0.0; 3];
        e[k] = v;
        V3::from(e)
    };
    axes.iter()
        .flat_map(|&k| {
            let (u, w) = ((k + 1) % 3, (k + 2) % 3);
            [1.0, -1.0].map(|f| [c + unit(k, s[k] * f), unit(u, s[u]), unit(w, s[w]), unit(k, f)])
        })
        .collect()
}

/// Two materials in one plane: which one is drawn changes from point to point.
/// The smaller piece, the bigger one and the way that parts them; `most` pairs of parts, 0 = every piece.
fn flicker(scene: &Scene, pieces: &[Piece], unit: f32, ground: f32, most: usize) -> Vec<(usize, usize, V3)> {
    let parts = &scene.parts;
    let eps = (unit * 2e-5).max(2e-6);
    let over = (unit * 1e-3).max(5e-5);
    struct Face {
        piece: usize,
        mid: V3,
        u: V3,
        w: V3,
        n: V3,
        at: f32,
    }
    let mut all: Vec<Face> = Vec::new();
    for (i, p) in pieces.iter().enumerate().filter(|(_, p)| p.body.subd == 0 && p.body.taper == 1.0) {
        for [m, u, w, n] in faces(&p.body.prim) {
            let (mid, n) = (p.at.apply(m), p.at.normal(n));
            // nobody sees what everything stands on
            if n.y < -0.999 && mid.y <= ground + over {
                continue;
            }
            all.push(Face { piece: i, mid, u: p.at.dir(u), w: p.at.dir(w), n, at: mid.dot(n) });
        }
    }
    // faces of one plane lie next to each other when sorted by their direction and place
    let key = |f: &Face| f.n.x * 0.37 + f.n.y * 0.61 + f.n.z * 0.83;
    all.sort_by(|a, b| a.at.total_cmp(&b.at).then(key(a).total_cmp(&key(b))));
    let mut told: HashSet<(usize, usize, i8)> = HashSet::new();
    let mut out = Vec::new();
    for (k, a) in all.iter().enumerate() {
        for b in all[k + 1..].iter().take_while(|b| b.at - a.at <= eps) {
            let (pa, pb) = (&pieces[a.piece], &pieces[b.piece]);
            let pair = if most > 0 {
                (pa.part.min(pb.part), pa.part.max(pb.part), 0)
            } else {
                // both sides of a door in a wall as thick as it is
                let side = (0..3).max_by(|&i, &j| a.n[i].abs().total_cmp(&a.n[j].abs())).unwrap_or(0);
                (
                    a.piece.min(b.piece),
                    a.piece.max(b.piece),
                    if a.n[side] < 0.0 { -1 - side as i8 } else { 1 + side as i8 },
                )
            };
            if a.piece == b.piece
                || a.n.dot(b.n) < 0.999_99
                || told.contains(&pair)
                || both(&pa.leaf.bounds.grow(eps), &pb.leaf.bounds.grow(eps)).is_none()
                || pa.mat(parts).key() == pb.mat(parts).key()
            {
                continue;
            }
            // points of the smaller face that lie on both and that nothing covers
            let area = |f: &Face| f.u.len() * f.w.len();
            let s = if area(a) < area(b) { a } else { b };
            let grid = |i: usize| (i as f32 - 3.0) * 0.32;
            let seen = (0..49)
                .map(|i| s.mid + s.u * grid(i % 7) + s.w * grid(i / 7))
                .filter(|q| pa.dist(*q).abs() < eps && pb.dist(*q).abs() < eps)
                .filter(|q| {
                    let out = *q + s.n * over;
                    !pieces.iter().any(|p| p.leaf.bounds.dist(out) <= 0.0 && p.dist(out) < 0.0)
                })
                .take(3)
                .count();
            if seen == 3 {
                told.insert(pair);
                let (small, big) = if std::ptr::eq(s, a) { (a, b) } else { (b, a) };
                out.push((small.piece, big.piece, s.n * over));
                if out.len() == most {
                    return out;
                }
            }
        }
    }
    out
}

/// `# 0.5 w x 0.45 h x 0.45 d` near the top of the file against the finished model.
fn size(scene: &Scene, model: &Model, text: &str, diags: &mut Vec<Diag>) {
    let Some((line, want)) = asked_in(text) else { return };
    let got = model.bounds.size().arr();
    let miss = |want: &[Option<f32>; 3]| (0..3).filter(|&k| is_off(want, &got, k)).count();
    let Some(want) = want.into_iter().min_by_key(miss) else { return };
    let off = |k: usize| is_off(&want, &got, k);
    if (0..3).any(off) {
        let r = |v: f32| fmt_num((v * 1000.0).round() / 1000.0);
        let show = |k: usize| format!("{} {} instead of {}", ["w", "h", "d"][k], r(got[k]), r(want[k].unwrap_or(0.0)));
        let list: Vec<String> = (0..3).filter(|&k| off(k)).map(show).collect();
        // a little beside a size that was only roughly meant is no reason for another round
        let near = (0..3).all(|k| want[k].is_none_or(|w| (got[k] - w).abs() <= w * 0.06));
        let mut d = Diag::warn(&scene.file, line as u32 + 1, format!("size: {}", list.join(", ")));
        if near {
            d.hint = "fine if the size was only meant roughly".into();
        } else {
            let boxes: Vec<(&str, Aabb)> = scene
                .parts
                .iter()
                .map(|p| (p.name.as_str(), crate::motion::part_box(p)))
                .filter(|b| !b.1.is_empty())
                .collect();
            let ends = |k: usize| {
                let lo = boxes.iter().min_by(|a, b| a.1.min.arr()[k].total_cmp(&b.1.min.arr()[k]))?;
                let hi = boxes.iter().max_by(|a, b| a.1.max.arr()[k].total_cmp(&b.1.max.arr()[k]))?;
                let (a, z) = (r(lo.1.min.arr()[k]), r(hi.1.max.arr()[k]));
                Some(format!("{} goes from {a} ({}) to {z} ({})", ["x", "y", "z"][k], lo.0, hi.0))
            };
            let why: Vec<String> = (0..3).filter(|&k| off(k)).filter_map(ends).collect();
            if !why.is_empty() {
                d.hint = format!("{}: change these", why.join(", "));
            }
        }
        diags.push(d);
    }
}

pub(crate) fn is_off(want: &[Option<f32>; 3], got: &[f32; 3], k: usize) -> bool {
    want[k].is_some_and(|w| (got[k] - w).abs() > (w * 0.03).max(0.002))
}

/// The size comment near the top of the file: its line and the sizes that would be right.
pub(crate) fn asked_in(text: &str) -> Option<(usize, Vec<[Option<f32>; 3]>)> {
    text.lines().take(8).enumerate().find_map(|(i, l)| asked(l).map(|w| (i, w)))
}

/// `box W D t` instead of `box W t D` happens easily. When the model misses the size its comment asks for and
/// there is exactly one group of equal boxes that brings all three sizes right with two of its values swapped,
/// they are swapped. Returns what was done.
pub fn swap_boxes(scene: &mut Scene, text: &str) -> Option<String> {
    let bodies = || scene.parts.iter().flat_map(|p| &p.bodies);
    if !scene.humans.is_empty() || !scene.creatures.is_empty() || bodies().any(|b| matches!(b.prim, Prim::Mesh(_))) {
        return None;
    }
    let (line, want) = asked_in(text)?;
    if want.iter().any(|w| w.contains(&None)) {
        return None;
    }
    // the values i and j of every box that has just these two there
    let swapped = |b: &Body, s: &Swap| -> Option<Prim> {
        let Prim::Box { w, h, d } = b.prim else { return None };
        let mut v = [w, h, d];
        (v[s.i] == s.a && v[s.j] == s.b).then(|| {
            v.swap(s.i, s.j);
            Prim::Box { w: v[0], h: v[1], d: v[2] }
        })
    };
    let fits = |s: Option<&Swap>| {
        let mut all = Aabb::EMPTY;
        for b in bodies().filter(|b| b.op == Op::Add) {
            let own = s.and_then(|s| swapped(b, s)).unwrap_or_else(|| b.prim.clone()).local_bounds();
            all = b.copies.iter().fold(all, |a, c| a.union(&own.transform(c)));
        }
        let got = all.size().arr();
        want.iter().any(|w| (0..3).all(|k| !is_off(w, &got, k)))
    };
    if fits(None) {
        return None;
    }
    let mut ways: Vec<Swap> = Vec::new();
    for b in bodies() {
        let Prim::Box { w, h, d } = b.prim else { continue };
        let v = [w, h, d];
        for (i, j) in [(1, 2), (0, 1), (0, 2)] {
            let s = Swap { i, j, a: v[i], b: v[j] };
            if v[i] != v[j] && !ways.contains(&s) {
                ways.push(s);
            }
        }
    }
    if ways.len() > 300 {
        return None;
    }
    let mut good = ways.iter().filter(|s| fits(Some(s)));
    let (Some(s), None) = (good.next(), good.next()) else { return None };
    let mut lines: Vec<String> = Vec::new();
    for b in scene.parts.iter_mut().flat_map(|p| &mut p.bodies) {
        if let Some(p) = swapped(b, s) {
            b.prim = p;
            let l = b.line.to_string();
            if !lines.contains(&l) {
                lines.push(l);
            }
        }
    }
    let name = |k: usize| ["w", "h", "d"][k];
    let (i, j) = (name(s.i), name(s.j));
    Some(format!(
        "box in line {}: {i} and {j} swapped, so that the size of line {} is right",
        lines.join(", "),
        line + 1
    ))
}

/// Two values of a box, by place and size.
#[derive(PartialEq)]
struct Swap {
    i: usize,
    j: usize,
    a: f32,
    b: f32,
}

/// The size a comment asks for, in metres: width, height, depth. `long` may be the width or the depth, so
/// there can be two answers.
fn asked(line: &str) -> Option<Vec<[Option<f32>; 3]>> {
    let line = line.split_once('#')?.1;
    let mut out = [None; 3];
    let mut long = None;
    let mut last: Option<f32> = None;
    // `0.5w`, `45 cm h` and `0.45 (w)` read like `0.5 w`
    let mut words: Vec<String> = vec![String::new()];
    for c in line.chars() {
        let digit = c.is_ascii_digit() || c == '.';
        let word = words.last().and_then(|w| w.chars().next()).map(|f| f.is_ascii_digit() || f == '.');
        if (!digit && !c.is_alphabetic()) || word.is_some_and(|w| w != digit) {
            words.push(String::new());
        }
        if (digit || c.is_alphabetic())
            && let Some(w) = words.last_mut()
        {
            w.push(c.to_ascii_lowercase());
        }
    }
    for w in words.iter().filter(|w| !w.is_empty()) {
        if let Ok(v) = w.parse::<f32>() {
            last = Some(v);
            continue;
        }
        match (w.as_str(), last) {
            ("mm", Some(v)) => last = Some(v / 1000.0),
            ("cm", Some(v)) => last = Some(v / 100.0),
            ("m", _) => {}
            ("w" | "wide" | "width", Some(v)) => out[0] = out[0].or(Some(v)),
            ("h" | "high" | "height" | "tall", Some(v)) => out[1] = out[1].or(Some(v)),
            ("d" | "deep" | "depth", Some(v)) => out[2] = out[2].or(Some(v)),
            ("long" | "length", Some(v)) => long = long.or(Some(v)),
            _ => last = None,
        }
        if !matches!(w.as_str(), "mm" | "cm" | "m") {
            last = None;
        }
    }
    let [w, h, d] = out;
    let both = match (long, w, d) {
        (None, ..) | (_, Some(_), Some(_)) => vec![out],
        (l, a, b) => vec![[l, h, a.or(b)], [a.or(b), h, l]],
    };
    (both[0].iter().flatten().count() >= 2).then_some(both)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faults(src: &str) -> Vec<String> {
        let parsed = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(parsed.diags.is_empty(), "{:?}", parsed.diags);
        let model = crate::pipeline::mesh_scene(&parsed.scene, &mut Vec::new());
        let mut d = Vec::new();
        check(&parsed.scene, &model, src, &mut d);
        d.iter().map(|d| d.to_string()).collect()
    }

    #[test]
    fn long_may_run_along_x_or_z() {
        let of = |l: &str| asked(l).map(|v| v.into_iter().map(|w| w.map(|x| x.unwrap_or(0.0))).collect::<Vec<_>>());
        assert_eq!(of("# 12 m long (x), 4 m wide (z), 5 m high"), Some(vec![[12.0, 5.0, 4.0], [4.0, 5.0, 12.0]]));
        assert_eq!(of("# 0.5 w x 45 cm h x 450 mm d"), Some(vec![[0.5, 0.45, 0.45]]));
        assert_eq!(of("# 2 long"), None);
        let bar = |l: &str| faults(&format!("# 2 long x 0.1 h x 0.3 wide\npart a\n  box {l}\n"));
        assert_eq!((bar("2 0.1 0.3").len(), bar("0.3 0.1 2").len()), (0, 0));
        assert_eq!(
            bar("2.2 0.1 0.3"),
            ["t.forge:1: warn size: w 2.2 instead of 2 | hint: x goes from -1.1 (a) to 1.1 (a): change these"]
        );
    }

    #[test]
    fn swapped_values_of_boards_are_put_right() {
        let fix = |src: &str| {
            let mut s = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false).scene;
            let said = swap_boxes(&mut s, src);
            (said, s.parts[0].bodies.iter().map(|b| b.prim.clone()).collect::<Vec<_>>())
        };
        // top, bottom and shelves are written `w d t`
        let shelf = |b: &str| {
            format!(
                "# shelf 0.8 w x 1.8 h x 0.3 d\npart body\n  box 0.02 1.8 0.3 at 0.39 0.9 0 mirror x\n  \
                 box {b} at 0 0.01 0\n  box {b} at 0 1.79 0\n  box {b} at 0 0.4 0 rep 4 0 0.3 0\n"
            )
        };
        let (said, now) = fix(&shelf("0.76 0.3 0.02"));
        assert_eq!(said.as_deref(), Some("box in line 4, 5, 6: h and d swapped, so that the size of line 1 is right"));
        assert_eq!(now[1], Prim::Box { w: 0.76, h: 0.02, d: 0.3 });
        assert_eq!(now[0], Prim::Box { w: 0.02, h: 1.8, d: 0.3 });
        // right already, or two ways to get there: nothing is touched
        assert_eq!(fix(&shelf("0.76 0.02 0.3")).0, None);
        assert_eq!(fix("# 1 w x 2 h x 3 d\npart a\n  box 1 2 3\n  box 2 1 0.9\n").0, None);
    }

    #[test]
    fn a_gap_is_told_with_its_size_and_the_way_back() {
        let table = "part top mat=oak\n  box 1 0.04 0.6 at 0 0.72 0\npart legs mat=oak\n  cyl 0.03 0.7 at 0.4 0.35 0.2 mirror xz\n";
        assert_eq!(faults(table), Vec::<String>::new());
        let f = faults(&format!("{table}part cup mat=porcelain\n  cyl 0.04 0.1 at 0.1 0.805 0\n"));
        assert_eq!(f, ["t.forge:6: warn cup floats 15 mm off top | hint: move it by 0 -0.015 0"]);
        // a ball beside a post, both curved: 0.3 - 0.1 - 0.05
        let f = faults("part post\n  cyl 0.1 1 at 0 0.5 0\npart ball\n  sphere 0.05 at 0.3 0.5 0\n");
        assert_eq!(f, ["t.forge:4: warn ball floats 15 cm off post | hint: move it by -0.15 0 0"]);
    }

    #[test]
    fn an_animal_of_boxes_hears_about_the_ready_one() {
        let dog = "model shepherd_dog\npart torso mat=oak\n  box 0.2 0.3 0.9 at 0 0.45 0\npart head mat=oak\n  box 0.14 0.2 0.2 at 0 0.6 0.5\npart legs mat=oak\n  box 0.06 0.4 0.06 at 0.07 0.2 0.3 mirror xz\n";
        assert_eq!(
            faults(dog),
            [
                "t.forge:2: warn a dog made of plain shapes has no skeleton | hint: one line makes it with skin, bones and a walk: creature dog1 dog length=1.05"
            ]
        );
        assert_eq!(faults(&dog.replace("shepherd_dog", "toy_dog")), Vec::<String>::new());
        assert_eq!(faults(&dog.replace("part head", "part roof").replace("dog", "dog_bed")), Vec::<String>::new());
        assert_eq!(faults(&dog.replace("shepherd_dog", "man")).len(), 1);
    }

    #[test]
    fn touching_shapes_of_every_kind_hold_each_other() {
        for held in [
            "torus 0.1 0.01 at 0 1.01 0 rot 90 0 0",
            "sphere 0.1 at 0 1.1 0",
            "cone 0.1 0 0.2 at 0 1.1 0",
            "capsule 0.03 0.3 at 0 1.03 0 rot 0 0 90",
            "wedge 0.2 0.1 0.2 at 0 1.05 0",
            "tube 0.1 0.01 0.1 at 0 1.05 0",
            "lathe \"poly 0.05,0 0.08,0 0.08,0.1 0.05,0.1\" at 0 1 0",
            "ext \"star 5 0.1 0.04\" 0.02 at 0 1.01 0 rot 90 0 0",
            "sweep \"circle 0.01\" path \"0,1,0 0,1.2,0 0.2,1.3,0\" smooth",
            "box 0.02 0.3 0.02 ring 8 0.2 at 0 1.15 0",
        ] {
            let f = faults(&format!("part a\n  box 1 1 1 at 0 0.5 0\npart b\n  {held}\n"));
            assert!(f.is_empty(), "{held}: {f:?}");
            // the same over a block that is 10 cm lower
            let f = faults(&format!("part a\n  box 1 0.9 1 at 0 0.45 0\npart b\n  {held}\n"));
            assert!(f.first().is_some_and(|f| f.contains("b floats 10 cm off a")), "{held}: {f:?}");
        }
        // a ring around a rod with play is held by its blend, a chain link by the next one
        let chain = "part chain\n  torus 0.05 0.01 at 0 0.06 0\n  torus 0.05 0.01 at 0 0.14 0 rot 0 90 0\n  torus 0.05 0.01 at 0 0.22 0\n";
        assert_eq!(faults(chain), Vec::<String>::new());
    }

    #[test]
    fn a_cut_can_take_the_ground_away() {
        // the top of the post is cut off: the lamp hangs 10 cm over the rest
        let f = faults(
            "part post\n  box 0.2 1 0.2 at 0 0.5 0\n  - box 0.3 0.2 0.3 at 0 1 0\npart lamp\n  box 0.1 0.1 0.1 at 0 1.05 0\n",
        );
        assert_eq!(f, ["t.forge:5: warn lamp floats 10 cm off post | hint: move it by 0 -0.1 0"]);
        // names of things that fly say it is meant
        assert!(faults("part post\n  box 0.2 1 0.2 at 0 0.5 0\npart cloud_big\n  sphere 0.3 at 0 3 0\n").is_empty());
    }

    #[test]
    fn hidden_parts_and_sunk_letters_are_told() {
        let f = faults("part box1 mat=oak\n  box 1 1 1 at 0 0.5 0\npart coin mat=gold\n  cyl 0.1 0.02 at 0 0.5 0\n");
        assert_eq!(f, ["t.forge:3: warn coin is hidden inside box1 | hint: move it out, cut a hole or leave it away"]);
        // both ends of the rod are inside something, the rod between them is not
        let rod = "part a\n  box 0.2 0.1 0.2 at 0 0.05 0\n  box 0.2 0.1 0.2 at 0 0.55 0\npart rod mat=brass\n  cyl 0.01 0.44 at 0 0.3 0\n";
        assert_eq!(faults(rod), Vec::<String>::new());
        // glass shows what is inside
        assert!(
            faults("part box1 mat=glass\n  box 1 1 1 at 0 0.5 0\npart coin mat=gold\n  cyl 0.1 0.02 at 0 0.05 0\n")
                .is_empty()
        );
        let sign = |z: &str| {
            format!(
                "part sign mat=oak\n  box 1 0.4 0.1 at 0 0.2 0\npart word mat=gold\n  text \"HI\" h=0.1 depth=0.01 at 0 0.2 {z}\n  box 0.02 0.02 0.2 at 0.4 0.3 0\n"
            )
        };
        let f = faults(&sign("0.04"));
        assert_eq!(f, ["t.forge:4: warn word is sunk 5 mm deep in sign | hint: move it by 0 0 0.01"]);
        assert!(faults(&sign("0.05")).is_empty());
    }

    #[test]
    fn two_materials_in_one_plane_flicker() {
        let panel = |z: &str| {
            format!(
                "part wall mat=plaster\n  box 1 1 0.1 at 0 0.5 0\npart door mat=oak\n  box 0.4 0.8 0.1 at 0 0.4 {z}\n"
            )
        };
        let f = faults(&panel("0"));
        assert_eq!(
            f,
            ["t.forge:4: warn door lies in one plane with wall and will flicker | hint: move it by 0 0 -0.001"]
        );
        assert!(faults(&panel("0.01")).is_empty());
        // side by side in one plane is fine, and so is the same material
        assert!(faults("part a mat=oak\n  box 1 1 1 at 0 0.5 0\npart b mat=gold\n  box 1 1 1 at 1 0.5 0\n").is_empty());
        assert!(faults(&panel("0").replace("oak", "plaster")).is_empty());
    }

    #[test]
    fn the_asked_size_is_read_from_the_comment() {
        assert_eq!(asked("# 0.5 w x 0.45 h x 0.4 d"), Some(vec![[Some(0.5), Some(0.45), Some(0.4)]]));
        assert_eq!(asked("# chair, 45 cm wide, 900mm high"), Some(vec![[Some(0.45), Some(0.9), None]]));
        assert_eq!(asked("# target: 0.5w x 1.2h x 0.3d (m)"), Some(vec![[Some(0.5), Some(1.2), Some(0.3)]]));
        assert_eq!(asked("# 3 shelves, h = height"), None);
        assert_eq!(asked("box 1 w 2 h"), None);
        let f = faults("# 1 w x 1 h x 1 d\npart a\n  box 1 1.2 1 at 0 0.6 0\n");
        assert_eq!(f, ["t.forge:1: warn size: h 1.2 instead of 1 | hint: y goes from 0 (a) to 1.2 (a): change these"]);
    }
}
