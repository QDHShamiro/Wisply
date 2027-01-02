//! A piece of world: made here or read from a build, lit and turned into
//! one mesh. The ground around the middle has its top at y = 0.

use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::jar::Jar;
use crate::math::*;
use crate::model::{self, Block, DIRS, Quad, Textures};
use crate::nbt;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub at: V3,
    pub uv: [f32; 2],
    /// Layer of the texture, and how many follow it in the upper half.
    pub tex: u32,
    /// Colour, and how open the corner is.
    pub color: [u8; 4],
    /// Light of the sky, of blocks, the side it looks to, hurt.
    pub light: [u8; 4],
    /// Light that bounced here and how much of the sun is seen, 0 when unknown.
    pub gi: [u8; 4],
}

pub const WORLDS: &[&str] =
    &["plains", "forest", "desert", "snow", "cherry", "cave", "nether", "end", "arena", "flat", "void"];
pub const PLACES: &[&str] = &["house", "lake", "hall", "vault"];
pub const TREES: &[&str] = &["oak", "birch", "spruce", "cherry"];

pub struct World {
    size: [i32; 3],
    low: [i32; 3],
    cells: Vec<u16>,
    pub palette: Vec<Block>,
    known: HashMap<String, u16>,
    sky: Vec<u8>,
    glow: Vec<u8>,
    pub kind: String,
    pub grass: V3,
    /// Another land from this x on, and its grass.
    pub beyond: Option<(String, i32)>,
}

/// What the first line says about the ground.
#[derive(Debug, Clone, Default)]
pub struct Land {
    /// How much higher than usual.
    pub hills: Option<f32>,
    pub beyond: Option<(String, i32)>,
}

fn grass(kind: &str) -> V3 {
    hex(match kind {
        "snow" => 0x80b497,
        "cherry" => 0xb6db61,
        "desert" => 0xbfb755,
        "forest" => 0x79c05a,
        _ => 0x91bd59,
    })
}

fn hex(v: u32) -> V3 {
    [(v >> 16) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

impl World {
    pub fn empty(kind: &str, radius: i32, below: i32, above: i32) -> World {
        let size = [radius * 2, below + above, radius * 2];
        let count = (size[0] * size[1] * size[2]) as usize;
        World {
            size,
            low: [-radius, -below, -radius],
            cells: vec![0; count],
            palette: vec![Block { name: "air".into(), ..Block::default() }],
            known: HashMap::from([("air".into(), 0)]),
            sky: vec![0; count],
            glow: vec![0; count],
            kind: kind.into(),
            grass: grass(kind),
            beyond: None,
        }
    }

    fn cell(&self, p: [i32; 3]) -> Option<usize> {
        let q = [p[0] - self.low[0], p[1] - self.low[1], p[2] - self.low[2]];
        let fits = (0..3).all(|i| (0..self.size[i]).contains(&q[i]));
        fits.then(|| ((q[1] * self.size[2] + q[2]) * self.size[0] + q[0]) as usize)
    }

    pub fn id(&mut self, jar: &Jar, tex: &mut Textures, name: &str) -> Result<u16> {
        let name = name.trim_start_matches("minecraft:");
        if let Some(i) = self.known.get(name) {
            return Ok(*i);
        }
        if self.palette.len() > 60_000 {
            bail!("too many kinds of blocks");
        }
        let b = model::block(jar, name, tex)?;
        self.palette.push(b);
        let i = (self.palette.len() - 1) as u16;
        self.known.insert(name.into(), i);
        Ok(i)
    }

    pub fn put(&mut self, p: [i32; 3], id: u16) {
        if let Some(i) = self.cell(p) {
            self.cells[i] = id;
        }
    }

    pub fn get(&self, p: [i32; 3]) -> &Block {
        &self.palette[self.cell(p).map_or(0, |i| self.cells[i]) as usize]
    }

    pub fn radius(&self) -> i32 {
        -self.low[0]
    }

    pub fn id_at(&self, p: [i32; 3]) -> u16 {
        self.cell(p).map_or(0, |i| self.cells[i])
    }

    /// The cells with full blocks for rays: 0 is open, otherwise the block and one.
    pub fn solids(&self) -> ([i32; 3], [i32; 3], Vec<u16>) {
        let hides = |b: &Block| b.solid || b.name.contains("leaves");
        let all: Vec<u16> =
            self.palette.iter().enumerate().map(|(i, b)| if hides(b) { i as u16 + 1 } else { 0 }).collect();
        (self.size, self.low, self.cells.iter().map(|c| all[*c as usize]).collect())
    }

    /// Calls for every block that shines and is not walled in.
    pub fn lamps(&self, mut each: impl FnMut([i32; 3], u16, u8)) {
        let [sx, _, sz] = self.size;
        for (i, id) in self.cells.iter().enumerate() {
            let light = self.palette[*id as usize].light;
            let i = i as i32;
            let p = [i % sx + self.low[0], i / sx / sz + self.low[1], i / sx % sz + self.low[2]];
            if light > 0 && DIRS.iter().any(|d| !self.get([p[0] + d[0], p[1] + d[1], p[2] + d[2]]).solid) {
                each(p, *id, light);
            }
        }
    }

    /// Something stands at this point that hides what is behind it.
    pub fn full(&self, p: V3) -> bool {
        let c = p.map(|v| v.floor() as i32);
        let b = self.get(c);
        b.top > 0.0 && !b.clear && p[1] - c[1] as f32 <= b.top && b.quads.len() >= 6
    }

    /// One block by itself, at a place the still world leaves empty.
    pub fn single(&self, p: [i32; 3], id: u16, out: &mut Vec<Vertex>) {
        let b = &self.palette[id as usize];
        for q in &b.quads {
            let n = q.cull.map(|s| [p[0] + DIRS[s][0], p[1] + DIRS[s][1], p[2] + DIRS[s][2]]);
            if !n.is_some_and(|n| self.get(n).solid) {
                self.quad(p, q, b, out);
            }
        }
    }

    /// Where feet stand at x, z, looking down from `from`.
    pub fn ground(&self, x: f32, z: f32, from: f32) -> f32 {
        let (ix, iz) = (x.floor() as i32, z.floor() as i32);
        let mut y = (from + 0.6).floor() as i32;
        while y >= self.low[1] {
            let top = self.get([ix, y, iz]).top;
            if top > 0.0 && y as f32 + top <= from + 0.65 {
                return y as f32 + top;
            }
            y -= 1;
        }
        0.0
    }

    pub fn light_at(&self, p: V3) -> [u8; 2] {
        self.cell(p.map(|v| v.floor() as i32)).map_or([15, 0], |i| [self.sky[i], self.glow[i]])
    }

    pub fn make(jar: &Jar, tex: &mut Textures, kind: &str, seed: i32, radius: i32, land: &Land) -> Result<World> {
        if !WORLDS.contains(&kind) {
            bail!("no world '{kind}' | {} or build= with a .schem .litematic .nbt file", WORLDS.join(" "));
        }
        let mut w = World::empty(kind, radius, 8, 56);
        if kind == "void" {
            return Ok(w);
        }
        if kind == "cave" {
            w.cave(jar, tex, seed, radius)?;
            return Ok(w);
        }
        let soil = |kind: &str| match kind {
            "desert" => ("sand", "sand", "sandstone"),
            "snow" => ("grass_block[snowy=true]", "dirt", "stone"),
            "nether" => ("netherrack", "netherrack", "netherrack"),
            "end" => ("end_stone", "end_stone", "end_stone"),
            _ => ("grass_block", "dirt", "stone"),
        };
        let mut ids = |kind: &str| -> Result<[u16; 3]> {
            let (a, b, c) = soil(kind);
            Ok([w.id(jar, tex, a)?, w.id(jar, tex, b)?, w.id(jar, tex, c)?])
        };
        let near = ids(kind)?;
        let other = land.beyond.as_ref().map(|(k, x)| Ok::<_, anyhow::Error>((ids(k)?, *x))).transpose()?;
        let hills = land.hills.unwrap_or(1.0).clamp(0.0, 5.0);
        w.beyond = land.beyond.clone();
        let flat = matches!(kind, "flat" | "arena");
        let hill = |x: i32, z: i32| {
            let far = ((x * x + z * z) as f32).sqrt();
            let rise = smooth((far - 13.0) / 26.0);
            let n = noise(x as f32 / 15.0, z as f32 / 15.0, seed) * 9.0
                + noise(x as f32 / 6.0, z as f32 / 6.0, seed + 1) * 2.5;
            if flat { 0 } else { ((n - 3.0 + far / 12.0) * rise * hills).round().clamp(-3.0, 44.0) as i32 }
        };
        for z in -radius..radius {
            for x in -radius..radius {
                if kind == "end"
                    && ((x * x + z * z) as f32).sqrt() > 44.0 + noise(x as f32 / 5.0, z as f32 / 5.0, seed) * 12.0
                {
                    continue;
                }
                let h = hill(x, z);
                let [top, under, deep] = other.filter(|o| x >= o.1).map_or(near, |o| o.0);
                for y in w.low[1]..h {
                    w.put(
                        [x, y, z],
                        if y == h - 1 {
                            top
                        } else if y > h - 4 {
                            under
                        } else {
                            deep
                        },
                    );
                }
            }
        }
        let edge = land.beyond.as_ref().map_or(radius, |b| b.1.clamp(-radius, radius));
        w.plants(jar, tex, kind, seed, -radius..edge, &hill)?;
        if let Some((k, _)) = &land.beyond {
            w.plants(jar, tex, k, seed, edge..radius, &hill)?;
        }
        if kind == "arena" {
            w.arena(jar, tex)?;
        }
        Ok(w)
    }

    /// A tunnel from west to east with a hall in the middle.
    fn cave(&mut self, jar: &Jar, tex: &mut Textures, seed: i32, radius: i32) -> Result<()> {
        let mut id = |name: &str| self.id(jar, tex, name);
        let rock = [id("deepslate")?, id("cobbled_deepslate")?, id("tuff")?, id("deepslate_diamond_ore")?];
        for z in -18..18 {
            for x in -radius..radius {
                let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
                let hall = 1.0 - smooth((fx.abs() - 5.0) / 7.0);
                let wide = 3.0 + hall * 4.5 + (noise(fx / 5.0, 3.0, seed) - 0.5) * 2.6;
                let high = 4.6 + hall * 3.5 + (noise(fx / 4.0, fz / 4.0, seed + 5) - 0.5) * 3.0;
                let arch = high * (1.0 - (fz.abs() / (wide + 0.8)).powi(4)).max(0.0);
                for y in self.low[1]..14 {
                    if y >= 0 && (y as f32) < arch {
                        continue;
                    }
                    let n = noise(fx / 3.5 + y as f32 * 0.31, fz / 3.5 - y as f32 * 0.27, seed + 9);
                    let kind = match n {
                        n if n > 0.68 => 2,
                        n if n > 0.55 => 1,
                        _ if rnd(x * 31 + y, z, seed) > 0.992 => 3,
                        _ => 0,
                    };
                    self.put([x, y, z], rock[kind]);
                }
            }
        }
        Ok(())
    }

    fn plants(
        &mut self,
        jar: &Jar,
        tex: &mut Textures,
        kind: &str,
        seed: i32,
        side: std::ops::Range<i32>,
        hill: &dyn Fn(i32, i32) -> i32,
    ) -> Result<()> {
        let radius = self.radius();
        let small: &[(&str, f32)] = match kind {
            "plains" | "flat" => {
                &[("short_grass", 0.22), ("dandelion", 0.008), ("poppy", 0.008), ("oxeye_daisy", 0.006)]
            }
            "forest" => &[("short_grass", 0.14), ("fern", 0.05), ("lily_of_the_valley", 0.01)],
            "cherry" => {
                &[("short_grass", 0.12), ("pink_petals[flower_amount=4]", 0.16), ("pink_petals[flower_amount=2]", 0.1)]
            }
            "desert" => &[("dead_bush", 0.012)],
            "snow" => &[("snow", 1.0)],
            "nether" => &[("fire", 0.012), ("crimson_roots", 0.03)],
            _ => &[],
        };
        let ids = small.iter().map(|(n, p)| Ok((self.id(jar, tex, n)?, *p))).collect::<Result<Vec<_>>>()?;
        for z in -radius..radius {
            for x in side.clone() {
                let mut r = rnd(x, z, seed + 5);
                for (id, p) in &ids {
                    if r < *p {
                        self.put([x, hill(x, z), z], *id);
                        break;
                    }
                    r -= p;
                }
            }
        }
        let (tree, much) = match kind {
            "plains" => ("oak", 0.004),
            "forest" => ("oak", 0.02),
            "cherry" => ("cherry", 0.009),
            "snow" => ("spruce", 0.012),
            _ => return Ok(()),
        };
        for z in -radius + 4..radius - 4 {
            for x in side.start.max(-radius + 4)..side.end.min(radius - 4) {
                if x * x + z * z > 169 && rnd(x, z, seed + 9) < much {
                    let birch = kind == "forest" && rnd(x, z, seed + 10) < 0.3;
                    self.tree(jar, tex, if birch { "birch" } else { tree }, [x, hill(x, z), z], seed)?;
                }
            }
        }
        Ok(())
    }

    pub fn tree(&mut self, jar: &Jar, tex: &mut Textures, kind: &str, [x, y, z]: [i32; 3], seed: i32) -> Result<()> {
        if !TREES.contains(&kind) {
            bail!("no tree '{kind}' | {}", TREES.join(" "));
        }
        let log = self.id(jar, tex, &format!("{kind}_log"))?;
        let leaf = self.id(jar, tex, &format!("{kind}_leaves"))?;
        let tall = 4 + (rnd(x, z, seed + 20) * 3.0) as i32;
        let ball = |w: &mut World, c: [i32; 3], r: f32, flat: f32| {
            let n = r.ceil() as i32;
            for dy in -n..=n {
                for dz in -n..=n {
                    for dx in -n..=n {
                        let d = ((dx * dx + dz * dz) as f32 + (dy * dy) as f32 * flat).sqrt();
                        let p = [c[0] + dx, c[1] + dy, c[2] + dz];
                        if d + rnd(p[0] * 31 + p[1], p[2], seed) * 0.7 < r && w.get(p).quads.is_empty() {
                            w.put(p, leaf);
                        }
                    }
                }
            }
        };
        match kind {
            "spruce" => {
                let tall = tall + 4;
                for i in 2..=tall + 1 {
                    let left = (tall + 1 - i) as f32;
                    let r = if i % 2 == 0 { left * 0.42 + 0.8 } else { left * 0.25 + 0.5 };
                    ball(self, [x, y + i, z], r.min(3.4), 40.0);
                }
                (0..tall).for_each(|i| self.put([x, y + i, z], log));
            }
            "cherry" => {
                let lean = if rnd(z, x, seed) < 0.5 { 1 } else { -1 };
                ball(self, [x + lean * 3, y + tall + 2, z], 4.2, 3.0);
                ball(self, [x - lean * 2, y + tall + 1, z + 1], 3.6, 3.0);
                (0..tall).for_each(|i| self.put([x, y + i, z], log));
                (1..3).for_each(|i| self.put([x + lean * i, y + tall - 1 + i / 2, z], log));
            }
            _ => {
                ball(self, [x, y + tall - 1, z], 2.9, 1.6);
                ball(self, [x, y + tall + 1, z], 1.9, 1.2);
                (0..tall).for_each(|i| self.put([x, y + i, z], log));
            }
        }
        Ok(())
    }

    fn arena(&mut self, jar: &Jar, tex: &mut Textures) -> Result<()> {
        let names =
            ["polished_andesite", "stone_bricks", "chiseled_stone_bricks", "stone_brick_stairs", "lantern", "sand"];
        let mut ids = Vec::new();
        for n in names {
            ids.push(self.id(jar, tex, n)?);
        }
        for z in -30..=30i32 {
            for x in -30..=30i32 {
                let d = ((x * x + z * z) as f32).sqrt();
                let ring = d.round() as i32;
                if ring <= 17 {
                    self.put([x, -1, z], if ring == 17 || ring == 8 { ids[0] } else { ids[5] });
                    self.put([x, 0, z], 0);
                } else if ring <= 28 {
                    let h = (ring - 15) / 2;
                    (0..h).for_each(|y| self.put([x, y, z], if y == h - 1 && ring == 18 { ids[2] } else { ids[1] }));
                    self.put([x, h, z], 0);
                    if ring == 18 && (x + z * 3) % 7 == 0 {
                        self.put([x, h, z], ids[4]);
                    }
                }
            }
        }
        Ok(())
    }

    /// Puts a build into the world: `.schem`, `.litematic` or `.nbt`. Its
    /// middle stands at `at`. Blocks this game does not know are left out.
    pub fn build(&mut self, jar: &Jar, tex: &mut Textures, file: &Path, at: [i32; 3], turn: i32) -> Result<String> {
        let b = nbt::build(file).with_context(|| format!("cannot read {}", file.display()))?;
        let turns = (turn / 90).rem_euclid(4);
        let mut unknown = Vec::new();
        let mut ids = Vec::new();
        for name in &b.palette {
            let name = turned(name, turns);
            ids.push(self.id(jar, tex, &name).unwrap_or_else(|_| {
                unknown.push(model::split(&name).0.to_string());
                0
            }));
        }
        let mid = [b.size[0] / 2, 0, b.size[2] / 2];
        for (i, v) in b.cells.iter().enumerate() {
            let i = i as i32;
            let (mut x, z) = (i % b.size[0] - mid[0], i / b.size[0] % b.size[2]);
            let mut z = z - mid[2];
            let y = i / b.size[0] / b.size[2];
            for _ in 0..turns {
                (x, z) = (-z, x);
            }
            self.put([x + at[0], y + at[1], z + at[2]], ids.get(*v as usize).copied().unwrap_or(0));
        }
        unknown.sort();
        unknown.dedup();
        Ok(if unknown.is_empty() { String::new() } else { format!("left out: {}", unknown.join(" ")) })
    }

    /// A ready place on flat ground, one of `PLACES`.
    pub fn place(&mut self, jar: &Jar, tex: &mut Textures, what: &str, at: [i32; 3], turn: i32) -> Result<()> {
        match what {
            "house" => self.house(jar, tex, at, (turn / 90).rem_euclid(4)),
            "lake" => self.lake(jar, tex, at),
            "hall" => self.hall(jar, tex, at, (turn / 90).rem_euclid(4)),
            "vault" => self.vault(jar, tex, at, (turn / 90).rem_euclid(4)),
            _ => bail!("no place '{what}' | {}", PLACES.join(" ")),
        }
    }

    fn lake(&mut self, jar: &Jar, tex: &mut Textures, at: [i32; 3]) -> Result<()> {
        let [water, sand] = [self.id(jar, tex, "water")?, self.id(jar, tex, "sand")?];
        let reed = self.id(jar, tex, "sugar_cane")?;
        for z in -11..=11i32 {
            for x in -14..=14i32 {
                let d = ((x * x) as f32 / 150.0 + (z * z) as f32 / 80.0).sqrt();
                let d = d + (noise((x + at[0]) as f32 / 4.0, (z + at[2]) as f32 / 4.0, 31) - 0.5) * 0.5;
                let p = |y: i32| [x + at[0], y + at[1], z + at[2]];
                if d < 1.0 {
                    (0..14).for_each(|y| self.put(p(y), 0));
                    let deep = if d < 0.75 { 3 } else { 1 };
                    (1..=deep).for_each(|y| self.put(p(-y), water));
                    self.put(p(-deep - 1), sand);
                } else if d < 1.14 {
                    self.put(p(0), 0);
                    self.put(p(-1), sand);
                    if rnd(x, z, 8) < 0.16 {
                        (0..3).for_each(|y| self.put(p(y), reed));
                    }
                }
            }
        }
        Ok(())
    }

    /// A small home, 9 by 7, its door to the south. Inside: a bed, a table
    /// and a lamp.
    fn house(&mut self, jar: &Jar, tex: &mut Textures, at: [i32; 3], turns: i32) -> Result<()> {
        let mut put = |p: [i32; 3], name: &str| -> Result<()> {
            let (mut x, mut z) = (p[0], p[2]);
            for _ in 0..turns {
                (x, z) = (-z, x);
            }
            let id = if name == "air" { 0 } else { self.id(jar, tex, &turned(name, turns))? };
            self.put([x + at[0], p[1] + at[1], z + at[2]], id);
            Ok(())
        };
        for z in -5..=6 {
            for x in -6..=6i32 {
                (0..13).try_for_each(|y| put([x, y, z], "air"))?;
                put([x, -1, z], if x.abs() < 5 && (-3..=3).contains(&z) { "spruce_planks" } else { "grass_block" })?;
            }
        }
        for z in -3..=3i32 {
            for x in -4..=4i32 {
                let (end, long) = (x.abs() == 4, z.abs() == 3);
                for y in 0..7 - z.abs() {
                    let name = match (end, long) {
                        (true, true) if y < 4 => "stripped_oak_log",
                        (false, false) => continue,
                        (false, true) if y > 3 => continue,
                        _ if y == 0 => "cobblestone",
                        (true, false) if (1..3).contains(&y) && z.abs() < 2 => "glass",
                        (false, true) if (1..3).contains(&y) && (x.abs() == 2 || x.abs() == 3) => "glass",
                        _ => "oak_planks",
                    };
                    put([x, y, z], name)?;
                }
            }
        }
        for x in -5..=5 {
            for i in 0..4 {
                put([x, 3 + i, 4 - i], "dark_oak_stairs[facing=north,half=bottom,shape=straight]")?;
                put([x, 3 + i, i - 4], "dark_oak_stairs[facing=south,half=bottom,shape=straight]")?;
            }
            put([x, 7, 0], "dark_oak_slab[type=bottom]")?;
        }
        for (p, name) in [
            ([0, 0, 3], "oak_door[facing=north,half=lower,hinge=left,open=false]"),
            ([0, 1, 3], "oak_door[facing=north,half=upper,hinge=left,open=false]"),
            ([-1, 2, 4], "lantern[hanging=false]"),
            ([0, 2, 0], "lantern[hanging=true]"),
            ([-3, 0, -2], "blue_bed[facing=north,part=head]"),
            ([-3, 0, -1], "blue_bed[facing=north,part=foot]"),
            ([-2, 0, -2], "barrel[facing=up]"),
            ([3, 0, -2], "furnace[facing=south,lit=true]"),
            ([2, 0, -2], "crafting_table"),
            ([3, 0, -1], "bookshelf"),
            ([3, 1, -1], "bookshelf"),
            ([0, 0, 0], "blue_carpet"),
            ([1, 0, 0], "blue_carpet"),
            ([0, 0, -1], "blue_carpet"),
            ([1, 0, -1], "blue_carpet"),
            ([0, -1, 4], "dirt_path"),
            ([0, -1, 5], "dirt_path"),
            ([0, -1, 6], "dirt_path"),
            ([2, 0, 4], "oxeye_daisy"),
            ([3, 0, 4], "cornflower"),
            ([4, 0, 4], "oak_leaves"),
            ([-3, 0, 4], "oxeye_daisy"),
            ([-4, 0, 4], "oak_leaves"),
        ] {
            put(p, name)?;
        }
        put([-1, 0, 4], "oak_fence")?;
        put([-1, 1, 4], "oak_fence")?;
        for y in 3..9 {
            put([3, y, -2], "bricks")?;
        }
        Ok(())
    }

    /// Puts a named block at `p` of a build that stands at `at`.
    fn set(
        &mut self,
        jar: &Jar,
        tex: &mut Textures,
        (at, turns): ([i32; 3], i32),
        p: [i32; 3],
        name: &str,
    ) -> Result<()> {
        let (mut x, mut z) = (p[0], p[2]);
        for _ in 0..turns {
            (x, z) = (-z, x);
        }
        let id = if name == "air" { 0 } else { self.id(jar, tex, &turned(name, turns))? };
        self.put([x + at[0], p[1] + at[1], z + at[2]], id);
        Ok(())
    }

    /// The seat of a clan, 15 by 27 and 11 high: tall windows to the north,
    /// behind the chair of the head at 0,-9, and to the west, a long table with
    /// six chairs on each side, a door to the south. Behind the east wall runs
    /// a hidden passage with slits to look through.
    fn hall(&mut self, jar: &Jar, tex: &mut Textures, at: [i32; 3], turns: i32) -> Result<()> {
        let base = (at, turns);
        let mut put = |p: [i32; 3], name: &str| self.set(jar, tex, base, p, name);
        let wall = |y: i32| match y {
            0 => "polished_deepslate",
            9.. => "dark_oak_planks",
            _ => "deepslate_tiles",
        };
        for z in -14..=14i32 {
            for x in -8..=11i32 {
                let floor = match x {
                    8..=10 => "spruce_planks",
                    _ if x.abs() == 6 || z.abs() == 12 => "stripped_dark_oak_log[axis=z]",
                    _ => "dark_oak_planks",
                };
                put([x, -1, z], floor)?;
                (0..13).try_for_each(|y| put([x, y, z], "air"))?;
            }
        }
        for y in 0..11 {
            let pane = (1..9).contains(&y);
            for z in -13..=13i32 {
                let open = pane && z.abs() < 12 && (z + 15) % 4 > 1;
                put([-7, y, z], if open { "glass" } else { wall(y) })?;
                let slit = y == 1 && z.rem_euclid(5) == 0 && z.abs() < 12;
                put([7, y, z], if slit { "air" } else { wall(y) })?;
                if y < 4 {
                    put([10, y, z], if (z * 7 + y * 3) % 5 == 0 { "tuff" } else { "cobbled_deepslate" })?;
                }
            }
            for x in (-7..=10i32).filter(|x| *x < 8 || y < 4) {
                let open = pane && x.abs() < 6 && x % 3 != 0;
                put([x, y, -13], if open { "glass" } else { wall(y) })?;
                let door = x.abs() < 2 && y < 4;
                put([x, y, 13], if door { "air" } else { wall(y) })?;
            }
        }
        for z in -13..=13i32 {
            for x in -7..=7i32 {
                put([x, 11, z], "dark_oak_planks")?;
                if (z + 15) % 4 == 0 && x.abs() < 7 {
                    put([x, 10, z], "stripped_dark_oak_log[axis=x]")?;
                }
            }
            (8..=10).try_for_each(|x| put([x, 4, z], "deepslate_bricks"))?;
        }
        let mut seat = |p: [i32; 3], back: &str, front: &str| -> Result<()> {
            put(p, &format!("birch_stairs[facing={back},half=bottom,shape=straight]"))?;
            put([p[0], 1, p[2]], &format!("birch_trapdoor[facing={front},half=bottom,open=true]"))
        };
        seat([0, 0, -9], "north", "south")?;
        for z in (-7..=3).step_by(2) {
            seat([-2, 0, z], "west", "east")?;
            seat([2, 0, z], "east", "west")?;
        }
        for z in -8..=4i32 {
            (-1..=1).try_for_each(|x| put([x, 0, z], "oak_slab[type=top]"))?;
        }
        for z in [-12, -7, -2, 3, 8] {
            for y in 0..4 {
                let name = if y < 3 { "bookshelf" } else { "lantern[hanging=false]" };
                put([6, y, z], name)?;
            }
        }
        for z in [-9, 1, 9] {
            put([9, 3, z], "soul_lantern[hanging=true]")?;
        }
        for (p, name) in [
            ([9, 0, -12], "red_bed[facing=north,part=head]"),
            ([9, 0, -11], "red_bed[facing=north,part=foot]"),
            ([8, 0, -12], "barrel[facing=up]"),
            ([9, 0, 12], "crafting_table"),
            ([8, 0, 12], "barrel[facing=up]"),
            ([8, 1, 12], "barrel[facing=up]"),
        ] {
            put(p, name)?;
        }
        Ok(())
    }

    /// A closed treasure room, 13 by 13 and 7 high, its barred door to the
    /// south: gold, diamonds and emeralds around a stand in the middle.
    fn vault(&mut self, jar: &Jar, tex: &mut Textures, at: [i32; 3], turns: i32) -> Result<()> {
        let base = (at, turns);
        let mut put = |p: [i32; 3], name: &str| self.set(jar, tex, base, p, name);
        for z in -7..=7i32 {
            for x in -7..=7i32 {
                let far = x.abs().max(z.abs());
                let floor = if far == 5 { "gilded_blackstone" } else { "polished_blackstone_bricks" };
                put([x, -1, z], floor)?;
                for y in 0..8 {
                    let door = z == 7 && x.abs() < 2 && y < 3;
                    let name = match far {
                        7 if door => "iron_bars[north=false,south=false,east=true,west=true]",
                        7 if y == 3 => "gilded_blackstone",
                        7 => "polished_blackstone_bricks",
                        _ if y == 7 => "polished_blackstone_bricks",
                        6 if x.abs() == z.abs() => "polished_basalt[axis=y]",
                        _ => "air",
                    };
                    put([x, y, z], name)?;
                }
            }
        }
        for (i, z) in (-4..=4i32).enumerate() {
            for (side, name) in [(-1, "gold_block"), (1, "diamond_block")] {
                let high = [1, 2, 3, 2, 1, 2, 3, 3, 1][i];
                (0..high).try_for_each(|y| put([side * 6, y, z], name))?;
                if high > 1 {
                    put([side * 5, 0, z], if i % 3 == 0 { "emerald_block" } else { name })?;
                }
            }
            let high = [2, 1, 2, 3, 4, 3, 2, 1, 2][i];
            let name = if i % 2 == 0 { "emerald_block" } else { "gold_block" };
            (0..high).try_for_each(|y| put([z, y, -6], name))?;
        }
        for (x, z) in [(-5, -5), (5, -5), (-5, 5), (5, 5)] {
            put([x, 6, z], "lantern[hanging=true]")?;
            put([x, 0, z], "lantern[hanging=false]")?;
        }
        put([0, 0, 0], "chiseled_polished_blackstone")?;
        put([0, 1, 0], "dragon_egg")?;
        put([0, 6, 0], "glowstone")
    }

    pub fn relight(&mut self) {
        self.sky.fill(0);
        self.glow.fill(0);
        let mut sky = VecDeque::new();
        let mut glow = VecDeque::new();
        let [sx, sy, sz] = self.size;
        for z in 0..sz {
            for x in 0..sx {
                let mut level = 15;
                for y in (0..sy).rev() {
                    let i = ((y * sz + z) * sx + x) as usize;
                    let b = &self.palette[self.cells[i] as usize];
                    if b.solid {
                        level = 0;
                    } else if b.name.contains("leaves") || b.name == "water" {
                        level = (level - 1).max(0);
                    }
                    self.sky[i] = level as u8;
                    if level > 1 {
                        sky.push_back(i);
                    }
                    if b.light > 0 {
                        self.glow[i] = b.light;
                        glow.push_back(i);
                    }
                }
            }
        }
        let (size, cells, palette) = (self.size, &self.cells, &self.palette);
        spread(&mut self.sky, sky, size, cells, palette);
        spread(&mut self.glow, glow, size, cells, palette);
    }

    fn tint(&self, name: &str, x: i32) -> V3 {
        if ["cherry_leaves", "azalea_leaves", "flowering_azalea_leaves", "pale_oak_leaves"].contains(&name) {
            return [1.0; 3];
        }
        if name == "water" {
            return hex(0x3f76e4);
        }
        if name.contains("leaves") || name == "vine" {
            return match name {
                "spruce_leaves" => hex(0x619961),
                "birch_leaves" => hex(0x80a755),
                _ if self.kind == "forest" => hex(0x59ae30),
                _ => hex(0x77ab2f),
            };
        }
        if let Some((kind, _)) = self.beyond.as_ref().filter(|b| x >= b.1) {
            return grass(kind);
        }
        self.grass
    }

    /// Solid part and see-through part.
    pub fn mesh(&self) -> (Vec<Vertex>, Vec<Vertex>) {
        let (mut out, mut clear) = (Vec::new(), Vec::new());
        let [sx, sy, sz] = self.size;
        for y in 0..sy {
            for z in 0..sz {
                for x in 0..sx {
                    let id = self.cells[((y * sz + z) * sx + x) as usize];
                    if id == 0 {
                        continue;
                    }
                    let b = &self.palette[id as usize];
                    let p = [x + self.low[0], y + self.low[1], z + self.low[2]];
                    for q in &b.quads {
                        if let Some(s) = q.cull {
                            let n = [p[0] + DIRS[s][0], p[1] + DIRS[s][1], p[2] + DIRS[s][2]];
                            let other = self.get(n);
                            let edge = self.cell(n).is_none() && s != 1;
                            if edge
                                || other.solid
                                || other.name == b.name && (b.clear || b.name.contains("glass") || b.name == "lava")
                            {
                                continue;
                            }
                        }
                        self.quad(p, q, b, if b.clear { &mut clear } else { &mut out });
                    }
                }
            }
        }
        (out, clear)
    }

    fn quad(&self, p: [i32; 3], q: &Quad, b: &Block, out: &mut Vec<Vertex>) {
        let n = DIRS[q.side];
        let flat = q.cull.is_none() && !b.solid;
        let air = if q.cull.is_some() { [p[0] + n[0], p[1] + n[1], p[2] + n[2]] } else { p };
        let (ua, va) = match q.side {
            0 | 1 => (0, 2),
            2 | 3 => (0, 1),
            _ => (2, 1),
        };
        let tint = if q.tint { self.tint(&b.name, p[0]) } else { [1.0; 3] };
        let mut open = [1.0f32; 4];
        let mut vs = [0, 1, 2, 3].map(|i| {
            let (mut sky, mut glow, mut ao, mut count) = (0u32, 0u32, 4.0f32, 0u32);
            for k in 0..4 {
                let mut c = air;
                if !flat {
                    let step = |v: f32| if v > 0.5 { 1 } else { -1 };
                    c[ua] += (k & 1) * step(q.at[i][ua]);
                    c[va] += (k >> 1) * step(q.at[i][va]);
                }
                let Some(j) = self.cell(c) else {
                    sky += 15;
                    count += 1;
                    continue;
                };
                if self.palette[self.cells[j] as usize].solid {
                    ao -= 0.8;
                } else {
                    sky += self.sky[j] as u32;
                    glow += self.glow[j] as u32;
                    count += 1;
                }
            }
            let count = count.max(1);
            open[i] = ao / 4.0;
            Vertex {
                at: [q.at[i][0] + p[0] as f32, q.at[i][1] + p[1] as f32, q.at[i][2] + p[2] as f32],
                uv: q.uv[i],
                tex: q.tex,
                color: [
                    (tint[0] * 255.0) as u8,
                    (tint[1] * 255.0) as u8,
                    (tint[2] * 255.0) as u8,
                    (ao / 4.0 * 255.0) as u8,
                ],
                light: [
                    (sky * 17 / count) as u8,
                    (glow.max(b.light as u32 * count) * 17 / count) as u8,
                    if q.shade { q.side as u8 } else { 6 },
                    0,
                ],
                gi: [0; 4],
            }
        });
        if open[0] + open[2] < open[1] + open[3] {
            vs.rotate_left(1);
        }
        out.extend([vs[0], vs[1], vs[2], vs[0], vs[2], vs[3]]);
    }
}

fn spread(level: &mut [u8], mut open: VecDeque<usize>, [sx, sy, sz]: [i32; 3], cells: &[u16], palette: &[Block]) {
    while let Some(i) = open.pop_front() {
        let v = level[i];
        if v < 2 {
            continue;
        }
        let j = i as i32;
        let (x, z, y) = (j % sx, j / sx % sz, j / sx / sz);
        for d in DIRS {
            let (a, b, c) = (x + d[0], y + d[1], z + d[2]);
            if !(0..sx).contains(&a) || !(0..sy).contains(&b) || !(0..sz).contains(&c) {
                continue;
            }
            let k = ((b * sz + c) * sx + a) as usize;
            if level[k] + 1 < v && !palette[cells[k] as usize].solid {
                level[k] = v - 1;
                open.push_back(k);
            }
        }
    }
}

/// A block name after quarter turns of the whole build.
fn turned(name: &str, turns: i32) -> String {
    if turns == 0 {
        return name.into();
    }
    let round = ["north", "east", "south", "west"];
    let turn = |v: &str| round.iter().position(|r| *r == v).map_or(v, |i| round[(i + turns as usize) % 4]).to_string();
    let Some((id, rest)) = name.split_once('[') else { return name.into() };
    let props: Vec<String> = rest
        .trim_end_matches(']')
        .split(',')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| match (k, v) {
            ("axis", "x") if turns % 2 == 1 => "axis=z".into(),
            ("axis", "z") if turns % 2 == 1 => "axis=x".into(),
            _ => format!("{}={}", turn(k), turn(v)),
        })
        .collect();
    format!("{id}[{}]", props.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_world_has_ground_light_and_a_mesh() {
        let Ok(jar) = Jar::find() else { return };
        for kind in WORLDS {
            let mut tex = Textures::default();
            let mut w = World::make(&jar, &mut tex, kind, 1, 32, &Land::default()).unwrap();
            w.relight();
            let (solid, _) = w.mesh();
            assert_eq!(solid.is_empty(), *kind == "void", "{kind}");
            if *kind != "void" {
                assert!(w.ground(0.5, 0.5, 3.0).abs() < 0.2, "{kind} {}", w.ground(0.5, 0.5, 3.0));
            }
            assert_eq!(w.light_at([0.5, 20.0, 0.5])[0], 15, "{kind}");
        }
    }

    #[test]
    fn a_torch_lights_a_closed_room() {
        let Ok(jar) = Jar::find() else { return };
        let mut tex = Textures::default();
        let mut w = World::empty("void", 8, 4, 12);
        let stone = w.id(&jar, &mut tex, "stone").unwrap();
        for p in (0..343i32).map(|i| [i % 7 - 3, i / 7 % 7, i / 49 - 3]) {
            if p[0].abs() == 3 || p[2].abs() == 3 || p[1] == 0 || p[1] == 6 {
                w.put(p, stone);
            }
        }
        w.relight();
        assert_eq!(w.light_at([0.5, 2.5, 0.5]), [0, 0]);
        let torch = w.id(&jar, &mut tex, "torch").unwrap();
        w.put([0, 1, 0], torch);
        w.relight();
        assert_eq!(w.light_at([0.5, 2.5, 0.5]), [0, 13]);
    }

    #[test]
    fn turning_a_build_turns_its_stairs() {
        assert_eq!(turned("oak_stairs[facing=north,half=top]", 1), "oak_stairs[facing=east,half=top]");
        assert_eq!(turned("oak_fence[north=true]", 2), "oak_fence[south=true]");
        assert_eq!(turned("oak_log[axis=x]", 1), "oak_log[axis=z]");
    }
}
