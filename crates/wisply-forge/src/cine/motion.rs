//! Where everything of a model is at a second of the film: joints, travels, beating wings and
//! wind. All loops fit the length of the film a whole number of times.

use super::Nature;
use super::gait::Figure;
use crate::anim;
use crate::math::{V3, v3};
use crate::motion::{Rig, Rigid};
use crate::pipeline::Model;
use std::f32::consts::TAU;

/// How one node differs from the way it was built.
#[derive(Clone)]
pub struct NodeMove {
    pub rigid: Rigid,
    /// one motion per skin bone, applied before `rigid`
    pub bones: Option<Vec<Rigid>>,
    pub sway: Option<Sway>,
    /// index into the pools and rivers
    pub water: Option<usize>,
}

#[derive(Clone, Copy)]
pub struct Sway {
    pub base: f32,
    pub height: f32,
    pub amp: f32,
    pub phase: f32,
}

/// A way through points, walked with even speed.
pub struct Path {
    pts: Vec<V3>,
    len: Vec<f32>,
    looped: bool,
}

/// A smooth curve through `p`, `steps` pieces between two points. It never swings back in front
/// of a short piece that stands next to a long one (centripetal Catmull-Rom).
pub fn through(p: &[V3], looped: bool, steps: usize) -> Vec<V3> {
    let mut pts = vec![p.first().copied().unwrap_or(V3::ZERO)];
    let mut on = p.to_vec();
    on.dedup_by(|a, b| (*a - *b).len() < 1e-6);
    if looped && on.len() > 1 && (on[0] - on[on.len() - 1]).len() < 1e-6 {
        on.pop();
    }
    let n = on.len();
    if n < 2 {
        return pts;
    }
    let at = |i: usize| on[i % n];
    let gap = |i: usize| (at(i + 1) - at(i)).len().sqrt();
    // the slope at point i between the piece before and the piece after it
    let slope = |i: usize| {
        let (a, b, c) = (at(i + n - 1), at(i), at(i + 1));
        let (d0, d1) = (gap(i + n - 1), gap(i));
        (b - a) * (1.0 / d0) - (c - a) * (1.0 / (d0 + d1)) + (c - b) * (1.0 / d1)
    };
    let segs = if looped { n } else { n - 1 };
    for i in 0..segs {
        let (b, c, d) = (at(i), at(i + 1), gap(i));
        let chord = (c - b) * (1.0 / d);
        let (first, last) = (!looped && i == 0, !looped && i + 1 == segs);
        let (m0, m1) = match (first, last) {
            (true, true) => (chord, chord),
            (true, false) => (chord * 1.5 - slope(i + 1) * 0.5, slope(i + 1)),
            (false, true) => (slope(i), chord * 1.5 - slope(i) * 0.5),
            (false, false) => (slope(i), slope(i + 1)),
        };
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            pts.push(
                b * (2.0 * t3 - 3.0 * t2 + 1.0)
                    + m0 * ((t3 - 2.0 * t2 + t) * d)
                    + c * (3.0 * t2 - 2.0 * t3)
                    + m1 * ((t3 - t2) * d),
            );
        }
    }
    pts
}

impl Path {
    pub fn new(p: &[V3], looped: bool) -> Path {
        let pts = through(p, looped, 16);
        let mut len = vec![0.0f32];
        for w in pts.windows(2) {
            len.push(len[len.len() - 1] + (w[1] - w[0]).len());
        }
        Path { pts, len, looped }
    }
    pub fn length(&self) -> f32 {
        self.len[self.len.len() - 1]
    }
    /// Place at share `u` of the way.
    pub fn at(&self, u: f32) -> V3 {
        let u = if self.looped { u.rem_euclid(1.0) } else { u.clamp(0.0, 1.0) };
        let s = u * self.length();
        let i = self.len.partition_point(|l| *l < s).clamp(1, self.len.len().max(2) - 1);
        if i >= self.pts.len() {
            return self.pts[0];
        }
        let d = (self.len[i] - self.len[i - 1]).max(1e-6);
        self.pts[i - 1].lerp(self.pts[i], ((s - self.len[i - 1]) / d).clamp(0.0, 1.0))
    }
    /// Direction of travel at `u`, length 1.
    pub fn way(&self, u: f32) -> V3 {
        let e = 0.01;
        let (a, b) = if self.looped { (u - e, u + e) } else { ((u - e).max(0.0), (u + e).min(1.0)) };
        let d = self.at(b) - self.at(a);
        // the ends of a loop share a place
        if d.len() > 1e-6 { d.norm() } else { v3(0.0, 0.0, 1.0) }
    }
}

/// The nodes a name stands for: the node itself, its placed copies and everything that hangs on
/// them.
pub fn nodes_of(model: &Model, name: &str) -> Vec<usize> {
    let prefix = format!("{name}_");
    let own = |n: &str| n == name || n.starts_with(&prefix);
    let mut out = Vec::new();
    for (i, n) in model.nodes.iter().enumerate() {
        let mut k = Some(i);
        let mut steps = 0;
        while let Some(j) = k {
            if own(&model.nodes[j].name) {
                out.push(i);
                break;
            }
            k = model.nodes[j].parent;
            steps += 1;
            if steps > model.nodes.len() {
                break;
            }
        }
        let _ = n;
    }
    out
}

struct Mover {
    nodes: Vec<usize>,
    path: Option<Path>,
    secs: f32,
    /// the point of the moved things that follows the path
    pivot: V3,
    /// heading of the things as built
    ahead: V3,
    flap: f32,
    /// its nodes with legs that walk
    walkers: Vec<Figure>,
}

pub struct Movers<'a> {
    model: &'a Model,
    rig: Option<Rig<'a>>,
    movers: Vec<Mover>,
    sway: Vec<Option<Sway>>,
    water: Vec<Option<usize>>,
    seats: Vec<Seat>,
    /// figures that stand and breathe
    standing: Vec<Figure>,
    /// length of the whole film in seconds
    pub total: f32,
}

/// Forward direction of a figure, from the line of its back.
fn heading(model: &Model, nodes: &[usize]) -> V3 {
    for &i in nodes {
        if let Some(d) = model.nodes[i].skin.as_ref().and_then(|s| super::gait::heading(s)) {
            return d;
        }
    }
    v3(0.0, 0.0, 1.0)
}

impl<'a> Movers<'a> {
    pub fn new(model: &'a Model, n: &Nature, total: f32) -> Movers<'a> {
        let total = total.max(0.05);
        let movers = n
            .travel
            .iter()
            .filter_map(|t| {
                let nodes = nodes_of(model, &t.name);
                if nodes.is_empty() {
                    return None;
                }
                let mut b = crate::math::Aabb::EMPTY;
                for &i in &nodes {
                    let node = &model.nodes[i];
                    model.corners(i).for_each(|p| b.add(p + node.pos));
                }
                let c = b.center();
                let path = (t.path.len() > 1).then(|| {
                    let p: Vec<V3> = t.path.iter().map(|p| *p + model.shift).collect();
                    Path::new(&p, t.looped)
                });
                let (ahead, secs) = (heading(model, &nodes), t.secs.unwrap_or(total).max(0.05));
                // something with wings only walks along a path on the ground
                let low = t.path.iter().all(|p| p.y.abs() < 0.05);
                let way = path.as_ref().filter(|_| t.flap == 0.0).map(|p: &Path| (p.length(), secs));
                let walkers = nodes
                    .iter()
                    .filter(|&&i| low || !winged(model, i))
                    .filter_map(|&i| Figure::new(model, i, ahead, Some(way?)).filter(Figure::walks))
                    .collect();
                Some(Mover {
                    ahead,
                    nodes,
                    path,
                    secs,
                    walkers,
                    pivot: v3(c.x, b.min.y, c.z),
                    flap: if t.flap > 0.0 { (t.flap * total).round().max(1.0) / total } else { 0.0 },
                })
            })
            .collect();
        let mut movers: Vec<Mover> = movers;
        let mut seats = Vec::new();
        for r in &n.rides {
            let mount = nodes_of(model, &r.mount);
            let rider = nodes_of(model, &r.rider);
            seats.extend(seat(model, &rider, &mount));
            if let Some(m) = movers.iter_mut().find(|m| m.nodes.iter().any(|i| mount.contains(i))) {
                m.walkers.retain(|w| !rider.contains(&w.node));
                let new: Vec<usize> = rider.into_iter().filter(|i| !m.nodes.contains(i)).collect();
                m.nodes.extend(new);
            }
        }
        let mut sway = vec![None; model.nodes.len()];
        for (name, amp) in &n.sway {
            for i in nodes_of(model, name) {
                let node = &model.nodes[i];
                let mut b = crate::math::Aabb::EMPTY;
                model.corners(i).for_each(|p| b.add(p + node.pos));
                if !b.is_empty() {
                    let h = crate::math::hash32(crate::math::fnv64(node.name.as_bytes()) as u32);
                    sway[i] = Some(Sway {
                        base: b.min.y,
                        height: b.size().y.max(1e-3),
                        amp: *amp,
                        phase: (h & 0xffff) as f32 / 65536.0 * TAU,
                    });
                }
            }
        }
        let water = model.nodes.iter().map(|node| n.water.iter().position(|w| w.node == node.name)).collect();
        let busy = |i: usize| {
            seats.iter().any(|s| s.node == i) || movers.iter().any(|m| m.path.is_some() && m.nodes.contains(&i))
        };
        let standing = (0..model.nodes.len())
            .filter(|&i| !busy(i))
            .filter_map(|i| Figure::new(model, i, heading(model, &[i]), None))
            .collect();
        Movers { model, rig: Rig::of(model), movers, sway, water, seats, standing, total }
    }

    /// The nodes whose skin is moved by its bones.
    pub fn bent(&self) -> Vec<usize> {
        let walkers = self.movers.iter().flat_map(|m| &m.walkers).chain(&self.standing).map(|f| f.node);
        let wings = self.movers.iter().filter(|m| m.flap > 0.0).flat_map(|m| m.nodes.iter().copied());
        walkers
            .chain(wings.filter(|&i| winged(self.model, i)))
            .chain(self.seats.iter().filter(|s| !s.bones.is_empty()).map(|s| s.node))
            .collect()
    }

    /// All nodes at second `t` of the film.
    pub fn at(&self, t: f32) -> Vec<NodeMove> {
        let n = self.model.nodes.len();
        let none = crate::motion::Motion::default();
        let motion = self.model.motion.as_deref().unwrap_or(&none);
        let pose = self.rig.as_ref().map(|g| crate::film::at_second(g, motion, t as f64));
        let mut out: Vec<NodeMove> = (0..n)
            .map(|i| NodeMove {
                rigid: pose.as_ref().map_or(Rigid::STILL, |p| p[i]),
                bones: None,
                sway: self.sway[i],
                water: self.water[i],
            })
            .collect();
        for f in &self.standing {
            out[f.node].bones = Some(f.at(self.model, t, self.total, 0.0, None));
        }
        for (m, f) in self.movers.iter().flat_map(|m| m.walkers.iter().map(move |f| (m, f))) {
            let looped = m.path.as_ref().is_some_and(|p| p.looped);
            // a loop goes on, any other way ends
            out[f.node].bones = Some(f.at(self.model, t, self.total, t / m.secs, (!looped).then_some(m.secs)));
        }
        for s in &self.seats {
            out[s.node].bones = (!s.bones.is_empty()).then(|| s.bones.clone());
            // the saddle goes with the chest of a walking mount
            let chest = s.chest.and_then(|(i, k)| out[i].bones.as_ref()?.get(k).copied()).unwrap_or(Rigid::STILL);
            out[s.node].rigid = chest.then(&s.place).then(&out[s.node].rigid);
        }
        for m in &self.movers {
            let beat = m.flap * t * TAU;
            if m.flap > 0.0 {
                for &i in &m.nodes {
                    // a rider keeps its seat
                    if let Some(w) = self.wings(i, m.ahead, beat) {
                        out[i].bones = Some(w);
                    }
                }
            }
            let bob = if m.flap > 0.0 { -beat.sin() * 0.08 } else { 0.0 };
            let ride = match &m.path {
                Some(p) => {
                    let u = t / m.secs;
                    let d = p.way(u);
                    // what flies lies in the curve, what walks hardly does
                    let lean = if m.walkers.is_empty() { 1.2 } else { 0.15 };
                    let later = p.way(u + 0.04);
                    let flat = |v: V3| v.x.atan2(v.z).to_degrees();
                    let yaw = flat(d) - flat(m.ahead);
                    let turn = (flat(later) - flat(d) + 540.0).rem_euclid(360.0) - 180.0;
                    let q = anim::mul(
                        anim::axis_angle(v3(0.0, 1.0, 0.0), yaw),
                        anim::mul(
                            anim::axis_angle(
                                v3(0.0, 1.0, 0.0).cross(m.ahead),
                                -d.y.clamp(-1.0, 1.0).asin().to_degrees() * 0.6,
                            ),
                            anim::axis_angle(m.ahead, (turn * lean).clamp(-30.0, 30.0)),
                        ),
                    );
                    let to = p.at(u) + v3(0.0, bob, 0.0);
                    Rigid { q, t: to - anim::rotate(q, m.pivot) }
                }
                None => Rigid { t: v3(0.0, bob, 0.0), ..Rigid::STILL },
            };
            for &i in &m.nodes {
                out[i].rigid = ride.then(&out[i].rigid);
            }
        }
        out
    }

    /// Bone motions of beating wings, `None` for a node without wings.
    fn wings(&self, i: usize, ahead: V3, beat: f32) -> Option<Vec<Rigid>> {
        let node = &self.model.nodes[i];
        let skin = node.skin.as_ref()?;
        skin.bones.iter().find(|b| b.name.ends_with("Wing1"))?;
        let mut out = vec![Rigid::STILL; skin.bones.len()];
        for (k, b) in skin.bones.iter().enumerate() {
            let side = if b.name.starts_with("Left") { 1.0 } else { -1.0 };
            let deg = match b.name.trim_start_matches("Left").trim_start_matches("Right") {
                "Wing1" => 6.0 + 30.0 * beat.sin(),
                "Wing2" => 16.0 * (beat - 0.9).sin(),
                "Wing3" => 14.0 * (beat - 1.6).sin(),
                _ => 0.0,
            };
            let parent = b.parent.filter(|p| *p < k).map_or(Rigid::STILL, |p| out[p]);
            let q = anim::axis_angle(ahead, side * deg);
            let head = b.head + node.pos;
            out[k] = parent.then(&Rigid { q, t: head - anim::rotate(q, head) });
        }
        Some(out)
    }
}

/// A rider of a `ride` line: its legs astride and its place on the back of the mount.
struct Seat {
    node: usize,
    bones: Vec<Rigid>,
    place: Rigid,
    /// node and bone of the mount below the seat
    chest: Option<(usize, usize)>,
}

/// Has the skeleton of a node wings?
fn winged(model: &Model, i: usize) -> bool {
    model.nodes[i].skin.as_ref().is_some_and(|s| s.bones.iter().any(|b| b.name.ends_with("Wing1")))
}

fn bone(model: &Model, nodes: &[usize], name: &str) -> Option<V3> {
    nodes.iter().find_map(|&i| {
        let node = &model.nodes[i];
        node.skin.as_ref()?.bones.iter().find(|b| b.name == name).map(|b| b.head + node.pos)
    })
}

/// The top of the back of the mount, over its chest.
fn back(model: &Model, mount: &[usize]) -> V3 {
    let world = |i: usize| {
        let node = &model.nodes[i];
        model.corners(i).map(move |p| p + node.pos)
    };
    let mut b = crate::math::Aabb::EMPTY;
    mount.iter().flat_map(|&i| world(i)).for_each(|p| b.add(p));
    let c = bone(model, mount, "Chest").unwrap_or_else(|| b.center());
    let r = b.size().len() * 0.025;
    let top = mount
        .iter()
        .flat_map(|&i| world(i))
        .filter(|p| (p.x - c.x).hypot(p.z - c.z) < r)
        .fold(f32::MIN, |m, p| m.max(p.y));
    v3(c.x, if top > f32::MIN { top } else { b.max.y }, c.z)
}

/// The shortest turn from one direction to another.
fn between(a: V3, b: V3) -> anim::Quat {
    let mut axis = a.cross(b);
    let deg = axis.len().atan2(a.dot(b)).to_degrees();
    if axis.len() < 1e-5 {
        // the same or the opposite way: any axis across will do
        axis = a.cross(if a.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) });
    }
    anim::axis_angle(axis.norm(), deg)
}

/// A figure with a skeleton is bent into the saddle; anything else is only set on the back.
fn seat(model: &Model, rider: &[usize], mount: &[usize]) -> Vec<Seat> {
    if rider.is_empty() || mount.is_empty() {
        return Vec::new();
    }
    let hips = bone(model, rider, "Hips").unwrap_or_else(|| {
        let mut b = crate::math::Aabb::EMPTY;
        for &i in rider {
            let node = &model.nodes[i];
            model.corners(i).for_each(|p| b.add(p + node.pos));
        }
        v3(b.center().x, b.min.y, b.center().z)
    });
    // the left side of the figure, from one hip joint to the other
    let side = match (bone(model, rider, "LeftUpLeg"), bone(model, rider, "RightUpLeg")) {
        (Some(l), Some(r)) => v3(l.x - r.x, 0.0, l.z - r.z).norm(),
        _ => v3(1.0, 0.0, 0.0),
    };
    let up = v3(0.0, 1.0, 0.0);
    let ahead = side.cross(up);
    let turn_to = heading(model, mount);
    let yaw = (turn_to.x.atan2(turn_to.z) - ahead.x.atan2(ahead.z)).to_degrees();
    let q = anim::axis_angle(up, yaw);
    let to = back(model, mount) + up * 0.07;
    let place = Rigid { q, t: to - anim::rotate(q, hips) };

    let chest = mount.iter().find_map(|&i| {
        let skin = model.nodes[i].skin.as_ref()?;
        Some((i, skin.bones.iter().position(|b| b.name == "Chest")?))
    });

    // turns about the side axis and about the line of sight, in degrees
    let bend = |name: &str| -> (f32, f32) {
        let s = if name.starts_with("Left") { 1.0 } else { -1.0 };
        match name.trim_start_matches("Left").trim_start_matches("Right") {
            "Spine" => (14.0, 0.0),
            "Neck" => (-10.0, 0.0),
            "UpLeg" => (-68.0, 32.0 * s),
            "Leg" => (78.0, -20.0 * s),
            "Foot" => (-12.0, 0.0),
            _ => (0.0, 0.0),
        }
    };
    // the arms hang down and reach forward to the reins, from whatever pose the figure was built in
    let reach = |name: &str| -> Option<(String, V3)> {
        let (own, s) = if name.starts_with("Left") { ("Left", 1.0) } else { ("Right", -1.0) };
        let (next, way) = match name.strip_prefix(own)? {
            "Arm" => ("ForeArm", side * (0.2 * s) - up * 0.85 + ahead * 0.5),
            "ForeArm" => ("Hand", side * (-0.18 * s) - up * 0.2 + ahead),
            _ => return None,
        };
        Some((format!("{own}{next}"), way.norm()))
    };
    rider
        .iter()
        .map(|&i| {
            let node = &model.nodes[i];
            let skin = node.skin.as_ref();
            let mut bones = Vec::new();
            if let Some(skin) = skin {
                bones = vec![Rigid::STILL; skin.bones.len()];
                for (k, b) in skin.bones.iter().enumerate() {
                    let (pitch, roll) = bend(&b.name);
                    let parent = b.parent.filter(|p| *p < k).map_or(Rigid::STILL, |p| bones[p]);
                    let head = b.head + node.pos;
                    let to = reach(&b.name)
                        .and_then(|(n, way)| Some((skin.bones.iter().find(|b| b.name == n)?.head - b.head, way)));
                    if let Some((rest, way)) = to {
                        let q = between(rest.norm(), way);
                        let at = anim::rotate(parent.q, head) + parent.t;
                        bones[k] = Rigid { q, t: at - anim::rotate(q, head) };
                        continue;
                    }
                    let q = anim::mul(anim::axis_angle(ahead, roll), anim::axis_angle(side, pitch));
                    bones[k] = parent.then(&Rigid { q, t: head - anim::rotate(q, head) });
                }
            }
            Seat { node: i, bones, place, chest }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_walked_evenly_and_a_loop_closes() {
        let p = Path::new(&[v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(10.0, 0.0, 0.0)], false);
        assert!((p.length() - 10.0).abs() < 1e-3, "a straight way stays straight: {}", p.length());
        let steps: Vec<f32> = (0..10).map(|i| (p.at((i + 1) as f32 / 10.0) - p.at(i as f32 / 10.0)).len()).collect();
        assert!(steps.iter().all(|s| (s - p.length() / 10.0).abs() < 0.05), "{steps:?}");
        assert!((p.at(1.0) - v3(10.0, 0.0, 0.0)).len() < 1e-4);
        let c = Path::new(&[v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), v3(-1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0)], true);
        assert!((c.at(0.0) - c.at(1.0)).len() < 1e-5);
        assert!((c.way(0.0) - v3(0.0, 0.0, 1.0)).len() < 0.05, "{:?}", c.way(0.0));
        let twice = Path::new(&[V3::ZERO, V3::ZERO, v3(2.0, 0.0, 0.0)], false);
        assert!((twice.at(0.5) - v3(1.0, 0.0, 0.0)).len() < 1e-3);
    }
}
