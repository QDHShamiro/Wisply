//! Camera shots by name. Each finds a side from which nothing is in the way.

use anyhow::{Result, bail};

use crate::act::{Ease, Line, When, spot, when};
use crate::math::*;

pub const SHOTS: &[&str] =
    &["wide", "two", "close", "face", "over", "orbit", "low", "top", "follow", "lead", "pov", "crane", "free"];

#[derive(Debug, Clone)]
pub struct Shot {
    pub kind: &'static str,
    pub a: f32,
    pub b: f32,
    pub who: Vec<usize>,
    pub fov: (f32, f32),
    pub near: f32,
    pub turn: f32,
    pub shake: f32,
    /// How much closer it comes: 0.1 is a tenth.
    pub push: f32,
    pub path: Option<(V3, V3)>,
    pub on: Option<(V3, V3)>,
    /// Places are seen from the figure: right, up, ahead.
    pub local: bool,
    pub roll: (f32, f32),
    pub ease: Ease,
    /// Chosen once, so that the view stays free.
    pub swing: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Eye {
    pub at: V3,
    pub to: V3,
    pub fov: f32,
    pub roll: f32,
    pub focus: f32,
}

fn pair(v: &str) -> Result<(f32, f32)> {
    let (a, b) = v.split_once('>').unwrap_or((v, v));
    Ok((crate::act::num(a)?, crate::act::num(b)?))
}

pub fn read(l: &Line, last: f32, name: &dyn Fn(&str) -> Option<Vec<usize>>) -> Result<Shot> {
    l.only(&["at", "fov", "dist", "turn", "shake", "push", "from", "on", "with", "roll", "ease"])?;
    let word = l.word(1, "a kind of shot")?;
    let Some(kind) = SHOTS.iter().find(|s| **s == word) else { bail!("no shot '{word}' | {}", SHOTS.join(" ")) };
    let mut who = Vec::new();
    for w in &l.words[2..] {
        who.extend(name(w).ok_or_else(|| anyhow::anyhow!("nobody is called '{w}'"))?);
    }
    if let Some(w) = l.opts.get("with") {
        who = name(w).ok_or_else(|| anyhow::anyhow!("nobody is called '{w}'"))?;
        who.truncate(1);
    }
    let (a, b) = match when(l)? {
        When::Next(d) => (last + d, None),
        When::At(a, b) => (a, b),
    };
    let point = |v: &str| -> Result<V3> {
        let s = spot(v)?;
        Ok([s.x, s.y.unwrap_or(1.5), s.z])
    };
    let way = |v: &str| -> Result<(V3, V3)> {
        let (a, b) = v.split_once('>').unwrap_or((v, v));
        Ok((point(a)?, point(b)?))
    };
    let path = match l.opts.get("from") {
        Some(v) => Some(way(v)?),
        None if *kind == "free" => bail!("free needs from=x,y,z or from=x,y,z>x,y,z"),
        None => None,
    };
    let fov = match l.opts.get("fov") {
        Some(v) => pair(v)?,
        None => match *kind {
            "close" | "face" => (38.0, 38.0),
            "pov" => (75.0, 75.0),
            "follow" | "lead" => (62.0, 62.0),
            _ => (52.0, 52.0),
        },
    };
    if !(5.0..=140.0).contains(&fov.0) || !(5.0..=140.0).contains(&fov.1) {
        bail!("fov goes from 5 to 140");
    }
    Ok(Shot {
        kind,
        a,
        b: b.unwrap_or(f32::MAX),
        who,
        fov,
        near: l.num("dist")?.unwrap_or(1.0).clamp(0.2, 10.0),
        turn: l.num("turn")?.unwrap_or(0.0),
        shake: l.num("shake")?.unwrap_or(0.0).clamp(0.0, 5.0),
        push: l.num("push")?.unwrap_or(0.08).clamp(-2.0, 0.9),
        path,
        on: l.opts.get("on").map(|v| way(v)).transpose()?,
        local: l.opts.contains_key("with"),
        roll: l.opts.get("roll").map_or(Ok((0.0, 0.0)), |v| pair(v))?,
        ease: l.opts.get("ease").map_or(Ok(Ease::Soft), |v| Ease::read(v))?,
        swing: 0.0,
    })
}

/// What a shot has to know about a figure.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    /// Its eyes.
    pub eye: V3,
    pub yaw: f32,
    pub tall: f32,
}

fn around(yaw: f32) -> V3 {
    let (s, c) = yaw.to_radians().sin_cos();
    [s, 0.0, c]
}

impl Shot {
    /// The picture at `k` from 0 to 1. `first` is how they stood when the
    /// shot began.
    pub fn eye(&self, k: f32, t: f32, now: &[Seen], first: &[Seen], swing: f32, aspect: f32) -> Eye {
        let go = self.ease.at(k);
        let fov = lerp(self.fov.0, self.fov.1, go);
        let own = |p: V3| match now.first().filter(|_| self.local) {
            Some(s) => {
                let (f, feet) = (around(s.yaw), sub(s.eye, [0.0, s.tall * 0.9, 0.0]));
                add(feet, add(add(mul(cross(f, [0.0, 1.0, 0.0]), p[0]), [0.0, p[1], 0.0]), mul(f, p[2])))
            }
            None => p,
        };
        let n = now.len().max(1) as f32;
        let mid = |s: &[Seen]| {
            let sum = s.iter().fold([0.0; 3], |m, a| add(m, sub(a.eye, [0.0, a.tall * 0.25, 0.0])));
            if s.is_empty() { [0.0, 1.2, 0.0] } else { mul(sum, 1.0 / n) }
        };
        let c = self.on.map_or_else(|| mid(now), |(a, b)| own(mix(a, b, go)));
        let wide = now.iter().map(|a| len(sub(a.eye, c))).fold(0.0, f32::max);
        let axis = match first {
            [a, .., b] => {
                let d = sub(b.eye, a.eye);
                d[0].atan2(d[2]).to_degrees()
            }
            [a] => a.yaw + 90.0,
            [] => 90.0,
        };
        let turn = self.turn + swing;
        let close = (1.0 - self.push * smooth(k)) * self.near;
        let fit = (0.5f32).max(1.0 / aspect.max(0.3)) / (self.fov.0.to_radians() / 2.0).tan();
        let two = first.len() > 1;
        let side = if two { axis + 90.0 } else { axis - 90.0 + 35.0 };
        let from = |yaw: f32, d: f32, h: f32| {
            let v = mul(around(yaw + turn), d * close);
            add(c, [v[0], h, v[2]])
        };
        let (at, to) = if let Some((a, b)) = self.path {
            (own(mix(a, b, go)), c)
        } else {
            match self.kind {
                "wide" => (from(side + 12.0 * k, (wide + 4.2) * fit.max(1.2), 2.2), c),
                "two" => {
                    (from(side + 18.0 - 10.0 * k, (wide + 1.3) * fit.max(1.0) + 0.6, 0.35), add(c, [0.0, 0.15, 0.0]))
                }
                "close" | "face" => {
                    let a = now.first().map_or(c, |s| s.eye);
                    let yaw = first.first().map_or(0.0, |s| s.yaw);
                    let d = if self.kind == "face" { 1.5 } else { 2.5 };
                    let v = mul(around(yaw + 24.0 + turn), d * close);
                    let low = if self.kind == "face" { 0.0 } else { 0.28 };
                    (add(a, [v[0], 0.06, v[2]]), sub(a, [0.0, low, 0.0]))
                }
                "over" => {
                    let (a, b) = (now.first().map_or(c, |s| s.eye), now.get(1).map_or(c, |s| s.eye));
                    let d = norm(sub(b, a));
                    let right = norm(cross(d, [0.0, 1.0, 0.0]));
                    let s = if (turn.rem_euclid(360.0)) > 90.0 { -1.0 } else { 1.0 };
                    let back = add(mul(d, -1.9 * close), mul(right, 0.85 * s));
                    (add(add(a, back), [0.0, 0.35, 0.0]), mix(a, b, 0.85))
                }
                "orbit" => (from(side - 50.0 + 100.0 * k, (wide + 2.8) * fit.max(1.1), 1.0), c),
                "low" => {
                    let v = from(side, (wide + 2.2) * fit.max(1.0), 0.0);
                    let floor = now.iter().map(|s| s.eye[1] - s.tall * 0.9).fold(f32::MAX, f32::min);
                    ([v[0], if now.is_empty() { 0.3 } else { floor + 0.25 }, v[2]], add(c, [0.0, 0.35, 0.0]))
                }
                "top" => (from(side, (wide + 1.0) * 0.5, (wide + 4.5) * fit.max(1.0)), c),
                "crane" => (from(side, (wide + 4.0) * fit.max(1.0), lerp(9.0, 1.2, smooth(k))), c),
                "follow" | "lead" => {
                    let s = now.first().copied().unwrap_or(Seen { eye: c, yaw: 0.0, tall: 1.8 });
                    let back = if self.kind == "lead" { 0.0 } else { 180.0 };
                    let v = mul(around(s.yaw + back + 14.0 + turn), 3.6 * close);
                    (add(s.eye, [v[0], 0.45, v[2]]), add(s.eye, mul(around(s.yaw), if back > 0.0 { 2.0 } else { 0.0 })))
                }
                "pov" => {
                    let s = now.first().copied().unwrap_or(Seen { eye: c, yaw: 0.0, tall: 1.8 });
                    let to = now.get(1).map_or_else(|| add(s.eye, around(s.yaw)), |b| sub(b.eye, [0.0, 0.3, 0.0]));
                    (add(s.eye, mul(around(s.yaw), 0.15)), to)
                }
                _ => (from(side, 5.0, 1.5), c),
            }
        };
        let w = |f: f32, s: i32| (noise(t * f, s as f32, 77) - 0.5) * self.shake;
        let to = add(to, [w(9.0, 1) * 0.25, w(9.0, 5) * 0.25, w(9.0, 9) * 0.25]);
        let focus = match now.first() {
            Some(s) if self.kind != "over" && !self.local => len(sub(s.eye, at)),
            _ => len(sub(to, at)),
        };
        Eye { at, to, fov, roll: lerp(self.roll.0, self.roll.1, go) + w(7.0, 13) * 3.0, focus }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shot_looks_at_someone() {
        let s = [
            Seen { eye: [-2.0, 1.6, 0.0], yaw: 90.0, tall: 1.8 },
            Seen { eye: [2.0, 1.6, 0.0], yaw: -90.0, tall: 1.8 },
        ];
        for kind in SHOTS {
            let more = if *kind == "free" { " from=4,3,4" } else { "" };
            let l = Line::read(&format!("shot {kind} a b at=0-2{more}"));
            let shot = read(&l, 0.0, &|n| Some(vec![usize::from(n == "b")])).unwrap();
            for k in [0.0, 0.5, 1.0] {
                let e = shot.eye(k, k, &s, &s, 0.0, 16.0 / 9.0);
                assert!(e.at.iter().chain(&e.to).all(|v| v.is_finite()) && len(sub(e.at, e.to)) > 0.2, "{kind} {e:?}");
            }
        }
    }
}
