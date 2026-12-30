//! City kit: `road` along points, `terrain` with level `pad`s, and `on terrain` to stand things
//! on the ground. Roads and terrain become parts when the file ends, once all of them are known.

mod flat;
mod ground;
mod road;
mod street;

use super::{Interp, Line, Res, Tok};
use crate::diag::Diag;
use ground::{Flat, Heights, MAX_CELLS, Terrain};
use road::Road;
use std::path::Path;
use std::sync::Arc;

const MAX_ROADS: usize = 100;
const MAX_POINTS: usize = 400;
const MAX_PADS: usize = 500;
/// Longest side of a height map.
const MAX_MAP: u32 = 2048;

#[derive(Default)]
pub(super) struct City {
    roads: Vec<Road>,
    terrain: Option<(Terrain, Line)>,
    pads: Vec<Flat>,
    road_line: Option<Line>,
    pub(super) built: super::kit::building::Built,
}

impl City {
    /// Everything that wants level ground: the roads first, pads win over them.
    fn flats(&self) -> Vec<Flat> {
        let strips = self.roads.iter().flat_map(|r| {
            r.pts.windows(2).map(|s| Flat::Strip {
                a: [s[0][0] as f32, s[0][1] as f32],
                b: [s[1][0] as f32, s[1][1] as f32],
                half: r.outer_half() as f32,
            })
        });
        strips.chain(self.pads.iter().cloned()).collect()
    }
}

/// `at 3 0 4 on terrain`: the line asks to stand on the ground.
pub(super) fn on_terrain_at(toks: &[Tok]) -> Option<usize> {
    toks.windows(2).position(|w| w[0].s.eq_ignore_ascii_case("on") && w[1].s.eq_ignore_ascii_case("terrain"))
}

impl Interp<'_> {
    pub(super) fn city_stmt(&mut self, l: &Line, kind: &str) -> Res<()> {
        self.scene.world = true;
        match kind {
            "road" => self.road_stmt(l),
            "terrain" => self.terrain_stmt(l),
            _ => self.pad_stmt(l),
        }
    }

    /// Numbers and `key=value` options of a city line.
    fn city_args(&mut self, l: &Line, keys: &[&str], usage: &str) -> Res<(Vec<f32>, Vec<(String, String, u32)>)> {
        let (mut nums, mut opts) = (Vec::new(), Vec::new());
        for t in l.toks.iter().skip(1) {
            match t.s.split_once('=') {
                Some((k, v)) => {
                    let k = k.to_ascii_lowercase();
                    if !keys.contains(&k.as_str()) {
                        return Err(self.err(l, t, format!("unknown option '{k}'"), usage));
                    }
                    opts.push((k, v.trim_matches('"').to_string(), t.col));
                }
                None => {
                    let v = self.num(l, t)?;
                    if !(-10_000.0..=10_000.0).contains(&v) {
                        return Err(self.err(l, t, format!("{} is out of range (10 km)", t.s), usage));
                    }
                    nums.push(v);
                }
            }
        }
        Ok((nums, opts))
    }

    fn city_num(&mut self, l: &Line, o: &[(String, String, u32)], k: &str, def: f32, ok: (f32, f32)) -> Res<f32> {
        let Some((_, v, col)) = o.iter().find(|o| o.0 == k) else { return Ok(def) };
        let got = self.num_str(l, *col, v)?;
        if !(ok.0..=ok.1).contains(&got) {
            let msg = format!("{k} must be {}..{}", ok.0, ok.1);
            return Err(Box::new(Diag::error(&l.file, l.no, *col, msg, format!("e.g. {k}={}", def))));
        }
        Ok(got)
    }

    /// `road x,z x,z .. [w=6] [walk=1.5] [kerb=0.12] [lines=off] [props=off] [mat=asphalt]`
    fn road_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "road 0,0 40,0 40,30 w=6 walk=1.5 (points x,z in metres)";
        let (nums, o) = self.city_args(l, &["w", "width", "walk", "kerb", "lines", "mat", "props"], usage)?;
        if nums.len() < 4 || nums.len() % 2 != 0 {
            return Err(self.err(l, &l.toks[0], "road needs at least two points x,z", usage));
        }
        let pts: Vec<[f64; 2]> = nums.chunks(2).map(|p| [p[0] as f64, p[1] as f64]).collect();
        for s in pts.windows(2) {
            if (s[1][0] - s[0][0]).hypot(s[1][1] - s[0][1]) < 0.1 {
                return Err(self.err(l, &l.toks[0], "two road points lie on each other", usage));
            }
        }
        for s in pts.windows(3) {
            let (a, b) = ([s[1][0] - s[0][0], s[1][1] - s[0][1]], [s[2][0] - s[1][0], s[2][1] - s[1][1]]);
            if (a[0] * b[0] + a[1] * b[1]) / (a[0].hypot(a[1]) * b[0].hypot(b[1])) < -0.9 {
                return Err(self.err(l, &l.toks[0], "the road turns back on itself", "use two road lines"));
            }
        }
        let wide = if o.iter().any(|o| o.0 == "width") { "width" } else { "w" };
        let w = self.city_num(l, &o, wide, 6.0, (1.0, 50.0))?;
        let walk = self.city_num(l, &o, "walk", 1.5, (0.0, 20.0))?;
        let kerb = self.city_num(l, &o, "kerb", 0.12, (0.0, 0.5))?;
        let on = |k: &str| !o.iter().any(|o| o.0 == k && matches!(o.1.as_str(), "off" | "no" | "0"));
        let (lines, props) = (on("lines"), on("props"));
        let mat = o.iter().find(|o| o.0 == "mat").map_or_else(|| "asphalt".into(), |o| o.1.clone());
        let points: usize = self.city.roads.iter().map(|r| r.pts.len()).sum();
        if self.city.roads.len() >= MAX_ROADS || points + pts.len() > MAX_POINTS {
            let msg = format!("too many roads (at most {MAX_ROADS} with {MAX_POINTS} points)");
            return Err(self.err(l, &l.toks[0], msg, "draw longer straight legs"));
        }
        self.city.road_line.get_or_insert_with(|| l.clone());
        self.city.roads.push(Road { pts, w: w as f64, walk: walk as f64, kerb, lines, mat, props });
        self.cur = None;
        Ok(())
    }

    /// `terrain w d [h=2] [seed=1] [cell=1] [hill=15] [map="h.png"] [mat=grass]`
    fn terrain_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "terrain 80 60 h=3 seed=2 (width depth, h = hill height)";
        let (nums, o) = self.city_args(l, &["h", "seed", "cell", "hill", "map", "mat"], usage)?;
        if nums.len() != 2 || !nums.iter().all(|v| (2.0..=2000.0).contains(v)) {
            return Err(self.err(l, &l.toks[0], "terrain needs width and depth (2..2000 m)", usage));
        }
        let (w, d) = (nums[0], nums[1]);
        let h = self.city_num(l, &o, "h", 2.0, (0.0, 200.0))?;
        let seed = self.city_num(l, &o, "seed", 1.0, (0.0, 1e6))? as u32;
        let cell = self.city_num(l, &o, "cell", (w.max(d) / 160.0).max(1.0), (0.1, 100.0))?;
        let hill = self.city_num(l, &o, "hill", (w.max(d) / 4.0).clamp(8.0, 60.0), (2.0, 2000.0))?;
        let cells = ((w / cell).ceil() as usize, (d / cell).ceil() as usize);
        if cells.0 > MAX_CELLS || cells.1 > MAX_CELLS {
            let msg = format!("terrain has {} x {} cells, at most {MAX_CELLS} a side", cells.0, cells.1);
            return Err(self.err(l, &l.toks[0], msg, format!("use cell={}", (w.max(d) / MAX_CELLS as f32).ceil())));
        }
        let map = match o.iter().find(|o| o.0 == "map") {
            Some((_, file, col)) => Some(height_map(l, file).map_err(|m| {
                let hint = "a grey PNG next to this file, at most 2048 x 2048";
                Box::new(Diag::error(&l.file, l.no, *col, m, hint))
            })?),
            None => None,
        };
        let mut mat = o.iter().find(|o| o.0 == "mat").map_or_else(|| "grass".into(), |o| o.1.clone());
        // a small tile would repeat visibly from above: one sheet of turf spans the whole ground
        if matches!(mat.as_str(), "grass" | "lawn" | "turf") {
            mat = format!("turf scale={:.4} tex=1024", w.max(d) / 64.0);
        }
        let t = Terrain { w, d, h, seed, cells: (cells.0.max(1), cells.1.max(1)), hill, map, mat };
        self.city.terrain = Some((t, l.clone()));
        self.cur = None;
        Ok(())
    }

    /// `pad x z w d [y=0]`: level ground for a building.
    fn pad_stmt(&mut self, l: &Line) -> Res<()> {
        let usage = "pad 10 -4 12 9 (centre x z, width, depth; y= height)";
        let (nums, o) = self.city_args(l, &["y"], usage)?;
        if nums.len() != 4 || nums[2] <= 0.0 || nums[3] <= 0.0 {
            return Err(self.err(l, &l.toks[0], "pad needs x z width depth", usage));
        }
        let y = self.city_num(l, &o, "y", 0.0, (-200.0, 200.0))?;
        if self.city.pads.len() >= MAX_PADS {
            return Err(self.err(l, &l.toks[0], format!("more than {MAX_PADS} pads"), "merge neighbouring pads"));
        }
        self.city.pads.push(Flat::Pad { x: nums[0], z: nums[1], w: nums[2], d: nums[3], y });
        Ok(())
    }

    /// Run a line ending in `on terrain` with the ground's height added to its `at`.
    pub(super) fn on_terrain(&mut self, l: &Line, i: usize) -> Res<()> {
        let mut line = l.clone();
        let col = line.toks.remove(i).col;
        line.toks.remove(i);
        if self.city.terrain.is_none() {
            let msg = "on terrain needs a terrain line above it";
            return Err(Box::new(Diag::error(&l.file, l.no, col, msg, "terrain 60 60 h=2")));
        }
        let word =
            |s: &str| matches!(s.to_ascii_lowercase().as_str(), "at" | "pos" | "position" | "move" | "translate");
        let tok = |s: String| Tok { s, col };
        let (x, z, slot, three) = match line.toks.iter().position(|t| word(&t.s)) {
            Some(a) => {
                let value = |t: &Tok| !t.s.contains('=') && !t.s.starts_with('~') && !super::is_keyword(&t.s);
                let n = line.toks[a + 1..].iter().take(3).take_while(|t| value(t)).count();
                if n < 2 {
                    return Err(self.err(l, &line.toks[a], "at needs x z or x y z", "at 4 0 7 on terrain"));
                }
                let (x, z) = (line.toks[a + 1].clone(), line.toks[a + n].clone());
                (self.num(l, &x)?, self.num(l, &z)?, a + 2, n == 3)
            }
            None => {
                line.toks.extend(["at", "0", "0"].map(|s| tok(s.into())));
                (0.0, 0.0, line.toks.len() - 1, false)
            }
        };
        let flats = self.city.flats();
        let y = self.city.terrain.as_ref().map_or(0.0, |t| t.0.height(x, z, &flats));
        if three {
            line.toks[slot].s = format!("({})+({y})", line.toks[slot].s);
        } else {
            line.toks.insert(slot, tok(format!("({y})")));
        }
        self.stmt(&line)
    }

    /// The terrain and road parts, after the last line.
    pub(super) fn flush_city(&mut self) {
        let flats = self.city.flats();
        if let Some((t, line)) = self.city.terrain.take() {
            let mesh = t.mesh(&flats);
            self.mesh_part(&line, "terrain", &t.mat, mesh);
        }
        let roads = std::mem::take(&mut self.city.roads);
        let Some(line) = self.city.road_line.take() else { return };
        match road::build(&roads) {
            Ok(parts) => {
                for (name, mat, mesh) in parts {
                    self.mesh_part(&line, name, &mat, mesh);
                }
                let kit = street::furnish(&roads, road::walk_top(&roads));
                for (name, mat, mesh) in kit.parts {
                    self.mesh_part(&line, name, &mat, mesh);
                }
            }
            Err(msg) => self.diags.push(Diag::error(&line.file, line.no, 1, msg, "fewer or longer roads")),
        }
    }
}

/// A PNG's grey values, read relative to the file that names it.
fn height_map(l: &Line, file: &str) -> Result<Heights, String> {
    let path = Path::new(&*l.file).parent().unwrap_or(Path::new(".")).join(file);
    let read = |e: &dyn std::fmt::Display| format!("cannot read height map '{}': {e}", path.display());
    // the header first: a huge picture must not be unpacked
    let f = std::fs::File::open(&path).map_err(|e| read(&e))?;
    let info = png::Decoder::new(std::io::BufReader::new(f)).read_info().map_err(|e| read(&e))?;
    let (w, h) = (info.info().width, info.info().height);
    if !(2..=MAX_MAP).contains(&w) || !(2..=MAX_MAP).contains(&h) {
        return Err(format!("height map is {w} x {h} pixels, allowed 2..{MAX_MAP}"));
    }
    let (w, h, rgba) = crate::tex::read_png_rgba(&path).map_err(|e| read(&e))?;
    let px = rgba.chunks_exact(4).map(|c| (c[0] as f32 + c[1] as f32 + c[2] as f32) / 765.0).collect();
    Ok(Heights { w, h, px: Arc::new(px) })
}
