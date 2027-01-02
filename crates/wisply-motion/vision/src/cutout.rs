//! Cuts people out of their background: one matte per frame from the
//! Longpipe network on tract, steadied over time and sharpened along the
//! edges of the full picture. Anything else, like a product or an animal, is
//! found by BiRefNet_lite on ONNX Runtime.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow, bail};
use crossbeam_channel::bounded;
use motion_media::{MediaInfo, PixelFormat, frame_len, proc, stacked};
use ort::session::Session;
use tract_onnx::prelude::*;

use crate::{models, runtime};

/// Long and short side of the network's picture.
const SIDES: (usize, usize) = (640, 400);
/// Cutouts are at most this long on their longer side.
const MAX_SIDE: u32 = 1920;
/// Part of the baked file's name; changes when the matte would look different.
const VERSION: &str = "cutout1";

pub const MODELS: [&str; 2] = ["cutout-people", "cutout-people-portrait"];

/// Downloads what a cutout needs, unless it is there.
pub fn install(force: bool) -> Result<u64> {
    let mut loaded = 0;
    for id in MODELS {
        let m = models::install(id, force)?;
        loaded += if m.downloaded { m.bytes } else { 0 };
    }
    Ok(loaded)
}

pub fn is_ready() -> bool {
    MODELS.iter().all(|m| models::is_present(m))
}

/// What is to stay in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    People,
    /// Whatever stands out, people or not.
    Object,
}

pub const OBJECT: &str = "cutout-object";
/// Side of the square picture the object network takes.
const SQUARE: usize = 1024;

/// Downloads what cutting out objects needs, unless it is there.
pub fn install_objects(force: bool) -> Result<()> {
    runtime::install(force)?;
    models::install(OBJECT, force).map(drop)
}

/// The object network, and whether it runs on the graphics card.
struct Object {
    session: Session,
    card: bool,
}

impl Object {
    /// On the graphics card where there is one.
    fn new() -> Result<Object> {
        if !models::is_present(OBJECT) || !runtime::is_installed() {
            bail!("cutting out objects needs 240 MB once: `wisply motion setup objects`");
        }
        models::load(OBJECT)?;
        if cfg!(windows)
            && std::env::var_os("WISPLY_MOTION_CPU").is_none()
            && let Ok(session) = Object::open(true)
        {
            return Ok(Object { session, card: true });
        }
        Ok(Object { session: Object::open(false)?, card: false })
    }

    fn open(card: bool) -> Result<Session> {
        let env = runtime::environment()?;
        let b = Session::builder(&env).map_err(|e| anyhow!("{e}"))?;
        let mut b = if card {
            let dml = ort::ep::DirectML::default().build().error_on_failure();
            let b = b.with_memory_pattern(false).map_err(|e| anyhow!("{e}"))?;
            b.with_execution_providers([dml]).map_err(|e| anyhow!("{e}"))?
        } else {
            b.with_intra_threads((workers() * 2).clamp(1, 8)).map_err(|e| anyhow!("{e}"))?
        };
        b.commit_from_file(models::path(OBJECT)?).map_err(|e| anyhow!("cannot load the object model: {e}"))
    }

    /// The matte of one picture. A graphics card that is full, because a
    /// game or another model runs, hands the work over to the processor.
    fn see(&mut self, data: Vec<f32>, side: usize) -> Result<Vec<f32>> {
        if self.card {
            if let Ok(matte) = ask(&mut self.session, data.clone(), side) {
                return Ok(matte);
            }
            self.session = Object::open(false)?;
            self.card = false;
        }
        ask(&mut self.session, data, side)
    }
}

fn ask(session: &mut Session, data: Vec<f32>, side: usize) -> Result<Vec<f32>> {
    let input = ort::value::Tensor::from_array(([1usize, 3, side, side], data)).map_err(|e| anyhow!("{e}"))?;
    let out = session.run(ort::inputs![input]).map_err(|e| anyhow!("the object model failed: {e}"))?;
    let (_, raw) = out[out.len() - 1].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
    let open = raw.iter().any(|v| !(-0.01..=1.01).contains(v));
    Ok(raw.iter().map(|&v| if open { 1.0 / (1.0 + (-v).exp()) } else { v }).collect())
}

enum Brain {
    People(Arc<TypedSimplePlan>),
    Object(Mutex<Object>),
}

struct Network {
    brain: Brain,
    w: usize,
    h: usize,
}

enum Mind<'a> {
    People(TypedSimpleState, Arc<Tensor>),
    Object(&'a Mutex<Object>),
}

struct Worker<'a> {
    mind: Mind<'a>,
    w: usize,
    h: usize,
}

impl Network {
    fn new(keep: Keep, portrait: bool) -> Result<Network> {
        if keep == Keep::Object {
            return Ok(Network { brain: Brain::Object(Mutex::new(Object::new()?)), w: SQUARE, h: SQUARE });
        }
        let (w, h) = if portrait { (SIDES.1, SIDES.0) } else { SIDES };
        let bytes = models::load(MODELS[usize::from(portrait)])?;
        let plan = tract_onnx::onnx()
            .model_for_read(&mut &bytes[..])
            .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, h, w]).into()))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .context("cannot load the cutout model: run `wisply motion setup cutout --force`")?;
        Ok(Network { brain: Brain::People(plan), w, h })
    }

    fn worker(&self) -> Result<Worker<'_>> {
        let mind = match &self.brain {
            Brain::People(plan) => Mind::People(plan.spawn()?, Arc::new(Tensor::zero::<f32>(&[1, 3, self.h, self.w])?)),
            Brain::Object(s) => Mind::Object(s),
        };
        Ok(Worker { mind, w: self.w, h: self.h })
    }
}

/// A frame made small: its light (0..1) and the matte of the network.
struct Small {
    light: Vec<f32>,
    matte: Vec<f32>,
}

impl Small {
    /// Whether the matte keeps more than specks.
    fn shows(&self) -> bool {
        self.matte.iter().sum::<f32>() > self.matte.len() as f32 * 0.003
    }
}

impl Network {
    fn nothing(&self) -> anyhow::Error {
        match self.brain {
            Brain::Object(_) => anyhow!("nothing stands out from the background there, all of it would vanish"),
            _ => anyhow!("no person found, all of it would vanish | `object` keeps things and animals"),
        }
    }
}

/// Light to the three colours of pixel `i`, 0..1.
fn rgb(y: f32, u: f32, v: f32) -> [f32; 3] {
    let (y, u, v) = ((y - 16.0) * 1.164_384, u - 128.0, v - 128.0);
    [y + 1.792_741 * v, y - 0.213_249 * u - 0.532_909 * v, y + 2.112_402 * u].map(|c| (c / 255.0).clamp(0.0, 1.0))
}

impl Worker<'_> {
    fn run(&mut self, i420: &[u8], w: usize, h: usize) -> Result<Small> {
        let (nw, nh) = (self.w, self.h);
        let (y, u, v) = planes(i420, w, h);
        let light = shrink(y, w, h, nw, nh);
        let (u, v) = (shrink(u, w / 2, h / 2, nw, nh), shrink(v, w / 2, h / 2, nw, nh));
        let n = nw * nh;
        let fill = |out: &mut [f32], mean: [f32; 3], spread: [f32; 3]| {
            let (r, gb) = out.split_at_mut(n);
            let (g, b) = gb.split_at_mut(n);
            for i in 0..n {
                let c = rgb(light[i], u[i], v[i]);
                r[i] = (c[0] - mean[0]) / spread[0];
                g[i] = (c[1] - mean[1]) / spread[1];
                b[i] = (c[2] - mean[2]) / spread[2];
            }
        };
        let matte = match &mut self.mind {
            Mind::People(state, input) => {
                {
                    let mut view = Arc::make_mut(input).try_as_plain_ram_mut()?;
                    fill(view.as_slice_mut::<f32>()?, [0.0; 3], [1.0; 3]);
                }
                let out = state.run(tvec![input.clone().into_tvalue()])?;
                out[0].try_as_plain_ram()?.as_slice::<f32>()?.to_vec()
            }
            Mind::Object(net) => {
                let mut data = vec![0.0; 3 * n];
                fill(&mut data, [0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
                net.lock().unwrap_or_else(|e| e.into_inner()).see(data, nw)?
            }
        };
        if matte.len() != nw * nh {
            bail!("the cutout model gave {} values, not {}", matte.len(), nw * nh);
        }
        Ok(Small { light: light.into_iter().map(|v| v / 255.0).collect(), matte })
    }
}

fn planes(i420: &[u8], w: usize, h: usize) -> (&[u8], &[u8], &[u8]) {
    let (y, c) = i420.split_at(w * h);
    let (u, v) = c.split_at((w / 2) * (h / 2));
    (y, u, v)
}

/// Scales a plane to `dw` x `dh`; every target pixel is the mean of the
/// source pixels it covers.
fn shrink(src: &[u8], w: usize, h: usize, dw: usize, dh: usize) -> Vec<f32> {
    let spans = |n: usize, d: usize| -> Vec<(usize, usize)> {
        (0..d)
            .map(|i| {
                let a = (i * n / d).min(n - 1);
                (a, ((i + 1) * n / d).clamp(a + 1, n))
            })
            .collect()
    };
    let (cols, rows) = (spans(w, dw), spans(h, dh));
    let mut out = Vec::with_capacity(dw * dh);
    let mut sums = vec![0u32; w];
    for (y0, y1) in rows {
        sums.fill(0);
        for row in src[y0 * w..y1 * w].chunks_exact(w) {
            for (s, &p) in sums.iter_mut().zip(row) {
                *s += u32::from(p);
            }
        }
        for &(x0, x1) in &cols {
            let sum: u32 = sums[x0..x1].iter().sum();
            out.push(sum as f32 / ((x1 - x0) * (y1 - y0)) as f32);
        }
    }
    out
}

/// Takes the flicker out: small changes are followed slowly, real movement
/// at once.
fn steady(last: &mut Vec<f32>, matte: &mut [f32]) {
    if last.len() == matte.len() {
        for (m, l) in matte.iter_mut().zip(last.iter()) {
            let k = ((*m - l).abs() / 0.25).min(1.0);
            *m = l + (*m - l) * (0.35 + 0.65 * k * k * (3.0 - 2.0 * k));
        }
    }
    last.clear();
    last.extend_from_slice(matte);
}

/// Mean over a square of `2 r + 1` pixels, clamped at the border.
fn blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |src: &[f32], n: usize, lines: usize, step: usize, next: usize| {
        let mut out = vec![0.0; src.len()];
        for line in 0..lines {
            let at = |i: usize| src[line * next + i * step];
            let mut sum: f32 = (0..=r.min(n - 1)).map(at).sum();
            for i in 0..n {
                let (a, b) = (i.saturating_sub(r), (i + r).min(n - 1));
                out[line * next + i * step] = sum / (b - a + 1) as f32;
                if i + r + 1 < n {
                    sum += at(i + r + 1);
                }
                if i >= r {
                    sum -= at(i - r);
                }
            }
        }
        out
    };
    let rows = pass(v, w, h, 1, w);
    pass(&rows, h, w, w, 1)
}

/// The matte at full size. Where the picture has an edge, the matte follows
/// it (a guided filter on the light); where it has none, the matte is only
/// scaled up.
fn refine(s: &Small, (sw, sh): (usize, usize), y: &[u8], w: usize, h: usize, out: &mut Vec<u8>) {
    const R: usize = 2;
    const EPS: f32 = 6e-4;
    let mul = |a: &[f32], b: &[f32]| -> Vec<f32> { a.iter().zip(b).map(|(a, b)| a * b).collect() };
    let (ml, mm) = (blur(&s.light, sw, sh, R), blur(&s.matte, sw, sh, R));
    let ll = blur(&mul(&s.light, &s.light), sw, sh, R);
    let lm = blur(&mul(&s.light, &s.matte), sw, sh, R);
    let (mut gain, mut base) = (vec![0.0f32; sw * sh], vec![0.0f32; sw * sh]);
    for i in 0..sw * sh {
        let var = (ll[i] - ml[i] * ml[i]).max(0.0);
        let a = (lm[i] - ml[i] * mm[i]) / (var + EPS);
        let sure = var / (var + EPS);
        gain[i] = a * sure;
        base[i] = (mm[i] - a * ml[i]) * sure + s.matte[i] * (1.0 - sure);
    }
    let (gain, base) = (blur(&gain, sw, sh, 1), blur(&base, sw, sh, 1));
    let steps = |n: usize, d: usize| -> Vec<(usize, usize, f32)> {
        (0..n)
            .map(|i| {
                let p = ((i as f32 + 0.5) * d as f32 / n as f32 - 0.5).max(0.0);
                let a = (p as usize).min(d - 1);
                (a, (a + 1).min(d - 1), p - a as f32)
            })
            .collect()
    };
    let (cols, rows) = (steps(w, sw), steps(h, sh));
    out.clear();
    out.reserve(w * h);
    let (mut g, mut b) = (vec![0.0f32; sw], vec![0.0f32; sw]);
    for (&(r0, r1, f), line) in rows.iter().zip(y.chunks_exact(w)) {
        for x in 0..sw {
            g[x] = gain[r0 * sw + x] * (1.0 - f) + gain[r1 * sw + x] * f;
            b[x] = base[r0 * sw + x] * (1.0 - f) + base[r1 * sw + x] * f;
        }
        out.extend(cols.iter().zip(line).map(|(&(c0, c1, f), &p)| {
            let a = (g[c0] * (1.0 - f) + g[c1] * f) * (f32::from(p) / 255.0) + b[c0] * (1.0 - f) + b[c1] * f;
            (((a - 0.04) / 0.92).clamp(0.0, 1.0) * 255.0 + 0.5) as u8
        }));
    }
}

/// A finished cutout.
#[derive(Debug)]
pub struct Cutout {
    pub path: PathBuf,
    pub reused: bool,
    pub frames: u64,
}

fn size(info: &MediaInfo) -> (u32, u32) {
    let k = (f64::from(MAX_SIDE) / f64::from(info.width.max(info.height).max(1))).min(1.0);
    let even = |v: u32| ((f64::from(v) * k / 2.0).round() as u32 * 2).max(2);
    (even(info.width), even(info.height))
}

/// Where the cutout of `from..to` of `src` lives, made or not.
pub fn file(src: &Path, info: &MediaInfo, keep: Keep, (from, to): (f64, f64), dir: &Path) -> PathBuf {
    let kind = if keep == Keep::Object { "|object" } else { "" };
    let what = format!("{VERSION}|{from:.3}|{to:.3}{kind}");
    let end = if info.still { ".png" } else { stacked::SUFFIX };
    dir.join(format!("{}{end}", motion_media::bake::key(src, &what)))
}

/// Cuts the people or the object in `from..to` of `src` out, into a file in `dir`. A file
/// that is there already is used again. `tell` hears how far it is, 0..1.
pub fn cut(
    src: &Path,
    info: &MediaInfo,
    keep: Keep,
    range: (f64, f64),
    dir: &Path,
    tell: &mut dyn FnMut(f64),
) -> Result<Cutout> {
    let out = file(src, info, keep, range, dir);
    if out.is_file() {
        return Ok(Cutout { path: out, reused: true, frames: 0 });
    }
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let (w, h) = size(info);
    let net = Network::new(keep, h > w)?;
    let part = out.with_extension("part");
    let _slot = proc::JobSlots::global().acquire();
    let made = if info.still {
        picture(src, &net, (w, h), &part).map(|()| 1)
    } else {
        film(src, info, range, &net, (w, h), &part, tell)
    };
    match made {
        Ok(frames) => {
            std::fs::rename(&part, &out).with_context(|| format!("cannot write {}", out.display()))?;
            Ok(Cutout { path: out, reused: false, frames })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e.context(format!("cannot cut out {}", src.display())))
        }
    }
}

fn picture(src: &Path, net: &Network, (w, h): (u32, u32), part: &Path) -> Result<()> {
    let mut rgba = motion_media::decode_image(src, w, h, 0.0)?.data;
    let mut cmd = reader(src, 0.0, None, "1", (w, h));
    let out = cmd.output().context("cannot start ffmpeg")?;
    let len = frame_len(w, h, PixelFormat::I420);
    let i420 = out.stdout.get(..len).context("no picture")?;
    let (w, h) = (w as usize, h as usize);
    let small = net.worker()?.run(i420, w, h)?;
    if !small.shows() {
        return Err(net.nothing());
    }
    let mut matte = Vec::new();
    refine(&small, (net.w, net.h), &i420[..w * h], w, h, &mut matte);
    for (px, a) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(matte) {
        px[3] = (u32::from(px[3]) * u32::from(a) / 255) as u8;
    }
    motion_media::write_png(part, w as u32, h as u32, &rgba)
}

fn reader(src: &Path, from: f64, len: Option<f64>, fps: &str, (w, h): (u32, u32)) -> std::process::Command {
    let mut cmd = proc::ffmpeg();
    if let Some(len) = len {
        cmd.args(["-hwaccel", "auto", "-ss", &proc::ts(from), "-t", &proc::ts(len)]);
    }
    cmd.arg("-i").arg(src);
    let whole = if len.is_some() { format!("fps={fps},") } else { String::new() };
    let picture = format!("{whole}scale={w}:{h}:flags=bicubic:out_color_matrix=bt709:out_range=tv,format=yuv420p");
    cmd.args(["-an", "-sn", "-dn", "-vf", &picture]);
    if len.is_none() {
        cmd.args(["-frames:v", "1"]);
    }
    cmd.args(["-f", "rawvideo", "-"]);
    cmd
}

/// Kills its process when the work ends early.
struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        proc::kill(&mut self.0);
    }
}

fn workers() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let asked = std::env::var("WISPLY_MOTION_THREADS").ok().and_then(|v| v.parse().ok());
    asked.unwrap_or(cores / 3).clamp(1, 6)
}

fn film(
    src: &Path,
    info: &MediaInfo,
    (from, to): (f64, f64),
    net: &Network,
    (w, h): (u32, u32),
    part: &Path,
    tell: &mut dyn FnMut(f64),
) -> Result<u64> {
    let len = to - from;
    let fps = if info.fps_exact.is_empty() { "30" } else { info.fps_exact.as_str() };
    let total = (len * info.fps.max(1.0)).round().max(1.0);
    let mut decode = reader(src, from, Some(len), fps, (w, h)).spawn().context("cannot start ffmpeg")?;
    let mut pictures = decode.stdout.take().context("no ffmpeg stdout")?;
    let why = proc::drain_stderr(decode.stderr.take());

    let mut cmd = proc::ffmpeg();
    cmd.args(["-y", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-color_range", "tv", "-colorspace", "bt709"]);
    cmd.args(["-video_size", &format!("{w}x{}", h * 2), "-framerate", fps, "-i", "-"]);
    if info.has_audio {
        cmd.args(["-ss", &proc::ts(from), "-t", &proc::ts(len)]).arg("-i").arg(src);
        cmd.args(["-map", "0:v:0", "-map", "1:a:0", "-c:a", "aac", "-b:a", "256k"]);
    }
    cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "15", "-g", "30", "-bf", "0"]);
    cmd.args(["-pix_fmt", "yuv420p", "-color_primaries", "bt709", "-color_trc", "bt709", "-threads", "3"]);
    cmd.args(["-movflags", "+faststart", "-f", "mp4"]).arg(part);
    cmd.stdin(Stdio::piped()).stdout(Stdio::null());
    let mut encode = cmd.spawn().context("cannot start ffmpeg")?;
    let mut sink = encode.stdin.take();
    let trouble = proc::drain_stderr(encode.stderr.take());

    let size = (net.w, net.h);
    let bytes = frame_len(w, h, PixelFormat::I420);
    let (w, h) = (w as usize, h as usize);
    let count = if matches!(net.brain, Brain::Object(_)) { 2 } else { workers() };
    let (jobs, work) = bounded::<(u64, Vec<u8>)>(1);
    let (results, done) = bounded::<Result<(u64, Vec<u8>, Small)>>(1);
    let (decode, mut encode) = (Guard(decode), Guard(encode));
    let frames = std::thread::scope(|scope| -> Result<u64> {
        scope.spawn(move || {
            for n in 0.. {
                let mut buf = vec![0; bytes];
                if pictures.read_exact(&mut buf).is_err() || jobs.send((n, buf)).is_err() {
                    break;
                }
            }
        });
        for _ in 0..count {
            let (work, results) = (work.clone(), results.clone());
            scope.spawn(move || {
                let mut worker = match net.worker() {
                    Ok(w) => w,
                    Err(e) => {
                        let _ = results.send(Err(e));
                        return;
                    }
                };
                for (n, buf) in work {
                    let small = worker.run(&buf, w, h);
                    if results.send(small.map(|s| (n, buf, s))).is_err() {
                        break;
                    }
                }
            });
        }
        drop((work, results));
        let decode = decode;
        let done = done;
        let mut waiting = BTreeMap::new();
        let (mut next, mut last) = (0, Vec::new());
        let mut shows = false;
        let (mut matte, mut frame) = (Vec::new(), Vec::new());
        for r in &done {
            let (n, buf, small) = r?;
            waiting.insert(n, (buf, small));
            while let Some((buf, mut small)) = waiting.remove(&next) {
                shows |= small.shows();
                steady(&mut last, &mut small.matte);
                refine(&small, size, &buf[..w * h], w, h, &mut matte);
                stacked::stack(&buf, &matte, &mut frame);
                let sink = sink.as_mut().context("no ffmpeg stdin")?;
                sink.write_all(&frame).context("ffmpeg stopped taking frames")?;
                next += 1;
                tell((next as f64 / total).min(1.0));
            }
        }
        drop(decode);
        if next > 0 && !shows {
            return Err(net.nothing());
        }
        Ok(next)
    });
    drop(sink.take());
    let frames = match frames {
        Ok(n) => n,
        Err(e) => {
            drop(encode);
            let said = trouble.join().unwrap_or_default();
            return Err(if said.is_empty() || e.to_string().contains("would vanish") {
                e
            } else {
                anyhow!("{e:#}: {said}")
            });
        }
    };
    if frames == 0 {
        bail!("no pictures: {}", why.join().unwrap_or_default());
    }
    let status = encode.0.wait()?;
    if !status.success() {
        bail!("ffmpeg could not write it: {}", trouble.join().unwrap_or_default());
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_by_the_mean() {
        let src = [0, 10, 20, 30, 40, 50, 60, 70];
        assert_eq!(shrink(&src, 4, 2, 2, 1), [25.0, 45.0]);
        assert_eq!(shrink(&[7], 1, 1, 2, 2), [7.0; 4]);
    }

    #[test]
    fn blurs_with_a_clamped_border() {
        let v = [0.0, 0.0, 3.0, 0.0, 0.0];
        assert_eq!(blur(&v, 5, 1, 1), [0.0, 1.0, 1.0, 1.0, 0.0]);
        assert_eq!(blur(&v, 1, 5, 1), [0.0, 1.0, 1.0, 1.0, 0.0]);
        assert_eq!(blur(&[2.0; 12], 4, 3, 5), [2.0; 12]);
    }

    #[test]
    fn steadies_noise_but_follows_movement() {
        let mut last = Vec::new();
        steady(&mut last, &mut [0.5, 0.0]);
        let mut now = [0.52, 1.0];
        steady(&mut last, &mut now);
        assert!(now[0] < 0.51 && now[0] > 0.5, "{now:?}");
        assert!((now[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn the_matte_follows_the_edge_of_the_picture() {
        let (sw, sh, w, h) = (40, 20, 160, 80);
        let light: Vec<f32> = (0..sw * sh).map(|i| if i % sw < 20 { 0.2 } else { 0.8 }).collect();
        let soft = |x: usize| ((x as f32 - 17.0) / 5.0).clamp(0.0, 1.0);
        let matte = (0..sw * sh).map(|i| soft(i % sw)).collect();
        let y: Vec<u8> = (0..w * h).map(|i| if i % w < 80 { 51 } else { 204 }).collect();
        let mut out = Vec::new();
        refine(&Small { light, matte }, (sw, sh), &y, w, h, &mut out);
        let row = &out[40 * w..41 * w];
        assert!(row[60] < 20 && row[100] > 235, "{row:?}");
        assert!(row[82] - row[77] > 90, "{row:?}");
        let flat = Small { light: vec![0.5; sw * sh], matte: vec![1.0; sw * sh] };
        refine(&flat, (sw, sh), &vec![128; w * h], w, h, &mut out);
        assert!(out.iter().all(|a| *a == 255));
    }
}
