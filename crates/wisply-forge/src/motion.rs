//! Moving parts: `joint` lines become exact motions (hinge, slide, spin, rod between two points),
//! gears drive each other with the ratio of their teeth. One loop runs from t = 0 to 1; the clips
//! of GLB and FBX, `--strip`, `--frames` and the collision check all read the same motion.

use crate::anim::{Quat, axis_angle, mul, rotate, to_euler_xyz};
use crate::diag::{Diag, nearest};
use crate::expr::{self, Scope};
use crate::gear;
use crate::lang::fmt_num;
use crate::math::{Aabb, V3, Xf, v3};
use crate::pipeline::Model;
use crate::scene::{Op, Part, Scene};
use std::collections::HashMap;
use std::sync::Arc;

/// Longest clip in seconds and most turns in one loop.
pub const MAX_SECS: f32 = 600.0;
pub const MAX_TURNS: f32 = 250.0;
const DEFAULT_SECS: f32 = 2.0;
const FPS: f64 = 24.0;

// ---------------------------------------------------------------- as written

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Hinge,
    Slide,
    Spin,
    Link,
}

/// Where the axis goes through: a point, or sides of the part's box (`at=left,top`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Point(V3),
    Side([i8; 3]),
}

/// `by=EXPR` with the variables of its line.
#[derive(Clone, Debug)]
pub struct Formula {
    pub src: Arc<str>,
    pub vars: Arc<HashMap<String, f64>>,
}

/// One `joint` line before the parts are known.
#[derive(Clone, Debug)]
pub struct Line {
    pub part: String,
    pub word: Word,
    pub axis: Option<V3>,
    pub at: Option<Spot>,
    pub pin: Option<V3>,
    pub end: Option<V3>,
    pub with: Option<String>,
    /// second part of a `link`
    pub to_part: Option<String>,
    pub ratio: Option<f32>,
    pub from: f32,
    pub to: Option<f32>,
    pub turns: Option<f32>,
    pub by: Option<Formula>,
    pub lift: Option<f32>,
    pub lobes: f32,
    pub clip: Option<String>,
    pub secs: Option<f32>,
    pub once: bool,
    /// place of the line (a `joint` inside a def that was placed somewhere)
    pub outer: Xf,
    pub line: u32,
    pub col: u32,
    pub file: Arc<str>,
    /// the other parts of the loop row the line stands behind: it moves every one of them
    pub row: Vec<String>,
    /// set when the line is meant for one more copy of its part
    pub copy: Option<crate::joints::Copy>,
}

// ---------------------------------------------------------------- resolved

/// The value of a joint over one loop: degrees, or metres for a slide.
#[derive(Clone, Debug)]
pub enum Drive {
    /// there and back again, or only there (`once`)
    To {
        from: f32,
        to: f32,
        once: bool,
    },
    Turns(f32),
    By(Formula),
    /// follows another joint
    With {
        joint: usize,
        ratio: f32,
    },
    /// lifted `lobes` times per turn of the cam
    Cam {
        joint: usize,
        lift: f32,
        lobes: f32,
    },
    /// slides so that a rod from `pin` on the crank to the point of the joint keeps its length
    Crank {
        part: String,
        pin: V3,
    },
    /// a rod from `pin` on part `a` to `end` on part `b`
    Link {
        a: String,
        pin: V3,
        b: String,
        end: V3,
    },
}

#[derive(Clone, Debug)]
pub struct Joint {
    pub part: String,
    pub slide: bool,
    pub axis: V3,
    pub at: V3,
    pub drive: Drive,
    /// size of the used model around it: metres of a slide are scaled by it
    pub gain: f32,
    pub clip: Arc<str>,
    pub line: u32,
    pub file: Arc<str>,
}

/// One `camera` line: a place of the film camera at `t` (0..1 of the film).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamKey {
    pub t: Option<f32>,
    pub eye: V3,
    pub look: V3,
    /// degrees from the bottom to the top of the picture
    pub fov: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Motion {
    pub joints: Vec<Joint>,
    /// clips in the order they were written, with their length in seconds
    pub clips: Vec<(Arc<str>, f32)>,
    pub cams: Vec<CamKey>,
    /// `camera orbit ...`: become `cams` as soon as the size of the model is known
    pub moves: Vec<crate::moves::CamMove>,
    /// how far the parts get with `explode`, the camera has to see it
    pub reach: Option<crate::math::Aabb>,
    /// `camera ... secs=8`
    pub cam_secs: Option<f32>,
    /// `joint` lines on creature bones: clips on a skin, not on nodes
    pub bones: Vec<crate::creature::joints::BoneJoint>,
    /// what was put right in the `joint` lines
    pub said: Vec<String>,
}

impl Motion {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.cams.is_empty() && self.moves.is_empty() && self.bones.is_empty()
    }
    pub fn secs(&self, clip: &str) -> f32 {
        self.clips.iter().find(|c| &*c.0 == clip).map_or(DEFAULT_SECS, |c| c.1)
    }
    fn clip(&mut self, name: &Arc<str>, secs: Option<f32>) {
        match self.clips.iter_mut().find(|c| c.0 == *name) {
            Some(c) => c.1 = secs.unwrap_or(c.1),
            None => self.clips.push((name.clone(), secs.unwrap_or(DEFAULT_SECS))),
        }
    }
    /// The joints of a used model in their new place: `names` old -> new part name.
    pub fn place(&mut self, of: &Motion, at: &Xf, names: &HashMap<&str, String>) {
        let size = at.det().abs().cbrt();
        let flip = at.det().signum();
        let first = self.joints.len();
        let name = |n: &String| names.get(n.as_str()).unwrap_or(n).clone();
        for j in &of.joints {
            let drive = match &j.drive {
                Drive::With { joint, ratio } => {
                    let k = match (j.slide, of.joints[*joint].slide) {
                        (true, false) => size,
                        (false, true) => 1.0 / size,
                        _ => 1.0,
                    };
                    Drive::With { joint: joint + first, ratio: ratio * k }
                }
                Drive::Cam { joint, lift, lobes } => Drive::Cam { joint: joint + first, lift: *lift, lobes: *lobes },
                Drive::Crank { part, pin } => Drive::Crank { part: name(part), pin: at.apply(*pin) },
                Drive::Link { a, pin, b, end } => {
                    Drive::Link { a: name(a), pin: at.apply(*pin), b: name(b), end: at.apply(*end) }
                }
                d => d.clone(),
            };
            let axis = at.dir(j.axis).norm() * if j.slide { 1.0 } else { flip };
            let part = name(&j.part);
            self.clip(&j.clip, of.clips.iter().find(|c| c.0 == j.clip).map(|c| c.1));
            self.joints.push(Joint { part, axis, at: at.apply(j.at), drive, gain: j.gain * size, ..j.clone() });
        }
    }
}

// ---------------------------------------------------------------- joint lines -> joints

/// Box of a part from the numbers of its shapes.
pub fn part_box(p: &Part) -> Aabb {
    let mut b = Aabb::EMPTY;
    for body in p.bodies.iter().filter(|b| b.op == Op::Add) {
        for c in &body.copies {
            b = b.union(&body.prim.local_bounds().transform(c));
        }
    }
    b
}

/// The gears of a part where they stand now.
pub fn gears(p: &Part) -> Vec<gear::Placed> {
    let mine = p.bodies.iter().filter(|b| b.op == Op::Add);
    mine.filter_map(|b| Some(gear::Placed::new(b.gear?, b.copies.first()?))).collect()
}

/// A rotation around an axis through a point.
pub(crate) fn about(at: V3, axis: V3, deg: f32) -> Xf {
    let q = axis_angle(axis, deg);
    let m = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)].map(|d| rotate(q, d));
    let m = [[m[0].x, m[1].x, m[2].x], [m[0].y, m[1].y, m[2].y], [m[0].z, m[1].z, m[2].z]];
    Xf::translate(at).then(&Xf { m, t: V3::ZERO }).then(&Xf::translate(-at))
}

/// Turns the teeth of the gear at `g` by the phase (a rack moves along itself).
fn set_phase(p: &mut Part, g: &gear::Placed, by: f32) {
    if by.abs() < 1e-7 {
        return;
    }
    let x = if g.gear.kind == gear::Kind::Rack { Xf::translate(g.zero * by) } else { about(g.at, g.axis, by) };
    if let Some(of) = &mut p.of {
        // meshed once for all its places: the whole part turns
        of.at = x.then(&of.at);
        p.bodies.iter_mut().flat_map(|b| b.copies.iter_mut()).for_each(|c| *c = x.then(c));
        return;
    }
    for b in p.bodies.iter_mut().filter(|b| b.gear == Some(g.gear)) {
        if b.copies.first().is_some_and(|c| (c.t - g.at).len() < 1e-6) {
            b.copies.iter_mut().for_each(|c| *c = x.then(c));
        }
    }
}

fn metres(v: f32) -> String {
    if v < 1.0 {
        format!("{} cm", fmt_num((v * 1000.0).round() / 10.0))
    } else {
        format!("{} m", fmt_num((v * 100.0).round() / 100.0))
    }
}

fn mm(v: f32) -> String {
    let v = v * 1000.0;
    fmt_num(if v.abs() >= 10.0 { v.round() } else { (v * 100.0).round() / 100.0 })
}

/// The meshing gears of two parts: the pair on one level whose distance fits best.
fn pair(a: &Part, b: &Part) -> Option<(gear::Placed, gear::Placed)> {
    let mut best: Option<(f32, gear::Placed, gear::Placed)> = None;
    for ga in gears(a) {
        for gb in gears(b) {
            let side = (gb.at - ga.at).dot(ga.axis).abs() - (ga.gear.width * ga.scale + gb.gear.width * gb.scale) / 2.0;
            let off = gear::mesh(&ga, &gb).map_or(1e6, |m| m.gap.abs()) + side.max(0.0) * 10.0;
            if best.as_ref().is_none_or(|b| off < b.0) {
                best = Some((off, ga, gb));
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}

/// Everything `joint` lines need from the finished parts: axes, ratios, the phase of the gears.
/// Joints of used models are already in `scene.motion`.
pub fn resolve(scene: &mut Scene, lines: Vec<Line>, diags: &mut Vec<Diag>) {
    if lines.is_empty() {
        return;
    }
    let names: Vec<String> = scene.parts.iter().map(|p| p.name.clone()).collect();
    let find = |l: &Line, n: &str| -> Result<usize, Diag> {
        names.iter().position(|p| p == n).ok_or_else(|| {
            let hint = match nearest(n, names.iter().map(|s| s.as_str())) {
                Some(s) => format!("did you mean {s}?"),
                None => format!("parts: {}", names.iter().take(12).cloned().collect::<Vec<_>>().join(" ")),
            };
            Diag::error(&l.file, l.line, l.col, format!("joint: no part '{n}'"), hint)
        })
    };
    let alive = scene.humans.first().map(|h| h.name.clone()).or(scene.creatures.first().map(|c| c.name.clone()));
    let first = scene.motion.joints.len();
    let l_file = lines[0].file.clone();
    let mut good: Vec<Line> = Vec::new();
    for l in lines {
        let r = find(&l, &l.part).and_then(|i| {
            for other in l.to_part.iter().chain(l.with.iter().filter(|_| l.word == Word::Link)) {
                find(&l, other)?;
            }
            Ok(i)
        });
        match r {
            Ok(i) => {
                let clip: Arc<str> = l.clip.as_deref().unwrap_or("Motion").into();
                scene.motion.clip(&clip, l.secs);
                let j = joint(&scene.parts, i, &l, clip, &mut scene.motion.said);
                scene.motion.joints.push(j);
                good.push(l);
            }
            // no such part: a creature may have a bone of that name
            Err(d) => match (!names.contains(&l.part))
                .then(|| crate::creature::joints::take(&scene.creatures, &mut scene.motion, &l))
                .flatten()
            {
                Some(said) => diags.extend(said),
                // people and animals bring their own clips: a walk written by hand is not needed
                None if alive.is_some() && nearest(&l.part, names.iter().map(|s| s.as_str())).is_none() => {
                    let who = alive.as_deref().unwrap_or_default();
                    let msg = format!("joint {}: not a part; {who} already moves by itself, line skipped", l.part);
                    diags.push(Diag::warn(&d.file, d.line, msg));
                }
                None => diags.push(d),
            },
        }
    }
    // those that follow another one, drivers first
    let mut done: Vec<bool> = good.iter().map(|l| l.with.is_none()).collect();
    loop {
        let mut moved = false;
        for k in 0..good.len() {
            if done[k] {
                continue;
            }
            let l = &good[k];
            let with = l.with.as_deref().unwrap_or("");
            let joints = &scene.motion.joints;
            let moves = |n: &str| (0..joints.len()).find(|&j| joints[j].part == n && j != first + k);
            // the second gear on a shaft has no joint of its own: it turns with its parent
            let mut on = scene.parts.iter().find(|p| p.name == with);
            let mut found = moves(with);
            for _ in 0..8 {
                let Some(up) = on.and_then(|p| p.parent.as_deref()).filter(|_| found.is_none()) else { break };
                found = moves(up);
                on = scene.parts.iter().find(|p| p.name == up);
            }
            let Some(o) = found else {
                // a rod can hang on a part that stands still
                if l.word != Word::Link {
                    diags.push(find(l, with).err().unwrap_or_else(|| {
                        let msg = format!("joint: '{with}' does not move, nothing to follow");
                        Diag::error(&l.file, l.line, l.col, msg, format!("joint {with} spin turns=1"))
                    }));
                }
                (done[k], moved) = (true, true);
                continue;
            };
            if o < first || done[o - first] {
                follow(scene, first + k, o, l, diags);
                (done[k], moved) = (true, true);
            }
        }
        if !moved {
            break;
        }
    }
    if let Some(l) = good.iter().zip(&done).find(|(_, d)| !**d).map(|(l, _)| l) {
        let msg = format!("joint: '{}' and '{}' wait for each other", l.part, l.with.as_deref().unwrap_or(""));
        diags.push(Diag::error(&l.file, l.line, l.col, msg, "one of them needs turns=, to= or by="));
    }
    let mut said = std::mem::take(&mut scene.motion.said);
    crate::joints::take_along(scene, first, &mut said);
    crate::joints::open_outward(scene, first, &mut said);
    for (line, part, a, b) in crate::joints::left_behind(scene, first) {
        let msg = format!("{part} stays still while {a} and {b} move");
        let mut d = Diag::warn(&l_file, line, msg);
        d.hint = format!("write: part {part} parent={a}");
        diags.push(d);
    }
    scene.motion.said = said;
    formulas(scene, first, diags);
    for j in &scene.motion.joints[first..] {
        if matches!(j.drive, Drive::To { from, to, .. } if from == to) {
            let way = if j.slide { "to=0.2" } else { "to=90" };
            let msg = format!("joint {} moves nothing: write {way}", j.part);
            diags.push(Diag::warn(&l_file, j.line, msg));
        }
    }
    // the part turns around the point of its joint in a game too
    for j in &scene.motion.joints[first..] {
        if let Some(p) = scene.parts.iter_mut().find(|p| p.name == j.part)
            && p.pivot.is_none()
            && !j.slide
        {
            p.pivot = Some(j.at);
        }
    }
}

/// Tries every formula once, so a mistake is an error of its line.
fn formulas(scene: &Scene, first: usize, diags: &mut Vec<Diag>) {
    for j in &scene.motion.joints[first..] {
        let Drive::By(f) = &j.drive else { continue };
        for t in [0.0, 0.37] {
            if let Err(e) = expr::eval(&f.src, &At { t, vars: &f.vars }) {
                let msg = format!("joint: by={}: {}", f.src, e.msg);
                diags.push(Diag::error(&j.file, j.line, 1, msg, format!("{} (t runs from 0 to 1)", e.hint)));
                break;
            }
        }
    }
}

/// A joint on its own: axis, point and what moves it (one that follows is finished by [`follow`]).
fn joint(parts: &[Part], i: usize, l: &Line, clip: Arc<str>, said: &mut Vec<String>) -> Joint {
    let p = &parts[i];
    let b = part_box(p);
    let b = if b.is_empty() { Aabb { min: V3::ZERO, max: V3::ZERO } } else { b };
    let gear = gears(p).first().copied();
    let size = b.size();
    let slide = l.word == Word::Slide;
    let thin = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
    // where the point or the sides are meant, for a copy of the part mirrored or moved there
    let mirrored = l.copy.is_some_and(|c| c.mirrored);
    let spot = match l.at {
        Some(Spot::Side(s)) if mirrored => Some(Spot::Side([-s[0], s[1], s[2]])),
        Some(Spot::Point(q)) => {
            let q = l.outer.apply(q);
            Some(Spot::Point(match l.copy {
                Some(c) if c.mirrored => v3(c.from.x + c.to.x - q.x, q.y, q.z),
                Some(c) => q + (c.to - c.from),
                None => q,
            }))
        }
        s => s,
    };
    let (mut side, mut point) = match spot {
        Some(Spot::Side(s)) => (Some(s), None),
        Some(Spot::Point(q)) => (None, Some(q)),
        None => (None, None),
    };
    let hinge = l.word == Word::Hinge && l.by.is_none() && l.turns.is_none() && l.with.is_none();
    // the axis of a hinge that names none lies along the edge it hangs on
    let (usual, edge) = crate::joints::hinge_axis(&p.name, &b, side, point.or(p.pivot));
    let mut axis = match (l.axis, l.word, gear) {
        (Some(a), ..) => l.outer.dir(a).norm() * if slide { 1.0 } else { l.outer.det().signum() },
        (None, Word::Slide, Some(g)) if g.gear.kind == gear::Kind::Rack => g.zero,
        (None, Word::Slide, _) => l.outer.dir(thin[2]).norm(),
        (None, Word::Hinge, None) if hinge => {
            if point.is_none() && p.pivot.is_none() {
                side = side.or(edge);
            }
            usual
        }
        (None, Word::Hinge, None) => l.outer.dir(thin[1]).norm(),
        (None, _, Some(g)) => g.axis,
        // a wheel or a fan is flat: it turns around its short side
        _ => {
            let s = size.arr();
            thin[(0..3).rev().min_by(|&i, &k| s[i].total_cmp(&(s[k] * 0.999))).unwrap_or(2)]
        }
    };
    if hinge && crate::joints::in_plane(&p.name, &b, axis, side) {
        axis = usual;
        said.push(format!("{} {} opens around its edge, not inside its own plane", l.line, p.name));
    }
    let shown = size.max_elem().max(1e-3);
    // a wheel on an axle along X must not turn like a turntable
    if l.word == Word::Spin && l.axis.is_some() && gear.is_none() {
        let s = size.arr();
        let flat = (0..3).min_by(|&i, &k| s[i].total_cmp(&s[k])).unwrap_or(2);
        let (u, v) = (s[(flat + 1) % 3], s[(flat + 2) % 3]);
        let round = s[flat] < 0.7 * u.min(v) && (u - v).abs() < 0.08 * u.max(v);
        let n = p.name.to_ascii_lowercase();
        let wheel = ["wheel", "tire", "tyre", "fan", "rotor", "prop", "blade"].iter().any(|w| n.contains(w));
        if round && wheel && axis.arr()[flat].abs() < 0.1 {
            axis = thin[flat];
            let k = ["x", "y", "z"][flat];
            said.push(format!("{} {} spins around {k}, as it lies", l.line, p.name));
        }
    }
    // a point in the air, beside the part and every other one
    if hinge && let Some(q) = point {
        let far = crate::joints::misses(&b, q, axis);
        let lone = parts.iter().enumerate().all(|(k, o)| {
            let other = part_box(o);
            k == i || other.is_empty() || crate::joints::misses(&other, q, axis) > shown * 0.1
        });
        // a door or a lid hangs at its own edge, also when the point lies on something else
        let across = (size - size.mul(axis.abs())).max_elem();
        if (far > shown * 0.15 && lone) || (crate::joints::opens(&p.name) && far > across * 0.3) {
            point = None;
            side = crate::joints::hinge_axis(&p.name, &b, None, None).1.or(Some([-1, 0, 0]));
            if axis.x.abs() > 0.9 {
                side = Some([0, 0, -1]);
            } else if axis.z.abs() > 0.9 {
                side = Some([-1, 0, 0]);
            }
            said.push(format!("{} {} hinge at its edge, at= was {} beside it", l.line, p.name, metres(far)));
        }
    }
    let at_side = |s: [i8; 3]| {
        let c = b.center();
        c + size.mul(v3(s[0] as f32, s[1] as f32, s[2] as f32)) * 0.5
    };
    // a door or a lid hangs on the face it opens to, else its other edge would swing into the frame
    let hang = |s: [i8; 3]| {
        let (at, c) = (at_side(s), b.center());
        if !hinge {
            return at;
        }
        let way = axis.cross(c - at).norm() * (l.to.unwrap_or(90.0) - l.from).signum();
        let (thick, long, wide) = (size.dot(way.abs()), (c - at).len() * 2.0, size.dot(axis.abs()));
        let plate = thick * 3.0 < long.min(wide);
        let own = v3(s[0] as f32, s[1] as f32, s[2] as f32).dot(way).abs() > 0.5;
        if plate && !own { at + way * (thick * 0.5) } else { at }
    };
    let at = match (point, side, p.pivot, gear) {
        (Some(q), ..) => q,
        (None, Some(s), ..) => hang(s),
        (None, None, Some(q), _) => q,
        (None, None, None, Some(g)) => g.at,
        // a door hangs on its left side
        _ if l.word == Word::Hinge && axis.y.abs() > 0.9 => hang([if mirrored { 1 } else { -1 }, 0, 0]),
        _ => b.center(),
    };
    // the mirrored copy of a door or a lid turns the other way round
    if mirrored && ((l.word == Word::Hinge && axis.x.abs() < 0.5) || (slide && axis.x.abs() > 0.5)) {
        axis = -axis;
    }
    let drive = if l.word == Word::Link {
        let (a, bp) = (l.with.clone().unwrap_or_default(), l.to_part.clone().unwrap_or_default());
        let put = |q: Option<V3>, to: &str, or: V3| match q {
            Some(q) => l.outer.apply(q),
            None if to == p.name => at,
            None => or,
        };
        // without points: the two ends of the long side
        let s = size.arr();
        let long = (0..3).max_by(|&i, &k| s[i].total_cmp(&s[k])).unwrap_or(1);
        let half = thin[long] * (s[long] * 0.5);
        Drive::Link { pin: put(l.pin, &a, b.center() - half), end: put(l.end, &bp, b.center() + half), a, b: bp }
    } else if let Some(f) = &l.by {
        Drive::By(f.clone())
    } else if let Some(n) = l.turns {
        Drive::Turns(n)
    } else if l.word == Word::Spin && l.to.is_none() {
        Drive::Turns(1.0)
    } else {
        // a drawer comes out most of its depth
        let open = if slide { (size.dot(axis.abs()) * 0.8).max(0.01) } else { 90.0 };
        Drive::To { from: l.from, to: l.to.unwrap_or(open), once: l.once }
    };
    let at = if let Drive::Link { pin, .. } = &drive { *pin } else { at };
    let gain = if slide { l.outer.det().abs().cbrt() } else { 1.0 };
    Joint { part: p.name.clone(), slide, axis, at, drive, gain, clip, line: l.line, file: l.file.clone() }
}

/// Joint `j` follows joint `o`.
fn follow(scene: &mut Scene, j: usize, o: usize, l: &Line, diags: &mut Vec<Diag>) {
    let warn = |diags: &mut Vec<Diag>, m: String| diags.push(Diag::warn(&l.file, l.line, m));
    if l.clip.is_none() {
        let clip = scene.motion.joints[o].clip.clone();
        scene.motion.joints[j].clip = clip;
        let used: Vec<Arc<str>> = scene.motion.joints.iter().map(|j| j.clip.clone()).collect();
        scene.motion.clips.retain(|c| used.contains(&c.0));
    }
    let (me, other) = (scene.motion.joints[j].clone(), scene.motion.joints[o].clone());
    if l.word == Word::Link {
        return;
    }
    if let Some(pin) = l.pin {
        if me.slide {
            scene.motion.joints[j].drive = Drive::Crank { part: other.part, pin: l.outer.apply(pin) };
        } else {
            warn(diags, "pin= belongs to a slide (piston) or a link (rod); ignored".into());
        }
        return;
    }
    if let Some(lift) = l.lift {
        scene.motion.joints[j].drive = Drive::Cam { joint: o, lift, lobes: l.lobes };
        return;
    }
    let mut ratio = l.ratio.unwrap_or(1.0);
    let at = |n: &str| scene.parts.iter().position(|p| p.name == n);
    let with = l.with.as_deref().unwrap_or(&other.part);
    if let (Some(pa), Some(pb)) = (at(with), at(&me.part))
        && let Some((ga, mut gb)) = pair(&scene.parts[pa], &scene.parts[pb])
    {
        let (a, b) = (with, &me.part);
        match gear::mesh(&ga, &gb) {
            Err(e) => warn(diags, format!("{b} and {a}: {e}")),
            Ok(m) => {
                set_phase(&mut scene.parts[pb], &gb, m.phase);
                gb = gb.moved(m.phase);
                let sign = |j: &Joint, g: &gear::Placed| {
                    j.axis.dot(if g.gear.kind == gear::Kind::Rack { g.zero } else { g.axis }).signum()
                };
                if l.ratio.is_none() {
                    ratio = m.ratio * sign(&other, &ga) * sign(&me, &gb);
                }
                let (size, want) = (ga.module(), mm(m.want));
                let level =
                    (gb.at - ga.at).dot(ga.axis).abs() - (ga.gear.width * ga.scale + gb.gear.width * gb.scale) / 2.0;
                let deep = gear::depth(&ga, &gb, m.ratio);
                if level > 0.0 {
                    warn(
                        diags,
                        format!("{b} and {a} do not touch: they stand {} mm apart along their axis", mm(level)),
                    );
                } else if m.gap > 0.5 * size {
                    let hint = format!("their distance has to be {want} mm = module * teeth / 2");
                    warn(diags, format!("{b} does not mesh with {a}: {} mm too far away | hint: {hint}", mm(m.gap)));
                } else if deep > 0.01 * size {
                    let hint = format!("their distance has to be {want} mm = module * teeth / 2");
                    let hint = if m.gap.abs() < 0.01 * size { "take more teeth".into() } else { hint };
                    warn(diags, format!("{b} cuts {a} by {} mm all the time | hint: {hint}", mm(deep)));
                }
                let twist = ga.gear.helix + if ga.gear.kind == gb.gear.kind { gb.gear.helix } else { -gb.gear.helix };
                if twist.abs() > 0.1 {
                    let right = if ga.gear.kind == gb.gear.kind { -ga.gear.helix } else { ga.gear.helix };
                    warn(diags, format!("{b} needs helix={} to run with {a}", fmt_num(right)));
                }
            }
        }
    }
    scene.motion.joints[j].drive = Drive::With { joint: o, ratio };
}

// ---------------------------------------------------------------- the motion at a time

/// Where something went: p -> rotate(q, p) + t.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid {
    pub q: Quat,
    pub t: V3,
}

impl Rigid {
    pub const STILL: Rigid = Rigid { q: [0.0, 0.0, 0.0, 1.0], t: V3::ZERO };
    pub fn apply(&self, p: V3) -> V3 {
        rotate(self.q, p) + self.t
    }
    /// self after o.
    pub fn then(&self, o: &Rigid) -> Rigid {
        Rigid { q: mul(self.q, o.q), t: self.apply(o.t) }
    }
    pub fn inverse(&self) -> Rigid {
        let q = [-self.q[0], -self.q[1], -self.q[2], self.q[3]];
        Rigid { q, t: -rotate(q, self.t) }
    }
    /// Turn by `q` that takes the point `from` to `to`.
    fn around(q: Quat, from: V3, to: V3) -> Rigid {
        Rigid { q, t: to - rotate(q, from) }
    }
}

/// Shortest turn from direction `a` to `b`.
fn arc(a: V3, b: V3) -> Quat {
    let (a, b) = (a.norm(), b.norm());
    let c = a.cross(b);
    let w = 1.0 + a.dot(b);
    if w < 1e-6 {
        let side = if a.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
        return axis_angle(a.cross(side), 180.0);
    }
    let n = (c.dot(c) + w * w).sqrt();
    [c.x / n, c.y / n, c.z / n, w / n]
}

/// Degrees of a joint that stands on its own at `t` of its loop (creature bones).
pub(crate) fn alone(d: &Drive, t: f64) -> f64 {
    let v = match d {
        Drive::To { from, to, once } => {
            let e = if *once { t * t * (3.0 - 2.0 * t) } else { 0.5 - 0.5 * (std::f64::consts::TAU * t).cos() };
            *from as f64 + (*to as f64 - *from as f64) * e
        }
        Drive::Turns(n) => 360.0 * *n as f64 * t,
        Drive::By(f) => formula(f, t).unwrap_or(0.0),
        _ => 0.0,
    };
    if v.is_finite() { v.clamp(-36_000.0, 36_000.0) } else { 0.0 }
}

/// A `by=` formula at `t`, or what is wrong with it.
pub(crate) fn formula(f: &Formula, t: f64) -> Result<f64, String> {
    expr::eval(&f.src, &At { t, vars: &f.vars }).map(|v| v.0).map_err(|e| e.msg.to_string())
}

/// Variables of a formula and the time.
struct At<'a> {
    t: f64,
    vars: &'a HashMap<String, f64>,
}

impl Scope for At<'_> {
    fn get(&self, name: &str) -> Option<f64> {
        if name == "t" { Some(self.t) } else { self.vars.get(name).copied() }
    }
    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.vars.keys().cloned().chain(["t".to_string()]).collect();
        v.sort();
        v
    }
}

/// The parts (or nodes) of a model with the joints that move them.
pub struct Rig<'a> {
    m: &'a Motion,
    parent: Vec<Option<usize>>,
    /// joints per part, the outer one first
    own: Vec<Vec<usize>>,
    part: HashMap<&'a str, usize>,
    /// scene point + shift = point of the model
    shift: V3,
}

/// The time (0..1) of a clip; `None`: it does not run.
type When<'a> = &'a dyn Fn(&str) -> Option<f64>;

struct State<'a> {
    when: When<'a>,
    done: Vec<Option<Rigid>>,
    deep: u32,
}

/// `gear_LOD1` is the part `gear`.
fn bare(name: &str) -> &str {
    match name.rsplit_once("_LOD") {
        Some((n, k)) if !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit()) => n,
        _ => name,
    }
}

impl<'a> Rig<'a> {
    pub fn new(nodes: &[(&'a str, Option<usize>)], m: &'a Motion, shift: V3) -> Rig<'a> {
        let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
        for (k, j) in m.joints.iter().enumerate() {
            by.entry(&j.part).or_default().push(k);
        }
        let mut part = HashMap::new();
        for (i, n) in nodes.iter().enumerate() {
            part.entry(bare(n.0)).or_insert(i);
            part.entry(n.0).or_insert(i);
        }
        let own = nodes.iter().map(|n| by.get(n.0).or_else(|| by.get(bare(n.0))).cloned().unwrap_or_default());
        Rig { m, parent: nodes.iter().map(|n| n.1).collect(), own: own.collect(), part, shift }
    }
    pub fn of(model: &'a Model) -> Option<Rig<'a>> {
        let m = model.motion.as_deref().filter(|m| !m.joints.is_empty())?;
        let nodes: Vec<(&str, Option<usize>)> = model.nodes.iter().map(|n| (n.name.as_str(), n.parent)).collect();
        Some(Rig::new(&nodes, m, model.shift))
    }
    /// The nearest part up the tree that has a joint of its own: parts with the same one move as one.
    pub fn mover(&self, mut i: usize) -> Option<usize> {
        for _ in 0..=self.parent.len() {
            if !self.own[i].is_empty() {
                return Some(i);
            }
            i = self.parent[i]?;
        }
        None
    }
    /// The points and axes the part turns around.
    pub fn axes(&self, i: usize) -> impl Iterator<Item = (V3, V3)> + '_ {
        self.own[i].iter().map(|&k| &self.m.joints[k]).filter(|j| !j.slide).map(|j| (j.at + self.shift, j.axis))
    }
    /// Where every part is at `t` (0..1) of a clip, seen from where it was modelled.
    pub fn pose(&self, clip: &str, t: f64) -> Vec<Rigid> {
        self.pose_with(&|c| (c == clip).then_some(t))
    }
    /// Like [`Rig::pose`] with a time of its own for every clip.
    pub fn pose_with(&self, when: When) -> Vec<Rigid> {
        let mut s = State { when, done: vec![None; self.own.len()], deep: 0 };
        (0..self.own.len()).map(|i| self.node(i, &mut s)).collect()
    }
    fn node(&self, i: usize, s: &mut State) -> Rigid {
        if let Some(r) = s.done[i] {
            return r;
        }
        if s.deep > 200 {
            return Rigid::STILL;
        }
        s.deep += 1;
        let up = self.parent[i].map_or(Rigid::STILL, |p| self.node(p, s));
        let r = up.then(&self.own(i, &up, s));
        s.deep -= 1;
        s.done[i] = Some(r);
        r
    }
    /// The move of the joints of part `i` against its parent, which is at `up`.
    fn own(&self, i: usize, up: &Rigid, s: &mut State) -> Rigid {
        let mut r = Rigid::STILL;
        for &k in &self.own[i] {
            let j = &self.m.joints[k];
            if (s.when)(&j.clip).is_none() {
                continue;
            }
            let far = |me: &Self, n: &str, p: V3, s: &mut State| match me.part.get(n) {
                Some(&k) => up.inverse().apply(me.node(k, s).apply(p + me.shift)),
                None => p + me.shift,
            };
            let step = if let Drive::Link { a, pin, b, end } = &j.drive {
                let (p, q) = (far(self, a, *pin, s), far(self, b, *end, s));
                Rigid::around(arc(*end - *pin, q - p), *pin + self.shift, p)
            } else if let Drive::Crank { part, pin } = &j.drive {
                let p = far(self, part, *pin, s);
                let (at, rod) = (j.at + self.shift, (j.at - *pin).len());
                // |at + axis * x - p| = rod, on the side where the piston was modelled
                let w = at - p;
                let half = w.dot(j.axis);
                let root = (half * half - w.dot(w) + rod * rod).max(0.0).sqrt();
                let x = if (j.at - *pin).dot(j.axis) < 0.0 { -half - root } else { -half + root };
                Rigid { t: j.axis * x, ..Rigid::STILL }
            } else {
                let v = self.at(k, s.when);
                if j.slide {
                    Rigid { t: j.axis * v as f32, ..Rigid::STILL }
                } else {
                    Rigid::around(axis_angle(j.axis, (v % 720.0) as f32), j.at + self.shift, j.at + self.shift)
                }
            };
            r = r.then(&step);
        }
        r
    }
    /// Degrees or metres of a joint.
    pub fn value(&self, k: usize, clip: &str, t: f64) -> f64 {
        self.at(k, &|c| (c == clip).then_some(t))
    }
    fn at(&self, k: usize, when: When) -> f64 {
        let j = &self.m.joints[k];
        let Some(t) = when(&j.clip) else { return 0.0 };
        let turn = std::f64::consts::TAU;
        let v = match &j.drive {
            Drive::To { from, to, once } => {
                let e = if *once { t * t * (3.0 - 2.0 * t) } else { 0.5 - 0.5 * (turn * t).cos() };
                (*from as f64 + (*to as f64 - *from as f64) * e) * j.gain as f64
            }
            Drive::Turns(n) => 360.0 * *n as f64 * t * j.gain as f64,
            Drive::By(f) => expr::eval(&f.src, &At { t, vars: &f.vars }).map_or(0.0, |v| v.0) * j.gain as f64,
            Drive::With { joint, ratio } => self.at(*joint, when) * *ratio as f64,
            Drive::Cam { joint, lift, lobes } => {
                let a = self.at(*joint, when).to_radians() * *lobes as f64;
                (0.5 - 0.5 * a.cos()) * *lift as f64 * j.gain as f64
            }
            Drive::Crank { .. } | Drive::Link { .. } => 0.0,
        };
        if v.is_finite() { v } else { 0.0 }
    }
    /// Does the joint turn evenly, so that few keys say it exactly?
    fn even(&self, k: usize) -> bool {
        match &self.m.joints[k].drive {
            Drive::Turns(_) => true,
            Drive::With { joint, .. } => self.even(*joint),
            _ => false,
        }
    }
    /// The most degrees any joint of a clip turns in one loop.
    pub fn way(&self, clip: &str) -> f64 {
        let mine = (0..self.m.joints.len()).filter(|&k| *self.m.joints[k].clip == *clip && !self.m.joints[k].slide);
        mine.map(|k| {
            let v: Vec<f64> = (0..=240).map(|i| self.value(k, clip, i as f64 / 240.0)).collect();
            v.windows(2).map(|w| (w[1] - w[0]).abs()).sum()
        })
        .fold(0.0, f64::max)
    }
    /// Times (0..1) of the keys of a clip.
    pub fn times(&self, clip: &str) -> Vec<f64> {
        let mine: Vec<usize> = (0..self.m.joints.len()).filter(|&k| *self.m.joints[k].clip == *clip).collect();
        let way = self.way(clip);
        let main = |a: V3| a.abs().max_elem() > 0.9999;
        let n = if mine.iter().all(|&k| self.even(k) && main(self.m.joints[k].axis)) {
            (way / 90.0 - 1e-6).ceil().max(1.0)
        } else {
            (self.m.secs(clip) as f64 * FPS).max(way / 15.0).ceil().clamp(12.0, 4000.0).max((way / 90.0).ceil())
        } as usize;
        (0..=n).map(|i| i as f64 / n as f64).collect()
    }
}

/// The keys of one node, relative to its parent.
#[derive(Clone, Debug)]
pub struct Track {
    pub node: usize,
    pub rot: Vec<Quat>,
    pub pos: Option<Vec<V3>>,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub name: String,
    pub times: Vec<f32>,
    pub tracks: Vec<Track>,
}

/// The clips of a model as keys on its nodes.
pub fn clips(model: &Model) -> Vec<Clip> {
    let Some(rig) = Rig::of(model) else { return Vec::new() };
    let mut out = Vec::new();
    for (clip, secs) in &rig.m.clips {
        let mine = |i: &usize| rig.own[*i].iter().any(|&k| rig.m.joints[k].clip == *clip);
        let nodes: Vec<usize> = (0..model.nodes.len()).filter(mine).collect();
        if nodes.is_empty() {
            continue;
        }
        let times = rig.times(clip);
        let rest: Vec<V3> = nodes.iter().map(|&i| model.local_pos(i)).collect();
        let mut tracks: Vec<Track> =
            nodes.iter().map(|&node| Track { node, rot: Vec::new(), pos: Some(Vec::new()) }).collect();
        for &t in &times {
            let pose = rig.pose(clip, t);
            for (tr, &i) in tracks.iter_mut().zip(&nodes) {
                let up = model.nodes[i].parent.map_or(Rigid::STILL, |p| pose[p]);
                let own = up.inverse().then(&pose[i]);
                let from = model.nodes[i].parent.map_or(V3::ZERO, |p| model.nodes[p].pos);
                let mut q = own.q;
                if tr.rot.last().is_some_and(|l: &Quat| (0..4).map(|k| l[k] * q[k]).sum::<f32>() < -1e-3) {
                    q = q.map(|v| -v);
                }
                tr.rot.push(q);
                if let Some(p) = &mut tr.pos {
                    p.push(own.apply(model.nodes[i].pos) - from);
                }
            }
        }
        for (tr, rest) in tracks.iter_mut().zip(rest) {
            let size = model.bounds.size().max_elem().max(1e-3);
            if tr.pos.as_ref().is_some_and(|p| p.iter().all(|q| (*q - rest).len() < size * 2e-6)) {
                tr.pos = None;
            }
            if tr.pos.is_some() && tr.rot.iter().all(|q| q[3].abs() > 0.999_999_9) {
                tr.rot.clear();
            }
        }
        let times = times.iter().map(|t| (t * *secs as f64) as f32).collect();
        out.push(Clip { name: clip.to_string(), times, tracks });
    }
    out
}

/// Euler angles (XYZ, degrees) of a turn that go on from `prev` without a jump.
pub fn euler_near(q: Quat, prev: [f32; 3]) -> [f32; 3] {
    let near = |v: [f32; 3]| [0, 1, 2].map(|k| v[k] - 360.0 * ((v[k] - prev[k]) / 360.0).round());
    let [x, y, z, w] = q;
    let down = 2.0 * (x * z - y * w);
    if down.abs() > 0.999_99 {
        // straight up or down only the sum of the outer angles counts
        let (r01, r11) = (2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z));
        let v = if down < 0.0 {
            [prev[0], 90.0, prev[0] - r01.atan2(r11).to_degrees()]
        } else {
            [prev[0], -90.0, (-r01).atan2(r11).to_degrees() - prev[0]]
        };
        return near(v);
    }
    let e = to_euler_xyz(q);
    let (a, b) = (near([e.x, e.y, e.z]), near([e.x + 180.0, 180.0 - e.y, e.z + 180.0]));
    let far = |v: &[f32; 3]| (0..3).map(|k| (v[k] - prev[k]).abs()).sum::<f32>();
    if far(&b) < far(&a) { b } else { a }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euler_angles_go_on_through_the_poles() {
        for axis in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)] {
            for step in [90.0, 30.0, -45.0, 7.0f32] {
                let mut prev = [0.0; 3];
                for i in 1..=100 {
                    let e = euler_near(axis_angle(axis, step * i as f32), prev);
                    let want = axis * (step * i as f32);
                    let off = (v3(e[0], e[1], e[2]) - want).len();
                    assert!(off < 0.1, "{axis:?} {step} {i}: {e:?}");
                    prev = e;
                }
            }
        }
    }

    #[test]
    fn rigid_moves_add_up() {
        let a = Rigid::around(axis_angle(v3(1.0, 2.0, 0.5), 40.0), v3(1.0, 0.0, 0.0), v3(0.0, 2.0, 1.0));
        let p = v3(0.3, -0.2, 0.9);
        assert!((a.apply(v3(1.0, 0.0, 0.0)) - v3(0.0, 2.0, 1.0)).len() < 1e-6);
        assert!((a.inverse().apply(a.apply(p)) - p).len() < 1e-6);
        assert!((a.then(&a).apply(p) - a.apply(a.apply(p))).len() < 1e-6);
        let q = arc(v3(0.0, 1.0, 0.0), v3(1.0, 1.0, 0.0));
        assert!((rotate(q, v3(0.0, 1.0, 0.0)) - v3(0.5f32.sqrt(), 0.5f32.sqrt(), 0.0)).len() < 1e-6);
    }
}
