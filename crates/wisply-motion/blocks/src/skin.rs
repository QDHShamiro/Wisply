//! Skins: of players by name (loaded from Mojang once, then kept), from a
//! file, and of the game's own creatures.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use motion_media::fetch;
use serde_json::Value;

use crate::jar::{Image, Jar};

pub const SIDE: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Player,
    Slim,
    /// Thin arms and legs.
    Bones,
    Creeper,
    Ender,
    Villager,
    Pig,
    Cow,
    Wolf,
    /// The end crystal: a block that turns.
    Crystal,
    Dragon,
}

#[derive(Debug, Clone)]
pub struct Skin {
    pub rgba: Vec<u8>,
    pub body: Body,
    /// From before 1.8: the left arm and leg are those of the right.
    pub old: bool,
    pub eyes: Eyes,
    /// Pixels of the outer layer that stand out. Empty if it has none.
    pub up: Vec<bool>,
}

/// The left eye in the 8x8 face, in pixels from its top left corner. The right
/// one is its mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Eyes {
    pub row: u32,
    pub high: u32,
    pub left: u32,
    pub wide: u32,
    /// Column of the pupil.
    pub pupil: u32,
    /// Whether the skin has eyes of its own; a blank face gets dark ones.
    pub own: bool,
}

impl Default for Eyes {
    fn default() -> Self {
        Self { row: 4, high: 1, left: 1, wide: 2, pupil: 2, own: true }
    }
}

impl Eyes {
    const BLANK: Self = Self { row: 4, high: 2, left: 1, wide: 2, pupil: 2, own: false };

    /// Two pixels side by side, one light and one dark, the same on both sides
    /// of the face.
    fn find(face: impl Fn(u32, u32) -> [u8; 4]) -> Self {
        let light = |x: u32, y: u32| {
            let [r, g, b, _] = face(x, y).map(i32::from);
            (r * 3 + g * 6 + b) / 10
        };
        let even = |x: u32, y: u32| (light(x, y) - light(7 - x, y)).abs() < 45;
        let step = |x: u32, y: u32| if even(x, y) && even(x + 1, y) { light(x, y) - light(x + 1, y) } else { 0 };
        let best = (2..7)
            .flat_map(|y| [1, 0, 2].map(|x| (x, y)))
            .filter(|(x, y)| step(*x, *y).abs() > 50)
            .max_by_key(|(x, y)| step(*x, *y).abs() + if *x == 1 { 80 } else { 0 } + if *y > 3 { 20 } else { 0 });
        let Some((left, y)) = best else { return Self::BLANK };
        let side = step(left, y).signum();
        let like = |y: u32| step(left, y) * side > 50;
        let (row, high) = match (y > 2 && like(y - 1), y < 6 && like(y + 1)) {
            (true, _) => (y - 1, 2),
            (_, true) => (y, 2),
            _ => (y, 1),
        };
        Self { row, high, left, wide: 2, pupil: left + u32::from(side > 0), own: true }
    }
}

pub const MOBS: &[(&str, &str, Body)] = &[
    ("zombie", "entity/zombie/zombie", Body::Player),
    ("husk", "entity/zombie/husk", Body::Player),
    ("drowned", "entity/zombie/drowned", Body::Player),
    ("skeleton", "entity/skeleton/skeleton", Body::Bones),
    ("stray", "entity/skeleton/stray", Body::Bones),
    ("wither_skeleton", "entity/skeleton/wither_skeleton", Body::Bones),
    ("creeper", "entity/creeper/creeper", Body::Creeper),
    ("enderman", "entity/enderman/enderman", Body::Ender),
    ("villager", "entity/villager/villager", Body::Villager),
    ("pig", "entity/pig/temperate_pig", Body::Pig),
    ("cow", "entity/cow/temperate_cow", Body::Cow),
    ("wolf", "entity/wolf/wolf_tame", Body::Wolf),
    ("wild_wolf", "entity/wolf/wolf", Body::Wolf),
    ("crystal", "entity/end_crystal/end_crystal", Body::Crystal),
    ("dragon", "entity/enderdragon/dragon", Body::Dragon),
    ("steve", "entity/player/wide/steve", Body::Player),
    ("alex", "entity/player/slim/alex", Body::Slim),
    ("noor", "entity/player/slim/noor", Body::Slim),
    ("sunny", "entity/player/wide/sunny", Body::Player),
    ("ari", "entity/player/wide/ari", Body::Player),
    ("zuri", "entity/player/wide/zuri", Body::Player),
    ("kai", "entity/player/wide/kai", Body::Player),
];

pub fn mobs() -> String {
    MOBS.iter().map(|m| m.0).collect::<Vec<_>>().join(" ")
}

/// A picture on a 64x64 page.
pub fn page(img: &Image) -> Vec<u8> {
    paper(img, SIDE)
}

fn paper(img: &Image, side: u32) -> Vec<u8> {
    let k = (img.w / side).max(1);
    let mut out = vec![0; (side * side * 4) as usize];
    for y in 0..side.min(img.h / k) {
        for x in 0..side.min(img.w / k) {
            let i = ((y * side + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&img.at(x * k, y * k));
        }
    }
    out
}

/// All pages as large as the largest of them, and how large that is.
pub fn pages(all: &[Skin]) -> (Vec<Vec<u8>>, u32) {
    let large = all.iter().any(|s| s.rgba.len() as u32 > SIDE * SIDE * 4);
    let (side, k) = if large { (SIDE * 4, 4) } else { (SIDE, 1) };
    let grown = |px: &[u8]| -> Vec<u8> {
        (0..side * side)
            .flat_map(|i| {
                let from = ((i / side / k * SIDE + i % side / k) * 4) as usize;
                [px[from], px[from + 1], px[from + 2], px[from + 3]]
            })
            .collect()
    };
    let full = (side * side * 4) as usize;
    let out: Vec<_> = all.iter().map(|s| if s.rgba.len() == full { s.rgba.clone() } else { grown(&s.rgba) }).collect();
    (if out.is_empty() { vec![vec![0; full]] } else { out }, side)
}

fn skin(img: &Image, body: Body) -> Result<Skin> {
    if !img.w.is_multiple_of(SIDE) || img.w > 1024 || img.h * 2 < img.w || img.h > img.w {
        bail!("a skin is 64x64, this is {}x{}", img.w, img.h);
    }
    let rgba = page(img);
    let bones = body == Body::Bones;
    let mut out = Skin { body, old: img.h < img.w || bones, eyes: Eyes::default(), rgba, up: Vec::new() };
    if matches!(body, Body::Player | Body::Slim) {
        out.up = out.raised();
    }
    out.eyes = Eyes::find(|x, y| out.face(x, y));
    Ok(out)
}

impl Skin {
    fn px(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * SIDE + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    /// How far the outer layer of a part lies from the part itself on the page.
    pub fn over(uv: [f32; 2]) -> Option<[i32; 2]> {
        match uv.map(|v| v as i32) {
            [0, 0] => Some([32, 0]),
            [16, 16] | [40, 16] | [0, 16] => Some([0, 16]),
            [32, 48] => Some([16, 0]),
            [16, 48] => Some([-16, 0]),
            _ => None,
        }
    }

    pub fn stands(&self, x: i32, y: i32) -> bool {
        let inside = (0..SIDE as i32).contains(&x) && (0..SIDE as i32).contains(&y);
        inside && self.up.get((y * SIDE as i32 + x) as usize).is_some_and(|v| *v)
    }

    /// An outer layer that only repeats the part below it would make it thick
    /// and smooth, so then only what differs from its main colour stands out.
    fn raised(&self) -> Vec<bool> {
        let mut up = vec![false; (SIDE * SIDE) as usize];
        let far = |a: [u8; 4], b: [u8; 4]| (0..3).any(|i| a[i].abs_diff(b[i]) > 14);
        let parts: &[([u32; 2], [u32; 2])] = &[
            ([0, 0], [32, 16]),
            ([16, 16], [24, 16]),
            ([40, 16], [16, 16]),
            ([0, 16], [16, 16]),
            ([32, 48], [16, 16]),
            ([16, 48], [16, 16]),
        ];
        for ([u, v], [w, h]) in parts.iter().take(if self.old { 1 } else { 6 }) {
            let Some([dx, dy]) = Self::over([*u as f32, *v as f32]) else { continue };
            let seen: Vec<_> = (0..w * h)
                .map(|i| (u + i % w, v + i / w))
                .map(|(x, y)| (x, y, self.px(x, y), self.px(x.wrapping_add_signed(dx), y.wrapping_add_signed(dy))))
                .filter(|s| s.3[3] > 76)
                .collect();
            let same = seen.iter().filter(|s| !far(s.2, s.3)).count();
            let main = (same * 5 > seen.len() * 4)
                .then(|| seen.iter().map(|s| s.3).max_by_key(|c| seen.iter().filter(|s| !far(s.3, *c)).count()))
                .flatten();
            for (x, y, below, c) in seen {
                let (x, y) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                up[(y * SIDE + x) as usize] = main.is_none_or(|m| far(c, m) || far(c, below));
            }
        }
        up
    }

    /// Whether the hat covers this pixel of the face.
    pub fn hat(&self, x: u32, y: u32) -> bool {
        !self.old && self.px(40 + x, 8 + y)[3] > 128
    }

    /// The face as one sees it, with the hat over it.
    pub fn face(&self, x: u32, y: u32) -> [u8; 4] {
        let [r, g, b, _] = self.px(if self.hat(x, y) { 40 + x } else { 8 + x }, 8 + y);
        [r, g, b, 255]
    }
}

fn player(name: &str) -> Result<(PathBuf, bool)> {
    let dir = fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?.join("minecraft/skins");
    let key = name.to_lowercase();
    let (wide, slim) = (dir.join(format!("{key}.png")), dir.join(format!("{key}.slim.png")));
    if slim.is_file() {
        return Ok((slim, true));
    }
    if wide.is_file() {
        return Ok((wide, false));
    }
    let note = dir.join(format!("{key}.json"));
    let ask = |url: &str| -> Result<Value> {
        fetch::download(url, &note, 1 << 20)?;
        let v = serde_json::from_slice(&std::fs::read(&note)?);
        let _ = std::fs::remove_file(&note);
        Ok(v?)
    };
    let who = ask(&format!("https://api.mojang.com/users/profiles/minecraft/{name}"))
        .with_context(|| format!("no Minecraft player '{name}' | a name, a .png file or {}", mobs()))?;
    let id = who["id"].as_str().filter(|i| i.chars().all(|c| c.is_ascii_hexdigit())).context("no such player")?;
    let data = ask(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}"))?;
    let packed = data["properties"][0]["value"].as_str().context("the player has no skin")?;
    let text: Value = serde_json::from_slice(&unbase(packed))?;
    let s = &text["textures"]["SKIN"];
    let url = s["url"].as_str().context("the player has no skin")?.replacen("http://", "https://", 1);
    if !url.starts_with("https://textures.minecraft.net/") {
        bail!("the skin is not at Mojang");
    }
    let thin = s["metadata"]["model"] == "slim";
    let to = if thin { slim } else { wide };
    fetch::download(&url, &to, 1 << 20)?;
    Ok((to, thin))
}

fn unbase(text: &str) -> Vec<u8> {
    let (mut out, mut v, mut bits) = (Vec::new(), 0u32, 0);
    for c in text.bytes() {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        v = v << 6 | n as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((v >> bits) as u8);
        }
    }
    out
}

pub fn load(jar: &Jar, name: &str, base: &Path) -> Result<Skin> {
    if let Some((_, file, body)) = MOBS.iter().find(|m| m.0 == name) {
        let img = jar.image(&format!("textures/{file}.png"))?;
        if *body == Body::Dragon {
            return Ok(Skin {
                rgba: paper(&img, SIDE * 4),
                body: *body,
                old: true,
                eyes: Eyes::default(),
                up: Vec::new(),
            });
        }
        return skin(&img, *body);
    }
    if name.ends_with(".png") {
        let img = Image::read(&std::fs::read(base.join(name)).with_context(|| format!("no file {name}"))?)?;
        let clear = img.h == img.w && img.at(54 * img.w / 64, 20 * img.w / 64)[3] == 0;
        return skin(&img, if clear { Body::Slim } else { Body::Player });
    }
    if name.is_empty() || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("no skin '{name}' | a player name, a .png file or {}", mobs());
    }
    let (file, slim) = player(name)?;
    skin(&Image::read(&std::fs::read(file)?)?, if slim { Body::Slim } else { Body::Player })
}

/// Puts a collar of this colour on a wolf.
pub fn collar(jar: &Jar, s: &mut Skin, color: [u8; 3]) -> Result<()> {
    let over = page(&jar.image("textures/entity/wolf/wolf_collar.png")?);
    for (to, from) in s.rgba.as_chunks_mut::<4>().0.iter_mut().zip(over.as_chunks::<4>().0).filter(|(_, f)| f[3] > 0) {
        for i in 0..3 {
            to[i] = (from[i] as u32 * color[i] as u32 / 255) as u8;
        }
        to[3] = 255;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_base64() {
        assert_eq!(unbase("eyJhIjoxfQ=="), b"{\"a\":1}");
    }

    fn painted(rows: [&str; 8]) -> Eyes {
        Eyes::find(|x, y| match rows[y as usize].as_bytes()[x as usize] {
            b'w' => [250, 250, 250, 255],
            b'k' => [10, 10, 10, 255],
            b'b' => [60, 50, 140, 255],
            _ => [180, 130, 105, 255],
        })
    }

    #[test]
    fn finds_the_eyes_of_a_skin() {
        let steve =
            painted(["kkkkkkkk", "kkkkkkkk", "ksssssss", "ssssssss", "swbssbws", "sssbbsss", "sskkkkss", "ssssssss"]);
        assert_eq!(steve, Eyes::default());
        let mask =
            painted(["kkkkkkkk", "kkkkkkkk", "kkkkkkkk", "kkkkkkkk", "kkkkkkkk", "kwkwwkwk", "kwkwwkwk", "wwwwwwww"]);
        assert_eq!(mask, Eyes { row: 5, high: 2, ..Eyes::default() });
        assert_eq!(painted(["wwwwwwww"; 8]), Eyes::BLANK);
    }

    #[test]
    fn a_large_page_makes_all_pages_large() {
        let page = |side: u32, v: u8| Skin {
            rgba: vec![v; (side * side * 4) as usize],
            body: Body::Player,
            old: true,
            eyes: Eyes::default(),
            up: Vec::new(),
        };
        assert_eq!(pages(&[page(64, 9)]).1, 64);
        let (all, side) = pages(&[page(64, 9), page(256, 7)]);
        assert_eq!((side, all[0].len(), all[0][5000], all[1][5000]), (256, 256 * 256 * 4, 9, 7));
    }

    #[test]
    fn refuses_what_is_no_skin() {
        assert!(skin(&Image { w: 64, h: 64, rgba: vec![0; 64 * 64 * 4] }, Body::Player).is_ok());
        assert!(skin(&Image { w: 50, h: 50, rgba: vec![0; 10_000] }, Body::Player).is_err());
    }
}
