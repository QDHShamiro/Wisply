//! Blocks as the game describes them: states, models and textures.

use std::collections::HashMap;

use anyhow::{Context, Result};
use serde_json::{Map, Value};

use crate::jar::Jar;
use crate::math::*;

/// Side of a texture in the array.
pub const SIDE: u32 = 16;

#[derive(Debug, Clone)]
pub struct Quad {
    pub at: [V3; 4],
    pub uv: [[f32; 2]; 4],
    pub tex: u32,
    /// Direction it looks: 0 down 1 up 2 north 3 south 4 west 5 east.
    pub side: usize,
    /// Left out when the block on that side covers it.
    pub cull: Option<usize>,
    pub tint: bool,
    pub shade: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Block {
    pub name: String,
    pub quads: Vec<Quad>,
    /// A full cube that hides what is behind it.
    pub solid: bool,
    pub light: u8,
    /// Height of the top, for feet: 0 when one walks through.
    pub top: f32,
    /// Water and glass are drawn last.
    pub clear: bool,
}

pub const DIRS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const SIDES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

/// All textures in use, each one layer of an array.
#[derive(Default)]
pub struct Textures {
    pub layers: Vec<Vec<u8>>,
    /// Further pictures of a moving texture: its first layer and the count.
    pub moving: HashMap<u32, u32>,
    known: HashMap<String, u32>,
    see_through: HashMap<u32, bool>,
}

impl Textures {
    pub fn get(&mut self, jar: &Jar, name: &str) -> u32 {
        let name = name.trim_start_matches("minecraft:");
        if let Some(i) = self.known.get(name) {
            return *i;
        }
        let first = self.layers.len() as u32;
        match jar.image(&format!("textures/{name}.png")) {
            Ok(img) => {
                let frames =
                    if jar.has(&format!("textures/{name}.png.mcmeta")) { (img.h / img.w).clamp(1, 32) } else { 1 };
                let high = if frames > 1 { img.w } else { img.h };
                for f in 0..frames {
                    self.layers.push(img.square(f * high, high, SIDE));
                }
                if frames > 1 {
                    self.moving.insert(first, frames);
                }
            }
            Err(_) => {
                let pink =
                    |i: u32| if (i % 16 / 8 + i / 128).is_multiple_of(2) { [248, 0, 248, 255] } else { [0, 0, 0, 255] };
                self.layers.push((0..256).flat_map(pink).collect());
            }
        }
        let half = self.layers[first as usize].as_chunks::<4>().0.iter().any(|p| p[3] > 20 && p[3] < 235);
        self.see_through.insert(first, half);
        self.known.insert(name.into(), first);
        first
    }

    /// Layer of a picture that is in use, else the white one.
    pub fn seen(&self, name: &str) -> u32 {
        self.known.get(name).copied().unwrap_or(0)
    }

    fn half(&self, i: u32) -> bool {
        self.see_through.get(&i).copied().unwrap_or(false)
    }
}

/// `oak_stairs[facing=east]` as name and properties.
pub fn split(id: &str) -> (&str, HashMap<&str, &str>) {
    let id = id.trim_start_matches("minecraft:");
    let Some((name, rest)) = id.split_once('[') else { return (id, HashMap::new()) };
    (name, rest.trim_end_matches(']').split(',').filter_map(|p| p.trim().split_once('=')).collect())
}

struct Model {
    textures: Map<String, Value>,
    elements: Vec<Value>,
}

fn model(jar: &Jar, name: &str) -> Result<Model> {
    let mut out = Model { textures: Map::new(), elements: Vec::new() };
    let mut next = Some(name.trim_start_matches("minecraft:").to_string());
    for _ in 0..12 {
        let Some(name) = next.take() else { break };
        if name.starts_with("builtin/") {
            break;
        }
        let j = jar.json(&format!("models/{name}.json"))?;
        for (k, v) in j["textures"].as_object().into_iter().flatten() {
            out.textures.entry(k.clone()).or_insert_with(|| v.clone());
        }
        if out.elements.is_empty()
            && let Some(e) = j["elements"].as_array()
        {
            out.elements = e.clone();
        }
        next = j["parent"].as_str().map(|p| p.trim_start_matches("minecraft:").to_string());
    }
    Ok(out)
}

impl Model {
    fn texture(&self, name: &str) -> Option<String> {
        let mut name = name.to_string();
        for _ in 0..8 {
            let v = self.textures.get(name.trim_start_matches('#'))?;
            let s = v.as_str().or(v["sprite"].as_str())?;
            if !s.starts_with('#') {
                return Some(s.into());
            }
            name = s.into();
        }
        None
    }
}

fn triple(v: &Value) -> V3 {
    [0, 1, 2].map(|i| v[i].as_f64().unwrap_or(0.0) as f32 / 16.0)
}

/// Turns around the middle of the block by quarter turns.
fn quarter(p: V3, x: i64, y: i64) -> V3 {
    let mut p = sub(p, [0.5; 3]);
    for _ in 0..(x / 90).rem_euclid(4) {
        p = [p[0], p[2], -p[1]];
    }
    for _ in 0..(y / 90).rem_euclid(4) {
        p = [-p[2], p[1], p[0]];
    }
    add(p, [0.5; 3])
}

fn corners(side: usize, [x0, y0, z0]: V3, [x1, y1, z1]: V3) -> [V3; 4] {
    match side {
        0 => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
        1 => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
        2 => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
        3 => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
        4 => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
        _ => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
    }
}

fn side_of(q: &[V3; 4]) -> usize {
    let n = cross(sub(q[1], q[0]), sub(q[2], q[0]));
    let best = (0..6).max_by(|a, b| {
        let d = |i: usize| dot(n, DIRS[i].map(|v| v as f32));
        d(*a).total_cmp(&d(*b))
    });
    best.unwrap_or(1)
}

fn element(m: &Model, e: &Value, turn: (i64, i64), jar: &Jar, tex: &mut Textures, out: &mut Vec<Quad>) {
    let (from, to) = (triple(&e["from"]), triple(&e["to"]));
    for (side, name) in SIDES.iter().enumerate() {
        let face = &e["faces"][*name];
        let Some(picture) = face["texture"].as_str() else { continue };
        let picture = m.texture(picture).unwrap_or_default();
        let t = tex.get(jar, &picture);
        let [x0, y0, z0] = from.map(|v| v * 16.0);
        let [x1, y1, z1] = to.map(|v| v * 16.0);
        let uv = match face["uv"].as_array() {
            Some(a) if a.len() == 4 => [0, 1, 2, 3].map(|i| a[i].as_f64().unwrap_or(0.0) as f32),
            _ => match side {
                0 => [x0, 16.0 - z1, x1, 16.0 - z0],
                1 => [x0, z0, x1, z1],
                2 => [16.0 - x1, 16.0 - y1, 16.0 - x0, 16.0 - y0],
                3 => [x0, 16.0 - y1, x1, 16.0 - y0],
                4 => [z0, 16.0 - y1, z1, 16.0 - y0],
                _ => [16.0 - z1, 16.0 - y1, 16.0 - z0, 16.0 - y0],
            },
        }
        .map(|v| v / 16.0);
        let mut uvs = [[uv[0], uv[1]], [uv[0], uv[3]], [uv[2], uv[3]], [uv[2], uv[1]]];
        uvs.rotate_left((face["rotation"].as_i64().unwrap_or(0) / 90).rem_euclid(4) as usize);
        let mut at = corners(side, from, to);
        let r = &e["rotation"];
        if let (Some(axis), Some(angle)) = (r["axis"].as_str(), r["angle"].as_f64()) {
            let o = triple(&r["origin"]);
            let a = (angle as f32).to_radians();
            let k = if r["rescale"].as_bool() == Some(true) { 1.0 / a.cos() } else { 1.0 };
            let (s, c) = a.sin_cos();
            for p in &mut at {
                let [x, y, z] = sub(*p, o);
                let v = match axis {
                    "x" => [x, (y * c - z * s) * k, (y * s + z * c) * k],
                    "y" => [(x * c + z * s) * k, y, (z * c - x * s) * k],
                    _ => [(x * c - y * s) * k, (x * s + y * c) * k, z],
                };
                *p = add(v, o);
            }
        }
        let at = at.map(|p| quarter(p, turn.0, turn.1));
        let side = side_of(&at);
        out.push(Quad {
            at,
            uv: uvs,
            tex: t,
            side,
            cull: face["cullface"].as_str().map(|_| side),
            tint: face["tintindex"].as_i64().is_some_and(|i| i >= 0),
            shade: e["shade"].as_bool() != Some(false),
        });
    }
}

fn fits(when: &Value, props: &HashMap<&str, &str>) -> bool {
    let Some(o) = when.as_object() else { return true };
    o.iter().all(|(k, v)| match k.as_str() {
        "OR" => v.as_array().is_some_and(|a| a.iter().any(|w| fits(w, props))),
        "AND" => v.as_array().is_some_and(|a| a.iter().all(|w| fits(w, props))),
        _ => {
            let want = v.as_str().map(String::from).unwrap_or_else(|| v.to_string());
            let has = props.get(k.as_str()).copied().unwrap_or("false");
            want.split('|').any(|w| w == has)
        }
    })
}

/// What a block has when nothing is said.
const USUAL: &[(&str, &str)] = &[
    ("axis", "y"),
    ("facing", "north"),
    ("half", "bottom"),
    ("shape", "straight"),
    ("type", "bottom"),
    ("face", "floor"),
    ("hinge", "left"),
    ("layers", "1"),
    ("age", "0"),
    ("level", "0"),
    ("snowy", "false"),
    ("lit", "true"),
    ("hanging", "false"),
    ("rotation", "0"),
    ("candles", "1"),
    ("part", "foot"),
    ("down", "false"),
    ("bites", "0"),
    ("moisture", "0"),
];

pub fn block(jar: &Jar, id: &str, tex: &mut Textures) -> Result<Block> {
    let (name, mut props) = split(id);
    let mut b = Block { name: name.into(), ..Block::default() };
    if matches!(name, "air" | "cave_air" | "void_air" | "barrier" | "light" | "structure_void" | "moving_piston") {
        return Ok(b);
    }
    b.light = match name {
        "glowstone"
        | "lantern"
        | "sea_lantern"
        | "shroomlight"
        | "lava"
        | "jack_o_lantern"
        | "fire"
        | "beacon"
        | "end_rod"
        | "ochre_froglight"
        | "pearlescent_froglight"
        | "verdant_froglight"
        | "redstone_lamp"
        | "campfire" => 15,
        "torch" | "wall_torch" => 14,
        "soul_lantern" | "soul_torch" | "soul_wall_torch" | "soul_fire" | "crying_obsidian" => 10,
        "amethyst_cluster" | "magma_block" | "candle" => 5,
        _ => 0,
    };
    if matches!(name, "water" | "lava") {
        let t = tex.get(jar, &format!("block/{name}_still"));
        let level: f32 = props.get("level").and_then(|l| l.parse().ok()).unwrap_or(0.0);
        let top = if level >= 8.0 { 1.0 } else { (8.0 - level) / 9.0 };
        for side in 0..6 {
            b.quads.push(Quad {
                at: corners(side, [0.0; 3], [1.0, top, 1.0]),
                uv: [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
                tex: t,
                side,
                cull: Some(side),
                tint: name == "water",
                shade: name == "water",
            });
        }
        b.clear = name == "water";
        return Ok(b);
    }
    for (k, v) in USUAL {
        props.entry(k).or_insert(v);
    }
    let state = jar.json(&format!("blockstates/{name}.json")).with_context(|| format!("no block '{name}'"))?;
    let first = |v: &Value| if v.is_array() { v[0].clone() } else { v.clone() };
    let mut parts = Vec::new();
    if let Some(variants) = state["variants"].as_object() {
        let score = |key: &str| {
            key.split(',')
                .filter_map(|p| p.split_once('='))
                .map(|(k, v)| {
                    if props.get(k) == Some(&v) {
                        1
                    } else if props.contains_key(k) {
                        -4
                    } else {
                        -(i32::from(v != "false"))
                    }
                })
                .sum::<i32>()
        };
        if let Some((_, v)) = variants.iter().rev().max_by_key(|(k, _)| score(k)) {
            parts.push(first(v));
        }
    }
    for p in state["multipart"].as_array().into_iter().flatten() {
        if fits(&p["when"], &props) {
            parts.push(first(&p["apply"]));
        }
    }
    for p in &parts {
        let m = model(jar, p["model"].as_str().unwrap_or_default())?;
        let turn = (p["x"].as_i64().unwrap_or(0), p["y"].as_i64().unwrap_or(0));
        for e in &m.elements {
            element(&m, e, turn, jar, tex, &mut b.quads);
        }
    }
    b.clear = b.quads.iter().any(|q| tex.half(q.tex));
    let holes = ["leaves", "glass", "ice", "spawner", "slime", "honey", "grate", "trapdoor", "door"];
    let see = b.clear || holes.iter().any(|w| name.contains(w)) && name != "packed_ice" && name != "blue_ice";
    let full = (0..6).all(|s| b.quads.iter().any(|q| q.cull == Some(s) && area(&q.at) > 0.99));
    b.solid = full && !see;
    let soft = b.quads.iter().all(|q| q.cull.is_none()) && b.quads.len() <= 10;
    if !soft && !name.contains("torch") && !name.contains("button") && !name.contains("sign") && name != "snow" {
        b.top = b.quads.iter().flat_map(|q| q.at).map(|p| p[1]).fold(0.0, f32::max).min(1.0);
    }
    if name == "snow" {
        b.top = b.quads.iter().flat_map(|q| q.at).map(|p| p[1]).fold(0.0, f32::max);
    }
    Ok(b)
}

fn area(q: &[V3; 4]) -> f32 {
    len(cross(sub(q[1], q[0]), sub(q[3], q[0])))
}

/// An item as a thin body: its picture, a pixel thick. A block item comes
/// as the block itself. Middle at 0.5, 0.5, 0.5.
pub fn item(jar: &Jar, name: &str, tex: &mut Textures) -> Result<(Vec<Quad>, bool)> {
    if !jar.has(&format!("textures/item/{name}.png")) && jar.has(&format!("blockstates/{name}.json")) {
        return Ok((block(jar, name, tex)?.quads, true));
    }
    let t = tex.get(jar, &format!("item/{name}"));
    let img = jar.image(&format!("textures/item/{name}.png")).with_context(|| format!("no item '{name}'"))?;
    let px = img.square(0, img.h.min(img.w), SIDE);
    let solid =
        |x: i32, y: i32| (0..16).contains(&x) && (0..16).contains(&y) && px[((y * 16 + x) * 4 + 3) as usize] > 25;
    let mut out = Vec::new();
    let mut put = |side: usize, a: V3, b: V3, uv: [f32; 4]| {
        out.push(Quad {
            at: corners(side, a, b),
            uv: [[uv[0], uv[1]], [uv[0], uv[3]], [uv[2], uv[3]], [uv[2], uv[1]]],
            tex: t,
            side,
            cull: None,
            tint: false,
            shade: true,
        });
    };
    let (z0, z1) = (7.5 / 16.0, 8.5 / 16.0);
    put(3, [0.0, 0.0, z0], [1.0, 1.0, z1], [0.0, 0.0, 1.0, 1.0]);
    put(2, [0.0, 0.0, z0], [1.0, 1.0, z1], [1.0, 0.0, 0.0, 1.0]);
    for y in 0..16 {
        for x in 0..16 {
            if !solid(x, y) {
                continue;
            }
            let (x0, y1) = (x as f32 / 16.0, 1.0 - y as f32 / 16.0);
            let (a, b) = ([x0, y1 - 0.0625, z0], [x0 + 0.0625, y1, z1]);
            let (u, v) = (x0 + 0.03, y as f32 / 16.0 + 0.03);
            let uv = [u, v, u + 0.002, v + 0.002];
            for (side, dx, dy) in [(1, 0, -1), (0, 0, 1), (4, -1, 0), (5, 1, 0)] {
                if !solid(x + dx, y + dy) {
                    put(side, a, b, uv);
                }
            }
        }
    }
    Ok((out, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_of_the_installed_game() {
        let Ok(jar) = Jar::find() else { return };
        let mut tex = Textures::default();
        let stone = block(&jar, "stone", &mut tex).unwrap();
        assert!(stone.solid && stone.quads.len() == 6 && stone.top == 1.0);
        let stairs = block(&jar, "oak_stairs[facing=east]", &mut tex).unwrap();
        assert!(!stairs.solid && stairs.quads.len() > 8);
        let flower = block(&jar, "poppy", &mut tex).unwrap();
        assert!(flower.top == 0.0 && !flower.solid);
        let fence = block(&jar, "oak_fence[east=true]", &mut tex).unwrap();
        assert!(fence.quads.len() > block(&jar, "oak_fence", &mut tex).unwrap().quads.len());
        assert!(block(&jar, "glass", &mut tex).unwrap().quads.len() == 6);
        for q in &stone.quads {
            assert_eq!(q.cull, Some(q.side));
        }
        assert!(item(&jar, "netherite_sword", &mut tex).unwrap().0.len() > 40);
        assert!(block(&jar, "no_such_block", &mut tex).is_err());
    }
}
