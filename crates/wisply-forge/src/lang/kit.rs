//! Level-building statements: `room` with `door` / `window` / `opening`, and `scatter`.
//! A room becomes ordinary parts (floor, one per wall, optional ceiling and trim) made of exact
//! boxes, so every opening is exactly as wide and high as written.

use super::*;

pub(super) mod building;
mod fill;
mod house;
mod roof;
mod stairs;

pub(super) use fill::own_windows;
use house::House;

#[derive(Clone, Debug)]
pub(super) struct Opening {
    side: usize,
    w: f32,
    h: f32,
    at: f32,
    sill: f32,
    line: Line,
    /// frame and leaf material, if the opening is to be filled
    fill: Option<(String, String)>,
    door: bool,
}

#[derive(Clone, Debug)]
pub(super) struct RoomSpec {
    name: String,
    w: f32,
    d: f32,
    h: f32,
    t: f32,
    floor: f32,
    ceiling: bool,
    trim: f32,
    wall_mat: String,
    floor_mat: String,
    line: Line,
    open: Vec<Opening>,
    house: House,
    /// how deep in def calls the `room` line was
    depth: u32,
}

const SIDES: [&str; 4] = ["n", "s", "e", "w"];

/// Split `a b key=value` tokens after `from` into numbers/words and options.
fn split_opts(l: &Line, from: usize) -> (Vec<Tok>, HashMap<String, (String, Tok)>) {
    let (mut pos, mut opts) = (Vec::new(), HashMap::new());
    for t in l.toks.iter().skip(from) {
        match t.s.split_once('=') {
            Some((k, v)) => {
                opts.insert(k.to_ascii_lowercase(), (v.trim_matches('"').to_string(), t.clone()));
            }
            None => pos.push(t.clone()),
        }
    }
    (pos, opts)
}

pub(super) fn f(v: f32) -> String {
    let s = format!("{v:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

impl Interp<'_> {
    fn opt_num(&mut self, l: &Line, o: &HashMap<String, (String, Tok)>, k: &str, def: f32) -> Res<f32> {
        match o.get(k) {
            Some((v, t)) => self.num_str(l, t.col, v),
            None => Ok(def),
        }
    }

    /// `room [name] w d h [thick=0.15] [floor=0.1] [wall=MAT] [floormat=MAT] [ceiling] [trim=0.1]`
    pub(super) fn room_stmt(&mut self, l: &Line) -> Res<()> {
        self.flush_room();
        let usage = "room kitchen 6 4 2.8 wall=plaster floormat=tiles_white trim=0.1 (inner w d h in metres)";
        let (mut pos, o) = split_opts(l, 1);
        let name = match pos.first() {
            Some(t) if t.s.parse::<f32>().is_err() && !self.scopes.iter().any(|s| s.contains_key(&t.s)) => {
                pos.remove(0).s
            }
            _ => "room".into(),
        };
        let ceiling = pos.iter().any(|t| t.s.eq_ignore_ascii_case("ceiling"));
        pos.retain(|t| !t.s.eq_ignore_ascii_case("ceiling"));
        if pos.len() != 3 {
            return Err(self.err(l, &l.toks[0], "room needs width depth height", usage));
        }
        let mut v = [0.0; 3];
        for (i, t) in pos.iter().enumerate() {
            v[i] = self.num(l, t)?;
            if !(0.3..=200.0).contains(&v[i]) {
                return Err(self.err(l, t, format!("room size {} is not usable (0.3..200 m)", v[i]), usage));
            }
        }
        let t = self.opt_num(l, &o, "thick", 0.15)?.clamp(0.02, 2.0);
        let floor = self.opt_num(l, &o, "floor", 0.1)?.clamp(0.0, 2.0);
        let trim = self.opt_num(l, &o, "trim", 0.0)?.clamp(0.0, 0.5);
        let mat = |k: &str, d: &str| o.get(k).map(|(v, _)| v.clone()).unwrap_or(d.into());
        self.room = Some(RoomSpec {
            name,
            w: v[0],
            d: v[1],
            h: v[2],
            t,
            floor,
            ceiling,
            trim,
            wall_mat: mat("wall", "plaster"),
            floor_mat: mat("floormat", "oak"),
            line: l.clone(),
            open: Vec::new(),
            house: House::default(),
            depth: self.depth,
        });
        // bodies need a new `part` after a room
        self.cur = None;
        Ok(())
    }

    /// `door n 0.9 2.1 [at=0]`, `window e 1.2 1.0 [at=] [sill=0.9]`, `opening w 2 2.4`
    pub(super) fn opening_stmt(&mut self, l: &Line, kind: &str) -> Res<()> {
        let usage = match kind {
            "door" => "door n 0.9 2.1 at=1.2 fill (side n s e w, width, height; at = offset from the wall centre)",
            "window" => "window e 1.2 1.0 sill=0.9 rep 3 (side, width, height; sill = height above the floor)",
            _ => "opening w 2 2.4 (side, width, height)",
        };
        if self.room.is_none() {
            return Err(self.err(l, &l.toks[0], format!("{kind} needs a room line above it"), "room 6 4 2.8"));
        }
        let (pos, o) = split_opts(l, 1);
        let grid = fill::grid(&pos).map_err(|t| self.err(l, &t, "rep needs a count 1..100", usage))?;
        let pos = grid.rest;
        let side = pos.first().map(|t| t.s.to_ascii_lowercase()).unwrap_or_default();
        let Some(side) = SIDES.iter().position(|s| side.starts_with(s) && !side.is_empty()) else {
            return Err(self.err(l, pos.first().unwrap_or(&l.toks[0]), "which wall? n s e w", usage));
        };
        if pos.len() != 3 {
            return Err(self.err(l, &l.toks[0], format!("{kind} needs side width height"), usage));
        }
        let (w, h) = (self.num(l, &pos[1])?, self.num(l, &pos[2])?);
        let at = self.opt_num(l, &o, "at", 0.0)?;
        let sill = self.opt_num(l, &o, "sill", if kind == "window" { 0.9 } else { 0.0 })?;
        if w <= 0.0 || h <= 0.0 || sill < 0.0 {
            return Err(self.err(l, &pos[1], "width and height must be above 0", usage));
        }
        let spacing = match &grid.spacing {
            Some(t) => Some(self.num(l, t)?),
            None => None,
        };
        let mat = |k: &str, d: &str| o.get(k).map_or_else(|| d.into(), |(v, _)| v.clone());
        // a window has a frame and glass, except when the file builds its own
        let own = kind != "window" || self.own_windows;
        let filled = !own || grid.fill || o.contains_key("frame") || o.contains_key("leaf");
        let fill = filled.then(|| (mat("frame", "#f4f3ee"), mat("leaf", "oak")));
        if let Some(r) = self.room.as_mut() {
            // without a spacing the row spreads evenly over the wall
            let wall = if side < 2 { r.w } else { r.d };
            let step = spacing.unwrap_or(wall / grid.count as f32);
            for i in 0..grid.count {
                let at = at + (i as f32 - (grid.count - 1) as f32 / 2.0) * step;
                if r.open.len() < 400 {
                    let (line, fill) = (l.clone(), fill.clone());
                    r.open.push(Opening { side, w, h, at, sill, line, fill, door: kind == "door" });
                }
            }
        }
        Ok(())
    }

    /// A room begun inside a def is built there, so the call's `at` and `rot` move it.
    pub(super) fn flush_own_room(&mut self) {
        if self.room.as_ref().is_some_and(|r| r.depth >= self.depth) {
            self.flush_room();
        }
    }

    /// Turn the pending room into parts.
    pub(super) fn flush_room(&mut self) {
        let Some(r) = self.room.take() else { return };
        let mut src = String::new();
        let (w, d, h, t) = (r.w, r.d, r.h, r.t);
        let n = &r.storey_name();
        let mut fills = fill::Fills::default();
        if !r.upper_floor(&mut src) && r.floor > 0.0 {
            src += &format!(
                "part {n}_floor mat={}\n  box {} {} {} at 0 {} 0\n",
                r.floor_mat,
                f(w + 2.0 * t),
                f(r.floor),
                f(d + 2.0 * t),
                f(-r.floor / 2.0)
            );
        }
        let mut trim = String::new();
        for side in 0..4 {
            // along-wall half length (outer, N/S cover the corners) and the inner half length
            let ns = side < 2;
            let (half, inner) = if ns { (w / 2.0 + t, w / 2.0) } else { (d / 2.0, d / 2.0) };
            let mut ops: Vec<&Opening> = r.open.iter().filter(|o| o.side == side).collect();
            ops.sort_by(|a, b| a.at.total_cmp(&b.at));
            let mut cuts: Vec<(f32, f32, f32, f32)> = Vec::new(); // (u0, u1, y0, y1) of holes
            for o in &ops {
                let (u0, u1) = (o.at - o.w / 2.0, o.at + o.w / 2.0);
                let bad = if u0 < -inner - 1e-4 || u1 > inner + 1e-4 {
                    Some(format!("opening reaches past the wall (wall is {} m wide inside)", f(2.0 * inner)))
                } else if o.sill + o.h > h + 1e-4 {
                    Some(format!("opening top {} m is above the wall ({} m)", f(o.sill + o.h), f(h)))
                } else if cuts.last().is_some_and(|c| c.1 > u0 + 1e-4) {
                    Some("openings on this wall overlap".to_string())
                } else {
                    None
                };
                if let Some(msg) = bad {
                    let hint = format!("keep |at| + width/2 <= {} and sill + height <= {}", f(inner), f(h));
                    self.diags.push(Diag::error(&o.line.file, o.line.no, 1, msg, hint));
                    continue;
                }
                cuts.push((u0, u1, o.sill, o.sill + o.h));
                let mid = if ns { d / 2.0 + t / 2.0 } else { w / 2.0 + t / 2.0 };
                let out = if side == 0 || side == 3 { -1.0 } else { 1.0 };
                fills.add(o, ns, out * mid, t, out);
            }
            // pieces along u: (u0, u1, y0, y1)
            let mut pieces = Vec::new();
            let mut u = -half;
            for c in &cuts {
                pieces.push((u, c.0, 0.0, h));
                if c.2 > 1e-4 {
                    pieces.push((c.0, c.1, 0.0, c.2));
                }
                if c.3 < h - 1e-4 {
                    pieces.push((c.0, c.1, c.3, h));
                }
                u = c.1;
            }
            pieces.push((u, half, 0.0, h));
            let off = if ns { d / 2.0 + t / 2.0 } else { w / 2.0 + t / 2.0 };
            let sign = if side % 2 == 0 { -1.0 } else { 1.0 };
            let sign = if ns { sign } else { -sign }; // n = -z, s = +z, e = +x, w = -x
            // walls keep sharp, exact edges (a 0.5 mm bevel instead of the automatic 3 mm one)
            src += &format!("part {n}_wall_{} mat={}\n", SIDES[side], r.wall_mat);
            for (u0, u1, y0, y1) in pieces.into_iter().filter(|p| p.1 - p.0 > 1e-4 && p.3 - p.2 > 1e-4) {
                let (cu, lu, cy, ly) = ((u0 + u1) / 2.0, u1 - u0, (y0 + y1) / 2.0, y1 - y0);
                src += &if ns {
                    format!(
                        "  box {} {} {} at {} {} {} bevel 0.0005\n",
                        f(lu),
                        f(ly),
                        f(t),
                        f(cu),
                        f(cy),
                        f(sign * off)
                    )
                } else {
                    format!(
                        "  box {} {} {} at {} {} {} bevel 0.0005\n",
                        f(t),
                        f(ly),
                        f(lu),
                        f(sign * off),
                        f(cy),
                        f(cu)
                    )
                };
            }
            if r.trim > 0.0 {
                // skirting board on the inner face, broken where an opening reaches the floor
                let mut u = -inner;
                let doors: Vec<_> = cuts.iter().filter(|c| c.2 < 1e-3).collect();
                let td = 0.015;
                let face = sign * (off - t / 2.0 - td / 2.0);
                for e in doors.iter().map(|c| (c.0, c.1)).chain(std::iter::once((inner, inner))) {
                    if e.0 - u > 1e-3 {
                        let (cu, lu) = ((u + e.0) / 2.0, e.0 - u);
                        trim += &if ns {
                            format!(
                                "  box {} {} {} at {} {} {} bevel 0.0005\n",
                                f(lu),
                                f(r.trim),
                                f(td),
                                f(cu),
                                f(r.trim / 2.0),
                                f(face)
                            )
                        } else {
                            format!(
                                "  box {} {} {} at {} {} {} bevel 0.0005\n",
                                f(td),
                                f(r.trim),
                                f(lu),
                                f(face),
                                f(r.trim / 2.0),
                                f(cu)
                            )
                        };
                    }
                    u = e.1;
                }
            }
        }
        r.ceiling_source(&mut src);
        if !trim.is_empty() {
            src += &format!("part {n}_trim mat=#f2f0ea\n{trim}");
        }
        fills.source(n, &mut src);
        r.fittings(&mut src, &mut self.diags);
        self.build_room(&r, &src);
    }

    /// `scatter NAME n on PART [top] [spacing=0.1] [scale=0.8..1.2] [rot=y|any|none] [align] [seed=1]`:
    /// n copies of `def NAME` on the surface of an earlier part (dart throwing, no two closer
    /// than `spacing`).
    pub(super) fn scatter_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "scatter pebble 40 on ground top spacing=0.1 scale=0.8..1.2 rot=y";
        let (pos, o) = split_opts(l, 1);
        let words: Vec<String> = pos.iter().map(|t| t.s.to_ascii_lowercase()).collect();
        if pos.len() < 4 || words[2] != "on" {
            return Err(self.err(l, &l.toks[0], "scatter needs NAME count on PART", usage));
        }
        let Some(def) = self.defs.get(&pos[0].s).cloned() else {
            let hint = match crate::diag::nearest(&pos[0].s, self.defs.keys().map(|s| s.as_str())) {
                Some(n) => format!("did you mean {n}? (scatter copies a def)"),
                None => "write `def pebble ... end` above and scatter pebble 40 on ground".into(),
            };
            return Err(self.err(l, &pos[0], format!("no def named '{}'", pos[0].s), hint));
        };
        let count = self.copies(l, &pos[1], "scatter")? as usize;
        let Some(pi) = self.scene.parts.iter().position(|p| p.name == pos[3].s) else {
            let names: Vec<&str> = self.scene.parts.iter().map(|p| p.name.as_str()).collect();
            let hint = match crate::diag::nearest(&pos[3].s, names.iter().copied()) {
                Some(n) => format!("did you mean {n}?"),
                None => "scatter on a part written above this line".into(),
            };
            return Err(self.err(l, &pos[3], format!("no part named '{}'", pos[3].s), hint));
        };
        if def.params.len() > def.defaults.iter().filter(|d| d.is_some()).count() {
            return Err(self.err(l, &pos[0], "scatter needs a def without parameters (or with defaults)", usage));
        }
        let top = words.iter().any(|w| w == "top");
        let align = words.iter().any(|w| w == "align") || o.get("align").is_some_and(|v| v.0 == "normal");
        let spacing = self.opt_num(l, &o, "spacing", 0.0)?.max(0.0);
        let (s0, s1) = match o.get("scale") {
            Some((v, t)) => {
                let (a, b) = v.split_once("..").unwrap_or((v, v));
                (self.num_str(l, t.col, a)?, self.num_str(l, t.col, b)?)
            }
            None => (1.0, 1.0),
        };
        let rot = o.get("rot").map(|v| v.0.to_ascii_lowercase()).unwrap_or("y".into());
        let seed =
            self.opt_num(l, &o, "seed", 1.0)? as u64 ^ (self.scene.seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        // the target's surface
        let (groups, _) = crate::pipeline::mesh_part_groups(&self.scene.parts[pi], 0.01);
        let mut tris: Vec<(V3, V3, V3, V3, f32)> = Vec::new();
        for (_, raw, _) in &groups {
            for t in &raw.tri {
                let (a, b, c) = (raw.pos[t[0] as usize], raw.pos[t[1] as usize], raw.pos[t[2] as usize]);
                let n = (b - a).cross(c - a);
                let area = n.len() / 2.0;
                if area < 1e-12 {
                    continue;
                }
                let n = n * (0.5 / area);
                if top && n.y < 0.5 {
                    continue;
                }
                tris.push((a, b, c, n, area));
            }
        }
        if tris.is_empty() {
            return Err(self.err(
                l,
                &pos[3],
                "the part has no surface to scatter on",
                "drop `top` or pick another part",
            ));
        }
        let total: f32 = tris.iter().map(|t| t.4).sum();
        let mut rng = seed | 1;
        let mut rnd = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut pts: Vec<(V3, V3)> = Vec::new();
        for _ in 0..count * 40 {
            if pts.len() == count {
                break;
            }
            let mut x = rnd() * total;
            let tri = tris.iter().find(|t| {
                x -= t.4;
                x <= 0.0
            });
            let &(a, b, c, n, _) = tri.unwrap_or(&tris[tris.len() - 1]);
            let (mut u, mut v) = (rnd(), rnd());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let p = a + (b - a) * u + (c - a) * v;
            if spacing > 0.0 && pts.iter().any(|q| (q.0 - p).len() < spacing) {
                continue;
            }
            pts.push((p, n));
        }
        if pts.len() < count {
            self.warn(
                l,
                format!("scatter placed {} of {count} (spacing {} is too wide for the surface)", pts.len(), f(spacing)),
            );
        }
        let copies: Vec<Xf> = pts
            .into_iter()
            .map(|(p, n)| {
                let s = s0 + (s1 - s0) * rnd();
                let mut x = Xf::scale(V3::splat(s));
                x = match rot.as_str() {
                    "none" | "0" => x,
                    "any" => Xf::rot_xyz(v3(rnd() * 360.0, rnd() * 360.0, rnd() * 360.0)).then(&x),
                    _ => Xf::rot_y(rnd() * 360.0).then(&x),
                };
                if align {
                    x = align_up(n).then(&x);
                }
                Xf::translate(p).then(&x)
            })
            .collect();
        // run the def once per point, like a call with a list of transforms
        let mut scope = HashMap::new();
        for (p, dv) in def.params.iter().zip(&def.defaults) {
            scope.insert(p.clone(), dv.unwrap_or(0.0));
        }
        self.scopes.push(scope);
        self.frames.push(Frame { copies: copies.clone(), mat: None });
        self.depth += 1;
        let before_outer = self.part_outer.clone();
        self.part_outer = cross(&before_outer, &copies);
        let cur_before = self.cur;
        self.run(&def.lines);
        if self.cur == cur_before {
            self.part_outer = before_outer;
        }
        self.depth -= 1;
        self.frames.pop();
        self.scopes.pop();
        Ok(())
    }
}

/// Rotation that turns +Y onto `n`.
fn align_up(n: V3) -> Xf {
    let y = v3(0.0, 1.0, 0.0);
    let c = y.dot(n).clamp(-1.0, 1.0);
    if c > 0.9999 {
        return Xf::IDENTITY;
    }
    if c < -0.9999 {
        return Xf::rot_x(180.0);
    }
    let k = y.cross(n).norm();
    let a = c.acos();
    let (s, cc) = (a.sin(), a.cos());
    let t = 1.0 - cc;
    Xf {
        m: [
            [t * k.x * k.x + cc, t * k.x * k.y - s * k.z, t * k.x * k.z + s * k.y],
            [t * k.x * k.y + s * k.z, t * k.y * k.y + cc, t * k.y * k.z - s * k.x],
            [t * k.x * k.z - s * k.y, t * k.y * k.z + s * k.x, t * k.z * k.z + cc],
        ],
        t: V3::ZERO,
    }
}
