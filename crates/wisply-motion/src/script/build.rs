//! Builds a project from the lines of a script. Indented lines belong to
//! the line above them.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};
use motion_core::{
    Anim, Camera, Clip, Count, EffectRef, Paint, Project, ShapeKind, ShapeStyle, TextStyle, Track, TrackKind,
    TransitionRef, parse_color,
};
use motion_media::sfx::{Kind, Pan, Params, Spec};
use motion_plugins::{PluginKind, Registry};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::value::{anim, fill, num, parts, secs, split, words};
use crate::sound::Sound;
use crate::store::media_ref;
use crate::text_look;

pub struct Built {
    pub project: Project,
    pub scenes: usize,
    pub warnings: Vec<String>,
}

/// Seconds of quiet before, between and after spoken lines.
const BREATH: f64 = 0.25;
const MAX_LINES: usize = 20_000;
const MAX_DEPTH: usize = 8;

struct Node {
    no: usize,
    text: String,
    inside: Vec<Node>,
}

impl Node {
    fn again(&self) -> Node {
        Node { no: self.no, text: self.text.clone(), inside: self.inside.iter().map(Node::again).collect() }
    }
}

/// What is left of `long` seconds without the pauses.
fn kept(pauses: &[(f64, f64)], long: f64) -> Vec<(f64, f64)> {
    let (mut at, mut out) = (0.0, Vec::new());
    for &(a, b) in pauses.iter().chain([&(long, long)]) {
        if a - at > 0.08 {
            out.push((at, a.min(long)));
        }
        at = b.max(at);
    }
    out
}

type Vars = BTreeMap<String, String>;

/// LUFS of a video with music or speech, what video sites play at.
const USUAL_LOUDNESS: f64 = -14.0;

pub fn build(text: &str, base: &Path) -> Result<Built> {
    let lines: Vec<(usize, usize, &str)> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with("//"))
        .map(|(i, l)| {
            let indent = l.chars().take_while(|c| c.is_whitespace());
            (i + 1, indent.map(|c| if c == '\t' { 4 } else { 1 }).sum(), l.trim())
        })
        .collect();
    let mut at = 0;
    let nodes = tree(&lines, &mut at, 0, 0)?;
    let mut b = Builder {
        base,
        plugins: Registry::load(&[base.join("plugins")]),
        beat: None,
        lines: 0,
        auto_sounds: false,
        mastered: true,
        voice: "f1".into(),
        captions: None,
        names: BTreeMap::new(),
        built: Built {
            project: Project { tracks: Vec::new(), ..Project::with_size(1920, 1080, 60.0) },
            scenes: 0,
            warnings: Vec::new(),
        },
    };
    let mut main = Place { top: true, ..Place::default() };
    b.run(&nodes, &mut Vars::new(), &mut main)?;
    let end = main.end();
    for (no, line, mut clip) in std::mem::take(&mut main.music) {
        let room = end - clip.start;
        if room <= 0.0 && end > 0.0 {
            bail!("line {no}: {line}: starts after the video has ended");
        }
        if end > 0.0 {
            clip.duration = clip.duration.min(room);
        }
        main.put(TrackKind::Audio, clip);
    }
    b.built.project.camera = main.film();
    b.built.project.tracks = main.tracks();
    if let Some(style) = &b.captions {
        let words = crate::voice::spoken(base, &b.built.project);
        if words.is_empty() {
            bail!("captions need spoken lines | say \"Hello\" or talk file.mp4 (needs `setup whisper`)");
        }
        let mut ed = motion_core::Editor::new(b.built.project.clone());
        ed.edit(&motion_ai::captions::caption_ops(&b.built.project, &words, style))?;
        b.built.project = ed.project().clone();
        if let Some(t) = b.built.project.tracks.iter_mut().rfind(|t| t.kind == TrackKind::Video) {
            t.name = Some(crate::ai::CAPTION_TRACK.into());
            t.clips.iter_mut().enumerate().for_each(|(i, c)| c.id = format!("caption{}", i + 1));
        }
    }
    // Sounds alone stay as quiet as they were put.
    let full = nodes_use(&nodes, &["music", "say", "talk"]);
    let s = &mut b.built.project.settings;
    if b.mastered && full && s.loudness.is_none() {
        s.loudness = Some(USUAL_LOUDNESS);
    }
    if b.auto_sounds {
        for clips in crate::library::spread(crate::library::automatic(base, &b.built.project)?) {
            let id = b.built.project.next_track_id(TrackKind::Audio);
            b.built.project.tracks.push(Track {
                id,
                kind: TrackKind::Audio,
                name: None,
                muted: false,
                hidden: false,
                clips,
            });
        }
    }
    if b.built.project.duration() <= 0.0 {
        bail!("the script makes no picture | scene 3");
    }
    Ok(b.built)
}

fn nodes_use(nodes: &[Node], words: &[&str]) -> bool {
    nodes.iter().any(|n| n.text.split(' ').next().is_some_and(|w| words.contains(&w)) || nodes_use(&n.inside, words))
}

fn tree(lines: &[(usize, usize, &str)], at: &mut usize, indent: usize, depth: usize) -> Result<Vec<Node>> {
    let mut out: Vec<Node> = Vec::new();
    while let Some(&(no, i, text)) = lines.get(*at) {
        if i < indent {
            break;
        }
        if i > indent {
            let Some(last) = out.last_mut() else {
                bail!("line {no}: is indented but belongs to nothing");
            };
            if depth >= MAX_DEPTH * 2 {
                bail!("line {no}: too many levels");
            }
            last.inside = tree(lines, at, i, depth + 1)?;
            if lines.get(*at).is_some_and(|n| n.1 > indent) {
                bail!("line {}: indent it like the lines above", lines[*at].0);
            }
            continue;
        }
        *at += 1;
        out.push(Node { no, text: text.into(), inside: Vec::new() });
    }
    Ok(out)
}

/// The timeline lines go to: the video itself, a scene or a group.
#[derive(Default)]
struct Place {
    top: bool,
    /// Seconds a scene or group lasts.
    len: f64,
    /// Where the next scene begins.
    next: f64,
    /// Where the last spoken line ends.
    said: f64,
    depth: usize,
    prefix: String,
    scenes: Vec<Clip>,
    video: Vec<Vec<Clip>>,
    audio: Vec<Vec<Clip>>,
    music: Vec<(usize, String, Clip)>,
    camera: Option<Camera>,
    /// Layers that stay flat on the screen when a camera films the rest.
    flat: Vec<String>,
}

impl Place {
    fn end(&self) -> f64 {
        let all = self.scenes.iter().chain(self.video.iter().flatten());
        all.map(Clip::end).fold(0.0, f64::max)
    }

    /// Later lines lie on top, so a picture shares a track only with the
    /// one just below it.
    fn put(&mut self, kind: TrackKind, clip: Clip) {
        let free = |t: &&mut Vec<Clip>| {
            let clear = |c: &Clip| c.end() <= clip.start + 1e-6 || c.start >= clip.end() - 1e-6;
            t.iter().all(clear)
        };
        let list = match kind {
            TrackKind::Video => &mut self.video,
            TrackKind::Audio => &mut self.audio,
        };
        let found = match kind {
            TrackKind::Video => list.last_mut().filter(free),
            TrackKind::Audio => list.iter_mut().find(free),
        };
        match found {
            Some(t) => t.push(clip),
            None => list.push(vec![clip]),
        }
    }

    fn film(&mut self) -> Option<Camera> {
        let camera = self.camera.take()?;
        for c in self.video.iter_mut().flatten().filter(|c| !c.adjust && !self.flat.contains(&c.id)) {
            c.transform.three_d = true;
        }
        Some(camera)
    }

    fn tracks(self) -> Vec<Track> {
        let scenes = (!self.scenes.is_empty()).then_some(self.scenes);
        let video = scenes.into_iter().chain(self.video);
        let named = |kind, letter: &'static str| {
            move |(i, mut clips): (usize, Vec<Clip>)| {
                clips.sort_by(|a, b| a.start.total_cmp(&b.start));
                Track { id: format!("{letter}{}", i + 1), kind, name: None, muted: false, hidden: false, clips }
            }
        };
        let video = video.enumerate().map(named(TrackKind::Video, "v"));
        let audio = self.audio.into_iter().enumerate().map(named(TrackKind::Audio, "a"));
        video.chain(audio).collect()
    }
}

/// The words of a line: plain ones in order and `name=value` options.
struct Line {
    verb: String,
    plain: Vec<String>,
    opts: Vec<(String, String, Cell<bool>)>,
}

impl Line {
    fn read(text: &str) -> Result<Line> {
        let mut w = words(text)?.into_iter();
        let verb = w.next().unwrap_or_default();
        let (mut plain, mut opts) = (Vec::new(), Vec::new());
        for (i, word) in w.enumerate() {
            let content = i == 0 && matches!(verb.as_str(), "text" | "media" | "music" | "audio");
            match word.split_once('=') {
                Some((k, v)) if !content && !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase() || c == '_') => {
                    opts.push((k.to_string(), v.to_string(), Cell::new(false)));
                }
                _ => plain.push(word),
            }
        }
        Ok(Line { verb, plain, opts })
    }

    fn get(&self, key: &str) -> Option<&str> {
        let (_, v, used) = self.opts.iter().rev().find(|o| o.0 == key)?;
        used.set(true);
        Some(v)
    }

    fn num(&self, key: &str) -> Result<Option<f64>> {
        self.get(key).map(|v| num(v).context(key.to_string())).transpose()
    }

    fn first(&self, what: &str) -> Result<&str> {
        let w = self.plain.first().map(String::as_str);
        w.ok_or_else(|| anyhow!("{} needs {what}", self.verb))
    }

    fn done(&self) -> Result<()> {
        for (k, _, used) in &self.opts {
            if !used.get() && !self.opts.iter().any(|o| o.0 == *k && o.2.get()) {
                bail!("{} has no option '{k}'", self.verb);
            }
        }
        Ok(())
    }
}

struct Builder<'a> {
    base: &'a Path,
    plugins: Registry,
    beat: Option<f64>,
    lines: usize,
    auto_sounds: bool,
    /// False for `loud=off`.
    mastered: bool,
    voice: String,
    captions: Option<motion_ai::captions::CaptionStyle>,
    names: BTreeMap<String, usize>,
    built: Built,
}

impl Builder<'_> {
    fn run(&mut self, nodes: &[Node], vars: &mut Vars, place: &mut Place) -> Result<()> {
        for n in nodes {
            self.lines += 1;
            if self.lines > MAX_LINES {
                bail!("line {}: the script grows past {MAX_LINES} lines", n.no);
            }
            let inner = self.node(n, vars, place);
            inner.map_err(|e| {
                let text = format!("{e:#}");
                match text.starts_with("line ") {
                    true => anyhow!(text),
                    false => anyhow!("line {}: {}: {text}", n.no, n.text),
                }
            })?;
        }
        Ok(())
    }

    fn node(&mut self, n: &Node, vars: &mut Vars, place: &mut Place) -> Result<()> {
        let text = fill(&n.text, vars)?;
        if let Some(rest) = text.strip_prefix("let ") {
            let (k, v) = rest.split_once('=').ok_or_else(|| anyhow!("use let name = value"))?;
            vars.insert(k.trim().into(), v.trim().into());
            return Ok(());
        }
        let l = Line::read(&text)?;
        let holds = matches!(l.verb.as_str(), "scene" | "group" | "repeat" | "minecraft");
        if !holds && !n.inside.is_empty() {
            bail!("line {}: {} holds no lines, take the indent away", n.inside[0].no, l.verb);
        }
        match l.verb.as_str() {
            "repeat" => {
                let (name, count) = match &l.plain[..] {
                    [name, count] => (name.clone(), num(count)?),
                    [count] => ("i".into(), num(count)?),
                    _ => bail!("use repeat i 5"),
                };
                if !(0.0..=2000.0).contains(&count) {
                    bail!("repeat goes up to 2000");
                }
                l.done()?;
                let old = vars.get(&name).cloned();
                for i in 0..count as usize {
                    vars.insert(name.clone(), i.to_string());
                    self.run(&n.inside, vars, place)?;
                }
                match old {
                    Some(v) => vars.insert(name, v),
                    None => vars.remove(&name),
                };
                return Ok(());
            }
            "video" => self.video(&l, place)?,
            "scene" => self.scene(&l, n, vars, place)?,
            "talk" => self.talking(&l, n, vars, place)?,
            "music" | "audio" | "sfx" => self.sound(&l, n, place)?,
            "minecraft" => self.minecraft(&l, n, vars, place)?,
            "say" => self.say(&l, place)?,
            "voice" => {
                self.voice = l.first("a name, like f1")?.into();
            }
            "captions" => self.caption(&l, place)?,
            "camera" => self.camera(&l, place)?,
            _ => self.layer(&l, n, vars, place)?,
        }
        l.done()
    }

    fn video(&mut self, l: &Line, place: &Place) -> Result<()> {
        if !place.top || self.built.scenes > 0 || !place.video.is_empty() {
            bail!("video goes on the first line");
        }
        let s = &mut self.built.project.settings;
        for w in &l.plain {
            if let Some((a, b)) = w.split_once('x') {
                let side = |v: &str| {
                    let v: Option<u32> = v.parse().ok();
                    v.filter(|v| (16..=8192).contains(v) && v % 2 == 0)
                        .ok_or_else(|| anyhow!("'{w}' needs even sides from 16 to 8192"))
                };
                (s.width, s.height) = (side(a)?, side(b)?);
            } else {
                s.fps = num(w)?;
                if !(1.0..=240.0).contains(&s.fps) {
                    bail!("{w} frames a second | 1 to 240");
                }
            }
        }
        if let Some(c) = l.get("bg") {
            s.background = color(c)?;
        }
        match l.get("loud") {
            None => {}
            Some("off") => self.mastered = false,
            Some(v) => {
                let v = num(v)?;
                if !(-40.0..=-5.0).contains(&v) {
                    bail!("loud={v} | -40 to -5, or off");
                }
                s.loudness = Some(v);
            }
        }
        match l.get("blur") {
            None | Some("on") => {}
            Some("off") => s.motion_blur.on = false,
            Some(v) => s.motion_blur.angle = num(v)?,
        }
        if let Some(bpm) = l.num("bpm")? {
            if !(20.0..=400.0).contains(&bpm) {
                bail!("bpm={bpm} | 20 to 400");
            }
            self.beat = Some(60.0 / bpm);
        }
        Ok(())
    }

    /// A name that stays the same from build to build, so edits made by
    /// hand find their layer again.
    fn id(&mut self, l: &Line, place: &Place, kind: &str) -> Result<String> {
        let own = l.get("name").map(str::to_string);
        if let Some(n) = &own
            && (n.is_empty() || !n.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)))
        {
            bail!("name={n} | letters, digits, - and _");
        }
        let stem = format!("{}{}", place.prefix, own.as_deref().unwrap_or(kind));
        let count = self.names.entry(stem.clone()).or_default();
        *count += 1;
        Ok(match (*count, own) {
            (1, Some(_)) => stem,
            (n, _) => format!("{stem}{n}"),
        })
    }

    fn scene(&mut self, l: &Line, n: &Node, vars: &mut Vars, place: &mut Place) -> Result<()> {
        if !place.top {
            bail!("a scene cannot be inside another one | group");
        }
        let len = match l.first("its seconds, or auto for as long as it speaks")? {
            "auto" => self.talk(n, vars)?,
            len => secs(len, self.beat)?,
        };
        let len = length(len)?;
        let id = self.id(l, place, "scene")?;
        let mut clip = self.nest(l, n, vars, place, &id, (place.next, len))?;
        if let Some(c) = l.get("cut") {
            if place.scenes.is_empty() {
                bail!("the first scene has nothing to cut from | in=fade");
            }
            clip.transition = Some(self.transition(c)?);
        }
        self.look(l, &mut clip)?;
        place.next += len;
        place.scenes.push(clip);
        self.built.scenes += 1;
        Ok(())
    }

    /// A recording of someone speaking as a scene: the pauses are cut out and
    /// every second piece is a little closer.
    fn talking(&mut self, l: &Line, n: &Node, vars: &mut Vars, place: &mut Place) -> Result<()> {
        let name = l.first("a recording, like talk.mp4")?;
        let (src, info) = self.file(name)?;
        if !info.has_video || !info.has_audio {
            bail!("{name} needs picture and sound | media audio");
        }
        let from = l.get("from").map(|v| secs(v, self.beat)).transpose()?.unwrap_or(0.0);
        let most = (info.duration - from).max(0.0);
        let long = l.get("for").map(|v| secs(v, self.beat)).transpose()?.map_or(most, |f| f.min(most));
        let path = motion_media::resolve(self.base, &src);
        let pause = l.num("pause")?.unwrap_or(0.35);
        let pieces = match pause > 0.0 {
            true => {
                let pcm = motion_media::decode_mono(&path, 16_000, from, Some(long))?;
                let o = motion_ai::silence::SilenceOptions { threshold_db: None, min_silence: pause, pad: 0.1 };
                kept(&motion_ai::silence::detect(&pcm, 16_000, &o).ranges, long)
            }
            false => vec![(0.0, long)],
        };
        let len: f64 = pieces.iter().map(|p| p.1 - p.0).sum();
        if len < 0.1 {
            bail!("nobody speaks in {name} | pause=0 keeps everything");
        }
        crate::voice::hear(self.base, &src, l.get("lang"))?;
        let (zoom, x, y) = (l.num("zoom")?.unwrap_or(1.1), l.get("x").unwrap_or("0"), l.get("y").unwrap_or("0"));
        let (mut at, mut inside) = (0.0, Vec::new());
        for (i, (a, b)) in pieces.iter().enumerate() {
            let scale = if i % 2 == 1 { zoom } else { 1.0 };
            let (start, long) = (from + a, b - a);
            let text =
                format!("media \"{src}\" at={at:.4} from={start:.4} for={long:.4} fit=cover scale={scale} x={x} y={y}");
            inside.push(Node { no: n.no, text, inside: Vec::new() });
            at += long;
        }
        inside.extend(n.inside.iter().map(Node::again));
        let mut head = format!("scene {len:.4}");
        for k in ["bg", "cut", "fx", "name"] {
            if let Some(v) = l.get(k) {
                head += &format!(" {k}={v}");
            }
        }
        let scene = Node { no: n.no, text: head, inside };
        self.scene(&Line::read(&scene.text)?, &scene, vars, place)
    }

    /// A Minecraft scene: its lines go to the stage as they are, its sounds
    /// become clips of their own.
    fn minecraft(&mut self, l: &Line, n: &Node, vars: &mut Vars, place: &mut Place) -> Result<()> {
        let id = self.id(l, place, "minecraft")?;
        let (at, len) = self.when(l, place, None)?;
        let mut text = l.plain.first().cloned().unwrap_or_else(|| "plains".into());
        for k in [
            "look", "time", "seed", "size", "weather", "steps", "light", "hills", "beyond", "sun", "haze", "bars",
            "poses", "exposure",
        ] {
            if let Some(v) = l.get(k) {
                text += &format!(" {k}={v}");
            }
        }
        self.stage_lines(&n.inside, &mut vars.clone(), &mut text)?;
        let stage = motion_blocks::Stage::new(&text, len as f32, self.base)?;
        self.built.warnings.extend(stage.warnings.iter().map(|w| format!("{id}: {w}")));
        let gain = l.num("vol")?.unwrap_or(1.0);
        let mut missing = std::collections::BTreeSet::new();
        for (i, s) in stage.noises.iter().enumerate() {
            let voice = s.name.strip_prefix(motion_blocks::VOICE);
            if gain <= 0.0 && voice.is_none() {
                continue;
            }
            let found = voice.map_or_else(|| motion_blocks::sound(&s.name, i), |f| Ok(Some(f.into())));
            let file = match found {
                Ok(Some(f)) => f,
                Ok(None) => {
                    missing.insert(s.name.clone());
                    continue;
                }
                Err(e) => {
                    self.built.warnings.push(format!("{id}: no sounds of the game: {e:#}"));
                    break;
                }
            };
            let info = motion_media::probe(&file)?;
            let start = f64::from(s.at);
            let mut c = Clip::media(media_ref(self.base, &file), at + start, info.duration.min(len - start).max(0.02));
            c.id = format!("{id}-sound{}", i + 1);
            c.volume = Anim::Const(f64::from(s.volume) * if voice.is_some() { 1.0 } else { gain });
            place.put(TrackKind::Audio, c);
        }
        if !missing.is_empty() {
            let all: Vec<String> = missing.into_iter().collect();
            self.built.warnings.push(format!("{id}: the game has no sound {}", all.join(" ")));
        }
        let mut c = Clip::new(at, len);
        c.id = id;
        c.blocks = Some(text);
        self.look(l, &mut c)?;
        place.flat.push(c.id.clone());
        place.put(TrackKind::Video, c);
        Ok(())
    }

    fn stage_lines(&mut self, nodes: &[Node], vars: &mut Vars, out: &mut String) -> Result<()> {
        for n in nodes {
            self.lines += 1;
            if self.lines > MAX_LINES {
                bail!("line {}: the script grows past {MAX_LINES} lines", n.no);
            }
            let text = fill(&n.text, vars)?;
            if let Some((k, v)) = text.strip_prefix("let ").and_then(|r| r.split_once('=')) {
                vars.insert(k.trim().into(), v.trim().into());
            } else if let Some(rest) = text.strip_prefix("repeat ") {
                let (name, count) = rest.trim().split_once(' ').unwrap_or(("i", rest.trim()));
                for i in 0..num(count)?.clamp(0.0, 2000.0) as usize {
                    vars.insert(name.into(), i.to_string());
                    self.stage_lines(&n.inside, vars, out)?;
                }
            } else if !n.inside.is_empty() {
                bail!("line {}: this holds no lines, take the indent away", n.inside[0].no);
            } else {
                out.push('\n');
                out.push_str(&text);
            }
        }
        Ok(())
    }

    fn nest(
        &mut self,
        l: &Line,
        n: &Node,
        vars: &mut Vars,
        place: &Place,
        id: &str,
        (start, len): (f64, f64),
    ) -> Result<Clip> {
        if place.depth + 1 >= MAX_DEPTH {
            bail!("too many groups inside each other");
        }
        let mut inner = Place { len, depth: place.depth + 1, prefix: format!("{id}-"), ..Place::default() };
        if let Some(bg) = l.get("bg") {
            let mut c = Clip::new(0.0, len);
            c.id = format!("{id}-bg");
            self.ground(&mut c, bg)?;
            inner.flat.push(c.id.clone());
            inner.put(TrackKind::Video, c);
        }
        self.run(&n.inside, &mut vars.clone(), &mut inner)?;
        let mut clip = Clip::new(start, len);
        clip.id = id.into();
        clip.name = Some(id.into());
        clip.camera = inner.film();
        clip.scene = inner.tracks();
        if clip.scene.is_empty() {
            clip.color = Some("#00000000".into());
        }
        Ok(clip)
    }

    /// Films the lines around it. Its moves last as long as they do.
    fn camera(&self, l: &Line, place: &mut Place) -> Result<()> {
        if place.camera.is_some() {
            bail!("one camera is enough, give it moving values like orbit=-20>20");
        }
        let mut cam = Camera::default();
        for name in Camera::FIELDS {
            let Some(v) = l.get(name) else { continue };
            if place.top && v.contains('>') && !v.contains('@') {
                bail!("{name}={v} needs times outside a scene, like 0>20@0-3");
            }
            if let Some(a) = cam.field_mut(name) {
                *a = anim(v, if place.top { 1.0 } else { place.len }, self.beat).context(name)?;
            }
        }
        if let Some(e) = cam.problems().pop() {
            bail!("{e}");
        }
        place.camera = Some(cam);
        Ok(())
    }

    /// A colour or gradient over the whole picture.
    fn ground(&self, c: &mut Clip, paint: &str) -> Result<()> {
        if parse_color(paint).is_some() {
            c.color = Some(paint.into());
            return Ok(());
        }
        let s = &self.built.project.settings;
        let mut shape = ShapeStyle::new(ShapeKind::Rect);
        shape.width = Anim::Const(f64::from(s.width));
        shape.height = Anim::Const(f64::from(s.height));
        shape.fill = ink(paint)?;
        c.shape = Some(shape);
        Ok(())
    }

    /// `at=` and `for=` of a layer. `own` is how long it lasts by itself.
    fn when(&self, l: &Line, place: &Place, own: Option<f64>) -> Result<(f64, f64)> {
        let at = l.get("at").map(|v| secs(v, self.beat)).transpose()?.unwrap_or(0.0);
        if at < 0.0 {
            bail!("at={at} is before the start");
        }
        let given = l.get("for").map(|v| secs(v, self.beat)).transpose()?;
        if place.top {
            let len = given.or(own).ok_or_else(|| anyhow!("needs for=3 outside a scene"))?;
            return Ok((at, length(len)?));
        }
        let room = place.len - at;
        if room <= 0.0 {
            bail!("at={at} is after the end, this part lasts {} s", place.len);
        }
        let len = given.or(own).unwrap_or(room);
        Ok((at, length(len.min(room))?))
    }

    fn layer(&mut self, l: &Line, n: &Node, vars: &mut Vars, place: &mut Place) -> Result<()> {
        let verb = l.verb.as_str();
        if verb == "bars" {
            return self.bars(l, place);
        }
        if verb == "group" {
            let id = self.id(l, place, "group")?;
            let when = self.when(l, place, None)?;
            let mut c = self.nest(l, n, vars, place, &id, when)?;
            self.look(l, &mut c)?;
            if l.plain.iter().any(|w| w == "flat") {
                place.flat.push(c.id.clone());
            }
            place.put(TrackKind::Video, c);
            return Ok(());
        }
        let shape = ShapeKind::parse(verb);
        let kind = shape.map_or(verb, |_| verb);
        if shape.is_none() && !matches!(verb, "text" | "count" | "media" | "bg" | "adjust") {
            bail!(
                "unknown word '{verb}' | video scene minecraft talk group repeat let camera text count bars media bg \
                 adjust rect ellipse line star polygon pie music audio sfx"
            );
        }
        let id = self.id(l, place, kind)?;
        let mut file = None;
        if verb == "media" {
            file = Some(self.file(l.first("a file")?)?);
        }
        let speed = l.num("speed")?.unwrap_or(1.0);
        if speed <= 0.0 {
            bail!("speed must be above 0");
        }
        let from = l.get("from").map(|v| secs(v, None)).transpose()?.unwrap_or(0.0);
        let own = match &file {
            Some((_, info)) if info.duration > 0.0 && !info.still => {
                let left = (info.duration - from) / speed;
                if left <= 0.0 {
                    bail!("from={from} is after the end, the file lasts {:.2} s", info.duration);
                }
                Some(left)
            }
            _ => None,
        };
        let (at, mut len) = self.when(l, place, own)?;
        if let Some(own) = own
            && len > own + 0.01
        {
            self.built.warnings.push(format!("{id}: the file ends after {own:.2} s, not {len:.2}"));
            len = own;
        }
        let mut c = Clip::new(at, len);
        c.id = id;
        match (verb, shape) {
            ("media", _) => {
                let (src, _) = file.ok_or_else(|| anyhow!("media needs a file"))?;
                c.src = Some(src);
                c.in_point = from;
                c.speed = Anim::Const(speed);
                c.transform.fit = l.get("fit").map(|v| word("fit", v)).transpose()?.unwrap_or_default();
                if let Some(v) = l.get("vol") {
                    c.volume = anim(v, len, self.beat)?;
                }
                c.muted = l.plain.iter().any(|w| w == "mute");
                let cut = l.plain.iter().skip(1).find(|w| matches!(w.as_str(), "cutout" | "object"));
                if let Some(w) = cut {
                    crate::cutout::apply(self.base, &mut c, w == "object")?;
                }
            }
            ("bg", _) => self.ground(&mut c, l.first("a colour")?)?,
            ("adjust", _) => c.adjust = true,
            (_, Some(kind)) => c.shape = Some(self.shape(l, kind, len)?),
            _ => c.text = Some(self.text(l, len)?),
        }
        self.look(l, &mut c)?;
        let words = l.plain.iter().skip(usize::from(matches!(verb, "text" | "count" | "media")));
        if verb == "bg" || words.into_iter().any(|w| w == "flat") {
            place.flat.push(c.id.clone());
        }
        place.put(TrackKind::Video, c);
        Ok(())
    }

    fn file(&self, name: &str) -> Result<(String, motion_media::MediaInfo)> {
        let path = motion_media::resolve(self.base, name);
        let info = motion_media::probe(&path)?;
        Ok((media_ref(self.base, &path), info))
    }

    fn text(&self, l: &Line, len: f64) -> Result<TextStyle> {
        let s = &self.built.project.settings;
        let counting = l.verb == "count";
        let content = match counting {
            true => l.plain.get(1).map_or("{}", String::as_str),
            false => l.first("its words in quotes")?,
        };
        let mut t = TextStyle::new(content.to_string());
        t.size = l.num("size")?.unwrap_or((f64::from(s.height) * 0.07).round());
        if !(1.0..=4000.0).contains(&t.size) {
            bail!("size={} | 1 to 4000", t.size);
        }
        t.max_width = l.num("wrap")?.unwrap_or((f64::from(s.width) * 0.88).round());
        if counting {
            if !content.contains("{}") {
                bail!("the words need {{}} where the number goes, like \"{{}} users\"");
            }
            t.count = Some(Count {
                value: anim(l.first("its numbers, like 0>500")?, len, self.beat)?,
                decimals: l.num("digits")?.unwrap_or(0.0).clamp(0.0, 9.0) as u8,
                group: l.get("group").unwrap_or(",").into(),
            });
        }
        if let Some(f) = l.get("font") {
            t.font = f.into();
        }
        if let Some(c) = l.get("color") {
            t.color = color(c)?;
        }
        if let Some(v) = l.get("fill") {
            t.fill = text_look::fill(v)?;
        }
        if let Some(v) = l.get("outline") {
            let (c, w) = v.split_once(',').unwrap_or((v, ""));
            t.outline = Some(color(c)?);
            t.outline_width = if w.is_empty() { (t.size * 0.08).round() } else { num(w)? };
        }
        t.shadow = l.get("shadow").map(text_look::shadow).transpose()?.flatten();
        t.glow = l.get("glow").map(text_look::glow).transpose()?.flatten();
        t.background = l.get("box").map(color).transpose()?;
        t.align = l.get("align").map(|v| word("align", v)).transpose()?.unwrap_or_default();
        t.uppercase = l.plain.iter().skip(1).any(|w| w == "caps");
        if let Some(v) = l.get("motion") {
            let (name, per) = v.split_once(':').unwrap_or((v, "0"));
            let style = crate::animate::text_motion(name)?;
            let lit = l.get("lit").map(color).transpose()?;
            t.anim = match style {
                Some(m) => {
                    let mut v = json!({ "style": m, "per": secs(per, self.beat)? });
                    if let Some(c) = lit {
                        v["highlight"] = json!(c);
                    }
                    Some(serde_json::from_value(v)?)
                }
                None => None,
            };
        }
        Ok(t)
    }

    fn shape(&self, l: &Line, kind: ShapeKind, len: f64) -> Result<ShapeStyle> {
        let line = kind == ShapeKind::Line;
        let mut s = ShapeStyle::new(kind);
        if let Some(size) = l.plain.iter().find(|w| *w != "flat") {
            let (w, h) = size.split_once('x').unwrap_or((size, if line { "8" } else { size }));
            (s.width, s.height) = (anim(w, len, self.beat)?, anim(h, len, self.beat)?);
        } else if line {
            s.height = Anim::Const(8.0);
        }
        for (key, to) in [
            ("w", &mut s.width),
            ("h", &mut s.height),
            ("round", &mut s.radius),
            ("stroke_width", &mut s.stroke_width),
            ("trim_start", &mut s.trim_start),
            ("trim", &mut s.trim_end),
        ] {
            if let Some(v) = l.get(key) {
                *to = anim(v, len, self.beat)?;
            }
        }
        if line {
            s.stroke_width = s.height.clone();
        }
        if let Some(v) = l.get("fill") {
            s.fill = ink(v)?;
        }
        if let Some(v) = l.get("stroke") {
            let (c, w) = match v.rsplit_once(',') {
                Some((c, w)) if num(w).is_ok() => (c, num(w)?),
                _ => (v, 8.0),
            };
            s.stroke = Some(ink(c)?);
            if l.get("stroke_width").is_none() {
                s.stroke_width = Anim::Const(w);
            }
        }
        match l.verb.as_str() {
            "triangle" => s.points = 3,
            "hexagon" => s.points = 6,
            _ => {}
        }
        if let Some(v) = l.num("points")? {
            s.points = v as u32;
        }
        s.inner = l.num("inner")?.unwrap_or(s.inner);
        s.feather = l.num("soft")?.unwrap_or(0.0);
        if let Some(v) = l.get("dash") {
            s.dash = split(v).into_iter().map(num).collect::<Result<_>>()?;
        }
        if let Some(v) = l.get("draw") {
            let to = secs(v, self.beat)?;
            s.trim_end = anim(&format!("0>1@0-{to}"), len, None)?;
        }
        let bad = s.problems();
        if !bad.is_empty() {
            bail!("{}", bad.join("; "));
        }
        if let Some(why) = s.shows_nothing() {
            bail!("this {} {why}", s.kind.name());
        }
        Ok(s)
    }

    /// Options every picture has: place, entrance, effects, blending.
    fn look(&self, l: &Line, c: &mut Clip) -> Result<()> {
        let len = c.duration;
        let t = &mut c.transform;
        for (key, to) in [
            ("x", &mut t.x),
            ("y", &mut t.y),
            ("scale", &mut t.scale),
            ("rot", &mut t.rotation),
            ("opacity", &mut t.opacity),
            ("shake", &mut t.shake),
            ("ax", &mut t.anchor_x),
            ("ay", &mut t.anchor_y),
            ("rx", &mut t.rotation_x),
            ("ry", &mut t.rotation_y),
            ("z", &mut t.z),
            ("thick", &mut t.thickness),
        ] {
            if let Some(v) = l.get(key) {
                *to = anim(v, len, self.beat).context(key)?;
            }
        }
        if let Some(v) = l.get("side") {
            t.side = Some(color(v)?);
        }
        if let Some(v) = l.get("crop") {
            let v: Vec<f64> = split(v).into_iter().map(num).collect::<Result<_>>()?;
            t.crop = v.try_into().map_err(|_| anyhow!("crop=left,top,right,bottom from 0 to 1"))?;
        }
        if let Some(v) = l.get("blend") {
            c.blend = word("blend", v)?;
        }
        let mut moves = json!({});
        for (key, secs_key, usual) in [("in", "duration", 0.5), ("out", "duration", 0.4), ("loop", "period", 1.0)] {
            let Some(v) = l.get(key) else { continue };
            let p = parts(v)?;
            let [p] = &p[..] else { bail!("{key}= takes one animation") };
            let time = p.main.as_deref().map(|v| secs(v, self.beat)).transpose()?;
            let mut step = json!({ "preset": p.name.replace('-', "_") });
            step[secs_key] = json!(length(time.unwrap_or(usual))?.min(if key == "loop" { 1e6 } else { len }));
            for (k, v) in &p.params {
                match k.as_str() {
                    "amount" => step["amount"] = json!(num(v)?),
                    _ => bail!("{key}={} has no '{k}' | amount", p.name),
                }
            }
            moves[key] = step;
        }
        if moves.as_object().is_some_and(|m| !m.is_empty()) {
            c.animate = serde_json::from_value(moves).map_err(|e| anyhow!("animation: {e}"))?;
        }
        for p in l.get("fx").map(parts).transpose()?.unwrap_or_default() {
            let plugin = self.plugin(&p.name, PluginKind::Effect)?;
            let mut params = BTreeMap::new();
            for (k, v) in values(plugin, &p)? {
                params.insert(k, anim(&v, len, self.beat)?);
            }
            c.effects.push(EffectRef { plugin: p.name, params, disabled: false });
        }
        Ok(())
    }

    fn plugin(&self, name: &str, kind: PluginKind) -> Result<&motion_plugins::Plugin> {
        let found = self.plugins.get(name).filter(|p| p.manifest.kind == kind);
        found.ok_or_else(|| {
            let all: Vec<&str> = self.plugins.of_kind(kind).map(|p| p.id()).collect();
            let what = if kind == PluginKind::Effect { "effect" } else { "transition" };
            anyhow!("unknown {what} '{name}' | {}", all.join(" "))
        })
    }

    fn transition(&self, v: &str) -> Result<TransitionRef> {
        let p = parts(v)?;
        let [p] = &p[..] else { bail!("cut= takes one transition") };
        let plugin = self.plugin(&p.name, PluginKind::Transition)?;
        let duration = p.main.as_deref().map_or(Ok(0.5), |v| secs(v, self.beat))?;
        let named = super::value::Part { name: p.name.clone(), main: None, params: p.params.clone() };
        let mut params = BTreeMap::new();
        for (k, v) in values(plugin, &named)? {
            params.insert(k, num(&v)?);
        }
        Ok(TransitionRef { plugin: p.name.clone(), duration: length(duration)?, params })
    }

    /// A bar chart whose bars grow one after the other.
    fn bars(&mut self, l: &Line, place: &mut Place) -> Result<()> {
        let list = split(l.first("its numbers, like 12,40,75")?);
        let vals: Vec<f64> = list.into_iter().map(num).collect::<Result<_>>()?;
        if vals.is_empty() || vals.len() > 100 || vals.iter().any(|v| *v < 0.0) {
            bail!("bars takes 1 to 100 numbers from 0 up");
        }
        let stem = self.id(l, place, "bars")?;
        let (at, len) = self.when(l, place, None)?;
        let (w, h) = (l.num("w")?.unwrap_or(900.0), l.num("h")?.unwrap_or(400.0));
        let (x, y) = (l.num("x")?.unwrap_or(0.0), l.num("y")?.unwrap_or(0.0));
        let top = l.num("max")?.unwrap_or(vals.iter().fold(0.0, |a: f64, b| a.max(*b)));
        if top <= 0.0 || w <= 0.0 || h <= 0.0 {
            bail!("the chart has no height");
        }
        let fills: Vec<String> = match l.get("fill") {
            Some(v) => split(v).into_iter().map(ink).collect::<Result<_>>()?,
            None => vec!["#ffffff".into()],
        };
        let labels: Vec<&str> = l.get("labels").map(split).unwrap_or_default();
        let size = l.num("size")?.unwrap_or((h * 0.08).round());
        let (wide, step) = (w / vals.len() as f64, l.num("step")?.unwrap_or(0.08));
        for (i, v) in vals.iter().enumerate() {
            let late = step * i as f64;
            if late + 0.1 >= len {
                bail!("the last bars would never show, use a smaller step= or a longer part");
            }
            let tall = (v / top * h).max(1.0);
            let grow = 0.6_f64.min(len - late);
            let mid = x - w / 2.0 + wide * (i as f64 + 0.5);
            let mut c = Clip::new(at + late, len - late);
            c.id = format!("{stem}-{}", i + 1);
            let mut s = ShapeStyle::new(ShapeKind::Rect);
            s.width = Anim::Const((wide * 0.7).round());
            s.height = anim(&format!("1>{tall}@0-{grow}:out"), len, None)?;
            s.radius = Anim::Const(l.num("round")?.unwrap_or(0.0));
            s.fill = fills[i % fills.len()].clone();
            c.shape = Some(s);
            let foot = y + h / 2.0;
            c.transform.x = Anim::Const(mid);
            let (a, b) = (foot - 0.5, foot - tall / 2.0);
            c.transform.y = anim(&format!("{a}>{b}@0-{grow}:out"), len, None)?;
            place.put(TrackKind::Video, c);
            if let Some(text) = labels.get(i) {
                let mut t = TextStyle::new((*text).to_string());
                t.size = size;
                if let Some(f) = l.get("font") {
                    t.font = f.into();
                }
                if let Some(c) = l.get("color") {
                    t.color = color(c)?;
                }
                t.max_width = wide.round();
                let mut c = Clip::new(at + late, len - late);
                c.id = format!("{stem}-label{}", i + 1);
                c.text = Some(t);
                c.transform.x = Anim::Const(mid);
                c.transform.y = Anim::Const(foot + size);
                c.animate =
                    serde_json::from_value(json!({ "in": { "preset": "fade", "duration": 0.3_f64.min(len - late) } }))?;
                place.put(TrackKind::Video, c);
            }
        }
        Ok(())
    }

    fn spoken(&self, l: &Line) -> Result<Sound> {
        let line = crate::voice::Line {
            text: l.first("the words in quotes")?,
            voice: l.get("voice").unwrap_or(&self.voice),
            lang: l.get("lang"),
            speed: l.num("speed")?.unwrap_or(1.0),
            paid: l.plain.iter().skip(1).any(|w| w == "paid"),
        };
        crate::voice::speak(self.base, &line)
    }

    /// How long a scene is that lasts as long as its `say` lines.
    fn talk(&self, n: &Node, vars: &Vars) -> Result<f64> {
        let mut end: f64 = 0.0;
        for inner in &n.inside {
            let Ok(text) = fill(&inner.text, vars) else { continue };
            if text.split_whitespace().next() != Some("say") {
                continue;
            }
            let l = Line::read(&text)?;
            let s = self.spoken(&l).map_err(|e| anyhow!("line {}: {e:#}", inner.no))?;
            let at = l.get("at").map(|v| secs(v, self.beat)).transpose()?.unwrap_or(end + BREATH);
            end = at + s.length;
        }
        if end <= 0.0 {
            bail!("scene auto needs a say line inside");
        }
        Ok(((end + BREATH) * 100.0).ceil() / 100.0)
    }

    fn say(&mut self, l: &Line, place: &mut Place) -> Result<()> {
        let id = self.id(l, place, "say")?;
        let s = self.spoken(l)?;
        let at = l.get("at").map(|v| secs(v, self.beat)).transpose()?.unwrap_or(place.said + BREATH);
        if !place.top && at + s.length > place.len + 0.05 {
            bail!("it is still speaking when the scene ends, {:.1} s too long | scene auto", at + s.length - place.len);
        }
        let mut c = s.clip(at, 0.0);
        c.id = id;
        if let Some(v) = l.num("vol")? {
            c.volume = Anim::Const(s.volume * v);
        }
        place.said = c.end();
        place.put(TrackKind::Audio, c);
        Ok(())
    }

    fn caption(&mut self, l: &Line, place: &Place) -> Result<()> {
        use motion_ai::captions::{CaptionStyle, LOOKS};
        if !place.top {
            bail!("captions go to the left edge, they are for the whole video");
        }
        let name = l.plain.first().map_or("clean", String::as_str);
        let mut s = CaptionStyle::look(name).ok_or_else(|| anyhow!("no look '{name}' | {}", LOOKS.join(" ")))?;
        s.size = l.num("size")?.unwrap_or(s.size);
        s.y = l.num("y")?.or(s.y);
        if let Some(n) = l.num("words")? {
            (s.max_words, s.max_chars) = (n.clamp(1.0, 20.0) as usize, (n.max(1.0) * 12.0).min(80.0) as usize);
        }
        if let Some(c) = l.get("color") {
            s.color = color(c)?;
        }
        if let Some(c) = l.get("lit") {
            s.highlight = Some(color(c)?);
        }
        if let Some(f) = l.get("font") {
            s.font = f.into();
        }
        self.captions = Some(s);
        Ok(())
    }

    fn sound(&mut self, l: &Line, n: &Node, place: &mut Place) -> Result<()> {
        let id = self.id(l, place, &l.verb)?;
        if l.verb == "sfx" {
            let what = l.first("a sound, like whoosh")?;
            if what == "auto" {
                if !place.top {
                    bail!("sfx auto goes to the left edge, it is for the whole video");
                }
                self.auto_sounds = true;
                return Ok(());
            }
            let at = l.get("at").map(|v| secs(v, self.beat)).transpose()?;
            let gain = l.num("gain")?;
            let sound = match Kind::parse(what) {
                Ok(kind) => {
                    let pan = l.get("pan").map(Pan::parse).transpose()?;
                    let p = Params { dur: l.num("for")?, pitch: l.num("pitch")?, gain, pan, ..Params::default() };
                    Sound::made(self.base, &Spec::new(kind, &p)?)?
                }
                Err(_) => {
                    let words: Vec<&str> = l.plain.iter().skip(1).map(String::as_str).collect();
                    let mut s = crate::library::take(self.base, &words.join(" "))?;
                    s.volume *= gain.map_or(1.0, |g| 10f64.powf((g + 6.0).clamp(-54.0, 18.0) / 20.0));
                    s
                }
            };
            let (start, trim) = sound.placement(at.unwrap_or(sound.hit))?;
            let mut c = sound.clip(start, trim);
            c.id = id;
            if let Some(len) = l.num("for")? {
                c.duration = length(len.min(c.duration))?;
            }
            place.put(TrackKind::Audio, c);
            return Ok(());
        }
        let (src, info) = self.file(l.first("a file")?)?;
        if !info.has_audio {
            bail!("the file has no sound");
        }
        let from = l.get("from").map(|v| secs(v, None)).transpose()?.unwrap_or(0.0);
        let left = info.duration - from;
        if left <= 0.0 {
            bail!("from={from} is after the end, the file lasts {:.2} s", info.duration);
        }
        let (at, len) = self.when(l, place, Some(left))?;
        let mut c = Clip::media(src, at, len.min(left));
        (c.id, c.in_point) = (id, from);
        if let Some(v) = l.get("vol") {
            c.volume = anim(v, c.duration, self.beat)?;
        }
        let music = l.verb == "music";
        c.fade_in = l.num("fade_in")?.unwrap_or(0.0);
        c.fade_out = l.num("fade_out")?.unwrap_or(if music { 1.0 } else { 0.0 });
        match music && place.top {
            true => place.music.push((n.no, n.text.clone(), c)),
            false => place.put(TrackKind::Audio, c),
        }
        Ok(())
    }
}

/// The settings of an effect or transition; the value after `:` is its
/// first one.
fn values(plugin: &motion_plugins::Plugin, p: &super::value::Part) -> Result<Vec<(String, String)>> {
    let known = &plugin.manifest.params;
    let mut out = Vec::new();
    if let Some(v) = &p.main {
        let first = known.first().ok_or_else(|| anyhow!("{} has no settings", p.name))?;
        out.push((first.id.clone(), v.clone()));
    }
    for (k, v) in &p.params {
        let parts = ["r", "g", "b"].map(|c| if k == "color" { c.into() } else { format!("{k}_{c}") });
        if !known.iter().any(|x| x.id == *k) && parts.iter().all(|c| known.iter().any(|x| x.id == *c)) {
            let rgb = parse_color(v).ok_or_else(|| anyhow!("{k}={v} is no colour | #rrggbb"))?;
            out.extend(parts.into_iter().zip(rgb).map(|(id, v)| (id, format!("{v:.4}"))));
            continue;
        }
        if !known.iter().any(|x| x.id == *k) {
            let all: Vec<&str> = known.iter().map(|x| x.id.as_str()).collect();
            bail!("{} has no '{k}' | {}", p.name, all.join(" "));
        }
        out.push((k.clone(), v.clone()));
    }
    Ok(out)
}

fn length(v: f64) -> Result<f64> {
    if !(0.01..=86_400.0).contains(&v) {
        bail!("{v} s is no length | 0.01 and up");
    }
    Ok(v)
}

fn color(v: &str) -> Result<String> {
    match parse_color(v) {
        Some(_) => Ok(v.into()),
        None => bail!("'{v}' is no colour | #rrggbb or #rrggbbaa"),
    }
}

fn ink(v: &str) -> Result<String> {
    Paint::check(v).map_err(|e| anyhow!("{e}"))?;
    Ok(v.trim().into())
}

fn word<T: DeserializeOwned>(what: &str, v: &str) -> Result<T> {
    serde_json::from_value(Value::String(v.replace('-', "_"))).map_err(|e| anyhow!("{what}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(s: &str) -> Result<Built> {
        build(s, Path::new("."))
    }

    #[test]
    fn a_camera_films_its_scene_but_not_the_flat_lines() {
        let b = make(
            "scene 2 bg=#101010\n  camera orbit=-20>20 zoom=1.5 blur=12\n  rect 300x200 z=-200 thick=30 side=#ff0000\n  \
             text \"Flat\" flat\n  text \"Deep\" ry=40",
        )
        .unwrap();
        let s = &b.project.tracks[0].clips[0];
        let cam = s.camera.as_ref().unwrap();
        assert_eq!((cam.orbit.at(0.0), cam.orbit.at(2.0), cam.zoom.at(0.0)), (-20.0, 20.0, 1.5));
        let deep: Vec<bool> = s.scene.iter().flat_map(|t| &t.clips).map(|c| c.is_3d()).collect();
        assert_eq!(deep, [false, true, false, true]);
        let solid = &s.scene[1].clips[0].transform;
        assert_eq!((solid.z.at(0.0), solid.thickness.at(0.0), solid.side.as_deref()), (-200.0, 30.0, Some("#ff0000")));
        assert!(!motion_core::validate(&b.project).iter().any(|i| i.level == motion_core::Level::Error));
    }

    #[test]
    fn effects_take_whole_colours() {
        let b = make("scene 2\n  rect 100 fx=outline:6(color=#ff8000),duotone(dark=#000000,light=#ffffff)").unwrap();
        let fx = &b.project.tracks[0].clips[0].scene[0].clips[0].effects;
        assert!((fx[0].params["g"].at(0.0) - 0.502).abs() < 0.001, "{:?}", fx[0]);
        assert_eq!((fx[1].params["light_b"].at(0.0), fx[1].params["dark_r"].at(0.0)), (1.0, 0.0));
        assert!(fails("scene 2\n  rect 100 fx=outline(color=red)").contains("no colour"));
    }

    fn fails(s: &str) -> String {
        make(s).err().expect("an error").to_string()
    }

    #[test]
    fn speech_and_music_get_the_usual_loudness() {
        let loud = |s: &str| nodes_use(&[Node { no: 1, text: s.into(), inside: Vec::new() }], &["music", "say"]);
        assert!(loud("music a.mp3") && !loud("text \"music\""));
        let of = |s: &str| make(s).unwrap().project.settings.loudness;
        assert_eq!(of("scene 2\n  rect 100"), None);
        assert_eq!(of("video loud=-10.5\nscene 2\n  rect 100"), Some(-10.5));
        assert!(fails("video loud=3\nscene 2\n  rect 100").contains("-40 to -5"));
    }

    #[test]
    fn scenes_follow_each_other() {
        let b = make(
            "video 1080x1920 60 bg=#101014 bpm=120\n\
             scene 2 bg=#223344\n  text \"Hi\" size=90 y=-50 in=blur motion=reveal\n  rect 300x8 y=40 at=1b\n\
             scene 4b cut=whip:0.3(blur=0.2)\n  group x=0>100\n    circle 80 fill=#ff0000 fx=glow:0.5\n",
        )
        .unwrap();
        let p = &b.project;
        assert_eq!((p.settings.width, p.settings.fps, p.duration()), (1080, 60.0, 4.0));
        let [a, c] = &p.tracks[0].clips[..] else { panic!("two scenes") };
        assert_eq!((a.id.as_str(), c.start), ("scene1", 2.0));
        assert_eq!(c.transition.as_ref().unwrap().params["blur"], 0.2);
        let r = p.clip_any("scene1-rect1").unwrap();
        assert_eq!((r.start, r.duration), (0.5, 1.5));
        assert!(p.clip_any("scene2-group1-circle1").is_some());
        let bad: Vec<_> = motion_core::validate(p);
        assert!(bad.iter().all(|i| i.level != motion_core::Level::Error), "{bad:?}");
    }

    #[test]
    fn pauses_leave_the_speech() {
        assert_eq!(kept(&[(0.0, 0.5), (2.0, 3.0)], 4.0), [(0.5, 2.0), (3.0, 4.0)]);
        assert_eq!(kept(&[], 2.0), [(0.0, 2.0)]);
        assert!(kept(&[(0.0, 2.0)], 2.0).is_empty());
    }

    #[test]
    fn repeat_counts_and_bars_grow() {
        let b = make("scene 3\n  repeat i 3\n    rect 50 x={i*60}\n  count 0>1500 \"{} km\"\n  bars 1,2 labels=A,B\n")
            .unwrap();
        let p = b.project;
        assert_eq!(p.clip_any("scene1-rect3").unwrap().transform.x.at(0.0), 120.0);
        let count = p.clip_any("scene1-count1").unwrap().text.as_ref().unwrap();
        assert_eq!(count.at(3.0).content, "1,500 km");
        let bar = p.clip_any("scene1-bars1-2").unwrap();
        let (h, y) = (bar.shape.as_ref().unwrap().height.at(2.0), bar.transform.y.at(2.0));
        assert_eq!((h, y + h / 2.0), (400.0, 200.0));
    }

    #[test]
    fn mistakes_name_the_line() {
        assert!(fails("scene 2\n  txt \"a\"").starts_with("line 2: txt"));
        assert!(fails("scene 2\n  text \"a\" colour=#fff").contains("no option 'colour'"));
        assert!(fails("scene 2 cut=whip").contains("nothing to cut from"));
        assert!(fails("camera orbit=0>20\nscene 2").contains("needs times"));
        assert!(fails("scene 2\n  camera orbit=5\n  camera tilt=5").contains("one camera"));
        assert!(fails("scene 2\n  rect 5 fx=nope").contains("unknown effect 'nope'"));
        assert!(fails("scene 2\n  rect 5 at=3").contains("after the end"));
        assert!(fails("  \n").contains("no picture"));
        assert!(fails("scene 2\n  text \"a\"\n    rect 5").contains("line 3"));
    }
}
