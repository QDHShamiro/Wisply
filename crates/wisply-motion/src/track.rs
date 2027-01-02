//! `track`: a layer follows something that moves in a video.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use motion_ai::faces;
use motion_core::{Anim, Clip, ClipKind, Ease, Key, Op, Project, Track};
use motion_media::VideoReader;
use motion_render::{render::fit_size, shutter};
use motion_vision::face::{DEFAULT_SIZE, FaceDetector};
use motion_vision::follow::{self, Grey};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::store::Doc;

/// Let a layer follow something that moves in a video: put text, a sticker
/// or a shape on the thing first, then run this. It writes position keys
/// that can be changed by hand. `--face` follows the main face instead
/// (model: `setup face`).
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct TrackArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    /// Layer that shall follow.
    pub layer: String,
    /// Video layer to watch (default: the only one at that time).
    #[arg(long)]
    pub video: Option<String>,
    /// Time in seconds at which the layer sits right (default: its start).
    #[arg(long)]
    pub at: Option<f64>,
    /// What to follow, in pixels from the middle (default: where the layer
    /// is). The layer keeps its distance to it.
    #[arg(long, allow_negative_numbers = true)]
    pub x: Option<f64>,
    /// Like x, down is positive.
    #[arg(long, allow_negative_numbers = true)]
    pub y: Option<f64>,
    /// Width of the thing to follow in pixels (default: a twelfth of the
    /// picture).
    #[arg(long)]
    pub size: Option<f64>,
    /// Follow the main face.
    #[arg(long)]
    #[serde(default)]
    pub face: bool,
    /// Also grow and shrink with it.
    #[arg(long)]
    #[serde(default)]
    pub scale: bool,
}

/// Width of the picture the tracker looks at.
const WIDTH: f64 = 480.0;
/// Most frames kept in memory (about 130 KB each).
const FRAMES: usize = 1800;
const RATE: f64 = 30.0;

/// Where the followed thing is at a time: pixels from the middle, size
/// against the start, seen or only guessed.
struct Point {
    t: f64,
    x: f64,
    y: f64,
    k: f64,
    seen: bool,
}

pub fn track(a: TrackArgs) -> Result<Value> {
    let mut doc = Doc::open(&a.project)?;
    let p = &doc.project;
    let id = &p.clip_any(&a.layer).with_context(|| format!("no layer '{}' | `info` lists them", a.layer))?.id;
    let layers = siblings(&p.tracks, id).context("layer missing")?;
    let layer = find(layers, id).context("layer missing")?.clone();
    let at = a.at.unwrap_or(layer.start);
    if !(layer.start..=layer.end()).contains(&at) {
        bail!("at={at} is outside of {}, which shows {:.2} to {:.2} s", layer.id, layer.start, layer.end());
    }
    let video = watched(layers, &layer, a.video.as_deref(), at)?.clone();
    if video.is_3d() {
        bail!("{} is turned in depth, that cannot be followed", video.id);
    }
    let local = at - layer.start;
    let own = (layer.transform.x.at(local), layer.transform.y.at(local));
    let stage = Stage::new(p, &doc.base, &video)?;
    let (from, to) = (layer.start.max(video.start), layer.end().min(video.end()));
    let points = if a.face {
        stage.face(&doc.base, (from, to))?
    } else {
        let seed = (a.x.unwrap_or(own.0), a.y.unwrap_or(own.1));
        stage.thing((from, to), at, seed, a.size)?
    };
    let seen = points.iter().filter(|p| p.seen).count();
    if seen == 0 {
        bail!("nothing to follow was found");
    }
    let near = points.iter().min_by(|p, q| (p.t - at).abs().total_cmp(&(q.t - at).abs())).context("no points")?;
    let (dx, dy, k0) = (own.0 - near.x, own.1 - near.y, near.k);
    let fine = f64::from(p.settings.height) / 1080.0;
    let keys = |v: &dyn Fn(&Point) -> f64, slack: f64| {
        let line: Vec<(f64, f64)> = points.iter().map(|p| (p.t - layer.start, v(p))).collect();
        let keep = follow::thin(&line, slack);
        let key = |i: usize| Key { t: round(line[i].0, 3), v: round(line[i].1, 4), ease: Ease::default() };
        match &keep[..] {
            [a, b] if line[*a].1 == line[*b].1 => Anim::Const(round(line[*a].1, 4)),
            _ => Anim::Keys(keep.into_iter().map(key).collect()),
        }
    };
    let far = |q: &Point| if a.scale { q.k / k0 } else { 1.0 };
    let (x, y) = (keys(&|q| q.x + dx * far(q), 0.8 * fine), keys(&|q| q.y + dy * far(q), 0.8 * fine));
    let set = |path: &str, v: &Anim| -> Result<Op> {
        Ok(Op::Set { clip: layer.id.clone(), path: path.into(), value: serde_json::to_value(v)? })
    };
    let mut ops = vec![set("transform.x", &x)?, set("transform.y", &y)?];
    if a.scale {
        let own = layer.transform.scale.at(local);
        ops.push(set("transform.scale", &keys(&|q| own * q.k / k0, 0.01))?);
    }
    let count = |v: &Anim| if let Anim::Keys(k) = v { k.len() } else { 1 };
    let (nx, ny) = (count(&x), count(&y));
    let lost: Vec<String> = gaps(&points).iter().map(|(a, b)| format!("{a:.2}-{b:.2}")).collect();
    let (id, other, share) = (layer.id.clone(), video.id.clone(), seen * 100 / points.len());
    doc.edit(&ops, "track")?;
    Ok(json!({
        "ok": true, "layer": id, "follows": other, "keys": [nx, ny],
        "seen_percent": share, "lost": lost,
    }))
}

fn round(v: f64, n: i32) -> f64 {
    let k = 10f64.powi(n);
    (v * k).round() / k
}

/// Spans of time in which the thing was out of sight.
fn gaps(points: &[Point]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut open = false;
    for p in points {
        match (p.seen, open) {
            (false, false) => out.push((p.t, p.t)),
            (false, true) => {
                if let Some(l) = out.last_mut() {
                    l.1 = p.t;
                }
            }
            _ => {}
        }
        open = !p.seen;
    }
    out
}

fn find<'a>(tracks: &'a [Track], id: &str) -> Option<&'a Clip> {
    tracks.iter().flat_map(|t| &t.clips).find(|c| c.id == id)
}

/// The tracks that hold `id`: those of the project or of a scene.
fn siblings<'a>(tracks: &'a [Track], id: &str) -> Option<&'a [Track]> {
    if find(tracks, id).is_some() {
        return Some(tracks);
    }
    tracks.iter().flat_map(|t| &t.clips).find_map(|c| siblings(&c.scene, id))
}

fn watched<'a>(tracks: &'a [Track], layer: &Clip, id: Option<&str>, at: f64) -> Result<&'a Clip> {
    if let Some(id) = id {
        return find(tracks, id)
            .ok_or_else(|| anyhow!("no video '{id}' beside {}; both must be in the same scene", layer.id));
    }
    let all: Vec<&Clip> = tracks
        .iter()
        .flat_map(|t| &t.clips)
        .filter(|c| c.id != layer.id && c.kind() == ClipKind::Media && (c.start..c.end()).contains(&at))
        .filter(|c| c.src.as_deref().is_some_and(|s| motion_media::probe::is_film(Path::new(s))))
        .collect();
    match all[..] {
        [one] => Ok(one),
        [] => bail!("no video shows at {at} s beside {}", layer.id),
        _ => {
            let ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
            bail!("which video? --video {}", ids.join(" | "))
        }
    }
}

/// A video layer and how its picture lies on the canvas.
struct Stage<'a> {
    clip: &'a Clip,
    path: PathBuf,
    info: motion_media::MediaInfo,
    canvas: (u32, u32),
    size: (f64, f64),
    rate: f64,
}

impl<'a> Stage<'a> {
    fn new(p: &Project, base: &Path, clip: &'a Clip) -> Result<Stage<'a>> {
        let path = motion_media::resolve(base, clip.src.as_deref().unwrap_or(""));
        let info = motion_media::probe(&path)?;
        if !info.has_video || info.still {
            bail!("{} is no video", clip.id);
        }
        let canvas = (p.settings.width, p.settings.height);
        let full = (f64::from(canvas.0), f64::from(canvas.1));
        let native = (f64::from(info.width), f64::from(info.height));
        let size = fit_size(clip.transform.fit, native, full, 1.0);
        Ok(Stage { clip, path, info, canvas, size, rate: p.settings.fps.min(RATE) })
    }

    fn place(&self, t: f64) -> shutter::Place {
        shutter::place(self.clip, t - self.clip.start, self.size, self.canvas, 1.0)
    }

    /// A point of the picture (0..1) in pixels from the middle of the canvas.
    fn show(&self, t: f64, u: f64, v: f64) -> (f64, f64) {
        let p = self.place(t);
        let (x, y) = ((u - 0.5) * p.size[0], (v - 0.5) * p.size[1]);
        let (sn, cs) = p.rot.sin_cos();
        (
            p.center[0] + x * cs - y * sn - f64::from(self.canvas.0) / 2.0,
            p.center[1] + x * sn + y * cs - f64::from(self.canvas.1) / 2.0,
        )
    }

    /// The way back from [`Stage::show`].
    fn find(&self, t: f64, x: f64, y: f64) -> (f64, f64) {
        let p = self.place(t);
        let (x, y) =
            (x + f64::from(self.canvas.0) / 2.0 - p.center[0], y + f64::from(self.canvas.1) / 2.0 - p.center[1]);
        let (sn, cs) = p.rot.sin_cos();
        ((x * cs + y * sn) / p.size[0].max(1e-6) + 0.5, (y * cs - x * sn) / p.size[1].max(1e-6) + 0.5)
    }

    fn thing(&self, (from, to): (f64, f64), at: f64, seed: (f64, f64), side: Option<f64>) -> Result<Vec<Point>> {
        let (u, v) = self.find(at, seed.0, seed.1);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            bail!("x={:.0} y={:.0} is outside of {} at {at} s", seed.0, seed.1, self.clip.id);
        }
        let count = ((to - from) * self.rate).floor() as usize + 1;
        if count > FRAMES {
            bail!("{:.0} s are too long to follow at once, {:.0} s at most", to - from, FRAMES as f64 / self.rate);
        }
        let w = (WIDTH.min(f64::from(self.info.width)) as u32 & !1).max(2);
        let h = ((f64::from(w) * f64::from(self.info.height) / f64::from(self.info.width.max(1))) as u32 & !1).max(2);
        let mut reader = VideoReader::new(&self.path, w, h, self.info.fps, self.info.duration);
        let times: Vec<f64> = (0..count).map(|i| from + i as f64 / self.rate).collect();
        let (w, h) = (w as usize, h as usize);
        let frames = times
            .iter()
            .map(|t| {
                let f = reader.frame_at(self.clip.source_time(*t))?;
                Ok(Grey { w, h, px: f.data[..w * h].to_vec() })
            })
            .collect::<Result<Vec<_>>>()?;
        let first = (((at - from) * self.rate).round().max(0.0) as usize).min(count - 1);
        let wide = side.unwrap_or(f64::from(self.canvas.0.max(self.canvas.1)) / 12.0);
        let side = wide / self.place(at).size[0].max(1.0) * w as f64;
        let start = (u as f32 * w as f32, v as f32 * h as f32);
        let spots = follow::follow(&frames, first, start, side as f32)
            .context("there is only an even surface at that place; pick one with an edge or a pattern")?;
        let out: Vec<Point> = times
            .iter()
            .zip(spots)
            .map(|(&t, s)| {
                let (x, y) = self.show(t, f64::from(s.x) / w as f64, f64::from(s.y) / h as f64);
                let zoom = self.place(t).size[0];
                Point { t, x, y, k: f64::from(s.k) * zoom, seen: s.score >= 0.55 }
            })
            .collect();
        Ok(smooth(bridge(out)))
    }

    fn face(&self, base: &Path, (from, to): (f64, f64)) -> Result<Vec<Point>> {
        let mut detector = FaceDetector::new(DEFAULT_SIZE.0, DEFAULT_SIZE.1)?;
        let found = faces::track_clip(base, self.clip, &mut detector, 10.0)?.context("no picture")?;
        let out: Vec<Point> = found
            .track
            .samples
            .iter()
            .filter(|s| s.t >= from - 1e-6 && s.t <= to + 1e-6)
            .map(|s| match &s.main {
                Some(f) => {
                    let (x, y) = self.show(s.t, f64::from(f.x + f.w / 2.0), f64::from(f.y + f.h / 2.0));
                    Point { t: s.t, x, y, k: f64::from(f.h) * self.place(s.t).size[1], seen: true }
                }
                None => Point { t: s.t, x: 0.0, y: 0.0, k: 1.0, seen: false },
            })
            .collect();
        Ok(smooth(bridge(out)))
    }
}

/// Fills the time out of sight with a straight way from the last to the
/// next place where it was seen.
fn bridge(mut p: Vec<Point>) -> Vec<Point> {
    let seen: Vec<usize> = (0..p.len()).filter(|&i| p[i].seen).collect();
    let (Some(&first), Some(&last)) = (seen.first(), seen.last()) else {
        return p;
    };
    for i in 0..p.len() {
        if p[i].seen {
            continue;
        }
        let a = seen.iter().rev().find(|&&s| s < i).copied().unwrap_or(first);
        let b = seen.iter().find(|&&s| s > i).copied().unwrap_or(last);
        let f = if b > a { (p[i].t - p[a].t) / (p[b].t - p[a].t) } else { 0.0 };
        let mix = |get: &dyn Fn(&Point) -> f64| get(&p[a]) + (get(&p[b]) - get(&p[a])) * f.clamp(0.0, 1.0);
        let (x, y, k) = (mix(&|q| q.x), mix(&|q| q.y), mix(&|q| q.k));
        (p[i].x, p[i].y, p[i].k) = (x, y, k);
    }
    p
}

/// Takes the jitter out: every point becomes the weighted mean of itself
/// and its neighbours.
fn smooth(p: Vec<Point>) -> Vec<Point> {
    let mix = |i: usize, get: &dyn Fn(&Point) -> f64| {
        if i == 0 || i + 1 == p.len() {
            return get(&p[i]);
        }
        0.25 * get(&p[i - 1]) + 0.5 * get(&p[i]) + 0.25 * get(&p[i + 1])
    };
    (0..p.len())
        .map(|i| Point { t: p[i].t, x: mix(i, &|q| q.x), y: mix(i, &|q| q.y), k: mix(i, &|q| q.k), seen: p[i].seen })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(t: f64, x: f64, seen: bool) -> Point {
        Point { t, x, y: 0.0, k: 1.0, seen }
    }

    #[test]
    fn bridges_what_was_out_of_sight() {
        let p =
            bridge(vec![point(0.0, 9.0, false), point(1.0, 0.0, true), point(2.0, 7.0, false), point(3.0, 10.0, true)]);
        assert_eq!(p.iter().map(|p| p.x).collect::<Vec<_>>(), [0.0, 0.0, 5.0, 10.0]);
        assert_eq!(gaps(&p), [(0.0, 0.0), (2.0, 2.0)]);
    }

    #[test]
    fn canvas_and_picture_points_match() {
        let mut clip = Clip::media("a.mp4", 1.0, 2.0);
        clip.transform.rotation = Anim::Const(30.0);
        clip.transform.scale = Anim::Const(1.5);
        clip.transform.x = Anim::Const(40.0);
        clip.transform.anchor_x = Anim::Const(0.2);
        let info = motion_media::MediaInfo {
            path: String::new(),
            duration: 2.0,
            has_video: true,
            has_audio: false,
            still: false,
            width: 640,
            height: 360,
            fps: 30.0,
            fps_exact: String::new(),
            video_codec: None,
            audio_codec: None,
            sample_rate: 0,
            channels: 0,
            pix_fmt: None,
            bit_rate: 0,
            size_bytes: 0,
        };
        let s =
            Stage { clip: &clip, path: PathBuf::new(), info, canvas: (1920, 1080), size: (1920.0, 1080.0), rate: 30.0 };
        let (x, y) = s.show(1.5, 0.3, 0.8);
        let (u, v) = s.find(1.5, x, y);
        assert!((u - 0.3).abs() < 1e-9 && (v - 0.8).abs() < 1e-9);
    }
}
