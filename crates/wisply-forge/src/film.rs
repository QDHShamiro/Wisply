//! Pictures of a model in motion: `--strip` (a few frames next to each other, for a look) and
//! `--frames` (every frame as PNG, on request with depth and mask).

use crate::math::{Aabb, V3};
use crate::motion::{CamKey, Drive, Motion, Rig, Rigid};
use crate::pipeline::{BuildResult, Model, write_img};
use crate::render::{Img, Stage, View};
use crate::tex::Tex;
use std::path::{Path, PathBuf};

/// What `--frames dir fps=24 size=1280x720 secs=4 depth mask` asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct Frames {
    pub dir: PathBuf,
    pub fps: f32,
    pub w: usize,
    pub h: usize,
    pub secs: Option<f32>,
    pub depth: bool,
    pub mask: bool,
    /// `draft` 0, `good` 1, `best` 2: asks for the film renderer
    pub quality: Option<u8>,
    /// only the frame at this second
    pub at: Option<f32>,
    /// `--film out.mp4`
    pub film: Option<std::path::PathBuf>,
}

const MAX_FRAMES: usize = 20_000;
/// Frames of the strip.
const STRIP: usize = 6;

impl Frames {
    pub fn new(dir: &str) -> Frames {
        Frames {
            dir: dir.into(),
            fps: 24.0,
            w: 1280,
            h: 720,
            secs: None,
            depth: false,
            mask: false,
            quality: None,
            at: None,
            film: None,
        }
    }
    /// One more word after the folder; `Ok(false)`: not mine.
    pub fn word(&mut self, w: &str) -> Result<bool, String> {
        let num = |v: &str, lo: f32, hi: f32| {
            let n = v.parse::<f32>().ok().filter(|n| (lo..=hi).contains(n));
            n.ok_or_else(|| format!("{w}: a number from {lo} to {hi}"))
        };
        match w.split_once('=') {
            Some(("fps", v)) => self.fps = num(v, 1.0, 240.0)?,
            Some(("secs", v)) => self.secs = Some(num(v, 0.02, 3600.0)?),
            Some(("size", v)) => {
                let (a, b) = v.split_once(['x', 'X']).ok_or("size=WxH, e.g. size=1280x720")?;
                self.w = num(a, 16.0, 7680.0)? as usize;
                self.h = num(b, 16.0, 7680.0)? as usize;
            }
            Some(("at", v)) => self.at = Some(num(v, 0.0, 3600.0)?),
            None if w == "draft" => self.quality = Some(0),
            None if w == "good" => self.quality = Some(1),
            None if w == "best" => self.quality = Some(2),
            None if w == "depth" => self.depth = true,
            None if w == "mask" => self.mask = true,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

/// The film camera at `t` (0..1): smooth through all places, still at both ends.
pub(crate) fn camera(cams: &[CamKey], t: f32) -> Option<CamKey> {
    let n = cams.len();
    let last = (n.max(2) - 1) as f32;
    let mut keys: Vec<(f32, &CamKey)> =
        cams.iter().enumerate().map(|(i, c)| (c.t.unwrap_or(i as f32 / last), c)).collect();
    keys.sort_by(|a, b| a.0.total_cmp(&b.0));
    let k = keys.iter().rposition(|k| k.0 <= t);
    let (Some(i), true) = (k, t < keys.last()?.0) else {
        return Some(*if k.is_some() { keys.last()?.1 } else { keys.first()?.1 });
    };
    let vals = |c: &CamKey| [c.eye.x, c.eye.y, c.eye.z, c.look.x, c.look.y, c.look.z, c.fov];
    let at = |i: usize| (keys[i].0, vals(keys[i].1));
    let ((t0, a), (t1, b)) = (at(i), at(i + 1));
    let h = (t1 - t0).max(1e-6);
    let u = (t - t0) / h;
    let slope = |i: usize, k: usize| {
        if i == 0 || i + 1 == n {
            return 0.0;
        }
        let ((ta, a), (tb, b)) = (at(i - 1), at(i + 1));
        (b[k] - a[k]) / (tb - ta).max(1e-6)
    };
    let mut v = [0.0; 7];
    for (k, v) in v.iter_mut().enumerate() {
        let (m0, m1) = (slope(i, k) * h, slope(i + 1, k) * h);
        let (u2, u3) = (u * u, u * u * u);
        *v = a[k] * (2.0 * u3 - 3.0 * u2 + 1.0)
            + m0 * (u3 - 2.0 * u2 + u)
            + b[k] * (3.0 * u2 - 2.0 * u3)
            + m1 * (u3 - u2);
    }
    let p = |k: usize| crate::math::v3(v[k], v[k + 1], v[k + 2]);
    Some(CamKey { t: Some(t), eye: p(0), look: p(3), fov: v[6].clamp(1.0, 170.0) })
}

/// The room a model needs over its whole motion.
fn room(model: &Model, poses: &[Vec<Rigid>]) -> Aabb {
    let mut b = model.bounds;
    for (i, n) in model.nodes.iter().enumerate() {
        if poses.iter().all(|p| p[i] == Rigid::STILL) {
            continue;
        }
        let prims = model.prims(i);
        let all: usize = prims.iter().map(|p| p.mesh.pos.len()).sum();
        for p in prims.iter().flat_map(|p| &p.mesh.pos).step_by((all / 1500).max(1)) {
            poses.iter().for_each(|x| b.add(x[i].apply(*p + n.pos)));
        }
    }
    b
}

fn still(model: &Model) -> Vec<Rigid> {
    vec![Rigid::STILL; model.nodes.len()]
}

/// Length of the whole film in seconds.
pub(crate) fn length(m: &Motion) -> f32 {
    let own = m.clips.iter().map(|c| c.1).reduce(f32::max);
    // a camera around something that stands still
    let own = own.unwrap_or(if m.cams.len() > 1 { 4.0 } else { 0.05 });
    m.cam_secs.unwrap_or(own).max(0.05)
}

/// All clips at a second of the film, each in its own loop; one with `once` stays at its end.
pub(crate) fn at_second(rig: &Rig, m: &Motion, s: f64) -> Vec<Rigid> {
    rig.pose_with(&|clip| {
        let t = s / m.secs(clip) as f64;
        let once = m.joints.iter().any(|j| *j.clip == *clip && matches!(j.drive, Drive::To { once: true, .. }));
        Some(if once { t.min(1.0) } else { t.fract() })
    })
}

/// Steps between the pictures of a strip: a wheel must not look still because it turned once.
fn step(rig: &Rig, clip: &str) -> f64 {
    let turns = |s: f64| {
        let v = rig.way(clip) * s;
        v < 1.0 || (v - (v / 360.0).round() * 360.0).abs() > 8.0
    };
    [1.0 / STRIP as f64, 0.155, 0.145, 0.135].into_iter().find(|s| turns(*s)).unwrap_or(0.155)
}

/// `--strip out.png`: one row of frames per clip, or of the film if there is a camera.
pub fn strip(file: &str, model: &Model, texs: &[Option<Tex>], out: &Path, r: &mut BuildResult) {
    if model.nature.as_ref().is_some_and(|n| n.filmed()) {
        return crate::cine::run::strip(file, model, texs, out, r);
    }
    let still_cam = Motion::default();
    let m = model.motion.as_deref().unwrap_or(&still_cam);
    let rig = Rig::of(model);
    let figures: Vec<usize> = (0..model.nodes.len()).filter(|&i| model.nodes[i].skin.is_some()).collect();
    if rig.is_none() && m.cams.is_empty() && !figures.is_empty() {
        return figure_strip(model, texs, figures[0], out, r);
    }
    if rig.is_none() && m.cams.is_empty() {
        r.diags.push(format!("{file}:1:1: warn: --strip: nothing moves | hint: joint door hinge at=left to=90"));
        return;
    }
    let mut poses: Vec<Vec<Rigid>> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    let mut cams: Vec<Option<CamKey>> = Vec::new();
    let mut add = |pose: Option<Vec<Rigid>>, t: f64, cam: Option<CamKey>| {
        poses.push(pose.unwrap_or_else(|| still(model)));
        labels.push(format!("{t:.2}"));
        cams.push(cam);
    };
    if !m.cams.is_empty() {
        for i in 0..STRIP {
            let t = i as f64 / (STRIP - 1) as f64;
            add(rig.as_ref().map(|g| at_second(g, m, t * length(m) as f64)), t, camera(&m.cams, t as f32));
        }
    } else if let Some(rig) = &rig {
        for (clip, _) in m.clips.iter().take(6) {
            let s = step(rig, clip);
            (0..STRIP).for_each(|i| add(Some(rig.pose(clip, s * i as f64)), s * i as f64, None));
        }
    }
    let stage = Stage::new(model, texs, room(model, &poses));
    let (w, h) = if m.cams.is_empty() { (256, 256) } else { (320, 180) };
    let tiles: Vec<Img> =
        poses.iter().zip(&cams).map(|(p, c)| stage.shot(p, &view(c.as_ref(), model.shift), w, h, false).0).collect();
    let img = crate::render::sheet_named(&tiles, STRIP, &labels);
    write_img(out, &img, r);
}

/// The strip of a person or an animal: one row for each of its clips.
fn figure_strip(model: &Model, texs: &[Option<Tex>], node: usize, out: &Path, r: &mut BuildResult) {
    use crate::cine::gait;
    let Some(skin) = &model.nodes[node].skin else { return };
    let ahead = gait::heading(skin).unwrap_or(crate::math::v3(0.0, 0.0, 1.0));
    let (mut all, mut labels) = (Vec::new(), Vec::new());
    for g in gait::gaits_of(model, skin, ahead) {
        for i in 0..STRIP {
            let p = i as f32 / STRIP as f32;
            all.push(gait::bent(model, node, &g, p));
            labels.push(format!("{} {:.2}", g.name.to_uppercase(), p * g.secs));
        }
    }
    let mut room = model.bounds;
    all.iter().flat_map(|m| &m.nodes[node].prims).flat_map(|p| &p.mesh.pos).for_each(|p| {
        room.add(*p + model.nodes[node].pos);
    });
    let side = View::Side { ahead };
    let tiles: Vec<Img> =
        all.iter().map(|m| Stage::new(m, texs, room).shot(&still(m), &side, 256, 256, false).0).collect();
    let img = crate::render::sheet_named(&tiles, STRIP, &labels);
    write_img(out, &img, r);
}

fn view(c: Option<&CamKey>, shift: V3) -> View {
    match c {
        Some(c) => View::Cam { eye: c.eye + shift, look: c.look + shift, fov: c.fov },
        None => View::Whole,
    }
}

/// `--frames dir`: `0001.png` ... and the same names in `depth/` and `mask/`.
pub fn frames(file: &str, model: &Model, texs: &[Option<Tex>], f: &Frames, r: &mut BuildResult) {
    if crate::cine::run::wanted(model, f) {
        return crate::cine::run::frames(file, model, texs, f, r);
    }
    let none = Motion::default();
    let m = model.motion.as_deref().unwrap_or(&none);
    let secs = f.secs.unwrap_or_else(|| length(m));
    let n = ((secs * f.fps).round() as usize).max(1);
    if n > MAX_FRAMES {
        r.ok = false;
        let hint = "fewer secs= or a lower fps=";
        r.diags.push(format!("{file}:1:1: error: --frames: {n} frames (max {MAX_FRAMES}) | hint: {hint}"));
        return;
    }
    let dirs = [(true, f.dir.clone()), (f.depth, f.dir.join("depth")), (f.mask, f.dir.join("mask"))];
    for (_, d) in dirs.iter().filter(|d| d.0) {
        if let Err(e) = std::fs::create_dir_all(d) {
            r.ok = false;
            r.diags.push(crate::cannot_write(d, &e));
            return;
        }
    }
    let rig = Rig::of(model);
    let pose = |s: f64| rig.as_ref().map_or_else(|| still(model), |g| at_second(g, m, s));
    let looks: Vec<Vec<Rigid>> = (0..=48).map(|i| pose(secs as f64 * i as f64 / 48.0)).collect();
    let stage = Stage::new(model, texs, room(model, &looks));
    let one = |i: usize| -> std::io::Result<()> {
        let s = i as f64 / f.fps as f64;
        let cam = camera(&m.cams, (s / secs as f64) as f32);
        let (img, depth) = stage.shot(&pose(s), &view(cam.as_ref(), model.shift), f.w, f.h, f.depth || f.mask);
        let name = format!("{:04}.png", i + 1);
        crate::tex::write_png(&f.dir.join(&name), &img.rgb, img.w, img.h, 3)?;
        if f.mask {
            let px: Vec<u8> = depth.iter().map(|d| if d.is_finite() { 255 } else { 0 }).collect();
            crate::tex::write_png(&dirs[2].1.join(&name), &px, img.w, img.h, 1)?;
        }
        if f.depth {
            // white is near; the same metres are the same grey in every frame
            let (lo, hi) = stage.range(&view(cam.as_ref(), model.shift));
            let grey = |d: &f32| if d.is_finite() { 1.0 - (d - lo) / (hi - lo) } else { 0.0 };
            let px: Vec<u8> = depth.iter().map(|d| (grey(d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect();
            crate::tex::write_png(&dirs[1].1.join(&name), &px, img.w, img.h, 1)?;
        }
        Ok(())
    };
    use rayon::prelude::*;
    // two at a time: each one already uses all threads it may, and the memory of two is enough
    let mut bad = None;
    for k in (0..n).step_by(2) {
        bad = (k..(k + 2).min(n)).into_par_iter().map(one).find_map_first(Result::err);
        if bad.is_some() {
            break;
        }
    }
    match bad {
        Some(e) => {
            r.ok = false;
            r.diags.push(crate::cannot_write(&f.dir, &e));
        }
        None => {
            let dir = f.dir.to_string_lossy().replace('\\', "/");
            r.notes.push(format!("frames {n} ({}x{}, {} fps) in {dir}", f.w, f.h, f.fps));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn the_camera_goes_through_its_places() {
        let key = |t: Option<f32>, x: f32| CamKey { t, eye: v3(x, 1.0, 3.0), look: V3::ZERO, fov: 40.0 };
        let cams = [key(None, 0.0), key(None, 1.0), key(None, 4.0)];
        for (t, x) in [(0.0, 0.0), (0.5, 1.0), (1.0, 4.0)] {
            assert!((camera(&cams, t).unwrap().eye.x - x).abs() < 1e-5, "{t}");
        }
        let xs: Vec<f32> = (0..=50).map(|i| camera(&cams, i as f32 / 50.0).unwrap().eye.x).collect();
        assert!(xs.windows(2).all(|w| w[1] >= w[0] - 1e-6 && w[1] - w[0] < 0.25), "{xs:?}");
        assert!(camera(&[], 0.5).is_none());
        assert_eq!(camera(&cams[..1], 0.7).unwrap().eye.x, 0.0);
    }

    #[test]
    fn words_of_frames() {
        let mut f = Frames::new("out");
        assert_eq!(f.word("fps=12"), Ok(true));
        assert_eq!(f.word("size=640x360"), Ok(true));
        assert_eq!(f.word("depth"), Ok(true));
        assert_eq!(f.word("a.glb"), Ok(false));
        assert!(f.word("fps=0").is_err() && f.word("size=9").is_err());
        assert_eq!((f.fps, f.w, f.h, f.depth, f.mask), (12.0, 640, 360, true, false));
    }
}
