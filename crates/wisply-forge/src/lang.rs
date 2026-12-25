//! The `.forge` language: line tokenizer and interpreter that produces a [`Scene`].

use crate::diag::{Diag, nearest};
use crate::expr::{self, Scope};
use crate::math::{Aabb, V3, Xf, v3};
use crate::scene::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Debug)]
struct Tok {
    s: String,
    col: u32,
}

#[derive(Clone, Debug)]
struct Line {
    no: u32,
    indent: usize,
    toks: Vec<Tok>,
    file: Arc<str>,
}

struct Def {
    params: Vec<String>,
    /// `def knob(r=0.02)`: value used when the call leaves the parameter out
    defaults: Vec<Option<f64>>,
    lines: Vec<Line>,
}

const KEYWORDS: &[&str] = &[
    "at", "rot", "rotx", "roty", "rotz", "scale", "round", "bevel", "seg", "taper", "subd", "mirror", "rep", "ring",
    "mat", "pivot", "part", "model", "let", "def", "end", "use", "origin", "photo", "human", "morph", "creature", "on",
    "under",
];
/// Settings of a body: `sweep ".." path ".." smooth mat=brass` ends the options of the shape.
const MOD_KEYS: &[&str] = &[
    "mat", "parent", "detail", "seg", "taper", "subd", "round", "bevel", "blend", "tint", "wear", "dirt", "age",
    "rough", "metal", "emit", "tex", "color",
];
const STATEMENTS: &[&str] = &["part", "model", "let", "def", "end", "use", "origin"];

fn is_keyword(s: &str) -> bool {
    KEYWORDS.contains(&s)
}

/// Strip a `#` comment, keeping `#rrggbb` colours.
fn strip_comment(line: &str) -> &str {
    let b = line.as_bytes();
    let mut in_str = false;
    for i in 0..b.len() {
        match b[i] {
            b'"' => in_str = !in_str,
            b'#' if !in_str => {
                let prev_ok = i > 0 && matches!(b[i - 1], b' ' | b'\t' | b'=' | b'(' | b',' | b':' | b'>');
                let hex = b[i + 1..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
                let after = b.get(i + 1 + hex).copied();
                let ends = after.is_none_or(|c| !c.is_ascii_alphanumeric() && c != b'_');
                if prev_ok && matches!(hex, 3 | 6 | 8) && ends {
                    continue;
                }
                return &line[..i];
            }
            _ => {}
        }
    }
    line
}

fn tokenize(text: &str) -> Vec<Tok> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1.is_whitespace() {
            i += 1;
            continue;
        }
        let col = i as u32 + 1;
        let mut s = String::new();
        let mut depth = 0i32;
        while i < chars.len() {
            let c = chars[i].1;
            if c == '"' {
                s.push(c);
                i += 1;
                while i < chars.len() && chars[i].1 != '"' {
                    s.push(chars[i].1);
                    i += 1;
                }
                if i < chars.len() {
                    s.push('"');
                    i += 1;
                }
                continue;
            }
            if c.is_whitespace() && depth <= 0 {
                break;
            }
            if c == '(' {
                depth += 1;
            }
            if c == ')' {
                depth -= 1;
            }
            s.push(c);
            i += 1;
        }
        toks.push(Tok { s, col });
    }
    // split a glued leading operator: "-box" -> "-", "box"
    if let Some(t) = toks.first()
        && t.s.len() > 1
        && matches!(t.s.as_bytes()[0], b'-' | b'+' | b'&')
        && t.s.as_bytes()[1].is_ascii_alphabetic()
    {
        let t = toks.remove(0);
        toks.insert(0, Tok { s: t.s[1..].to_string(), col: t.col + 1 });
        toks.insert(0, Tok { s: t.s[..1].to_string(), col: t.col });
    }
    // join "h + 0.2" into "h+0.2" (not the leading body operator)
    let mut i = 1;
    while i < toks.len() {
        let op = toks[i].s.clone();
        let prev = toks[i - 1].s.clone();
        let prev_ok = !is_keyword(&prev)
            && !crate::scene::PRIM_NAMES.contains(&prev.as_str())
            && !prev.contains('=')
            && !prev.starts_with('"')
            && !(i == 1 && matches!(prev.as_str(), "+" | "-" | "&"));
        let ok_next = |t: &Tok| {
            let w = t.s.to_ascii_lowercase();
            let shape = crate::scene::PRIM_NAMES.contains(&synonym(&w).unwrap_or(&w));
            !is_keyword(&t.s) && !t.s.contains('=') && !shape
        };
        if i + 1 < toks.len() && matches!(op.as_str(), "+" | "-" | "*" | "/" | "^") && prev_ok && ok_next(&toks[i + 1])
        {
            let next = toks.remove(i + 1);
            toks.remove(i);
            toks[i - 1].s = format!("{prev}{op}{}", next.s);
        } else if (prev.ends_with(['+', '*', '/', '^']) || (prev.ends_with('-') && prev.len() > 1))
            && prev_ok
            && ok_next(&toks[i])
        {
            let next = toks.remove(i);
            toks[i - 1].s.push_str(&next.s);
        } else {
            i += 1;
        }
    }
    toks
}

/// `sweep "circle 0.01" mat=brass path "..." smooth`: settings between the options of the shape move behind them.
fn shape_first(l: &Line, k: usize) -> Line {
    let mut l2 = l.clone();
    let rest = l2.toks.split_off((k + 1).min(l2.toks.len()));
    let own = |t: &Tok| {
        t.s.starts_with('"')
            || t.s.contains('=')
            || matches!(t.s.to_ascii_lowercase().as_str(), "path" | "smooth" | "closed")
    };
    let end = rest.iter().position(|t| !own(t)).unwrap_or(rest.len());
    let set = |t: &Tok| t.s.split_once('=').is_some_and(|(k, _)| MOD_KEYS.contains(&k));
    l2.toks.extend(rest[..end].iter().filter(|t| !set(t)).cloned());
    l2.toks.extend(rest[..end].iter().filter(|t| set(t)).cloned());
    l2.toks.extend(rest[end..].iter().cloned());
    l2
}

/// Common synonyms -> canonical words (whole words only).
pub fn synonym(w: &str) -> Option<&'static str> {
    Some(match w {
        "cylinder" | "cylinders" | "cylindre" | "column" | "rod" => "cyl",
        "ball" | "sph" | "globe" => "sphere",
        "cube" | "block" | "cuboid" | "brick_shape" | "rect3" => "box",
        "donut" | "doughnut" | "ringshape" => "torus",
        "pipe" | "hollow" => "tube",
        "extrude" | "extrusion" | "prism" => "ext",
        "revolve" | "spin" | "rotate_profile" => "lathe",
        "ramp" | "slope" => "wedge",
        "pill" => "capsule",
        "quad" | "floor" => "plane",
        "pos" | "position" | "move" | "translate" | "offset" | "loc" | "location" => "at",
        "rotate" | "rotation" | "turn" | "angle" => "rot",
        "rounded" | "fillet" | "radius_round" | "roundness" | "rounding" => "round",
        "chamfer" => "bevel",
        "subdiv" | "subsurf" | "subdivide" | "subdivision" => "subd",
        "segments" | "segs" | "sides" | "res" => "seg",
        "mirrored" | "symmetry" | "sym" => "mirror",
        "array" | "repeat" | "copies" => "rep",
        "radial" | "circular" | "around" => "ring",
        "material" | "colour" | "color" | "paint_with" => "mat",
        "size" | "scaled" => "scale",
        _ => return None,
    })
}

/// Words that start a 2D profile.
const PROFILE_WORDS: &[&str] = &["rect", "circle", "rounded", "ngon", "star", "bent", "poly", "curve"];

/// Modifiers that may stand before the shape on a body line.
const MOD_FIRST: &[&str] = &[
    "at", "rot", "rotx", "roty", "rotz", "scale", "round", "bevel", "seg", "taper", "subd", "mirror", "rep", "ring",
    "mat", "on", "under",
];

/// Words after which `name(a, b, c)` is split into separate values.
const SPLIT_CALLS: &[&str] = &[
    "at",
    "pos",
    "position",
    "rot",
    "rotate",
    "rotation",
    "scale",
    "pivot",
    "rep",
    "ring",
    "box",
    "sphere",
    "cyl",
    "cylinder",
    "cone",
    "capsule",
    "torus",
    "wedge",
    "tube",
    "plane",
    "cube",
    "ball",
    "move",
    "translate",
    "round",
    "seg",
    "bevel",
];

fn split_commas(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    for t in toks {
        if t.s.starts_with('"') {
            out.push(t);
            continue;
        }
        if let Some(p) = t.s.find('(')
            && t.s.ends_with(')')
            && SPLIT_CALLS.contains(&t.s[..p].to_ascii_lowercase().as_str())
        {
            out.push(Tok { s: t.s[..p].to_string(), col: t.col });
            let inner = &t.s[p + 1..t.s.len() - 1];
            let mut col = t.col + p as u32 + 1;
            for a in split_top(inner) {
                let a2 = a.trim();
                if !a2.is_empty() {
                    out.push(Tok { s: a2.to_string(), col });
                }
                col += a.len() as u32 + 1;
            }
            continue;
        }
        if t.s == "," {
            continue;
        }
        if t.s.len() > 1 && t.s.ends_with(',') && !t.s.contains('(') {
            out.push(Tok { s: t.s.trim_end_matches(',').to_string(), col: t.col });
            continue;
        }
        // "1,0,0" glued
        if t.s.contains(',') && !t.s.contains('(') && !t.s.contains('=') {
            let mut col = t.col;
            for a in t.s.split(',') {
                if !a.is_empty() {
                    out.push(Tok { s: a.to_string(), col });
                }
                col += a.len() as u32 + 1;
            }
            continue;
        }
        out.push(t);
    }
    out
}

fn canon_toks(toks: &mut [Tok], own: &HashSet<String>) {
    for i in 0..toks.len() {
        let prev = if i > 0 { toks[i - 1].s.to_ascii_lowercase() } else { String::new() };
        if matches!(prev.as_str(), "let" | "def" | "set" | "part" | "model" | "on" | "under") {
            continue;
        }
        if toks.get(i + 1).is_some_and(|t| t.s == "=") {
            continue;
        }
        let low = toks[i].s.to_ascii_lowercase();
        if let Some(c) = synonym(&low).filter(|_| !own.contains(&toks[i].s)) {
            toks[i].s = c.to_string();
            continue;
        }
        // key synonyms: colour= material= position= ...
        if let Some(p) = low.find('=')
            && !low.starts_with('"')
        {
            let key = &low[..p];
            let new = match key {
                "material" => Some("mat"),
                "colour" => Some("color"),
                "smooth" | "blend" => Some("blend"),
                "segments" | "segs" => Some("seg"),
                "texture" | "texsize" => Some("tex"),
                "roughness" => Some("rough"),
                "metallic" | "metalness" => Some("metal"),
                "emission" | "emissive" | "glow" => Some("emit"),
                "worn" => Some("wear"),
                "dirty" | "grime" => Some("dirt"),
                "aged" | "rust" => Some("age"),
                _ => None,
            };
            if let Some(n) = new {
                toks[i].s = format!("{n}{}", &toks[i].s[p..]);
            }
        }
    }
}

/// Lines that open a block of bodies.
fn opens_block(l: &Line) -> bool {
    matches!(l.toks[0].s.to_ascii_lowercase().as_str(), "part" | "def" | "model")
}

/// Can modifiers be written behind this line?
fn takes_modifiers(l: &Line) -> bool {
    !flow::is_line(&l.toks)
        && !matches!(
            l.toks[0].s.to_ascii_lowercase().as_str(),
            "let"
                | "set"
                | "def"
                | "use"
                | "model"
                | "origin"
                | "end"
                | "style"
                | "photo"
                | "human"
                | "morph"
                | "env"
                | "creature"
                | "joint"
                | "camera"
        )
}

/// A remark in words between the lines of a model (`Note: the lid is only roughly placed.`). It is read like a
/// comment.
pub(crate) fn is_prose(line: &str) -> bool {
    let line = line.trim().trim_start_matches(['-', '*', '>', ' ']);
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some(first) = words.first() else { return false };
    let known = |w: &str| {
        let w = w.trim_end_matches(':').to_ascii_lowercase();
        is_keyword(&w) || PRIM_NAMES.contains(&w.as_str()) || PROFILE_WORDS.contains(&w.as_str())
    };
    let plain = |w: &&&str| {
        let w = w.trim_matches(|c: char| c.is_ascii_punctuation());
        w.chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '\u{2019}')) && !w.is_empty()
    };
    let label = first.ends_with(':') && first.len() > 1;
    let sentence = line.ends_with(['.', '!', '?', ':', ';']);
    !known(first)
        && !words.get(1).is_some_and(|w| label && known(w))
        && words.len() >= if label { 3 } else { 5 }
        && words.iter().filter(plain).count() * 5 >= words.len() * 3
        && (label || sentence)
}

fn lines_of(file: &Arc<str>, text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    // `def pipe(r)`: from then on `pipe` is the own shape, not another word for `tube`
    let def_name = |s: &str| {
        let s = s.trim_start().strip_prefix("def ")?.trim_start();
        Some(s.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next()?.to_string())
    };
    let own: HashSet<String> = text.lines().filter_map(def_name).collect();
    for (n, raw) in text.lines().enumerate() {
        let body = strip_comment(raw);
        // a markdown code fence around pasted model text is not part of the model
        if body.trim().is_empty() || body.trim_start().starts_with("```") || is_prose(body) {
            continue;
        }
        let indent = body.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        let mut toks = tokenize(body);
        // a `for`/`if` header is an expression: `round(x)` and `size` must stay as written
        if !flow::is_line(&toks) {
            toks = split_commas(toks);
            // `spin` and `turn` are kinds of a joint there, not shapes and modifiers
            if !(motion::is_line(&toks)) {
                canon_toks(&mut toks, &own);
            }
        }
        if toks.is_empty() {
            continue;
        }
        // `sphere 0.5 & box 0.3 0.2 0.1`: a boolean written on the same line starts its own body line
        let is_shape =
            |t: &Tok| PRIM_NAMES.contains(&t.s.split('(').next().unwrap_or("").to_ascii_lowercase().as_str());
        while let Some(j) = (2..toks.len().saturating_sub(1))
            .rev()
            .find(|&j| matches!(toks[j].s.as_str(), "-" | "&" | "+") && is_shape(&toks[j + 1]) && is_shape(&toks[0]))
        {
            let tail = toks.split_off(j);
            out.push(Line { no: n as u32 + 1, indent, toks: std::mem::take(&mut toks), file: file.clone() });
            toks = tail;
        }
        // a line of modifiers only (`rep 2 0 -0.18 0`) continues the line above it
        let lead = toks[0].s.to_ascii_lowercase();
        let has_shape = toks.iter().any(|t| {
            let w = t.s.split('(').next().unwrap_or("").to_ascii_lowercase();
            PRIM_NAMES.contains(&w.as_str()) || PROFILE_WORDS.contains(&w.as_str()) || t.s.starts_with('"')
        });
        if MOD_FIRST.contains(&lead.as_str())
            && !has_shape
            && let Some(prev) = out.last_mut()
            && takes_modifiers(prev)
        {
            // `mirror x` on the level of the bodies speaks of all of them, further in only of the last one
            let whole = lead == "mirror" && indent <= prev.indent && !opens_block(prev);
            let from = if whole {
                let above = |l: &Line| l.indent < indent || opens_block(l) || !Arc::ptr_eq(&l.file, file);
                out.iter().rposition(above).map_or(0, |k| k + 1)
            } else {
                out.len() - 1
            };
            for l in out[from..].iter_mut().filter(|l| takes_modifiers(l)) {
                // in front of a `for` behind that line
                let end = flow::tail(l).unwrap_or(l.toks.len());
                l.toks.splice(end..end, toks.iter().cloned());
            }
            continue;
        }
        out.push(Line { no: n as u32 + 1, indent, toks, file: file.clone() });
    }
    out
}

/// Modifiers of one line.
#[derive(Clone, Debug, Default)]
struct Mods {
    at: V3,
    rot: V3,
    scale: Option<V3>,
    round: f32,
    bevel: f32,
    seg: Option<u32>,
    taper: Option<f32>,
    subd: Option<u32>,
    mirror: u8,
    rep: Option<(u32, V3)>,
    /// count, radius, axis (0 = x, 1 = y, 2 = z)
    ring: Option<(u32, f32, u8)>,
    mat: Option<MatSpec>,
    mat_params: Vec<(String, Tok)>,
    blend: Option<f32>,
    pivot: Option<V3>,
    parent: Option<String>,
    detail: Option<Detail>,
    /// `on 0.7`, `under shelf`
    on: Option<stand::Stand>,
    /// `axis=x`, and the turn it means for the shape of this line
    axis: Option<u8>,
    lay: Option<Xf>,
}

impl Mods {
    fn copies(&self) -> Vec<Xf> {
        let mut s = Xf::scale(self.scale.unwrap_or(v3(1.0, 1.0, 1.0)));
        if let Some(lay) = &self.lay {
            s = lay.then(&s);
        }
        let rs = Xf::rot_xyz(self.rot).then(&s);
        let mut base: Vec<Xf> = match self.ring {
            Some((n, r, axis)) => (0..n.max(1))
                .map(|i| {
                    let a = 360.0 * i as f32 / n.max(1) as f32;
                    let (turn, out) = match axis {
                        0 => (Xf::rot_xyz(v3(a, 0.0, 0.0)), v3(0.0, r, 0.0)),
                        1 => (Xf::rot_y(-a), v3(r, 0.0, 0.0)),
                        _ => (Xf::rot_xyz(v3(0.0, 0.0, a)), v3(r, 0.0, 0.0)),
                    };
                    Xf::translate(self.at).then(&turn).then(&Xf::translate(out)).then(&rs)
                })
                .collect(),
            None => vec![Xf::translate(self.at).then(&rs)],
        };
        if let Some((n, d)) = self.rep {
            let mut v = Vec::new();
            for i in 0..n.max(1) {
                for b in &base {
                    v.push(Xf::translate(d * i as f32).then(b));
                }
            }
            base = v;
        }
        if self.mirror != 0 {
            let mut v = base.clone();
            for m in 1u8..8 {
                if m & !self.mirror != 0 {
                    continue;
                }
                for b in &base {
                    v.push(Xf::mirror(m).then(b));
                }
            }
            base = v;
        }
        base
    }
    /// The mirror axes that would only lay the body onto itself: it stands in the middle and both
    /// of its halves are the same.
    fn own_halves(&self, prim: &Prim) -> u8 {
        if self.rot != V3::ZERO || self.ring.is_some() {
            return 0;
        }
        let round = self.seg.is_none_or(|n| n % 4 == 0);
        let same = match prim {
            Prim::Box { .. } => 0b111,
            Prim::Sphere { .. } | Prim::Capsule { .. } | Prim::Tube { .. } | Prim::Cyl { .. } if round => 0b111,
            Prim::Torus { .. } if round => 0b111,
            Prim::Cone { .. } if round => 0b101,
            Prim::Ext { .. } => 0b100,
            _ => 0,
        };
        // a body laid along another axis has its halves there
        let same = match (self.axis, prim) {
            (Some(k), Prim::Ext { .. }) => 1 << k,
            (Some(k), Prim::Cone { .. }) => same.min(0b111 & !(1 << k)),
            _ => same,
        };
        let same = if self.taper.is_some() { same & 0b101 } else { same };
        let shift = self.rep.map_or(V3::ZERO, |r| r.1);
        (0..3).filter(|&k| self.at[k] == 0.0 && shift[k] == 0.0).fold(0, |m, k| m | 1 << k) & same
    }
    fn is_transform(&self) -> bool {
        self.at != V3::ZERO
            || self.rot != V3::ZERO
            || self.scale.is_some()
            || self.mirror != 0
            || self.rep.is_some()
            || self.ring.is_some()
    }
}

/// Merge modifiers parsed after an auto-corrected word into the ones before it.
fn merge_mods(m: &mut Mods, r: Mods) {
    if r.at != V3::ZERO {
        m.at = r.at;
    }
    if r.rot != V3::ZERO {
        m.rot = r.rot;
    }
    m.taper = r.taper.or(m.taper);
    m.subd = r.subd.or(m.subd);
    m.scale = r.scale.or(m.scale);
    if r.round > 0.0 {
        m.round = r.round;
    }
    if r.bevel > 0.0 {
        m.bevel = r.bevel;
    }
    m.seg = r.seg.or(m.seg);
    m.mirror |= r.mirror;
    m.rep = r.rep.or(m.rep);
    m.ring = r.ring.or(m.ring);
    m.mat = r.mat.or(m.mat.take());
    m.mat_params.extend(r.mat_params);
    m.blend = r.blend.or(m.blend);
    m.pivot = r.pivot.or(m.pivot);
    m.parent = r.parent.or(m.parent.take());
    m.detail = r.detail.or(m.detail);
    m.on = r.on.or(m.on.take());
    m.axis = r.axis.or(m.axis);
}

fn cross(outer: &[Xf], inner: &[Xf]) -> Vec<Xf> {
    let mut v = Vec::with_capacity(outer.len() * inner.len());
    for o in outer {
        for i in inner {
            v.push(o.then(i));
        }
    }
    v
}

mod city;
mod decal;
mod flow;
mod kit;
mod motion;
mod nature;
mod outlines;
mod place;
mod stand;

struct Frame {
    copies: Vec<Xf>,
    mat: Option<MatSpec>,
}

struct Interp<'a> {
    diags: Vec<Diag>,
    scopes: Vec<HashMap<String, f64>>,
    defs: HashMap<String, Arc<Def>>,
    scene: Scene,
    cur: Option<usize>,
    part_outer: Vec<Xf>,
    frames: Vec<Frame>,
    used: HashSet<PathBuf>,
    depth: u32,
    loader: &'a dyn Fn(&Path) -> std::io::Result<String>,
    check_only: bool,
    /// round / bevel / seg written on the part line: defaults for its bodies
    part_defaults: (f32, f32, Option<u32>),
    /// `let skin = skin(#f2c49b)`: word variables, replaced token by token
    words: HashMap<String, String>,
    /// further shapes of one line (`text`: one per letter), pushed with the same modifiers
    more_prims: Vec<Prim>,
    /// `room` waiting for its `door` / `window` lines (built at the next room or the end)
    room: Option<kit::RoomSpec>,
    own_windows: bool,
    city: city::City,
    /// used models (`use "chair" at 1 0 0`) and the files on the way to this one
    models: HashMap<String, Arc<place::Used>>,
    groups: HashMap<String, u32>,
    nest: place::Nest,
    /// `joint` lines, joined to their parts at the end
    joints: Vec<crate::motion::Line>,
    /// parts made by each call of a `def` and each place of a used model
    calls: crate::joints::Groups,
    /// parts named by the `joint` lines, known before anything runs
    jointed: HashSet<String>,
    /// the `def` whose shapes make a part of their own
    def_part: Option<String>,
    explode: Option<crate::moves::Explode>,
    /// limits of `for`/`if`
    flow: flow::Flow,
    /// parts of a def with the parent of the same call
    near_parents: Vec<(String, String)>,
    /// what the `gear` line just read makes
    gear: Option<crate::gear::Gear>,
}

struct ScopeView<'a>(&'a [HashMap<String, f64>]);
impl Scope for ScopeView<'_> {
    fn get(&self, name: &str) -> Option<f64> {
        self.0.iter().rev().find_map(|s| s.get(name).copied())
    }
    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.0.iter().flat_map(|s| s.keys().cloned()).collect();
        v.sort();
        v
    }
}

type Res<T> = Result<T, Box<Diag>>;

/// Output of [`parse`].
pub struct Parsed {
    pub scene: Scene,
    pub diags: Vec<Diag>,
}

/// Parse and evaluate a `.forge` source. `file` is used in messages and to resolve `use`.
pub fn parse(file: &str, text: &str, loader: &dyn Fn(&Path) -> std::io::Result<String>, check_only: bool) -> Parsed {
    parse_seeded(file, text, loader, check_only, 0)
}

/// Like [`parse`] for variant `seed` of `--variants` (`seed` is a variable, `rnd()` changes with it).
pub fn parse_seeded(
    file: &str,
    text: &str,
    loader: &dyn Fn(&Path) -> std::io::Result<String>,
    check_only: bool,
    seed: u32,
) -> Parsed {
    parse_in(file, text, loader, check_only, seed, place::Nest::top(file))
}

fn parse_in(
    file: &str,
    text: &str,
    loader: &dyn Fn(&Path) -> std::io::Result<String>,
    check_only: bool,
    seed: u32,
    nest: place::Nest,
) -> Parsed {
    let file_rc: Arc<str> = file.into();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace(['\u{a0}', '\r'], " ");
    let text = text.as_str();
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or("model").to_string();
    let mut it = Interp {
        diags: Vec::new(),
        scopes: vec![HashMap::new()],
        defs: HashMap::new(),
        scene: Scene {
            name: stem,
            parts: Vec::new(),
            origin: Origin::Bottom,
            file: file_rc.clone(),
            style: Default::default(),
            seed,
            photos: Vec::new(),
            humans: Vec::new(),
            creatures: Vec::new(),
            env: None,
            motion: Default::default(),
            decals: Vec::new(),
            world: false,
            nature: Default::default(),
        },
        cur: None,
        part_outer: vec![Xf::IDENTITY],
        frames: Vec::new(),
        used: HashSet::new(),
        depth: 0,
        words: HashMap::new(),
        loader,
        check_only,
        part_defaults: (0.0, 0.0, None),
        more_prims: Vec::new(),
        room: None,
        own_windows: false,
        city: Default::default(),
        models: HashMap::new(),
        groups: HashMap::new(),
        nest,
        joints: Vec::new(),
        calls: Vec::new(),
        jointed: HashSet::new(),
        def_part: None,
        explode: None,
        flow: Default::default(),
        near_parents: Vec::new(),
        gear: None,
    };
    if let Ok(p) = std::fs::canonicalize(file) {
        it.used.insert(p);
    }
    it.scopes[0].insert("seed".into(), seed as f64);
    it.scopes[0].insert("__seed".into(), seed as f64);
    let lines = lines_of(&file_rc, text);
    it.own_windows = kit::own_windows(&lines);
    let joint = |l: &&Line| l.toks.first().is_some_and(|t| t.s == "joint");
    it.jointed = lines.iter().filter(joint).filter_map(|l| l.toks.get(1)).map(|t| t.s.clone()).collect();
    it.run(&lines);
    it.finish();
    Parsed { scene: it.scene, diags: it.diags }
}

impl Interp<'_> {
    fn err(&self, l: &Line, t: &Tok, msg: impl Into<String>, hint: impl Into<String>) -> Box<Diag> {
        Box::new(Diag::error(&l.file, l.no, t.col, msg, hint))
    }
    /// Copy count of rep/ring: 1..=1000, more is refused (it would only make a slow, huge mesh).
    fn copies(&mut self, l: &Line, t: &Tok, what: &str) -> Result<u32, Box<Diag>> {
        let n = self.num(l, t)?.round();
        if !(1.0..=1000.0).contains(&n) {
            return Err(self.err(
                l,
                t,
                format!("{what} makes {n} copies (allowed 1..1000)"),
                "a row of 20 planks: rep 20 0.1 0 0; for clutter use fewer, bigger copies",
            ));
        }
        Ok(n as u32)
    }

    fn warn(&mut self, l: &Line, msg: impl Into<String>) {
        self.warn_fix(l, msg, "");
    }
    fn warn_fix(&mut self, l: &Line, msg: impl Into<String>, fix: &str) {
        let mut d = Diag::warn(&l.file, l.no, msg);
        d.hint = fix.to_string();
        let said = |o: &Diag| o.line == d.line && o.msg == d.msg && o.file == d.file;
        if self.diags.iter().filter(|d| !d.is_error()).count() < 50 && !self.diags.iter().any(said) {
            self.diags.push(d);
        }
    }
    fn num(&mut self, l: &Line, t: &Tok) -> Res<f32> {
        let src = t.s.trim_matches('"');
        match expr::eval(src, &ScopeView(&self.scopes)) {
            Ok((v, warns)) => {
                for w in warns {
                    self.warn(l, w);
                }
                Ok(v as f32)
            }
            Err(e) => Err(Box::new(Diag::error(&l.file, l.no, t.col + e.pos as u32, e.msg, e.hint))),
        }
    }
    fn num_str(&mut self, l: &Line, col: u32, src: &str) -> Res<f32> {
        match expr::eval(src, &ScopeView(&self.scopes)) {
            Ok((v, warns)) => {
                for w in warns {
                    self.warn(l, w);
                }
                Ok(v as f32)
            }
            Err(e) => Err(Box::new(Diag::error(&l.file, l.no, col, e.msg, e.hint))),
        }
    }

    fn run(&mut self, lines: &[Line]) {
        let mut i = 0;
        while i < lines.len() {
            if self.diags.iter().filter(|d| d.is_error()).count() >= 8 {
                return;
            }
            let l = &lines[i];
            if flow::is_line(&l.toks) {
                i = self.flow_stmt(lines, i);
                continue;
            }
            if let Some(k) = flow::tail(l) {
                i = self.flow_tail(lines, i, k);
                continue;
            }
            let head = l.toks[0].s.to_ascii_lowercase();
            if head == "def" {
                let (end, r) = self.def(lines, i);
                if let Err(d) = r {
                    self.diags.push(*d);
                }
                i = end;
                continue;
            }
            if let Err(d) = self.stmt(l) {
                self.diags.push(*d);
            }
            i += 1;
        }
    }

    fn def(&mut self, lines: &[Line], i: usize) -> (usize, Res<()>) {
        let l = &lines[i];
        // collect body
        let mut j = i + 1;
        let mut body = Vec::new();
        let indented = lines.get(j).is_some_and(|n| n.indent > l.indent);
        let mut closed = false;
        while j < lines.len() {
            let n = &lines[j];
            let is_end = n.toks[0].s == "end" && n.toks.len() == 1;
            if indented {
                if n.indent <= l.indent {
                    if is_end {
                        j += 1;
                    }
                    closed = true;
                    break;
                }
                if is_end && !flow::inner_end(&body, n, true) {
                    j += 1;
                    closed = true;
                    break;
                }
            } else if is_end && !flow::inner_end(&body, n, false) {
                j += 1;
                closed = true;
                break;
            }
            body.push(n.clone());
            j += 1;
        }
        if !indented && !closed {
            return (
                j,
                Err(self.err(l, &l.toks[0], "def without body", "indent the lines of the def, or end it with 'end'")),
            );
        }
        // header: def name(a, b) | def name a b
        let rest: Vec<&Tok> = l.toks[1..].iter().collect();
        if rest.is_empty() {
            return (j, Err(self.err(l, &l.toks[0], "def needs a name", "def leg(h)")));
        }
        let joined: String = rest.iter().map(|t| t.s.as_str()).collect::<Vec<_>>().join(" ");
        let (name, raw_params): (String, Vec<String>) = if let Some(p) = joined.find('(') {
            let name = joined[..p].trim().to_string();
            let inner = joined[p + 1..].trim_end().trim_end_matches(')');
            let mut v = Vec::new();
            for piece in inner.split(',') {
                if piece.contains('=') {
                    v.push(piece.replace(' ', ""));
                } else {
                    v.extend(piece.split(' ').filter(|s| !s.is_empty()).map(|s| s.to_string()));
                }
            }
            (name, v)
        } else {
            (rest[0].s.clone(), rest[1..].iter().map(|t| t.s.clone()).collect())
        };
        // `r=0.02`: a parameter with a default value
        let mut params = Vec::new();
        let mut defaults = Vec::new();
        for p in raw_params {
            match p.split_once('=') {
                Some((n, v)) => {
                    let d = match expr::eval(v, &ScopeView(&self.scopes)) {
                        Ok((d, _)) => d,
                        Err(e) => {
                            return (j, Err(self.err(l, rest[0], format!("default of '{n}': {}", e.msg), e.hint)));
                        }
                    };
                    params.push(n.to_string());
                    defaults.push(Some(d));
                }
                None => {
                    params.push(p);
                    defaults.push(None);
                }
            }
        }
        let valid = |s: &str| {
            !s.is_empty()
                && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        // an own gear() from before there was the shape stays what it is
        let own = matches!(name.as_str(), "gear" | "rack");
        if !valid(&name) || is_keyword(&name) || (PRIM_NAMES.contains(&name.as_str()) && !own) {
            return (j, Err(self.err(l, rest[0], format!("bad def name '{name}'"), "use a new name, e.g. def leg(h)")));
        }
        for p in &params {
            if !valid(p) || is_keyword(p) {
                return (
                    j,
                    Err(self.err(
                        l,
                        rest[0],
                        format!("bad parameter '{p}'"),
                        "parameters are plain names: def leg(h, r)",
                    )),
                );
            }
        }
        self.defs.insert(name, Arc::new(Def { params, defaults, lines: body }));
        (j, Ok(()))
    }

    fn stmt(&mut self, l: &Line) -> Res<()> {
        let subst;
        let l = if self.words.is_empty() || l.toks[0].s.eq_ignore_ascii_case("let") {
            l
        } else {
            subst = self.subst_words(l);
            &subst
        };
        let t0 = &l.toks[0];
        let head = t0.s.to_ascii_lowercase();
        if !matches!(head.as_str(), "scatter" | "decal")
            && let Some(i) = city::on_terrain_at(&l.toks)
        {
            return self.on_terrain(l, i);
        }
        match head.as_str() {
            "model" => {
                if let Some(n) = l.toks.get(1) {
                    self.scene.name = n.s.trim_matches('"').to_string();
                }
                Ok(())
            }
            "let" | "set" => self.let_stmt(l, 1),
            "end" => Err(self.err(l, t0, "'end' without 'def'", "remove this line")),
            "use" => self.use_stmt(l),
            "origin" => self.origin(l),
            "style" if !self.defs.contains_key("style") && !self.words.contains_key("style") => self.style_stmt(l),
            "photo" if !self.defs.contains_key("photo") => self.photo_stmt(l),
            "env" | "hdri" if !self.defs.contains_key(t0.s.as_str()) && !self.words.contains_key(t0.s.as_str()) => {
                self.env_stmt(l)
            }
            "water" | "river" | "waterfall" | "shot" | "focus" | "emit" | "fog" | "clouds" | "rays" | "travel"
            | "ride" | "plant" | "crag" | "fur" | "feathers"
                if !self.defs.contains_key(t0.s.as_str()) && l.toks.get(1).is_none_or(|t| t.s != "=") =>
            {
                self.nature_stmt(l, &head)
            }
            "human" | "person" if !self.defs.contains_key(t0.s.as_str()) => self.human_stmt(l),
            "morph" if !self.defs.contains_key("morph") => self.morph_stmt(l),
            "creature" | "animal" | "dino" if !self.defs.contains_key(t0.s.as_str()) => self.creature_stmt(l),
            "part" => self.part(l),
            "explode" if !self.defs.contains_key("explode") => self.explode_stmt(l),
            "room" if !self.defs.contains_key("room") => self.room_stmt(l),
            "door" | "window" | "opening" if !self.defs.contains_key(t0.s.as_str()) && self.room.is_some() => {
                self.opening_stmt(l, &head)
            }
            "scatter" if !self.defs.contains_key("scatter") => self.scatter_stmt(l),
            k @ ("storey" | "roof" | "stairs" | "balcony" | "chimney") if !self.defs.contains_key(k) => {
                self.house_stmt(l, k)
            }
            "decal" if !self.defs.contains_key("decal") => self.decal_stmt(l),
            "building" if !self.defs.contains_key("building") && l.toks.get(1).is_some_and(|t| t.s != "=") => {
                self.building_stmt(l)
            }
            k @ ("road" | "terrain" | "pad")
                if !self.defs.contains_key(k) && l.toks.get(1).is_some_and(|t| t.s != "=") =>
            {
                self.city_stmt(l, k)
            }
            "joint" | "camera" if motion::is_line(&l.toks) && !self.defs.contains_key(t0.s.as_str()) => {
                if head == "joint" { self.joint_stmt(l) } else { self.camera_stmt(l) }
            }
            _ => {
                if l.toks.len() >= 3 && l.toks[1].s == "=" {
                    return self.let_stmt(l, 0);
                }
                if let Some(p) = t0.s.find('=')
                    && l.toks.len() == 1
                    && !t0.s[..p].contains(['(', '"'])
                {
                    let (n, v) = t0.s.split_at(p);
                    let fake = Line {
                        toks: vec![
                            Tok { s: n.to_string(), col: t0.col },
                            Tok { s: "=".into(), col: t0.col + p as u32 },
                            Tok { s: v[1..].to_string(), col: t0.col + p as u32 + 1 },
                        ],
                        ..l.clone()
                    };
                    return self.let_stmt(&fake, 0);
                }
                self.body(l)
            }
        }
    }

    fn let_stmt(&mut self, l: &Line, start: usize) -> Res<()> {
        let toks = &l.toks[start..];
        // let a = expr  | let a=expr
        let (name, name_tok, expr_toks): (String, &Tok, Vec<&Tok>) = if toks.len() >= 2 && toks[1].s == "=" {
            (toks[0].s.clone(), &toks[0], toks[2..].iter().collect())
        } else if let Some(t) = toks.first()
            && let Some(p) = t.s.find('=')
        {
            let name = t.s[..p].to_string();
            let mut v: Vec<&Tok> = toks[1..].iter().collect();
            if p + 1 < t.s.len() {
                // value glued: let a=1 -> evaluate the glued part below
                let rest = t.s[p + 1..].to_string();
                if rest.starts_with('"') {
                    self.words.insert(name, rest);
                    return Ok(());
                }
                let val = self.num_str(l, t.col + p as u32 + 1, &rest)?;
                if v.is_empty() {
                    return self.assign(l, t, &name, val);
                }
                v.clear();
            }
            (name, t, v)
        } else {
            let t = toks.first().unwrap_or(&l.toks[0]);
            return Err(self.err(l, t, "let needs '='", "let w = 0.45"));
        };
        if expr_toks.is_empty() {
            return Err(self.err(l, name_tok, format!("let {name} has no value"), format!("let {name} = 0.45")));
        }
        let src: String = expr_toks.iter().map(|t| t.s.as_str()).collect::<Vec<_>>().join(" ");
        // an outline or another text: `let body = "curve 0,0 0.2,0.1 0,0.5 mirror"`
        if src.starts_with('"') {
            self.words.insert(name, src);
            return Ok(());
        }
        // a material or colour value (`let skin = skin(#f2c49b)`, `let red = #c03020`): a word variable
        if expr::eval(&src, &ScopeView(&self.scopes)).is_err()
            && (src.contains('#')
                || expr_toks.iter().any(|t| crate::material::lookup(t.s.split('(').next().unwrap_or("")).is_some()))
        {
            self.words.insert(name, src);
            return Ok(());
        }
        let val = self.num_str(l, expr_toks[0].col, &src)?;
        self.assign(l, name_tok, &name, val)
    }

    /// The text of `let NAME = words`; `$NAME`, as other languages write it, means the same.
    fn word(&self, name: &str) -> Option<&String> {
        self.words.get(name).or_else(|| self.words.get(name.strip_prefix('$')?))
    }

    /// Replace word variables: `mat=skin` / `mat skin` / `tint=c` take the text of `let skin = ...`.
    fn subst_words(&self, l: &Line) -> Line {
        let mut out = l.clone();
        out.toks.clear();
        for (k, t) in l.toks.iter().enumerate() {
            if let Some(v) = self.word(&t.s).filter(|v| v.starts_with('"')) {
                // a text stands only where a text belongs: `part body` stays the part called body
                let takes = ["ext", "lathe", "sweep", "path", "text", "cable", "mesh", "mat"];
                let here = k > 0 && takes.contains(&l.toks[k - 1].s.as_str());
                out.toks.push(if here { Tok { s: v.clone(), col: t.col } } else { t.clone() });
            } else if let Some(v) = self.word(&t.s) {
                out.toks.extend(v.split_whitespace().map(|w| Tok { s: w.to_string(), col: t.col }));
            } else if let Some(p) = t.s.find('=')
                && let Some(v) = self.word(&t.s[p + 1..])
            {
                // mat=wood with `let wood = oak tint=#a06030` -> mat=oak tint=#a06030
                for (i, w) in v.split_whitespace().enumerate() {
                    let s = if i == 0 { format!("{}{w}", &t.s[..=p]) } else { w.to_string() };
                    out.toks.push(Tok { s, col: t.col });
                }
            } else {
                out.toks.push(t.clone());
            }
        }
        out
    }

    fn assign(&mut self, l: &Line, t: &Tok, name: &str, val: f32) -> Res<()> {
        let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(self.err(l, t, format!("bad variable name '{name}'"), "names use letters, digits and _"));
        }
        let own = matches!(name, "gear" | "rack");
        if is_keyword(name) || (PRIM_NAMES.contains(&name) && !own) || name == "pi" {
            return Err(self.err(
                l,
                t,
                format!("'{name}' is a reserved word"),
                format!("pick another name, e.g. {name}_v"),
            ));
        }
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), val as f64);
        }
        Ok(())
    }

    /// `photo "file.jpg" [az=0] [el=10] [crop=x0,y0,x1,y1] [nofit] [noback] [notint] [nowarp] [norefit]`
    fn photo_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "photo \"front.jpg\" az=0 el=10";
        let Some(t) = l.toks.get(1).filter(|t| t.s.starts_with('"')) else {
            return Err(self.err(l, &l.toks[0], "photo needs a file name in quotes", usage));
        };
        let mut p =
            crate::photo::PhotoSpec { path: t.s.trim_matches('"').to_string(), line: l.no, ..Default::default() };
        for t in l.toks[2..].iter().cloned() {
            let low = t.s.to_ascii_lowercase();
            let (k, v) = low.split_once('=').unwrap_or((low.as_str(), ""));
            match k {
                "az" | "yaw" | "angle" => p.az = self.num(l, &Tok { s: v.to_string(), col: t.col })?,
                "el" | "pitch" | "elev" => p.el = self.num(l, &Tok { s: v.to_string(), col: t.col })?,
                "crop" => {
                    let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if n.len() != 4 {
                        return Err(self.err(l, &t, "crop needs 4 fractions", "crop=0.1,0.0,0.9,1.0"));
                    }
                    p.crop = Some([n[0], n[1], n[2], n[3]]);
                }
                "nofit" => p.fit = false,
                "noback" => p.back = false,
                "notint" => p.tint = false,
                "nowarp" => p.warp = false,
                "norefit" => p.refit = false,
                _ => self.warn(
                    l,
                    format!(
                        "photo option '{}' unknown, ignored (az= el= crop= nofit noback notint nowarp norefit)",
                        t.s
                    ),
                ),
            }
        }
        self.scene.photos.push(p);
        Ok(())
    }

    /// `env sunset` or `env "sky.hdr" turn=90 ev=0.5 nobg`: the light of the preview
    fn env_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "env studio|noon|sunset|overcast|night or env \"sky.hdr\" turn=0 ev=0 nobg";
        let Some(t) = l.toks.get(1) else {
            return Err(self.err(l, &l.toks[0], "env needs a preset or an .hdr file", usage));
        };
        let file = t.s.starts_with('"');
        let what = if file { t.s.trim_matches('"').to_string() } else { t.s.to_ascii_lowercase() };
        if !file && !crate::env::PRESETS.contains(&what.as_str()) {
            return Err(self.err(l, t, format!("unknown env '{}'", t.s), usage));
        }
        let mut e = crate::env::EnvSpec { what, file, turn: 0.0, ev: 0.0, bg: true, line: l.no };
        for t in l.toks[2..].iter().cloned() {
            let low = t.s.to_ascii_lowercase();
            let (k, v) = low.split_once('=').unwrap_or((low.as_str(), ""));
            match k {
                "turn" | "rot" | "az" => e.turn = self.num(l, &Tok { s: v.to_string(), col: t.col })?,
                "ev" | "exposure" => e.ev = self.num(l, &Tok { s: v.to_string(), col: t.col })?,
                "nobg" => e.bg = false,
                _ => self.warn(l, format!("env option '{}' unknown, ignored (turn= ev= nobg)", t.s)),
            }
        }
        self.scene.env = Some(e);
        Ok(())
    }

    /// `human [name] height=1.75 sex=male age=30 muscle=0.5 weight=0.5 skin=#c99 hair=short:#321
    /// top=tshirt:#246 bottom=pants:#333 shoes=#222 eyes=#543 arms=0 at=x,y,z turn=0`
    fn human_stmt(&mut self, l: &Line) -> Res<()> {
        use crate::human::{BEARDS, BOTTOMS, GLASSES, HAIRS, HATS, PATTERNS, SHOES, TOPS};
        let mut h = crate::human::HumanSpec { line: l.no as usize, ..Default::default() };
        let mut rest = &l.toks[1..];
        if let Some(t) = rest.first()
            && !t.s.contains('=')
        {
            h.name = t.s.trim_matches('"').to_string();
            rest = &rest[1..];
        } else {
            h.name = format!("person{}", self.scene.humans.len() + 1);
        }
        let mut legwear = false;
        for t in rest.iter().cloned() {
            let (k, v) = match t.s.split_once('=') {
                Some((k, v)) => (k.to_ascii_lowercase(), v.to_string()),
                None => (t.s.to_ascii_lowercase(), String::new()),
            };
            let num = |me: &mut Self, v: &str| me.num(l, &Tok { s: v.to_string(), col: t.col });
            let col = |me: &mut Self, v: &str, d: [f32; 3]| match parse_color(v) {
                Some(c) => c,
                None => {
                    me.warn(l, format!("colour '{v}' unknown, kept the default"));
                    d
                }
            };
            // `kind:colour` or just one of them
            let kind_col = |me: &mut Self, v: &str, kinds: &[&str], kind: &mut String, c: &mut [f32; 3]| {
                for part in v.split(':').filter(|x| !x.is_empty()) {
                    let low = part.to_ascii_lowercase();
                    if kinds.contains(&low.as_str()) {
                        *kind = low;
                    } else if let Some(x) = parse_color(part) {
                        *c = x;
                    } else {
                        let near = nearest(&low, kinds.iter().copied()).unwrap_or(kinds[0]);
                        me.warn(l, format!("'{part}' unknown, using '{near}' (kinds: {})", kinds.join("|")));
                        *kind = near.to_string();
                    }
                }
            };
            // a fabric pattern part (`top=coat:#222:pinstripe`) is taken out first
            let pat_of = |v: &str| -> (String, Option<String>) {
                let (p, rest): (Vec<&str>, Vec<&str>) =
                    v.split(':').partition(|x| PATTERNS.contains(&x.to_ascii_lowercase().as_str()));
                (rest.join(":"), p.last().map(|x| x.to_ascii_lowercase()))
            };
            match k.as_str() {
                "height" | "h" => h.height = num(self, &v)?,
                "sex" | "gender" => {
                    h.male = match v.to_ascii_lowercase().as_str() {
                        "male" | "man" | "m" | "boy" => 1.0,
                        "female" | "woman" | "f" | "w" | "girl" => 0.0,
                        _ => num(self, &v)?.clamp(0.0, 1.0),
                    }
                }
                "male" | "man" => h.male = 1.0,
                "female" | "woman" => h.male = 0.0,
                "age" => h.age = num(self, &v)?,
                "muscle" => h.muscle = num(self, &v)?,
                "weight" | "fat" => h.weight = num(self, &v)?,
                "prop" | "proportions" => h.prop = num(self, &v)?,
                "african" => h.mix[0] = num(self, &v)?,
                "asian" => h.mix[1] = num(self, &v)?,
                "caucasian" | "european" => h.mix[2] = num(self, &v)?,
                "skin" => (h.skin, h.skin_set) = (col(self, &v, h.skin), true),
                "eyes" => h.eyes_col = col(self, &v, h.eyes_col),
                "shoes" | "shoe" => kind_col(self, &v, SHOES, &mut h.shoes, &mut h.shoes_col),
                "necklace" | "chain" => {
                    let long = v.split(':').any(|x| x.eq_ignore_ascii_case("long"));
                    let c: String = v.split(':').filter(|x| !x.eq_ignore_ascii_case("long")).collect::<Vec<_>>().join(":");
                    h.necklace = Some((if c.is_empty() { [0.83, 0.68, 0.3] } else { col(self, &c, [0.83, 0.68, 0.3]) }, long));
                }
                "bow" => {
                    let neck = v.split(':').any(|x| x.eq_ignore_ascii_case("neck"));
                    let c: String = v.split(':').filter(|x| !x.eq_ignore_ascii_case("neck") && !x.eq_ignore_ascii_case("hair")).collect::<Vec<_>>().join(":");
                    h.bow = Some((if c.is_empty() { [0.7, 0.1, 0.12] } else { col(self, &c, [0.7, 0.1, 0.12]) }, neck));
                }
                "bag" => h.bag = Some(col(self, &v, [0.35, 0.22, 0.14])),
                "hair" => kind_col(self, &v, HAIRS, &mut h.hair, &mut h.hair_col),
                "top" => {
                    let (v, p) = pat_of(&v);
                    h.top_pat = p.unwrap_or_default();
                    kind_col(self, &v, TOPS, &mut h.top, &mut h.top_col)
                }
                "bottom" => {
                    legwear = true;
                    let (v, p) = pat_of(&v);
                    h.bottom_pat = p.unwrap_or_default();
                    kind_col(self, &v, BOTTOMS, &mut h.bottom, &mut h.bottom_col)
                }
                "beard" => kind_col(self, &v, BEARDS, &mut h.beard, &mut h.beard_col),
                "hat" => kind_col(self, &v, HATS, &mut h.hat, &mut h.hat_col),
                "glasses" => kind_col(self, &v, GLASSES, &mut h.glasses, &mut h.glasses_col),
                "inner" | "undershirt" => h.inner_col = col(self, &v, h.inner_col),
                "tie" => h.tie = Some(col(self, &v, [0.1, 0.1, 0.12])),
                "collar" => h.collar = Some(col(self, &v, [0.93, 0.92, 0.9])),
                "cuffs" => h.cuffs = Some(col(self, &v, [0.93, 0.92, 0.9])),
                "belt" => h.belt = Some(col(self, &v, [0.1, 0.08, 0.07])),
                "arms" => h.arms = num(self, &v)?,
                "legs" => h.legs = num(self, &v)?,
                "turn" | "roty" => h.turn = num(self, &v)?,
                "at" => {
                    let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if n.len() != 3 {
                        return Err(self.err(l, &t, "at needs x,y,z", "at=0,0,0"));
                    }
                    h.at = crate::math::v3(n[0], n[1], n[2]);
                }
                "face" => {
                    let Some((path, pts)) = v.rsplit_once('@') else {
                        return Err(self.err(l, &t, "face needs photo@lx,ly,rx,ry,mx,my", "face=photo1.png@0.45,0.12,0.52,0.12,0.485,0.17"));
                    };
                    let n: Vec<f32> = pts.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    let Ok(n6) = <[f32; 6]>::try_from(n.as_slice()) else {
                        return Err(self.err(l, &t, "face needs 6 numbers after @ (eye, eye, mouth as x,y fractions)", "face=photo1.png@0.45,0.12,0.52,0.12,0.485,0.17"));
                    };
                    h.face = Some((path.trim_matches('"').to_string(), n6));
                }
                "tpose" => h.arms = 0.0,
                "apose" => h.arms = 45.0,
                "relaxed" => h.arms = 75.0,
                k if crate::human::shape::OPTIONS.contains(&k) => {
                    if let Err(e) = crate::human::shape::option(&mut h, k, &v) {
                        self.warn(l, e);
                    }
                }
                _ => self.warn(
                    l,
                    format!(
                        "human option '{}' unknown, ignored (height= sex= age= muscle= weight= skin= hair= top= bottom= shoes= eyes= beard= hat= glasses= inner= tie= collar= cuffs= belt= necklace= bow= bag= arms= at= turn= face= build= shoulders= waist= hips= chest= leglength= pose= mood=)",
                        t.s
                    ),
                ),
            }
        }
        // a dress alone is worn over bare legs, not over the trousers everyone else gets
        if h.top == "dress" && !legwear {
            (h.bottom, h.bottom_col, h.bottom_pat) = ("skirt".into(), h.top_col, h.top_pat.clone());
        }
        self.scene.humans.push(h);
        Ok(())
    }

    /// `creature [name] trex|raptor|longneck|horse|dragon|dog|cat|cow|bird|triceratops|stegosaurus length=12 color=#5d5a3c belly=#c8b98f
    /// pattern=scales|stripes|spots|plain|coat|patches|saddle[:#mark] horns=0.6 crest=0.5 wings[=1] mane=#222
    /// legs=2|4 neck=1 tail=1 leg=1 bulk=1 snout=1 jaw=1 eyes=#d6a020 hornc=#ddd at=x,y,z turn=0`
    fn creature_stmt(&mut self, l: &Line) -> Res<()> {
        use crate::creature::{CreatureSpec, KINDS, PATTERNS, breeds, kind_of};
        let mut c = CreatureSpec { line: l.no as usize, name: String::new(), ..Default::default() };
        let mut kind_set = false;
        let mut word = None;
        let said = |keys: &[&str]| {
            l.toks[1..]
                .iter()
                .any(|t| t.s.split_once('=').is_some_and(|(k, _)| keys.contains(&k.to_ascii_lowercase().as_str())))
        };
        // `creature lion`: what the breed says first, so the line itself has the last word
        let kinds: Vec<&str> = (l.toks[1..].iter())
            .map(|t| t.s.strip_prefix("kind=").or(t.s.strip_prefix("type=")).unwrap_or(&t.s))
            .filter(|w| kind_of(w).is_some())
            .collect();
        let breed = kinds.get(1).or(kinds.first()).and_then(|w| breeds::breed_of(w));
        if let Some(b) = breed {
            c.breed = *b;
        }
        // another colour takes its own belly
        let own_colour = said(&["color", "colour", "skin", "base"]);
        let preset = breed
            .map_or("", |b| b.line)
            .split(' ')
            .filter(|o| !o.is_empty() && !(own_colour && o.starts_with("belly=")));
        let preset: Vec<Tok> = preset.map(|o| Tok { s: o.to_string(), col: l.toks[0].col }).collect();
        for t in preset.iter().chain(&l.toks[1..]).cloned() {
            let (k, v) = match t.s.split_once('=') {
                Some((k, v)) => (k.to_ascii_lowercase(), v.to_string()),
                None => (t.s.to_ascii_lowercase(), String::new()),
            };
            let num = |me: &mut Self, v: &str| me.num(l, &Tok { s: v.to_string(), col: t.col });
            let col = |me: &mut Self, v: &str| match parse_color(v) {
                Some(c) => Some(c),
                None => {
                    me.warn(l, format!("colour '{v}' unknown, kept the default"));
                    None
                }
            };
            match k.as_str() {
                _ if v.is_empty() && kind_of(&k).is_some() && !kind_set => {
                    c.kind = kind_of(&k).unwrap_or("trex").to_string();
                    kind_set = true;
                    word = Some(t.s.clone());
                }
                // `creature mare horse`: the name comes first, also when it is a word for a kind itself
                _ if v.is_empty() && kind_of(&k).is_some() && c.name.is_empty() && word.is_some() => {
                    c.kind = kind_of(&k).unwrap_or("trex").to_string();
                    c.name = word.take().unwrap_or_default();
                }
                "kind" | "type" => match kind_of(&v) {
                    Some(x) => {
                        c.kind = x.to_string();
                        kind_set = true;
                    }
                    None => {
                        let near = nearest(&v.to_ascii_lowercase(), KINDS.iter().copied()).unwrap_or("trex");
                        self.warn(l, format!("creature kind '{v}' unknown, using '{near}' (kinds: {})", KINDS.join("|")));
                        c.kind = near.to_string();
                        kind_set = true;
                    }
                },
                "length" | "size" | "len" => {
                    let x = num(self, &v)?;
                    if !(0.05..=200.0).contains(&x) {
                        return Err(self.err(l, &t, "creature length is nose to tail tip in metres (0.05 .. 200)", "length=12"));
                    }
                    c.length = x;
                }
                "color" | "colour" | "skin" | "base" => c.color = col(self, &v),
                "belly" => c.belly = col(self, &v),
                "eyes" => c.eyes = col(self, &v),
                "mane" | "hair" => c.mane = col(self, &v).or(Some([0.1, 0.08, 0.07])),
                "hornc" | "horncolor" | "horn_color" => c.horn_col = col(self, &v),
                "pattern" => {
                    for part in v.split(':').filter(|x| !x.is_empty()) {
                        let low = part.to_ascii_lowercase();
                        if PATTERNS.contains(&low.as_str()) {
                            c.pattern = Some(low);
                        } else if let Some(x) = parse_color(part) {
                            c.mark = Some(x);
                        } else {
                            let near = nearest(&low, PATTERNS.iter().copied()).unwrap_or("plain");
                            self.warn(l, format!("pattern '{part}' unknown, using '{near}' ({})", PATTERNS.join("|")));
                            c.pattern = Some(near.to_string());
                        }
                    }
                }
                "mark" => c.mark = col(self, &v),
                "horns" | "crest" | "wings" => {
                    let x = if v.is_empty() { 1.0 } else { num(self, &v)?.clamp(0.0, 3.0) };
                    match k.as_str() {
                        "horns" => c.horns = Some(x),
                        "crest" => c.crest = Some(x),
                        _ => c.wings = Some(x),
                    }
                }
                "nowings" => c.wings = Some(0.0),
                "legs" => {
                    let x = num(self, &v)?;
                    c.legs = Some(if x >= 3.0 { 4 } else { 2 });
                }
                "neck" | "tail" | "leg" | "bulk" | "snout" | "jaw" => {
                    let x = num(self, &v)?;
                    if !(0.0..=5.0).contains(&x) {
                        return Err(self.err(l, &t, format!("{k} is a multiplier of the kind's own size (1 = normal)"), format!("{k}=1.3")));
                    }
                    match k.as_str() {
                        "neck" => c.neck = x,
                        "tail" => c.tail = x,
                        "leg" => c.leg = x,
                        "bulk" => c.bulk = x,
                        "snout" => c.snout = x,
                        _ => c.jaw = x,
                    }
                }
                "at" => {
                    let n: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if n.len() != 3 {
                        return Err(self.err(l, &t, "at needs x,y,z", "at=0,0,0"));
                    }
                    c.at = crate::math::v3(n[0], n[1], n[2]);
                }
                "turn" | "rot" | "roty" => c.turn = num(self, &v)?,
                _ if v.is_empty() && c.name.is_empty() => c.name = t.s.trim_matches('"').to_string(),
                _ => self.warn(
                    l,
                    format!(
                        "creature option '{}' unknown, ignored (kind length= color= belly= pattern= mark= eyes= mane= horns= crest= wings legs= neck= tail= leg= bulk= snout= jaw= hornc= at= turn=)",
                        t.s
                    ),
                ),
            }
        }
        // a lion that came out as a T-Rex would pass for a finished model
        if !kind_set && let Some(t) = l.toks.get(1).filter(|t| !t.s.contains('=')) {
            let known = || KINDS.into_iter().chain(breeds::BREEDS.iter().flat_map(|b| b.names.iter().copied()));
            let near = nearest(&t.s.to_ascii_lowercase(), known());
            let hint = match near {
                Some(n) => format!("creature {n}"),
                None => {
                    format!("creature {}1 dog length=1.2 bulk=1.2 (the closest kind), or build it from shapes", t.s)
                }
            };
            let all: Vec<&str> = KINDS.into_iter().chain(breeds::BREEDS.iter().map(|b| b.names[0])).collect();
            return Err(self.err(l, t, format!("there is no creature '{}', only {}", t.s, all.join(" ")), hint));
        }
        if c.name.is_empty() {
            let kind = breed.map_or(c.kind.as_str(), |b| b.names[0]);
            c.name = format!("{kind}{}", self.scene.creatures.len() + 1);
        }
        self.scene.creatures.push(c);
        Ok(())
    }

    /// `morph nose-scale-vert 0.4`: a regional shape change of the last `human`.
    fn morph_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "morph nose-scale-vert 0.4";
        let Some(n) = l.toks.get(1) else {
            return Err(self.err(l, &l.toks[0], "morph needs a name and a value", usage));
        };
        let v = match l.toks.get(2) {
            Some(t) => self.num(l, t)?,
            None => 1.0,
        };
        match self.scene.humans.last_mut() {
            Some(h) => h.morphs.push((n.s.to_ascii_lowercase(), v)),
            None => self.warn(l, "morph before any human line, ignored".to_string()),
        }
        Ok(())
    }

    fn style_stmt(&mut self, l: &Line) -> Res<()> {
        let names = crate::style::NAMES.join("|");
        let Some(t) = l.toks.get(1) else {
            return Err(self.err(l, &l.toks[0], "style needs a name", format!("style {names}")));
        };
        if let Some(s) = crate::style::Style::parse(&t.s) {
            self.scene.style = s;
            return Ok(());
        }
        let near = nearest(&t.s.to_ascii_lowercase(), crate::style::NAMES.iter().copied());
        match near.and_then(crate::style::Style::parse) {
            Some(s) => {
                self.warn(l, format!("style '{}' unknown, using '{}'", t.s, near.unwrap_or("")));
                self.scene.style = s;
            }
            None => self.warn(l, format!("style '{}' unknown, ignored (styles: {names})", t.s)),
        }
        Ok(())
    }

    /// Load the built-in part library (`use "std"`) once.
    fn use_std(&mut self) {
        if self.used.insert(PathBuf::from("<std>")) {
            let lines = lines_of(&Arc::from("std"), crate::stdlib::SOURCE);
            self.depth += 1;
            self.run(&lines);
            self.depth -= 1;
        }
    }

    fn use_stmt(&mut self, l: &Line) -> Res<()> {
        let t = l.toks.get(1).ok_or_else(|| self.err(l, &l.toks[0], "use needs a file", "use \"lib.forge\""))?;
        let rel = t.s.trim_matches('"');
        if matches!(rel, "std" | "std.forge" | "lib:std") {
            self.use_std();
            return Ok(());
        }
        if place::is_model(l, rel) {
            return self.place_stmt(l, t);
        }
        let user_lib;
        let rel = match rel.strip_prefix("lib:") {
            // own library: ~/.wisply/forge/lib/NAME.forge
            Some(n) => {
                let name = format!("{}.forge", n.trim_end_matches(".forge"));
                user_lib = crate::library::lib_dir().unwrap_or_default().join(name);
                user_lib.to_str().unwrap_or(rel)
            }
            None => rel,
        };
        let base = Path::new(&*l.file).parent().unwrap_or(Path::new("."));
        let path = base.join(rel);
        let key = std::fs::canonicalize(&path).unwrap_or(path.clone());
        if !self.used.insert(key) {
            return Ok(());
        }
        if self.depth > 16 {
            return Err(self.err(l, t, "too many nested 'use'", "check for a use loop"));
        }
        let text = (self.loader)(&path).map_err(|e| {
            self.err(l, t, format!("cannot read '{}': {e}", path.display()), "check the path (relative to this file)")
        })?;
        let fname: Arc<str> = path.to_string_lossy().replace('\\', "/").into();
        let lines = lines_of(&fname, &text);
        self.depth += 1;
        self.run(&lines);
        self.depth -= 1;
        Ok(())
    }

    fn origin(&mut self, l: &Line) -> Res<()> {
        let t = l
            .toks
            .get(1)
            .ok_or_else(|| self.err(l, &l.toks[0], "origin needs a value", "origin bottom | center | keep | x y z"))?;
        self.scene.origin = match t.s.as_str() {
            "bottom" => Origin::Bottom,
            "center" | "centre" => Origin::Center,
            "keep" | "none" => Origin::Keep,
            _ => {
                if l.toks.len() < 4 {
                    return Err(self.err(l, t, "origin needs bottom, center, keep or x y z", "origin 0 0 0"));
                }
                let (a, b, c) = (l.toks[1].clone(), l.toks[2].clone(), l.toks[3].clone());
                Origin::At(v3(self.num(l, &a)?, self.num(l, &b)?, self.num(l, &c)?))
            }
        };
        Ok(())
    }

    fn part(&mut self, l: &Line) -> Res<()> {
        let name_tok =
            l.toks.get(1).ok_or_else(|| self.err(l, &l.toks[0], "part needs a name", "part seat mat=oak"))?;
        let mut name = name_tok.s.trim_matches('"').to_string();
        // `part ring mat=brass` is a part called ring, `part round 0.02` has no name
        let number = |t: &Tok| t.s.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-'));
        if name.contains('=') || is_keyword(&name) && l.toks.get(2).is_some_and(number) {
            return Err(self.err(l, name_tok, "part needs a name first", "part seat mat=oak"));
        }
        let mut mods = self.mods(l, 2, true)?;
        self.part_defaults = (mods.round, mods.bevel, mods.seg);
        let meant = self.flow.meant(&name);
        if meant != name {
            let note = format!("{} part {name} is called {meant}, copies are numbered", l.no);
            if !self.scene.motion.said.contains(&note) {
                self.scene.motion.said.push(note);
            }
        }
        name = self.part_name(l, meant)?;
        let mut mat =
            mods.mat.clone().or_else(|| self.frames.iter().rev().find_map(|f| f.mat.clone())).unwrap_or_default();
        self.apply_mat_params(l, &mut mat, &mods.mat_params)?;
        let outer_frames: Vec<Xf> = self.frames.iter().fold(vec![Xf::IDENTITY], |acc, f| cross(&acc, &f.copies));
        self.stand_group(l, &mut mods, &outer_frames);
        self.part_outer = if mods.is_transform() { cross(&outer_frames, &mods.copies()) } else { outer_frames };
        // `parent=axle` in a def that is called twice means the axle of this call
        if let Some(p) = mods.parent.as_deref().filter(|_| self.depth > 0) {
            let own = self.latest(p);
            if own != p {
                self.near_parents.push((name.clone(), own));
            }
        }
        self.scene.parts.push(Part {
            name,
            parent: mods.parent.clone(),
            pivot: mods.pivot,
            mat,
            blend: mods.blend.unwrap_or(0.0),
            detail: mods.detail.unwrap_or(Detail::Mid),
            bodies: Vec::new(),
            of: None,
            line: l.no,
            file: l.file.clone(),
        });
        self.cur = Some(self.scene.parts.len() - 1);
        Ok(())
    }

    fn body(&mut self, l: &Line) -> Res<()> {
        let mut k = 0;
        let mut op = Op::Add;
        match l.toks[0].s.as_str() {
            "+" => k = 1,
            "-" => {
                op = Op::Sub;
                k = 1
            }
            "&" => {
                op = Op::Int;
                k = 1
            }
            _ => {}
        }
        // `poly 0,0 1,0 0,1 ext "" 0.01` or `"rect 0.4 0.3" 0.02`: a profile without its shape word
        if let Some(t0) = l.toks.get(k) {
            let w0 = t0.s.to_ascii_lowercase();
            if t0.s.starts_with('"') {
                let mut l2 = l.clone();
                l2.toks.insert(k, Tok { s: "ext".into(), col: t0.col });
                return self.body(&l2);
            }
            if PROFILE_WORDS.contains(&w0.as_str())
                && let Some(j) = (k + 1..l.toks.len()).find(|&j| matches!(l.toks[j].s.as_str(), "ext" | "lathe"))
            {
                let mut prof: Vec<String> = l.toks[k..j].iter().map(|t| t.s.clone()).collect();
                // `at x y z` / `rot x y z` (3 values) or any other modifier belong to the body, not the profile
                let nums_after = |m: usize| prof[m + 1..].iter().take_while(|t| expr::looks_numeric(t)).count();
                let cut = (1..prof.len()).find(|&m| {
                    let w = prof[m].to_ascii_lowercase();
                    match w.as_str() {
                        "at" | "rot" => nums_after(m) >= 3,
                        _ => MOD_FIRST.contains(&w.as_str()),
                    }
                });
                let moved: Vec<String> = cut.map(|c| prof.split_off(c)).unwrap_or_default();
                if matches!(w0.as_str(), "poly" | "curve") {
                    // the comma split made `x,y` two tokens: pair the numbers again
                    let nums: Vec<String> = prof[1..]
                        .iter()
                        .flat_map(|t| t.split(','))
                        .filter(|x| !x.is_empty())
                        .map(String::from)
                        .collect();
                    prof.truncate(1);
                    prof.extend(nums.chunks(2).map(|c| c.join(",")));
                }
                let mut l2 = l.clone();
                let mut rest: Vec<Tok> = l2.toks.drain(j + 1..).collect();
                if rest.first().is_some_and(|t| t.s.starts_with('"') && t.s.trim_matches('"').trim().is_empty()) {
                    rest.remove(0);
                }
                let shape = l2.toks[j].clone();
                l2.toks.truncate(k);
                l2.toks.push(shape);
                l2.toks.push(Tok { s: format!("\"{}\"", prof.join(" ")), col: t0.col });
                l2.toks.extend(rest);
                l2.toks.extend(moved.into_iter().map(|s| Tok { s, col: t0.col }));
                return self.body(&l2);
            }
        }
        // `rep 7 0.12 0 0 box ...`: modifiers written before the shape move behind it
        if let Some(t0) = l.toks.get(k)
            && MOD_FIRST.contains(&t0.s.to_ascii_lowercase().as_str())
        {
            let shape_at = (k + 1..l.toks.len()).find(|&j| {
                let w = l.toks[j].s.split('(').next().unwrap_or("").to_ascii_lowercase();
                let place = matches!(l.toks[j - 1].s.as_str(), "on" | "under");
                !place && (PRIM_NAMES.contains(&w.as_str()) || self.defs.contains_key(&l.toks[j].s))
            });
            if let Some(j) = shape_at {
                let mut l2 = l.clone();
                let pre: Vec<_> = l2.toks.drain(k..j).collect();
                l2.toks.extend(pre);
                return self.body(&l2);
            }
        }
        let t = l
            .toks
            .get(k)
            .ok_or_else(|| self.err(l, &l.toks[0], "operator without a shape", "- box 0.1 0.1 0.1"))?
            .clone();
        let (word, call_args) = match t.s.find('(') {
            Some(p) if !t.s.starts_with('(') => (t.s[..p].to_string(), Some(t.s[p..].to_string())),
            _ => (t.s.clone(), None),
        };
        if let Some(def) = self.defs.get(&word).cloned() {
            return self.call(l, &t, def, call_args, k + 1, op);
        }
        // a part of the built-in library used without `use "std"`: load it on the fly
        if !PRIM_NAMES.contains(&word.to_ascii_lowercase().as_str()) && crate::stdlib::has(&word) {
            self.use_std();
            if let Some(def) = self.defs.get(&word).cloned() {
                return self.call(l, &t, def, call_args, k + 1, op);
            }
        }
        let mut prim_name = word.to_ascii_lowercase();
        if !PRIM_NAMES.contains(&prim_name.as_str()) {
            let mut cands: Vec<&str> = PRIM_NAMES.to_vec();
            cands.extend(STATEMENTS);
            let defs: Vec<String> = self.defs.keys().cloned().collect();
            cands.extend(defs.iter().map(|s| s.as_str()));
            match nearest(&word, cands.iter().copied()) {
                Some(n) if PRIM_NAMES.contains(&n) => {
                    self.warn(l, format!("unknown shape '{word}', using '{n}'"));
                    prim_name = n.to_string();
                }
                Some(n) if self.defs.contains_key(n) => {
                    self.warn(l, format!("unknown word '{word}', using '{n}'"));
                    let def = self.defs.get(n).cloned().expect("def");
                    return self.call(l, &t, def, call_args, k + 1, op);
                }
                Some("part") => {
                    self.warn(l, format!("unknown word '{word}', using 'part'"));
                    let mut l2 = l.clone();
                    l2.toks[k].s = "part".into();
                    return self.part(&l2);
                }
                Some(n) => {
                    return Err(self.err(l, &t, format!("unknown word '{word}'"), format!("did you mean '{n}'?")));
                }
                None => {
                    return Err(self.err(
                        l,
                        &t,
                        format!("unknown word '{word}'"),
                        format!("a line starts with a shape ({}), part, let, def or use", PRIM_NAMES.join(" ")),
                    ));
                }
            }
        }
        let ordered;
        let l = if matches!(prim_name.as_str(), "gear" | "rack") {
            ordered = motion::gear_first(l, k);
            &ordered
        } else if matches!(prim_name.as_str(), "sweep" | "cable" | "text" | "mesh") {
            ordered = shape_first(l, k);
            &ordered
        } else {
            l
        };
        let need = prim_need(&prim_name);
        let start = k + 1 + usize::from(prim_name == "ext" || prim_name == "lathe");
        let mut c = 0;
        while let Some(a) = l.toks.get(start + c) {
            if is_keyword(&a.s) || a.s.contains('=') || a.s.starts_with('~') || a.s.starts_with('"') {
                break;
            }
            if !expr::looks_numeric(&a.s) && expr::eval(&a.s, &ScopeView(&self.scopes)).is_err() {
                break;
            }
            c += 1;
        }
        let patched;
        let l = if c == need + 3 {
            self.warn(l, format!("{prim_name} takes {need} value(s); the 3 extra values are read as 'at x y z'"));
            let mut l2 = l.clone();
            l2.toks.insert(start + need, Tok { s: "at".into(), col: l.toks[start + need].col });
            patched = l2;
            &patched
        } else {
            l
        };
        self.gear = None;
        let (prim, next) = match self.prim(l, &prim_name, k + 1) {
            // a zero-size placeholder (`- box 0 0 0`) adds nothing: skip it instead of failing the model
            Err(e) if e.msg.contains("must be > 0") => {
                let values = || l.toks[k + 1..].iter().map_while(|t| t.s.parse::<f32>().ok());
                if values().count() == 0 || values().any(|v| v != 0.0) {
                    self.warn(l, format!("{}, line skipped", e.msg));
                }
                return Ok(());
            }
            r => r?,
        };
        let mods = self.mods(l, next, false)?;
        if self.cur.is_none() {
            let name = match self.def_part.clone() {
                Some(def) => self.part_name(l, def)?,
                None => self.scene.name.clone(),
            };
            self.scene.parts.push(Part {
                name,
                parent: None,
                pivot: None,
                mat: self.frames.iter().rev().find_map(|f| f.mat.clone()).unwrap_or_default(),
                blend: 0.0,
                detail: Detail::Mid,
                bodies: Vec::new(),
                of: None,
                line: l.no,
                file: l.file.clone(),
            });
            self.cur = Some(self.scene.parts.len() - 1);
            self.part_outer = self.frames.iter().fold(vec![Xf::IDENTITY], |acc, f| cross(&acc, &f.copies));
        }
        let mut mods = mods;
        // a ring turned around its own axis stays as it was; who writes that wanted the wheel on an axle along X
        if matches!(prim, Prim::Torus { .. }) && mods.rot.x == 0.0 && mods.rot.y == 0.0 && mods.rot.z.abs() == 90.0 {
            self.warn(l, "torus already stands like a wheel (axis Z); rot 0 0 90 is read as rot 0 90 0 (axis X)");
            mods.rot = v3(0.0, 90.0, 0.0);
        }
        if mods.round == 0.0 && mods.bevel == 0.0 {
            mods.round = self.part_defaults.0;
            mods.bevel = self.part_defaults.1;
        }
        mods.seg = mods.seg.or(self.part_defaults.2);
        if let Some(k) = mods.axis {
            mods.lay = stand::lay(&prim, prim_name == "text", k);
            if mods.lay.is_none() {
                mods.axis = None;
                self.warn(l, "axis= is for round shapes and outlines; ignored here");
            }
        }
        mods.mirror &= !mods.own_halves(&prim);
        let mut copies = mods.copies();
        self.stand_body(&mods, &prim, &mut copies);
        copies = cross(&self.part_outer, &copies);
        self.flow_cost(l, copies.len())?;
        let cur = self.cur.unwrap_or(0);
        let outer = || self.frames.iter().rev().find_map(|f| f.mat.clone()).filter(|_| op == Op::Add);
        let mut mat = mods.mat.clone().or_else(outer);
        if !mods.mat_params.is_empty() {
            let mut m = mat.clone().unwrap_or_else(|| self.scene.parts[cur].mat.clone());
            self.apply_mat_params(l, &mut m, &mods.mat_params)?;
            mat = Some(m);
        }
        if op == Op::Add
            && let Some(b) = mods.blend
        {
            let p = &mut self.scene.parts[cur];
            p.blend = p.blend.max(b);
        }
        let more = std::mem::take(&mut self.more_prims);
        for prim in std::iter::once(prim).chain(more) {
            self.scene.parts[cur].bodies.push(Body {
                op,
                prim,
                copies: copies.clone(),
                round: mods.round,
                bevel: mods.bevel,
                seg: mods.seg,
                taper: mods.taper.unwrap_or(1.0),
                subd: mods.subd.unwrap_or(0),
                mat: mat.clone(),
                gear: self.gear,
                line: l.no,
                file: l.file.clone(),
            });
        }
        Ok(())
    }

    fn call(&mut self, l: &Line, t: &Tok, def: Arc<Def>, call_args: Option<String>, mut k: usize, op: Op) -> Res<()> {
        if self.depth > 32 {
            return Err(self.err(l, t, "macro calls nest too deep", "a def probably calls itself"));
        }
        let mut vals = Vec::new();
        if let Some(a) = call_args {
            let inner = a.trim_start_matches('(').trim_end_matches(')');
            for part in split_top(inner) {
                vals.push(self.num_str(l, t.col, part.trim())?);
            }
        } else {
            while vals.len() < def.params.len() {
                let Some(a) = l.toks.get(k).cloned() else { break };
                if is_keyword(&a.s) || a.s.contains('=') {
                    break;
                }
                vals.push(self.num(l, &a)?);
                k += 1;
            }
        }
        // left-out trailing parameters take their defaults
        while vals.len() < def.params.len() {
            match def.defaults[vals.len()] {
                Some(d) => vals.push(d as f32),
                None => break,
            }
        }
        if vals.len() != def.params.len() {
            return Err(self.err(
                l,
                t,
                format!("{} needs {} value(s) ({}), got {}", t.s, def.params.len(), def.params.join(" "), vals.len()),
                format!("{} {}", t.s.split('(').next().unwrap_or(""), vec!["0.1"; def.params.len()].join(" ")),
            ));
        }
        let mut mods = self.mods(l, k, false)?;
        let outer = self.part_outer.clone();
        self.stand_group(l, &mut mods, &outer);
        if op != Op::Add {
            return Err(self.err(l, t, "cannot subtract a def call", "write the - line inside the def"));
        }
        let mut scope = HashMap::new();
        for (p, v) in def.params.iter().zip(vals) {
            scope.insert(p.clone(), v as f64);
        }
        let mut mat = mods.mat.clone();
        if !mods.mat_params.is_empty() {
            let mut m = mat.clone().unwrap_or_default();
            self.apply_mat_params(l, &mut m, &mods.mat_params)?;
            mat = Some(m);
        }
        self.scopes.push(scope);
        self.frames.push(Frame { copies: mods.copies(), mat });
        self.depth += 1;
        let before_outer = self.part_outer.clone();
        // bodies of the def are placed with the call transform on top of the part transform
        let frame_copies = self.frames.last().map(|f| f.copies.clone()).unwrap_or_default();
        self.part_outer = cross(&before_outer, &frame_copies);
        let cur_before = self.cur;
        let made = self.scene.parts.len();
        // shapes without a `part` line are a thing of their own when no part is open or a joint names the def
        let name = t.s.split('(').next().unwrap_or_default().to_string();
        let plain = def.lines.iter().all(|l| {
            let w = l.toks.first().map_or("", |t| t.s.as_str());
            w != "part" && w != "use" && !self.defs.contains_key(w)
        });
        let adds = def.lines.iter().find_map(|l| l.toks.first()).is_some_and(|t| t.s != "-" && t.s != "&");
        let own = plain && adds && (cur_before.is_none() || self.jointed.contains(&name));
        let kept = (own.then(|| self.cur.take()), self.def_part.take());
        self.def_part = own.then(|| name.clone());
        let from = std::mem::replace(&mut self.flow.from, made);
        self.run(&def.lines);
        self.flow.from = from;
        self.flush_own_room();
        if let Some(cur) = kept.0 {
            self.cur = cur;
        }
        self.def_part = kept.1;
        if self.cur == cur_before {
            self.part_outer = before_outer;
        }
        if self.scene.parts.len() > made && self.calls.len() < 2000 {
            self.calls.push((name, self.scene.parts[made..].iter().map(|p| p.name.clone()).collect()));
        }
        self.depth -= 1;
        self.frames.pop();
        self.scopes.pop();
        Ok(())
    }

    fn prim(&mut self, l: &Line, name: &str, k: usize) -> Res<(Prim, usize)> {
        if matches!(name, "sweep" | "cable" | "text" | "mesh") {
            return self.prim_extra(l, name, k);
        }
        if matches!(name, "gear" | "rack") {
            return self.gear_prim(l, name, k);
        }
        let need = prim_need(name) + usize::from(name == "ext" || name == "lathe");
        let mut vals = Vec::new();
        let mut shape = None;
        let mut i = k;
        let first_tok = &l.toks[k - 1];
        if name == "ext" || name == "lathe" {
            let Some(st) = l.toks.get(i).cloned().filter(|t| t.s.starts_with('"')) else {
                return Err(self.err(l, first_tok, format!("{name} needs a 2D profile in quotes"), prim_usage(name)));
            };
            shape = Some(self.shape2(l, &st)?);
            i += 1;
        }
        let nnum = if shape.is_some() { need - 1 } else { need };
        while vals.len() < nnum {
            let Some(a) = l.toks.get(i).cloned() else { break };
            if is_keyword(&a.s) || a.s.contains('=') || a.s.starts_with('~') {
                break;
            }
            vals.push(self.num(l, &a)?);
            i += 1;
        }
        if vals.len() < nnum {
            let given = vals.len();
            for v in vals.iter_mut() {
                if *v < 0.0 {
                    *v = -*v;
                }
            }
            let a = vals.first().copied().unwrap_or(match name {
                "sphere" | "torus" => 0.25,
                "cyl" | "cone" | "capsule" | "tube" => 0.1,
                "ext" => 0.1,
                _ => 0.5,
            });
            while vals.len() < nnum {
                let n = vals.len();
                let v = match (name, n) {
                    (_, 0) => a,
                    ("box" | "wedge", _) => vals[n - 1],
                    ("plane", _) => a,
                    ("cyl" | "capsule", 1) => a * 4.0,
                    ("cone", 1) => 0.0,
                    ("cone", 2) => a * 2.0,
                    ("torus", 1) => a * 0.25,
                    ("tube", 1) => a * 0.1,
                    ("tube", 2) => a * 2.0,
                    _ => a,
                };
                vals.push(v);
            }
            let shown: Vec<String> = vals.iter().map(|v| fmt_num(*v)).collect();
            self.warn(
                l,
                format!(
                    "{name} needs {nnum} value(s), got {given}; using {name}{} {} (full form: {})",
                    if shape.is_some() { " \"..\"" } else { "" },
                    shown.join(" "),
                    prim_usage(name)
                ),
            );
        }
        // extra loose numbers: 3 of them are read as a position, others are ignored
        let loose = {
            let mut c = 0;
            while let Some(a) = l.toks.get(i + c) {
                if is_keyword(&a.s)
                    || a.s.contains('=')
                    || a.s.starts_with('~')
                    || !expr::looks_numeric(&a.s) && expr::eval(&a.s, &ScopeView(&self.scopes)).is_err()
                {
                    break;
                }
                c += 1;
            }
            c
        };
        if loose > 0 {
            self.warn(l, format!("{name} takes {nnum} value(s), extra value(s) ignored (write {})", prim_usage(name)));
            i += loose;
        }
        if name != "cone" && vals.iter().any(|v| *v < 0.0) {
            self.warn(l, format!("{name} sizes must be positive; using the absolute values"));
            for v in vals.iter_mut() {
                *v = v.abs();
            }
        }
        let pos = |v: f32, what: &str, me: &Self| -> Res<f32> {
            if v > 0.0 {
                Ok(v)
            } else {
                Err(me.err(
                    l,
                    first_tok,
                    format!("{name} {what} must be > 0 (got {v})"),
                    format!("write {}", prim_usage(name)),
                ))
            }
        };
        let p = match name {
            "box" => Prim::Box {
                w: pos(vals[0], "width", self)?,
                h: pos(vals[1], "height", self)?,
                d: pos(vals[2], "depth", self)?,
            },
            "wedge" => Prim::Wedge {
                w: pos(vals[0], "width", self)?,
                h: pos(vals[1], "height", self)?,
                d: pos(vals[2], "depth", self)?,
            },
            "sphere" => Prim::Sphere { r: pos(vals[0], "radius", self)? },
            "cyl" => Prim::Cyl { r: pos(vals[0], "radius", self)?, h: pos(vals[1], "height", self)? },
            "capsule" => Prim::Capsule { r: pos(vals[0], "radius", self)?, h: pos(vals[1], "height", self)? },
            "cone" => {
                if vals[0] < 0.0 || vals[1] < 0.0 || vals[0] + vals[1] <= 0.0 {
                    return Err(self.err(l, first_tok, "cone radii must be >= 0 and not both 0", prim_usage("cone")));
                }
                Prim::Cone { r1: vals[0], r2: vals[1], h: pos(vals[2], "height", self)? }
            }
            "torus" => {
                let big = pos(vals[0], "radius R", self)?;
                let r = pos(vals[1], "tube radius r", self)?;
                Prim::Torus { big, r: r.min(big * 0.999) }
            }
            "tube" => {
                let r = pos(vals[0], "radius", self)?;
                let t = pos(vals[1], "wall", self)?;
                if t >= r {
                    return Err(self.err(
                        l,
                        first_tok,
                        format!("tube wall {t} must be smaller than radius {r}"),
                        "tube r wall h, e.g. tube 0.05 0.005 0.3 (or use cyl)",
                    ));
                }
                Prim::Tube { r, t, h: pos(vals[2], "height", self)? }
            }
            "plane" => Prim::Plane { w: pos(vals[0], "width", self)?, d: pos(vals[1], "depth", self)? },
            "ext" => Prim::Ext { shape: shape.unwrap_or(Shape2 { items: vec![] }), h: pos(vals[0], "depth", self)? },
            _ => {
                let s = shape.unwrap_or(Shape2 { items: vec![] });
                // an outline drawn on both sides of the axis is right as it is
                let half = |i: &crate::scene::Shape2Item| {
                    let p = i.polygon(16);
                    let twin =
                        |a: &[f32; 2]| p.iter().any(|b| (a[0] + b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4);
                    p.iter().any(|a| a[0] < -1e-6) && !p.iter().all(twin)
                };
                if s.items.iter().any(half) {
                    self.warn(l, "lathe profile has x < 0: x is the radius, negative parts are mirrored");
                }
                Prim::Lathe { shape: s }
            }
        };
        Ok((p, i))
    }

    /// `sweep`, `cable`, `text`, `mesh`: quoted argument plus `key=value` options.
    fn prim_extra(&mut self, l: &Line, name: &str, k: usize) -> Res<(Prim, usize)> {
        let first = l.toks[k - 1].clone();
        let usage = prim_usage(name);
        let Some(q) = l.toks.get(k).cloned().filter(|t| t.s.starts_with('"')) else {
            return Err(self.err(l, &first, format!("{name} needs a quoted argument"), usage));
        };
        let arg = q.s.trim_matches('"').to_string();
        let mut i = k + 1;
        let mut opts: HashMap<String, (String, Tok)> = HashMap::new();
        let mut path_tok = None;
        // `text "SOUP" 0.02 0.001`: values without a name, in the order of the grammar
        let plain: &[&str] = match name {
            "text" => &["h", "depth"],
            "cable" => &["r", "sag"],
            _ => &[],
        };
        while let Some(t) = l.toks.get(i).cloned() {
            let lw = t.s.to_ascii_lowercase();
            if lw == "path" {
                path_tok = l.toks.get(i + 1).cloned().filter(|p| p.s.starts_with('"'));
                if path_tok.is_none() {
                    return Err(self.err(l, &t, "path needs points in quotes", usage));
                }
                i += 2;
            } else if lw == "smooth" || lw == "closed" {
                opts.insert(lw, ("1".into(), t));
                i += 1;
            } else if let Some((key, v)) = t.s.split_once('=').filter(|(k, _)| !MOD_KEYS.contains(k)) {
                opts.insert(key.to_ascii_lowercase(), (v.trim_matches('"').to_string(), t.clone()));
                i += 1;
            } else if let Some(key) = plain.iter().find(|k| !opts.contains_key(**k))
                && !is_keyword(&t.s)
                && expr::looks_numeric(&t.s)
            {
                opts.insert(key.to_string(), (t.s.clone(), t));
                i += 1;
            } else {
                break;
            }
        }
        let num = |me: &mut Self, key: &str, def: f32| -> Res<f32> {
            match opts.get(key) {
                Some((v, t)) => me.num_str(l, t.col, v),
                None => Ok(def),
            }
        };
        let pts = |me: &mut Self, t: &Tok, s: &str| -> Res<Vec<crate::math::V3>> {
            let (mut v, mut flat) = (Vec::new(), false);
            for p in s.split_whitespace() {
                let mut c: Vec<&str> = p.split(',').collect();
                if c.len() == 2 {
                    flat = true;
                    c.push("0");
                }
                if c.len() != 3 {
                    return Err(me.err(l, t, format!("path point '{p}' needs x,y,z"), "path \"0,0,0 0,1,0 1,1,0\""));
                }
                v.push(v3(me.num_str(l, t.col, c[0])?, me.num_str(l, t.col, c[1])?, me.num_str(l, t.col, c[2])?));
            }
            if flat {
                me.warn(l, "a path point has x,y,z; with only two values z is 0");
            }
            Ok(v)
        };
        let prim = match name {
            "sweep" => {
                let shape = self.shape2(l, &q)?;
                let Some(pt) = path_tok else {
                    return Err(self.err(l, &first, "sweep needs a path", usage));
                };
                let (raw, closed) = match self.outline_path(l, &pt)? {
                    Some(ring) => (ring, true),
                    None => (pts(self, &pt, pt.s.trim_matches('"'))?, opts.contains_key("closed")),
                };
                if raw.len() < 2 || closed && raw.len() < 3 {
                    return Err(self.err(l, &pt, "a path needs at least 2 points (3 when closed)", usage));
                }
                let path = if opts.contains_key("smooth") { crate::sweep::smooth_path(&raw, closed, 8) } else { raw };
                Prim::Sweep { shape, path, closed }
            }
            "cable" => {
                let ends = pts(self, &q, &arg)?;
                if ends.len() < 2 {
                    return Err(self.err(l, &q, "cable needs 2 points (or more for a cable over hooks)", usage));
                }
                let r = num(self, "r", 0.006)?.abs().max(1e-4);
                let sag = num(self, "sag", 0.0)?;
                let mut path = vec![ends[0]];
                for w in ends.windows(2) {
                    let n = (((w[1] - w[0]).len() / (r * 6.0)).ceil() as usize).clamp(8, 64);
                    path.extend(crate::sweep::cable_path(w[0], w[1], sag, n).into_iter().skip(1));
                }
                let circle =
                    crate::scene::Shape2Item { op: Op::Add, item: Item2::Circle { r }, at: [0.0, 0.0], rot: 0.0 };
                Prim::Sweep { shape: Shape2 { items: vec![circle] }, path, closed: false }
            }
            "text" => {
                let h = num(self, "h", 0.1)?.abs().max(1e-4);
                let depth = num(self, "depth", h * 0.1)?.abs().max(1e-5);
                let font = match opts.get("font").map(|(v, _)| v.clone()).filter(|f| f != "sans") {
                    Some(f) => {
                        let path = Path::new(&*l.file).parent().unwrap_or(Path::new(".")).join(&f);
                        Some(std::fs::read(&path).map_err(|e| {
                            self.err(
                                l,
                                &first,
                                format!("font {}: {e}", path.display()),
                                "font=sans or font=\"fonts/x.ttf\" (next to the .forge file)",
                            )
                        })?)
                    }
                    None => None,
                };
                let mut shapes = crate::text::glyphs(&arg, h, font.as_deref())
                    .map_err(|e| self.err(l, &q, e, "text \"OPEN 24/7\" h=0.15"))?
                    .into_iter()
                    .map(|shape| Prim::Ext { shape, h: depth });
                let first_p = shapes.next().expect("one glyph");
                self.more_prims = shapes.collect();
                first_p
            }
            _ => {
                let path = Path::new(&*l.file).parent().unwrap_or(Path::new(".")).join(&arg);
                let f = crate::import::read_file(&path).map_err(|e| {
                    self.err(l, &q, e, "mesh \"props/crate.glb\" (.glb, .obj, .stl or .3mf next to the .forge file)")
                })?;
                let pick = opts.get("pick").map(|(v, _)| v.clone());
                let mut raw = crate::mesh::Raw::default();
                let things = crate::import::wholes(&f);
                for m in things.iter().filter(|m| pick.as_ref().is_none_or(|p| &m.name == p)) {
                    raw.append(&crate::import::clean(&m.raw).0);
                }
                if raw.tri.is_empty() {
                    let names: Vec<&str> = things.iter().map(|m| m.name.as_str()).collect();
                    return Err(self.err(
                        l,
                        &q,
                        "no triangles to use",
                        format!("meshes in the file: {}", names.join(" ")),
                    ));
                }
                let b = raw.bounds();
                // centred on its own origin like every shape, standing on y = -h/2
                let mut shift = -b.center();
                let fit = num(self, "fit", 0.0)?;
                let unit = match opts.get("unit") {
                    Some((u, t)) => match (crate::import::unit_of(u), f.unit) {
                        (None, _) => return Err(self.err(l, t, format!("unknown unit '{u}'"), "unit=mm|cm|m|in|ft")),
                        (Some(k), Some(own)) => k / own,
                        (Some(_), None) => {
                            self.warn(l, format!("{arg} knows its own unit; unit={u} ignored, use fit= or scale"));
                            1.0
                        }
                    },
                    None => 1.0,
                };
                let k = if fit > 0.0 { fit / b.size().max_elem().max(1e-9) } else { unit };
                if fit <= 0.0 && f.unit == Some(0.001) && !opts.contains_key("unit") {
                    let (s, n) = (b.size(), |x: f32| ((x * 1e3).round() / 1e3).to_string());
                    let size = format!("{}x{}x{} m", n(s.x), n(s.y), n(s.z));
                    self.warn(l, format!("{arg} has no unit, read as mm: {size}; change it with unit=cm|m|in or fit="));
                }
                shift = shift * k;
                for p in raw.pos.iter_mut() {
                    *p = *p * k + shift;
                }
                Prim::Mesh(crate::scene::MeshData(Arc::new(raw), None))
            }
        };
        Ok((prim, i))
    }

    /// 2D profile: `rect w h - circle r at x y + poly x,y x,y ...`
    fn shape2(&mut self, l: &Line, t: &Tok) -> Res<Shape2> {
        let mut own = Vec::new();
        self.unfold(t.s.trim_matches('"'), 0, &mut own);
        let toks: Vec<&str> = own.iter().map(String::as_str).collect();
        let mut items = Vec::new();
        let mut i = 0;
        let mut op = Op::Add;
        let bad = |me: &Self, msg: String| {
            me.err(l, t, msg, "profiles: \"rect w h\", \"circle r\", \"rounded w h r\", \"ngon n r\", \"star n r1 r2\", \"bent w sag t\", \"poly x,y x,y ...\", \"curve x,y x,y ...\" (smooth), join with + or -, place with at x y")
        };
        while i < toks.len() {
            let w = toks[i];
            match w {
                "+" => {
                    op = Op::Add;
                    i += 1;
                    continue;
                }
                "-" => {
                    op = Op::Sub;
                    i += 1;
                    continue;
                }
                _ => {}
            }
            let argn = match w {
                "rect" => 2,
                "circle" => 1,
                "rounded" => 3,
                "ngon" => 2,
                "star" | "bent" => 3,
                "poly" | "curve" => 0,
                _ => {
                    let hint = nearest(w, PROFILE_WORDS.iter().copied())
                        .map(|s| format!(" (did you mean {s}?)"))
                        .unwrap_or_default();
                    return Err(bad(self, format!("unknown profile word '{w}'{hint}")));
                }
            };
            i += 1;
            let mut a = Vec::new();
            for _ in 0..argn {
                let Some(s) = toks.get(i) else { return Err(bad(self, format!("{w} needs {argn} values"))) };
                a.push(self.num_str(l, t.col, s)?);
                i += 1;
            }
            let item = match w {
                "rect" => Item2::Rect { w: a[0], h: a[1] },
                "circle" => Item2::Circle { r: a[0] },
                "rounded" => Item2::Rounded { w: a[0], h: a[1], r: a[2] },
                "ngon" => Item2::Ngon { n: (a[0] as u32).max(3), r: a[1] },
                "star" => Item2::Star { n: (a[0] as u32).max(2), r1: a[1], r2: a[2] },
                "bent" => Item2::Poly(crate::outline::bent(a[0], a[1], a[2])),
                _ => {
                    let mut pts = Vec::new();
                    while let Some(s) = toks.get(i) {
                        let Some((x, y)) = s.split_once(',') else { break };
                        pts.push([self.num_str(l, t.col, x)?, self.num_str(l, t.col, y)?]);
                        i += 1;
                    }
                    let mirror = toks.get(i) == Some(&"mirror");
                    i += usize::from(mirror);
                    if pts.len() < if mirror { 2 } else { 3 } {
                        return Err(bad(self, format!("{w} needs at least 3 points x,y")));
                    }
                    Item2::Poly(match (w, mirror) {
                        ("curve", _) => crate::outline::curve(&pts, mirror),
                        (_, true) => crate::outline::mirrored(&pts),
                        _ => pts,
                    })
                }
            };
            let mut at = [0.0, 0.0];
            let mut rot = 0.0;
            loop {
                match toks.get(i) {
                    Some(&"at") => {
                        let (Some(x), Some(y)) = (toks.get(i + 1), toks.get(i + 2)) else {
                            return Err(bad(self, "at needs x y in a profile".into()));
                        };
                        at = [self.num_str(l, t.col, x)?, self.num_str(l, t.col, y)?];
                        i += 3;
                    }
                    Some(&"rot") => {
                        let Some(x) = toks.get(i + 1) else { return Err(bad(self, "rot needs an angle".into())) };
                        rot = self.num_str(l, t.col, x)?;
                        i += 2;
                    }
                    _ => break,
                }
            }
            if let Item2::Poly(p) = &item
                && let Some([x, y]) = crate::region::tangle(p)
            {
                let k = |v: f32| fmt_num((v * 1e4).round() / 1e4);
                let fix = "go once around the shape; an inner wall stays inside the outer one";
                self.warn_fix(l, format!("the outline crosses itself near {},{}", k(x), k(y)), fix);
            }
            items.push(Shape2Item { op, item, at, rot });
            op = Op::Add;
        }
        if items.first().is_none_or(|i| i.op != Op::Add) {
            return Err(bad(self, "profile must start with a shape".into()));
        }
        Ok(Shape2 { items })
    }

    fn mods(&mut self, l: &Line, start: usize, part_line: bool) -> Res<Mods> {
        let mut m = Mods::default();
        let toks = l.toks.clone();
        let mut i = start;
        let n_args = |i: usize, max: usize| -> usize {
            let mut c = 0;
            while c < max {
                match toks.get(i + 1 + c) {
                    Some(t) if !is_keyword(&t.s) && !t.s.contains('=') && !t.s.starts_with('~') => c += 1,
                    _ => break,
                }
            }
            c
        };
        while i < toks.len() {
            let t = &toks[i];
            let w = t.s.as_str();
            if let Some(k) = w.strip_prefix('~') {
                m.blend = Some(if k.is_empty() { 0.02 } else { self.num_str(l, t.col + 1, k)?.max(0.0) });
                i += 1;
                continue;
            }
            if let Some(p) = w.find('=')
                && !w.starts_with('"')
            {
                let key = w[..p].to_ascii_lowercase();
                let val = Tok { s: w[p + 1..].to_string(), col: t.col + p as u32 + 1 };
                match key.as_str() {
                    "mat" => {
                        m.mat = Some(self.mat_name(l, &val)?);
                    }
                    "parent" => m.parent = Some(val.s.trim_matches('"').to_string()),
                    "on" | "under" => m.on = self.stand(l, &Tok { s: key, col: t.col }, Some(&val))?,
                    "axis" => {
                        m.axis = Some(match val.s.as_str() {
                            "x" => 0,
                            "y" => 1,
                            "z" => 2,
                            _ => return Err(self.err(l, &val, "axis is x, y or z", "cyl 0.02 0.6 axis=x")),
                        })
                    }
                    "detail" => {
                        m.detail = Some(match val.s.as_str() {
                            "low" => Detail::Low,
                            "mid" => Detail::Mid,
                            "high" => Detail::High,
                            _ => {
                                return Err(self.err(
                                    l,
                                    &val,
                                    format!("detail '{}' unknown", val.s),
                                    "detail=low|mid|high",
                                ));
                            }
                        })
                    }
                    "seg" => m.seg = Some(self.num(l, &val)?.round().clamp(3.0, 256.0) as u32),
                    "taper" => m.taper = Some(self.num(l, &val)?.clamp(0.0, 10.0)),
                    "subd" => m.subd = Some(self.num(l, &val)?.round().clamp(0.0, 4.0) as u32),
                    "round" => m.round = self.num(l, &val)?.max(0.0),
                    "bevel" => m.bevel = self.num(l, &val)?.max(0.0),
                    "blend" | "smooth" => m.blend = Some(self.num(l, &val)?.max(0.0)),
                    "tint" | "scale" | "wear" | "dirt" | "age" | "rough" | "metal" | "emit" | "tex" | "normal"
                    | "color" => m.mat_params.push((key, val)),
                    _ => {
                        let keys = [
                            "mat", "parent", "detail", "seg", "taper", "subd", "round", "bevel", "blend", "tint",
                            "scale", "wear", "dirt", "age", "rough", "metal", "emit", "tex", "normal", "color",
                        ];
                        match nearest(&key, keys) {
                            Some(k2) => {
                                self.warn(l, format!("unknown setting '{key}=', using '{k2}='"));
                                let mut l2 = l.clone();
                                let mut toks2 = toks.clone();
                                toks2[i].s = format!("{k2}={}", &w[p + 1..]);
                                l2.toks = toks2;
                                let rest = self.mods(&l2, i, part_line)?;
                                merge_mods(&mut m, rest);
                                return Ok(m);
                            }
                            None => {
                                self.warn(l, format!("unknown setting '{key}=' ignored (known: mat= parent= detail= seg= tint= scale= wear= dirt= age= rough= metal= emit= tex=)"));
                            }
                        }
                    }
                }
                i += 1;
                continue;
            }
            let lw = w.to_ascii_lowercase();
            match lw.as_str() {
                "on" | "under" => {
                    m.on = self.stand(l, t, toks.get(i + 1))?;
                    i += 2;
                }
                "at" | "pivot" => {
                    let c = n_args(i, 3);
                    // with `on` a place on the floor plan is enough: x z
                    let stands = |t: &Tok| matches!(t.s.split('=').next().unwrap_or(""), "on" | "under");
                    if lw == "at" && c == 2 && toks[start..].iter().any(stands) {
                        m.at = v3(self.num(l, &toks[i + 1])?, 0.0, self.num(l, &toks[i + 2])?);
                        i += 3;
                        continue;
                    }
                    if c == 0 {
                        return Err(self.err(l, t, format!("{lw} needs x y z"), format!("{lw} 0 0.5 0")));
                    }
                    let mut v = [0.0f32; 3];
                    for (k, slot) in v.iter_mut().enumerate().take(c) {
                        *slot = self.num(l, &toks[i + 1 + k])?;
                    }
                    if c < 3 {
                        self.warn(l, format!("{lw} needs x y z, got {c} value(s); missing ones are 0"));
                    }
                    let v = v3(v[0], v[1], v[2]);
                    if lw == "at" {
                        m.at = v;
                    } else {
                        m.pivot = Some(v);
                    }
                    i += 1 + c;
                }
                "rot" => {
                    let c = n_args(i, 3);
                    match c {
                        0 => {
                            return Err(self.err(
                                l,
                                t,
                                "rot needs x y z in degrees",
                                "rot 0 90 0  (or rotx 90 / roty 90 / rotz 90)",
                            ));
                        }
                        1 => {
                            let a = self.num(l, &toks[i + 1])?;
                            self.warn(l, format!("rot with one angle is read as rot 0 {} 0 (around Y)", fmt_num(a)));
                            m.rot = v3(0.0, a, 0.0);
                        }
                        2 => {
                            m.rot = v3(self.num(l, &toks[i + 1])?, self.num(l, &toks[i + 2])?, 0.0);
                            self.warn(l, "rot needs x y z; z set to 0");
                        }
                        _ => {
                            m.rot =
                                v3(self.num(l, &toks[i + 1])?, self.num(l, &toks[i + 2])?, self.num(l, &toks[i + 3])?)
                        }
                    }
                    i += 1 + c;
                }
                "rotx" | "roty" | "rotz" => {
                    if n_args(i, 1) < 1 {
                        return Err(self.err(l, t, format!("{lw} needs an angle"), format!("{lw} 90")));
                    }
                    let a = self.num(l, &toks[i + 1])?;
                    match lw.as_str() {
                        "rotx" => m.rot.x = a,
                        "roty" => m.rot.y = a,
                        _ => m.rot.z = a,
                    }
                    i += 2;
                }
                "scale" => {
                    let c = n_args(i, 3);
                    m.scale = Some(match c {
                        1 | 2 => {
                            if c == 2 {
                                return Err(self.err(l, t, "scale takes 1 or 3 values", "scale 2  or  scale 1 2 1"));
                            }
                            V3::splat(self.num(l, &toks[i + 1])?)
                        }
                        3 => v3(self.num(l, &toks[i + 1])?, self.num(l, &toks[i + 2])?, self.num(l, &toks[i + 3])?),
                        _ => return Err(self.err(l, t, "scale needs a value", "scale 2  or  scale 1 2 1")),
                    });
                    if let Some(sc) = m.scale.filter(|v| v.arr().iter().any(|x| !(1e-4..=1000.0).contains(&x.abs()))) {
                        return Err(self.err(
                            l,
                            t,
                            format!("scale {} {} {} is not usable (each value 0.0001..1000, not 0)", sc.x, sc.y, sc.z),
                            "scale multiplies the finished size: sphere 0.2 scale 1 0.5 1 is 0.4 wide, 0.2 tall",
                        ));
                    }
                    i += 1 + c;
                }
                "round" | "bevel" | "seg" | "taper" | "subd" => {
                    if n_args(i, 1) < 1 {
                        return Err(self.err(
                            l,
                            t,
                            format!("{lw} needs a value"),
                            format!("{lw} {}", if lw == "seg" { "16" } else { "0.01" }),
                        ));
                    }
                    let v = self.num(l, &toks[i + 1])?;
                    match lw.as_str() {
                        "round" => m.round = v.max(0.0),
                        "bevel" => m.bevel = v.max(0.0),
                        "taper" => m.taper = Some(v.clamp(0.0, 10.0)),
                        "subd" => m.subd = Some(v.round().clamp(0.0, 4.0) as u32),
                        _ => m.seg = Some(v.round().clamp(3.0, 256.0) as u32),
                    }
                    i += 2;
                }
                "mirror" => {
                    let Some(a) = toks.get(i + 1) else {
                        return Err(self.err(l, t, "mirror needs axes", "mirror x  or  mirror xz"));
                    };
                    let mut mask = 0u8;
                    for ch in a.s.chars() {
                        mask |= match ch {
                            'x' | 'X' => 1,
                            'y' | 'Y' => 2,
                            'z' | 'Z' => 4,
                            _ => {
                                return Err(self.err(
                                    l,
                                    a,
                                    format!("mirror axes are x, y, z (got '{}')", a.s),
                                    "mirror x  or  mirror xz",
                                ));
                            }
                        };
                    }
                    // `mirror x mirror z` means the same as `mirror xz`
                    m.mirror |= mask;
                    i += 2;
                }
                "rep" => {
                    let c = n_args(i, 4);
                    if c < 4 {
                        return Err(self.err(
                            l,
                            t,
                            "rep needs n dx dy dz",
                            "rep 5 0.1 0 0  (5 copies, 0.1 apart in x)",
                        ));
                    }
                    let n = self.copies(l, &toks[i + 1], "rep")?;
                    let d = v3(self.num(l, &toks[i + 2])?, self.num(l, &toks[i + 3])?, self.num(l, &toks[i + 4])?);
                    m.rep = Some((n, d));
                    i += 5;
                }
                "ring" => {
                    let c = n_args(i, 2);
                    if c < 2 {
                        return Err(self.err(
                            l,
                            t,
                            "ring needs n r",
                            "ring 6 0.3  (6 copies on a circle of radius 0.3 around Y)",
                        ));
                    }
                    let n = self.copies(l, &toks[i + 1], "ring")?;
                    let r = self.num(l, &toks[i + 2])?;
                    i += 3;
                    // around which axis: `ring 6 0.03 z` = the bolts of a wheel that turns around z
                    let axis = toks.get(i).and_then(|t| match t.s.strip_prefix("axis=").unwrap_or(&t.s) {
                        "x" => Some(0),
                        "y" => Some(1),
                        "z" => Some(2),
                        _ => None,
                    });
                    i += axis.is_some() as usize;
                    m.ring = Some((n, r, axis.unwrap_or(1)));
                }
                "mat" => {
                    let Some(v) = toks.get(i + 1) else {
                        return Err(self.err(l, t, "mat needs a name", "mat oak  or  mat #c83a2a"));
                    };
                    m.mat = Some(self.mat_name(l, v)?);
                    i += 2;
                }
                _ => {
                    if part_line && is_keyword(&lw) {
                        return Err(self.err(
                            l,
                            t,
                            format!("'{w}' not allowed here"),
                            "part name [mat=..] [~k] [parent=p] [pivot x y z]",
                        ));
                    }
                    // a bare material or colour name: treat as mat
                    if crate::material::is_preset(lw.split('(').next().unwrap_or("")) || parse_color(&lw).is_some() {
                        m.mat = Some(self.mat_name(l, t)?);
                        i += 1;
                        continue;
                    }
                    let cands = [
                        "at", "rot", "scale", "round", "bevel", "seg", "taper", "subd", "mirror", "rep", "ring", "mat",
                        "pivot", "rotx", "roty", "rotz",
                    ];
                    // a zero too many says nothing
                    if w.parse::<f32>() == Ok(0.0) {
                        i += 1;
                        continue;
                    }
                    if expr::looks_numeric(w) {
                        self.warn(l, format!("extra value '{w}' ignored (modifiers: at rot scale round bevel seg mirror rep ring mat)"));
                        i += 1;
                        continue;
                    }
                    if let Some(c) = nearest(w, cands) {
                        self.warn(l, format!("unknown word '{w}', using '{c}'"));
                        let mut l2 = l.clone();
                        let mut toks2 = toks.clone();
                        toks2[i].s = c.to_string();
                        l2.toks = toks2;
                        let rest = self.mods(&l2, i, part_line)?;
                        merge_mods(&mut m, rest);
                        return Ok(m);
                    }
                    if let Some((n, _, _)) = crate::material::lookup(w) {
                        self.warn(l, format!("unknown word '{w}', using material '{n}'"));
                        m.mat = Some(self.mat_name(l, &Tok { s: n.to_string(), col: t.col })?);
                        i += 1;
                        continue;
                    }
                    return Err(self.err(l, t, format!("unknown word '{w}'"), "modifiers: at x y z, rot x y z, scale s, round r, bevel r, seg n, mirror xz, rep n dx dy dz, ring n r, mat name"));
                }
            }
        }
        Ok(m)
    }

    fn mat_name(&mut self, l: &Line, t: &Tok) -> Res<MatSpec> {
        let s = t.s.as_str();
        let mut spec = MatSpec::default();
        if s.starts_with('"') {
            spec.base = MatBase::Custom { albedo: resolve_rel(&l.file, s.trim_matches('"')), normal: None };
            return Ok(spec);
        }
        if let Some(c) = parse_color(s)
            && (s.starts_with('#') || !crate::material::is_preset(&s.to_ascii_lowercase()))
        {
            spec.base = MatBase::Color(c);
            return Ok(spec);
        }
        let (name, arg) = match s.find('(') {
            Some(p) => (s[..p].to_ascii_lowercase(), Some(s[p + 1..].trim_end_matches(')').to_string())),
            None => (s.to_ascii_lowercase(), None),
        };
        let color = match &arg {
            Some(a) => Some(
                parse_color(a.trim())
                    .ok_or_else(|| self.err(l, t, format!("bad colour '{a}'"), "use #rrggbb or a name like red"))?,
            ),
            None => None,
        };
        if crate::material::is_preset(&name) {
            spec.base = MatBase::Preset { name, color };
            return Ok(spec);
        }
        match crate::material::lookup(&name) {
            // `steel`, `white_plastic`: known words, nothing to say
            Some((p, c, false)) => spec.base = MatBase::Preset { name: p.to_string(), color: color.or(c) },
            Some((p, c, true)) => {
                let shown = match c {
                    Some(_) => format!(
                        "{p}({})",
                        name.split(['_', '-'])
                            .filter(|w| !crate::material::is_preset(w) && crate::material::mat_synonym(w).is_none())
                            .collect::<Vec<_>>()
                            .join("_")
                    ),
                    None => p.to_string(),
                };
                self.warn(l, format!("material '{name}' -> '{shown}'"));
                spec.base = MatBase::Preset { name: p.to_string(), color: color.or(c) };
            }
            None => {
                self.warn(l, format!("unknown material '{name}', using plastic (list: wisply-forge mats)"));
            }
        }
        Ok(spec)
    }

    fn apply_mat_params(&mut self, l: &Line, m: &mut MatSpec, params: &[(String, Tok)]) -> Res<()> {
        for (k, v) in params {
            match k.as_str() {
                "tint" if v.s.contains('>') => {
                    let names = v.s.trim_matches('"').split('>').filter(|s| !s.is_empty());
                    let all: Option<Vec<[f32; 3]>> = names.map(parse_color).collect();
                    let Some(all) = all.filter(|a| (2..=8).contains(&a.len())) else {
                        let msg = format!("bad gradient '{}'", v.s);
                        return Err(self.err(l, v, msg, "2 to 8 colours: tint=#b8863c>#7a3f74>#34549a"));
                    };
                    // a plain colour has no picture the gradient could be drawn into
                    if let MatBase::Color(_) = m.base {
                        m.base = MatBase::Preset { name: "plastic".into(), color: None };
                    }
                    if let MatBase::Preset { color, .. } = &mut m.base {
                        *color = None;
                    }
                    m.tint = Some(all[all.len() / 2]);
                    m.fade = all;
                }
                "tint" | "color" => {
                    m.fade.clear();
                    let c = parse_color(v.s.trim_matches('"')).ok_or_else(|| {
                        self.err(l, v, format!("bad colour '{}'", v.s), "use #rrggbb or a name like red")
                    })?;
                    if k == "color" {
                        if let MatBase::Preset { color, .. } = &mut m.base {
                            *color = Some(c);
                        } else {
                            m.base = MatBase::Color(c);
                        }
                    } else {
                        m.tint = Some(c);
                    }
                }
                "scale" => m.scale = self.num(l, v)?.clamp(0.05, 50.0),
                "wear" => m.wear = Some(self.num(l, v)?.clamp(0.0, 1.0)),
                "dirt" => m.dirt = Some(self.num(l, v)?.clamp(0.0, 1.0)),
                "age" => m.age = Some(self.num(l, v)?.clamp(0.0, 1.0)),
                "rough" => m.rough = Some(self.num(l, v)?.clamp(0.0, 1.0)),
                "metal" => m.metal = Some(self.num(l, v)?.clamp(0.0, 1.0)),
                "emit" => m.emit = Some(self.num(l, v)?.max(0.0)),
                "tex" => {
                    let t = self.num(l, v)? as u32;
                    m.tex = t.clamp(64, 4096).next_power_of_two();
                }
                "normal" => {
                    if let MatBase::Custom { normal, .. } = &mut m.base {
                        *normal = Some(resolve_rel(&l.file, v.s.trim_matches('"')));
                    } else {
                        self.warn(l, "normal= only works with a custom texture: mat \"albedo.png\" normal=\"n.png\"");
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A part of `-` lines alone (`part slots`) cuts the parts it touches, or only its written parent.
    fn cutters(&mut self) {
        let reach = |p: &Part, op: Op| {
            let own = p.bodies.iter().filter(move |b| b.op == op);
            own.flat_map(|b| b.copies.iter().map(|c| b.prim.local_bounds().transform(c))).collect::<Vec<_>>()
        };
        let mut i = 0;
        while i < self.scene.parts.len() {
            let p = &self.scene.parts[i];
            if p.bodies.is_empty() || p.bodies.iter().any(|b| b.op != Op::Sub) {
                i += 1;
                continue;
            }
            let cut = reach(p, Op::Sub);
            let meets = |a: &Aabb, b: &Aabb| {
                a.min.arr().iter().zip(b.max.arr()).all(|(lo, hi)| *lo < hi)
                    && b.min.arr().iter().zip(a.max.arr()).all(|(lo, hi)| *lo < hi)
            };
            let hit: Vec<usize> = (0..self.scene.parts.len())
                .filter(|&k| k != i && p.parent.as_ref().is_none_or(|n| *n == self.scene.parts[k].name))
                .filter(|&k| reach(&self.scene.parts[k], Op::Add).iter().any(|b| cut.iter().any(|c| meets(b, c))))
                .collect();
            if hit.is_empty() {
                i += 1;
                continue;
            }
            let names: Vec<&str> = hit.iter().map(|&k| self.scene.parts[k].name.as_str()).collect();
            let msg = format!("part '{}' only cuts: taken out of {}", p.name, names.join(", "));
            let d = Diag::warn(&p.file, p.line, msg);
            self.diags.push(d);
            let bodies = p.bodies.clone();
            for k in hit {
                let to = &mut self.scene.parts[k];
                // it has a shape of its own now, not that of the model it came from
                to.of = None;
                to.bodies.extend(bodies.iter().cloned());
            }
            self.scene.parts.remove(i);
        }
    }

    fn finish(&mut self) {
        self.flush_room();
        self.cutters();
        self.flush_city();
        self.check_decals();
        // models without joints keep the parents they always had
        let near = std::mem::take(&mut self.near_parents);
        if !self.joints.is_empty() {
            for (name, parent) in near {
                if let Some(p) = self.scene.parts.iter_mut().find(|p| p.name == name) {
                    p.parent = Some(parent);
                }
            }
        }
        // parents must exist
        let names: Vec<String> = self.scene.parts.iter().map(|p| p.name.clone()).collect();
        for i in 0..self.scene.parts.len() {
            let p = &self.scene.parts[i];
            if let Some(par) = &p.parent
                && (!names.contains(par) || par == &p.name)
            {
                let hint = match nearest(par, names.iter().map(|s| s.as_str())) {
                    Some(n) if n != p.name => format!("did you mean parent={n}?"),
                    _ => "parent= must name another part".into(),
                };
                let d = Diag::error(&p.file, p.line, 1, format!("unknown parent '{par}'"), hint);
                self.diags.push(d);
            }
        }
        // cycles
        for i in 0..self.scene.parts.len() {
            let mut seen = 0;
            let mut cur = self.scene.parts[i].parent.clone();
            while let Some(c) = cur {
                seen += 1;
                if seen > self.scene.parts.len() {
                    let p = &self.scene.parts[i];
                    let d = Diag::error(&p.file, p.line, 1, "parent loop", "parents must form a tree");
                    self.diags.push(d);
                    break;
                }
                cur = self.scene.parts.iter().find(|p| p.name == c).and_then(|p| p.parent.clone());
            }
        }
        let empty: Vec<(Arc<str>, u32, String)> = self
            .scene
            .parts
            .iter()
            .filter(|p| p.bodies.is_empty())
            .map(|p| (p.file.clone(), p.line, p.name.clone()))
            .collect();
        for (f, line, name) in empty {
            self.diags.push(Diag::warn(&f, line, format!("part '{name}' has no shapes")));
        }
        self.scene.parts.retain(|p| !p.bodies.is_empty());
        for p in &self.scene.parts {
            if p.bodies.iter().all(|b| b.op != Op::Add) {
                let d = Diag::error(
                    &p.file,
                    p.line,
                    1,
                    format!("part '{}' only cuts and touches no other part", p.name),
                    "write its - lines into the part they cut",
                );
                self.diags.push(d);
            }
        }
        if self.scene.parts.is_empty()
            && self.scene.humans.is_empty()
            && self.scene.creatures.is_empty()
            && !self.diags.iter().any(|d| d.is_error())
        {
            let d = Diag::error(&self.scene.file, 1, 1, "no shapes in the model", "add e.g.: part body\n  box 1 1 1");
            self.diags.push(d);
        }
        let mut said = std::mem::take(&mut self.scene.motion.said);
        let joints = std::mem::take(&mut self.joints);
        let joints = crate::joints::prepare(&mut self.scene, joints, &self.calls, &mut said);
        self.scene.motion.said = said;
        crate::motion::resolve(&mut self.scene, joints, &mut self.diags);
        if let Some(e) = self.explode.take() {
            crate::moves::explode(&mut self.scene, &e);
        }
        let _ = self.check_only;
    }
}

/// Number of numeric values a shape takes (without the profile string).
fn prim_need(name: &str) -> usize {
    match name {
        "box" | "wedge" | "tube" | "cone" | "gear" | "rack" => 3,
        "cyl" | "capsule" | "torus" | "plane" => 2,
        "ext" | "sphere" => 1,
        _ => 0,
    }
}

/// Short number formatting for messages.
pub fn fmt_num(v: f32) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".into() } else { s.to_string() }
}

fn split_top(s: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let mut depth = 0;
    let mut st = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                v.push(&s[st..i]);
                st = i + 1;
            }
            _ => {}
        }
    }
    if !s[st..].trim().is_empty() {
        v.push(&s[st..]);
    }
    v
}

fn resolve_rel(file: &str, rel: &str) -> String {
    let p = Path::new(rel);
    if p.is_absolute() {
        return rel.to_string();
    }
    Path::new(file).parent().unwrap_or(Path::new(".")).join(p).to_string_lossy().replace('\\', "/")
}

/// `#rgb`, `#rrggbb` or a colour name, as sRGB 0..1.
pub fn parse_color(s: &str) -> Option<[f32; 3]> {
    if let Some(h) = s.strip_prefix('#') {
        let v = |a: &str| u8::from_str_radix(a, 16).ok().map(|x| x as f32 / 255.0);
        return match h.len() {
            3 => {
                let f = |i: usize| v(&h[i..i + 1].repeat(2));
                Some([f(0)?, f(1)?, f(2)?])
            }
            6 | 8 => Some([v(&h[0..2])?, v(&h[2..4])?, v(&h[4..6])?]),
            _ => None,
        };
    }
    crate::material::named_color(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(src: &str) -> Parsed {
        parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false)
    }
    fn warns(p: &Parsed) -> Vec<String> {
        p.diags.iter().filter(|d| !d.is_error()).map(|d| d.to_string()).collect()
    }
    fn errs(p: &Parsed) -> Vec<String> {
        p.diags.iter().filter(|d| d.is_error()).map(|d| d.to_string()).collect()
    }

    #[test]
    fn fences_and_leading_taper_subd_are_accepted() {
        let p = run("```forge\npart a\n  taper 0.6 cyl 0.02 0.1\n  subd 2 box 1 1 1 at 2 0 0\n```\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
    }

    #[test]
    fn two_mirrors_on_a_line_add_up() {
        let copies = |m: &str| {
            let p = run(&format!("part legs\n  cyl 0.02 0.4 at 0.2 0.2 0.15 {m}\n"));
            assert!(errs(&p).is_empty(), "{m}: {:?}", errs(&p));
            p.scene.parts[0].bodies[0].copies.clone()
        };
        assert_eq!(copies("mirror x").len(), 2);
        assert_eq!(copies("mirror xz").len(), 4);
        assert_eq!(copies("mirror x mirror z"), copies("mirror xz"));
        assert_eq!(copies("mirror x seg 12 mirror x").len(), 2);
    }

    #[test]
    fn mirror_on_its_own_line_is_for_all_bodies_of_the_part() {
        let copies = |src: &str| {
            let p = run(src);
            assert!(errs(&p).is_empty(), "{src}: {:?}", errs(&p));
            p.scene.parts.iter().flat_map(|p| p.bodies.iter().map(|b| b.copies.len())).collect::<Vec<_>>()
        };
        let head = "part base\n  box 1 0.1 1 at 2 0 0\npart wall\n  box 4 1 0.2 at 0 1 1.9\n";
        // the first part stays alone, a body in the middle is not laid onto itself
        assert_eq!(copies(&format!("{head}  box 4 0.1 0.3 at 0 1.5 1.9\n  mirror z\n")), [1, 2, 2]);
        assert_eq!(copies(&format!("{head}  - cyl 0.1 9 at 0 1 0\n  mirror z\n")), [1, 2, 1]);
        assert_eq!(copies(&format!("{head}  for i in 0..2\n    box 0.1 1 0.1 at i 1 1\n  mirror z\n")), [1, 2, 2, 2]);
        // further in it goes on with the line above
        assert_eq!(copies(&format!("{head}  box 4 0.1 0.3 at 0 1.5 1.9\n    mirror z\n")), [1, 1, 2]);
    }

    #[test]
    fn a_body_in_the_middle_is_its_own_mirror_image() {
        let copies = |body: &str| run(&format!("part a\n  {body}\n")).scene.parts[0].bodies[0].copies.len();
        assert_eq!(copies("box 1 1 1 mirror x"), 1);
        assert_eq!(copies("box 1 1 1 at 0 0 2 mirror xz"), 2);
        assert_eq!(copies("box 1 1 1 rot 0 30 0 mirror x"), 2);
        assert_eq!(copies("cone 0.2 0 0.5 mirror y"), 2);
        assert_eq!(copies("box 1 1 1 rep 2 3 0 0 mirror x"), 4);
        assert_eq!(copies("ext \"poly 0,0 1,0 0,1\" 0.1 mirror x"), 2);
    }

    #[test]
    fn human_fabric_pattern() {
        let p = run("human a top=coat:#222:pinstripe bottom=jeans:denim:#68a hair=short\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let h = &p.scene.humans[0];
        assert_eq!((h.top.as_str(), h.top_pat.as_str()), ("coat", "pinstripe"));
        let src2 = "human w top=longsleeve:#333 bottom=gown:#333 collar=#fff cuffs=#eee belt=#222\n";
        let r2 = parse("t.forge", src2, &|_| Err(std::io::Error::other("no")), false);
        assert!(r2.diags.iter().all(|d| !d.is_error() && !d.msg.contains("unknown")));
        let t = &r2.scene.humans[0];
        assert!(
            t.collar == Some([1.0; 3]) && t.cuffs.is_some() && t.belt.is_some(),
            "{:?}",
            (t.collar, t.cuffs, t.belt)
        );
        assert_eq!((h.bottom.as_str(), h.bottom_pat.as_str()), ("jeans", "denim"));
        // a dress brings no trousers, unless asked for
        let src3 = "human a top=dress:#fe8:denim\nhuman b bottom=skinny:#222 top=dress:#fe8\n";
        let r3 = parse("t.forge", src3, &|_| Err(std::io::Error::other("no")), false);
        let worn = |i: usize| (r3.scene.humans[i].bottom.as_str(), r3.scene.humans[i].bottom_pat.as_str());
        assert_eq!((worn(0), worn(1)), (("skirt", "denim"), ("skinny", "")));
        assert!((h.bottom_col[2] - 0xaa as f32 / 255.0).abs() < 1e-3);
    }

    const CHAIR: &str = "# kitchen chair
model chair
let h = 0.45
part seat mat=oak_old
  box 0.44 0.04 0.42 at 0 h 0 round 0.006
part legs mat=oak_old
  cyl 0.018 h at 0.19 h/2 0.18 mirror xz
part back mat=oak_old
  box 0.44 0.5 0.03 at 0 h+0.27 -0.2 round 0.01
  - box 0.3 0.12 0.05 at 0 h+0.38 -0.2 round 0.02
part cushion mat=fabric_wool tint=#7a2020 ~0.02
  box 0.4 0.03 0.38 at 0 h+0.035 0 round 0.015
";

    #[test]
    fn a_part_that_only_cuts_cuts_what_it_touches() {
        let src = "part box\n  box 1 1 1\npart lid\n  box 1 0.1 1 at 0 2 0\npart slots\n  - box 0.1 0.5 2\n";
        let p = run(src);
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let left: Vec<_> = p.scene.parts.iter().map(|p| (p.name.as_str(), p.bodies.len())).collect();
        assert_eq!(left, [("box", 2), ("lid", 1)]);
        let w = warns(&p);
        assert!(w.iter().any(|w| w.contains("part 'slots' only cuts: taken out of box")), "{w:?}");
        // in the air it stays a mistake
        let p = run("part box\n  box 1 1 1\npart slots\n  - box 0.1 0.5 0.1 at 5 0 0\n");
        assert!(errs(&p).iter().any(|e| e.contains("touches no other part")), "{:?}", errs(&p));
    }

    #[test]
    fn known_material_words_are_no_warning() {
        let p = run("part a mat=steel\n  box 1 1 1\npart b mat=white_plastic\n  box 1 1 1 at 0 1 0\n");
        assert!(warns(&p).is_empty(), "{:?}", warns(&p));
    }

    #[test]
    fn spec_example() {
        let p = run(CHAIR);
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert_eq!(p.scene.name, "chair");
        assert_eq!(p.scene.parts.len(), 4);
        assert_eq!(p.scene.parts[1].bodies[0].copies.len(), 4);
        assert!(p.scene.parts[2].is_sdf());
        assert!(p.scene.parts[3].is_sdf());
        assert_eq!(p.scene.parts[3].mat.tint.map(|t| (t[0] * 255.0).round() as u32), Some(0x7a));
        let back = &p.scene.parts[2].bodies[1];
        assert_eq!(back.op, Op::Sub);
        assert!((back.copies[0].t.y - 0.83).abs() < 1e-5);
    }

    #[test]
    fn remarks_between_the_lines_are_no_part_of_the_model() {
        let yes = [
            "Note: the back taper and feet were written loosely; the feet use a fixed ring offset.",
            "The lid sits on the jar, and the handle is a little bigger than a real one.",
            "- the wheels are placed by eye and may be a little too wide.",
            "Size: about as asked",
            "Note: the blade's point is at y=0.8, so the sword rises from the pommel at y=0 to the tip, roughly.",
        ];
        for t in yes {
            assert!(is_prose(t), "{t}");
        }
        let no = [
            "Leg w h d at x y z mirror x",
            "leg w h d at x y z mirror x",
            "part note mat=oak",
            "  - box a b c at x y z",
            "seat: box a b c",
            "text \"The lid sits on the jar here.\" 0.1 0.01",
            "human man height 1.8 walking slowly around here.",
            "foot 0.1 0.2 0.3 at 0. 1. 2.",
            "bolt a b c",
        ];
        for t in no {
            assert!(!is_prose(t), "{t}");
        }
        let p = run(&format!("part a\n  box 1 1 1\n\n{}\n", yes[0]));
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        assert_eq!(p.scene.parts[0].bodies.len(), 1);
    }

    #[test]
    fn a_joint_inside_a_part_means_that_part() {
        let p = run(
            "part base\n  box 1 0.1 1\npart door\n  box 0.5 1 0.05 at 0.25 0.5 0\n  joint hinge axis=y at 0 0 0 from=0 to=90\n",
        );
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        assert_eq!(p.scene.motion.joints.iter().map(|j| j.part.as_str()).collect::<Vec<_>>(), ["door"]);
        let p = run("part door\n  box 0.5 1 0.05\n  joint\n");
        assert!(p.scene.motion.joints.is_empty());
        assert!(p.diags.len() == 1 && !p.diags[0].is_error(), "{:?}", p.diags);
    }

    #[test]
    fn a_flat_path_and_a_tangled_outline_are_told() {
        let p = run("part a\n  sweep \"circle 0.02\" path \"0,0 0,1 1,1\"\n");
        assert!(p.diags.len() == 1 && p.diags[0].msg.contains("z is 0"), "{:?}", p.diags);
        assert_eq!(p.scene.parts[0].bodies.len(), 1);
        let p = run("part a\n  ext \"poly 0,0 1,1 1,0 0,1\" 0.1\n");
        assert!(p.diags.iter().any(|d| d.msg.contains("crosses itself near 0.5,0.5")), "{:?}", p.diags);
    }

    #[test]
    fn what_says_nothing_is_passed_over() {
        for l in ["ring 4 0.2 0", "- box 0 0 0", "- box 0.0 0.0 0.0 at 0 0 0"] {
            let l = if l.starts_with('-') { l.to_string() } else { format!("cyl 0.1 0.1 {l}") };
            let p = run(&format!("part a\n  box 1 1 1\n  {l}\n"));
            assert!(p.diags.is_empty(), "{l}: {:?}", p.diags);
        }
        assert_eq!(warns(&run("part a\n  box 1 1 1\n  - box 0 1 1\n")).len(), 1);
        assert_eq!(warns(&run("part a\n  cyl 0.1 0.1 ring 4 0.2 0.18\n")).len(), 1);
        // an outline on both sides of the axis is the same as one half of it
        let both = "poly -0.2,0 0.2,0 0.1,0.5 -0.1,0.5";
        assert!(run(&format!("part a\n  lathe \"{both}\"\n")).diags.is_empty());
        assert_eq!(warns(&run("part a\n  lathe \"poly -0.2,0 0.3,0 0.1,0.5\"\n")).len(), 1);
        let p = run("part a mat=reflective_white\n  box 1 1 1\n");
        assert!(p.diags.is_empty(), "{:?}", p.diags);
    }

    #[test]
    fn error_format() {
        let p = run("part a\n  box 1 2\n");
        assert!(errs(&p).is_empty());
        assert!(
            p.diags[0].to_string().starts_with("t.forge:2: warn box needs 3 value(s), got 2; using box 1 2 2"),
            "{}",
            p.diags[0]
        );
        let p = run("part a\n  bxo 1 2 3\n");
        assert!(errs(&p).is_empty() && p.diags[0].msg.contains("using 'box'"), "{:?}", p.diags);
        let p = run("part a\n  frobnicate 1 2 3\n");
        assert!(errs(&p)[0].starts_with("t.forge:2:3: error: unknown word 'frobnicate' | hint:"), "{:?}", errs(&p));
        let p = run("part a\n  box 1 1 1 at 0 hh 0\n");
        assert!(errs(&p)[0].contains("t.forge:2:18: error: unknown name 'hh'"), "{:?}", errs(&p));
    }

    #[test]
    fn a_named_material_may_carry_a_dollar_sign() {
        let key = |mat: &str| {
            let src = format!("let brick = brick tint=#8f8f8f rough=0.9\npart a mat={mat}\n  box 1 1 1\n");
            let p = run(&src);
            assert!(p.diags.is_empty(), "{:?}", p.diags.iter().map(|d| d.to_string()).collect::<Vec<_>>());
            p.scene.parts[0].mat.key()
        };
        assert_eq!(key("$brick"), key("brick"));
        assert!(key("$brick").contains("8f8f8f"), "{}", key("$brick"));
    }

    #[test]
    fn material_typo_warns() {
        let p = run("part a mat=oak_odl\n  box 1 1 1\n");
        assert!(errs(&p).is_empty());
        let w: Vec<String> = p.diags.iter().map(|d| d.to_string()).collect();
        assert!(w[0].contains("t.forge:1: warn material 'oak_odl' -> 'oak_old'"), "{w:?}");
        assert!(matches!(&p.scene.parts[0].mat.base, MatBase::Preset { name, .. } if name == "oak_old"));
    }

    #[test]
    fn boolean_on_the_same_line() {
        let p = run("part a\n  sphere 0.5 scale 1 1 0.2 & box 0.36 0.28 0.06 at 0 0 0.05\n  box 1 1 1 - cyl 0.1 2\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let ops: Vec<_> = p.scene.parts[0].bodies.iter().map(|b| b.op).collect();
        assert_eq!(ops, [Op::Add, Op::Int, Op::Add, Op::Sub]);
    }

    #[test]
    fn modifier_line_continues_the_body() {
        let p = run("part a\n  cyl 0.02 0.03 at 0.2 0.3 0.1\n  rep 2 0 -0.18 0\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert_eq!(p.scene.parts[0].bodies[0].copies.len(), 2);
    }

    #[test]
    fn profile_before_its_shape() {
        let p = run(
            "part a\n  poly -0.02,0 0.02,0 0,0.7 ext \"\" 0.008 at 0 0 0\n  \"rect 0.1 0.2\" 0.05\n  poly 0,0 1,0 0,1 at 0 2 0 ext 0.1\n  - box 0 0 0\n",
        );
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let b = &p.scene.parts[0].bodies;
        assert!(matches!(&b[0].prim, Prim::Ext { h, .. } if (*h - 0.008).abs() < 1e-6));
        assert!(matches!(&b[1].prim, Prim::Ext { h, .. } if (*h - 0.05).abs() < 1e-6));
        assert!((b[2].copies[0].t.y - 2.0).abs() < 1e-6, "at 0 2 0 moved to the body");
        assert_eq!(b.len(), 3, "zero box skipped");
    }

    #[test]
    fn a_bent_strip_has_its_width_its_sag_and_one_thickness() {
        let p = run(
            "part a\n  ext \"bent 0.6 0.1 0.012\" 0.4\n  ext \"bent 0.6 -0.1 0.012\" 0.4\n  ext \"bent 0.6 0 0.012\" 0.4\n",
        );
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let size = |i: usize| p.scene.parts[0].bodies[i].prim.local_bounds();
        let up = size(0);
        assert!((up.size().x - 0.6).abs() < 0.012 && (up.min.y + 0.006).abs() < 1e-5, "{up:?}");
        assert!((up.max.y - 0.1).abs() < 0.006, "{up:?}");
        assert!((size(1).max.y - 0.006).abs() < 1e-5 && size(1).min.y < -0.09);
        assert!((size(2).size().y - 0.012).abs() < 1e-3, "flat without a sag");
    }

    #[test]
    fn word_variables() {
        let p = run(
            "let skin = skin(#f2c49b)\nlet c = #203040\nlet st = steel_rusty tint=#8a4a2a\npart a mat=skin\n  sphere 0.1\npart b mat c\n  box 0.1\npart d mat=st\n  box 0.1\n",
        );
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert!(
            matches!(&p.scene.parts[0].mat.base, crate::scene::MatBase::Preset { name, color: Some(_) } if name == "skin")
        );
        assert!(matches!(&p.scene.parts[1].mat.base, crate::scene::MatBase::Color(_)));
        let d = &p.scene.parts[2].mat;
        assert!(
            matches!(&d.base, crate::scene::MatBase::Preset { name, .. } if name == "steel_rusty") && d.tint.is_some()
        );
    }

    #[test]
    fn a_ring_turned_around_itself_stands_on_the_x_axis() {
        let p = |src: &str| parse("t.forge", src, &|_| Err(std::io::Error::other("none")), false);
        let (a, b) = (p("torus 0.2 0.01 rot 0 0 90"), p("torus 0.2 0.01 rot 0 90 0"));
        assert_eq!(a.scene.parts[0].bodies[0].copies, b.scene.parts[0].bodies[0].copies);
        assert!(a.diags.len() == 1 && b.diags.is_empty(), "{:?}", a.diags);
    }

    #[test]
    fn modifiers_before_the_shape() {
        let p =
            run("part a mat=cast_iron\n  rep 3 0.1 0 0 box 0.05 0.05 0.05 at 0 0.5 0\n  at 0 1 0 cylinder 0.1 0.2\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert!(matches!(&p.scene.parts[0].mat.base, crate::scene::MatBase::Preset { name, .. } if name == "iron"));
        let b = &p.scene.parts[0].bodies;
        assert_eq!(b[0].copies.len(), 3);
        assert!((b[0].copies[2].t.x - 0.2).abs() < 1e-6 && (b[0].copies[0].t.y - 0.5).abs() < 1e-6);
        assert!((b[1].copies[0].t.y - 1.0).abs() < 1e-6);
    }

    #[test]
    fn forgiving_synonyms_commas_defaults() {
        let src = "model x\npart a color=red round 0.01\n  cylinder 0.1 at(0, 0.5, 0)\n  cube 0.2 pos 1, 0, 0 rotate 0 90 0\n  ball 0.1 position 0 1\n  box(0.1, 0.2, 0.3)\n";
        let p = run(&format!("\u{feff}{src}"));
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let b = &p.scene.parts[0].bodies;
        assert_eq!(b.len(), 4);
        assert!(matches!(b[0].prim, Prim::Cyl { r, h } if r == 0.1 && h == 0.4));
        assert!((b[0].copies[0].t.y - 0.5).abs() < 1e-6);
        assert!(b[0].round > 0.0, "part-line round is the body default");
        assert!(matches!(b[1].prim, Prim::Box { w, h, d } if w == 0.2 && h == 0.2 && d == 0.2));
        assert!((b[1].copies[0].t.x - 1.0).abs() < 1e-6);
        assert!(matches!(b[2].prim, Prim::Sphere { .. }));
        assert!((b[2].copies[0].t.y - 1.0).abs() < 1e-6);
        assert!(matches!(b[3].prim, Prim::Box { w, h, d } if w == 0.1 && h == 0.2 && d == 0.3));
        let p = run("part a mat=wood dirt=0.3 age=0.5 bogus=1\n  box 1 1 1\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert_eq!(p.scene.parts[0].mat.dirt, Some(0.3));
        assert!(matches!(&p.scene.parts[0].mat.base, MatBase::Preset { name, .. } if name == "oak"));
    }

    #[test]
    fn defs_and_calls() {
        let src = "let s = 0.1\ndef leg(h, r)\n  cyl r h at 0 h/2 0\nend\npart legs\n  leg 0.4 0.02 at 0.2 0 0.2 mirror xz\n  leg(0.5, s/5)\n";
        let p = run(src);
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let b = &p.scene.parts[0].bodies;
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].copies.len(), 4);
        assert!((b[0].copies[0].t.y - 0.2).abs() < 1e-6);
        assert!((b[0].copies[0].t.x - 0.2).abs() < 1e-6);
        assert!(matches!(b[1].prim, Prim::Cyl { r, .. } if (r - 0.02).abs() < 1e-6));
    }

    #[test]
    fn indented_def_without_end() {
        let src = "def post(h)\n  box 0.1 h 0.1\npart p\n  post 2 at 1 0 0\n";
        let p = run(src);
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert_eq!(p.scene.parts[0].bodies.len(), 1);
    }

    #[test]
    fn spaces_in_expressions_and_colours() {
        let p = run(
            "let h = 1\npart a mat=#c83a2a\n  box 1 1 1 at 0 h + 0.5 0 # comment\n  sphere 0.1 mat red rough=0.6 metal=0\n",
        );
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert!((p.scene.parts[0].bodies[0].copies[0].t.y - 1.5).abs() < 1e-6);
        assert!(matches!(p.scene.parts[0].mat.base, MatBase::Color(_)));
        assert_eq!(p.scene.parts[0].bodies[1].mat.as_ref().and_then(|m| m.rough), Some(0.6));
    }

    #[test]
    fn profiles() {
        let p = run(
            "part p\n  ext \"rect 0.4 0.3 - circle 0.05 at 0.1 0\" 0.02\n  lathe \"poly 0,0 0.1,0 0.12,0.2 0,0.2\"\n",
        );
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        match &p.scene.parts[0].bodies[0].prim {
            Prim::Ext { shape, h } => {
                assert_eq!(shape.items.len(), 2);
                assert_eq!(shape.items[1].op, Op::Sub);
                assert!((h - 0.02).abs() < 1e-6);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn ring_and_rep() {
        let p = run("part p\n  box 0.1 0.1 0.1 ring 6 0.5\n  sphere 0.1 rep 3 0.2 0 0\n");
        let b = &p.scene.parts[0].bodies;
        assert_eq!(b[0].copies.len(), 6);
        assert!((b[0].copies[0].t.x - 0.5).abs() < 1e-6);
        assert_eq!(b[1].copies.len(), 3);
        assert!((b[1].copies[2].t.x - 0.4).abs() < 1e-6);
    }

    #[test]
    fn hierarchy_errors() {
        let p = run("part a\n  box 1 1 1\npart b parent=aa\n  box 1 1 1\n");
        assert!(errs(&p)[0].contains("did you mean parent=a"), "{:?}", errs(&p));
    }
}
