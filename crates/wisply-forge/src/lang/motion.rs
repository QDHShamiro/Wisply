//! `joint` and `camera` lines and the shapes `gear` and `rack`.

use super::*;
use crate::gear::{self, Gear, Kind};
use crate::motion::{self, CamKey, Formula, Spot, Word};
use crate::moves;

const JOINT: &str = "joint door hinge at=left to=90 | joint drawer slide to=0.3 | joint fan spin turns=3 | joint gear_b spin with=gear_a";
const LINK: &str = "joint rod link crank piston pin=0.03,0,0 end=0.2,0,0";
const CAMERA: &str = "camera orbit secs=6 | camera 0 at 2 1.5 3 look 0 0.5 0 fov=40";
const EXPLODE: &str = "explode by=0.8 secs=4 (axis=y: one above the other)";
/// Most joints and camera places of one model.
const MAX_JOINTS: usize = 2000;
const MAX_CAMS: usize = 500;

/// The words for a kind of joint.
const KINDS: &[&str] = &[
    "hinge",
    "turn",
    "swing",
    "rotate",
    "revolute",
    "slide",
    "slider",
    "move",
    "linear",
    "prismatic",
    "spin",
    "wheel",
    "rotor",
    "motor",
    "continuous",
    "link",
    "rod",
];
const JOINT_KEYS: &[&str] = &[
    "axis", "at", "pin", "end", "from", "to", "turns", "by", "with", "ratio", "lift", "lobes", "clip", "secs", "type",
];
const CAM_KEYS: &[&str] = &["t", "at", "look", "fov", "secs", "turn", "up", "zoom", "from"];
const EXPLODE_KEYS: &[&str] = &["by", "axis", "secs"];

/// `key=value` or `key value`, and the words before them.
struct Args {
    pos: Vec<Tok>,
    opts: HashMap<&'static str, (String, u32)>,
    once: bool,
}

/// Is this a `joint` or `camera` line and not a variable or a call of that name?
pub(super) fn is_line(toks: &[Tok]) -> bool {
    let head = matches!(toks[0].s.to_ascii_lowercase().as_str(), "joint" | "camera");
    head && !toks.get(1).is_some_and(|t| t.s == "=")
}

/// The usual other names of the keys.
fn key_name(k: &str) -> &str {
    match k {
        "angle" | "deg" | "degrees" | "dist" | "distance" | "open" => "to",
        "point" | "pivot" | "pos" | "center" | "anchor" => "at",
        "time" | "sec" | "seconds" | "duration" | "dur" => "secs",
        "name" => "clip",
        "expr" | "value" => "by",
        "follow" | "follows" | "drives" | "driver" => "with",
        "target" | "lookat" => "look",
        "kind" => "type",
        k => k,
    }
}

/// `gear 20 0.002 0.01 mat=steel bore=0.005`: the options of the shape move in front of the others.
pub(super) fn gear_first(l: &Line, k: usize) -> Line {
    let mut l2 = l.clone();
    let rest = l2.toks.split_off((k + 1).min(l2.toks.len()));
    let nums = rest.iter().position(|t| t.s.contains('=') || is_keyword(&t.s)).unwrap_or(rest.len());
    let mine = |t: &Tok| t.s.split_once('=').is_some_and(|(k, _)| gear_key(k).is_some());
    l2.toks.extend(rest[..nums].iter().cloned());
    l2.toks.extend(rest[nums..].iter().filter(|t| mine(t)).cloned());
    l2.toks.extend(rest[nums..].iter().filter(|t| !mine(t)).cloned());
    l2
}

fn gear_key(k: &str) -> Option<&'static str> {
    Some(match k.to_ascii_lowercase().as_str() {
        "teeth" | "z" => "teeth",
        "module" | "m" => "module",
        "width" | "w" | "thick" | "depth" => "width",
        "bore" | "hole" | "axle" => "bore",
        "ring" | "rim" => "ring",
        "helix" | "helical" => "helix",
        "spokes" | "spoke" => "spokes",
        "base" => "base",
        _ => return None,
    })
}

impl Interp<'_> {
    fn args(&mut self, l: &Line, from: usize, keys: &'static [&'static str], usage: &str) -> Res<Args> {
        let mut a = Args { pos: Vec::new(), opts: HashMap::new(), once: false };
        let known = |k: &str| {
            let k = k.to_ascii_lowercase();
            keys.iter().find(|n| **n == key_name(&k)).copied()
        };
        let flag = |t: &Tok| matches!(t.s.to_ascii_lowercase().as_str(), "once" | "loop");
        let toks = &l.toks;
        let mut i = from;
        while let Some(t) = toks.get(i) {
            i += 1;
            if flag(t) {
                a.once |= t.s.eq_ignore_ascii_case("once");
                continue;
            }
            let (key, mut val) = match t.s.split_once('=').filter(|(k, _)| !k.contains(['(', '"'])) {
                Some((k, v)) => match known(k) {
                    Some(k) => (k, v.trim_matches('"').to_string()),
                    None => {
                        let hint = match nearest(k, keys.iter().copied()) {
                            Some(n) => format!("did you mean {n}=?"),
                            None => usage.to_string(),
                        };
                        return Err(self.err(l, t, format!("{}: unknown option '{k}='", toks[0].s), hint));
                    }
                },
                // names stand first: `joint at hinge` is a part called at
                None => match known(&t.s).filter(|_| a.pos.len() >= from.min(2) || keys == CAM_KEYS) {
                    Some(k) => (k, String::new()),
                    None => {
                        a.pos.push(t.clone());
                        continue;
                    }
                },
            };
            // `at 1 0 0`, `by = 30 * sin(360*t)`: the words up to the next option belong to it
            let many = if key == "by" { usize::MAX } else { 3 };
            let sep = if key == "by" { " " } else { "," };
            let vector = matches!(key, "axis" | "at" | "pin" | "end" | "look");
            let mut have = usize::from(!val.is_empty());
            while let Some(n) = toks.get(i) {
                let more = have == 0 || key == "by" || (vector && !val.contains(',') || have > 1) && vector;
                if !more || have >= many || flag(n) || n.s.contains('=') || known(&n.s).is_some() {
                    break;
                }
                if have > 0 {
                    val.push_str(sep);
                }
                val.push_str(n.s.trim_matches('"'));
                have += 1;
                i += 1;
            }
            if val.is_empty() {
                return Err(self.err(l, t, format!("{}: {key}= needs a value", toks[0].s), usage));
            }
            a.opts.insert(key, (val, t.col));
        }
        Ok(a)
    }

    fn arg(&mut self, l: &Line, a: &Args, key: &str) -> Res<Option<f32>> {
        let Some((v, col)) = a.opts.get(key) else { return Ok(None) };
        let n = self.num_str(l, *col, v)?;
        if !n.is_finite() || n.abs() > 1e6 {
            return Err(Box::new(Diag::error(&l.file, l.no, *col, format!("{key}={v} is too big"), "")));
        }
        Ok(Some(n))
    }

    fn arg_v3(&mut self, l: &Line, a: &Args, key: &str) -> Res<Option<V3>> {
        let Some((v, col)) = a.opts.get(key) else { return Ok(None) };
        let parts = split_top(v);
        if parts.len() != 3 {
            let msg = format!("{key}={v} needs three numbers");
            return Err(Box::new(Diag::error(&l.file, l.no, *col, msg, format!("{key}=0.1,0,0"))));
        }
        let mut n = [0.0; 3];
        for (n, p) in n.iter_mut().zip(parts) {
            *n = self.num_str(l, *col, p.trim())?;
        }
        if n.iter().any(|v| !v.is_finite() || v.abs() > 1e6) {
            return Err(Box::new(Diag::error(&l.file, l.no, *col, format!("{key}={v} is too big"), "")));
        }
        Ok(Some(v3(n[0], n[1], n[2])))
    }

    /// The place of a line in a def that is put somewhere (its first copy).
    pub(super) fn frame(&self) -> Xf {
        self.frames.iter().filter_map(|f| f.copies.first()).fold(Xf::IDENTITY, |a, c| a.then(c))
    }

    /// In a def the part that was just made is meant: the second `wheel` is `wheel_2`.
    pub(super) fn latest(&self, name: &str) -> String {
        let name = name.trim_matches('"');
        let same = |p: &&Part| match p.name.strip_prefix(name) {
            Some("") => true,
            Some(r) => r.strip_prefix('_').is_some_and(|k| !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit())),
            None => false,
        };
        if self.depth == 0 {
            let cur = self.cur.and_then(|i| self.scene.parts.get(i));
            return cur.filter(same).map_or(name.to_string(), |p| p.name.clone());
        }
        self.scene.parts.iter().rev().find(same).map_or(name.to_string(), |p| p.name.clone())
    }

    /// The part a joint names, and the rest of its row when the line stands behind the `for` that made it.
    fn row(&self, name: &str) -> (String, Vec<String>) {
        let last = self.latest(name);
        let name = name.trim_matches('"');
        let numbered = |n: &str| match n.strip_prefix(name) {
            Some("") => true,
            Some(r) => r.strip_prefix('_').is_some_and(|k| !k.is_empty() && k.bytes().all(|c| c.is_ascii_digit())),
            None => false,
        };
        let parts = &self.scene.parts;
        let Some(p) = parts.iter().find(|p| p.name == last).filter(|_| self.flow.vars.is_empty()) else {
            return (last, Vec::new());
        };
        let made = parts[self.flow.from.min(parts.len())..].iter();
        let mut row =
            made.filter(|q| q.line == p.line && q.file == p.file && numbered(&q.name)).map(|q| q.name.clone());
        match row.next() {
            Some(first) => (first, row.collect()),
            None => (last, Vec::new()),
        }
    }

    pub(super) fn joint_stmt(&mut self, l: &Line) -> Res<()> {
        let mut a = self.args(l, 1, JOINT_KEYS, JOINT)?;
        let t0 = l.toks[0].clone();
        // inside a part the part itself is meant
        let open = self.cur.and_then(|i| self.scene.parts.get(i)).map(|p| p.name.clone());
        let kind = |t: &Tok| KINDS.contains(&t.s.to_ascii_lowercase().as_str());
        // `joint hinge door`: the kind came first
        let value = ["x", "y", "z", "left", "right", "top", "bottom", "back", "front"];
        let name_like = |t: &Tok| t.s.starts_with(|c: char| c.is_alphabetic()) && !value.contains(&t.s.as_str());
        let no_part = |n: &str| self.scene.parts.iter().all(|p| p.name != n);
        if a.pos.len() > 1 && kind(&a.pos[0]) && !kind(&a.pos[1]) && name_like(&a.pos[1]) && no_part(&a.pos[0].s) {
            a.pos.swap(0, 1);
        }
        let own = a.pos.first().is_none_or(|t| kind(t) && !self.scene.parts.iter().any(|p| p.name == t.s));
        if let (true, Some(name)) = (own, open) {
            if a.pos.is_empty() && a.opts.is_empty() {
                self.warn_fix(l, format!("a joint that says nothing, '{name}' stays fixed"), JOINT);
                return Ok(());
            }
            a.pos.insert(0, Tok { s: name, col: t0.col });
        }
        if a.pos.is_empty() {
            return Err(self.err(l, &t0, "joint needs a part", JOINT));
        }
        if self.joints.len() >= MAX_JOINTS {
            return Err(self.err(l, &t0, format!("more than {MAX_JOINTS} joints"), "use fewer moving parts"));
        }
        let part = a.pos.remove(0);
        if let Some((v, col)) = a.opts.remove("type") {
            a.pos.insert(0, Tok { s: v, col });
        }
        let word = match a.pos.first() {
            Some(t) => match t.s.to_ascii_lowercase().as_str() {
                "hinge" | "turn" | "swing" | "rotate" | "revolute" => Word::Hinge,
                "slide" | "slider" | "move" | "linear" | "prismatic" => Word::Slide,
                "spin" | "wheel" | "rotor" | "motor" | "continuous" => Word::Spin,
                "link" | "rod" => Word::Link,
                w => {
                    let hint = match nearest(w, ["hinge", "slide", "spin", "link"]) {
                        Some(n) => format!("did you mean {n}?"),
                        None => JOINT.to_string(),
                    };
                    return Err(self.err(l, t, format!("joint: unknown kind '{w}'"), hint));
                }
            },
            // `turns=` can only spin, an axis with an angle or a formula reads as a hinge
            None if a.opts.contains_key("turns") => Word::Spin,
            None if ["axis", "by", "to"].iter().any(|k| a.opts.contains_key(*k)) => {
                // said once, it holds for all of them
                let text = "a joint without a kind turns as a hinge (or write slide)";
                if self.diags.iter().all(|d| d.msg != text) {
                    self.warn(l, text);
                }
                Word::Hinge
            }
            None => return Err(self.err(l, &t0, "joint needs hinge, slide, spin or link", JOINT)),
        };
        // `joint door hinge 90`, `joint fan spin y 3`, `joint lid hinge back`: values without their key
        if word != Word::Link {
            let mut k = 1;
            while let Some(t) = a.pos.get(k).cloned() {
                let v = t.s.to_ascii_lowercase();
                let side = ["left", "right", "top", "bottom", "back", "front"];
                let key = if matches!(v.trim_start_matches(['-', '+']), "x" | "y" | "z") {
                    "axis"
                } else if v.split(',').all(|w| side.contains(&w)) {
                    "at"
                } else if v.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
                    if word == Word::Spin { "turns" } else { "to" }
                } else {
                    k += 1;
                    continue;
                };
                a.pos.remove(k);
                a.opts.entry(key).or_insert((v, t.col));
            }
        }
        let mut names = a.pos.iter().skip(1).map(|t| self.latest(&t.s)).collect::<Vec<_>>().into_iter();
        let (with, to_part) = if word == Word::Link {
            let (Some(x), Some(y)) = (names.next(), names.next()) else {
                return Err(self.err(l, &t0, "link needs the two parts it hangs on", LINK));
            };
            (Some(x), Some(y))
        } else {
            (a.opts.get("with").map(|w| w.0.clone()).map(|w| self.latest(&w)), None)
        };
        if let Some(n) = names.next() {
            return Err(self.err(l, &t0, format!("joint: '{n}' is one word too many"), JOINT));
        }
        let axis = match a.opts.get("axis").map(|v| v.0.to_ascii_lowercase()) {
            None => None,
            Some(v) => {
                let (s, w) = v.strip_prefix('-').map_or((1.0, v.trim_start_matches('+')), |w| (-1.0, w));
                match w {
                    "x" => Some(v3(s, 0.0, 0.0)),
                    "y" => Some(v3(0.0, s, 0.0)),
                    "z" => Some(v3(0.0, 0.0, s)),
                    _ => match self.arg_v3(l, &a, "axis")? {
                        Some(v) if v.len() > 1e-9 => Some(v.norm()),
                        _ => return Err(self.err(l, &t0, "the axis has no direction", "axis=y or axis=0,1,0")),
                    },
                }
            }
        };
        let at = match a.opts.get("at").map(|v| v.0.to_ascii_lowercase()) {
            None => None,
            Some(v) => {
                let mut side = [0i8; 3];
                let words = v.split(',').map(str::trim).filter(|w| !w.is_empty()).all(|w| {
                    let (k, s) = match w {
                        "left" => (0, -1),
                        "right" => (0, 1),
                        "bottom" | "down" => (1, -1),
                        "top" | "up" => (1, 1),
                        "back" => (2, -1),
                        "front" => (2, 1),
                        "center" | "centre" | "middle" => return true,
                        _ => return false,
                    };
                    side[k] = s;
                    true
                });
                if words { Some(Spot::Side(side)) } else { self.arg_v3(l, &a, "at")?.map(Spot::Point) }
            }
        };
        let by = match a.opts.get("by") {
            None => None,
            Some((src, _)) => {
                let vars = self.scopes.iter().flatten().map(|(k, v)| (k.clone(), *v)).collect();
                Some(Formula { src: src.as_str().into(), vars: Arc::new(vars) })
            }
        };
        let turns = self.arg(l, &a, "turns")?;
        if turns.is_some_and(|n| n.abs() > motion::MAX_TURNS) {
            let msg = format!("more than {} turns in one clip", motion::MAX_TURNS);
            return Err(self.err(l, &t0, msg, "fewer turns and a shorter clip look the same: turns=5 secs=1"));
        }
        let secs = self.arg(l, &a, "secs")?;
        if secs.is_some_and(|s| !(0.05..=motion::MAX_SECS).contains(&s)) {
            return Err(self.err(l, &t0, format!("secs= goes from 0.05 to {}", motion::MAX_SECS), "secs=2"));
        }
        let (pin, end) = (self.arg_v3(l, &a, "pin")?, self.arg_v3(l, &a, "end")?);
        let (lift, ratio) = (self.arg(l, &a, "lift")?, self.arg(l, &a, "ratio")?);
        if with.is_none() && (lift.is_some() || ratio.is_some() || pin.is_some()) {
            return Err(self.err(l, &t0, "lift=, ratio= and pin= need the part that drives it", "with=PART"));
        }
        let own = [turns.is_some(), by.is_some(), a.opts.contains_key("to")].into_iter().filter(|b| *b).count();
        if own + usize::from(with.is_some()) > 1 {
            self.warn(l, "joint: only one of with=, by=, turns= and to= moves it (in this order)");
        }
        let from = self.arg(l, &a, "from")?.unwrap_or(0.0);
        let to = self.arg(l, &a, "to")?;
        let lobes = self.arg(l, &a, "lobes")?.unwrap_or(1.0).round().clamp(1.0, 100.0);
        let (name, row) = self.row(&part.s);
        self.joints.push(motion::Line {
            part: name,
            word,
            axis,
            at,
            pin,
            end,
            with,
            to_part,
            ratio,
            from,
            to,
            turns,
            by,
            lift,
            lobes,
            clip: a.opts.get("clip").map(|c| c.0.clone()),
            secs,
            once: a.once,
            outer: self.frame(),
            line: l.no,
            col: part.col,
            file: l.file.clone(),
            row,
            copy: None,
        });
        Ok(())
    }

    pub(super) fn camera_stmt(&mut self, l: &Line) -> Res<()> {
        let mut a = self.args(l, 1, CAM_KEYS, CAMERA)?;
        let t0 = l.toks[0].clone();
        if !a.pos.is_empty() {
            let t = a.pos.remove(0);
            let word = t.s.to_ascii_lowercase();
            if let Some(usual) = moves::usual(&word) {
                return self.camera_move(l, &a, usual);
            }
            let name = word.bytes().all(|c| c.is_ascii_alphabetic()) && self.num_str(l, t.col, &t.s).is_err();
            if name && let Some(n) = nearest(&word, moves::WORDS.iter().copied()) {
                return Err(self.err(l, &t, format!("camera: unknown move '{}'", t.s), format!("did you mean {n}?")));
            }
            a.opts.entry("t").or_insert((t.s, t.col));
        }
        if self.scene.motion.moves.len() > self.scene.nature.shots.last().map_or(0, |s| s.move_from) {
            return Err(self.err(l, &t0, "a film or shot has either places or moves", moves::WORDS.join(" ")));
        }
        if self.scene.motion.cams.len() >= MAX_CAMS {
            return Err(self.err(l, &t0, format!("more than {MAX_CAMS} camera lines"), "use fewer, smoother moves"));
        }
        let Some(eye) = self.arg_v3(l, &a, "at")? else {
            return Err(self.err(l, &t0, "camera needs a place", CAMERA));
        };
        let look = self.arg_v3(l, &a, "look")?.unwrap_or(V3::ZERO);
        if (eye - look).len() < 1e-6 {
            return Err(self.err(l, &t0, "the camera looks at itself", CAMERA));
        }
        let t = self.arg(l, &a, "t")?;
        if t.is_some_and(|t| !(0.0..=1.0).contains(&t)) {
            return Err(self.err(l, &t0, "camera T goes from 0 (start) to 1 (end)", CAMERA));
        }
        let fov = self.arg(l, &a, "fov")?.unwrap_or(40.0).clamp(2.0, 150.0);
        if let Some(s) = self.arg(l, &a, "secs")? {
            self.scene.motion.cam_secs = Some(s.clamp(0.05, motion::MAX_SECS));
        }
        let x = self.frame();
        self.scene.motion.cams.push(CamKey { t, eye: x.apply(eye), look: x.apply(look), fov });
        Ok(())
    }

    /// `camera orbit|push|pull|rise|sink|pan|hold [turn= up= zoom= look= from= fov= secs=]`
    fn camera_move(&mut self, l: &Line, a: &Args, usual: [f32; 3]) -> Res<()> {
        let t0 = l.toks[0].clone();
        if self.scene.motion.cams.len() > self.scene.nature.shots.last().map_or(0, |s| s.cam_from) {
            return Err(self.err(l, &t0, "a film or shot has either places or moves", CAMERA));
        }
        if self.scene.motion.moves.len() >= 64 {
            return Err(self.err(l, &t0, "more than 64 camera moves", "use fewer, longer ones"));
        }
        let mut num = |key: &str, or: f32, lo: f32, hi: f32| -> Res<f32> {
            let n = self.arg(l, a, key)?.unwrap_or(or);
            if (lo..=hi).contains(&n) {
                return Ok(n);
            }
            Err(self.err(l, &t0, format!("camera: {key}= goes from {lo} to {hi}"), CAMERA))
        };
        let [turn, up, zoom] = usual;
        let turn = num("turn", turn, -3600.0, 3600.0)?;
        let up = num("up", up, -90.0, 90.0)?;
        let zoom = num("zoom", zoom, 0.02, 50.0)?;
        let secs = num("secs", 4.0, 0.05, motion::MAX_SECS)?;
        let fov = self.arg(l, a, "fov")?.map(|f| f.clamp(2.0, 150.0));
        let from = self.arg(l, a, "from")?;
        // `look=engine`: the middle of a part
        let word =
            a.opts.get("look").filter(|v| v.0.starts_with(|c: char| c.is_alphabetic()) && !v.0.contains([',', '(']));
        let look = match word {
            Some((name, col)) if self.num_str(l, *col, name).is_err() => {
                let name = self.latest(name);
                let Some(p) = self.scene.parts.iter().find(|p| p.name == name) else {
                    let hint = "write the camera under the parts, or look=0,0.5,0";
                    return Err(self.err(l, &t0, format!("camera: no part '{name}'"), hint));
                };
                Some(motion::part_box(p).center())
            }
            _ => self.arg_v3(l, a, "look")?.map(|p| self.frame().apply(p)),
        };
        self.scene.motion.moves.push(moves::CamMove { turn, up, zoom, look, from, fov, secs });
        Ok(())
    }

    pub(super) fn explode_stmt(&mut self, l: &Line) -> Res<()> {
        let a = self.args(l, 1, EXPLODE_KEYS, EXPLODE)?;
        let t0 = l.toks[0].clone();
        let first = a.pos.first().map(|t| self.num_str(l, t.col, &t.s)).transpose()?;
        let by = self.arg(l, &a, "by")?.or(first).unwrap_or(0.8);
        if !(0.01..=20.0).contains(&by) {
            return Err(self.err(l, &t0, "explode: by= goes from 0.01 to 20", EXPLODE));
        }
        let axis = match a.opts.get("axis").map(|v| v.0.as_str()) {
            Some("x") => Some(v3(1.0, 0.0, 0.0)),
            Some("y") => Some(v3(0.0, 1.0, 0.0)),
            Some("z") => Some(v3(0.0, 0.0, 1.0)),
            Some(_) => self.arg_v3(l, &a, "axis")?.filter(|v| v.len() > 1e-6),
            None => None,
        };
        let secs = self.arg(l, &a, "secs")?.map(|s| s.clamp(0.05, motion::MAX_SECS));
        self.explode = Some(moves::Explode { by, axis, secs, once: a.once, line: l.no, file: l.file.clone() });
        Ok(())
    }

    /// `gear Z m W [bore=D] [spokes=N] [ring=RIM] [helix=DEG]`, `rack Z m W [base=H]`.
    pub(super) fn gear_prim(&mut self, l: &Line, name: &str, k: usize) -> Res<(Prim, usize)> {
        let first = l.toks[k - 1].clone();
        let usage = prim_usage(name);
        let rack = name == "rack";
        let mut o: HashMap<&'static str, f32> = HashMap::new();
        let mut i = k;
        let mut n = 0;
        while let Some(t) = l.toks.get(i).cloned() {
            if let Some((key, v)) = t.s.split_once('=') {
                let Some(key) = gear_key(key) else { break };
                let v = self.num_str(l, t.col, v.trim_matches('"'))?;
                o.insert(key, v);
            } else if is_keyword(&t.s) || n == 3 {
                break;
            } else {
                o.insert(["teeth", "module", "width"][n], self.num(l, &t)?);
                n += 1;
            }
            i += 1;
        }
        let (Some(&z), Some(&m)) = (o.get("teeth"), o.get("module")) else {
            return Err(self.err(l, &first, format!("{name} needs teeth, module and width"), usage));
        };
        let w = o.get("width").copied().unwrap_or(m * 8.0);
        let least = if rack { 1.0 } else { 6.0 };
        if !(least..=400.0).contains(&z.round()) {
            let hint = format!("{least} to 400 teeth; the size is module * teeth");
            return Err(self.err(l, &first, format!("{name} with {} teeth", fmt_num(z)), hint));
        }
        if !(m > 0.0 && w > 0.0 && m.is_finite() && w.is_finite()) {
            return Err(self.err(l, &first, format!("{name}: module and width must be > 0"), usage));
        }
        if m >= 0.1 {
            let r = fmt_num(m * z.round());
            self.warn(
                l,
                format!("{name}: module {} makes {r} m - values are metres (module 2 mm = 0.002)", fmt_num(m)),
            );
        }
        let teeth = z.round() as u32;
        let ring = o.get("ring").copied().filter(|_| !rack);
        let kind = if rack {
            Kind::Rack
        } else if ring.is_some() {
            Kind::Inner
        } else {
            Kind::Outer
        };
        let helix = o.get("helix").copied().unwrap_or(0.0);
        if helix.abs() > 45.0 {
            return Err(self.err(
                l,
                &first,
                format!("helix={} is too steep", fmt_num(helix)),
                "helix=-45..45, often 20",
            ));
        }
        if rack && helix != 0.0 {
            self.warn(l, "rack: helix= ignored, its teeth are straight");
        }
        let g = Gear { kind, teeth, module: m, width: w, helix: if rack { 0.0 } else { helix } };
        self.gear = Some(g);
        let item = |op, item| Shape2Item { op, item, at: [0.0, 0.0], rot: 0.0 };
        let mut items = Vec::new();
        if rack {
            let base = o.get("base").copied().unwrap_or(0.0).max(0.0);
            items.push(item(Op::Add, Item2::Poly(gear::rack(teeth, m as f64, base as f64))));
        } else if let Some(rim) = ring {
            let rim = if rim > 0.0 { rim } else { 2.0 * m };
            items.push(item(Op::Add, Item2::Circle { r: g.radius() + 1.25 * m + rim }));
            items.push(item(Op::Sub, Item2::Poly(g.outline())));
        } else {
            items.push(item(Op::Add, Item2::Poly(g.outline())));
            let r = o.get("bore").copied().unwrap_or(0.0) / 2.0;
            let most = g.radius() - 1.5 * m;
            if r > 0.0 && r >= most {
                let msg = format!("bore={} is bigger than the gear inside its teeth", fmt_num(r * 2.0));
                let hint = format!("bore is the diameter, less than {}", fmt_num(most * 2.0));
                return Err(self.err(l, &first, msg, hint));
            }
            if r > 0.0 {
                items.push(item(Op::Sub, Item2::Circle { r }));
            }
            if let Some(n) = o.get("spokes").copied() {
                if !(3.0..=24.0).contains(&n) {
                    return Err(self.err(
                        l,
                        &first,
                        format!("spokes={} does not work", fmt_num(n)),
                        "spokes=3..24, often 6",
                    ));
                }
                match g.pockets(n as u32, r) {
                    v if v.is_empty() => self.warn(l, "gear: no room for spokes=, it stays a full disc"),
                    v => items.extend(v.into_iter().map(|p| item(Op::Sub, Item2::Poly(p)))),
                }
            }
        }
        if g.helix == 0.0 {
            return Ok((Prim::Ext { shape: Shape2 { items }, h: w }, i));
        }
        let seg = (teeth as usize * 2).clamp(32, 160);
        let loops: Vec<Vec<[f32; 2]>> = items
            .iter()
            .map(|it| {
                let mut p = it.polygon(seg);
                if (signed_area(&p) > 0.0) != (it.op == Op::Add) {
                    p.reverse();
                }
                p
            })
            .collect();
        let raw = gear::twisted(&loops, w, gear::twist(&g));
        Ok((Prim::Mesh(MeshData(Arc::new(raw), None)), i))
    }
}
