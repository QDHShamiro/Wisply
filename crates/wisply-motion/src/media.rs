//! Looking at a project: probe, frame, sheet, proxy.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::Args;
use motion_render::{RenderOptions, Renderer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::ProxyArgs;
use crate::store::Doc;

/// Facts about a media file: length, size, frame rate, codecs, audio.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct ProbeArgs {
    /// Video, audio or image file.
    pub file: PathBuf,
}

pub fn probe(a: ProbeArgs) -> Result<Value> {
    Ok(serde_json::to_value(motion_media::probe(&a.file)?)?)
}

/// Render one frame to a PNG to check the look of the edit. Through MCP the
/// picture is returned too.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct FrameArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    /// Timeline time in seconds.
    #[arg(long, default_value_t = 0.0)]
    #[serde(default)]
    pub at: f64,
    /// PNG to write (default: `<project>.frame.png` next to the project).
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// Size factor, e.g. 0.5 for half size.
    #[arg(long)]
    pub scale: Option<f64>,
    /// Use the small copies when they exist (faster).
    #[arg(long)]
    #[serde(default)]
    pub proxies: bool,
}

/// A file next to the project, named after it.
pub fn side_file(doc: &Doc, tag: &str) -> PathBuf {
    let name = doc.path.file_name().and_then(|f| f.to_str()).unwrap_or("project");
    let stem = name.trim_end_matches(".json").trim_end_matches(".motion");
    doc.base.join(format!("{stem}.{tag}"))
}

pub fn frame(a: FrameArgs) -> Result<Value> {
    let doc = Doc::open(&a.project)?;
    let out = a.out.unwrap_or_else(|| side_file(&doc, "frame.png"));
    let opts = RenderOptions { scale: a.scale.unwrap_or(1.0), proxies: a.proxies, ..Default::default() };
    let mut r = Renderer::new(&doc.base, opts)?;
    r.frame_png(&doc.project, a.at, &out)?;
    let (w, h) = r.canvas_size(&doc.project);
    Ok(json!({ "out": out.display().to_string(), "at": a.at, "width": w, "height": h, "warnings": r.warnings }))
}

/// Contact sheet: small frames spread over the timeline in one PNG. The
/// fastest way to review a whole edit (one image instead of a video).
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct SheetArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    /// Number of frames.
    #[arg(long, default_value_t = 8)]
    #[serde(default = "eight")]
    pub count: usize,
    /// Start of the part to show in seconds (default 0).
    #[arg(long)]
    pub from: Option<f64>,
    /// End of the part to show in seconds (default: the end).
    #[arg(long)]
    pub to: Option<f64>,
    /// Longest side of each small frame in pixels.
    #[arg(long, default_value_t = 360)]
    #[serde(default = "thumb")]
    pub size: u32,
    /// PNG to write (default: `<project>.sheet.png`).
    #[arg(short, long)]
    pub out: Option<PathBuf>,
}

impl SheetArgs {
    /// A sheet of the whole project written to `out`.
    pub fn of(project: &std::path::Path, out: &std::path::Path) -> SheetArgs {
        SheetArgs {
            project: project.to_path_buf(),
            count: 12,
            from: None,
            to: None,
            size: 480,
            out: Some(out.to_path_buf()),
        }
    }
}

fn eight() -> usize {
    8
}
fn thumb() -> u32 {
    360
}

pub fn sheet(a: SheetArgs) -> Result<Value> {
    let doc = Doc::open(&a.project)?;
    let p = &doc.project;
    let (from, to) = (a.from.unwrap_or(0.0).max(0.0), a.to.unwrap_or(p.duration()).min(p.duration()));
    if to <= from {
        bail!("the timeline is empty (or from >= to)");
    }
    let count = a.count.clamp(1, 48);
    let long = p.settings.width.max(p.settings.height) as f64;
    let scale = (a.size.clamp(64, 1080) as f64 / long).min(1.0);
    let mut r = Renderer::new(&doc.base, RenderOptions { scale, proxies: true, ..Default::default() })?;
    let times: Vec<f64> =
        (0..count).map(|i| motion_ai::round(from + (to - from) * (i as f64 + 0.5) / count as f64)).collect();
    let max_cols = if p.settings.height > p.settings.width { 6 } else { 4 };
    let rows = count.div_ceil(max_cols);
    let cols = count.div_ceil(rows);
    let (tw, th) = r.canvas_size(p);
    let gap = 4u32;
    let (sw, sh) = (cols as u32 * (tw + gap) + gap, rows as u32 * (th + gap) + gap);
    let mut img = vec![0u8; (sw * sh * 4) as usize];
    for px in img.as_chunks_mut::<4>().0 {
        *px = [24, 24, 28, 255];
    }
    for (i, &t) in times.iter().enumerate() {
        let (w, h, rgba) = r.frame_rgba(p, t)?;
        let (ox, oy) = (gap + (i % cols) as u32 * (tw + gap), gap + (i / cols) as u32 * (th + gap));
        for y in 0..h.min(th) {
            let src = &rgba[(y * w * 4) as usize..((y * w + w.min(tw)) * 4) as usize];
            let at = (((oy + y) * sw + ox) * 4) as usize;
            img[at..at + src.len()].copy_from_slice(src);
        }
    }
    let out = a.out.unwrap_or_else(|| side_file(&doc, "sheet.png"));
    motion_render::write_png(&out, sw, sh, &img)?;
    Ok(json!({
        "out": out.display().to_string(),
        "times": times,
        "grid": format!("{cols}x{rows}, left to right, top to bottom"),
        "warnings": r.warnings,
    }))
}

/// Make 720p edit copies of bigger files so preview and sheet stay fast.
/// The editor does this by itself. Exports always use the original files.
pub fn proxy(a: ProxyArgs) -> Result<Value> {
    let doc = Doc::open(&a.project)?;
    let mut srcs: Vec<String> =
        doc.project.tracks.iter().flat_map(|t| &t.clips).filter_map(|c| c.src.clone()).collect();
    srcs.sort();
    srcs.dedup();
    let jobs: Vec<_> = srcs
        .into_iter()
        .map(|s| {
            let base = doc.base.clone();
            std::thread::spawn(move || {
                let path = motion_media::resolve(&base, &s);
                let info = motion_media::probe(&path).ok();
                if !info.as_ref().is_some_and(motion_media::proxy::wants_proxy) {
                    return json!({ "src": s, "proxy": null, "reason": "small enough" });
                }
                match motion_media::proxy::ensure_proxy(&base, &path) {
                    Ok(p) => json!({ "src": s, "proxy": p.display().to_string() }),
                    Err(e) => json!({ "src": s, "error": format!("{e:#}") }),
                }
            })
        })
        .collect();
    let list: Vec<Value> =
        jobs.into_iter().map(|j| j.join().unwrap_or(json!({ "error": "proxy job crashed" }))).collect();
    Ok(json!({ "files": list }))
}
