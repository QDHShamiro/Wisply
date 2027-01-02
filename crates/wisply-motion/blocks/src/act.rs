//! The lines of a scene: who is there, what they do and when.

use std::collections::HashMap;

use anyhow::{Result, anyhow, bail};

use crate::math::*;

/// A line cut into words.
#[derive(Debug, Clone)]
pub struct Line {
    pub words: Vec<String>,
    pub opts: HashMap<String, String>,
}

impl Line {
    pub fn read(text: &str) -> Line {
        let (mut words, mut opts) = (Vec::new(), HashMap::new());
        for w in text.split_whitespace() {
            match w.split_once('=') {
                Some((k, v)) if !k.contains('[') => {
                    opts.insert(k.to_string(), v.to_string());
                }
                _ => words.push(w.to_string()),
            }
        }
        Line { words, opts }
    }

    pub fn word(&self, i: usize, what: &str) -> Result<&str> {
        self.words.get(i).map(String::as_str).ok_or_else(|| anyhow!("{} needs {what}", self.words[0]))
    }

    pub fn num(&self, key: &str) -> Result<Option<f32>> {
        self.opts.get(key).map(|v| num(v)).transpose()
    }

    /// Fails on an option nobody reads.
    pub fn only(&self, known: &[&str]) -> Result<()> {
        match self.opts.keys().find(|k| !known.contains(&k.as_str())) {
            Some(k) => bail!("no option '{k}' | {}", known.join(" ")),
            None => Ok(()),
        }
    }
}

pub fn num(v: &str) -> Result<f32> {
    let n: f32 = v.trim_end_matches('s').parse().map_err(|_| anyhow!("'{v}' is no number"))?;
    if !n.is_finite() || n.abs() > 1e5 {
        bail!("'{v}' is too large");
    }
    Ok(n)
}

/// `3,5` is a place on the ground, `3,2,5` one in the air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: Option<f32>,
    pub z: f32,
}

pub fn spot(v: &str) -> Result<Spot> {
    let n = v.split(',').map(num).collect::<Result<Vec<_>>>()?;
    match n[..] {
        [x, z] => Ok(Spot { x, y: None, z }),
        [x, y, z] => Ok(Spot { x, y: Some(y), z }),
        _ => bail!("'{v}' | a place is x,z or x,y,z"),
    }
}

pub fn cell(v: &str) -> Result<[i32; 3]> {
    let s = spot(v)?;
    Ok([s.x.floor() as i32, s.y.unwrap_or(0.0).floor() as i32, s.z.floor() as i32])
}

/// When something happens: from, and to if it was said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum When {
    Next(f32),
    At(f32, Option<f32>),
}

pub fn when(l: &Line) -> Result<When> {
    let Some(v) = l.opts.get("at") else { return Ok(When::Next(0.0)) };
    if let Some(v) = v.strip_prefix('+') {
        return Ok(When::Next(num(v)?));
    }
    match v.split_once('-').filter(|(a, _)| !a.is_empty()) {
        Some((a, b)) => {
            let (a, b) = (num(a)?, num(b)?);
            if b <= a {
                bail!("at={v} ends before it starts");
            }
            Ok(When::At(a, Some(b)))
        }
        None => Ok(When::At(num(v)?, None)),
    }
}

pub fn facing(v: &str) -> Option<f32> {
    Some(match v {
        "south" => 0.0,
        "east" => 90.0,
        "north" => 180.0,
        "west" => -90.0,
        _ => return num(v).ok(),
    })
}

/// Each verb and how long it lasts when nothing is said.
pub const VERBS: &[(&str, f32)] = &[
    ("walk", 0.0),
    ("run", 0.0),
    ("sneak", 0.0),
    ("back", 0.0),
    ("fly", 0.0),
    ("tp", 0.0),
    ("hit", 0.55),
    ("shoot", 1.3),
    ("throw", 0.6),
    ("mine", 1.2),
    ("place", 0.45),
    ("jump", 0.6),
    ("flip", 0.7),
    ("hurt", 0.4),
    ("die", 1.3),
    ("eat", 1.6),
    ("block", 1.0),
    ("totem", 1.2),
    ("hold", 0.2),
    ("wear", 0.0),
    ("look", 0.3),
    ("face", 0.3),
    ("talk", 1.5),
    ("wave", 1.2),
    ("point", 1.2),
    ("cheer", 1.4),
    ("nod", 0.8),
    ("no", 0.9),
    ("think", 1.5),
    ("scared", 1.2),
    ("angry", 1.5),
    ("sad", 1.6),
    ("carry", 3.0),
    ("present", 3.0),
    ("laugh", 1.3),
    ("sit", 2.0),
    ("sleep", 2.0),
    ("dance", 2.0),
    ("hide", 0.0),
    ("show", 0.0),
    ("wait", 1.0),
];

pub fn verbs() -> String {
    VERBS.iter().map(|v| v.0).collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Aim {
    Who(usize),
    At(V3),
    /// Degrees, 0 is south.
    Way(f32),
    Camera,
    Ahead,
}

#[derive(Debug, Clone)]
pub struct Act {
    pub verb: &'static str,
    pub a: f32,
    pub b: f32,
    pub aim: Option<Aim>,
    pub item: Option<usize>,
}

impl Act {
    /// 0 outside, 1 inside, soft at both ends.
    pub fn on(&self, t: f32, soft: f32) -> f32 {
        rise(t, self.a, soft).min(smooth((self.b - t) / soft))
    }

    pub fn has(&self, t: f32) -> bool {
        t >= self.a && t < self.b
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gait {
    Walk,
    Run,
    Sneak,
    Back,
    Fly,
    /// Thrown by a hit.
    Push,
}

#[derive(Debug, Clone, Copy)]
pub struct Move {
    pub a: f32,
    pub b: f32,
    pub from: V3,
    pub to: V3,
    pub gait: Gait,
}

impl Move {
    pub fn part(&self, t: f32) -> f32 {
        let k = ((t - self.a) / (self.b - self.a).max(1e-3)).clamp(0.0, 1.0);
        match self.gait {
            Gait::Push => 1.0 - (1.0 - k) * (1.0 - k),
            Gait::Fly => smooth(k),
            _ => {
                let soft = (0.18 / (self.b - self.a).max(0.01)).min(0.5);
                let ramp = |k: f32| if k < soft { k * k / (2.0 * soft) } else { k - soft / 2.0 };
                let whole = 1.0 - soft;
                let end = |k: f32| if k > 1.0 - soft { whole - ramp(1.0 - k) } else { ramp(k) };
                end(k) / whole
            }
        }
    }

    pub fn far(&self) -> f32 {
        len(sub(self.to, self.from))
    }
}

/// How a pose is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ease {
    Soft,
    Line,
    In,
    Out,
    /// A little too far, then back.
    Back,
}

impl Ease {
    pub fn read(v: &str) -> Result<Ease> {
        Ok(match v {
            "soft" => Ease::Soft,
            "line" => Ease::Line,
            "in" => Ease::In,
            "out" => Ease::Out,
            "back" => Ease::Back,
            _ => bail!("ease={v} | soft line in out back"),
        })
    }

    pub fn at(self, k: f32) -> f32 {
        let k = k.clamp(0.0, 1.0);
        match self {
            Ease::Soft => smooth(k),
            Ease::Line => k,
            Ease::In => k * k * k,
            Ease::Out => 1.0 - (1.0 - k).powi(3),
            Ease::Back => 1.0 + 2.7 * (k - 1.0).powi(3) + 1.7 * (k - 1.0).powi(2),
        }
    }
}

/// A pose set by hand: it stays until the next one or `pose off`.
#[derive(Debug, Clone)]
pub struct Key {
    pub a: f32,
    pub b: f32,
    pub ease: Ease,
    /// Empty: back to what the figure does by itself.
    pub set: Vec<(usize, f32)>,
}

/// Names of a pose, where their numbers start in it and how many there are.
pub const JOINTS: &[(&str, usize, usize)] = &[
    ("head", 0, 3),
    ("body", 3, 3),
    ("arm", 6, 3),
    ("off", 9, 3),
    ("leg", 12, 3),
    ("leg2", 15, 3),
    ("elbow", 18, 2),
    ("knee", 20, 2),
    ("tip", 22, 2),
    ("lift", 24, 1),
    ("stretch", 25, 1),
    ("mouth", 26, 1),
    ("lid", 27, 1),
    ("brow", 28, 1),
    ("gaze", 29, 2),
    ("grip", 31, 1),
];

impl Key {
    pub fn read(l: &Line, a: f32, b: Option<f32>) -> Result<Key> {
        let mut known = vec!["at", "ease"];
        known.extend(JOINTS.iter().map(|j| j.0));
        l.only(&known)?;
        let mut set = Vec::new();
        for (name, first, many) in JOINTS {
            let Some(v) = l.opts.get(*name) else { continue };
            let n = v.split(',').map(num).collect::<Result<Vec<_>>>()?;
            if n.len() > *many {
                bail!("{name} takes {many} numbers");
            }
            set.extend(n.iter().enumerate().map(|(i, v)| (first + i, *v)));
        }
        if set.is_empty() && l.words.get(2).map(String::as_str) != Some("off") {
            bail!("a pose needs joints, like pose arm=90,0,0 head=-10,20,0, or pose off");
        }
        let ease = l.opts.get("ease").map_or(Ok(Ease::Soft), |v| Ease::read(v))?;
        Ok(Key { a, b: b.unwrap_or(a + 0.25), ease, set })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_times_and_places() {
        let l = Line::read("luis walk 3,5 at=1-2.5");
        assert_eq!(l.words.len(), 3);
        assert_eq!(when(&l).unwrap(), When::At(1.0, Some(2.5)));
        assert_eq!(when(&Line::read("a jump at=+0.5")).unwrap(), When::Next(0.5));
        assert!(when(&Line::read("a jump at=3-1")).is_err());
        assert_eq!(spot("1,2").unwrap(), Spot { x: 1.0, y: None, z: 2.0 });
        assert!(spot("1").is_err() && spot("1,nan").is_err());
        assert_eq!(Line::read("block oak_stairs[facing=east] 1,0,2").words[1], "oak_stairs[facing=east]");
    }

    #[test]
    fn a_walk_starts_and_ends_softly() {
        let m = Move { a: 1.0, b: 3.0, from: [0.0; 3], to: [4.0, 0.0, 0.0], gait: Gait::Walk };
        assert!(m.part(1.0) == 0.0 && (m.part(3.0) - 1.0).abs() < 1e-4 && (m.part(2.0) - 0.5).abs() < 1e-4);
        assert!((1..100).all(|i| m.part(1.0 + i as f32 * 0.02) > m.part(1.0 + (i - 1) as f32 * 0.02)));
    }
}
