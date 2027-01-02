//! Preview pictures: one thread owns the renderer. Only the newest waiting
//! request is drawn, so scrubbing never builds a queue. Pictures for playing
//! come in order and are all drawn.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use motion_core::{Op, Project};
use motion_render::{RenderOptions, Renderer};
use serde_json::json;

use super::http::Body;

/// Longest side of a preview picture.
const LARGEST: f64 = 1920.0;
/// The renderer gives its memory back after this long without a picture.
const REST: Duration = Duration::from_secs(90);

pub struct Want {
    pub t: f64,
    /// Longest side.
    pub size: f64,
    pub hits: bool,
    /// Drawn even when a newer picture is asked for.
    pub keep: bool,
    /// Edits that are not saved; the picture shows them.
    pub tries: Vec<Op>,
}

struct Ask {
    want: Want,
    reply: mpsc::Sender<Result<Body>>,
}

/// A picture that is drawn but not packed yet.
struct Drawn {
    size: (u32, u32),
    rgba: Vec<u8>,
    extra: String,
}

pub struct Frames {
    tx: mpsc::Sender<Ask>,
}

impl Frames {
    pub fn start(path: PathBuf) -> Frames {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || run(&path, &rx));
        Frames { tx }
    }

    pub fn get(&self, mut want: Want) -> Result<Body> {
        let (reply, rx) = mpsc::channel();
        want.size = if want.size > 0.0 { want.size.clamp(160.0, LARGEST) } else { 960.0 };
        self.tx.send(Ask { want, reply }).ok().context("the preview stopped")?;
        rx.recv().context("the preview stopped")?
    }
}

#[derive(Default)]
struct State {
    stamp: Option<SystemTime>,
    project: Option<Project>,
    renderer: Option<Renderer>,
    /// Files that have a small copy or wait for one.
    copied: BTreeSet<PathBuf>,
}

fn run(path: &Path, rx: &mpsc::Receiver<Ask>) {
    let mut s = State::default();
    let mut used = Instant::now();
    let mut queue = VecDeque::new();
    loop {
        match if queue.is_empty() { rx.recv_timeout(REST) } else { Err(mpsc::RecvTimeoutError::Disconnected) } {
            Ok(a) => queue.push_back(a),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if used.elapsed() >= REST {
                    s.renderer = None;
                }
                continue;
            }
            Err(_) if queue.is_empty() => return,
            Err(_) => {}
        }
        queue.extend(rx.try_iter());
        let Some(Ask { want, reply }) = queue.pop_front() else { continue };
        if !want.keep && !queue.is_empty() {
            let _ = reply.send(Ok(Body::error(409, "a newer picture was asked for")));
            continue;
        }
        let drawn = s.draw(path, &want);
        used = Instant::now();
        // Packing takes as long as drawing, and the next one can begin.
        std::thread::spawn(move || {
            let packed = drawn.and_then(|d| Ok(Body::data("image/jpeg", jpeg(d.size.0, d.size.1, &d.rgba)?, d.extra)));
            let _ = reply.send(packed);
        });
    }
}

impl State {
    fn draw(&mut self, path: &Path, ask: &Want) -> Result<Drawn> {
        self.refresh(path)?;
        let p = self.project.as_ref().context("no project")?;
        let long = f64::from(p.settings.width.max(p.settings.height));
        let scale = (ask.size / long).min(1.0);
        if self.renderer.as_ref().is_none_or(|r| (r.opts.scale - scale).abs() > 1e-6) {
            self.renderer = None;
            let opts = RenderOptions { scale, proxies: true, ..RenderOptions::default() };
            self.renderer = Some(Renderer::new(&crate::store::base_of(path), opts)?);
        }
        let tried = if ask.tries.is_empty() {
            None
        } else {
            let mut copy = p.clone();
            motion_core::apply_all(&mut copy, &ask.tries)?;
            Some(copy)
        };
        let p = tried.as_ref().unwrap_or(p);
        let r = self.renderer.as_mut().context("no renderer")?;
        let (w, h, rgba) = r.frame_rgba(p, ask.t.max(0.0))?;
        let mut extra = String::new();
        if ask.hits {
            let (fw, fh) = (f64::from(w), f64::from(h));
            let list: Vec<_> = r
                .hits
                .iter()
                .map(|hit| {
                    let q: Vec<f64> = hit.quad.iter().flat_map(|p| [p[0] / fw, p[1] / fh]).collect();
                    json!([hit.id, q.iter().map(|v| (v * 1e4).round() / 1e4).collect::<Vec<_>>()])
                })
                .collect();
            // Header values are plain ASCII; ids may hold any letter.
            let safe: String = json!(list).to_string().chars().map(escape).collect();
            extra = format!("X-Hits: {safe}\r\n");
        }
        Ok(Drawn { size: (w, h), rgba, extra })
    }

    /// Makes small copies in the background. The preview takes them as soon as
    /// they are there.
    fn copy_big_files(&mut self, p: &Project, base: &Path) {
        for src in p.all_clips().into_iter().filter_map(|c| c.src.as_deref()) {
            let file = motion_media::resolve(base, src);
            if !self.copied.insert(file.clone()) {
                continue;
            }
            let base = base.to_path_buf();
            std::thread::spawn(move || {
                if motion_media::probe(&file).is_ok_and(|i| motion_media::proxy::wants_proxy(&i)) {
                    let _ = motion_media::proxy::ensure_proxy(&base, &file);
                }
            });
        }
    }

    /// Loads the project again when its file changed. A file that is only
    /// half written keeps the last good project.
    fn refresh(&mut self, path: &Path) -> Result<()> {
        let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        if self.project.is_some() && stamp == self.stamp {
            return Ok(());
        }
        match Project::load(path) {
            Ok(p) => {
                self.copy_big_files(&p, &crate::store::base_of(path));
                self.project = Some(p);
                self.stamp = stamp;
                if let Some(r) = &mut self.renderer {
                    r.reload_plugins();
                }
                Ok(())
            }
            Err(e) if self.project.is_none() => Err(e),
            Err(_) => Ok(()),
        }
    }
}

fn escape(c: char) -> String {
    if c.is_ascii() {
        return c.to_string();
    }
    let mut b = [0u16; 2];
    c.encode_utf16(&mut b).iter().map(|u| format!("\\u{u:04x}")).collect()
}

pub fn jpeg(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::with_capacity(rgb.len() / 8);
    JpegEncoder::new_with_quality(&mut out, 86).encode(&rgb, w, h, image::ExtendedColorType::Rgb8)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_jpegs_and_ids_fit_in_a_header() {
        let out = jpeg(16, 8, &[200; 16 * 8 * 4]).unwrap();
        assert_eq!(&out[..2], &[0xFF, 0xD8]);
        assert_eq!("zähler".chars().map(escape).collect::<String>(), "z\\u00e4hler");
    }
}
