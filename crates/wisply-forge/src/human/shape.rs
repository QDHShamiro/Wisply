//! The plain options of a figure: a body build, a few proportions, a pose and a mood.

use super::HumanSpec;
use super::express::MOODS;
use super::pose::POSES;
use crate::diag::nearest;

pub const BUILDS: &[&str] = &["average", "slim", "athletic", "broad", "heavy", "curvy"];
pub const OPTIONS: &[&str] = &["build", "shoulders", "waist", "hips", "chest", "leglength", "pose", "mood"];

/// (weight, muscle) of a build and its regional morphs.
fn build(name: &str) -> (Option<f32>, Option<f32>, &'static [(&'static str, f32)]) {
    match name {
        "slim" => (Some(0.28), Some(0.42), &[("measure-waist-circ", -0.45), ("measure-hips-circ", -0.3)]),
        "athletic" => (
            Some(0.48),
            Some(0.88),
            &[("torso-vshape", 0.6), ("measure-waist-circ", -0.35), ("measure-shoulder-dist", 0.35)],
        ),
        "broad" => (Some(0.62), Some(0.7), &[("measure-shoulder-dist", 0.95), ("measure-bust-circ", 0.55)]),
        "heavy" => (Some(0.95), Some(0.45), &[("measure-waist-circ", 0.7), ("measure-hips-circ", 0.4)]),
        "curvy" => (
            Some(0.6),
            Some(0.45),
            &[("measure-hips-circ", 0.9), ("measure-bust-circ", 0.65), ("measure-waist-circ", -0.55)],
        ),
        _ => (None, None, &[]),
    }
}

/// Set one of `OPTIONS` on a spec; the error is a warning with the closest valid value.
pub fn option(h: &mut HumanSpec, key: &str, value: &str) -> Result<(), String> {
    let v = value.trim().to_ascii_lowercase();
    let pick = |list: &[&'static str]| -> Result<&'static str, String> {
        list.iter().copied().find(|k| *k == v).ok_or_else(|| {
            let near = nearest(&v, list.iter().copied()).unwrap_or(list[0]);
            format!("{key}='{value}' unknown, ignored (did you mean '{near}'? kinds: {})", list.join("|"))
        })
    };
    let amount = || -> Result<f32, String> {
        let x = v.parse::<f32>().ok().filter(|x| x.is_finite());
        x.map(|x| x.clamp(-1.0, 1.0)).ok_or_else(|| format!("{key}='{value}' is not a number, ignored (use -1..1)"))
    };
    let mut add = |names: &[&str], w: f32| {
        for n in names {
            h.morphs.push(((*n).to_string(), w));
        }
    };
    match key {
        "shoulders" => add(&["measure-shoulder-dist"], amount()?),
        "waist" => add(&["measure-waist-circ"], amount()?),
        "hips" => add(&["measure-hips-circ"], amount()?),
        "chest" => add(&["measure-bust-circ"], amount()?),
        "leglength" => add(&["measure-upperleg-height", "measure-lowerleg-height"], amount()?),
        "pose" => h.pose = pick(POSES)?.to_string(),
        "mood" => h.mood = pick(MOODS)?.to_string(),
        "build" => {
            let (weight, muscle, morphs) = build(pick(BUILDS)?);
            h.weight = weight.unwrap_or(h.weight);
            h.muscle = muscle.unwrap_or(h.muscle);
            for (n, w) in morphs {
                add(&[n], *w);
            }
        }
        _ => {}
    }
    Ok(())
}
