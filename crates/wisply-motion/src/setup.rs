//! `setup`: installs the optional models some tools use. Every download is
//! checked against a pinned size and SHA-256 before it is kept.

use anyhow::{Result, bail};
use clap::Args;
use motion_vision::models;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// Installs an optional model (the only tool that goes online). `face`
/// downloads the YuNet face detector (230 KB, MIT) that `face` and
/// `reframe --faces` use, `cutout` the people cutter (28 MB, MIT) that
/// `cutout` uses; `whisper` speech
/// to text (small: 488 MB, MIT); `list` shows every target and whether it is
/// installed. Models live in WISPLY_MOTION_HOME/models (default
/// ~/.wisply-motion/models).
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct SetupArgs {
    /// What to set up: `face`, `cutout`, `objects` (240 MB), `whisper`, `voice` (200 MB), `qwen` (1.3 GB), `pictures` (6 GB), `ffmpeg` (106 MB, Windows) or `list`.
    pub what: String,
    /// Model variant for targets that have several: whisper takes tiny,
    /// base, small (default), medium, turbo or large-v3.
    #[arg(long)]
    pub model: Option<String>,
    /// Download again even when a valid copy is installed.
    #[arg(long)]
    #[serde(default)]
    pub force: bool,
}

pub fn setup(a: SetupArgs) -> Result<Value> {
    match a.what.as_str() {
        "face" => {
            let r = models::install("face", a.force)?;
            Ok(json!({
                "file": r.file,
                "bytes": r.bytes,
                "sha256": r.sha256,
                "licence": r.licence,
                "notice": r.notice,
                "downloaded": r.downloaded,
            }))
        }
        "objects" => {
            motion_vision::cutout::install_objects(a.force)?;
            Ok(json!({ "ready": "objects", "licence": "BiRefNet_lite MIT, ONNX Runtime MIT, DirectML Microsoft" }))
        }
        "cutout" => {
            let bytes = motion_vision::cutout::install(a.force)?;
            Ok(json!({ "ready": "cutout", "downloaded_bytes": bytes, "licence": "MIT" }))
        }
        "whisper" => crate::setup_whisper::install(a.model.as_deref().unwrap_or("small"), a.force),
        "voice" => crate::voice::install(false),
        "pictures" => crate::imagine::install(),
        "qwen" => crate::voice::install(true),
        "ffmpeg" => ffmpeg(),
        "list" => Ok(json!({ "targets": [
            target("face", "face finder for `face`, `track --face` and `reframe --faces`"),
            target("cutout-people", "`cutout`, wide pictures"),
            target("cutout-people-portrait", "`cutout`, tall pictures"),
            crate::setup_whisper::list_entry(),
        ] })),
        other => {
            bail!(
                "unknown setup target {other:?}: valid names are face, cutout, objects, whisper, voice, qwen, pictures, ffmpeg, list"
            )
        }
    }
}

/// The newest ffmpeg that still encodes on NVIDIA cards whose last driver is
/// from the 58x line (GTX 900 and 1000).
fn ffmpeg() -> Result<Value> {
    if !cfg!(windows) {
        bail!("only for Windows: elsewhere take the ffmpeg of the system");
    }
    let folder = motion_media::proc::OWN_FFMPEG;
    let file = format!("{folder}.zip");
    let url = format!("https://github.com/GyanD/codexffmpeg/releases/download/8.0.1/{file}");
    let sha256 = "e2aaeaa0fdbc397d4794828086424d4aaa2102cef1fb6874f6ffd29c0b88b673";
    let program = crate::voice::unpacked(&url, &file, 106_259_850, sha256, "ffmpeg", "ffmpeg.exe")?;
    Ok(json!({ "ready": program.display().to_string(), "licence": "GPL-3.0" }))
}

/// One `list` entry for a model target.
fn target(id: &str, used_by: &str) -> Value {
    let (installed, problem) = match models::path(id) {
        Ok(_) => (true, None),
        Err(e) => (false, Some(format!("{e:#}"))),
    };
    let spec = models::spec(id).ok();
    json!({
        "name": id,
        "for": used_by,
        "installed": installed,
        "problem": problem,
        "bytes": spec.map(|s| s.bytes),
        "licence": spec.map(|s| s.licence),
    })
}
