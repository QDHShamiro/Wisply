//! `joint` lines on the bones of a creature (`joint jaw hinge to=20 clip=Open`): each clip name
//! becomes one more clip on the skin, written to GLB and FBX like Idle and Walk. Film frames bend
//! the skin with the same keys.

use crate::anim::{Clip, Quat, Track, axis_angle, mul};
use crate::diag::Diag;
use crate::human::Skin;
use crate::math::{V3, v3};
use crate::motion::{Drive, Line, Motion, Word};
use crate::pipeline::Model;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// Lines kept per scene: every one costs a track in every export.
const MAX: usize = 64;
const MAX_KEYS: usize = 721;

/// One `joint` line on a creature, before the rig exists.
#[derive(Clone, Debug)]
pub struct BoneJoint {
    pub bones: Vec<String>,
    /// None = the natural axis of the word and the bone
    axis: Option<V3>,
    spin: bool,
    drive: Drive,
    pub clip: Arc<str>,
    pub secs: f32,
}

/// The bones a word means: a group (`tail`, `leftleg`) or one bone by name, any case.
fn pick(word: &str, bones: &[String], legs: usize, bird: bool) -> Vec<String> {
    let w = word.to_ascii_lowercase();
    let (side, group) = match (w.strip_prefix("left"), w.strip_prefix("right")) {
        (Some(g), _) => ("Left", g),
        (_, Some(g)) => ("Right", g),
        _ => ("", w.as_str()),
    };
    let of = |b: &String| -> bool {
        let sided = b.starts_with(side);
        match group {
            "jaw" => b == "Jaw",
            "head" => b == "Head",
            "neck" => b.starts_with("Neck"),
            "tail" => b.starts_with("Tail"),
            // a bird's folded wing hangs on arm bones
            "wing" => sided && (b.ends_with("Wing1") || (bird && b.ends_with("UpperArm"))),
            // `left` alone means the legs of that side; a biped's arms are not legs
            "leg" | "" => sided && (b.ends_with("Thigh") || (legs == 4 && b.ends_with("UpperArm"))),
            _ => false,
        }
    };
    let exact: Vec<String> = bones.iter().filter(|b| b.eq_ignore_ascii_case(word)).cloned().collect();
    if exact.is_empty() { bones.iter().filter(|b| of(b)).cloned().collect() } else { exact }
}

/// The clips every rig of this kind has on its own.
fn built_in(bones: &[String]) -> &'static [&'static str] {
    if bones.iter().any(|b| b.ends_with("Wing1")) { &["Idle", "Walk", "Run", "Fly"] } else { &["Idle", "Walk", "Run"] }
}

/// A `joint` line that names no part. None = no creature bone either (the caller reports that),
/// Some = handled, with what to tell the user.
pub fn take(creatures: &[super::CreatureSpec], motion: &mut Motion, l: &Line) -> Option<Vec<Diag>> {
    let rigs: Vec<(Vec<String>, usize, bool)> = creatures.iter().map(super::bone_names).collect();
    let mut bones: Vec<String> = Vec::new();
    for (names, legs, bird) in &rigs {
        for b in pick(&l.part, names, *legs, *bird) {
            if !bones.contains(&b) {
                bones.push(b);
            }
        }
    }
    let err = |msg: String, hint: String| Some(vec![Diag::error(&l.file, l.line, l.col, msg, hint)]);
    let own = |n: &str| rigs.iter().flat_map(|r| built_in(&r.0)).find(|c| c.eq_ignore_ascii_case(n));
    if bones.is_empty() {
        return own(&l.part).map(|c| {
            vec![Diag::warn(&l.file, l.line, format!("joint {}: the creature has its own clip {c}", l.part))]
        });
    }
    if !matches!(l.word, Word::Hinge | Word::Spin) || l.with.is_some() || l.lift.is_some() || l.pin.is_some() {
        let msg = format!("joint: the bone '{}' can only turn on its own", l.part);
        return err(msg, format!("joint {} hinge to=20 (or by=, turns=)", l.part));
    }
    if let Some(c) = l.clip.as_deref().and_then(own) {
        let msg = format!("joint {}: the creature has its own clip {c}, line skipped", l.part);
        return Some(vec![Diag::warn(&l.file, l.line, msg)]);
    }
    if motion.bones.len() >= MAX {
        return err(format!("joint: more than {MAX} lines on creature bones"), "join some of them".into());
    }
    let spin = l.word == Word::Spin;
    let drive = if let Some(f) = &l.by {
        Drive::By(f.clone())
    } else if let Some(n) = l.turns {
        Drive::Turns(n)
    } else {
        Drive::To { from: l.from, to: l.to.unwrap_or(25.0), once: l.once }
    };
    if let Drive::By(f) = &drive {
        for t in [0.0, 0.37] {
            if let Err(e) = crate::motion::formula(f, t) {
                return err(format!("joint: by={}: {e}", f.src), "t runs from 0 to 1".into());
            }
        }
    }
    let axis = l.axis.map(|a| l.outer.dir(a).norm());
    let clip: Arc<str> = l.clip.as_deref().unwrap_or("Motion").into();
    let secs = l.secs.unwrap_or(2.0).clamp(0.05, 600.0);
    motion.bones.push(BoneJoint { bones, axis, spin, drive, clip, secs });
    Some(Vec::new())
}

/// Clip names are `&'static str`; each distinct one is kept once.
fn keep(name: &str) -> &'static str {
    static SEEN: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = seen.get(name) {
        return s;
    }
    let s: &'static str = Box::leak(name.to_owned().into_boxed_str());
    seen.insert(s);
    s
}

fn creature_rig(skin: &Skin) -> bool {
    skin.bones.iter().all(|b| b.name != "LeftUpLeg")
}

/// Rotation of one bone by one line at `t` of its loop.
fn turn(j: &BoneJoint, skin: &Skin, bone: &str, share: f32, t: f64) -> Quat {
    let head = |n: &str| skin.bones.iter().find(|b| b.name == n).map(|b| b.head);
    let d = head("Head").zip(head("Hips")).map_or(v3(0.0, 0.0, 1.0), |(a, b)| a - b);
    let fwd = v3(d.x, 0.0, d.z);
    let fwd = if fwd.len() > 1e-6 { fwd.norm() } else { v3(0.0, 0.0, 1.0) };
    let up = v3(0.0, 1.0, 0.0);
    let (mut axis, mut sign) = (up.cross(fwd).norm(), 1.0);
    if bone.contains("Wing") {
        // both wings go up together
        (axis, sign) = (fwd, if bone.starts_with("Right") { -1.0 } else { 1.0 });
    } else if j.spin && bone != "Jaw" {
        axis = up;
    }
    if let Some(a) = j.axis {
        (axis, sign) = (a, 1.0);
    }
    axis_angle(axis, sign * share * crate::motion::alone(&j.drive, t) as f32)
}

/// Degrees per key stay small, so a turn goes the right way round between two keys.
fn key_count(j: &BoneJoint) -> usize {
    let at = |i: usize| crate::motion::alone(&j.drive, i as f64 / 90.0);
    let way: f64 = (0..90).map(|i| (at(i + 1) - at(i)).abs()).sum();
    ((way / 15.0) as usize + 33).min(MAX_KEYS)
}

/// The clips the `joint` lines add to one rig, in the order they were written.
pub(crate) fn extra(m: &Motion, skin: &Skin) -> Vec<Clip> {
    let mut out: Vec<Clip> = Vec::new();
    if !creature_rig(skin) {
        return out;
    }
    let mut done: Vec<&str> = Vec::new();
    for first in &m.bones {
        if done.contains(&&*first.clip) {
            continue;
        }
        done.push(&first.clip);
        let lines: Vec<&BoneJoint> = m.bones.iter().filter(|j| j.clip == first.clip).collect();
        let secs = lines.iter().map(|j| j.secs).fold(0.0, f32::max);
        let n = lines.iter().map(|j| key_count(j)).max().unwrap_or(33);
        let at = |i: usize| i as f64 / (n - 1) as f64;
        let mut tracks: Vec<Track> = Vec::new();
        for j in lines {
            let mine: Vec<&String> = j.bones.iter().filter(|b| skin.bones.iter().any(|s| s.name == **b)).collect();
            // a chain bends as a whole: the angle is spread over its bones
            let chain = mine.iter().all(|b| b.starts_with("Neck")) || mine.iter().all(|b| b.starts_with("Tail"));
            let share = if chain { 1.0 / mine.len().max(1) as f32 } else { 1.0 };
            for b in mine {
                let rot: Vec<Quat> = (0..n).map(|i| turn(j, skin, b, share, at(i))).collect();
                match tracks.iter_mut().find(|t| t.bone == *b) {
                    Some(t) => t.rot.iter_mut().zip(rot).for_each(|(a, q)| *a = mul(q, *a)),
                    None => tracks.push(Track { bone: b.clone(), rot, pos: None }),
                }
            }
        }
        if !tracks.is_empty() {
            let times = (0..n).map(|i| secs * at(i) as f32).collect();
            out.push(Clip { name: keep(&first.clip), times, tracks });
        }
    }
    out
}

/// Built-in clips of a rig and those of the scene's `joint` lines.
pub fn clips(model: &Model, skin: &Skin) -> Vec<Clip> {
    let mut all = crate::anim::human_clips(skin);
    if let Some(m) = &model.motion {
        all.extend(extra(m, skin));
    }
    all
}
