//! Figures with a skeleton use their own clips in a film: they walk or run along a `travel` path
//! with feet that stay on the ground, and breathe when they stand.

use crate::anim::{self, Clip, Quat};
use crate::human::Skin;
use crate::math::{V3, v3};
use crate::motion::Rigid;
use crate::pipeline::Model;

/// One clip of a skeleton, ready to be asked for any moment.
pub struct Gait {
    pub name: &'static str,
    pub secs: f32,
    /// ground covered by one round of the clip in metres
    pub stride: f32,
    rot: Vec<Option<Vec<Quat>>>,
    /// how far a bone leaves its place
    off: Vec<Option<Vec<V3>>>,
}

/// Turn between two turns; the shorter way.
fn mix(a: Quat, b: Quat, k: f32) -> Quat {
    let s = if (0..4).map(|i| a[i] * b[i]).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
    let q: [f32; 4] = std::array::from_fn(|i| a[i] * (1.0 - k) + b[i] * k * s);
    let l = q.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    q.map(|x| x / l)
}

impl Gait {
    fn new(skin: &Skin, c: &Clip, ahead: V3) -> Gait {
        let n = skin.bones.len();
        let mut g =
            Gait { name: c.name, secs: c.duration().max(0.05), stride: 0.0, rot: vec![None; n], off: vec![None; n] };
        for t in &c.tracks {
            let Some(i) = skin.bones.iter().position(|b| b.name == t.bone) else { continue };
            let b = &skin.bones[i];
            let rest = b.head - b.parent.map_or(V3::ZERO, |p| skin.bones[p].head);
            g.off[i] = t.pos.as_ref().map(|p| p.iter().map(|p| *p - rest).collect());
            g.rot[i] = Some(t.rot.clone());
        }
        g.stride = g.ground(skin, ahead);
        g
    }

    /// Turn and shift of bone `i` at share `p` of the clip.
    fn at(&self, i: usize, p: f32) -> (Quat, V3) {
        let p = p.rem_euclid(1.0);
        let place = |n: usize| {
            let x = p * (n - 1) as f32;
            let k = (x as usize).min(n - 2);
            (k, x - k as f32)
        };
        let q = match &self.rot[i] {
            Some(r) if r.len() > 1 => {
                let (k, f) = place(r.len());
                mix(r[k], r[k + 1], f)
            }
            _ => Rigid::STILL.q,
        };
        let o = match &self.off[i] {
            Some(r) if r.len() > 1 => {
                let (k, f) = place(r.len());
                r[k].lerp(r[k + 1], f)
            }
            _ => V3::ZERO,
        };
        (q, o)
    }

    /// One motion per bone at share `p`, for a figure that stands at `base`. `other`: a second
    /// clip, its share and how much of it is mixed in.
    pub fn pose(&self, skin: &Skin, base: V3, p: f32, other: Option<(&Gait, f32, f32)>) -> Vec<Rigid> {
        self.posed(skin, base, p, other, &[])
    }

    /// `over`: more clips and their share of a round, each turning its own bones on top.
    fn posed(
        &self,
        skin: &Skin,
        base: V3,
        p: f32,
        other: Option<(&Gait, f32, f32)>,
        over: &[(&Gait, f32)],
    ) -> Vec<Rigid> {
        let mut out = vec![Rigid::STILL; skin.bones.len()];
        for (i, b) in skin.bones.iter().enumerate() {
            let (mut q, mut o) = self.at(i, p);
            if let Some((g, p, k)) = other {
                let (q2, o2) = g.at(i, p);
                (q, o) = (mix(q, q2, k), o.lerp(o2, k));
            }
            for (g, p) in over {
                q = anim::mul(g.at(i, *p).0, q);
            }
            let parent = b.parent.filter(|p| *p < i).map_or(Rigid::STILL, |p| out[p]);
            let head = b.head + base;
            out[i] = parent.then(&Rigid { q, t: head + o - anim::rotate(q, head) });
        }
        out
    }

    /// How far the lowest foot goes back while the clip runs once: the way the body goes forward.
    fn ground(&self, skin: &Skin, ahead: V3) -> f32 {
        let find = |n: [&str; 2]| -> Vec<usize> {
            n.iter().filter_map(|n| skin.bones.iter().position(|b| b.name == *n)).collect()
        };
        let toes = find(["LeftToes", "RightToes"]);
        let feet = if toes.len() == 2 { toes } else { find(["LeftFoot", "RightFoot"]) };
        const N: usize = 48;
        let at = |k: usize| -> Vec<V3> {
            let pose = self.pose(skin, V3::ZERO, k as f32 / N as f32, None);
            feet.iter().map(|&i| pose[i].apply(skin.bones[i].head)).collect()
        };
        let mut way = 0.0;
        let mut was = at(0);
        for k in 1..=N {
            let now = at(k);
            let low = |j: usize| was[j].y + now[j].y;
            if let Some(j) = (0..feet.len()).min_by(|a, b| low(*a).total_cmp(&low(*b))) {
                way += (was[j] - now[j]).dot(ahead).max(0.0);
            }
            was = now;
        }
        way
    }
}

/// All clips of a skeleton.
pub fn gaits(skin: &Skin, ahead: V3) -> Vec<Gait> {
    anim::human_clips(skin).iter().map(|c| Gait::new(skin, c, ahead)).collect()
}

/// The clips of a figure in a model: its own and those of the scene's `joint` lines.
pub fn gaits_of(model: &Model, skin: &Skin, ahead: V3) -> Vec<Gait> {
    crate::creature::joints::clips(model, skin).iter().map(|c| Gait::new(skin, c, ahead)).collect()
}

/// A walking or standing figure.
pub struct Figure {
    pub node: usize,
    idle: Option<Gait>,
    /// the gait along the path and how often it runs on the whole way
    go: Option<(Gait, f32)>,
    /// where in its breath the figure starts
    start: f32,
    /// `joint` lines on its bones: they turn on top of whatever gait plays
    over: Vec<Gait>,
}

/// Seconds from the last step to standing still.
const STOP: f32 = 0.4;

impl Figure {
    /// `way`: metres and seconds of the path. `None`: a node without clips.
    pub fn new(model: &Model, node: usize, ahead: V3, way: Option<(f32, f32)>) -> Option<Figure> {
        let n = &model.nodes[node];
        let skin = n.skin.as_ref()?;
        let mut all = gaits(skin, ahead);
        let own = model.motion.as_deref().map(|m| crate::creature::joints::extra(m, skin)).unwrap_or_default();
        let over = own.iter().map(|c| Gait::new(skin, c, ahead)).collect();
        let go = way.and_then(|(len, secs)| {
            let speed = |g: &Gait| g.stride / g.secs;
            let find = |name: &str| all.iter().position(|g| g.name == name && g.stride > 1e-3);
            let (walk, run) = (find("Walk")?, find("Run"));
            let fast = run.filter(|&r| len / secs > (speed(&all[walk]) * speed(&all[r])).sqrt());
            let g = all.swap_remove(fast.unwrap_or(walk));
            let rounds = (len / g.stride).round().max(1.0);
            Some((g, rounds))
        });
        let idle = all.into_iter().find(|g| g.name == "Idle");
        if idle.is_none() && go.is_none() {
            return None;
        }
        let h = crate::math::hash32(crate::math::fnv64(n.name.as_bytes()) as u32);
        Some(Figure { node, idle, go, start: (h & 0xffff) as f32 / 65536.0, over })
    }

    pub fn walks(&self) -> bool {
        self.go.is_some()
    }

    /// Bone motions at second `t` of a film of `total` seconds; `u`: share of the path, `ends`: the
    /// seconds it takes, if it ends.
    pub fn at(&self, model: &Model, t: f32, total: f32, u: f32, ends: Option<f32>) -> Vec<Rigid> {
        let n = &model.nodes[self.node];
        let Some(skin) = &n.skin else { return Vec::new() };
        let breath = |g: &Gait| self.start + t / total * (total / g.secs).round().max(1.0);
        let over: Vec<(&Gait, f32)> = self.over.iter().map(|g| (g, t / g.secs)).collect();
        match (&self.go, &self.idle) {
            (Some((g, rounds)), idle) => {
                let p = u * rounds;
                let after = ends.map_or(0.0, |s| ((u - 1.0) * s / STOP + 0.5).clamp(0.0, 1.0));
                let k = after * after * (3.0 - 2.0 * after);
                let rest = idle.as_ref().filter(|_| k > 0.0).map(|i| (i, breath(i), k));
                g.posed(skin, n.pos, if ends.is_some() { p.min(*rounds) } else { p }, rest, &over)
            }
            (None, Some(i)) => i.posed(skin, n.pos, breath(i), None, &over),
            _ => Vec::new(),
        }
    }
}

/// The model with one figure bent as in share `p` of a clip.
pub fn bent(model: &Model, node: usize, g: &Gait, p: f32) -> Model {
    let mut out = model.clone();
    let n = &mut out.nodes[node];
    let Some(skin) = n.skin.clone() else { return out };
    let bones = g.pose(&skin, V3::ZERO, p, None);
    for m in n.prims.iter_mut().map(|p| &mut p.mesh) {
        let w = skin.weights_for(&m.pos);
        bend(&bones, &w, &mut m.pos, &mut m.nrm);
    }
    out
}

/// The model as its preview shows it: a person still in the T-pose lets the arms hang. The files
/// keep the T-pose, which games want.
pub fn standing(model: &Model) -> std::borrow::Cow<'_, Model> {
    let mut out = std::borrow::Cow::Borrowed(model);
    for (i, n) in model.nodes.iter().enumerate() {
        let Some(skin) = &n.skin else { continue };
        if !skin.extra.pose.is_empty() || !skin.bones.iter().any(|b| b.name == "LeftArm") {
            continue;
        }
        let ahead = heading(skin).unwrap_or(v3(0.0, 0.0, 1.0));
        if let Some(idle) = gaits(skin, ahead).into_iter().find(|g| g.name == "Idle") {
            out = std::borrow::Cow::Owned(bent(&out, i, &idle, 0.0));
        }
    }
    // the picture is framed by the bounds, and the arms no longer reach out
    if let std::borrow::Cow::Owned(m) = &mut out {
        let mut room = crate::math::Aabb::EMPTY;
        for n in &m.nodes {
            n.prims.iter().flat_map(|p| &p.mesh.pos).for_each(|p| room.add(*p + n.pos));
        }
        m.bounds = room;
    }
    out
}

/// Moves points and normals with their bones.
pub fn bend(bones: &[Rigid], weights: &[[(u16, f32); 4]], pos: &mut [V3], nrm: &mut [V3]) {
    for ((p, n), w) in pos.iter_mut().zip(nrm.iter_mut()).zip(weights) {
        let (mut q, mut qn) = (V3::ZERO, V3::ZERO);
        for &(b, k) in w.iter().filter(|w| w.1 > 0.0) {
            let x = bones.get(b as usize).copied().unwrap_or(Rigid::STILL);
            q += x.apply(*p) * k;
            qn += anim::rotate(x.q, *n) * k;
        }
        (*p, *n) = (q, qn.norm());
    }
}

/// Forward direction of a figure, from the line of its back.
pub fn heading(skin: &Skin) -> Option<V3> {
    let find = |n: &str| skin.bones.iter().find(|b| b.name == n).map(|b| b.head);
    let (a, b) = (find("Hips")?, find("Head")?);
    let d = v3(b.x - a.x, 0.0, b.z - a.z);
    (d.len() > 0.05).then(|| d.norm())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(src: &str) -> Model {
        let (m, d) = crate::pipeline::build_model("t.forge", src);
        m.unwrap_or_else(|| panic!("{d:?}"))
    }

    #[test]
    fn a_horse_covers_the_ground_its_hooves_push_back() {
        let m = model("model t\ncreature h horse length=2.4\n");
        let skin = m.nodes.iter().find_map(|n| n.skin.clone()).unwrap();
        let all = gaits(&skin, heading(&skin).unwrap());
        let by = |n: &str| all.iter().find(|g| g.name == n).unwrap();
        let (walk, run) = (by("Walk"), by("Run"));
        assert!((0.6..2.5).contains(&walk.stride), "walk {}", walk.stride);
        assert!(walk.stride / walk.secs < run.stride / run.secs);
        assert!(by("Idle").stride < 0.05, "idle {}", by("Idle").stride);
        // the end of a round is its start
        let (a, b) = (walk.pose(&skin, V3::ZERO, 0.0, None), walk.pose(&skin, V3::ZERO, 1.0, None));
        assert!(a.iter().zip(&b).all(|(a, b)| (a.t - b.t).len() < 1e-4));
    }

    #[test]
    fn a_standing_person_lets_the_arms_hang() {
        let m = model("model t\nhuman h\n");
        let skin = m.nodes.iter().find_map(|n| n.skin.clone()).unwrap();
        let all = gaits(&skin, v3(0.0, 0.0, 1.0));
        let idle = all.iter().find(|g| g.name == "Idle").unwrap().pose(&skin, V3::ZERO, 0.0, None);
        let at = |n: &str| {
            let i = skin.bones.iter().position(|b| b.name == n).unwrap();
            idle[i].apply(skin.bones[i].head)
        };
        let (arm, fore, hand) = (at("LeftArm"), at("LeftForeArm"), at("LeftHand"));
        let elbow = (fore - arm).norm().dot((hand - fore).norm()).acos().to_degrees();
        assert!((8.0..20.0).contains(&elbow), "elbow {elbow}");
        assert!(hand.y < fore.y - 0.15, "the hand hangs");
    }

    #[test]
    fn the_first_word_names_a_creature_also_when_it_means_a_kind() {
        let m = model(
            "model t\ncreature rex horse length=2.4\ncreature mare horse at=3,0,0\ntravel mare path=0,0,0,4,0,0 secs=2\n",
        );
        let names: Vec<_> = m.nodes.iter().filter(|n| n.skin.is_some()).map(|n| n.name.as_str()).collect();
        assert!(names.iter().any(|n| n.starts_with("mare")) && names.iter().any(|n| n.starts_with("rex")), "{names:?}");
    }
}
