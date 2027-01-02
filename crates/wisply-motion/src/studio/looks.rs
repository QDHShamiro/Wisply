//! Small pictures that show what every effect and transition does. Each is
//! drawn once on a sample scene and kept on disk; the renderer for them is
//! given back as soon as the queue is empty.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result};
use motion_core::Project;
use motion_plugins::{PluginKind, Registry};
use motion_render::{RenderOptions, Renderer};
use serde_json::json;

use super::frames::jpeg;
use super::http::Body;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 540;
const SCALE: f64 = 1.0 / 3.0;
/// Goes up when the sample scene or the way a picture is made changes.
const EDITION: u32 = 1;
const REST: Duration = Duration::from_secs(5);

type Ask = (String, mpsc::Sender<Result<PathBuf>>);

pub struct Looks {
    tx: mpsc::Sender<Ask>,
}

impl Looks {
    pub fn start(base: PathBuf) -> Looks {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || run(&base, &rx));
        Looks { tx }
    }

    pub fn get(&self, id: String) -> Result<Body> {
        let (reply, rx) = mpsc::channel();
        self.tx.send((id, reply)).ok().context("the pictures stopped")?;
        let file = rx.recv().context("the pictures stopped")??;
        Ok(Body::data("image/jpeg", std::fs::read(file)?, "Cache-Control: max-age=600\r\n".into()))
    }
}

fn run(base: &Path, rx: &mpsc::Receiver<Ask>) {
    let mut renderer = None;
    while let Ok(mut ask) = rx.recv() {
        loop {
            let (id, reply) = ask;
            let _ = reply.send(picture(base, &id, &mut renderer));
            match rx.recv_timeout(REST) {
                Ok(next) => ask = next,
                Err(_) => break,
            }
        }
        renderer = None;
    }
}

fn picture(base: &Path, id: &str, renderer: &mut Option<Renderer>) -> Result<PathBuf> {
    let registry = Registry::load(&[base.join("plugins")]);
    let plugin = registry.get(id).with_context(|| format!("no effect or transition {id}"))?;
    let dir = crate::meta::home().context("no home folder")?.join(".wisply-motion").join("looks");
    let mut hash = DefaultHasher::new();
    (EDITION, plugin.wgsl()).hash(&mut hash);
    let file = dir.join(format!("{id}-{:016x}.jpg", hash.finish()));
    if file.exists() {
        return Ok(file);
    }
    std::fs::create_dir_all(&dir)?;
    for (name, night) in [("day", false), ("night", true)] {
        let scene = dir.join(format!("{name}-{EDITION}.png"));
        if !scene.exists() {
            image::RgbImage::from_fn(WIDTH, HEIGHT, |x, y| image::Rgb(scene_at(x, y, night))).save(&scene)?;
        }
    }
    if renderer.is_none() {
        *renderer = Some(Renderer::new(base, RenderOptions { scale: SCALE, ..RenderOptions::default() })?);
    }
    let r = renderer.as_mut().context("no renderer")?;
    let (p, t) = sample(&dir, id, plugin.manifest.kind)?;
    let (w, h, rgba) = r.frame_rgba(&p, t)?;
    let part = file.with_extension("part");
    std::fs::write(&part, jpeg(w, h, &rgba)?)?;
    std::fs::rename(&part, &file)?;
    Ok(file)
}

/// The sample project for a plugin and the second that shows it best.
fn sample(dir: &Path, id: &str, kind: PluginKind) -> Result<(Project, f64)> {
    let src = |name: &str| dir.join(format!("{name}-{EDITION}.png"));
    let (clips, t) = if kind == PluginKind::Transition {
        let second = json!({ "id": "b", "start": 2, "duration": 2, "src": src("night"), "transition": { "plugin": id, "duration": 1 } });
        (json!([{ "id": "a", "start": 0, "duration": 2, "src": src("day") }, second]), 1.95)
    } else {
        (json!([{ "id": "a", "start": 0, "duration": 3, "src": src("day"), "effects": [{ "plugin": id }] }]), 1.3)
    };
    let p = json!({
        "settings": { "width": WIDTH, "height": HEIGHT, "fps": 30 },
        "tracks": [{ "id": "v", "kind": "video", "clips": clips }],
    });
    Ok((Project::from_json(&p.to_string())?, t))
}

/// Mountains at sunset, or under the moon: smooth areas, hard edges and a
/// bright spot, so blurs, glows and colour effects all have something to show.
fn scene_at(x: u32, y: u32, night: bool) -> [u8; 3] {
    let (u, v) = (x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0));
    let [top, low, orb, far, near]: [[f32; 3]; 5] = if night {
        [[10.0, 22.0, 62.0], [46.0, 128.0, 164.0], [236.0, 246.0, 255.0], [28.0, 74.0, 112.0], [8.0, 26.0, 46.0]]
    } else {
        [[92.0, 62.0, 150.0], [255.0, 158.0, 96.0], [255.0, 240.0, 196.0], [176.0, 84.0, 112.0], [58.0, 30.0, 66.0]]
    };
    let (cx, cy, size) = if night { (0.3, 0.27, 0.075) } else { (0.66, 0.42, 0.115) };
    let mut c = mix(top, low, v / 0.68);
    let away = ((u - cx) * 16.0 / 9.0).hypot(v - cy);
    c = mix(c, orb, 0.55 * (1.0 - away / 0.5).max(0.0).powi(3));
    c = mix(c, orb, (size - away) * 400.0);
    let peak = |k: f32, shift: f32| ((u * k + shift).fract() - 0.5).abs() * 2.0;
    let shift = if night { 0.35 } else { 0.0 };
    let back = 0.5 + 0.2 * peak(2.0, 0.2 + shift) + 0.05 * peak(7.0, shift);
    c = mix(c, mix(far, low, (v - back) * 0.9), (v - back) * 400.0);
    let front = 0.68 + 0.17 * peak(1.3, 0.55 + shift) + 0.03 * peak(9.0, 0.3);
    c = mix(c, near, (v - front) * 400.0);
    c.map(|v| v.round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_hold_what_they_show() {
        let (p, t) = sample(Path::new("x"), "fade", PluginKind::Transition).unwrap();
        let clip = &p.tracks[0].clips[1];
        assert_eq!(clip.transition.as_ref().unwrap().plugin, "fade");
        assert!((clip.start - t).abs() < 0.5);
        let (p, t) = sample(Path::new("x"), "blur", PluginKind::Effect).unwrap();
        assert_eq!(p.tracks[0].clips[0].effects[0].plugin, "blur");
        assert!(p.tracks[0].clips[0].contains(t));
    }

    #[test]
    fn the_two_scenes_differ() {
        assert_ne!(scene_at(480, 40, false), scene_at(480, 40, true));
    }
}
