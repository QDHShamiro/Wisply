//! Small mistakes that have one obvious repair are repaired, not only told: a piece that hangs a little beside
//! what it belongs to is moved onto it, a bar that ends short of both posts is made longer, a face in one
//! plane with another colour comes out by a hair, letters sunk in a face stand on it.

use super::*;
use crate::scene::{Item2, Shape2, Shape2Item};

/// A piece this far away (part of the longest side of the model) is put back. Further away nobody knows
/// where it belongs, that stays a warning.
const NEAR: f32 = 0.12;
/// In a room or a street a gap is seldom a mistake.
const NEAR_WORLD: f32 = 0.03;

/// What one piece does: the move and the words for it.
struct Step {
    piece: usize,
    xf: Xf,
}

/// Repairs the scene as `model` shows it. Returns what was done, empty = nothing to do.
pub fn settle(scene: &mut Scene, model: &Model) -> Vec<String> {
    if !scene.humans.is_empty() || !scene.creatures.is_empty() {
        return Vec::new();
    }
    let whole = uncut(scene, model);
    if !whole.is_empty() {
        return whole;
    }
    let pieces = pieces_of(scene);
    let unit = model.bounds.size().max_elem();
    let nodes = nodes_of(model);
    let mut said: Vec<String> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    attach(scene, model, &nodes, &pieces, unit, &mut steps, &mut said);
    let mut busy: HashSet<usize> = steps.iter().map(|s| s.piece).collect();
    let name = |i: usize| scene.parts[pieces[i].part].name.as_str();
    let eps = (unit * 1e-4).max(1e-5);
    let see: HashMap<String, bool> =
        pieces.iter().map(|p| p.mat(&scene.parts)).map(|m| (m.key(), resolve(m).base[3] < 0.999)).collect();
    let solid: Vec<&Piece> = pieces.iter().filter(|p| !see[&p.mat(&scene.parts).key()] && known(p)).collect();
    for (i, by, _, way) in sunk(&scene.parts, &pieces, &solid, eps) {
        if way.len() < unit * NEAR && busy.insert(i) {
            said.push(format!("{} {} {} out of {}", pieces[i].body.line, name(i), moved(way), scene.parts[by].name));
            steps.push(Step { piece: i, xf: Xf::translate(way) });
        }
    }
    for (line, part, by, out) in dots(scene, &pieces, &solid, unit) {
        let out: Vec<_> = out.into_iter().filter(|(i, _)| busy.insert(*i)).collect();
        if !out.is_empty() {
            said.push(format!("{line} {} of {} out of {}", out.len(), scene.parts[part].name, scene.parts[by].name));
            steps.extend(out.into_iter().map(|(piece, way)| Step { piece, xf: Xf::translate(way) }));
        }
    }
    let mut hair: Vec<&str> = Vec::new();
    let mut thick: HashMap<usize, Xf> = HashMap::new();
    let mut sides: HashSet<(usize, [i32; 3])> = HashSet::new();
    for (small, _, way) in flicker(scene, &pieces, unit, model.bounds.min.y - model.shift.y, 0) {
        let side = way.norm().arr().map(|v| (v * 100.0).round() as i32);
        if busy.contains(&small) || !sides.insert((small, side)) {
            continue;
        }
        let x = longer(&pieces[small], way, V3::ZERO, f32::MAX).unwrap_or(Xf::translate(way));
        let all = thick.entry(small).or_insert(Xf::IDENTITY);
        *all = x.then(all);
        if !hair.contains(&name(small)) {
            hair.push(name(small));
        }
    }
    let mut thick: Vec<_> = thick.into_iter().collect();
    thick.sort_by_key(|t| t.0);
    steps.extend(thick.into_iter().map(|(piece, xf)| Step { piece, xf }));
    if !hair.is_empty() {
        let more = if hair.len() > 3 { format!(" and {} more", hair.len() - 3) } else { String::new() };
        said.push(format!("{}{more} a hair out of the plane of its neighbour", hair[..hair.len().min(3)].join(" ")));
    }
    let list: Vec<(usize, (usize, usize), Xf)> =
        steps.iter().map(|s| (pieces[s.piece].part, pieces[s.piece].no, s.xf)).collect();
    drop(solid);
    drop(pieces);
    apply(scene, &list);
    said
}

/// The line, the part, what it is on, and the pieces with their way out.
type Dots = (u32, usize, usize, Vec<(usize, V3)>);

/// Small balls of one part on a bigger body (spots, berries, rivets): when some show and others are swallowed,
/// the swallowed ones come up to the half.
fn dots(scene: &Scene, pieces: &[Piece], solid: &[&Piece], unit: f32) -> Vec<Dots> {
    let mut out = Vec::new();
    for part in 0..scene.parts.len() {
        let ball = |p: &Piece| p.part == part && matches!(p.body.prim, Prim::Sphere { .. });
        let balls: Vec<usize> = (0..pieces.len()).filter(|&i| ball(&pieces[i])).collect();
        if balls.len() < 3 || scene.parts[part].blend > 0.0 {
            continue;
        }
        let place = |i: usize| {
            let b = &pieces[i].leaf.bounds;
            (b.center(), b.size().min_elem() / 2.0)
        };
        let key = |p: &Piece| p.mat(&scene.parts).key();
        for s in solid.iter().filter(|s| s.part != part && key(s) != key(&pieces[balls[0]])) {
            let small = |&i: &usize| place(i).1 * 6.0 < s.leaf.bounds.size().max_elem();
            // how far out of the skin the middle is, in radii
            let up = |i: usize| (s.dist(place(i).0) / place(i).1, i);
            let near: Vec<(f32, usize)> = balls.iter().copied().filter(small).map(up).filter(|u| u.0 < 1.0).collect();
            let deep = |u: &&(f32, usize)| u.0 < -0.7;
            let deepest = (s.leaf.bounds.size().min_elem() * 0.25).max(unit * NEAR);
            let far = near.iter().any(|&(u, i)| -u * place(i).1 > deepest);
            if far || !near.iter().any(|u| u.0 > -0.98) || near.len() * 2 < balls.len() {
                continue;
            }
            let h = (unit * 1e-4).max(1e-5);
            let way = |&(_, i): &(f32, usize)| {
                let mut p = place(i).0;
                // out of the body is into its outside turned around
                for _ in 0..8 {
                    p = onto(&|q| -s.dist(q), p, h);
                }
                (s.dist(p).abs() < place(i).1 * 0.2).then(|| (i, p - place(i).0))
            };
            let moves: Vec<(usize, V3)> = near.iter().filter(deep).filter_map(way).collect();
            if let Some(&(first, _)) = moves.first() {
                out.push((pieces[first].body.line, part, s.part, moves));
                break;
            }
        }
    }
    out
}

/// A cut that takes a whole part away was never meant: it is left out.
fn uncut(scene: &mut Scene, model: &Model) -> Vec<String> {
    let gone: Vec<usize> = emptied(scene, model).map(|(i, _)| i).collect();
    let mut said = Vec::new();
    for i in gone {
        let part = &mut scene.parts[i];
        let bounds = |b: &Body| b.copies.iter().fold(Aabb::EMPTY, |a, c| a.union(&b.prim.local_bounds().transform(c)));
        let all = part.bodies.iter().filter(|b| b.op == Op::Add).fold(Aabb::EMPTY, |a, b| a.union(&bounds(b)));
        let name = &part.name;
        part.bodies.retain(|b| {
            let whole = b.op == Op::Sub && all.grow(-1e-6).union(&bounds(b)).size() == bounds(b).size();
            if whole {
                said.push(format!("{} cut left out, it took all of {name} away", b.line));
            }
            !whole
        });
    }
    said
}

/// A flat label or a word on a round thing, bent like it.
struct Bent {
    part: usize,
    body: usize,
    around: usize,
    shapes: Vec<(Prim, Vec<Xf>)>,
}

/// Bends thin boxes and letters that lie on a bottle, a tank or a can with their middle and stand off at both
/// sides. Needs no mesh. Returns what was done.
pub fn wrap(scene: &mut Scene) -> Vec<String> {
    if !scene.humans.is_empty() || !scene.creatures.is_empty() {
        return Vec::new();
    }
    let pieces = pieces_of(scene);
    let turned = |p: &&Piece| {
        matches!(
            p.body.prim,
            Prim::Cyl { .. } | Prim::Cone { .. } | Prim::Tube { .. } | Prim::Capsule { .. } | Prim::Lathe { .. }
        )
    };
    let rounds: Vec<&Piece> = pieces.iter().filter(turned).collect();
    if rounds.is_empty() {
        return Vec::new();
    }
    let unit = pieces.iter().fold(Aabb::EMPTY, |b, p| b.union(&p.leaf.bounds)).size().max_elem();
    let mut out: Vec<Bent> = Vec::new();
    let mut from = 0;
    while from < pieces.len() {
        let first = &pieces[from];
        let (n, part) = (first.body.copies.len(), &scene.parts[first.part]);
        // the letters of a word are bodies of one line in the same places
        let mut to = from + n;
        if let Prim::Ext { h, .. } = first.body.prim {
            let next = |p: &Piece| {
                let same = p.part == first.part && p.body.line == first.body.line && p.body.copies.len() == n;
                let at = || p.body.copies.iter().zip(&first.body.copies).all(|(a, b)| a.m == b.m && a.t == b.t);
                same && matches!(p.body.prim, Prim::Ext { h: k, .. } if k == h) && at()
            };
            while to < pieces.len() && next(&pieces[to]) {
                to += n;
            }
        }
        let run = &pieces[from..to];
        if part.of.is_none() && part.blend == 0.0 {
            let on = |r: &&&Piece| r.part != first.part || !run.iter().any(|p| p.no.0 == r.no.0);
            let sheet = |k: usize| Sheet::new(run.iter().skip(k).step_by(n));
            let all: Vec<Flat> = (0..n)
                .map_while(|k| sheet(k).and_then(|s| rounds.iter().filter(on).find_map(|r| s.on(r, unit))))
                .collect();
            if let Some(f) = all.first()
                && all.len() == n
                && all.iter().all(|a| (a.far - f.far).abs() < f.far * 0.01)
            {
                for p in run.iter().step_by(n) {
                    out.push(Bent {
                        part: p.part,
                        body: p.no.0,
                        around: f.around,
                        shapes: f.shapes(&p.body.prim, &all),
                    });
                }
            }
        }
        from = to;
    }
    drop(pieces);
    let mut said = Vec::new();
    for b in &out {
        let (line, name) = (scene.parts[b.part].bodies[b.body].line, &scene.parts[b.part].name);
        let text = format!("{line} {name} bent around {}", scene.parts[b.around].name);
        if !said.contains(&text) {
            said.push(text);
        }
    }
    for b in out.into_iter().rev() {
        let bodies = &mut scene.parts[b.part].bodies;
        let old = bodies[b.body].clone();
        let new = b.shapes.into_iter().map(|(prim, copies)| Body { prim, copies, ..old.clone() });
        bodies.splice(b.body..=b.body, new);
    }
    said
}

/// How a flat piece lies on a round one.
struct Flat {
    /// part of the round one
    around: usize,
    /// from the axis to the middle of the piece, and to the surface under it
    far: f32,
    skin: f32,
    /// the place on the axis beside it, the axis, the way out, the way sideways
    root: V3,
    axis: V3,
    out: V3,
    side: V3,
    thick: f32,
    wide: f32,
    tall: f32,
    /// the middle in its own units
    mid: f32,
    at: Xf,
}

/// A box or the letters of one word, as wide and high as they are together.
struct Sheet {
    at: Xf,
    size: [f32; 3],
    mid: [f32; 2],
    bounds: Aabb,
    word: bool,
}

impl Sheet {
    fn new<'a>(run: impl Iterator<Item = &'a Piece<'a>>) -> Option<Sheet> {
        let mut out: Option<Sheet> = None;
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in run {
            let (at, bounds) = (*p.at, p.leaf.bounds);
            match &p.body.prim {
                Prim::Box { w, h, d } => {
                    return Some(Sheet { at, size: [*w, *h, *d], mid: [0.0; 2], bounds, word: false });
                }
                Prim::Ext { shape, h } => {
                    let (a, b) = shape.bounds();
                    (lo, hi) = ([lo[0].min(a[0]), lo[1].min(a[1])], [hi[0].max(b[0]), hi[1].max(b[1])]);
                    let bounds = out.map_or(bounds, |o| o.bounds.union(&bounds));
                    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
                    out = Some(Sheet { at, size: [hi[0] - lo[0], hi[1] - lo[1], *h], mid, bounds, word: true });
                }
                _ => return None,
            }
        }
        out
    }

    /// How it lies on `r`, when it has to be bent to do so.
    fn on(&self, r: &Piece, unit: f32) -> Option<Flat> {
        let (word, mid) = (self.word, self.mid);
        let e = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].map(|e| self.at.dir(e));
        let size: Vec<f32> = self.size.iter().zip(&e).map(|(s, e)| s * e.len()).collect();
        let k = if word { 2 } else { (0..3).min_by(|&i, &j| size[i].total_cmp(&size[j]))? };
        let (a, b) = ((k + 1) % 3, (k + 2) % 3);
        let (thick, axis) = (size[k], r.at.dir(v3(0.0, 1.0, 0.0)).norm());
        let reach = thick * 1.5 + if word { unit * 0.01 } else { touch(unit) };
        if thick > size[a].min(size[b]) * if word { 0.5 } else { 0.2 }
            || both(&self.bounds, &r.leaf.bounds.grow(reach)).is_none()
        {
            return None;
        }
        let along = |i: usize| e[i].norm().dot(axis).abs();
        let (up, side) = if along(a) > along(b) { (a, b) } else { (b, a) };
        let mid = self.at.apply(v3(mid[0], mid[1], 0.0));
        let off = mid - r.at.t;
        let root = r.at.t + axis * off.dot(axis);
        let (far, out) = ((mid - root).len(), (mid - root).norm());
        // words are bent letter by letter, so they have to stand upright on it
        if along(up) < 0.999 || far < thick || e[k].norm().dot(out).abs() < 0.995 || (word && side != 0) {
            return None;
        }
        let (wide, tall) = (size[side], size[up]);
        let edge = e[side].norm() * (wide / 2.0);
        let gap = r.dist(mid);
        let stands = |q: V3| r.dist(mid + q) - gap;
        let straight = |q: V3| stands(q).abs() <= thick.max(unit * 0.004);
        let hangs = stands(edge).min(stands(edge * -1.0));
        if wide > far * if word { 2.6 } else { 1.8 }
            || gap.abs() > reach
            || hangs < (thick * 0.5).max(unit * 0.003)
            || !straight(axis * (tall / 2.0))
            || !straight(axis * (tall / -2.0))
        {
            return None;
        }
        let side = e[side].norm();
        let mid = self.mid[0];
        Some(Flat { around: r.part, far, skin: far - gap, root, axis, out, side, thick, wide, tall, mid, at: self.at })
    }
}

impl Flat {
    /// The bent shapes that take the place of `prim`, each with its place for every copy.
    fn shapes(&self, prim: &Prim, all: &[Flat]) -> Vec<(Prim, Vec<Xf>)> {
        let Prim::Ext { shape, h } = prim else {
            return vec![(self.sheet(), all.iter().map(Flat::frame).collect())];
        };
        // items that stand above each other are one letter
        let span = |i: &Shape2Item| {
            let xs = i.polygon(12).into_iter().map(|p| p[0]);
            xs.fold((f32::MAX, f32::MIN), |s, x| (s.0.min(x), s.1.max(x)))
        };
        let mut letters: Vec<(f32, f32, Vec<Shape2Item>)> = Vec::new();
        for i in &shape.items {
            let (mut lo, mut hi) = span(i);
            let mut items = Vec::new();
            letters.retain_mut(|l| {
                let hit = l.0 < hi && lo < l.1;
                if hit {
                    (lo, hi) = (lo.min(l.0), hi.max(l.1));
                    items.append(&mut l.2);
                }
                !hit
            });
            items.push(i.clone());
            letters.push((lo, hi, items));
        }
        let mid = self.mid;
        let one = |(lo, hi, mut items): (f32, f32, Vec<Shape2Item>)| {
            let x = (lo + hi) / 2.0;
            items.iter_mut().for_each(|i| i.at[0] -= x);
            let places = all.iter().map(|f| f.turned(x - mid).then(&Xf::translate(v3(mid, 0.0, 0.0)))).collect();
            (Prim::Ext { shape: Shape2 { items }, h: *h }, places)
        };
        letters.into_iter().map(one).collect()
    }

    /// The place of the piece, moved on by `x` of its own units along the round surface.
    fn turned(&self, x: f32) -> Xf {
        let angle =
            x * self.at.dir(v3(1.0, 0.0, 0.0)).len() / self.far * self.side.dot(self.axis.cross(self.out)).signum();
        let (s, c) = angle.sin_cos();
        let k = self.axis;
        let turn = |v: V3| (v * c + k.cross(v) * s + k * (k.dot(v) * (1.0 - c))).arr();
        let e = [turn(v3(1.0, 0.0, 0.0)), turn(v3(0.0, 1.0, 0.0)), turn(v3(0.0, 0.0, 1.0))];
        let m = [0, 1, 2].map(|row| [e[0][row], e[1][row], e[2][row]]);
        Xf::translate(self.root).then(&Xf { m, t: V3::ZERO }).then(&Xf::translate(self.root * -1.0)).then(&self.at)
    }

    /// A piece of a pipe as wide, high and thick as the box.
    fn sheet(&self) -> Prim {
        let (outer, inner) = (self.far + self.thick / 2.0, (self.far - self.thick / 2.0).min(self.skin * 0.995));
        let angle = self.wide / self.far;
        let n = ((angle / 0.1).ceil() as usize).max(4);
        let arc = |r: f32, i: usize| {
            let (s, c) = (angle * (i as f32 / n as f32 - 0.5)).sin_cos();
            [r * s, r * c]
        };
        let pts = (0..=n).map(|i| arc(inner, i)).chain((0..=n).rev().map(|i| arc(outer, i))).collect();
        let shape = Shape2 { items: vec![Shape2Item { op: Op::Add, item: Item2::Poly(pts), at: [0.0; 2], rot: 0.0 }] };
        Prim::Ext { shape, h: self.tall }
    }

    fn frame(&self) -> Xf {
        let (y, z) = (self.out, self.axis);
        let x = y.cross(z);
        Xf { m: [[x.x, y.x, z.x], [x.y, y.y, z.y], [x.z, y.z, z.z]], t: self.root }
    }
}

/// The list in one line: the same thing done to several lines is one entry, `25 26 27 windows bigger to walls`.
pub fn brief(done: &[String]) -> String {
    let mut all: Vec<(String, &str)> = Vec::new();
    for d in done {
        let (line, what) = d.split_once(' ').filter(|(n, _)| n.parse::<u32>().is_ok()).unwrap_or(("", d));
        match all.iter_mut().find(|a| a.1 == what) {
            Some(a) if !line.is_empty() && !a.0.split(' ').any(|l| l == line) => a.0 += &format!(" {line}"),
            Some(_) => {}
            None => all.push((line.into(), what)),
        }
    }
    let more = if all.len() > 5 { format!("; and {} more", all.len() - 5) } else { String::new() };
    let one = |(lines, what): &(String, &str)| format!("{lines} {what}").trim_start().to_string();
    all.iter().take(5).map(one).collect::<Vec<_>>().join("; ") + &more
}

/// Its surface is known exactly.
fn known(p: &Piece) -> bool {
    !matches!(p.body.prim, Prim::Mesh(_) | Prim::Sweep { .. }) && p.body.subd == 0 && p.body.taper == 1.0
}

/// Loose groups go to what they miss.
fn attach(
    scene: &Scene,
    model: &Model,
    nodes: &HashMap<&str, usize>,
    pieces: &[Piece],
    unit: f32,
    steps: &mut Vec<Step>,
    said: &mut Vec<String>,
) {
    let far = if scene.world { NEAR_WORLD.min(unit * NEAR) } else { unit * NEAR };
    let found = loose(scene, model, nodes, pieces, unit, &mut Vec::new());
    let of: HashMap<usize, usize> =
        found.iter().enumerate().flat_map(|(k, f)| f.group.iter().map(move |&i| (i, k))).collect();
    // a joint turns around a place that was worked out before
    let moving = |i: usize| scene.motion.joints.iter().any(|j| j.part == scene.parts[pieces[i].part].name);
    let sink = touch(unit) * 0.25;
    let deeper = |w: V3| w + w.norm() * sink;
    let own = |f: &Loose| -> Xf {
        if let Some(Some(x)) = ring(pieces, f, sink) {
            return x;
        }
        if let Some(x) = fill(pieces, f, sink, far) {
            return x;
        }
        if let (Some(b), [one]) = (f.other, f.group.as_slice())
            && let Some(x) = longer(&pieces[*one], deeper(f.way), deeper(b), far)
        {
            return x;
        }
        Xf::translate(tidy(deeper(f.way)))
    };
    let mut told: HashSet<u32> = HashSet::new();
    let mut lines: Vec<(u32, String)> = Vec::new();
    for (k, f) in found.iter().enumerate() {
        // what it hangs on may be on its way itself
        let (mut path, mut to) = (vec![k], f.to);
        while let Some(&next) = to.and_then(|j| of.get(&j)) {
            if let Some(from) = path.iter().position(|&p| p == next) {
                // some that only miss each other: the biggest one waits for the next look, the others go to it
                let size = |&i: &usize| (pieces[found[i].main].leaf.bounds.size().len() * 1e6) as u64;
                let big =
                    (from..path.len()).max_by_key(|&i| (size(&path[i]), std::cmp::Reverse(path[i]))).unwrap_or(from);
                path.truncate(big);
                break;
            }
            path.push(next);
            to = found[next].to;
        }
        // slats with nothing under them miss a bar: moved together they would be no row any more
        let row = |f: &Loose| f.to.is_some_and(|j| pieces[f.main].same_line(&pieces[j]));
        let good = path.first() == Some(&k)
            && path.iter().map(|&i| &found[i]).all(|f| f.gap <= far && !row(f) && !f.group.iter().any(|&i| moving(i)))
            // a shade around its pole misses an arm, it does not stand beside its place
            && !path.iter().any(|&i| matches!(ring(pieces, &found[i], sink), Some(None)));
        if !good {
            continue;
        }
        let mut xf = own(f);
        for along in path[1..].iter().map(|&i| own(&found[i])).filter(|x| x.m == Xf::IDENTITY.m) {
            xf = along.then(&xf);
        }
        steps.extend(f.group.iter().map(|&piece| Step { piece, xf }));
        let line = pieces[f.main].body.line;
        if told.insert(line) {
            let p = |i: usize| scene.parts[pieces[i].part].name.as_str();
            let to = f.to.map_or("the ground", p);
            let what =
                if f.names > 1 { format!("{} and {} more", p(f.main), f.names - 1) } else { p(f.main).to_string() };
            let grown = (0..3).filter(|&k| xf.m[k][k] != 1.0).count();
            let how = match grown {
                0 => moved(xf.t),
                1 => "longer".into(),
                _ if (0..3).any(|k| xf.m[k][k] < 1.0) => "tighter".into(),
                _ => "bigger".into(),
            };
            lines.push((line, format!("{line} {what} {how} to {to}")));
        }
    }
    lines.sort();
    said.extend(lines.into_iter().map(|l| l.1));
}

/// A ring around something round with the same axis. `None`: it is not one; `Some(None)`: it is too wide to be
/// meant tight; else the smaller size with which it sits on it.
fn ring(pieces: &[Piece], f: &Loose, sink: f32) -> Option<Option<Xf>> {
    let (p, o) = (&pieces[f.main], &pieces[f.to?]);
    let round = matches!(
        o.body.prim,
        Prim::Cyl { .. } | Prim::Cone { .. } | Prim::Tube { .. } | Prim::Capsule { .. } | Prim::Lathe { .. }
    );
    let edge: Vec<[f32; 2]> = match &p.body.prim {
        Prim::Tube { r, t, h } => vec![[r - t, h / -2.0], [r - t, 0.0], [r - t, h / 2.0]],
        Prim::Lathe { shape } => {
            let sides = |p: Vec<[f32; 2]>| {
                let mid = |i: usize| {
                    let (a, b) = (p[i], p[(i + 1) % p.len()]);
                    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
                };
                (0..p.len()).flat_map(|i| [p[i], mid(i)]).collect::<Vec<_>>()
            };
            shape.items.iter().filter(|i| i.op == Op::Add).flat_map(|i| sides(i.polygon(24))).collect()
        }
        _ => return None,
    };
    let up = v3(0.0, 1.0, 0.0);
    let (a, b) = (p.at.dir(up).norm(), o.at.dir(up).norm());
    let off = p.at.t - o.at.t;
    let beside = (off - b * off.dot(b)).len();
    let hollow = edge.iter().all(|e| e[0].abs() > sink);
    if !round || !hollow || a.dot(b).abs() < 0.9999 || beside > sink {
        return None;
    }
    // along a main direction
    let k = (0..3).find(|&k| a.arr()[k].abs() > 0.9999)?;
    let with = |s: f32| {
        let mut x = Xf::IDENTITY;
        let mut t = p.at.t.arr();
        for i in 0..3 {
            x.m[i][i] = if i == k { 1.0 } else { s };
            t[i] *= if i == k { 0.0 } else { 1.0 - s };
        }
        x.t = V3::from(t);
        x
    };
    let gap = |s: f32| {
        let at = with(s).then(p.at);
        edge.iter().map(|e| o.dist(at.apply(v3(e[0], e[1], 0.0)))).fold(f32::MAX, f32::min)
    };
    let (mut lo, mut hi) = (0.75, 1.0);
    if gap(hi) <= 0.0 {
        return None;
    }
    if gap(lo) > -sink {
        return Some(None);
    }
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if gap(mid) > -sink { hi = mid } else { lo = mid }
    }
    Some(Some(with(lo)))
}

/// Flat things with a gap all around, like a pane in its opening, grow until they touch on both sides.
fn fill(pieces: &[Piece], f: &Loose, sink: f32, far: f32) -> Option<Xf> {
    let plain = |i: &usize| {
        let (p, m) = (&pieces[*i], &pieces[*i].at.m);
        let square = m.iter().all(|r| r.iter().filter(|x| x.abs() > 1e-4).count() == 1);
        matches!(p.body.prim, Prim::Box { .. } | Prim::Ext { .. }) && square && known(p)
    };
    if f.to.is_none() || !f.group.iter().all(plain) {
        return None;
    }
    let b = f.group.iter().fold(Aabb::EMPTY, |b, &i| b.union(&pieces[i].leaf.bounds));
    let reach = (f.gap * 1.5).min(far);
    let zone = b.grow(reach);
    let near = |(i, p): &(usize, &Piece)| !f.group.contains(i) && both(&zone, &p.leaf.bounds).is_some();
    let others: Vec<&Piece> = pieces.iter().enumerate().filter(near).map(|(_, p)| p).collect();
    // how far it is from the middle of a side to what stands there
    let free = |k: usize, up: bool| {
        let (mut p, mut d) = (b.center().arr(), [0.0; 3]);
        p[k] = if up { b.max.arr()[k] } else { b.min.arr()[k] };
        d[k] = if up { 1.0 } else { -1.0 };
        let (p, d, mut t) = (V3::from(p), V3::from(d), 0.0);
        for _ in 0..24 {
            let step = others.iter().map(|o| o.dist(p + d * t)).fold(f32::MAX, f32::min);
            if step < sink * 0.1 {
                return Some(t);
            }
            t += step;
            if t > reach {
                break;
            }
        }
        None
    };
    let mut x = Xf::IDENTITY;
    let mut t = [0.0; 3];
    for k in 0..3 {
        let (Some(down), Some(up)) = (free(k, false), free(k, true)) else { continue };
        let (lo, hi) = (b.min.arr()[k], b.max.arr()[k]);
        let s = (hi - lo + down + up + 2.0 * sink) / (hi - lo);
        if down > 0.0 && up > 0.0 && s <= 1.2 {
            x.m[k][k] = s;
            t[k] = lo - down - sink - s * lo;
        }
    }
    x.t = V3::from(t);
    (x.m != Xf::IDENTITY.m).then_some(x)
}

/// Small sideways parts of a move are only noise of the search.
fn tidy(w: V3) -> V3 {
    let most = w.abs().max_elem();
    let one = |x: f32| if x.abs() < most * 0.05 { 0.0 } else { (x * 1e5).round() / 1e5 };
    v3(one(w.x), one(w.y), one(w.z))
}

/// The stretch that brings a piece to both sides, `a` one way and `b` the other.
fn longer(p: &Piece, a: V3, b: V3, far: f32) -> Option<Xf> {
    if !known(p) || b.len() > far {
        return None;
    }
    // along the main direction that lies nearest
    let d = a - b;
    let k = (0..3).max_by(|&i, &j| d.arr()[i].abs().total_cmp(&d.arr()[j].abs()))?;
    // only a bar gets longer, and only along itself
    let size = p.leaf.bounds.size().arr();
    if d.arr()[k].abs() < d.len() * 0.9 || (0..3).any(|i| i != k && size[i] * 2.0 > size[k]) {
        return None;
    }
    let (lo, hi) = (p.leaf.bounds.min.arr()[k], p.leaf.bounds.max.arr()[k]);
    let (x, y) = (a.arr()[k], b.arr()[k]);
    let (down, up) = (x.min(y).min(0.0), x.max(y).max(0.0));
    let s = (hi - lo + up - down) / (hi - lo);
    if !(1.0..=1.3).contains(&s) {
        return None;
    }
    let mut x = Xf::IDENTITY;
    x.m[k][k] = s;
    let mut t = [0.0; 3];
    t[k] = lo + down - s * lo;
    x.t = V3::from(t);
    Some(x)
}

/// Moves the copies, and the cuts made into them along with them.
fn apply(scene: &mut Scene, list: &[(usize, (usize, usize), Xf)]) {
    let mut parts: Vec<usize> = list.iter().map(|l| l.0).collect();
    parts.sort_unstable();
    parts.dedup();
    for pi in parts {
        let part = &mut scene.parts[pi];
        let steps: HashMap<(usize, usize), Xf> = list.iter().filter(|l| l.0 == pi).map(|l| (l.1, l.2)).collect();
        let adds = part.bodies.iter().filter(|b| b.op == Op::Add).map(|b| b.copies.len()).sum::<usize>();
        let same = steps.values().next().copied().filter(|x| steps.len() == adds && steps.values().all(|y| x == y));
        part.of = None;
        if let Some(x) = same {
            part.bodies.iter_mut().flat_map(|b| &mut b.copies).for_each(|c| *c = x.then(c));
            part.pivot = part.pivot.map(|p| x.apply(p));
            continue;
        }
        let bounds: Vec<Vec<Aabb>> =
            part.bodies.iter().map(|b| b.copies.iter().map(|c| b.prim.local_bounds().transform(c)).collect()).collect();
        // a cut goes with the pieces it touches, when all of them go the same way
        let mut cuts: Vec<((usize, usize), Xf)> = Vec::new();
        for (bi, b) in part.bodies.iter().enumerate().filter(|(_, b)| b.op == Op::Sub) {
            for ci in 0..b.copies.len() {
                let hit = |k: &(usize, usize)| both(&bounds[k.0][k.1], &bounds[bi][ci]).is_some();
                let mut on = (0..bi)
                    .filter(|&i| part.bodies[i].op == Op::Add)
                    .flat_map(|i| (0..bounds[i].len()).map(move |c| (i, c)))
                    .filter(hit)
                    .map(|k| steps.get(&k).copied());
                if let Some(Some(x)) = on.next()
                    && on.all(|y| y == Some(x))
                {
                    cuts.push(((bi, ci), x));
                }
            }
        }
        for ((bi, ci), x) in steps.into_iter().chain(cuts) {
            let c = &mut part.bodies[bi].copies[ci];
            *c = x.then(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The model after the repairs, what was done, and what is still told.
    fn mend(src: &str) -> (Scene, Vec<String>, Vec<String>) {
        let mut scene = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false).scene;
        let mut done = wrap(&mut scene);
        let mut model = crate::pipeline::mesh_scene(&scene, &mut Vec::new());
        for _ in 0..4 {
            let said = settle(&mut scene, &model);
            if said.is_empty() {
                break;
            }
            done.extend(said);
            model = crate::pipeline::mesh_scene(&scene, &mut Vec::new());
        }
        let mut d = Vec::new();
        check(&scene, &model, "", &mut d);
        (scene, done, d.iter().map(|d| d.to_string()).collect())
    }

    fn bounds(s: &Scene, part: usize) -> Aabb {
        let one = |b: &Body| b.copies.iter().fold(Aabb::EMPTY, |a, c| a.union(&b.prim.local_bounds().transform(c)));
        s.parts[part].bodies.iter().filter(|b| b.op == Op::Add).fold(Aabb::EMPTY, |a, b| a.union(&one(b)))
    }

    const TABLE: &str =
        "part top mat=oak\n  box 1 0.04 0.6 at 0 0.72 0\npart legs mat=oak\n  cyl 0.03 0.7 at 0.4 0.35 0.2 mirror xz\n";

    #[test]
    fn a_cup_above_the_table_comes_down() {
        assert_eq!(mend(TABLE).1, Vec::<String>::new());
        let (s, done, left) = mend(&format!("{TABLE}part cup mat=porcelain\n  cyl 0.04 0.1 at 0.1 0.805 0\n"));
        assert_eq!((done.len(), left.len()), (1, 0), "{done:?} {left:?}");
        assert!(done[0].starts_with("6 cup 0 -0.015"), "{done:?}");
        assert!((bounds(&s, 2).min.y - 0.74).abs() < 0.001);
        // nobody knows where a cup half a metre up belongs
        let (_, done, left) = mend(&format!("{TABLE}part cup mat=porcelain\n  cyl 0.04 0.1 at 0.1 1.3 0\n"));
        assert_eq!((done.len(), left.len()), (0, 1), "{done:?} {left:?}");
    }

    #[test]
    fn three_that_only_miss_each_other_come_together() {
        let (_, done, left) = mend(
            "part wall mat=plaster\n  box 2 2 0.1 at 0 1 0\npart sign mat=oak\n  box 0.5 0.3 0.02 at 0 1 0.08\n\
             part knob mat=steel\n  sphere 0.03 at 0.29 1 0.12\npart lamp mat=brass\n  sphere 0.02 at 0.29 1.06 0.12\n",
        );
        assert_eq!(left, Vec::<String>::new(), "{done:?}");
        assert!((2..=4).contains(&done.len()), "{done:?}");
    }

    #[test]
    fn a_bar_between_two_posts_gets_longer() {
        let (s, done, left) = mend(
            "part posts mat=oak\n  box 0.05 1 0.05 at 0.5 0.5 0 mirror x\npart bar mat=steel\n  box 0.9 0.03 0.03 at 0 0.7 0\n",
        );
        assert_eq!(left, Vec::<String>::new());
        assert_eq!(done, ["4 bar longer to posts"]);
        let b = bounds(&s, 1);
        assert!(b.min.x <= -0.475 && b.max.x >= 0.475 && b.max.x < 0.48, "{b:?}");
        assert!((b.size().y - 0.03).abs() < 1e-5);
    }

    #[test]
    fn a_pane_fills_its_opening() {
        let (s, done, left) = mend(
            "part wall mat=plaster\n  box 2 2 0.2 at 0 1 0\n  - box 0.8 0.8 0.4 at 0 1 0\n\
             part pane mat=glass\n  box 0.76 0.76 0.02 at 0 1 0\n",
        );
        assert_eq!(left, Vec::<String>::new());
        assert_eq!(done, ["5 pane bigger to wall"]);
        let b = bounds(&s, 1);
        assert!(b.min.x <= -0.4 && b.max.x >= 0.4 && b.min.y <= 0.6 && b.max.y >= 1.4, "{b:?}");
        assert!(b.size().x < 0.81 && (b.size().z - 0.02).abs() < 1e-5, "{b:?}");
    }

    #[test]
    fn slats_with_nothing_under_them_stay_a_row() {
        let src = "part posts mat=steel\n  box 0.05 0.5 0.4 at 0.7 0.25 0 mirror x\n\
                   part seat mat=oak\n  box 0.15 0.04 0.3 at -0.7 0.45 0 rep 6 0.28 0 0\n";
        let (s, done, left) = mend(src);
        assert_eq!(done, Vec::<String>::new());
        assert_eq!(
            left,
            ["t.forge:4: warn seat: copies hang free, 13 cm apart | hint: put a bar under or behind all of them"]
        );
        let x: Vec<f32> = s.parts[1].bodies[0].copies.iter().map(|c| c.t.x).collect();
        assert!(x.windows(2).all(|w| (w[1] - w[0] - 0.28).abs() < 1e-5), "{x:?}");
    }

    #[test]
    fn a_cut_that_takes_all_away_is_left_out() {
        let (s, done, left) = mend(
            "part door mat=oak\n  box 0.9 2 0.04 at 0 1 0\npart lever mat=steel\n  cyl 0.01 0.03 at 0.3 1 0.03 axis=z\n  \
             - box 0.03 0.03 0.06 at 0.3 1 0.03\n",
        );
        assert_eq!(done, ["5 cut left out, it took all of lever away"]);
        assert_eq!((s.parts[1].bodies.len(), left), (1, Vec::new()));
        // two cuts that do it together: nobody knows which one is wrong
        let (_, done, left) = mend(
            "part door mat=oak\n  box 0.9 2 0.04 at 0 1 0\npart lever mat=steel\n  box 0.1 0.1 0.1 at 0 1 0.05\n  \
             - box 0.06 0.2 0.2 at 0.025 1 0.05\n  - box 0.06 0.2 0.2 at -0.025 1 0.05\n",
        );
        assert_eq!(done, Vec::<String>::new());
        assert_eq!(left, ["t.forge:3: warn the cuts took all of lever away | hint: make them smaller or move them"]);
    }

    #[test]
    fn a_label_lies_on_the_can() {
        let can =
            |r: f32, l: &str| format!("part can mat=steel\n  cyl {r} 0.12 at 0 0.06 0\npart label mat=paper\n  {l}\n");
        let (s, done, left) = mend(&can(0.033, "box 0.04 0.06 0.001 at 0 0.06 0.033"));
        assert_eq!((done.len(), left.len()), (1, 0), "{done:?} {left:?}");
        assert_eq!(done[0], "4 label bent around can");
        let Prim::Ext { shape, h } = &s.parts[1].bodies[0].prim else { panic!("not bent") };
        assert!((h - 0.06).abs() < 1e-5);
        let at = s.parts[1].bodies[0].copies[0];
        // every corner lies on the skin of the can or a hair out of it, and it is as wide as before
        let far: Vec<f32> =
            shape.items[0].polygon(8).iter().map(|p| at.apply(v3(p[0], p[1], 0.0))).map(|p| p.x.hypot(p.z)).collect();
        assert!(far.iter().all(|f| (0.0325..0.0337).contains(f)), "{far:?}");
        let b = bounds(&s, 1);
        assert!((b.max.x - 0.0335 * (0.02f32 / 0.033).sin()).abs() < 0.0004, "{b:?}");
        // a sign on a post is wider than the post and stays flat
        assert_eq!(mend(&can(0.02, "box 0.3 0.06 0.002 at 0 0.06 0.02")).1, Vec::<String>::new());
    }

    #[test]
    fn a_word_goes_around_the_can_letter_by_letter() {
        let src = "part can mat=steel\n  cyl 0.05 0.12 at 0 0.06 0\npart word mat=paint(red)\n  text \"SOUP\" 0.02 0.001 at 0 0.06 0.05\n";
        let (s, done, _) = mend(src);
        assert_eq!(done.first().map(String::as_str), Some("4 word bent around can"));
        assert_eq!(s.parts[1].bodies.len(), 4);
        for b in &s.parts[1].bodies {
            let mid = b.prim.local_bounds().center();
            let p = b.copies[0].apply(mid);
            assert!((p.x.hypot(p.z) - 0.05).abs() < 0.0012, "{p:?}");
        }
    }

    #[test]
    fn water_lies_where_it_is() {
        let src = "part road mat=asphalt\n  box 12 0.3 12 at 0 -0.17 0\nwater 6 6 at 0 0.05 0\npart boat mat=oak\n  box 1 0.2 0.4 at 0 0.13 0\n";
        let (_, done, left) = mend(src);
        assert_eq!((done.len(), left.len()), (0, 0), "{done:?} {left:?}");
    }

    #[test]
    fn swallowed_spots_come_out_when_others_show() {
        let cap = "part cap mat=red\n  sphere 0.1 at 0 0.1 0\npart spots mat=white\n";
        let (s, done, left) = mend(&format!(
            "{cap}  sphere 0.012 at 0 0.2 0\n  sphere 0.012 at 0.05 0.14 0\n  sphere 0.012 at 0 0.16 0.05\n"
        ));
        assert_eq!((done.len(), left.len()), (1, 0), "{done:?} {left:?}");
        assert_eq!(done[0], "5 2 of spots out of cap");
        for b in &s.parts[1].bodies {
            assert!(((b.copies[0].t - v3(0.0, 0.1, 0.0)).len() - 0.1).abs() < 0.001, "{:?}", b.copies[0].t);
        }
        // all of them inside: maybe a core, that is only told
        let (_, done, left) = mend(&format!("{cap}  sphere 0.012 at 0 0.1 0 rep 3 0.02 0 0\n"));
        assert_eq!((done.len(), left.len()), (0, 1), "{done:?} {left:?}");
    }

    #[test]
    fn a_ring_around_a_cone_gets_tight_and_never_goes_sideways() {
        let cone = "part cone mat=orange\n  cone 0.15 0.02 0.7 at 0 0.35 0\n";
        let (s, done, left) = mend(&format!("{cone}part band mat=white\n  tube 0.1 0.01 0.08 at 0 0.4 0\n"));
        assert_eq!((done.len(), left.len()), (1, 0), "{done:?} {left:?}");
        assert_eq!(done[0], "4 band tighter to cone");
        let b = bounds(&s, 1);
        // the cone is 0.0831 wide where the band begins, and the band is 0.01 thick
        assert!((b.max.x - 0.0925).abs() < 0.002 && (b.max.x + b.min.x).abs() < 1e-5, "{b:?}");
        assert!((b.size().y - 0.08).abs() < 1e-5, "{b:?}");
        // a shade is much wider than its pole: something has to hold it, nobody knows what
        let pole = "part pole mat=steel\n  cyl 0.01 0.8 at 0 0.4 0\n";
        let (_, done, left) = mend(&format!("{pole}part shade mat=linen\n  tube 0.08 0.004 0.15 at 0 0.6 0\n"));
        assert_eq!((done.len(), left.len()), (0, 1), "{done:?} {left:?}");
    }

    #[test]
    fn people_and_animals_are_left_alone() {
        let src = "human a\npart ball mat=rubber\n  sphere 0.05 at 0.6 0.09 0\n";
        let s = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false).scene;
        assert_eq!(wrap(&mut s.clone()), Vec::<String>::new());
    }

    #[test]
    fn the_same_repair_is_told_once() {
        let done: Vec<String> = ["25 windows bigger to walls", "26 windows bigger to walls", "3 cup 0 -0.01 0 to top"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(brief(&done), "25 26 windows bigger to walls; 3 cup 0 -0.01 0 to top");
        let many: Vec<String> = (0..8).map(|i| format!("{i} part{i} longer to post")).collect();
        assert!(brief(&many).ends_with("; and 3 more"));
        assert_eq!(brief(&[]), "");
    }
}
