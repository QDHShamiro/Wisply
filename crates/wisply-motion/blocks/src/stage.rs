//! A whole scene, ready to be asked what it shows at any moment.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use crate::act::*;
use crate::figure::{self, Held, Look, Pose, SKIN};
use crate::fx::{self, Burst};
use crate::jar::Jar;
use crate::math::*;
use crate::model::{self, Textures};
use crate::shot::{self, Eye, Seen, Shot};
use crate::skin::{self, Body, Skin};
use crate::voice::Voice;
use crate::world::{Land, Vertex, WORLDS, World};

/// What stands before the file of a voice in the name of a `Noise`.
pub const VOICE: &str = "voice:";

/// A sound of the game at a second of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct Noise {
    pub at: f32,
    pub name: String,
    pub volume: f32,
}

pub(crate) struct Actor {
    name: String,
    skin: usize,
    size: f32,
    home: V3,
    yaw: f32,
    armor: Option<(u32, u32)>,
    glint: bool,
    held: [Option<usize>; 2],
    from: f32,
    moves: Vec<Move>,
    acts: Vec<Act>,
    poses: Vec<Key>,
    eyes: Option<[u8; 3]>,
    /// Thick brows in that colour.
    brows: Option<[u8; 3]>,
    /// Large clean eyes instead of those of the skin.
    big: bool,
    /// Its eyes shine.
    glow: bool,
    /// Page of the elytra on its back.
    wings: Option<u32>,
    /// Only the head lies there.
    bust: bool,
    tag: Option<Tag>,
}

/// A name over the head: its dots as x, y and length, in pixels.
struct Tag {
    dots: Vec<[f32; 3]>,
    wide: f32,
}

/// The wall at the end of the world.
#[derive(Debug, Clone, Copy)]
struct Border {
    a: f32,
    b: f32,
    x: f32,
    color: [u8; 3],
}

/// An item that falls and then turns on the ground.
struct Drop {
    item: usize,
    at: V3,
    t: f32,
}

/// A block that comes or goes during the scene.
struct Change {
    p: [i32; 3],
    id: u16,
    from: f32,
    to: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Like in the game.
    Vanilla,
    /// Like an animated short: joints, faces, warm sun, soft background.
    Film,
}

pub struct Stage {
    pub(crate) world: World,
    pub(crate) tex: Textures,
    pub(crate) skins: Vec<Skin>,
    pub style: Style,
    /// Hour of the day.
    pub hour: f32,
    pub(crate) rain: Option<&'static str>,
    actors: Vec<Actor>,
    items: Vec<Held>,
    shots: Vec<Shot>,
    bursts: Vec<Burst>,
    changes: Vec<Change>,
    quakes: Vec<(f32, f32)>,
    drops: Vec<Drop>,
    borders: Vec<Border>,
    /// Colour of the light beside the camera.
    pub(crate) key: Option<V3>,
    /// How long the film is lit, 1 is usual.
    pub(crate) exposure: f32,
    /// Where the sun stands: side and height in degrees.
    pub(crate) sun: Option<[f32; 2]>,
    /// How thick the air is, and its colour.
    pub(crate) haze: (f32, Option<V3>),
    /// Width to height of the picture between black bars.
    pub(crate) bars: f32,
    /// New poses a second; 0 is as many as there are pictures.
    poses: f32,
    /// Slow parts: from, until, how fast.
    slow: Vec<(f32, f32, f32)>,
    pub noises: Vec<Noise>,
    voices: Vec<Voice>,
    pub warnings: Vec<String>,
    seed: i32,
    pub length: f32,
}

const HEAD: &[&str] = &[
    "look", "time", "seed", "size", "weather", "steps", "light", "hills", "beyond", "sun", "haze", "bars", "poses",
    "exposure",
];

const COLORS: &[(&str, u32)] = &[
    ("blue", 0x2f8cff),
    ("green", 0x3df06a),
    ("red", 0xff3b3b),
    ("white", 0xf4f4f4),
    ("yellow", 0xffd83d),
    ("purple", 0xa64dff),
    ("pink", 0xff8fc0),
    ("orange", 0xff8a1f),
    ("black", 0x202024),
];

/// `#ff2d55` or a name as numbers.
fn color(v: &str) -> Result<[u8; 3]> {
    if let Some((_, n)) = COLORS.iter().find(|c| c.0 == v) {
        return Ok([(n >> 16) as u8, (n >> 8) as u8, *n as u8]);
    }
    let n = v.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
    let n = n.ok_or_else(|| {
        anyhow!("'{v}' is no colour like #ff2d55 | {}", COLORS.iter().map(|c| c.0).collect::<Vec<_>>().join(" "))
    })?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

const MOST_ACTORS: usize = 200;

pub fn around(yaw: f32) -> V3 {
    let (s, c) = yaw.to_radians().sin_cos();
    [s, 0.0, c]
}

fn yaw_to(a: V3, b: V3) -> f32 {
    (b[0] - a[0]).atan2(b[2] - a[2]).to_degrees()
}

fn turn(a: f32, b: f32, k: f32) -> f32 {
    a + ((b - a + 540.0).rem_euclid(360.0) - 180.0) * k
}

struct Order {
    at: f32,
    until: Option<f32>,
    who: usize,
    /// Number inside its group.
    nth: usize,
    line: Line,
    text: String,
}

impl Stage {
    /// Reads the lines of a scene that lasts `length` seconds. The first
    /// line names the world, the others say who is there and what happens.
    pub fn new(text: &str, length: f32, base: &Path) -> Result<Stage> {
        let jar = Jar::find()?;
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        let head = Line::read(lines.next().unwrap_or("plains"));
        head.only(HEAD)?;
        let seed = head.num("seed")?.unwrap_or(1.0) as i32;
        let radius = (head.num("size")?.unwrap_or(88.0) as i32).clamp(16, 160);
        let hour = match head.opts.get("time").map(String::as_str) {
            None | Some("day") => 10.0,
            Some("noon") => 12.0,
            Some("sunset") => 18.1,
            Some("sunrise" | "morning") => 6.6,
            Some("night") => 23.0,
            Some(v) => {
                num(v).map_err(|_| anyhow!("time={v} | day noon sunset night sunrise or an hour"))?.rem_euclid(24.0)
            }
        };
        let style = match head.opts.get("look").map(String::as_str) {
            None | Some("vanilla") => Style::Vanilla,
            Some("film") => Style::Film,
            Some(v) => bail!("look={v} | vanilla film"),
        };
        let rain = match head.opts.get("weather").map(String::as_str) {
            None | Some("clear") => None,
            Some("rain") => Some("rain"),
            Some("snow") => Some("snow"),
            Some(v) => bail!("weather={v} | clear rain snow"),
        };
        let kind = head.words.first().map_or("plains", String::as_str);
        if !WORLDS.contains(&kind) {
            bail!("no world '{kind}' | {} (own builds: a line build castle.schem 0,0,20)", WORLDS.join(" "));
        }
        let mut tex = Textures::default();
        tex.layers.push(vec![255; 1024]);
        let beyond = match head.opts.get("beyond") {
            None => None,
            Some(v) => {
                let (k, x) = v.split_once(':').ok_or_else(|| anyhow!("beyond={v} | like beyond=cherry:20"))?;
                if !["plains", "forest", "desert", "snow", "cherry", "flat"].contains(&k) {
                    bail!("beyond={v} | plains forest desert snow cherry flat");
                }
                Some((k.to_string(), num(x)? as i32))
            }
        };
        let sun = match head.opts.get("sun") {
            None => None,
            Some(v) => {
                let (side, high) = v.split_once(',').unwrap_or((v, "24"));
                let side = facing(side).ok_or_else(|| anyhow!("sun={v} | like sun=west,24: side and height"))?;
                Some([side, num(high)?.clamp(2.0, 90.0)])
            }
        };
        let haze = match head.opts.get("haze") {
            None => (if matches!(kind, "nether" | "end" | "cave") { 0.0 } else { 0.12 }, None),
            Some(v) => {
                let (k, c) = v.split_once(':').map_or((v.as_str(), None), |(k, c)| (k, Some(c)));
                let c = c.map(color).transpose()?.map(|c| c.map(|v| v as f32 / 255.0));
                (num(k)?.clamp(0.0, 3.0), c)
            }
        };
        let land = Land { hills: head.num("hills")?, beyond };
        let world = World::make(&jar, &mut tex, kind, seed, radius, &land)?;
        let mut s = Stage {
            world,
            tex,
            skins: Vec::new(),
            style,
            hour,
            rain,
            actors: Vec::new(),
            items: Vec::new(),
            shots: Vec::new(),
            bursts: Vec::new(),
            changes: Vec::new(),
            quakes: Vec::new(),
            drops: Vec::new(),
            borders: Vec::new(),
            key: head.opts.get("light").map(|v| color(v)).transpose()?.map(|c| c.map(|v| v as f32 / 255.0)),
            sun,
            haze,
            exposure: head.num("exposure")?.unwrap_or(1.0).clamp(0.1, 8.0),
            bars: head.num("bars")?.unwrap_or(0.0),
            poses: head.num("poses")?.unwrap_or(0.0).clamp(0.0, 60.0),
            slow: Vec::new(),
            noises: Vec::new(),
            voices: Vec::new(),
            warnings: Vec::new(),
            seed,
            length,
        };
        for name in ["sun", "moon/full_moon"] {
            s.tex.get(&jar, &format!("environment/celestial/{name}"));
        }
        let lines: Vec<&str> = lines.collect();
        let mut rest = Vec::new();
        for text in &lines {
            let l = Line::read(text);
            match s.scenery(&jar, &l, base) {
                Ok(true) => {}
                Ok(false) => rest.push((*text, l)),
                Err(e) => bail!("{text}: {e:#}"),
            }
        }
        let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
        let mut skins = HashMap::new();
        let mut later = Vec::new();
        for (text, l) in rest {
            if l.words[0] == "actor" {
                s.actor(&jar, &l, base, &mut groups, &mut skins).with_context(|| text.to_string())?;
            } else {
                later.push((text, l));
            }
        }
        s.greet();
        let mut orders = Vec::new();
        let mut busy: HashMap<usize, (f32, V3)> = HashMap::new();
        let mut world_end = 0.0f32;
        for (text, l) in later {
            let took = if l.words.get(1).map(String::as_str) == Some("say") {
                s.say(&l, base, &groups, &mut orders, &mut busy)
            } else {
                s.order(&jar, text, l, &groups, &mut orders, &mut busy, &mut world_end)
            };
            took.with_context(|| text.to_string())?;
        }
        orders.sort_by(|a: &Order, b| a.at.total_cmp(&b.at));
        for o in orders {
            let text = o.text.clone();
            s.act(&jar, o, &groups).context(text)?;
        }
        for a in &mut s.actors {
            a.poses.sort_by(|a, b| a.a.total_cmp(&b.a));
        }
        s.slow.sort_by(|a, b| a.0.total_cmp(&b.0));
        if s.slow.windows(2).any(|w| w[1].0 < w[0].1) {
            bail!("two slow parts overlap");
        }
        s.length = s.story(length);
        s.dig();
        s.world.relight();
        for b in &s.bursts {
            for f in fx::files(b.kind) {
                s.tex.get(&jar, f);
            }
        }
        if let Some(w) = rain {
            s.tex.get(&jar, if w == "rain" { "particle/splash_0" } else { "particle/generic_0" });
        }
        s.cut();
        if head.opts.get("steps").map(String::as_str) != Some("off") {
            s.walk_noises();
        }
        for i in 0..s.noises.len() {
            s.noises[i].at = s.shown(s.noises[i].at);
        }
        s.noises.retain(|n| n.at >= 0.0 && n.at < length);
        s.noises.sort_by(|a, b| a.at.total_cmp(&b.at));
        let end = s
            .actors
            .iter()
            .flat_map(|a| a.acts.iter().map(|x| x.a).chain(a.moves.iter().map(|m| m.a)))
            .fold(0.0, f32::max);
        let length = s.length;
        if end >= length {
            s.warnings.push(format!("something starts at {end:.1} s, the scene ends at {length:.1}"));
        }
        Ok(s)
    }

    /// The moment of the story at `t` of the video: slow parts take longer.
    pub(crate) fn story(&self, t: f32) -> f32 {
        let (mut left, mut at) = (t, 0.0);
        for (a, b, k) in &self.slow {
            if left <= a - at {
                break;
            }
            left -= a - at;
            let long = (b - a) / k;
            if left <= long {
                return a + left * k;
            }
            left -= long;
            at = *b;
        }
        at + left
    }

    /// When a moment of the story is seen in the video.
    fn shown(&self, t: f32) -> f32 {
        t + self.slow.iter().map(|(a, b, k)| (t.min(*b) - a).max(0.0) * (1.0 / k - 1.0)).sum::<f32>()
    }

    /// Lines that change the world before it starts.
    fn scenery(&mut self, jar: &Jar, l: &Line, base: &Path) -> Result<bool> {
        if l.opts.contains_key("at") {
            return Ok(false);
        }
        match l.words[0].as_str() {
            "build" => {
                l.only(&["turn"])?;
                let file = base.join(l.word(1, "a .schem, .litematic or .nbt file")?);
                let at = cell(l.words.get(2).map_or("0,0,0", String::as_str))?;
                let turn = l.num("turn")?.unwrap_or(0.0) as i32;
                let note = self.world.build(jar, &mut self.tex, &file, at, turn)?;
                if !note.is_empty() {
                    self.warnings.push(note);
                }
            }
            "house" | "lake" | "hall" | "vault" => {
                l.only(&["turn"])?;
                let at = cell(l.word(1, "a place, like house 0,0,-8")?)?;
                let turn = l.num("turn")?.unwrap_or(0.0) as i32;
                self.world.place(jar, &mut self.tex, &l.words[0], at, turn)?;
            }
            "border" => self.border(jar, l, 0.0, None)?,
            "tree" => {
                l.only(&[])?;
                let mut at = cell(l.word(2, "a place, like tree oak 5,8")?)?;
                at[1] = self.world.ground(at[0] as f32 + 0.5, at[2] as f32 + 0.5, 12.0).round() as i32;
                self.world.tree(jar, &mut self.tex, &l.words[1], at, self.seed)?;
            }
            "block" => {
                l.only(&[])?;
                let id = self.world.id(jar, &mut self.tex, l.word(1, "a block")?)?;
                l.word(2, "a place, like block lantern 2,0,3")?;
                for w in &l.words[2..] {
                    self.world.put(cell(w)?, id);
                }
            }
            "fill" => {
                l.only(&["hollow"])?;
                let id = self.world.id(jar, &mut self.tex, l.word(1, "a block")?)?;
                let (a, b) = (cell(l.word(2, "two corners")?)?, cell(l.word(3, "two corners")?)?);
                let size: i64 = (0..3).map(|i| ((a[i] - b[i]).abs() + 1) as i64).product();
                if size > 2_000_000 {
                    bail!("that is {size} blocks");
                }
                for y in a[1].min(b[1])..=a[1].max(b[1]) {
                    for z in a[2].min(b[2])..=a[2].max(b[2]) {
                        for x in a[0].min(b[0])..=a[0].max(b[0]) {
                            self.world.put([x, y, z], id);
                        }
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn actor(
        &mut self,
        jar: &Jar,
        l: &Line,
        base: &Path,
        groups: &mut HashMap<String, Vec<usize>>,
        skins: &mut HashMap<String, usize>,
    ) -> Result<()> {
        l.only(&[
            "skin", "at", "face", "hold", "off", "armor", "size", "count", "spread", "from", "glint", "eyes", "brows",
            "tag", "collar",
        ])?;
        let [glow, winged, bust, big] = ["glow", "elytra", "head", "big"].map(|k| l.words.iter().any(|w| w == k));
        let name = l.word(1, "a name")?.to_string();
        if groups.contains_key(&name)
            || ["shot", "fx", "boom", "block", "all", "camera", "border"].contains(&name.as_str())
        {
            bail!("the name {name} is taken");
        }
        let skin =
            l.opts.get("skin").cloned().unwrap_or_else(|| {
                if skin::mobs().split(' ').any(|m| m == name) { name.clone() } else { "steve".into() }
            });
        let collar = l.opts.get("collar").map(|v| color(v)).transpose()?;
        let key = collar.map_or(skin.clone(), |c| format!("{skin}{c:?}"));
        let index = match skins.get(&key) {
            Some(i) => *i,
            None => {
                let mut s = skin::load(jar, &skin, base)?;
                if s.body == Body::Wolf && skin == "wolf" {
                    skin::collar(jar, &mut s, collar.unwrap_or([176, 46, 38]))?;
                }
                self.skins.push(s);
                skins.insert(key, self.skins.len() - 1);
                self.skins.len() - 1
            }
        };
        let armor = match l.opts.get("armor") {
            None => None,
            Some(m) => {
                let mut page = |part: &str| -> Result<u32> {
                    let key = format!("{part}/{m}");
                    if let Some(i) = skins.get(&key) {
                        return Ok(*i as u32);
                    }
                    let img = jar.image(&format!("textures/entity/equipment/{part}/{m}.png")).map_err(|_| {
                        anyhow!("no armor '{m}' | leather chainmail iron gold diamond netherite copper")
                    })?;
                    self.skins.push(Skin {
                        rgba: skin::page(&img),
                        body: Body::Player,
                        old: true,
                        eyes: skin::Eyes::default(),
                        up: Vec::new(),
                    });
                    skins.insert(key, self.skins.len() - 1);
                    Ok(self.skins.len() as u32 - 1)
                };
                Some((page("humanoid")?, page("humanoid_leggings")?))
            }
        };
        let wings = match skins.get("wings") {
            Some(i) => Some(*i as u32),
            None if winged => {
                let img = jar.image("textures/entity/equipment/wings/elytra.png")?;
                self.skins.push(Skin {
                    rgba: skin::page(&img),
                    body: Body::Player,
                    old: true,
                    eyes: skin::Eyes::default(),
                    up: Vec::new(),
                });
                skins.insert("wings".into(), self.skins.len() - 1);
                Some(self.skins.len() as u32 - 1)
            }
            None => None,
        };
        let wings = wings.filter(|_| winged);
        let glint = l.opts.contains_key("glint") || l.words.iter().any(|w| w == "enchanted");
        let mut held = [None, None];
        for (i, key) in ["hold", "off"].iter().enumerate() {
            if let Some(v) = l.opts.get(*key) {
                held[i] = Some(self.item(jar, v, glint)?);
            }
        }
        let count = (l.num("count")?.unwrap_or(1.0) as usize).clamp(1, MOST_ACTORS);
        if self.actors.len() + count > MOST_ACTORS {
            bail!("{MOST_ACTORS} figures are the most");
        }
        let at = spot(l.opts.get("at").map_or("0,0", String::as_str))?;
        let spread = l.num("spread")?.unwrap_or((count as f32).sqrt() * 1.1);
        let yaw = match l.opts.get("face") {
            Some(v) => facing(v).ok_or_else(|| anyhow!("face={v} | north east south west or degrees"))?,
            None => f32::NAN,
        };
        let first = self.actors.len();
        for i in 0..count {
            let (mut x, mut z) = (at.x, at.z);
            if count > 1 {
                let r = spread * ((i as f32 + 0.5) / count as f32).sqrt();
                let a = i as f32 * 2.399_963 + self.seed as f32;
                (x, z) = (x + r * a.cos(), z + r * a.sin());
            }
            let y = at.y.unwrap_or_else(|| self.world.ground(x, z, 2.0));
            self.actors.push(Actor {
                name: if count > 1 { format!("{name}{}", i + 1) } else { name.clone() },
                skin: index,
                size: l.num("size")?.unwrap_or(1.0).clamp(0.1, 20.0),
                home: [x, y, z],
                yaw,
                armor,
                glint,
                held,
                from: l.num("from")?.unwrap_or(0.0),
                moves: Vec::new(),
                acts: Vec::new(),
                poses: Vec::new(),
                tag: l.opts.get("tag").map(|v| tag(jar, v)).transpose()?,
                eyes: l.opts.get("eyes").map(|v| color(v)).transpose()?.or(glow.then_some([255; 3])),
                brows: l.opts.get("brows").map(|v| color(v)).transpose()?,
                big,
                glow,
                wings,
                bust,
            });
            if count > 1 {
                groups.insert(format!("{name}{}", i + 1), vec![first + i]);
            }
        }
        groups.entry("all".into()).or_default().extend(first..first + count);
        groups.insert(name, (first..first + count).collect());
        Ok(())
    }

    /// `border x=12 color=blue`, later `border x=90 color=green at=3-8`.
    fn border(&mut self, jar: &Jar, l: &Line, a: f32, b: Option<f32>) -> Result<()> {
        l.only(&["x", "color", "at"])?;
        let old = self.borders.last().copied();
        let x = l.num("x")?.or(old.map(|o| o.x)).ok_or_else(|| anyhow!("border needs x=12"))?;
        let color = match l.opts.get("color") {
            Some(v) => color(v)?,
            None => old.map_or([47, 140, 255], |o| o.color),
        };
        self.tex.get(jar, "misc/forcefield");
        self.borders.push(Border { a, b: b.unwrap_or(a), x, color });
        Ok(())
    }

    /// The wall at `t`, as a triangle pair.
    fn wall(&self, out: &mut Vec<Vertex>, t: f32) {
        let Some(first) = self.borders.first().filter(|b| b.a <= t) else { return };
        let (mut x, mut c) = (first.x, first.color.map(f32::from));
        for b in self.borders[1..].iter().filter(|b| b.a <= t) {
            let k = if b.b > b.a { ((t - b.a) / (b.b - b.a)).clamp(0.0, 1.0) } else { 1.0 };
            x = lerp(x, b.x, k * k * (3.0 - 2.0 * k));
            c = mix(c, b.color.map(f32::from), smooth((t - b.a) / 0.5));
        }
        let (r, low, high) = (self.world.radius() as f32 * 1.1, -8.0, 130.0);
        let tex = self.tex.seen("misc/forcefield");
        let v = [[-r, high], [-r, low], [r, low], [r, high]].map(|[z, y]| Vertex {
            at: [x, y, z],
            uv: [z * 0.5, -y * 0.5],
            tex,
            color: [c[0] as u8, c[1] as u8, c[2] as u8, 215],
            light: [255, 255, 12, 0],
            gi: [0; 4],
        });
        out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
    }

    fn item(&mut self, jar: &Jar, name: &str, glint: bool) -> Result<usize> {
        let (name, glint) = match name.strip_suffix("+") {
            Some(n) => (n, true),
            None => (name, glint),
        };
        let (quads, block) = match name.strip_prefix("head:") {
            Some(who) => {
                let a = self.actors.iter().find(|a| a.name == who);
                let skin = a.ok_or_else(|| anyhow!("no figure '{who}' whose head one could hold"))?.skin;
                (figure::bust(&self.skins[skin], skin as u32), true)
            }
            None => model::item(jar, name, &mut self.tex)?,
        };
        let tool =
            ["sword", "axe", "shovel", "hoe", "stick", "rod", "mace", "trident", "bone", "spear", "torch", "bow"]
                .iter()
                .any(|w| name.contains(w));
        self.items.push(Held { quads, block, tool: tool && !block, glint });
        Ok(self.items.len() - 1)
    }

    /// Who was given no side to face looks at the others.
    fn greet(&mut self) {
        let at: Vec<V3> = self.actors.iter().map(|a| a.home).collect();
        for i in 0..self.actors.len() {
            if !self.actors[i].yaw.is_nan() {
                continue;
            }
            let base = self.actors[i].name.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
            let near = (0..at.len())
                .filter(|j| *j != i && self.actors[*j].name.trim_end_matches(|c: char| c.is_ascii_digit()) != base)
                .min_by(|a, b| len(sub(at[*a], at[i])).total_cmp(&len(sub(at[*b], at[i]))));
            self.actors[i].yaw = near.map_or(0.0, |j| yaw_to(at[i], at[j]));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn order(
        &mut self,
        jar: &Jar,
        text: &str,
        l: Line,
        groups: &HashMap<String, Vec<usize>>,
        orders: &mut Vec<Order>,
        busy: &mut HashMap<usize, (f32, V3)>,
        world_end: &mut f32,
    ) -> Result<()> {
        let start = |end: f32| -> Result<(f32, Option<f32>)> {
            Ok(match when(&l)? {
                When::Next(d) => (end + d, None),
                When::At(a, b) => (a, b),
            })
        };
        match l.words[0].as_str() {
            "shot" => {
                let last = self.shots.last().map_or(0.0, |s| if s.b < f32::MAX { s.b } else { s.a + 2.5 });
                let last = if self.shots.is_empty() { 0.0 } else { last };
                self.shots.push(shot::read(&l, last, &|n| groups.get(n).cloned())?);
                return Ok(());
            }
            "border" => {
                let (a, b) = start(*world_end)?;
                return self.border(jar, &l, a, b);
            }
            "slow" => {
                l.only(&["at"])?;
                let (a, b) = start(*world_end)?;
                let k = num(l.word(1, "how fast, like slow 0.3 at=4-4.5")?)?;
                let b = b.filter(|b| *b > a).ok_or_else(|| anyhow!("slow needs at=4-4.5"))?;
                if !(0.05..=1.0).contains(&k) {
                    bail!("slow goes from 0.05 to 1");
                }
                self.slow.push((a.max(0.0), b, k));
                return Ok(());
            }
            "boom" => {
                l.only(&["at", "size", "keep", "spare"])?;
                let spare = match l.opts.get("spare") {
                    Some(n) => groups.get(n).cloned().ok_or_else(|| anyhow!("'{n}' is nobody here"))?,
                    None => Vec::new(),
                };
                let (t, _) = start(*world_end)?;
                let p = spot(l.word(1, "a place")?)?;
                let y = p.y.unwrap_or_else(|| self.world.ground(p.x, p.z, 2.0) + 0.5);
                let size = l.num("size")?.unwrap_or(3.0).clamp(0.5, 12.0);
                self.boom([p.x, y, p.z], t, size, l.opts.contains_key("keep"), &spare);
                *world_end = t + 0.5;
                return Ok(());
            }
            "fx" => {
                l.only(&["at", "size"])?;
                let (t, _) = start(*world_end)?;
                let word = l.word(1, "a kind")?;
                let kind = fx::KINDS.iter().find(|k| **k == word && **k != "pieces");
                let kind = kind.ok_or_else(|| anyhow!("no fx '{word}' | {}", fx::KINDS.join(" ")))?;
                let p = spot(l.word(2, "a place")?)?;
                let y = p.y.unwrap_or_else(|| self.world.ground(p.x, p.z, 2.0) + 1.0);
                let t = if *kind == "petals" { t - 7.0 } else { t };
                self.burst(kind, [p.x, y, p.z], t, l.num("size")?.unwrap_or(1.0), None);
                return Ok(());
            }
            "drop" => {
                l.only(&["at"])?;
                let (t, _) = start(*world_end)?;
                let p = spot(l.word(2, "a place, like drop shield 1,0")?)?;
                let y = self.world.ground(p.x, p.z, 2.0);
                let item = self.item(jar, l.word(1, "an item")?, false)?;
                self.drops.push(Drop { item, at: [p.x, y, p.z], t });
                return Ok(());
            }
            "sound" => {
                l.only(&["at", "vol"])?;
                let (t, _) = start(*world_end)?;
                let volume = l.num("vol")?.unwrap_or(1.0);
                self.noises.push(Noise { at: t, name: l.word(1, "a sound of the game")?.into(), volume });
                return Ok(());
            }
            "block" | "fill" | "break" => {
                l.only(&["at"])?;
                let (t, until) = start(*world_end)?;
                let gone = l.words[0] == "break";
                let id = if gone { 0 } else { self.world.id(jar, &mut self.tex, l.word(1, "a block")?)? };
                let mut cells = Vec::new();
                let at = if gone { 1 } else { 2 };
                l.word(at, "a place")?;
                if l.words[0] == "fill" {
                    let (a, b) = (cell(&l.words[2])?, cell(l.word(3, "two corners")?)?);
                    for y in a[1].min(b[1])..=a[1].max(b[1]) {
                        for z in a[2].min(b[2])..=a[2].max(b[2]) {
                            for x in a[0].min(b[0])..=a[0].max(b[0]) {
                                cells.push([x, y, z]);
                            }
                        }
                        if cells.len() > 20_000 {
                            bail!("too many blocks at once");
                        }
                    }
                } else {
                    for w in &l.words[at..] {
                        cells.push(cell(w)?);
                    }
                }
                let n = cells.len() as f32;
                for (i, p) in cells.into_iter().enumerate() {
                    let t = until.map_or(t, |u| lerp(t, u, i as f32 / n));
                    if gone {
                        self.break_at(p, t, i % 3 == 0);
                    } else {
                        self.changes.push(Change { p, id, from: t, to: f32::MAX });
                        if i % 3 == 0 || n < 20.0 {
                            self.noise(t, &format!("block.{}.place", material(l.word(1, "")?)), 0.7);
                        }
                    }
                }
                *world_end = until.unwrap_or(t);
                return Ok(());
            }
            _ => {}
        }
        let who = groups.get(&l.words[0]).ok_or_else(|| {
            let mut names: Vec<&str> = groups.keys().map(String::as_str).filter(|n| *n != "all").collect();
            names.sort();
            names.truncate(12);
            anyhow!(
                "'{}' is nobody here | {} or shot boom slow drop fx sound block fill break build tree",
                l.words[0],
                names.join(" ")
            )
        })?;
        if l.words.get(1).map(String::as_str) == Some("pose") {
            for i in who {
                let last = self.actors[*i].poses.last().map_or(0.0, |k| k.b);
                let (a, b) = start(last)?;
                self.actors[*i].poses.push(Key::read(&l, a, b)?);
            }
            return Ok(());
        }
        l.only(&["at", "dist", "speed", "crit", "power"])?;
        let verb = l.word(1, "something to do")?;
        let Some((verb, usual)) = VERBS.iter().find(|v| v.0 == verb) else {
            bail!("nobody can '{verb}' | {}", verbs());
        };
        for (nth, i) in who.iter().enumerate() {
            let (end, here) = busy.get(i).copied().unwrap_or((self.actors[*i].from, self.actors[*i].home));
            let (mut a, b) = start(end)?;
            let many = who.len() > 1;
            if many {
                a += rnd(nth as i32, 3, self.seed) * 0.35;
            }
            let (mut last, mut place) = (b.unwrap_or(a + usual), here);
            if gait(verb).is_some() || *verb == "tp" {
                let to = l.word(2, "a place or a name")?;
                place = match groups.get(to) {
                    Some(o) => busy.get(&o[nth % o.len()]).map_or(self.actors[o[nth % o.len()]].home, |b| b.1),
                    None => {
                        let p = spot(to)?;
                        [p.x, p.y.unwrap_or(here[1]), p.z]
                    }
                };
                if b.is_none() && *verb != "tp" {
                    last = a + (len(sub(place, here)) / pace(verb)).max(0.2);
                }
            }
            busy.insert(*i, (last, place));
            orders.push(Order { at: a, until: Some(last), who: *i, nth, line: l.clone(), text: text.into() });
        }
        Ok(())
    }

    /// `luis say voice/1.wav at=2`: the sound and the mouth that goes with it.
    fn say(
        &mut self,
        l: &Line,
        base: &Path,
        groups: &HashMap<String, Vec<usize>>,
        orders: &mut Vec<Order>,
        busy: &mut HashMap<usize, (f32, V3)>,
    ) -> Result<()> {
        l.only(&["at", "vol"])?;
        let who = *groups.get(&l.words[0]).and_then(|g| g.first()).context("nobody here has that name")?;
        let file = base.join(l.word(2, "a .wav file")?);
        let (end, here) = busy.get(&who).copied().unwrap_or((self.actors[who].from, self.actors[who].home));
        let at = match when(l)? {
            When::Next(d) => end + d,
            When::At(a, _) => a,
        };
        let v = Voice::read(&file, who, at)?;
        let until = at + v.long();
        self.voices.push(v);
        let volume = l.num("vol")?.unwrap_or(1.0);
        self.noises.push(Noise { at, name: format!("{VOICE}{}", file.display()), volume });
        busy.insert(who, (until, here));
        let text = format!("{} talk at={at}-{until}", l.words[0]);
        orders.push(Order { at, until: Some(until), who, nth: 0, line: Line::read(&text), text });
        Ok(())
    }

    fn aim(&self, w: &str, nth: usize, t: f32, groups: &HashMap<String, Vec<usize>>) -> Result<Aim> {
        Ok(match w {
            "camera" => Aim::Camera,
            "ahead" => Aim::Ahead,
            _ if groups.contains_key(w) => {
                let g = &groups[w];
                let alive: Vec<usize> = g.iter().copied().filter(|i| !self.gone(*i, t)).collect();
                let g = if alive.is_empty() { g } else { &alive };
                Aim::Who(g[nth % g.len()])
            }
            _ if facing(w).is_some() && !w.contains(',') => Aim::Way(facing(w).unwrap_or(0.0)),
            _ => {
                let p = spot(w).map_err(|_| anyhow!("'{w}' is nobody and no place"))?;
                Aim::At([p.x, p.y.unwrap_or_else(|| self.world.ground(p.x, p.z, 2.0) + 1.0), p.z])
            }
        })
    }

    fn act(&mut self, jar: &Jar, o: Order, groups: &HashMap<String, Vec<usize>>) -> Result<()> {
        let (i, l, a) = (o.who, &o.line, o.at);
        let verb = VERBS.iter().find(|v| v.0 == l.words[1]).map_or("wait", |v| v.0);
        let mut b = o.until.unwrap_or(a);
        if gait(verb).is_some() || verb == "tp" {
            let gait = gait(verb).unwrap_or(Gait::Walk);
            let from = self.place(i, a);
            let word = l.word(2, "a place or a name")?;
            let mut to = match self.aim(word, o.nth, a, groups)? {
                Aim::Who(j) => {
                    let p = self.place(j, b);
                    let d = norm([from[0] - p[0], 0.0, from[2] - p[2]]);
                    add(p, mul(d, l.num("dist")?.unwrap_or(if gait == Gait::Back { 6.0 } else { 1.7 })))
                }
                Aim::At(p) => {
                    let s = spot(word)?;
                    let many = groups[&l.words[0]].len() > 1;
                    let off = if many {
                        let g = &groups[&l.words[0]];
                        let c = mul(g.iter().fold([0.0; 3], |m, j| add(m, self.actors[*j].home)), 1.0 / g.len() as f32);
                        sub(self.actors[i].home, c)
                    } else {
                        [0.0; 3]
                    };
                    [p[0] + off[0], s.y.unwrap_or(f32::NAN), p[2] + off[2]]
                }
                _ => bail!("needs a place or a name"),
            };
            if gait != Gait::Fly && verb != "tp" || to[1].is_nan() {
                to[1] = if to[1].is_nan() { self.world.ground(to[0], to[2], from[1] + 2.0) } else { to[1] };
            }
            let speed = l.num("speed")?.unwrap_or(1.0).clamp(0.05, 20.0);
            if !matches!(when(l)?, When::At(_, Some(_))) {
                b = a + (len(sub(to, from)) / pace(verb) / speed).max(0.15);
            }
            if verb == "tp" {
                b = a + 0.001;
                self.burst("portal", add(from, [0.0, 1.0, 0.0]), a, 1.0, None);
                self.burst("portal", add(to, [0.0, 1.0, 0.0]), a, 1.0, None);
                self.noise(a, "entity.enderman.teleport", 0.8);
            }
            self.actors[i].moves.push(Move { a, b, from, to, gait });
            return Ok(());
        }
        let mut aim = None;
        let mut item = None;
        let eye = |s: &Stage, t: f32| add(s.place(i, t), [0.0, 1.5, 0.0]);
        match verb {
            "hit" | "shoot" | "throw" | "look" | "face" | "point" | "mine" | "place" | "carry" | "present" => {
                let at = if matches!(verb, "throw" | "place") { 3 } else { 2 };
                if matches!(verb, "throw" | "place") {
                    item = Some(self.item(jar, l.word(2, "an item, then where")?, false)?);
                }
                let w = l.word(at, "someone or a place")?;
                aim = Some(self.aim(w, o.nth, a, groups)?);
                if verb == "hit"
                    && groups[&l.words[0]].len() == 1
                    && let Some(g) = groups.get(w)
                {
                    let me = self.place(i, a);
                    let far = |j: usize| len(sub(self.place(j, a), me));
                    let near = g
                        .iter()
                        .copied()
                        .filter(|j| *j != i && !self.gone(*j, a))
                        .min_by(|x, y| far(*x).total_cmp(&far(*y)));
                    aim = near.map(Aim::Who).or(aim);
                }
            }
            "hold" => item = Some(self.item(jar, l.word(2, "an item")?, self.actors[i].glint)?),
            "eat" => {
                let what = l.words.get(2).map_or("golden_apple", String::as_str);
                item = Some(self.item(jar, what, false)?);
            }
            _ => {}
        }
        let crit = l.words.iter().skip(2).any(|w| w == "crit") || l.opts.contains_key("crit");
        let power = l.num("power")?.unwrap_or(if crit { 1.5 } else { 1.0 }).clamp(0.0, 20.0);
        match verb {
            "hit" => {
                if crit && !self.actors[i].moves.iter().any(|m| m.gait == Gait::Fly && m.a <= a && m.b > a) {
                    self.actors[i].acts.push(Act { verb: "jump", a: a - 0.36, b: a + 0.24, aim: None, item: None });
                }
                let hit = a + 0.12;
                if let (Some(Aim::Who(j)), true) = (aim, l.words.iter().any(|w| w == "clash")) {
                    self.clash(i, j, hit, power);
                } else if let Some(Aim::Who(j)) = aim {
                    self.strike(i, j, hit, power, crit);
                } else {
                    self.noise(hit, "entity.player.attack.nodamage", 0.7);
                }
            }
            "shoot" => {
                self.noise(a + 1.0, "entity.arrow.shoot", 1.0);
                if let Some(Aim::Who(j)) = aim {
                    let far = len(sub(self.place(j, a + 1.0), self.place(i, a + 1.0)));
                    self.noise(a + 1.0 + far / 40.0, "entity.arrow.hit_player", 0.5);
                    self.strike(i, j, a + 1.0 + far / 40.0, power * 0.7, false);
                }
            }
            "throw" => {
                self.noise(a + 0.15, "entity.ender_pearl.throw", 0.8);
                // Only a pearl ends in a purple cloud, bread and swords just arrive.
                if let Some(aim) = aim.filter(|_| l.words.get(2).is_some_and(|w| w.contains("pearl"))) {
                    let to = self.point(aim, a + 0.9);
                    self.burst("portal", to, a + 0.9, 1.0, None);
                }
            }
            "jump" | "cheer" => {}
            "hurt" => {
                self.noise(a, "entity.player.hurt", 1.0);
                let p = eye(self, a);
                self.burst("damage", p, a, 1.0, None);
            }
            "die" => {
                let p = self.place(i, a + 0.95);
                self.burst("poof", add(p, [0.0, 0.4, 0.0]), a + 0.95, 1.0, None);
                let sound = self.cry(i, "death");
                self.noise(a, &sound, 1.0);
                b = f32::MAX;
            }
            "eat" => {
                let steps = ((b - a) / 0.22) as usize;
                for n in 1..steps.min(60) {
                    self.noise(a + n as f32 * 0.22, "entity.generic.eat", 0.5);
                }
                self.noise(b, "entity.player.burp", 0.5);
            }
            "totem" => {
                self.burst("totem", add(self.place(i, a), [0.0, 1.0, 0.0]), a, 1.0, None);
                self.noise(a, "item.totem.use", 1.0);
            }
            "mine" => {
                if let Some(Aim::At(p)) = aim {
                    let w = spot(l.word(2, "")?)?;
                    let c = [w.x.floor() as i32, w.y.unwrap_or(p[1] - 1.5).floor() as i32, w.z.floor() as i32];
                    let name = material(&self.world.get(c).name);
                    for n in 0..((b - a) / 0.25) as usize {
                        self.noise(a + n as f32 * 0.25, &format!("block.{name}.hit"), 0.35);
                        let side = add([c[0] as f32 + 0.5, c[1] as f32 + 0.6, c[2] as f32 + 0.5], [0.0; 3]);
                        let _ = side;
                    }
                    self.break_at(c, b, true);
                }
            }
            "place" => {
                let name = model::split(l.word(2, "")?).0.to_string();
                if let Some(Aim::At(_)) = aim {
                    let c = cell(l.word(3, "")?)?;
                    let id = self.world.id(jar, &mut self.tex, &name)?;
                    self.changes.push(Change { p: c, id, from: a + 0.15, to: f32::MAX });
                    self.noise(a + 0.15, &format!("block.{}.place", material(&name)), 0.8);
                }
            }
            _ => {}
        }
        if verb == "hold" {
            b = f32::MAX;
        }
        self.actors[i].acts.push(Act { verb, a, b, aim, item });
        Ok(())
    }

    fn cry(&self, i: usize, what: &str) -> String {
        let n = self.actors[i].name.trim_end_matches(|c: char| c.is_ascii_digit());
        let kind = self.skins[self.actors[i].skin].body;
        let name = match kind {
            Body::Creeper => "creeper",
            Body::Ender => "enderman",
            Body::Villager => "villager",
            Body::Pig => "pig",
            Body::Cow => "cow",
            Body::Wolf => "wolf",
            Body::Bones if n.contains("wither") => "wither_skeleton",
            Body::Bones => "skeleton",
            _ if ["zombie", "husk", "drowned"].contains(&n) => n,
            _ => "player",
        };
        format!("entity.{name}.{what}")
    }

    fn strike(&mut self, i: usize, j: usize, t: f32, power: f32, crit: bool) {
        let (p, q) = (self.place(i, t), self.place(j, t));
        let d = norm([q[0] - p[0], 0.0, q[2] - p[2]]);
        let chest = add(q, [0.0, 1.2, 0.0]);
        self.actors[j].acts.push(Act { verb: "hurt", a: t, b: t + 0.45, aim: None, item: None });
        self.burst("damage", chest, t, 1.0, None);
        if crit {
            self.burst("crit", chest, t, 1.0, None);
        } else {
            self.burst("sweep", sub(chest, mul(d, 0.7)), t, 1.0, None);
        }
        if self.actors[i].glint {
            self.burst("spark", chest, t, 1.0, None);
        }
        self.noise(t, if crit { "entity.player.attack.crit" } else { "entity.player.attack.strong" }, 1.0);
        let cry = self.cry(j, "hurt");
        self.noise(t + 0.02, &cry, 0.8);
        self.push(j, d, t, power);
        self.quakes.push((t, if crit { 0.5 } else { 0.25 }));
    }

    /// Two blades meet: nobody is hurt, both are thrown back.
    fn clash(&mut self, i: usize, j: usize, t: f32, power: f32) {
        if power <= 0.0 {
            return;
        }
        let (p, q) = (self.place(i, t), self.place(j, t));
        let d = norm([q[0] - p[0], 0.0, q[2] - p[2]]);
        self.burst("clash", add(mix(p, q, 0.5), [0.0, 1.25, 0.0]), t, 1.0, None);
        self.noise(t, "block.anvil.land", 0.45);
        self.noise(t, "item.shield.block", 1.0);
        self.noise(t, "item.trident.hit_ground", 1.0);
        self.push(j, d, t, power);
        self.push(i, mul(d, -1.0), t, power);
        self.quakes.push((t, 0.9));
    }

    fn push(&mut self, j: usize, d: V3, t: f32, power: f32) {
        if power <= 0.0 {
            return;
        }
        let from = self.place(j, t);
        let mut far = 0.0;
        for n in 1..=(power * 10.0) as i32 {
            let p = add(from, mul(d, n as f32 * 0.1));
            let c = |y: f32| [p[0].floor() as i32, (from[1] + y).floor() as i32, p[2].floor() as i32];
            if self.world.get(c(1.1)).top > 0.0 {
                break;
            }
            far = n as f32 * 0.1;
        }
        let mut to = add(from, mul(d, far));
        to[1] = self.world.ground(to[0], to[2], from[1] + 1.0);
        self.actors[j].moves.push(Move { a: t, b: t + 0.3 + power * 0.1, from, to, gait: Gait::Push });
    }

    fn boom(&mut self, p: V3, t: f32, size: f32, keep: bool, spare: &[usize]) {
        self.burst("boom", p, t, size / 2.0, None);
        self.burst("smoke", p, t + 0.15, size / 2.5, None);
        self.noise(t, "entity.generic.explode", 1.3);
        self.quakes.push((t, 1.0 + size * 0.35));
        for j in 0..self.actors.len() {
            let q = self.place(j, t);
            let d = sub(q, p);
            if len(d) < size * 1.8 && !spare.contains(&j) {
                let out = norm([d[0], 0.0, d[2]]);
                self.actors[j].acts.push(Act { verb: "hurt", a: t, b: t + 0.45, aim: None, item: None });
                self.push(j, out, t, (size * 1.8 - len(d)).clamp(0.5, 6.0));
            }
        }
        if keep {
            return;
        }
        let n = size.ceil() as i32;
        let c = p.map(|v| v.floor() as i32);
        let mut first = 0;
        for y in -n..=n {
            for z in -n..=n {
                for x in -n..=n {
                    let q = [c[0] + x, c[1] + y, c[2] + z];
                    let d = len([x as f32, y as f32 * 1.35, z as f32]);
                    if d < size * (0.72 + 0.35 * rnd(q[0] * 7 + q[1], q[2], self.seed))
                        && !self.world.get(q).quads.is_empty()
                    {
                        first += 1;
                        self.break_at(q, t, false);
                        if first % 4 == 0 {
                            self.pieces(q, t);
                        }
                    }
                }
            }
        }
    }

    fn pieces(&mut self, p: [i32; 3], t: f32) {
        let b = self.world.get(p);
        let Some(q) = b.quads.iter().find(|q| q.side == 1).or(b.quads.first()) else { return };
        let c = if q.tint && !b.name.contains("grass_block") { self.world.grass } else { [0.8; 3] };
        let tex = b.quads.iter().find(|q| q.side == 0).map_or(q.tex, |q| q.tex);
        self.burst("pieces", p.map(|v| v as f32 + 0.5), t, 1.0, Some((tex, c)));
    }

    fn break_at(&mut self, p: [i32; 3], t: f32, loud: bool) {
        if self.world.get(p).quads.is_empty() {
            if let Some(c) = self.changes.iter_mut().rev().find(|c| c.p == p && c.to == f32::MAX) {
                c.to = t;
            }
            return;
        }
        if loud {
            let name = material(&self.world.get(p).name);
            self.noise(t, &format!("block.{name}.break"), 0.8);
            self.pieces(p, t);
        }
        if !self.changes.iter().any(|c| c.p == p && c.from < 0.0) {
            self.changes.push(Change { p, id: self.world.id_at(p), from: -1.0, to: t });
        }
    }

    /// Takes the blocks that will change out of the still world.
    fn dig(&mut self) {
        for c in &self.changes {
            self.world.put(c.p, 0);
        }
    }

    fn burst(&mut self, kind: &'static str, at: V3, t: f32, size: f32, tex: Option<(u32, V3)>) {
        let seed = self.seed + self.bursts.len() as i32 * 13;
        self.bursts.push(Burst { kind, at, t, size, seed, tex });
    }

    fn noise(&mut self, at: f32, name: &str, volume: f32) {
        self.noises.push(Noise { at, name: name.into(), volume });
    }

    fn walk_noises(&mut self) {
        let mut out = Vec::new();
        for (i, a) in self.actors.iter().enumerate().take(12) {
            for m in a.moves.iter().filter(|m| matches!(m.gait, Gait::Walk | Gait::Run | Gait::Back)) {
                let steps = (m.far() / 1.9) as usize;
                for n in 0..steps.min(40) {
                    let want = (n as f32 + 0.6) / steps as f32;
                    let t =
                        (0..60).map(|k| lerp(m.a, m.b, k as f32 / 60.0)).find(|t| m.part(*t) >= want).unwrap_or(m.b);
                    let p = self.place(i, t);
                    let under = self.world.get([p[0].floor() as i32, (p[1] - 0.3).floor() as i32, p[2].floor() as i32]);
                    let what = material(&under.name);
                    out.push(Noise {
                        at: t,
                        name: format!("block.{what}.step"),
                        volume: if m.gait == Gait::Run { 0.28 } else { 0.2 },
                    });
                }
            }
        }
        out.truncate(160);
        self.noises.extend(out);
    }

    /// Where the feet are.
    fn place(&self, i: usize, t: f32) -> V3 {
        let a = &self.actors[i];
        let Some(m) = a.moves.iter().rev().find(|m| m.a <= t) else { return a.home };
        let k = m.part(t);
        let mut p = mix(m.from, m.to, k);
        match m.gait {
            Gait::Fly => {}
            Gait::Push => p[1] += (k * std::f32::consts::PI).sin() * (0.25 + m.far() * 0.12),
            _ if k >= 1.0 => p[1] = m.to[1],
            _ => {
                let d = mul(norm(sub([m.to[0], 0.0, m.to[2]], [m.from[0], 0.0, m.from[2]])), 0.3);
                let y = |s: f32| self.world.ground(p[0] + d[0] * s, p[2] + d[2] * s, p[1] + 0.7);
                p[1] = (y(-1.0) + y(-0.4) + y(0.4) + y(1.0)) / 4.0;
            }
        }
        p
    }

    fn gone(&self, i: usize, t: f32) -> bool {
        let a = &self.actors[i];
        if t < a.from {
            return true;
        }
        let died = a.acts.iter().any(|x| x.verb == "die" && t > x.a + 0.95);
        let last =
            a.acts.iter().filter(|x| matches!(x.verb, "hide" | "show") && x.a <= t).max_by(|x, y| x.a.total_cmp(&y.a));
        died || last.is_some_and(|x| x.verb == "hide")
    }

    fn point(&self, aim: Aim, t: f32) -> V3 {
        match aim {
            Aim::Who(j) => add(self.place(j, t), [0.0, self.tall(j) * 0.85, 0.0]),
            Aim::At(p) => p,
            _ => [0.0; 3],
        }
    }

    fn tall(&self, i: usize) -> f32 {
        let a = &self.actors[i];
        if a.bust {
            return a.size * 0.5;
        }
        a.size
            * match self.skins[a.skin].body {
                Body::Ender => 2.9,
                Body::Creeper => 1.6,
                Body::Pig => 0.9,
                Body::Cow => 1.4,
                Body::Wolf => 0.85,
                Body::Crystal => 2.0,
                _ => 1.8,
            }
    }

    fn way(&self, i: usize, aim: Aim, t: f32) -> f32 {
        match aim {
            Aim::Way(y) => y,
            Aim::Who(_) | Aim::At(_) => yaw_to(self.place(i, t), self.point(aim, t)),
            _ => self.actors[i].yaw,
        }
    }

    /// Side the body faces: the last thing that turned it, softly.
    fn yaw(&self, i: usize, t: f32) -> f32 {
        let a = &self.actors[i];
        let mut keys: Vec<(f32, f32, f32)> = Vec::new();
        for m in &a.moves {
            if m.a > t || m.gait == Gait::Push || m.far() < 0.05 || m.b - m.a < 0.01 {
                continue;
            }
            let y = yaw_to(m.from, m.to);
            keys.push((m.a, if m.gait == Gait::Back { y + 180.0 } else { y }, 0.25));
        }
        for x in &a.acts {
            if let Some(aim) = x.aim
                && matches!(x.verb, "hit" | "shoot" | "throw" | "face" | "mine" | "place" | "point")
                && x.a - 0.15 <= t
            {
                keys.push((x.a - 0.15, self.way(i, aim, t.min(x.b)), 0.2));
            }
        }
        keys.sort_by(|a, b| a.0.total_cmp(&b.0));
        keys.iter().fold(a.yaw, |y, (at, to, soft)| turn(y, *to, rise(t, *at, *soft)))
    }

    fn pose(&self, i: usize, t: f32, yaw: f32, camera: V3) -> Pose {
        let a = &self.actors[i];
        let film = self.style == Style::Film;
        let mut p = Pose::default();
        let seed = i as i32 * 17 + self.seed;
        let breath = (t * 1.9 + i as f32).sin();
        for (s, side) in [1.0, -1.0].into_iter().enumerate() {
            p.arm[s] = [breath * 1.6 * side, 0.0, 3.0 + breath.abs() * 1.5];
        }
        if film {
            p.elbow = [12.0; 2];
            p.stretch = breath * 0.006;
            p.blink = rnd((t * 6.0) as i32, seed, 41) < 0.035;
        }
        let body = self.skins[a.skin].body;
        if a.name.starts_with("zombie") || a.name.starts_with("husk") || a.name.starts_with("drowned") {
            p.arm = [[86.0 + breath * 3.0, 0.0, 0.0], [86.0 - breath * 3.0, 0.0, 0.0]];
        }
        let (mut gone, mut sits) = (0.0, 0.0);
        for m in a.moves.iter().filter(|m| m.a <= t) {
            let on = rise(t, m.a, 0.15).min(smooth((m.b - t) / 0.15));
            let way = gone + m.part(t) * m.far();
            gone = way;
            if on <= 0.0 || m.b - m.a < 0.05 {
                continue;
            }
            let (swing, pace_, lean) = match m.gait {
                Gait::Walk => (34.0, 2.2, 2.0),
                Gait::Run => (52.0, 1.9, 12.0),
                Gait::Sneak => (22.0, 2.6, 26.0),
                Gait::Back => (26.0, -2.2, -3.0),
                Gait::Fly => (4.0, 1.0, 6.0),
                Gait::Push => (0.0, 1.0, -14.0),
            };
            if m.gait == Gait::Fly && a.wings.is_some() {
                let d = sub(m.to, m.from);
                let steep = d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt().max(0.01)).to_degrees();
                p.tip[0] = lerp(p.tip[0], (84.0 - steep).clamp(20.0, 150.0), on);
                p.lift += 0.5 * on;
                p.head[0] -= 66.0 * on;
                p.arm = p.arm.map(|v| mix(v, [-16.0, 0.0, 14.0], on));
                p.leg = [[-4.0 + breath * 3.0, 0.0, 4.0], [-4.0 - breath * 3.0, 0.0, 4.0]].map(|v| mul(v, on));
                p.knee = [10.0 * on; 2];
                p.spread = on;
                continue;
            }
            if film && matches!(m.gait, Gait::Walk | Gait::Run | Gait::Back | Gait::Sneak) {
                p.stride(m.gait, way / a.size.max(0.3), on);
                continue;
            }
            let phase = (way * pace_ / a.size.max(0.3)).sin();
            let other = (way * pace_ / a.size.max(0.3)).cos();
            p.body[0] += lean * on;
            if m.gait == Gait::Push {
                p.arm = p.arm.map(|v| [v[0] + 38.0 * on, v[1], v[2] + 20.0 * on]);
                p.leg = [[24.0 * on, 0.0, 4.0 * on], [-14.0 * on, 0.0, 4.0 * on]];
                continue;
            }
            for (s, side) in [1.0f32, -1.0].into_iter().enumerate() {
                p.leg[s][0] += -phase * swing * side * on;
                if p.arm[s][0] < 60.0 {
                    p.arm[s][0] += phase * swing * 0.85 * side * on;
                }
                if film {
                    p.knee[s] = (other * side).max(0.0) * swing * 1.1 * on + 6.0 * on;
                    p.elbow[s] = lerp(12.0, if m.gait == Gait::Run { 78.0 } else { 26.0 }, on);
                }
            }
            if m.gait == Gait::Sneak {
                p.lift -= 0.12 * on;
            }
            if film && m.gait != Gait::Fly {
                p.lift += (phase.abs() - 0.5) * if m.gait == Gait::Run { 0.14 } else { 0.05 } * on;
                p.body[1] = phase * 9.0 * on;
            }
        }
        let eye = add(self.place(i, t), [0.0, self.tall(i) * 0.88, 0.0]);
        let mut gaze: Vec<(f32, Aim)> = a
            .acts
            .iter()
            .filter(|x| {
                x.a <= t && matches!(x.verb, "look" | "face" | "hit" | "shoot" | "throw" | "point" | "mine" | "place")
            })
            .filter_map(|x| Some((x.a, x.aim?)))
            .collect();
        gaze.extend(
            a.acts.iter().filter(|x| x.b <= t && matches!(x.verb, "mine" | "place")).map(|x| (x.b, Aim::Ahead)),
        );
        gaze.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut down, mut side) = (0.0, 0.0);
        for (at, aim) in gaze {
            let to = match aim {
                Aim::Ahead => None,
                Aim::Camera => Some(camera),
                Aim::Way(y) => Some(add(eye, around(y))),
                _ => Some(self.point(aim, t)),
            };
            let (d, s) = to.map_or((0.0, 0.0), |q| {
                let v = sub(q, eye);
                let flat = (v[0] * v[0] + v[2] * v[2]).sqrt();
                (-v[1].atan2(flat.max(0.05)).to_degrees(), turn(0.0, yaw_to(eye, q) - yaw, 1.0))
            });
            let k = rise(t, at, 0.22);
            (down, side) = (lerp(down, d.clamp(-65.0, 65.0), k), lerp(side, s.clamp(-75.0, 75.0), k));
        }
        p.head[0] += down;
        p.head[1] += side;
        for x in a.acts.iter().filter(|x| t >= x.a - 0.3 && (t < x.b || x.verb == "die")) {
            let since = t - x.a;
            let on = x.on(t, 0.18);
            let beat = |f: f32| (since * f * std::f32::consts::TAU).sin();
            let arm = |p: &mut Pose, s: usize, to: V3, bend: f32, k: f32| {
                p.arm[s] = mix(p.arm[s], to, k);
                p.elbow[s] = if film { lerp(p.elbow[s], bend, k) } else { 0.0 };
            };
            match x.verb {
                "hit" | "place" | "throw" if since > -0.3 => {
                    let wind = smooth((since + 0.25) / 0.2) * (1.0 - smooth((since - 0.02) / 0.1));
                    let down_ = smooth((since - 0.0) / 0.12) * (1.0 - smooth((since - 0.16) / 0.3));
                    let wind = if film { wind } else { wind * 0.25 };
                    if x.verb == "hit" {
                        p.brow = lerp(p.brow, 1.0, (wind + down_).min(1.0));
                    }
                    arm(&mut p, 0, [if film { 165.0 } else { 105.0 }, -18.0, 8.0], 50.0, wind);
                    arm(&mut p, 0, [42.0, 26.0, -6.0], 4.0, down_);
                    p.body[1] += -24.0 * wind + 30.0 * down_;
                    p.body[0] += if film { -6.0 * wind + 14.0 * down_ } else { 0.0 };
                    if film {
                        p.leg[0][0] -= 14.0 * (wind + down_).min(1.0);
                        p.leg[1][0] += 18.0 * (wind + down_).min(1.0);
                    }
                }
                "mine" => {
                    let k = (since / 0.25).fract();
                    arm(&mut p, 0, [95.0 - (k * std::f32::consts::PI).sin() * 55.0, 8.0, 0.0], 15.0, on);
                }
                "shoot" => {
                    let k = on * (1.0 - smooth((since - 1.15) / 0.15));
                    arm(&mut p, 0, [90.0 - down, 8.0 - side * 0.5, 0.0], 0.0, k);
                    arm(&mut p, 1, [90.0 - down, 38.0, 0.0], 40.0, k);
                }
                "jump" => {
                    let k = (since / 0.6).clamp(0.0, 1.0);
                    p.lift += 4.0 * k * (1.0 - k) * 1.15;
                    if film {
                        p.stretch += 0.07 * (1.0 - (k * 2.0 - 1.0).abs());
                        p.knee = [30.0 * (1.0 - k), 46.0 * (1.0 - k)];
                        p.leg[0][0] += 22.0 * (1.0 - k);
                        p.leg[1][0] += 30.0 * (1.0 - k);
                    }
                }
                "flip" => {
                    let k = smooth(since / (x.b - x.a).max(0.1)) * 360.0;
                    p.tip[0] += k;
                    p.lift += (1.0 - k.to_radians().cos()) * 0.9 * a.size;
                    if film {
                        p.knee = [70.0 * on, 70.0 * on];
                        p.leg = [[62.0 * on, 0.0, 3.0], [62.0 * on, 0.0, 3.0]];
                    }
                }
                "hurt" if since >= 0.0 => {
                    let k = on.max(0.0) * (1.0 - since / 0.5).max(0.0);
                    p.lid = lerp(p.lid, 0.75, k);
                    p.brow = lerp(p.brow, -0.6, k);
                    p.head[0] += if film { -22.0 * k } else { 0.0 };
                    p.body[0] += -10.0 * k;
                    p.stretch -= if film { 0.05 * k } else { 0.0 };
                }
                "die" if since >= 0.0 => {
                    let k = (since / 0.75).clamp(0.0, 1.0);
                    p.tip[1] = -90.0 * smooth(k * k.sqrt());
                    p.lift += 0.12 * k;
                }
                "eat" => arm(&mut p, 0, [88.0 + beat(4.5) * 6.0, 34.0, 0.0], 30.0, on),
                "block" => {
                    arm(&mut p, 1, [64.0, 38.0, 0.0], 40.0, on);
                    p.body[0] += 5.0 * on;
                }
                "totem" => {
                    arm(&mut p, 1, [112.0, 12.0, 0.0], 20.0, on);
                    p.head[0] -= 14.0 * on;
                }
                "talk" if since >= 0.0 => {
                    let word = noise(since * 2.3, 0.0, seed);
                    p.head[0] += (noise(since * 3.1, 1.0, seed) - 0.5) * 17.0 * on;
                    p.head[1] += (noise(since * 1.7, 2.0, seed) - 0.5) * 20.0 * on;
                    p.head[2] += (noise(since * 1.4, 7.0, seed) - 0.5) * 9.0 * on;
                    p.mouth = if film { (beat(4.6).abs() * (0.35 + word)).clamp(0.0, 1.0) * on } else { 0.0 };
                    if film || word > 0.45 {
                        let s = usize::from(noise(since * 0.8, 3.0, seed) > 0.5);
                        arm(&mut p, s, [30.0 + word * 42.0, 10.0, 10.0], 58.0, on * (0.35 + word * 0.65));
                    }
                }
                "wave" => arm(&mut p, 0, [168.0, 0.0, 18.0 + beat(2.2) * 20.0], 14.0, on),
                "point" => arm(&mut p, 0, [90.0 - down, -side * 0.6, 0.0], 0.0, on),
                "cheer" => {
                    let k = (since * 2.0).fract();
                    p.lift += 4.0 * k * (1.0 - k) * 0.5 * on;
                    for s in 0..2 {
                        arm(&mut p, s, [172.0 + beat(2.0) * 9.0, 0.0, 16.0], 10.0, on);
                    }
                    p.mouth = if film { 0.9 * on } else { 0.0 };
                }
                "nod" => p.head[0] += beat(2.0) * 15.0 * on,
                "no" => p.head[1] += beat(1.9) * 24.0 * on,
                "laugh" => {
                    p.head[0] -= (16.0 + beat(5.0) * 6.0) * on;
                    p.body[0] += beat(5.0) * 4.0 * on;
                    p.mouth = if film { 0.9 * on } else { 0.0 };
                }
                "think" => {
                    arm(&mut p, 0, [104.0, 26.0, 0.0], 62.0, on);
                    p.head[0] += 7.0 * on;
                    p.head[2] += 9.0 * on;
                }
                "angry" => {
                    p.brow = lerp(p.brow, 1.0, on);
                    p.lid = lerp(p.lid, 0.22, on);
                    p.head[0] += 6.0 * on;
                }
                "scared" => {
                    p.brow = lerp(p.brow, -0.9, on);
                    p.lid = lerp(p.lid, -0.6, on);
                    for s in 0..2 {
                        arm(&mut p, s, [72.0 + beat(9.0) * 4.0, 22.0, 6.0], 60.0, on);
                    }
                    p.body[0] -= 11.0 * on;
                    p.head[1] += beat(8.0) * 3.0 * on;
                    p.mouth = if film { 0.7 * on } else { 0.0 };
                }
                "sad" => {
                    p.brow = lerp(p.brow, -0.8, on);
                    p.lid = lerp(p.lid, 0.35, on);
                    p.head[0] += 34.0 * on;
                    p.body[0] += 12.0 * on;
                    for s in 0..2 {
                        arm(&mut p, s, [12.0, 0.0, 1.0], 4.0, on);
                    }
                }
                "sit" if body == Body::Wolf => {
                    p.knee[1] = on;
                    sits = on;
                }
                "sit" => {
                    let at = self.place(i, t);
                    let seat = [0.0, 0.6].into_iter().find_map(|d| {
                        let c = [at[0], at[1] - d + 0.01, at[2]].map(|v| v.floor() as i32);
                        let name = &self.world.get(c).name;
                        (name.contains("stairs") || name.contains("slab")).then_some(c[1] as f32 + 0.5)
                    });
                    p.leg = [[84.0 * on, 0.0, 9.0 * on], [84.0 * on, 0.0, 9.0 * on]];
                    p.lift += (seat.map_or(0.0, |y| y - at[1]) - 0.58 * a.size) * on;
                    p.knee = [if seat.is_some() && film { 80.0 * on } else { 0.0 }; 2];
                }
                "sleep" => {
                    p.tip[0] = -90.0 * on;
                    p.lift += 0.13 * on;
                    p.blink = film;
                }
                "dance" => {
                    p.lift += beat(2.0).abs() * 0.12 * on;
                    p.body[2] += beat(1.0) * 11.0 * on;
                    p.body[1] += beat(1.0) * 24.0 * on;
                    arm(&mut p, 0, [95.0 + beat(2.0) * 50.0, 0.0, 22.0], 50.0, on);
                    arm(&mut p, 1, [95.0 - beat(2.0) * 50.0, 0.0, 22.0], 50.0, on);
                }
                _ => {}
            }
        }
        let says = self.voices.iter().filter(|v| v.who == i && film).find_map(|v| v.mouth(t));
        if let Some([open, wide, _]) = says {
            (p.mouth, p.lips) = (open, wide * 2.0 - 1.0);
        }
        if !a.poses.is_empty() {
            let free = p.flat();
            let mut v = free;
            for key in a.poses.iter().take_while(|k| k.a <= t) {
                let k = if key.b - key.a < 0.02 { 1.0 } else { key.ease.at((t - key.a) / (key.b - key.a)) };
                if key.set.is_empty() {
                    v = std::array::from_fn(|i| lerp(v[i], free[i], k));
                }
                for (i, to) in &key.set {
                    v[*i] = lerp(v[*i], *to, k);
                }
            }
            p.fill(&v);
        }
        if film && a.big && !a.bust {
            let drift = |n: f32, speed: f32, far: f32| (noise(t * speed, n, seed) - 0.5) * 2.0 * far;
            p.head = add(p.head, [drift(21.0, 0.8, 2.0), drift(22.0, 0.6, 2.6), drift(23.0, 0.5, 1.8)]);
            p.body = add(p.body, [breath * 0.7, drift(24.0, 0.4, 1.4), drift(25.0, 0.35, 1.0)]);
            for (s, arm) in p.arm.iter_mut().enumerate() {
                *arm = add(*arm, [drift(26.0 + s as f32, 0.6, 2.2), 0.0, breath * 0.8]);
            }
            if let Some([open, _, loud]) = says {
                p.head[0] += 2.0 - loud * 7.0 + open * 2.2;
                p.body[0] -= loud * 2.0;
                p.brow -= loud * 0.18 * if p.brow > 0.2 { -1.0 } else { 1.0 };
            }
        }
        if !film {
            p.knee = [0.0; 2];
            p.elbow = [0.0; 2];
        }
        if body == Body::Wolf {
            p.knee[1] = sits;
            p.elbow[1] = (t * 11.0).sin() * 24.0 * (0.35 + noise(t * 0.7, 4.0, seed));
        }
        if body == Body::Crystal {
            p.head = [0.0, t * 60.0, 0.0];
        }
        if matches!(body, Body::Pig | Body::Cow | Body::Wolf) {
            p.head[1] = p.head[1].clamp(-40.0, 40.0);
        }
        p
    }

    /// Where the hands of somebody hold the head `i`, and how far it is there.
    fn carried(&self, i: usize, t: f32, eye: &Eye) -> Option<(Frame, f32)> {
        let by = |a: &Actor| {
            let mut all = a.acts.iter().filter(|x| matches!(x.verb, "carry" | "present") && x.aim == Some(Aim::Who(i)));
            all.rfind(|x| x.has(t)).map(|x| (x.a, x.verb == "carry"))
        };
        let (c, (since, inward)) = self.actors.iter().enumerate().find_map(|(c, a)| Some((c, by(a)?)))?;
        let (a, yaw) = (&self.actors[c], self.yaw(c, t));
        let look = Look {
            skin: &self.skins[a.skin],
            layer: 0,
            armor: None,
            held: [None; 2],
            light: [0; 2],
            hurt: 0.0,
            size: a.size,
            face: true,
            eyes: None,
            brows: None,
            big: false,
            glow: false,
            wings: None,
            bust: false,
            time: t,
        };
        let f = Frame::ID.moved(self.place(c, t)).rotated([0.0, yaw, 0.0]);
        let f = figure::between(f, &self.pose(c, t, yaw, eye.at), &look);
        Some((if inward { f.rotated([0.0, 180.0, 0.0]) } else { f }, rise(t, since, 0.12)))
    }

    fn seen(&self, i: usize, t: f32, tied: bool) -> Seen {
        let tall = self.tall(i);
        if tied {
            return Seen { eye: add(self.place(i, t), [0.0, tall * 0.9, 0.0]), yaw: self.yaw(i, t), tall };
        }
        let soft = (-3..=3).map(|k| self.place(i, (t + k as f32 * 0.09).max(0.0))).fold([0.0; 3], add);
        Seen { eye: add(mul(soft, 1.0 / 7.0), [0.0, tall * 0.9, 0.0]), yaw: self.yaw(i, t), tall }
    }

    fn who(&self, s: &Shot) -> Vec<usize> {
        if s.who.is_empty() && s.on.is_none() { (0..self.actors.len().min(12)).collect() } else { s.who.clone() }
    }

    fn blocked(&self, from: V3, to: V3) -> f32 {
        let d = sub(to, from);
        let n = (len(d) / 0.2).ceil().max(1.0) as i32;
        for i in 1..=n {
            let p = add(from, mul(d, i as f32 / n as f32));
            if self.world.full(p) {
                return (i - 1) as f32 / n as f32;
            }
        }
        1.0
    }

    /// Ends the shots, fills gaps and picks free sides.
    fn cut(&mut self) {
        if self.shots.is_empty() {
            let l = Line::read("shot orbit at=0");
            if let Ok(s) = shot::read(&l, 0.0, &|_| None) {
                self.shots.push(s);
            }
        }
        self.shots.sort_by(|a, b| a.a.total_cmp(&b.a));
        for i in 0..self.shots.len() {
            let next = self.shots.get(i + 1).map_or(self.length, |s| s.a);
            let s = &mut self.shots[i];
            s.b = if i + 1 == 0 { s.b } else { next.max(s.a + 0.01) };
        }
        self.shots[0].a = 0.0;
        for i in 0..self.shots.len() {
            let s = self.shots[i].clone();
            if s.path.is_some() || matches!(s.kind, "pov" | "top") {
                continue;
            }
            let score = |swing: f32| {
                let mut sum = 0.0;
                for k in [0.0, 0.5, 1.0] {
                    let t = lerp(s.a, s.b.min(self.length), k);
                    let (e, _) = self.raw_eye(&s, t, swing);
                    for j in self.who(&s).into_iter().take(4) {
                        sum += self.blocked(self.seen(j, t, false).eye, e.at);
                    }
                    sum += if self.who(&s).is_empty() { self.blocked(e.to, e.at) } else { 0.0 };
                }
                sum
            };
            let tries: &[f32] =
                if s.kind == "over" { &[0.0, 180.0] } else { &[0.0, 180.0, 30.0, -30.0, 150.0, 210.0, 75.0, -75.0] };
            let mut best = (score(0.0), 0.0);
            for w in &tries[1..] {
                let v = score(*w);
                if v > best.0 + 0.15 {
                    best = (v, *w);
                }
            }
            self.shots[i].swing = best.1;
        }
    }

    fn raw_eye(&self, s: &Shot, t: f32, swing: f32) -> (Eye, Vec<usize>) {
        let who = self.who(s);
        let now: Vec<Seen> = who.iter().map(|i| self.seen(*i, t, s.local)).collect();
        let first: Vec<Seen> = who
            .iter()
            .map(|i| self.seen(*i, s.a + if matches!(s.kind, "close" | "face") { 0.4 } else { 0.0 }, s.local))
            .collect();
        let long = (s.b.min(self.length) - s.a).max(0.01);
        (s.eye(((t - s.a) / long).clamp(0.0, 1.0), t, &now, &first, swing, 16.0 / 9.0), who)
    }

    /// Camera at `t`, and who must not be drawn because it looks out of
    /// their eyes.
    pub(crate) fn eye(&self, t: f32, aspect: f32) -> (Eye, Option<usize>) {
        let s = self.shots.iter().rev().find(|s| s.a <= t).unwrap_or(&self.shots[0]);
        let who = self.who(s);
        let now: Vec<Seen> = who.iter().map(|i| self.seen(*i, t, s.local)).collect();
        let first: Vec<Seen> = who
            .iter()
            .map(|i| self.seen(*i, s.a + if matches!(s.kind, "close" | "face") { 0.4 } else { 0.0 }, s.local))
            .collect();
        let long = (s.b.min(self.length) - s.a).max(0.01);
        let mut e = s.eye(((t - s.a) / long).clamp(0.0, 1.0), t, &now, &first, s.swing, aspect);
        if s.path.is_none() && s.kind != "pov" {
            let from = now.first().map_or(e.to, |n| n.eye);
            for from in [from, e.to] {
                let open = self.blocked(from, e.at);
                if open < 1.0 && !self.world.full(from) {
                    e.at = mix(from, e.at, (open - 0.06).max(0.15));
                }
            }
            let floor = self.world.ground(e.at[0], e.at[2], e.at[1] + 0.3);
            e.at[1] = e.at[1].max(floor + 0.22);
            for _ in 0..12 {
                if self.world.full(e.at) {
                    e.at[1] = e.at[1].floor() + 1.22;
                }
            }
        }
        for (at, power) in &self.quakes {
            let since = t - at;
            if (0.0..0.7).contains(&since) {
                let k = power * (-since * 7.0).exp() * 0.09;
                let w = |n: f32| (noise(since * 19.0, n, 5) - 0.5) * 2.0 * k;
                e.to = add(e.to, [w(1.0), w(4.0), w(9.0)]);
                e.roll += w(13.0) * 9.0;
            }
        }
        let hide = (s.kind == "pov").then(|| who.first().copied()).flatten();
        (e, hide)
    }

    /// Everything that moves, as triangles: solid ones and see-through ones.
    pub(crate) fn moving(&self, t: f32, eye: &Eye, hide: Option<usize>) -> (Vec<Vertex>, Vec<Vertex>) {
        let (mut out, mut clear) = (Vec::new(), Vec::new());
        let film = self.style == Style::Film;
        for (i, a) in self.actors.iter().enumerate() {
            if Some(i) == hide || self.gone(i, t) {
                continue;
            }
            let at = self.place(i, t);
            let held_at = if self.poses > 0.0 { (t * self.poses + 0.01).floor() / self.poses } else { t };
            let yaw = self.yaw(i, held_at);
            let pose = self.pose(i, held_at, yaw, eye.at);
            let mut held = a.held;
            for x in a.acts.iter().filter(|x| x.item.is_some() && x.a <= t && t < x.b) {
                match x.verb {
                    "throw" if t > x.a + 0.12 => {}
                    "place" if t > x.a + 0.3 => {}
                    _ => held[0] = x.item,
                }
            }
            let red = |v: &str| a.acts.iter().any(|x| x.verb == v && x.has(t));
            let f = Frame::ID.moved(at).rotated([0.0, yaw, 0.0]);
            let f = self.carried(i, t, eye).map_or(f, |(to, k)| {
                let to = to.moved([0.0, -0.235 * a.size, 0.0]);
                Frame { at: mix(f.at, to.at, k), ..if k > 0.5 { to } else { f } }
            });
            let look = Look {
                skin: &self.skins[a.skin],
                layer: a.skin as u32,
                armor: a.armor,
                held: held.map(|h| h.map(|h| &self.items[h])),
                light: self.world.light_at(add(at, [0.0, 1.0, 0.0])),
                hurt: if red("hurt") || red("die") { 1.0 } else { 0.0 },
                size: a.size,
                face: film,
                eyes: a.eyes,
                brows: a.brows,
                big: a.big,
                glow: a.glow,
                wings: a.wings,
                bust: a.bust,
                time: t + i as f32 * 0.7,
            };
            figure::draw(&mut out, f, &pose, &look);
            if film && let Some(x) = a.acts.iter().find(|x| x.verb == "hit" && x.a <= t && t < x.a + 0.3) {
                let mut old = None;
                let plain = Look { face: false, ..look };
                for n in 0..12 {
                    let then = t - n as f32 * 0.012;
                    if then < x.a - 0.03 {
                        break;
                    }
                    let yaw = self.yaw(i, then);
                    let feet = add(at, sub(self.place(i, then), self.place(i, t)));
                    let f = Frame::ID.moved(feet).rotated([0.0, yaw, 0.0]);
                    let blade = figure::draw(&mut Vec::new(), f, &self.pose(i, then, yaw, eye.at), &plain);
                    if let (Some((a, b)), Some((c, d))) = (blade, old) {
                        let fade = |n: i32| [255, 255, 255, ((1.0 - n as f32 / 12.0).powi(2) * 90.0) as u8];
                        let v = |at: V3, n: i32| Vertex {
                            at,
                            uv: [0.5; 2],
                            tex: 0,
                            color: fade(n),
                            light: [255, 255, 11, 0],
                            gi: [0; 4],
                        };
                        clear.extend([v(c, n - 1), v(d, n - 1), v(b, n), v(c, n - 1), v(b, n), v(a, n)]);
                    }
                    old = blade;
                }
            }
            if let Some(tag) = &a.tag {
                let d = norm(sub(at, eye.at));
                let right = norm(cross(d, [0.0, 1.0, 0.0]));
                let over = add(at, [0.0, self.tall(i) + 0.45 + pose.lift.max(-0.6), 0.0]);
                tag.draw(&mut clear, over, right);
            }
            if !film {
                let w = if matches!(self.skins[a.skin].body, Body::Cow | Body::Pig) { 0.7 } else { 0.5 } * a.size;
                let g = self.world.ground(at[0], at[2], at[1] + 0.3);
                let fade = (1.0 - (at[1] + pose.lift.max(0.0) - g) / 4.0).clamp(0.0, 1.0);
                disc(&mut clear, [at[0], g + 0.012, at[2]], w, fade);
            }
            for x in a.acts.iter().filter(|x| matches!(x.verb, "throw" | "shoot")) {
                self.flying(&mut out, i, x, t);
            }
        }
        for c in self.changes.iter().filter(|c| c.from <= t && t < c.to) {
            self.world.single(c.p, c.id, &mut out);
        }
        let d = norm(sub(eye.to, eye.at));
        let right = norm(cross(d, [0.0, 1.0, 0.0]));
        let up = cross(right, d);
        let tex = |n: &str| self.tex.seen(n);
        for b in &self.bursts {
            let p = b.at;
            let floor = self.world.ground(p[0], p[2], p[1] + 0.3);
            fx::draw(&mut out, b, t, right, up, &tex, floor, self.world.light_at(p));
        }
        for (n, d) in self.drops.iter().enumerate().filter(|(_, d)| d.t <= t) {
            let since = t - d.t;
            let k = (since / 0.45).min(1.0);
            let up = 0.28 + 4.0 * k * (1.0 - k) * 0.55 + (since * 2.4 + n as f32).sin() * 0.04;
            let light = self.world.light_at(add(d.at, [0.0, 0.5, 0.0]));
            let f = Frame::ID.moved(add(d.at, [0.0, up, 0.0]));
            let f = f.rotated([0.0, since * 70.0 + n as f32 * 77.0, 0.0]).scaled([0.5; 3]).moved([-0.5; 3]);
            for q in &self.items[d.item].quads {
                let v = [0, 1, 2, 3].map(|i| Vertex {
                    at: f.point(q.at[i]),
                    uv: q.uv[i],
                    tex: q.tex,
                    color: [255; 4],
                    light: [light[0] * 17, light[1] * 17, 7, 0],
                    gi: [0; 4],
                });
                out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
            }
        }
        self.wall(&mut clear, t);
        self.weather(&mut out, t, eye, right, up);
        (out, clear)
    }

    fn flying(&self, out: &mut Vec<Vertex>, i: usize, x: &Act, t: f32) {
        let Some(aim) = x.aim else { return };
        let (a, b) = if x.verb == "throw" {
            (x.a + 0.12, x.a + 0.9)
        } else {
            let far = len(sub(self.point(aim, x.a + 1.0), self.place(i, x.a + 1.0)));
            (x.a + 1.0, x.a + 1.0 + far / 40.0)
        };
        if t < a || t >= b {
            return;
        }
        let k = (t - a) / (b - a);
        let from = add(self.place(i, a), [0.0, 1.5, 0.0]);
        let to = self.point(aim, b);
        let high = if x.verb == "throw" { len(sub(to, from)) * 0.2 } else { 0.15 };
        let p = add(mix(from, to, k), [0.0, 4.0 * k * (1.0 - k) * high, 0.0]);
        let light = self.world.light_at(p);
        let light = [light[0] * 17, light[1] * 17, 7, 0];
        if x.verb == "shoot" {
            let d = norm(sub(to, from));
            let side = norm(cross(d, [0.0, 1.0, 0.0]));
            for w in [side, cross(side, d)] {
                let (e, w) = (mul(d, 0.45), mul(w, 0.05));
                let q = [add(sub(p, e), w), sub(sub(p, e), w), sub(add(p, e), w), add(add(p, e), w)];
                let v = q.map(|at| Vertex { at, uv: [0.5; 2], tex: 0, color: [120, 92, 62, 255], light, gi: [0; 4] });
                out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
            }
        } else if let Some(h) = x.item {
            let f = Frame::ID.moved(p).rotated([0.0, t * 700.0, 0.0]).scaled([0.4; 3]).moved([-0.5; 3]);
            for q in &self.items[h].quads {
                let v = [0, 1, 2, 3].map(|n| Vertex {
                    at: f.point(q.at[n]),
                    uv: q.uv[n],
                    tex: q.tex,
                    color: [255; 4],
                    light,
                    gi: [0; 4],
                });
                out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
            }
        }
    }

    fn weather(&self, out: &mut Vec<Vertex>, t: f32, eye: &Eye, right: V3, up: V3) {
        let land = self.world.beyond.as_ref().filter(|b| eye.at[0] >= b.1 as f32).map_or(&self.world.kind, |b| &b.0);
        let (count, fall, drift) = match (self.rain, land.as_str()) {
            (Some("rain"), _) => (1600, 17.0, 0.4),
            (Some(_), _) => (900, 1.5, 0.9),
            (None, "cherry") => (70, 0.8, 1.2),
            _ => return,
        };
        let rain = self.rain == Some("rain");
        for i in 0..count {
            let r = |k: i32| rnd(i, k, 900);
            let y = (r(1) * 14.0 - t * fall * (0.8 + 0.4 * r(2))).rem_euclid(14.0);
            let sway = (t * (0.6 + r(3)) + r(4) * 6.0).sin() * drift;
            let cellx = |v: f32, c: f32| (v * 28.0 - c).rem_euclid(28.0) - 14.0 + c;
            let p = [cellx(r(5), eye.at[0]) + sway, eye.at[1] - 5.0 + y, cellx(r(6), eye.at[2]) + sway * 0.6];
            if p[1] < self.world.ground(p[0], p[2], p[1] + 4.0) || len(sub(p, eye.at)) < 1.2 {
                continue;
            }
            let light = [235, 0, 6, 0];
            if rain {
                fx::sprite(out, p, 0.011, right, mul(up, 22.0), 0, [0.45, 0.58, 0.85], [0.0, 0.0, 1.0, 1.0], light);
            } else {
                let c = if self.rain.is_some() { [1.0; 3] } else { [0.96, 0.68, 0.8] };
                fx::sprite(out, p, 0.035, right, up, 0, c, [0.0, 0.0, 1.0, 1.0], light);
            }
        }
    }
}

/// The dots of a name in the letters of the game.
fn tag(jar: &Jar, name: &str) -> Result<Tag> {
    let img = jar.image("textures/font/ascii.png")?;
    let (cell, k) = (img.w / 16, (img.w / 128).max(1));
    let mut t = Tag { dots: Vec::new(), wide: 0.0 };
    for c in name.chars().take(24) {
        let n = if c.is_ascii_graphic() { c as u32 } else { 32 };
        let on = |x: u32, y: u32| {
            let p = img.at(n % 16 * cell + x * k, n / 16 * cell + y * k);
            p[3] > 127 && p[0] > 127
        };
        let wide = (0..8).rev().find(|x| (0..8).any(|y| on(*x, y))).map_or(3, |x| x + 1);
        for y in 0..8 {
            let mut x = 0;
            while x < wide {
                let long = (x..wide).take_while(|x| on(*x, y)).count() as u32;
                if long > 0 {
                    t.dots.push([t.wide + x as f32, y as f32, long as f32]);
                }
                x += long.max(1);
            }
        }
        t.wide += wide as f32 + 1.0;
    }
    Ok(t)
}

impl Tag {
    fn draw(&self, out: &mut Vec<Vertex>, p: V3, right: V3) {
        let mut put = |x: f32, y: f32, w: f32, h: f32, color: [u8; 4], side: u8| {
            let at =
                |x: f32, y: f32| add(add(p, mul(right, (x - self.wide / 2.0) * 0.025)), [0.0, (4.0 - y) * 0.025, 0.0]);
            let v = [at(x, y), at(x, y + h), at(x + w, y + h), at(x + w, y)].map(|at| Vertex {
                at,
                uv: [0.5; 2],
                tex: 0,
                color,
                light: [255, 255, side, 0],
                gi: [0; 4],
            });
            out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
        };
        put(-1.0, -1.0, self.wide + 1.0, 10.0, [0, 0, 0, 76], 9);
        for [x, y, w] in &self.dots {
            put(*x, *y, *w, 1.0, [255; 4], 11);
        }
    }
}

/// The round shadow the game draws under figures.
fn disc(out: &mut Vec<Vertex>, p: V3, r: f32, fade: f32) {
    for ring in 0..4 {
        let w = r * (1.0 - ring as f32 * 0.22);
        let n = 20;
        for i in 0..n {
            let a = |i: i32| {
                let v = i as f32 / n as f32 * std::f32::consts::TAU;
                [p[0] + v.sin() * w, p[1] + ring as f32 * 0.001, p[2] + v.cos() * w]
            };
            for at in [[p[0], p[1] + ring as f32 * 0.001, p[2]], a(i), a(i + 1)] {
                out.push(Vertex {
                    at,
                    uv: [0.5; 2],
                    tex: 0,
                    color: [0, 0, 0, (fade * 34.0) as u8],
                    light: [255, 255, 9, 0],
                    gi: [0; 4],
                });
            }
        }
    }
}

fn gait(verb: &str) -> Option<Gait> {
    Some(match verb {
        "walk" => Gait::Walk,
        "run" => Gait::Run,
        "sneak" => Gait::Sneak,
        "back" => Gait::Back,
        "fly" => Gait::Fly,
        _ => return None,
    })
}

/// Blocks a second.
fn pace(verb: &str) -> f32 {
    match verb {
        "run" => 5.6,
        "sneak" => 1.5,
        "back" => 3.0,
        "fly" => 9.0,
        _ => 4.3,
    }
}

/// Word for a block in the names of the game's sounds.
fn material(name: &str) -> &'static str {
    let has = |w: &[&str]| w.iter().any(|w| name.contains(w));
    match name {
        _ if has(&["grass", "leaves", "fern", "moss", "flower", "podzol", "mycelium", "vine"]) => "grass",
        _ if has(&["netherrack", "nylium"]) => "netherrack",
        _ if has(&["sand", "concrete_powder"]) && !name.contains("sandstone") => "sand",
        _ if has(&["dirt", "gravel", "clay", "mud", "farmland", "path"]) => "gravel",
        _ if has(&["snow"]) => "snow",
        _ if has(&["glass", "ice"]) => "glass",
        _ if has(&["wool", "carpet", "bed"]) => "wool",
        _ if has(&[
            "planks", "log", "wood", "chest", "door", "fence", "table", "barrel", "oak", "spruce", "birch", "cherry",
        ]) =>
        {
            "wood"
        }
        _ => "stone",
    }
}

pub(crate) fn is_skin(tex: u32) -> bool {
    tex & SKIN != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(text: &str) -> Option<Result<Stage>> {
        Jar::find().is_ok().then(|| Stage::new(text, 8.0, Path::new(".")))
    }

    #[test]
    fn a_fight_moves_hurts_and_sounds() {
        let Some(s) = stage(
            "plains\nactor a skin=steve at=-4,0 hold=netherite_sword\nactor b skin=alex at=3,0\na run b\na hit b crit\nb die",
        ) else {
            return;
        };
        let s = s.unwrap();
        assert!(len(sub(s.place(0, 0.0), s.place(1, 0.0))) > 6.9);
        let hit = s.noises.iter().find(|n| n.name == "entity.player.attack.crit").unwrap().at;
        assert!((len(sub(s.place(0, hit), s.place(1, hit))) - 1.7).abs() < 0.3);
        assert!(s.place(1, hit + 1.0)[0] > 4.0);
        assert!(s.actors[1].acts.iter().any(|x| x.verb == "hurt"));
        assert!((s.yaw(0, hit) - 90.0).abs() < 3.0 && (s.yaw(1, 0.0) + 90.0).abs() < 3.0);
        assert!(s.noises.iter().any(|n| n.name == "block.grass.step"));
    }

    #[test]
    fn a_boom_opens_the_ground_and_throws_who_is_near() {
        let Some(s) = stage("flat\nactor a skin=steve at=2,0\nboom 0,0,0 at=2 size=3") else { return };
        let s = s.unwrap();
        let (e, _) = s.eye(1.0, 1.7);
        let n = |t: f32| s.moving(t, &e, None).0.len();
        assert!(n(1.9) > n(7.9) && s.place(0, 4.0)[0] > 2.5);
    }

    #[test]
    fn slow_parts_take_longer() {
        let Ok(s) =
            Stage::new("flat size=16\nactor a\nslow 0.5 at=1-2\nsound block.bell.use at=3", 6.0, Path::new("."))
        else {
            return;
        };
        for (real, story) in [(0.5, 0.5), (2.0, 1.5), (3.0, 2.0), (4.0, 3.0)] {
            assert!((s.story(real) - story).abs() < 1e-4 && (s.shown(story) - real).abs() < 1e-4);
        }
        assert_eq!((s.length, s.noises[0].at), (5.0, 4.0));
    }

    #[test]
    fn a_pose_stays_until_it_is_let_go() {
        let text = "cave look=film\nactor a at=0,0 face=east\na pose arm=90,10,5 head=-20 at=0-0.01\na pose arm=40 at=1-2\na pose off at=3-3.5";
        let Some(s) = stage(text) else { return };
        let s = s.unwrap();
        let arm = |t: f32| s.pose(0, t, 90.0, [0.0; 3]).arm[0];
        assert_eq!(arm(0.0), [90.0, 10.0, 5.0]);
        assert_eq!(arm(2.5), [40.0, 10.0, 5.0]);
        assert!(arm(1.5)[0] > 45.0 && arm(1.5)[0] < 85.0);
        assert!(arm(4.0)[0].abs() < 5.0);
    }

    #[test]
    fn what_starts_with_the_scene_is_there_at_once() {
        let text = "flat look=film\nactor a at=0,0 face=north\nactor t head at=9,0,9\na face east at=0\na present t at=0-5\na sit at=0-5";
        let Some(s) = stage(text) else { return };
        let s = s.unwrap();
        let eye = s.eye(0.0, 1.7).0;
        assert_eq!(s.carried(1, 0.0, &eye).unwrap().1, 1.0);
        assert!((s.yaw(0, 0.0) - 90.0).abs() < 1.0);
        let leg = |t: f32| s.pose(0, t, 90.0, [0.0; 3]).leg[0][0];
        assert!((leg(0.0) - leg(0.6)).abs() < 3.0 && leg(0.0).abs() > 30.0, "{} {}", leg(0.0), leg(0.6));
    }

    #[test]
    fn a_tied_camera_goes_with_the_figure() {
        let text = "cave look=film\nactor a at=-20,0 face=east\na run 0,0 at=0-2\nshot free with=a from=0,1.5,2 on=0,1.5,0 at=0";
        let Some(s) = stage(text) else { return };
        let s = s.unwrap();
        for t in [0.3, 1.0, 1.7] {
            let (e, _) = s.eye(t, 1.78);
            let gap = e.at[0] - s.place(0, t)[0];
            assert!((gap - 2.0).abs() < 0.15, "{t}: {gap}");
        }
    }

    #[test]
    fn mistakes_are_named() {
        for (text, what) in [
            ("mars", "no world"),
            ("plains\nbob walk 1,1", "'bob' is nobody"),
            ("plains\nactor a\na swim 1,1", "nobody can 'swim'"),
            ("plains\nactor a\na hit b", "'b' is nobody"),
            ("plains\nactor a hat=red", "no option 'hat'"),
            ("plains\nactor a hold=banana", "no item 'banana'"),
            ("plains\nshot moon", "no shot"),
        ] {
            let Some(s) = stage(text) else { return };
            let e = format!("{:#}", s.err().unwrap());
            assert!(e.contains(what), "{text}: {e}");
        }
    }
}
