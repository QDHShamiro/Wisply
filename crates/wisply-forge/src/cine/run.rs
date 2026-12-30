//! `--frames` and `--film` of a scene with film features: the time line of the shots, one frame
//! after the other (finished ones are kept), and the mp4 through an `ffmpeg` on the PATH.

use super::geo::{Geo, MAX_TRIS, Pose};
use super::indoor::Indoor;
use super::motion::Movers;
use super::raster::Cam;
use super::render::{self, BEST, DRAFT, Frame, GOOD, Quality, Shadow, World};
use super::water::{self, Waves};
use super::{Nature, particles, post, sky};
use crate::env::{Env, EnvSpec};
use crate::film::Frames;
use crate::math::{V3, v3};
use crate::motion::{CamKey, Motion};
use crate::pipeline::{BuildResult, Model};
use crate::render::{Img, Mips};
use crate::tex::Tex;
use std::path::{Path, PathBuf};

/// Does this film need the film renderer?
pub fn wanted(model: &Model, f: &Frames) -> bool {
    f.quality.is_some() || f.film.is_some() || f.at.is_some() || model.nature.as_ref().is_some_and(|n| n.filmed())
}

const MAX_FRAMES: usize = 20_000;
/// Most pixels of one frame (3840x2160).
const MAX_PIXELS: usize = 3840 * 2160;

/// Which shot shows a second of the film.
struct Cut {
    start: f32,
    secs: f32,
    fade: f32,
    out: f32,
    cams: std::ops::Range<usize>,
}

fn cuts(n: &Nature, cams: usize, total: f32) -> Vec<Cut> {
    if n.shots.is_empty() {
        return vec![Cut { start: 0.0, secs: total, fade: 0.0, out: 0.0, cams: 0..cams }];
    }
    let mut start = 0.0;
    let mut out = Vec::new();
    for (i, s) in n.shots.iter().enumerate() {
        let to = n.shots.get(i + 1).map_or(cams, |x| x.cam_from).min(cams);
        out.push(Cut { start, secs: s.secs, fade: s.fade, out: s.out, cams: s.cam_from.min(to)..to });
        start += s.secs;
    }
    out
}

/// The nature of a model, moved like the model was to stand on the ground.
fn placed(n: &Nature, shift: V3) -> Nature {
    let mut n = n.clone();
    // only for the height of the mirror; the waves keep their own places
    for w in &mut n.water {
        w.center += shift;
        w.path.iter_mut().for_each(|p| *p += shift);
    }
    n.falls.iter_mut().for_each(|w| w.foot += shift);
    if let Some(f) = &mut n.fog {
        f.base += shift.y;
    }
    if let Some(c) = &mut n.clouds {
        c.at += shift.y;
    }
    n.emit.iter_mut().for_each(|e| e.at += shift);
    n.houses.iter_mut().for_each(|h| *h = h.moved(shift));
    n.lens.iter_mut().for_each(|l| l.at = l.at.map(|p| p + shift));
    n
}

/// Everything that stays the same over all frames.
struct Stage<'a> {
    model: &'a Model,
    nature: Nature,
    motion: &'a Motion,
    geo: Geo,
    env: Env,
    waves: Vec<Waves>,
    beds: Vec<Option<f32>>,
    movers: Movers<'a>,
    cuts: Vec<Cut>,
    total: f32,
    fps: f32,
    size: (usize, usize),
    quality: Quality,
    /// what the last frame drew that the next may take over
    kept: std::sync::Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    /// the pose the shadow maps were drawn for, and the maps
    shadow: Option<(Vec<V3>, Shadow)>,
    /// cameras and poses at both ends of the shutter, and the solid picture they gave
    solid: Option<(Cam, Cam, Vec<V3>, Vec<V3>, Frame)>,
    mirror: Option<Frame>,
}

impl<'a> Stage<'a> {
    fn camera(&self, cut: &Cut, t: f32, bounds: &crate::math::Aabb) -> Cam {
        let aspect = self.size.0 as f32 / self.size.1 as f32;
        let u = ((t - cut.start) / (cut.secs - 1.0 / self.fps).max(1e-3)).clamp(0.0, 1.0);
        let key: Option<CamKey> = crate::film::camera(&self.motion.cams[cut.cams.clone()], u);
        match key {
            Some(k) => Cam::look(k.eye + self.model.shift, k.look + self.model.shift, k.fov, aspect),
            None => {
                let (c, r) = (bounds.center(), (bounds.size().len() * 0.5).max(0.1));
                let fov = 34.0f32;
                let dist = r / (fov.to_radians() * 0.5).tan() * if aspect < 1.0 { 1.0 / aspect } else { 0.95 };
                Cam::look(c + v3(0.75, 0.5, 1.0).norm() * dist, c, fov, aspect)
            }
        }
    }

    fn pose(&self, t: f32) -> Pose {
        self.geo.pose(&self.movers.at(t), &self.waves, t, self.total)
    }

    /// The finished picture of second `t`, with its depth.
    fn picture(&self, world: &World, t: f32) -> (Vec<u8>, Frame) {
        let prof = std::env::var_os("FORGE_PROF").is_some();
        let clock = std::time::Instant::now();
        let lap = |what: &str| {
            if prof {
                eprintln!("  {what} {:?}", clock.elapsed());
            }
        };
        let i = self.cuts.iter().rposition(|c| c.start <= t + 1e-4).unwrap_or(0);
        let cut = &self.cuts[i];
        // the shutter is open half a frame; never across a cut
        let before = t - 0.5 / self.fps;
        let cam = self.camera(cut, t, &world.bounds);
        let cam0 = self.camera(cut, before.max(cut.start), &world.bounds);
        let pose = self.pose(t);
        let pose0 = self.pose(before);
        lap("pose");
        // where nothing moved since the last frame, the light falls as it did
        let mut kept = self.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Kept { shadow, solid, mirror: seen } = &mut *kept;
        if shadow.as_ref().is_none_or(|k| k.0 != pose.pos) {
            *shadow = Some((pose.pos.clone(), Shadow::build(world, &pose)));
            *solid = None;
        }
        let Some((_, sh)) = shadow.as_ref() else { unreachable!("filled above") };
        lap("shadow");
        let (w, h) = self.size;
        // and where the camera rests too, the solid things look as they did
        let same = solid.as_ref().is_some_and(|k| k.0 == cam && k.1 == cam0 && k.2 == pose.pos && k.3 == pose0.pos);
        let mut f = match solid {
            Some(k) if same => k.4.clone(),
            _ => {
                let f = render::solid(world, &cam, &pose, (&cam0, &pose0), sh, w, h);
                *solid = Some((cam, cam0, pose.pos.clone(), pose0.pos.clone(), f.clone()));
                *seen = None;
                f
            }
        };
        lap("solid");
        if !self.nature.water.is_empty() || !self.nature.falls.is_empty() {
            let mirror = water::level(&self.nature.water).filter(|&l| cam.eye.y > l).map(|l| {
                let mut m = seen.get_or_insert_with(|| water::reflection(world, &cam, &pose, sh, l, w, h)).clone();
                if let Some(c) = &self.nature.clouds {
                    sky::clouds(world, c, &water::mirrored(&cam, l), t, self.total, &mut m);
                }
                m
            });
            let pass = water::Pass {
                water: &self.nature.water,
                falls: &self.nature.falls,
                waves: &self.waves,
                beds: &self.beds,
                t,
                total: self.total,
            };
            water::draw(world, &pass, &cam, &cam0, &pose, sh, mirror.as_ref(), &mut f);
            lap("water");
        }
        render::glass(world, &cam, &pose, sh, &mut f);
        lap("glass");
        let n = &self.nature;
        if let Some(c) = &n.clouds {
            sky::clouds(world, c, &cam, t, self.total, &mut f);
            lap("clouds");
        }
        if n.rays > 0.0 {
            sky::rays(world, sh, &cam, n.rays, &mut f);
            lap("rays");
        }
        let haze = n.fog.as_ref().map(|x| sky::Haze::new(x, world, &cam));
        if let Some(h) = &haze {
            h.apply(&cam, &mut f);
            lap("fog");
        }
        if !n.emit.is_empty() || !n.falls.is_empty() {
            let pass = particles::Pass { emit: &n.emit, falls: &n.falls, t, total: self.total };
            particles::draw(world, &pass, &cam, haze.as_ref(), &mut f);
            lap("particles");
        }
        let post_lap = render::lapper("post");
        post::motion_blur(&mut f, &self.quality);
        post_lap("motion");
        if let Some(l) = self.nature.lens.iter().find(|l| l.shot == i)
            && l.blur > 0.0
        {
            let dist = l.at.map_or(l.dist, |p| (p - cam.eye).dot(cam.fwd));
            post::depth_of_field(&mut f, dist.max(0.1), l.blur, &self.quality);
        }
        post_lap("dof");
        post::bloom(&mut f);
        post_lap("bloom");
        let ramp = |len: f32, at: f32| if len > 0.0 { (at / len).clamp(0.0, 1.0) } else { 1.0 };
        let fade = ramp(cut.fade, t - cut.start) * ramp(cut.out, cut.start + cut.secs - t - 1.0 / self.fps);
        let rgb = post::finish(&f, fade, self.env.rig.is_some());
        post_lap("finish");
        lap("post");
        (rgb, f)
    }
}

/// Seconds of the film.
fn length(n: &Nature, motion: &Motion, secs: Option<f32>) -> f32 {
    if !n.shots.is_empty() {
        return n.shots.iter().map(|s| s.secs).sum();
    }
    if let Some(s) = secs {
        return s;
    }
    let moving = !n.water.is_empty() || !n.falls.is_empty() || !n.emit.is_empty() || !n.sway.is_empty();
    let travel = n.travel.iter().filter_map(|t| t.secs).fold(0.0, f32::max);
    let own = crate::film::length(motion);
    if travel > 0.0 {
        travel.max(own)
    } else if (moving || !n.travel.is_empty()) && own < 1.0 {
        4.0
    } else {
        own
    }
}

fn mips(texs: &[Option<Tex>]) -> Vec<Option<Mips<'_>>> {
    texs.iter().map(|t| t.as_ref().map(Mips::new)).collect()
}

/// The stage of a model, or why there is none.
fn stage<'a>(model: &'a Model, motion: &'a Motion, f: &Frames) -> Result<Stage<'a>, String> {
    let nature = placed(model.nature.as_deref().unwrap_or(&Nature::default()), model.shift);
    let secs = length(&nature, motion, f.secs);
    let n = ((secs * f.fps).round() as usize).max(1);
    if n > MAX_FRAMES {
        return Err(format!("{n} frames (max {MAX_FRAMES}) | hint: fewer secs= or a lower fps="));
    }
    if f.w * f.h > MAX_PIXELS {
        return Err(format!("{}x{} is too large for a film | hint: size=1920x1080", f.w, f.h));
    }
    // loops close over exactly the frames that are written
    let total = n as f32 / f.fps;
    let movers = Movers::new(model, &nature, total);
    let geo = Geo::new(model, &nature, &movers.bent());
    if geo.tri.len() > MAX_TRIS {
        return Err(format!("{} triangles (max {MAX_TRIS}) | hint: fewer plants or less grass", geo.tri.len()));
    }
    let spec = nature.env.clone().unwrap_or_else(|| EnvSpec {
        what: "noon".into(),
        file: false,
        turn: 0.0,
        ev: 0.0,
        bg: true,
        line: 1,
    });
    let mut env = Env::load(&spec, &nature.dir).map_err(|e| format!("env: {e} | hint: env noon"))?;
    // the studio stands where the first camera of the film is and stays there
    if let Some(k) = crate::film::camera(&motion.cams, 0.0) {
        let d = k.eye - k.look;
        env.aim(d.x.atan2(d.z));
    }
    let written = model.nature.as_deref().map_or(&[][..], |n| &n.water);
    let waves = written
        .iter()
        .map(|w| {
            let mut waves = Waves::new(w, total);
            waves.offset = model.shift;
            waves
        })
        .collect();
    let beds = geo.beds(nature.water.len());
    let cuts = cuts(&nature, motion.cams.len(), total);
    let quality = match f.quality {
        Some(0) => DRAFT,
        Some(2) => BEST,
        _ => GOOD,
    };
    let kept = Default::default();
    Ok(Stage {
        model,
        nature,
        motion,
        geo,
        env,
        waves,
        beds,
        movers,
        cuts,
        total,
        fps: f.fps,
        size: (f.w, f.h),
        quality,
        kept,
    })
}

fn world<'a>(s: &'a Stage, texs: &'a [Option<Tex>]) -> World<'a> {
    let looks: Vec<Pose> = (0..9).map(|i| s.pose(s.total * i as f32 / 8.0)).collect();
    let bounds = s.geo.solid_bounds(&looks);
    let (sun, sun_col) = s.env.sun.unwrap_or((v3(0.0, 1.0, 0.0), V3::ZERO));
    // a set in the studio stands on its polished floor, with or without water
    let floor = (s.nature.water.is_empty() || s.env.rig.is_some()) && !bounds.is_empty();
    World {
        geo: &s.geo,
        mats: &s.model.mats,
        texs: mips(texs),
        env: &s.env,
        sun,
        sun_col,
        bounds,
        ground: floor.then_some(bounds.min.y - 0.002),
        quality: s.quality,
        indoor: Indoor::new(&s.nature.houses, &s.env).over(&s.geo, &s.model.mats, &looks),
    }
}

/// Says when a film's picture would look different, so that old frames are not kept.
fn stamp(s: &Stage, f: &Frames) -> String {
    let mut d = format!(
        "{:?} {:?} {:?} {} {} {} {} {}",
        s.nature,
        s.motion,
        s.quality,
        s.total,
        f.fps,
        f.w,
        f.h,
        super::VERSION
    )
    .into_bytes();
    for m in &s.model.mats {
        d.extend(format!("{} {:?}", m.key, m.base).into_bytes());
    }
    let p = s.pose(0.0);
    d.extend(p.pos.iter().flat_map(|v| v.arr()).flat_map(f32::to_le_bytes));
    format!("{:016x}\n", crate::math::fnv64(&d))
}

/// Write through a second name, so a file that is there is complete.
fn write_whole(p: &Path, data: &[u8], w: usize, h: usize, chan: usize) -> std::io::Result<()> {
    let part = p.with_extension("part");
    crate::tex::write_png(&part, data, w, h, chan)?;
    std::fs::rename(&part, p)
}

/// A film may run for long: it takes half of the cores, so the PC stays usable.
/// `RAYON_NUM_THREADS` overrides.
fn gently(job: impl FnOnce() + Send) {
    let half = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    let pool = match std::env::var_os("RAYON_NUM_THREADS") {
        Some(_) => None,
        None => rayon::ThreadPoolBuilder::new().num_threads(half).build().ok(),
    };
    match pool {
        Some(p) => p.install(job),
        None => job(),
    }
}

pub fn frames(file: &str, model: &Model, texs: &[Option<Tex>], f: &Frames, r: &mut BuildResult) {
    gently(|| film(file, model, texs, f, r));
}

fn film(file: &str, model: &Model, texs: &[Option<Tex>], f: &Frames, r: &mut BuildResult) {
    let fail = |r: &mut BuildResult, what: String| {
        r.ok = false;
        let (msg, hint) = what.split_once(" | hint: ").unwrap_or((&what, "check the folder"));
        r.diags.push(format!("{file}:1:1: error: film: {msg} | hint: {hint}"));
    };
    let none = Motion::default();
    let motion = model.motion.as_deref().unwrap_or(&none);
    let s = match stage(model, motion, f) {
        Ok(s) => s,
        Err(e) => return fail(r, e),
    };
    let dir = if f.dir.as_os_str().is_empty() {
        let mut d = f.film.clone().unwrap_or_else(|| PathBuf::from("film.mp4")).into_os_string();
        d.push(".frames");
        PathBuf::from(d)
    } else {
        f.dir.clone()
    };
    let dirs = [(true, dir.clone()), (f.depth, dir.join("depth")), (f.mask, dir.join("mask"))];
    for (_, d) in dirs.iter().filter(|d| d.0) {
        if let Err(e) = std::fs::create_dir_all(d) {
            return lost(r, d, &e);
        }
    }
    let n = (s.total * f.fps).round() as usize;
    let world = world(&s, texs);
    let mark = stamp(&s, f);
    let mark_file = dir.join("film.stamp");
    let same = std::fs::read_to_string(&mark_file).is_ok_and(|m| m == mark);
    if !same {
        if let Err(e) = std::fs::write(&mark_file, &mark) {
            return lost(r, &mark_file, &e);
        }
        // frames of another picture must not pass for finished ones
        for i in 0..n {
            for (_, d) in &dirs {
                let _ = std::fs::remove_file(d.join(format!("{:04}.png", i + 1)));
            }
        }
    }
    let only = f.at.map(|t| ((t * f.fps).round().max(0.0) as usize).min(n - 1));
    let (mut made, mut kept) = (0, 0);
    for i in 0..n {
        if only.is_some_and(|k| k != i) {
            continue;
        }
        let name = format!("{:04}.png", i + 1);
        if dirs.iter().filter(|d| d.0).all(|d| d.1.join(&name).is_file()) {
            kept += 1;
            continue;
        }
        let (rgb, frame) = s.picture(&world, i as f32 / f.fps);
        let lap = render::lapper("file");
        let wrote = write_whole(&dirs[0].1.join(&name), &rgb, f.w, f.h, 3).and_then(|()| {
            if f.mask {
                let px: Vec<u8> = frame.z.iter().map(|z| if z.is_finite() { 255 } else { 0 }).collect();
                write_whole(&dirs[2].1.join(&name), &px, f.w, f.h, 1)?;
            }
            if f.depth {
                // white is near; the same metres are the same grey in every frame
                let reach = world.bounds.size().len().max(1.0) * 3.0;
                let grey = |z: &f32| if z.is_finite() { 1.0 - z / reach } else { 0.0 };
                let px: Vec<u8> = frame.z.iter().map(|z| (grey(z).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect();
                write_whole(&dirs[1].1.join(&name), &px, f.w, f.h, 1)?;
            }
            Ok(())
        });
        if let Err(e) = wrote {
            return lost(r, &dir, &e);
        }
        lap("png");
        made += 1;
    }
    let shown = dir.to_string_lossy().replace('\\', "/");
    let q = match s.quality {
        x if x == DRAFT => "draft",
        x if x == BEST => "best",
        _ => "good",
    };
    let old = if kept > 0 { format!(", {kept} kept from before") } else { String::new() };
    r.notes.push(format!("frames {} ({}x{}, {} fps, {q}{old}) in {shown}", made + kept, f.w, f.h, f.fps));
    if let Some(out) = &f.film
        && only.is_none()
    {
        match mp4(&dir, out, f.fps, n) {
            Ok(()) => r.written.push(out.to_string_lossy().replace('\\', "/")),
            Err(e) => fail(r, e),
        }
    }
}

/// A picture or folder of the film that could not be written: named with the reason.
fn lost(r: &mut BuildResult, path: &Path, why: &dyn std::fmt::Display) {
    r.ok = false;
    r.diags.push(crate::cannot_write(path, why));
}

fn mp4(dir: &Path, out: &Path, fps: f32, n: usize) -> Result<(), String> {
    let out = std::path::absolute(out).map_err(|e| format!("bad film path: {e}"))?;
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("cannot make {}: {e}", p.display()))?;
    }
    // a fixed thread count and no time stamps: the same frames make the same file
    let run = std::process::Command::new("ffmpeg")
        .current_dir(dir)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-framerate"])
        .arg(fps.to_string())
        .args(["-start_number", "1", "-i", "%04d.png", "-frames:v"])
        .arg(n.to_string())
        .args(["-vf", "pad=ceil(iw/2)*2:ceil(ih/2)*2", "-c:v", "libx264", "-crf", "18", "-pix_fmt", "yuv420p"])
        .args(["-threads", "4", "-fflags", "+bitexact", "-flags:v", "+bitexact", "-movflags", "+faststart"])
        .arg(&out)
        .output();
    match run {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let why = String::from_utf8_lossy(&o.stderr);
            // killed from outside (or no space left) it says nothing at all
            let why =
                if why.trim().is_empty() { format!("it was stopped ({})", o.status) } else { why.trim().to_string() };
            Err(format!(
                "ffmpeg failed: {why} | hint: run the same command again, the frames in {} are kept",
                dir.display()
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "--film needs ffmpeg on the PATH, none found | hint: the frames are in {}; install ffmpeg to join them",
            dir.display()
        )),
        Err(e) => Err(format!("cannot start ffmpeg: {e} | hint: check the ffmpeg on the PATH")),
    }
}

/// `--strip` of a scene with film features: six moments of the film in a row.
pub fn strip(file: &str, model: &Model, texs: &[Option<Tex>], out: &Path, r: &mut BuildResult) {
    gently(|| sheet(file, model, texs, out, r));
}

fn sheet(file: &str, model: &Model, texs: &[Option<Tex>], out: &Path, r: &mut BuildResult) {
    let none = Motion::default();
    let motion = model.motion.as_deref().unwrap_or(&none);
    let mut f = Frames::new("strip");
    (f.w, f.h) = (320, 180);
    let s = match stage(model, motion, &f) {
        Ok(s) => s,
        Err(e) => {
            r.ok = false;
            r.diags.push(format!("{file}:1:1: error: film: {e}"));
            return;
        }
    };
    let world = world(&s, texs);
    let n = (s.total * f.fps).round() as usize;
    let mut tiles = Vec::new();
    let mut labels = Vec::new();
    for i in 0..6 {
        let t = (i * (n - 1) / 5) as f32 / f.fps;
        tiles.push(Img { w: f.w, h: f.h, rgb: s.picture(&world, t).0 });
        labels.push(format!("{:.2}", t / s.total));
    }
    let img = crate::render::sheet_named(&tiles, 6, &labels);
    crate::pipeline::write_img(out, &img, r);
}
