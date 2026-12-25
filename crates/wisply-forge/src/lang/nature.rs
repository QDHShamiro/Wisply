//! The film statements: `water`, `river`, `waterfall`, `shot` and `lens`.

use super::*;
use crate::cine::{Clouds, EmitKind, Emitter, Fall, Fog, Fur, Lens, Ride, Shot, Travel, Water};
use std::collections::BTreeMap;

mod plants;

const WATER: &str = "water 20 30 at 0 0 0 wave=0.08 len=2 wind=30 color=#2a6f7a deep=#06232c foam=0.15";
const RIVER: &str = "river path=0,0,0,4,0,6,3,0,12 w=2.5 flow=1.2";
const FALL: &str = "waterfall 3 6 at 0 0 -4 rot=0 spray=1";
const SHOT: &str = "shot 1 secs=3 fade=0.5 out=0.5 (then its camera lines)";
const FOCUS: &str = "focus 0,1,0 blur=1 | focus 6 (the camera's focal length is fov= on its line)";

const MAX_WATER: usize = 8;
const MAX_SHOTS: usize = 64;
const MAX_POINTS: usize = 256;
const MAX_EMITTERS: usize = 16;
const MAX_TRAVELS: usize = 32;

const EMIT: &str = "emit smoke|fire|sparks|dust|snow|rain|leaves at 0 1 0 [r=0.2 n=300 h=2 size=0.1]";
const FOG: &str = "fog 0.04 height=4 base=0 color=#9fb0c0";
const CLOUDS: &str = "clouds cover=0.5 at=30 thick=8 size=20";
const RAYS: &str = "rays 1";
const TRAVEL: &str = "travel dragon path=0,3,0,8,4,0 secs=4 loop flap=1 (after the thing it moves)";
const RIDE: &str = "ride knight on dragon (after both)";
const FUR: &str = "fur dog len=0.03 droop=0.5 | feathers owl len=0.08 (after the thing they grow on)";

/// Words of a statement: the ones that stand alone and the `key=value` ones.
struct Words {
    pos: Vec<Tok>,
    keys: BTreeMap<&'static str, (String, u32)>,
}

impl Interp<'_> {
    pub(super) fn nature_stmt(&mut self, l: &Line, head: &str) -> Res<()> {
        match head {
            "water" => self.water_stmt(l),
            "river" => self.river_stmt(l),
            "waterfall" => self.fall_stmt(l),
            "shot" => self.shot_stmt(l),
            "emit" => self.emit_stmt(l),
            "fog" => self.fog_stmt(l),
            "clouds" => self.clouds_stmt(l),
            "rays" => self.rays_stmt(l),
            "travel" => self.travel_stmt(l),
            "ride" => self.ride_stmt(l),
            "fur" | "feathers" => self.fur_stmt(l),
            "plant" | "crag" => self.plant_stmt(l),
            _ => self.focus_stmt(l),
        }
    }

    /// `key=v` or `key v v v`: the numbers after a key belong to it.
    fn words_of(&mut self, l: &Line, keys: &[&'static str], usage: &str) -> Res<Words> {
        let mut w = Words { pos: Vec::new(), keys: BTreeMap::new() };
        let known = |s: &str| keys.iter().find(|k| k.eq_ignore_ascii_case(s)).copied();
        let mut i = 1;
        while let Some(t) = l.toks.get(i) {
            i += 1;
            let (key, mut value) = match t.s.split_once('=').filter(|(k, _)| !k.contains(['(', '"'])) {
                Some((k, v)) => match known(k) {
                    Some(k) => (k, v.trim_matches('"').to_string()),
                    None => {
                        let hint = match nearest(k, keys.iter().copied()) {
                            Some(n) => format!("did you mean {n}=?"),
                            None => usage.to_string(),
                        };
                        return Err(self.err(l, t, format!("{}: unknown option '{k}='", l.toks[0].s), hint));
                    }
                },
                None => match known(&t.s) {
                    Some(k) => (k, String::new()),
                    None => {
                        w.pos.push(t.clone());
                        continue;
                    }
                },
            };
            if value.is_empty() {
                while let Some(n) = l.toks.get(i) {
                    if n.s.contains('=') || known(&n.s).is_some() {
                        break;
                    }
                    if !value.is_empty() {
                        value.push(',');
                    }
                    value.push_str(n.s.trim_matches('"'));
                    i += 1;
                    if key != "at" && key != "path" {
                        break;
                    }
                }
            }
            if value.is_empty() {
                return Err(self.err(l, t, format!("{}: {key}= needs a value", l.toks[0].s), usage));
            }
            w.keys.insert(key, (value, t.col));
        }
        Ok(w)
    }

    /// A number inside `lo..=hi`; anything else is an error, never a silent clamp.
    fn within(&mut self, l: &Line, col: u32, what: &str, src: &str, lo: f32, hi: f32) -> Res<f32> {
        let n = self.num_str(l, col, src)?;
        if !(n >= lo && n <= hi) {
            let msg = format!("{what} {src} is out of range");
            return Err(Box::new(Diag::error(&l.file, l.no, col, msg, format!("{what} from {lo} to {hi}"))));
        }
        Ok(n)
    }

    fn opt(&mut self, l: &Line, w: &Words, key: &str, lo: f32, hi: f32) -> Res<Option<f32>> {
        match w.keys.get(key) {
            Some((v, col)) => self.within(l, *col, key, v, lo, hi).map(Some),
            None => Ok(None),
        }
    }

    fn list(&mut self, l: &Line, w: &Words, key: &str) -> Res<Vec<f32>> {
        let Some((v, col)) = w.keys.get(key) else { return Ok(Vec::new()) };
        let parts = split_top(v);
        if parts.len() > MAX_POINTS * 3 {
            let msg = format!("{key}= has more than {MAX_POINTS} points");
            return Err(Box::new(Diag::error(&l.file, l.no, *col, msg, "use fewer points")));
        }
        parts.iter().map(|p| self.within(l, *col, key, p.trim(), -1e4, 1e4)).collect()
    }

    /// `at x y z` in the space of the model (moved along in a def that is put somewhere).
    fn place(&mut self, l: &Line, w: &Words, usage: &str) -> Res<V3> {
        let n = self.list(l, w, "at")?;
        if n.len() != 3 && w.keys.contains_key("at") {
            return Err(self.err(l, &l.toks[0], "at needs three numbers", usage));
        }
        let p = if n.len() == 3 { v3(n[0], n[1], n[2]) } else { V3::ZERO };
        Ok(self.frame().apply(p))
    }

    fn colour(&mut self, l: &Line, w: &Words, key: &str, or: &str) -> Res<[f32; 3]> {
        let (v, col) = w.keys.get(key).map_or((or, 1), |(v, c)| (v.as_str(), *c));
        parse_color(v).ok_or_else(|| {
            let msg = format!("{key}={v} is no colour");
            Box::new(Diag::error(&l.file, l.no, col, msg, format!("{key}=#2a6f7a or a colour name")))
        })
    }

    /// The positional numbers of a statement, all of them needed.
    fn sizes<const N: usize>(&mut self, l: &Line, w: &Words, what: [&str; N], usage: &str) -> Res<[f32; N]> {
        if w.pos.len() != N {
            return Err(self.err(l, &l.toks[0], format!("{} needs {N} sizes", l.toks[0].s), usage));
        }
        let mut n = [0.0; N];
        for ((n, t), what) in n.iter_mut().zip(&w.pos).zip(what) {
            *n = self.within(l, t.col, what, &t.s, 0.01, 1000.0)?;
        }
        Ok(n)
    }

    /// The part that stands for a surface of water: in the export it is what the film shows at 0 s.
    fn water_part(&mut self, l: &Line, stem: &str, pos: Vec<V3>, tri: Vec<[u32; 3]>, mat: &str, c: [f32; 3]) -> String {
        let mut name = stem.to_string();
        let mut k = 1;
        while self.scene.parts.iter().any(|p| p.name == name) {
            k += 1;
            name = format!("{stem}_{k}");
        }
        let spec = MatSpec { base: MatBase::Preset { name: mat.into(), color: Some(c) }, ..Default::default() };
        let body = Body {
            op: Op::Add,
            prim: Prim::Mesh(crate::scene::MeshData(Arc::new(crate::mesh::Raw { pos, tri }), None)),
            copies: vec![Xf::IDENTITY],
            round: 0.0,
            bevel: 0.0,
            seg: None,
            taper: 1.0,
            subd: 0,
            mat: None,
            gear: None,
            line: l.no,
            file: l.file.clone(),
        };
        self.scene.parts.push(Part {
            name: name.clone(),
            parent: None,
            pivot: None,
            mat: spec,
            blend: 0.0,
            detail: Detail::Mid,
            bodies: vec![body],
            of: None,
            line: l.no,
            file: l.file.clone(),
        });
        name
    }

    fn water_room(&mut self, l: &Line) -> Res<()> {
        if self.scene.nature.water.len() + self.scene.nature.falls.len() >= MAX_WATER {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_WATER} waters"), "make one of them larger"));
        }
        Ok(())
    }

    /// The options pools and rivers share.
    fn water_look(&mut self, l: &Line, w: &Words) -> Res<Water> {
        let seed = self.scene.nature.water.len() as u32 + 1;
        Ok(Water {
            node: String::new(),
            center: V3::ZERO,
            size: [0.0; 2],
            path: Vec::new(),
            width: 0.0,
            wave: self.opt(l, w, "wave", 0.0, 5.0)?.unwrap_or(0.05),
            len: self.opt(l, w, "len", 0.1, 200.0)?.unwrap_or(1.8),
            wind: self.opt(l, w, "wind", -360.0, 360.0)?.unwrap_or(30.0),
            color: self.colour(l, w, "color", "#2f7480")?,
            deep: self.colour(l, w, "deep", "#08303a")?,
            foam: self.opt(l, w, "foam", 0.0, 10.0)?.unwrap_or(0.12),
            secs: self.opt(l, w, "secs", 0.5, 120.0)?.unwrap_or(0.0),
            flow: 0.0,
            seed: self.opt(l, w, "seed", 0.0, 1e6)?.map_or(seed, |s| s as u32),
        })
    }

    fn water_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["at", "wave", "len", "wind", "color", "deep", "foam", "secs", "seed"];
        let w = self.words_of(l, KEYS, WATER)?;
        let [x, z] = self.sizes(l, &w, ["width", "depth"], WATER)?;
        self.water_room(l)?;
        let mut water = self.water_look(l, &w)?;
        water.center = self.place(l, &w, WATER)?;
        water.size = [x, z];
        let (pos, tri) = crate::cine::water::pool_mesh(&water);
        water.node = self.water_part(l, "water", pos, tri, "water", water.color);
        self.scene.nature.water.push(water);
        Ok(())
    }

    fn river_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["path", "w", "flow", "wave", "len", "color", "deep", "foam", "secs", "seed"];
        let w = self.words_of(l, KEYS, RIVER)?;
        let n = self.list(l, &w, "path")?;
        if n.len() < 6 || n.len() % 3 != 0 || !w.pos.is_empty() {
            return Err(self.err(l, &l.toks[0], "river needs path=x,y,z of two or more points", RIVER));
        }
        self.water_room(l)?;
        let mut water = self.water_look(l, &w)?;
        let xf = self.frame();
        let points: Vec<V3> = n.chunks_exact(3).map(|p| xf.apply(v3(p[0], p[1], p[2]))).collect();
        let length: f32 = points.windows(2).map(|s| (s[1] - s[0]).len()).sum();
        if !(0.1..=2000.0).contains(&length) {
            return Err(self.err(l, &l.toks[0], "river path is too short or longer than 2000 m", RIVER));
        }
        water.path = crate::cine::water::smooth_path(&points);
        water.width = self.opt(l, &w, "w", 0.1, 200.0)?.unwrap_or(2.0);
        water.flow = self.opt(l, &w, "flow", -20.0, 20.0)?.unwrap_or(1.0);
        water.center = points[0];
        let (pos, tri) = crate::cine::water::river_mesh(&water);
        water.node = self.water_part(l, "river", pos, tri, "water", water.color);
        self.scene.nature.water.push(water);
        Ok(())
    }

    fn fall_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["at", "rot", "spray", "seed"];
        let w = self.words_of(l, KEYS, FALL)?;
        let [width, height] = self.sizes(l, &w, ["width", "height"], FALL)?;
        self.water_room(l)?;
        let seed = self.scene.nature.falls.len() as u32 + 1;
        let fall = Fall {
            node: String::new(),
            foot: self.place(l, &w, FALL)?,
            w: width,
            h: height,
            rot: self.opt(l, &w, "rot", -360.0, 360.0)?.unwrap_or(0.0),
            throw: (height * 0.12).min(1.5),
            spray: self.opt(l, &w, "spray", 0.0, 3.0)?.unwrap_or(1.0),
            seed: self.opt(l, &w, "seed", 0.0, 1e6)?.map_or(seed, |s| s as u32),
        };
        let (pos, tri) = crate::cine::water::fall_mesh(&fall);
        let mut fall = fall;
        fall.node = self.water_part(l, "waterfall", pos, tri, "water", [0.72, 0.84, 0.86]);
        self.scene.nature.falls.push(fall);
        Ok(())
    }

    fn shot_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["secs", "fade", "out"];
        let w = self.words_of(l, KEYS, SHOT)?;
        if self.scene.nature.shots.len() >= MAX_SHOTS {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_SHOTS} shots"), "use fewer, longer shots"));
        }
        let name = match w.pos.as_slice() {
            [] => (self.scene.nature.shots.len() + 1).to_string(),
            [t] => t.s.trim_matches('"').to_string(),
            [_, t, ..] => return Err(self.err(l, t, "shot takes one name", SHOT)),
        };
        let secs = self.opt(l, &w, "secs", 0.1, 120.0)?;
        let shot = Shot {
            name,
            secs: secs.unwrap_or(3.0),
            open: secs.is_none(),
            fade: self.opt(l, &w, "fade", 0.0, 10.0)?.unwrap_or(0.0),
            out: self.opt(l, &w, "out", 0.0, 10.0)?.unwrap_or(0.0),
            cam_from: self.scene.motion.cams.len(),
            move_from: self.scene.motion.moves.len(),
        };
        self.scene.nature.shots.push(shot);
        Ok(())
    }

    /// What the film camera is sharp on: a point, or a distance in metres.
    fn focus_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["blur"];
        let w = self.words_of(l, KEYS, FOCUS)?;
        // `0,1,0` and `0 1 0` are the same three numbers
        let words: Vec<&str> = w.pos.iter().map(|t| t.s.trim_end_matches(',')).collect();
        let joined = words.join(",");
        let parts = split_top(&joined);
        let col = w.pos.first().map_or(1, |t| t.col);
        let n = parts.iter().map(|p| self.within(l, col, "focus", p.trim(), -1e4, 1e4)).collect::<Res<Vec<f32>>>()?;
        let (at, dist) = match n.as_slice() {
            [d] if *d > 0.0 => (None, *d),
            [x, y, z] => (Some(self.frame().apply(v3(*x, *y, *z))), 0.0),
            _ => return Err(self.err(l, &l.toks[0], "focus needs a point or a distance", FOCUS)),
        };
        let shot = self.scene.nature.shots.len().saturating_sub(1);
        let blur = self.opt(l, &w, "blur", 0.0, 4.0)?.unwrap_or(1.0);
        self.scene.nature.lens.retain(|x| x.shot != shot);
        self.scene.nature.lens.push(Lens { shot, at, dist, blur });
        Ok(())
    }

    fn emit_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["at", "r", "n", "h", "size", "seed"];
        // kind, radius, number, height, size
        const KINDS: [(&str, EmitKind, f32, f32, f32, f32); 7] = [
            ("smoke", EmitKind::Smoke, 0.15, 220.0, 2.0, 0.12),
            ("fire", EmitKind::Fire, 0.18, 260.0, 0.8, 0.12),
            ("sparks", EmitKind::Sparks, 0.05, 120.0, 1.0, 0.004),
            ("dust", EmitKind::Dust, 2.0, 400.0, 2.5, 0.006),
            ("snow", EmitKind::Snow, 4.0, 2000.0, 4.0, 0.012),
            ("rain", EmitKind::Rain, 4.0, 2500.0, 5.0, 0.0025),
            ("leaves", EmitKind::Leaves, 2.0, 90.0, 3.0, 0.045),
        ];
        let w = self.words_of(l, KEYS, EMIT)?;
        let [t] = w.pos.as_slice() else { return Err(self.err(l, &l.toks[0], "emit needs one kind", EMIT)) };
        let Some(&(_, kind, r, n, h, size)) = KINDS.iter().find(|k| k.0 == t.s) else {
            let hint = match nearest(&t.s, KINDS.iter().map(|k| k.0)) {
                Some(n) => format!("did you mean {n}?"),
                None => EMIT.into(),
            };
            return Err(self.err(l, t, format!("unknown particles '{}'", t.s), hint));
        };
        if self.scene.nature.emit.len() >= MAX_EMITTERS {
            return Err(self.err(
                l,
                &l.toks[0],
                format!("more than {MAX_EMITTERS} emitters"),
                "use fewer, larger ones",
            ));
        }
        let seed = self.scene.nature.emit.len() as u32 + 1;
        let e = Emitter {
            kind,
            at: self.place(l, &w, EMIT)?,
            r: self.opt(l, &w, "r", 0.0, 200.0)?.unwrap_or(r),
            n: self.opt(l, &w, "n", 1.0, crate::cine::particles::MAX_PER as f32)?.unwrap_or(n) as usize,
            h: self.opt(l, &w, "h", 0.05, 200.0)?.unwrap_or(h),
            size: self.opt(l, &w, "size", 0.001, 5.0)?.unwrap_or(size),
            seed: self.opt(l, &w, "seed", 0.0, 1e6)?.map_or(seed, |s| s as u32),
        };
        self.scene.nature.emit.push(e);
        Ok(())
    }

    fn fog_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["density", "height", "base", "color"];
        let w = self.words_of(l, KEYS, FOG)?;
        let density = match w.pos.as_slice() {
            [] => self.opt(l, &w, "density", 0.0, 3.0)?.unwrap_or(0.04),
            [t] => self.within(l, t.col, "density", &t.s, 0.0, 3.0)?,
            [_, t, ..] => return Err(self.err(l, t, "fog takes one density", FOG)),
        };
        let color = if w.keys.contains_key("color") { Some(self.colour(l, &w, "color", "")?) } else { None };
        self.scene.nature.fog = Some(Fog {
            density,
            height: self.opt(l, &w, "height", 0.1, 1000.0)?.unwrap_or(4.0),
            base: self.opt(l, &w, "base", -1000.0, 1000.0)?.unwrap_or(0.0),
            color,
        });
        Ok(())
    }

    fn clouds_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["cover", "at", "thick", "size", "seed"];
        let w = self.words_of(l, KEYS, CLOUDS)?;
        if !w.pos.is_empty() {
            return Err(self.err(l, &l.toks[0], "clouds takes only key=value words", CLOUDS));
        }
        self.scene.nature.clouds = Some(Clouds {
            cover: self.opt(l, &w, "cover", 0.0, 1.0)?.unwrap_or(0.5),
            at: self.opt(l, &w, "at", -1000.0, 5000.0)?.unwrap_or(30.0),
            thick: self.opt(l, &w, "thick", 0.5, 1000.0)?.unwrap_or(8.0),
            size: self.opt(l, &w, "size", 1.0, 2000.0)?.unwrap_or(18.0),
            seed: self.opt(l, &w, "seed", 0.0, 1e6)?.map_or(1, |s| s as u32),
        });
        Ok(())
    }

    fn rays_stmt(&mut self, l: &Line) -> Res<()> {
        let w = self.words_of(l, &[], RAYS)?;
        self.scene.nature.rays = match w.pos.as_slice() {
            [] => 1.0,
            [t] => self.within(l, t.col, "strength", &t.s, 0.0, 5.0)?,
            [_, t, ..] => return Err(self.err(l, t, "rays takes one strength", RAYS)),
        };
        Ok(())
    }

    /// The name of something that is already there (itself or one of its copies).
    fn known_thing(&mut self, l: &Line, t: &Tok, usage: &str) -> Res<String> {
        let name = t.s.trim_matches('"').to_string();
        let s = &self.scene;
        let mut all = s.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>();
        all.extend(s.humans.iter().map(|h| h.name.as_str()));
        all.extend(s.creatures.iter().map(|c| c.name.as_str()));
        let prefix = format!("{name}_");
        if all.iter().any(|n| *n == name || n.starts_with(&prefix)) {
            return Ok(name);
        }
        let hint = match nearest(&name, all.iter().copied()) {
            Some(n) => format!("did you mean {n}?"),
            None => usage.to_string(),
        };
        Err(self.err(l, t, format!("nothing is named '{name}' up to here"), hint))
    }

    fn travel_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["path", "secs", "flap"];
        let mut w = self.words_of(l, KEYS, TRAVEL)?;
        let looped = w.pos.iter().any(|t| t.s == "loop");
        w.pos.retain(|t| t.s != "loop");
        let [t] = w.pos.as_slice() else { return Err(self.err(l, &l.toks[0], "travel needs one name", TRAVEL)) };
        let name = self.known_thing(l, t, TRAVEL)?;
        let n = self.list(l, &w, "path")?;
        if !n.is_empty() && (n.len() < 6 || n.len() % 3 != 0) {
            return Err(self.err(l, &l.toks[0], "travel path=x,y,z of two or more points", TRAVEL));
        }
        if self.scene.nature.travel.len() >= MAX_TRAVELS {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_TRAVELS} travels"), "move fewer things"));
        }
        let xf = self.frame();
        let path = n.chunks_exact(3).map(|p| xf.apply(v3(p[0], p[1], p[2]))).collect();
        let secs = self.opt(l, &w, "secs", 0.1, 120.0)?;
        let flap = self.opt(l, &w, "flap", 0.0, 10.0)?.unwrap_or(0.0);
        self.scene.nature.travel.push(Travel { name, path, secs, looped, flap });
        Ok(())
    }

    fn ride_stmt(&mut self, l: &Line) -> Res<()> {
        let w = self.words_of(l, &[], RIDE)?;
        let [a, on, b] = w.pos.as_slice() else { return Err(self.err(l, &l.toks[0], "ride A on B", RIDE)) };
        if on.s != "on" {
            return Err(self.err(l, on, "ride A on B", RIDE));
        }
        let rider = self.known_thing(l, a, RIDE)?;
        let mount = self.known_thing(l, b, RIDE)?;
        if rider == mount || self.scene.nature.rides.len() >= MAX_TRAVELS {
            return Err(self.err(l, b, "nothing can ride itself, and no more than 32 rides", RIDE));
        }
        self.scene.nature.rides.push(Ride { rider, mount, line: l.no });
        Ok(())
    }

    fn fur_stmt(&mut self, l: &Line) -> Res<()> {
        const KEYS: &[&str] = &["len", "n", "droop", "seed"];
        let w = self.words_of(l, KEYS, FUR)?;
        let [t] = w.pos.as_slice() else { return Err(self.err(l, &l.toks[0], "fur needs one name", FUR)) };
        let target = self.known_thing(l, t, FUR)?;
        if self.scene.nature.furs.len() >= MAX_TRAVELS {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_TRAVELS} coats"), "cover fewer things"));
        }
        let feathers = l.toks[0].s == "feathers";
        let fur = Fur {
            target,
            len: self.opt(l, &w, "len", 0.002, 1.0)?.unwrap_or(if feathers { 0.09 } else { 0.035 }),
            n: self.opt(l, &w, "n", 1.0, crate::cine::fur::MAX_STRANDS as f32)?.map(|n| n as u32),
            droop: self.opt(l, &w, "droop", 0.0, 1.0)?.unwrap_or(if feathers { 0.9 } else { 0.5 }),
            feathers,
            seed: self.opt(l, &w, "seed", 0.0, 1e6)?.map_or(1, |s| s as u32),
            line: l.no,
        };
        self.scene.nature.furs.push(fur);
        Ok(())
    }
}
