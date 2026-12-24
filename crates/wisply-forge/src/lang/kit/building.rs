//! `building`: one line gives a whole house with the things that keep it from looking like a toy
//! (reveals, sills, curtains, door steps and canopy, cornices, gutters, roof tiles, balconies).
//! The same numbers and seed give the same meshes, so copies are stored once.

pub(in crate::lang) mod geo;

mod facade;
mod roof;

use super::super::is_keyword;
use super::*;
use crate::mesh::Raw;
use geo::{Face, Kit};
use std::sync::Arc;

const WALL: f32 = 0.3;
const PLINTH: f32 = 0.5;
// tinted, or the panes mirror the bright horizon and read as white plastic from the street
const GLASS: &str = "glass(#5d7286)";
const MAX_BUILDINGS: usize = 2000;
/// Different shapes kept in memory; copies of one shape cost nothing extra.
const MAX_SHAPES: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Style {
    House,
    Town,
    Shop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Top {
    Gable,
    Hip,
    Flat,
}

#[derive(Clone, Debug)]
struct Spec {
    w: f32,
    d: f32,
    floors: usize,
    h: f32,
    style: Style,
    top: Top,
    pitch: f32,
    wall: String,
    trim: String,
    frame: String,
    door: String,
    tiles: String,
    grime: String,
    seed: u32,
    lit: f32,
    balcony: bool,
    inside: bool,
}

impl Spec {
    /// Top of the outer walls.
    fn eaves(&self) -> f32 {
        PLINTH + self.floors as f32 * self.h + 0.15
    }

    fn face(&self, side: usize) -> Face {
        Face { side, w: self.w, d: self.d }
    }

    fn sides(&self) -> std::ops::Range<usize> {
        0..4
    }
}

/// One finished building: (part, material, mesh).
type Parts = Arc<Vec<(&'static str, String, Arc<Raw>)>>;

#[derive(Default)]
pub(in crate::lang) struct Built {
    shapes: Vec<(String, Parts)>,
    count: usize,
}

/// A darker tone of the wall colour, for the streaks under the sills.
fn shade(wall: &str) -> String {
    let hex = wall.split_whitespace().next().and_then(|w| w.strip_prefix('#')).filter(|h| h.len() == 6);
    match hex.and_then(|h| u32::from_str_radix(h, 16).ok()) {
        Some(c) => {
            let dark = |s: u32, k: f32| (((c >> s) & 255) as f32 * k) as u32;
            format!("#{:02x}{:02x}{:02x} rough=1", dark(16, 0.84), dark(8, 0.83), dark(0, 0.8))
        }
        None => "#6e655a rough=1".into(),
    }
}

/// Small strokes on a wall: house numbers and signs.
fn letters(k: &mut Kit, f: &Face, text: &str, u: f32, y: f32, height: f32, proud: f32) {
    let s = height / 6.0;
    let mut left = u - (text.chars().count() as f32 * 5.5 - 1.5) * s / 2.0;
    let mut nr = 0u32;
    for c in text.chars().take(24) {
        for path in crate::text::strokes(c.to_ascii_uppercase()).unwrap_or("").split(';') {
            let pts: Vec<(f32, f32)> = path
                .split_whitespace()
                .filter_map(|p| p.split_once(','))
                .filter_map(|(a, b)| Some((left + a.parse::<f32>().ok()? * s, y + b.parse::<f32>().ok()? * s)))
                .collect();
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = dx.hypot(dy);
                if len < 1e-5 {
                    continue;
                }
                // half a stroke width along and across; every stroke a hair wider and
                // further out, or crossing strokes share faces
                nr += 1;
                let half = s * 0.45 + 0.0003 * (nr % 7) as f32;
                let step = 0.00025 * (nr % 19) as f32;
                let (ax, ay) = (dx / len * half, dy / len * half);
                let v = proud + step;
                let q = |x: f32, y: f32, v: f32| f.p(x, y, v);
                let ends = [
                    (a.0 - ax + ay, a.1 - ay - ax),
                    (b.0 + ax + ay, b.1 + ay - ax),
                    (b.0 + ax - ay, b.1 + ay + ax),
                    (a.0 - ax - ay, a.1 - ay + ax),
                ];
                let back = ends.map(|e| q(e.0, e.1, proud - 0.004 - step));
                let front = ends.map(|e| q(e.0, e.1, v));
                let c = [back[0], back[1], back[2], back[3], front[0], front[1], front[2], front[3]];
                k.block("lettering", "#ece7d8", c);
            }
        }
        left += 5.5 * s;
    }
}

/// Floors, ceiling and a flight per storey, for buildings that are looked into.
fn interior(k: &mut Kit, s: &Spec) {
    let (x, z) = (s.w / 2.0 - WALL, s.d / 2.0 - WALL);
    let steps = (s.h / 0.18).ceil() as usize;
    let (rise, going) = (s.h / steps as f32, 0.26);
    let start = -x + 0.3;
    let end = start + going * steps as f32;
    let stairs = s.floors > 1 && end < x - 0.6 && 2.0 * z > 2.2;
    let hole = [start + going * 2.0, end, -z, -z + 1.0];
    for floor in 0..=s.floors {
        let y = PLINTH + floor as f32 * s.h;
        let (y0, y1, part, mat) = match floor {
            0 => (y - 0.1, y, "floors", "oak"),
            f if f == s.floors => (y - 0.12, y - 0.02, "ceiling", "plaster"),
            _ => (y - 0.2, y, "floors", "oak"),
        };
        let holes: &[[f32; 4]] = if stairs && floor > 0 && floor < s.floors { &[hole] } else { &[] };
        for r in super::house::without([-x, x, -z, z], holes) {
            k.cube(part, mat, v3(r[0], y0, r[2]), v3(r[1], y1, r[3]));
        }
        if floor == s.floors {
            continue;
        }
        k.blob("glow", "#ffd28a emit=2.5", v3(x * 0.3, y + s.h - 0.45, 0.1), 0.12);
        k.rod("iron", "iron", v3(x * 0.3, y + s.h - 0.36, 0.1), v3(x * 0.3, y + s.h - 0.2, 0.1), 0.008, 6);
        if !stairs || floor + 1 == s.floors {
            continue;
        }
        for i in 1..steps {
            let (a, top) = (start + going * (i - 1) as f32, y + rise * i as f32);
            k.cube("stairs", "oak", v3(a, top - 0.05, -z + 0.002), v3(a + going + 0.02, top, -z + 0.95));
        }
        // stringers under both ends of the treads, and a rail
        for side in [-z + 0.02, -z + 0.89] {
            let run = end - going - start;
            let lift = rise * (steps - 1) as f32;
            // just under the treads, or the top tread and the stringer end share a face
            let c = |dx: f32, dy: f32, dz: f32| v3(start + dx, y + dy - 0.002, side + dz);
            k.block(
                "stringers",
                "#6e4a30 rough=0.7",
                [
                    c(0.0, 0.0, 0.0),
                    c(0.3, 0.0, 0.0),
                    c(0.3, 0.0, 0.05),
                    c(0.0, 0.0, 0.05),
                    c(run, lift, 0.0),
                    c(run + 0.3, lift, 0.0),
                    c(run + 0.3, lift, 0.05),
                    c(run, lift, 0.05),
                ],
            );
        }
        let rail = -z + 0.92;
        k.rod("iron", "iron", v3(start, y + 0.95, rail), v3(end, y + s.h + 0.95, rail), 0.025, 8);
        for i in (0..=steps).step_by(3) {
            let (a, h) = (start + going * i as f32, y + rise * i as f32);
            k.rod("iron", "iron", v3(a, h - 0.04, rail), v3(a, h + 0.95, rail), 0.012, 6);
        }
    }
}

fn generate(s: &Spec) -> Parts {
    let mut k = Kit { seed: s.seed, ..Kit::default() };
    let holes = facade::plan(s);
    facade::walls(&mut k, s, &holes);
    facade::mouldings(&mut k, s);
    facade::openings(&mut k, s, &holes);
    roof::build(&mut k, s);
    if s.inside {
        interior(&mut k, s);
    }
    Arc::new(k.parts.into_iter().map(|(n, m, r)| (n, m, Arc::new(r))).collect())
}

impl Interp<'_> {
    /// `building [name] w d floors [style=house|town|shop] [roof=gable|hip|flat] [wall=] [seed=]
    /// [inside] [at x y z] [rot x y z]`: front faces +z, the plan is centred on the origin.
    pub(crate) fn building_stmt(&mut self, l: &Line) -> Res<()> {
        self.scene.world = true;
        let usage = "building 9 8 2 style=house at 0 0 0 (width depth floors; style house town shop)";
        let keys =
            ["style", "roof", "wall", "trim", "frame", "door", "roofmat", "pitch", "h", "seed", "lit", "balcony"];
        let mut o: HashMap<String, (String, Tok)> = HashMap::new();
        let (mut name, mut nums, mut inside) = (None, Vec::new(), false);
        // what is not ours (at, rot, scale, rep ...) goes on to the usual modifiers
        let mut rest = l.clone();
        rest.toks.truncate(1);
        let mut placing = false;
        for (i, t) in l.toks.iter().enumerate().skip(1) {
            if let Some((key, v)) = t.s.split_once('=')
                && keys.contains(&key)
            {
                o.insert(key.to_string(), (v.trim_matches('"').to_string(), t.clone()));
                continue;
            }
            if t.s == "inside" {
                inside = true;
                continue;
            }
            placing |= is_keyword(&t.s) || t.s.contains('=');
            if placing {
                rest.toks.push(t.clone());
            } else if i == 1
                && t.s.starts_with(|c: char| c.is_ascii_alphabetic())
                && !self.scopes.iter().any(|s| s.contains_key(&t.s))
            {
                name = Some(t.s.clone());
            } else {
                nums.push(self.num(l, t)?);
            }
        }
        if nums.len() != 3 {
            return Err(self.err(l, &l.toks[0], "building needs width depth floors", usage));
        }
        let (w, d, floors) = (nums[0], nums[1], nums[2].round());
        if !(4.0..=60.0).contains(&w) || !(4.0..=60.0).contains(&d) || !(1.0..=30.0).contains(&floors) {
            return Err(self.err(l, &l.toks[0], "building is 4..60 m wide and deep with 1..30 floors", usage));
        }
        let word = |k: &str| o.get(k).map(|(v, _)| v.to_ascii_lowercase());
        let style = match word("style").as_deref() {
            None | Some("house") => Style::House,
            Some("town") => Style::Town,
            Some("shop") => Style::Shop,
            Some(_) => return Err(self.err(l, &o["style"].1, "style is house, town or shop", usage)),
        };
        let top = match word("roof").as_deref() {
            Some("gable") => Top::Gable,
            Some("hip") => Top::Hip,
            Some("flat") => Top::Flat,
            None if style == Style::Shop => Top::Flat,
            None => Top::Gable,
            Some(_) => return Err(self.err(l, &o["roof"].1, "roof is gable, hip or flat", usage)),
        };
        let seed = self.opt_num(l, &o, "seed", 1.0)?.clamp(0.0, 1e6) as u32;
        let h = self.opt_num(l, &o, "h", if style == Style::House { 2.8 } else { 3.0 })?;
        let pitch = self.opt_num(l, &o, "pitch", if style == Style::House { 40.0 } else { 34.0 })?;
        let lit = self.opt_num(l, &o, "lit", 0.4)?;
        if !(2.6..=5.0).contains(&h) || !(10.0..=60.0).contains(&pitch) || !(0.0..=1.0).contains(&lit) {
            return Err(self.err(l, &l.toks[0], "h is 2.6..5, pitch 10..60, lit 0..1", usage));
        }
        let pick = |salt: u32, list: &[&str]| list[crate::math::hash3(seed, salt, 7) as usize % list.len()].to_string();
        let text = |k: &str, def: String| o.get(k).map_or(def, |(v, _)| v.clone());
        let walls: &[&str] = match style {
            Style::House => &["#d8c39a", "#c6d0cb", "#d9b394", "#e1dbcb", "#b7c2a4"],
            Style::Town => &["#c9a183", "#b9b0a0", "#d5c7a3", "#a9b4bd", "#c98f72"],
            Style::Shop => &["#d9d2c3", "#8f9ea6", "#c7ac84"],
        };
        let mut wall = text("wall", pick(1, walls));
        let grime = shade(&wall);
        if wall.starts_with('#') {
            wall += " rough=0.92";
        }
        let s = Spec {
            w,
            d,
            floors: floors as usize,
            h,
            style,
            top,
            pitch,
            grime,
            wall,
            trim: text("trim", "#ece6d8 rough=0.8".into()),
            frame: text("frame", "#f2f0e9 rough=0.5".into()),
            door: text("door", pick(2, &["#2f5444", "#7a2e2a", "#2e4663", "#4c5a3a"]) + " rough=0.5"),
            tiles: text("roofmat", pick(3, &["#9c4a35", "#56606a", "#7c3f33", "#6b5247"])),
            seed,
            lit,
            balcony: word("balcony").map_or(floors > 1.0, |v| !matches!(v.as_str(), "off" | "no" | "0")),
            inside,
        };
        self.place_building(l, &rest, name.as_deref().unwrap_or("building"), &s)
    }

    fn place_building(&mut self, l: &Line, rest: &Line, name: &str, s: &Spec) -> Res<()> {
        let key = format!("{s:?}");
        let built = &mut self.city.built;
        built.count += 1;
        if built.count > MAX_BUILDINGS {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_BUILDINGS} buildings"), "use fewer"));
        }
        let parts = match built.shapes.iter().find(|x| x.0 == key) {
            Some(x) => x.1.clone(),
            None => {
                if built.shapes.len() >= MAX_SHAPES {
                    let msg = format!("more than {MAX_SHAPES} different buildings");
                    return Err(self.err(l, &l.toks[0], msg, "repeat the same seed= and size"));
                }
                let parts = generate(s);
                built.shapes.push((key, parts.clone()));
                parts
            }
        };
        let mods = self.mods(rest, 1, false)?;
        let copies = mods.copies();
        let before = self.part_outer.clone();
        self.part_outer = cross(&before, &copies);
        self.frames.push(Frame { copies, mat: None });
        self.depth += 1;
        for (part, mat, mesh) in parts.iter() {
            self.mesh_part(l, &format!("{name}_{part}"), mat, mesh.clone());
        }
        self.depth -= 1;
        self.frames.pop();
        self.part_outer = before;
        self.cur = None;
        Ok(())
    }
}
