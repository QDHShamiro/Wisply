//! Idle, Walk and Run (Fly for winged kinds) made from the rig itself. The legs are solved
//! backwards from where the feet belong, so a planted foot moves back at one even speed and
//! does not slide once the animal travels at that speed. All clips are in place.

use crate::anim::{Clip, Quat, Track, axis_angle, mul};
use crate::human::Skin;
use crate::math::{V3, smoothstep, v3};
use std::f32::consts::TAU;

/// Keys per clip (the last repeats the first).
const KEYS: usize = 32;

/// A leg seen from the side: points are (forward, up).
#[derive(Clone, Copy)]
struct Leg {
    /// bone indices from the body outwards: upper, lower, foot, toes
    bones: [usize; 4],
    joint: [[f32; 2]; 4],
    /// when its step starts, as a share of the cycle
    phase: f32,
}

struct Rig<'a> {
    skin: &'a Skin,
    fwd: V3,
    side: V3,
}

#[derive(Clone, Copy)]
struct Gait {
    name: &'static str,
    /// length of one cycle for an animal with a 1 m leg
    time: f32,
    /// share of the cycle a foot stays on the ground
    stance: f32,
    /// stride and foot lift as shares of the leg length
    stride: f32,
    lift: f32,
    /// degrees the foot rolls while it swings
    roll: f32,
    bob: f32,
    sway: f32,
}

impl Rig<'_> {
    fn idx(&self, n: &str) -> Option<usize> {
        self.skin.bones.iter().position(|b| b.name == n)
    }
    fn flat(&self, p: V3) -> [f32; 2] {
        [p.dot(self.fwd), p.y]
    }
    fn leg(&self, names: [&str; 4], phase: f32) -> Option<Leg> {
        let mut bones = [0; 4];
        for (i, n) in names.iter().enumerate() {
            bones[i] = self.idx(n)?;
        }
        Some(Leg { bones, joint: bones.map(|i| self.flat(self.skin.bones[i].head)), phase })
    }
}

fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn len(a: [f32; 2]) -> f32 {
    a[0].hypot(a[1])
}

/// Angle of a limb: 0 = straight down, positive = reaching forward.
fn angle(v: [f32; 2]) -> f32 {
    v[0].atan2(-v[1])
}

/// Upper and lower leg angles that put the end of a two-part limb on `target`.
fn solve(root: [f32; 2], target: [f32; 2], a: f32, b: f32, bend: f32) -> (f32, f32) {
    let to = sub(target, root);
    let d = len(to).clamp((a - b).abs() + 1e-4, (a + b) * 0.9995);
    let lift = ((a * a + d * d - b * b) / (2.0 * a * d)).clamp(-1.0, 1.0).acos();
    let upper = angle(to) + bend * lift;
    let knee = [root[0] + upper.sin() * a, root[1] - upper.cos() * a];
    (upper, angle(sub(target, knee)))
}

/// Where the foot (ball) is at time `p` of the cycle, relative to rest: (forward, up, roll).
fn foot(g: &Gait, stride: f32, lift: f32, p: f32) -> (f32, f32, f32) {
    let p = p.rem_euclid(1.0);
    if p < g.stance {
        // on the ground: straight back at constant speed
        (stride * (0.5 - p / g.stance), 0.0, 0.0)
    } else {
        let u = (p - g.stance) / (1.0 - g.stance);
        let s = smoothstep(0.0, 1.0, u);
        (stride * (s - 0.5), lift * (std::f32::consts::PI * u).sin(), (std::f32::consts::PI * u).sin())
    }
}

/// How far the hips must come down so every planted foot stays in reach over the whole stride.
fn crouch(legs: &[Leg], stride: f32) -> f32 {
    let mut drop = 0.0f32;
    for l in legs {
        let [hip, knee, ankle, _] = l.joint;
        let reach = (len(sub(knee, hip)) + len(sub(ankle, knee))) * 0.992;
        for end in [-0.5f32, 0.5] {
            let dx = ankle[0] + stride * end - hip[0];
            let have = hip[1] - ankle[1];
            if dx.hypot(have) > reach {
                drop = drop.max(have - (reach * reach - dx * dx).max(0.0).sqrt());
            }
        }
    }
    drop
}

/// Rotations of one leg's four bones (degrees about the side axis) at time `p`.
fn step(l: &Leg, g: &Gait, stride: f32, lift: f32, drop: f32, p: f32) -> [f32; 4] {
    let [hip, knee, ankle, ball] = l.joint;
    let (dx, dy, air) = foot(g, stride, lift, p + l.phase);
    let meta = sub(ball, ankle);
    let rest_meta = angle(meta);
    // the foot folds back while it swings
    let meta_now = rest_meta - g.roll.to_radians() * air;
    let target = [ball[0] + dx, ball[1] + dy];
    let ankle_now = [target[0] - meta_now.sin() * len(meta), target[1] + meta_now.cos() * len(meta)];
    let (a, b) = (len(sub(knee, hip)), len(sub(ankle, knee)));
    let line = sub(ankle, hip);
    let k = sub(knee, hip);
    // the knee keeps bending the way it does at rest
    let bend = if line[0] * k[1] - line[1] * k[0] >= 0.0 { 1.0 } else { -1.0 };
    let root = [hip[0], hip[1] - drop];
    let (upper, lower) = solve(root, ankle_now, a, b, bend);
    let world = [
        upper - angle(k),
        lower - angle(sub(ankle, knee)),
        meta_now - rest_meta,
        // toes stay level while the foot is down and curl a little in the air
        -g.roll.to_radians() * 0.6 * air,
    ];
    // a forward swing is a negative turn about the side axis; each bone turns within its parent
    let mut parent = 0.0;
    world.map(|w| {
        let local = -(w - parent);
        parent = w;
        local.to_degrees()
    })
}

struct Writer<'a> {
    rig: Rig<'a>,
    times: Vec<f32>,
    tracks: Vec<Track>,
}

impl Writer<'_> {
    fn add(&mut self, bone: usize, rot: impl Fn(f32) -> Quat) {
        let rot = (0..=KEYS).map(|i| rot((i % KEYS) as f32 / KEYS as f32)).collect();
        self.tracks.push(Track { bone: self.rig.skin.bones[bone].name.clone(), rot, pos: None });
    }
    fn add_named(&mut self, name: &str, rot: impl Fn(f32) -> Quat) {
        if let Some(i) = self.rig.idx(name) {
            self.add(i, rot);
        }
    }
}

/// The legs of the rig and their footfall pattern for a gait.
fn legs(r: &Rig, run: bool) -> Vec<Leg> {
    let hind = |s: &str, ph: f32| {
        r.leg([&format!("{s}Thigh"), &format!("{s}Shin"), &format!("{s}Foot"), &format!("{s}Toes")], ph)
    };
    let front = |s: &str, ph: f32| {
        r.leg([&format!("{s}UpperArm"), &format!("{s}Forearm"), &format!("{s}Hand"), &format!("{s}Fingers")], ph)
    };
    let on_four = front_on_ground(r);
    let phases: [f32; 4] = if !on_four {
        [0.0, 0.5, 0.0, 0.0]
    } else if run {
        // a gallop: both hind legs, then both front legs, each pair slightly apart
        [0.0, 0.12, 0.5, 0.62]
    } else {
        // a four-beat walk: left hind, left front, right hind, right front
        [0.0, 0.5, 0.75, 0.25]
    };
    let mut out: Vec<Leg> = [hind("Left", phases[0]), hind("Right", phases[1])].into_iter().flatten().collect();
    if on_four {
        out.extend([front("Left", phases[2]), front("Right", phases[3])].into_iter().flatten());
    }
    out
}

/// Arms that reach (nearly) as far down as the hind feet walk too.
fn front_on_ground(r: &Rig) -> bool {
    let y = |n: &str| r.idx(n).map(|i| r.skin.bones[i].head.y);
    match (y("LeftFingers"), y("LeftToes"), y("Hips")) {
        (Some(hand), Some(toe), Some(hips)) => hand - toe < 0.22 * (hips - toe),
        _ => false,
    }
}

/// Chains like Neck1, Neck2 … as bone indices.
fn chain(r: &Rig, name: &str) -> Vec<usize> {
    (1..40).map_while(|i| r.idx(&format!("{name}{i}"))).collect()
}

/// Neck, head, jaw and tail: slow waves that run down the chains.
fn body_motion(w: &mut Writer, g: &Gait) {
    let (side, up) = (w.rig.side, v3(0.0, 1.0, 0.0));
    let moving = g.stride > 0.0;
    let tail = chain(&w.rig, "Tail");
    let n = tail.len().max(1) as f32;
    let sway = g.sway;
    for (i, &b) in tail.iter().enumerate() {
        let lag = i as f32 / n;
        w.add(b, move |p| {
            let yaw = sway * (TAU * (p - 0.6 * lag)).sin();
            let pitch =
                if moving { 0.35 * sway * (TAU * (2.0 * p - lag)).sin() } else { 0.5 * (TAU * (p - lag)).cos() };
            mul(axis_angle(up, yaw), axis_angle(side, pitch))
        });
    }
    let neck = chain(&w.rig, "Neck");
    let share = 1.0 / neck.len().max(1) as f32;
    for (i, &b) in neck.iter().enumerate() {
        let lag = 0.12 * i as f32;
        w.add(b, move |p| {
            if moving {
                axis_angle(side, 4.0 * share * (TAU * (2.0 * p - lag)).sin())
            } else {
                mul(
                    axis_angle(up, 9.0 * share * (TAU * p).sin()),
                    axis_angle(side, 4.0 * share * (TAU * (p - lag)).sin()),
                )
            }
        });
    }
    w.add_named("Head", move |p| {
        if moving {
            axis_angle(side, -3.0 * (TAU * (2.0 * p - 0.2)).sin())
        } else {
            mul(axis_angle(up, 7.0 * (TAU * p + 0.8).sin()), axis_angle(side, 2.5 * (TAU * 2.0 * p).sin()))
        }
    });
    // positive about the side axis drops the chin
    w.add_named("Jaw", move |p| axis_angle(side, if moving { 1.5 } else { 4.0 * (TAU * p).sin().max(0.0).powi(4) }));
    for s in ["Left", "Right"] {
        w.add_named(&format!("Ear{s}"), move |p| axis_angle(side, 6.0 * (TAU * 3.0 * p).sin().max(0.0).powi(6)));
    }
}

/// Free arms swing against the legs.
fn arm_motion(w: &mut Writer, g: &Gait) {
    // without fingers the arms are folded wings and stay put
    if front_on_ground(&w.rig) || w.rig.idx("LeftFingers").is_none() {
        return;
    }
    let side = w.rig.side;
    let swing = if g.stride > 0.0 { 9.0 } else { 2.0 };
    for (s, ph) in [("Left", 0.5f32), ("Right", 0.0)] {
        w.add_named(&format!("{s}UpperArm"), move |p| axis_angle(side, swing * (TAU * (p + ph)).sin()));
        w.add_named(&format!("{s}Forearm"), move |p| axis_angle(side, 0.7 * swing * (TAU * (p + ph) + 0.9).sin()));
    }
}

/// Wings beat about the forward axis, the outer bones a little late.
fn wing_motion(w: &mut Writer, amp: f32, rest: f32, beats: f32) {
    let fwd = w.rig.fwd;
    for (s, sx) in [("Left", 1.0f32), ("Right", -1.0)] {
        for (i, share) in [1.0f32, 0.55, 0.45].into_iter().enumerate() {
            let lag = 0.13 * i as f32;
            w.add_named(&format!("{s}Wing{}", i + 1), move |p| {
                let fold = if i == 0 { rest } else { 0.0 };
                axis_angle(fwd, sx * (fold + amp * share * (TAU * (beats * p - lag)).sin()))
            });
        }
    }
}

fn gait_clip(skin: &Skin, fwd: V3, g: &Gait) -> Clip {
    let rig = Rig { skin, fwd, side: v3(0.0, 1.0, 0.0).cross(fwd).norm() };
    let run = g.name == "Run";
    let legs = legs(&rig, run);
    let hips = rig.idx("Hips");
    let height = |l: &Leg| l.joint[0][1] - l.joint[3][1];
    let leg = legs.first().map_or(1.0, height).abs().max(1e-3);
    // the step is as long for every leg, so all planted feet share one ground speed
    let reach = legs.iter().map(height).fold(leg, f32::min).abs();
    let (stride, lift) = (g.stride * reach, g.lift * reach);
    // bigger animals move more slowly (pendulum legs)
    let dur = g.time * leg.sqrt().clamp(0.35, 2.6);
    let drop = if g.stride > 0.0 { crouch(&legs, stride) + 0.012 * leg } else { 0.0 };
    let times = (0..=KEYS).map(|i| dur * i as f32 / KEYS as f32).collect();
    let mut w = Writer { rig, times, tracks: Vec::new() };
    let side = w.rig.side;
    let body_drop = move |p: f32| {
        if g.stride > 0.0 {
            // lowest at the bottom of each footfall
            drop + g.bob * leg * (TAU * p).cos().powi(2)
        } else {
            0.004 * leg * (1.0 - (TAU * p).cos())
        }
    };
    if let Some(h) = hips {
        let rest = skin.bones[h].head - skin.bones[h].parent.map_or(V3::ZERO, |x| skin.bones[x].head);
        let pos = (0..=KEYS).map(|i| rest - v3(0.0, body_drop((i % KEYS) as f32 / KEYS as f32), 0.0)).collect();
        w.tracks.push(Track { bone: "Hips".into(), rot: vec![axis_angle(side, 0.0); KEYS + 1], pos: Some(pos) });
    }
    for l in &legs {
        let frames: Vec<[f32; 4]> = (0..=KEYS)
            .map(|i| {
                let p = (i % KEYS) as f32 / KEYS as f32;
                step(l, g, stride, lift, body_drop(p), p)
            })
            .collect();
        for k in 0..4 {
            let rot = frames.iter().map(|f| axis_angle(side, f[k])).collect();
            w.tracks.push(Track { bone: skin.bones[l.bones[k]].name.clone(), rot, pos: None });
        }
    }
    body_motion(&mut w, g);
    arm_motion(&mut w, g);
    wing_motion(&mut w, if run { 9.0 } else { 2.5 }, 0.0, if run { 2.0 } else { 1.0 });
    Clip { name: g.name, times: w.times, tracks: w.tracks }
}

/// Wings beat, legs tuck up, neck and tail stream out.
fn fly_clip(skin: &Skin, fwd: V3) -> Clip {
    let rig = Rig { skin, fwd, side: v3(0.0, 1.0, 0.0).cross(fwd).norm() };
    let times = (0..=KEYS).map(|i| 1.6 * i as f32 / KEYS as f32).collect();
    let tucked = legs(&rig, false);
    let mut w = Writer { rig, times, tracks: Vec::new() };
    let side = w.rig.side;
    if let Some(h) = w.rig.idx("Hips") {
        let rest = skin.bones[h].head - skin.bones[h].parent.map_or(V3::ZERO, |x| skin.bones[x].head);
        let lift = skin.bones[h].head.y;
        let pos = (0..=KEYS)
            .map(|i| rest + v3(0.0, lift * (0.35 - 0.12 * (TAU * (i % KEYS) as f32 / KEYS as f32).sin()), 0.0))
            .collect();
        w.tracks.push(Track { bone: "Hips".into(), rot: vec![axis_angle(side, 0.0); KEYS + 1], pos: Some(pos) });
    }
    for l in &tucked {
        // trail backwards under the body
        for (k, deg) in [35.0f32, -20.0, 55.0, 30.0].into_iter().enumerate() {
            w.add(l.bones[k], move |p| axis_angle(side, deg + 3.0 * (TAU * p).sin()));
        }
    }
    let gait = Gait { name: "Fly", time: 1.6, stance: 1.0, stride: 0.0, lift: 0.0, roll: 0.0, bob: 0.0, sway: 5.0 };
    body_motion(&mut w, &gait);
    wing_motion(&mut w, 38.0, 6.0, 1.0);
    Clip { name: "Fly", times: w.times, tracks: w.tracks }
}

/// Clips of a creature rig; empty for rigs without creature legs.
pub fn clips(skin: &Skin) -> Vec<Clip> {
    let head = |n: &str| skin.bones.iter().find(|b| b.name == n).map(|b| b.head);
    let (Some(hips), Some(front), Some(_)) = (head("Hips"), head("Head"), head("LeftThigh")) else {
        return Vec::new();
    };
    let d = front - hips;
    let fwd = v3(d.x, 0.0, d.z);
    let fwd = if fwd.len() > 1e-6 { fwd.norm() } else { v3(0.0, 0.0, 1.0) };
    let four = front_on_ground(&Rig { skin, fwd, side: v3(0.0, 1.0, 0.0).cross(fwd).norm() });
    let gaits = [
        Gait { name: "Idle", time: 4.0, stance: 1.0, stride: 0.0, lift: 0.0, roll: 0.0, bob: 0.0, sway: 3.0 },
        Gait {
            name: "Walk",
            time: 1.25,
            stance: if four { 0.66 } else { 0.62 },
            stride: if four { 0.5 } else { 0.62 },
            lift: 0.11,
            roll: 32.0,
            bob: 0.018,
            sway: 3.5,
        },
        Gait {
            name: "Run",
            time: 0.82,
            stance: 0.38,
            stride: if four { 0.6 } else { 0.7 },
            lift: 0.22,
            roll: 60.0,
            bob: 0.04,
            sway: 5.0,
        },
    ];
    let mut out: Vec<Clip> = gaits.iter().map(|g| gait_clip(skin, fwd, g)).collect();
    if skin.bones.iter().any(|b| b.name == "LeftWing1") {
        out.push(fly_clip(skin, fwd));
    }
    out
}
