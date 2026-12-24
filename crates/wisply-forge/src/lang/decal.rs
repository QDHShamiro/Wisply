//! `decal crack on wall at 0 1.5 4 size 1`: read the line; the picture is made after meshing.

use super::{Interp, Line, Res, Tok, parse_color, resolve_rel};
use crate::decal::{Decal, MAX_DECALS, Pattern};
use crate::diag::{Diag, nearest};
use crate::math::{V3, Xf, v3};

const USAGE: &str = "decal crack on wall at 0 1.5 4 size 1 (crack blood dirt poster sign \"TEXT\" \"pic.png\")";

fn axis(s: &str) -> Option<V3> {
    let (sign, a) = match s.as_bytes() {
        [b'-', a] => (-1.0, *a),
        [b'+', a] => (1.0, *a),
        [a] => (1.0, *a),
        _ => return None,
    };
    match a.to_ascii_lowercase() {
        b'x' => Some(v3(sign, 0.0, 0.0)),
        b'y' => Some(v3(0.0, sign, 0.0)),
        b'z' => Some(v3(0.0, 0.0, sign)),
        _ => None,
    }
}

/// One option from token `i` on: its key, the key token, the values (behind `=`, else the
/// words that follow) and the next position.
fn decal_option(l: &Line, mut i: usize) -> (String, Tok, Vec<Tok>, usize) {
    let t = l.toks[i].clone();
    let (key, joined) = match t.s.split_once('=') {
        Some((k, v)) => (k.to_ascii_lowercase(), Some(Tok { s: v.trim_matches('"').into(), col: t.col })),
        None => (t.s.to_ascii_lowercase(), None),
    };
    i += 1;
    let mut vals: Vec<Tok> = joined.into_iter().collect();
    if vals.is_empty() {
        let more = match key.as_str() {
            "at" => 3,
            "size" | "scale" => 2,
            "dir" if l.toks.get(i).is_some_and(|t| axis(&t.s).is_some()) => 1,
            "dir" => 3,
            _ => 1,
        };
        let plain = |t: &&Tok| !t.s.contains('=') && !matches!(t.s.as_str(), "at" | "size" | "scale" | "dir" | "rot");
        vals = l.toks[i..].iter().take(more).take_while(plain).cloned().collect();
        i += vals.len();
    }
    (key, t, vals, i)
}

type What = (Pattern, String);

impl Interp<'_> {
    /// `crack`, `blood`, `sign "TEXT"`, `pic.png`; returns what follows it.
    fn decal_picture(&self, l: &Line) -> Res<(What, usize)> {
        let what = l.toks.get(1).ok_or_else(|| self.err(l, &l.toks[0], "decal needs a picture", USAGE))?;
        let word = what.s.to_ascii_lowercase();
        let (pattern, mut text) = match word.as_str() {
            "crack" => (Pattern::Crack, String::new()),
            "blood" => (Pattern::Blood, String::new()),
            "dirt" => (Pattern::Dirt, String::new()),
            "poster" => (Pattern::Poster, String::new()),
            "sign" => (Pattern::Sign, String::new()),
            _ if word.trim_matches('"').ends_with(".png") => {
                (Pattern::File, resolve_rel(&l.file, what.s.trim_matches('"')))
            }
            _ => return Err(self.err(l, what, format!("unknown decal '{}'", what.s), USAGE)),
        };
        let mut i = 2;
        if matches!(pattern, Pattern::Sign | Pattern::Poster)
            && let Some(t) = l.toks.get(i).filter(|t| t.s.starts_with('"'))
        {
            text = t.s.trim_matches('"').chars().take(40).collect();
            i += 1;
        }
        Ok(((pattern, text), i))
    }

    /// Inside a def the decal sits where the call puts the def, once per copy.
    fn place_decal(&mut self, l: &Line, d: &Decal) -> Res<()> {
        let copies: Vec<Xf> = self.frames.iter().fold(vec![Xf::IDENTITY], |acc, f| super::cross(&acc, &f.copies));
        for x in copies {
            if self.scene.decals.len() >= MAX_DECALS {
                return Err(self.err(
                    l,
                    &l.toks[0],
                    format!("more than {MAX_DECALS} decals"),
                    "use fewer, larger ones",
                ));
            }
            let mut c = d.clone();
            c.at = x.apply(d.at);
            c.dir = d.dir.map(|v| x.dir(v).norm());
            c.up = x.dir(d.up).norm();
            self.scene.decals.push(c);
        }
        Ok(())
    }

    pub(super) fn decal_stmt(&mut self, l: &Line) -> Res<()> {
        // parts of a pending room must exist before something sticks to them
        self.flush_room();
        let ((pattern, text), mut i) = self.decal_picture(l)?;
        let on = match (l.toks.get(i), l.toks.get(i + 1)) {
            (Some(o), Some(p)) if o.s.eq_ignore_ascii_case("on") => self.latest(&p.s),
            _ => return Err(self.err(l, &l.toks[0], "decal needs `on PART`", USAGE)),
        };
        i += 2;
        let size = match pattern {
            Pattern::Sign => [1.2, 0.4],
            Pattern::Poster => [0.6, 0.85],
            _ => [1.0, 1.0],
        };
        let mut d = Decal {
            pattern,
            text,
            on,
            at: V3::ZERO,
            size,
            dir: None,
            up: v3(0.0, 1.0, 0.0),
            rot: 0.0,
            seed: self.scene.seed + 1,
            color: None,
            line: l.no,
            file: l.file.clone(),
        };
        self.decal_options(l, i, &mut d)?;
        self.place_decal(l, &d)
    }

    fn decal_options(&mut self, l: &Line, mut i: usize, d: &mut Decal) -> Res<()> {
        let mut placed = false;
        while i < l.toks.len() {
            let (key, t, vals, next) = decal_option(l, i);
            i = next;
            let Some(first) = vals.first().cloned() else {
                return Err(self.err(l, &t, format!("{key} needs a value"), USAGE));
            };
            match key.as_str() {
                "at" if vals.len() == 3 => {
                    d.at = self.decal_point(l, &vals)?;
                    placed = true;
                }
                // the parser spells every `size` as `scale`
                "size" | "scale" => {
                    d.size[0] = self.num(l, &first)?;
                    d.size[1] = match vals.get(1) {
                        Some(v) => self.num(l, v)?,
                        None => d.size[0],
                    };
                }
                "w" => d.size[0] = self.num(l, &first)?,
                "h" => d.size[1] = self.num(l, &first)?,
                "rot" => d.rot = self.num(l, &first)?,
                "seed" => d.seed = self.num(l, &first)?.clamp(0.0, 1e6) as u32,
                "color" | "tint" => {
                    let got = parse_color(&first.s);
                    d.color = Some(got.ok_or_else(|| self.err(l, &first, "bad colour", "color=#8a1010"))?);
                }
                "dir" => d.dir = Some(self.decal_dir(l, &vals)?),
                _ => return Err(self.err(l, &t, format!("decal does not know '{}'", t.s), USAGE)),
            }
        }
        if !placed {
            return Err(self.err(l, &l.toks[0], "decal needs at x y z", USAGE));
        }
        let fine = |v: f32| (0.01..=100.0).contains(&v);
        if !fine(d.size[0]) || !fine(d.size[1]) || !d.at.arr().iter().all(|v| v.abs() <= 1e5) || !d.rot.is_finite() {
            return Err(self.err(l, &l.toks[0], "decal size must be 0.01..100 m", USAGE));
        }
        Ok(())
    }

    fn decal_point(&mut self, l: &Line, v: &[Tok]) -> Res<V3> {
        Ok(v3(self.num(l, &v[0])?, self.num(l, &v[1])?, self.num(l, &v[2])?))
    }

    /// `dir=-z` or three numbers.
    fn decal_dir(&mut self, l: &Line, v: &[Tok]) -> Res<V3> {
        let dir = if v.len() == 3 { Some(self.decal_point(l, v)?) } else { axis(&v[0].s) };
        dir.filter(|d| d.len() > 1e-6 && d.len().is_finite())
            .ok_or_else(|| self.err(l, &v[0], "bad direction", "dir=-z"))
    }

    /// Every decal has to name a part that exists, with a hint for a near miss.
    pub(super) fn check_decals(&mut self) {
        let mut bad = Vec::new();
        for d in &self.scene.decals {
            if !self.scene.parts.iter().any(|p| p.name == d.on) {
                let near = nearest(&d.on, self.scene.parts.iter().map(|p| p.name.as_str()));
                let hint = near.map_or_else(|| "name a part of the model".into(), |n| format!("did you mean {n}?"));
                bad.push(Diag::error(&d.file, d.line, 1, format!("no part named '{}' for the decal", d.on), hint));
            }
        }
        self.diags.extend(bad.into_iter().take(8));
    }
}
