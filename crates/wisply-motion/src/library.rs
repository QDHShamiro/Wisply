//! The sound library: about two thousand recorded sounds, all in the public
//! domain (CC0), each downloaded the first time it is used. And `auto`: quiet
//! sounds for the movements and cuts of a video.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use motion_core::{Clip, Motion, Op, Project, Track, TrackKind};
use motion_media::sfx::{self, Kind, Params, Spec};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::sound::Sound;
use crate::store::{Doc, media_ref};

/// kind, Freesound id, part (d or e), seconds, title, tags, who made it.
const INDEX: &str = include_str!("../assets/sounds.tsv");
const SOURCE: &str =
    "https://huggingface.co/datasets/Fhrozen/FSD50k/resolve/ccf1acaff12f3f4a4c10052dddafbb6d22152c9b/clips";
/// Loudest sample of a library sound in the mix, as loud as a made one.
const PEAK: f32 = 0.45;

/// Find a recorded sound among 2000 free ones (CC0): `sounds glass break`.
/// Put it into a video with `sfx <project> "glass break" --at 2.5` or
/// `sfx <project> 245372 --at 2.5`. Without words it prints the kinds.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct SoundsArgs {
    /// What it sounds like, in English or German.
    #[serde(default)]
    pub words: Vec<String>,
    /// How many to show (default 12).
    #[arg(short = 'n', long)]
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub kind: &'static str,
    pub id: u32,
    part: &'static str,
    pub seconds: f64,
    pub title: &'static str,
    tags: &'static str,
    pub by: &'static str,
}

fn all() -> impl Iterator<Item = Entry> {
    INDEX.lines().filter_map(|l| {
        let mut f = l.split('\t');
        Some(Entry {
            kind: f.next()?,
            id: f.next()?.parse().ok()?,
            part: if f.next()? == "d" { "dev" } else { "eval" },
            seconds: f.next()?.parse().ok()?,
            title: f.next()?,
            tags: f.next()?,
            by: f.next()?,
        })
    })
}

const GERMAN: &[(&str, &str)] = &[
    ("knall", "explosion"),
    ("explosion", "explosion"),
    ("glas", "glass"),
    ("bruch", "shatter"),
    ("zerbrechen", "shatter"),
    ("geld", "coin"),
    ("muenze", "coin"),
    ("münze", "coin"),
    ("schritte", "footsteps"),
    ("schuss", "gunshot"),
    ("tür", "door"),
    ("tuer", "door"),
    ("klingel", "doorbell"),
    ("glocke", "bell"),
    ("klopfen", "knock"),
    ("lachen", "laughter"),
    ("applaus", "applause"),
    ("jubel", "cheering"),
    ("publikum", "crowd"),
    ("schrei", "screaming"),
    ("regen", "rain"),
    ("donner", "thunder"),
    ("wind", "wind"),
    ("feuer", "fire"),
    ("wasser", "water"),
    ("meer", "waves"),
    ("vogel", "bird"),
    ("hund", "dog"),
    ("katze", "cat"),
    ("auto", "car"),
    ("motor", "engine"),
    ("hupe", "horn"),
    ("zug", "train"),
    ("kamera", "camera"),
    ("tastatur", "keyboard"),
    ("tippen", "typing"),
    ("papier", "paper"),
    ("reissen", "tearing"),
    ("reißen", "tearing"),
    ("uhr", "clock"),
    ("wecker", "alarm"),
    ("alarm", "alarm"),
    ("sirene", "siren"),
    ("telefon", "telephone"),
    ("schlag", "thump"),
    ("trommel", "drum"),
    ("gitarre", "guitar"),
    ("klavier", "piano"),
    ("zisch", "whoosh"),
    ("rauschen", "whoosh"),
    ("holz", "wood"),
    ("metall", "metal"),
    ("schwert", "sword"),
    ("pups", "fart"),
    ("knistern", "crackle"),
    ("herz", "heartbeat"),
];

/// The sounds that fit `text`, best first; or the one with that number.
pub fn search(text: &str) -> Vec<Entry> {
    let text = text.to_lowercase();
    if let Ok(id) = text.trim().trim_start_matches('#').parse::<u32>() {
        return all().filter(|e| e.id == id).collect();
    }
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1)
        .map(|w| GERMAN.iter().find(|(g, _)| *g == w).map_or(w, |(_, e)| e))
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(usize, f64, Entry)> = all()
        .filter_map(|e| {
            let rate = |w: &str| {
                let place = |s: &str, full: f64| {
                    let one = |p: &str| match () {
                        () if p == w => full,
                        () if w.len() > 2 && p.starts_with(w) => full * 0.7,
                        () if p.len() > 3 && w.starts_with(p) => full * 0.6,
                        () => 0.0,
                    };
                    s.split(|c: char| !c.is_alphanumeric()).map(one).fold(0.0, f64::max)
                };
                place(e.kind, 4.0) + place(e.title, 3.0) + place(e.tags, 1.5)
            };
            let marks: Vec<f64> = words.iter().map(|w| rate(w)).collect();
            let hits = marks.iter().filter(|m| **m > 0.0).count();
            let sum = marks.iter().sum::<f64>() - e.title.len() as f64 * 0.02;
            (hits > 0).then_some((hits, sum, e))
        })
        .collect();
    let most = found.iter().map(|f| f.0).max().unwrap_or(0);
    found.retain(|f| f.0 == most);
    found.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.2.id.cmp(&b.2.id)));
    found.into_iter().map(|f| f.2).collect()
}

pub fn sounds(a: SoundsArgs) -> Result<Value> {
    let text = a.words.join(" ");
    if text.trim().is_empty() {
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        all().for_each(|e| *kinds.entry(e.kind).or_default() += 1);
        let list: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
        return Ok(Value::String(list.join(", ")));
    }
    let found = search(&text);
    if found.is_empty() {
        bail!("no sound for '{text}' | `sounds` alone prints the kinds");
    }
    let lines: Vec<String> = found
        .iter()
        .take(a.count.unwrap_or(12).clamp(1, 200))
        .map(|e| format!("{} {:.1}s {} ({})", e.id, e.seconds, e.title, e.kind))
        .collect();
    Ok(Value::String(lines.join("\n")))
}

/// The same as [`sounds`] with its parts apart, for the editor.
pub fn list(text: &str) -> Value {
    let found = search(text);
    json!(
        found
            .iter()
            .take(60)
            .map(|e| json!({ "id": e.id, "title": e.title, "kind": e.kind, "seconds": e.seconds }))
            .collect::<Vec<_>>()
    )
}

/// The recording on this PC, downloaded the first time.
pub fn fetch(e: &Entry) -> Result<PathBuf> {
    let dir = motion_media::fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?.join("sounds");
    let file = dir.join(format!("{}.wav", e.id));
    if !file.is_file() {
        let _slot = motion_media::proc::JobSlots::global().acquire();
        motion_media::fetch::download(&format!("{SOURCE}/{}/{}.wav", e.part, e.id), &file, 8 << 20)?;
    }
    Ok(file)
}

/// The best sound for `text`, as a file beside the project.
pub fn take(base: &Path, text: &str) -> Result<Sound> {
    let e = *search(text).first().with_context(|| {
        format!(
            "no sound '{text}' | made ones: {} | recorded ones: wisply motion sounds <words>",
            crate::sound::names().join(" ")
        )
    })?;
    let from = fetch(&e)?;
    let words: Vec<&str> =
        e.title.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).take(4).collect();
    let file = base.join(crate::sound::SFX_DIR).join(format!("{}-{}.wav", words.join("-"), e.id));
    let reused = file.is_file();
    if !reused {
        std::fs::create_dir_all(base.join(crate::sound::SFX_DIR))?;
        std::fs::copy(&from, &file).with_context(|| format!("cannot write {}", file.display()))?;
        credit(base, &e)?;
    }
    let shape = Shape::of(&motion_media::decode_mono(&file, RATE, 0.0, None)?);
    Ok(Sound {
        name: e.title.into(),
        src: media_ref(base, &file),
        from: shape.from,
        length: shape.to - shape.from,
        hit: shape.hit - shape.from,
        volume: shape.volume,
        reused,
    })
}

/// Notes where a sound came from, next to the sounds of the project.
fn credit(base: &Path, e: &Entry) -> Result<()> {
    let path = base.join(crate::sound::SFX_DIR).join("SOURCES.txt");
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{} by {}, https://freesound.org/s/{}/, CC0 1.0 (public domain), from FSD50K", e.title, e.by, e.id)?;
    Ok(())
}

const RATE: u32 = 16_000;

/// Where a recording really begins and ends, where it hits and how loud it
/// has to play.
#[derive(Debug, PartialEq)]
struct Shape {
    from: f64,
    to: f64,
    hit: f64,
    volume: f64,
}

impl Shape {
    fn of(s: &[f32]) -> Shape {
        const STEP: usize = RATE as usize / 200;
        let loud: Vec<f32> = s.chunks(STEP).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
        let peak = loud.iter().copied().fold(0.0f32, f32::max).max(1e-4);
        let time = |i: usize| i as f64 / 200.0;
        let first = loud.iter().position(|v| *v > peak * 0.02).unwrap_or(0);
        let last = loud.iter().rposition(|v| *v > peak * 0.006).unwrap_or(loud.len().saturating_sub(1));
        let hit = loud.iter().position(|v| *v > peak * 0.7).unwrap_or(first);
        let from = time(first.saturating_sub(1));
        Shape {
            from,
            to: time(last + 1).min(s.len() as f64 / f64::from(RATE)).max(from + 0.02),
            hit: time(hit),
            volume: (f64::from(PEAK / peak) * 100.0).round().clamp(5.0, 400.0) / 100.0,
        }
    }
}

/// A quiet sound the video asks for by itself.
#[derive(Debug, PartialEq)]
struct Cue {
    at: f64,
    /// Layer it belongs to.
    of: String,
    kind: Kind,
    dur: f64,
    gain: f64,
    cut: bool,
}

/// Sounds for the cuts and the quick movements, never two at once.
fn cues(p: &Project) -> Vec<Cue> {
    let mut all = Vec::new();
    walk(&p.tracks, 0.0, 1.0, (0.0, p.duration()), &mut all);
    all.sort_by(|a, b| b.cut.cmp(&a.cut).then(a.at.total_cmp(&b.at)));
    let mut kept: Vec<Cue> = Vec::new();
    for c in all {
        if kept.iter().all(|k| (k.at - c.at).abs() > 0.3) {
            kept.push(c);
        }
    }
    kept.sort_by(|a, b| a.at.total_cmp(&b.at));
    kept
}

/// `zero` is where second 0 of these tracks lies in the video, `rate` how
/// fast they play.
fn walk(tracks: &[Track], zero: f64, rate: f64, (lo, hi): (f64, f64), out: &mut Vec<Cue>) {
    for c in tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.hidden).flat_map(|t| &t.clips) {
        let time = |t: f64| zero + t / rate;
        let mut add = |t: f64, kind: Kind, dur: f64, gain: f64, cut: bool| {
            let at = (time(t) * 1e4).round() / 1e4;
            if at > lo + 0.05 && at < hi - 0.05 {
                out.push(Cue { at, of: c.id.clone(), kind, dur, gain, cut });
            }
        };
        if let Some(t) = &c.transition {
            let long = t.duration >= 0.45;
            match t.plugin.as_str() {
                "flash" => add(c.start, Kind::Flash, 0.5, -19.0, true),
                "glitch_cut" | "rgb" => add(c.start, Kind::Glitch, 0.3, -21.0, true),
                "fade" | "blur_cut" | "dip" | "luma_fade" | "light_leak" | "ink" | "burn" => {}
                _ if long => add(c.start, Kind::Whoosh, (t.duration * 1.3).clamp(0.4, 1.2), -18.0, true),
                _ => add(c.start, Kind::Swish, 0.24, -19.0, true),
            }
        }
        if let Some(s) = &c.animate.enter {
            let (kind, dur, gain, share) = match s.preset {
                Motion::Pop => (Kind::Pop, 0.12, -21.0, 0.25),
                Motion::Drop => (Kind::Tick, 0.06, -20.0, 0.8),
                Motion::Whip | Motion::Spin => (Kind::Swish, 0.24, -21.0, 0.4),
                Motion::SlideLeft | Motion::SlideRight if s.duration < 0.5 => (Kind::Swish, 0.22, -24.0, 0.4),
                _ => (Kind::Pop, 0.0, 0.0, 0.0),
            };
            if dur > 0.0 {
                add(c.start + s.duration * share, kind, dur, gain, false);
            }
        }
        if !c.scene.is_empty() && !c.speed.is_animated() {
            let speed = c.speed.at(0.0).max(0.01);
            let inside = (time(c.start).max(lo), time(c.end()).min(hi));
            walk(&c.scene, time(c.start) - c.in_point / speed / rate, rate * speed, inside, out);
        }
    }
}

/// The automatic sounds as clips, to go on audio tracks. Their ids come
/// from the layer they belong to, so one that was deleted stays deleted when
/// the video is built again.
pub fn automatic(base: &Path, p: &Project) -> Result<Vec<Clip>> {
    let mut out: Vec<Clip> = Vec::new();
    for (i, c) in cues(p).into_iter().enumerate() {
        let take = Params { dur: Some(c.dur), gain: Some(c.gain), seed: Some(1 + i as u64 % 4), ..Params::default() };
        let sound = Sound::made(base, &Spec::new(c.kind, &take)?)?;
        let Ok((start, trim)) = sound.placement(c.at) else {
            continue;
        };
        let mut clip = sound.clip(start, trim);
        clip.id = format!("s-{}-{}", c.of, if c.cut { "cut" } else { "in" });
        while out.iter().any(|o| o.id == clip.id) {
            clip.id.push('b');
        }
        out.push(clip);
    }
    Ok(out)
}

/// Shares clips out to as few tracks as hold them without overlaps.
pub fn spread(clips: Vec<Clip>) -> Vec<Vec<Clip>> {
    let mut rows: Vec<Vec<Clip>> = Vec::new();
    for c in clips {
        match rows.iter_mut().find(|r| r.last().is_none_or(|l| l.end() <= c.start)) {
            Some(row) => row.push(c),
            None => rows.push(vec![c]),
        }
    }
    rows.iter_mut().for_each(|r| r.sort_by(|a, b| a.start.total_cmp(&b.start)));
    rows
}

/// `sfx <project> auto`: replaces the automatic sounds of a project.
pub fn add_automatic(doc: &mut Doc) -> Result<Value> {
    let clips = automatic(&doc.base, &doc.project)?;
    let old: Vec<String> = doc
        .project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio)
        .flat_map(|t| &t.clips)
        .filter(|c| c.id.starts_with("s-") && crate::sound::is_sfx(c))
        .map(|c| c.id.clone())
        .collect();
    let mut ops: Vec<Op> = Vec::new();
    for clip in old {
        ops.push(serde_json::from_value(json!({ "op": "delete", "clip": clip }))?);
    }
    let count = clips.len();
    let mut scratch = doc.project.clone();
    for row in spread(clips) {
        let id = scratch.next_track_id(TrackKind::Audio);
        let add = Op::AddTrack { kind: TrackKind::Audio, id: Some(id.clone()), index: None };
        motion_core::apply(&mut scratch, &add)?;
        ops.push(add);
        ops.extend(row.into_iter().map(|clip| Op::AddClip { track: id.clone(), clip }));
    }
    if ops.is_empty() {
        return Ok(json!({ "ok": true, "sounds": 0, "note": "no cut or quick movement needs a sound" }));
    }
    let applied = doc.edit(&ops, "automatic sounds")?;
    let mut r = doc.report(&applied);
    r["sounds"] = json!(count);
    Ok(r)
}

/// A file to listen to before choosing it: one from the library or a made
/// one.
pub fn sample(name: &str) -> Result<PathBuf> {
    if let Ok(kind) = Kind::parse(name) {
        let dir = motion_media::fetch::home().context("no home folder")?.join("sounds");
        let spec = Spec::new(kind, &Params::default())?;
        let file = dir.join(spec.file_name());
        if !file.is_file() {
            sfx::write_wav(&file, &spec.render().samples, sfx::RATE)?;
        }
        return Ok(file);
    }
    fetch(search(name).first().with_context(|| format!("no sound '{name}'"))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_index_is_whole() {
        let list: Vec<Entry> = all().collect();
        assert_eq!(list.len(), INDEX.lines().count());
        assert!(list.len() > 2000);
        assert_eq!(list.iter().map(|e| e.id).collect::<HashSet<_>>().len(), list.len());
        assert!(list.iter().all(|e| e.seconds > 0.1 && e.seconds < 31.0 && !e.title.is_empty() && !e.by.is_empty()));
    }

    #[test]
    fn finds_by_word_in_two_languages_and_by_number() {
        assert!(search("glass shatter")[0].kind.contains("shatter"));
        assert_eq!(search("glas zerbrechen"), search("glass shatter"));
        assert_eq!(search("whoosh")[0].kind, "whoosh swoosh swish");
        let e = search("explosion")[0];
        assert_eq!(search(&e.id.to_string()), [e]);
        assert!(search("qqqq").is_empty());
    }

    #[test]
    fn knows_where_a_recording_hits() {
        let mut s = vec![0.0f32; 16_000];
        s[4000..4800].fill(0.1);
        s[4800..8000].fill(-0.9);
        let shape = Shape::of(&s);
        assert!((shape.from - 0.245).abs() < 1e-6, "{shape:?}");
        assert!((shape.hit - 0.3).abs() < 1e-6 && (shape.to - 0.5).abs() < 1e-6, "{shape:?}");
        assert_eq!(shape.volume, 0.5);
    }

    #[test]
    fn automatic_sounds_are_few_and_follow_scenes() {
        let text = r##"{"settings":{"width":640,"height":360,"fps":30},"tracks":[{"id":"v1","kind":"video","clips":[
            {"id":"a","start":0,"duration":2,"color":"#111111"},
            {"id":"b","start":2,"duration":3,"transition":{"plugin":"whip","duration":0.5},"scene":[{"id":"t","kind":"video","clips":[
                {"id":"near","start":0.1,"duration":1,"color":"#ffffff","animate":{"in":{"preset":"pop","duration":0.4}}},
                {"id":"far","start":1.5,"duration":1,"color":"#ffffff","animate":{"in":{"preset":"pop","duration":0.4}}}]}]}]}]}"##;
        let p = Project::from_json(text).unwrap();
        let c = cues(&p);
        assert_eq!(
            c.iter().map(|c| (c.at, c.of.as_str(), c.kind)).collect::<Vec<_>>(),
            [(2.0, "b", Kind::Whoosh), (3.6, "far", Kind::Pop)]
        );
    }
}
