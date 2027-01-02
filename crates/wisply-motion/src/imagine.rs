//! Pictures and clips made by an AI: on this PC (Z-Image Turbo through
//! stable-diffusion.cpp, free) or by Google with the user's own key. Nothing
//! that costs money starts without `--paid`, and the price comes first.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use clap::Args;
use motion_media::{fetch, proc};
use motion_vision::models;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::edit::{AddOpts, add_media};
use crate::store::{Doc, media_ref};
use crate::voice::{Pin, key, model, post, unpacked};

const API: &str = "https://generativelanguage.googleapis.com/v1beta";
const PICTURES: &str = "gemini-nano-banana-3";
const CLIPS: &str = "gemini-omni-1.2-flash";
/// US dollars per second of 720p, and per picture in 1K and 2K
/// (ai.google.dev/gemini-api/docs/pricing, 1 January 2027).
const SECOND: f64 = 0.0695;
const PICTURE: [f64; 2] = [0.0336, 0.0504];

/// Make a picture or a clip with AI and put it on the timeline. Pictures are
/// free on this PC (`setup pictures`, 6 GB); `gemini` and every clip cost
/// money on the user's own key: without `paid` you get the price, ask the
/// user, then call again with `paid`. Not for changing photos of real people.
#[derive(Debug, Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImagineArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    /// What it shows, in English for the best result.
    pub prompt: String,
    /// A moving clip of 3 to 15 seconds instead of a picture.
    #[arg(long, value_name = "SECONDS")]
    pub clip: Option<u32>,
    /// `local` (default for pictures) or `gemini`.
    #[arg(long)]
    pub with: Option<String>,
    /// Picture to start from (gemini only).
    #[arg(long)]
    pub from: Option<PathBuf>,
    /// See-through background (gemini pictures only).
    #[arg(long)]
    #[serde(default)]
    pub transparent: bool,
    /// Another number gives another picture (local only).
    #[arg(long)]
    pub seed: Option<u32>,
    /// Position on the timeline; without it only the file is made.
    #[arg(long)]
    pub at: Option<f64>,
    /// Seconds on the timeline.
    #[arg(long)]
    pub length: Option<f64>,
    /// The user has said yes to the price.
    #[arg(long)]
    #[serde(default)]
    pub paid: bool,
}

const MODEL: Pin = Pin {
    url: "https://huggingface.co/leejet/Z-Image-Turbo-GGUF/resolve/c61c0e422dc8b541b7548cf33a4ef8302b0f8085/z_image_turbo-Q3_K.gguf",
    file: "z_image_turbo-Q3_K.gguf",
    bytes: 3_143_559_104,
    sha256: "4b44bdaa7814f20d7cf144e3939bd93aa32f50660204dd0c2aea5c5376232980",
};
const READER: Pin = Pin {
    url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946bb6b655725eafa393f4a9745d460374c9/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    file: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
    bytes: 2_497_281_120,
    sha256: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
};
const DECODER: Pin = Pin {
    url: "https://huggingface.co/Comfy-Org/z_image_turbo/resolve/6fc90a3b1b653e935a0d175e260736de25b84df5/split_files/vae/ae.safetensors",
    file: "z_image_ae.safetensors",
    bytes: 335_304_388,
    sha256: "afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38",
};

const PAINTER: &str = "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1352-400a530";

fn program(os: &str, arch: &str) -> Option<(&'static str, u64, &'static str)> {
    Some(match (os, arch) {
        ("windows", "x86_64") => (
            "sd-master-400a530-bin-win-vulkan-x64.zip",
            23_999_917,
            "8deed846e8ca3d3aff009f64bbde37b23719b9484e8fd091382640bfecce694a",
        ),
        ("linux", "x86_64") => (
            "sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip",
            40_653_433,
            "62a5d3f3913ec80cda499c2d2bd52e6d2e49eff6aa021dfbb2a5aa2bb8193d61",
        ),
        ("macos", "aarch64") => (
            "sd-master-400a530-bin-Darwin-macOS-26.7.3-arm64.zip",
            49_982_121,
            "102e391f5a3cebfba1c31aa78d00bf3f26a6f5fcb013e5100797234af396a904",
        ),
        _ => return None,
    })
}

fn painter() -> Result<PathBuf> {
    let (file, bytes, sha256) = program(std::env::consts::OS, std::env::consts::ARCH)
        .context("no pictures on this system | --with gemini with the user's own key")?;
    let exe = if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" };
    unpacked(&format!("{PAINTER}/{file}"), file, bytes, sha256, "painter", exe)
}

/// Whether the 6 GB of the local model are here.
fn ready() -> bool {
    let Some(home) = fetch::home() else { return false };
    [&MODEL, &READER, &DECODER]
        .iter()
        .all(|p| std::fs::metadata(home.join("models").join(p.file)).is_ok_and(|m| m.len() == p.bytes))
}

pub(crate) fn install() -> Result<Value> {
    painter()?;
    for p in [&MODEL, &READER, &DECODER] {
        model(p)?;
    }
    Ok(json!({ "ready": "pictures", "licence": "Z-Image Turbo and Qwen3 Apache-2.0, stable-diffusion.cpp MIT" }))
}

/// About one megapixel in the shape of the canvas, in steps of 16.
fn local_size(w: u32, h: u32) -> (u32, u32) {
    let k = (1_048_576.0 / (f64::from(w.max(1)) * f64::from(h.max(1)))).sqrt();
    let side = |v: u32| ((f64::from(v) * k / 16.0).round() as u32).clamp(16, 128) * 16;
    (side(w), side(h))
}

/// The nearest shape the service knows.
fn shape(w: u32, h: u32, clip: bool) -> &'static str {
    let all: &[(&str, f64)] = if clip {
        &[("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0)]
    } else {
        &[("1:1", 1.0), ("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("4:3", 4.0 / 3.0), ("3:4", 0.75)]
    };
    let want = (f64::from(w.max(1)) / f64::from(h.max(1))).ln();
    all.iter().min_by(|a, b| (a.1.ln() - want).abs().total_cmp(&(b.1.ln() - want).abs())).map_or("16:9", |s| s.0)
}

fn paint(prompt: &str, (w, h): (u32, u32), seed: u32, out: &Path) -> Result<()> {
    let _slot = proc::JobSlots::global().acquire();
    let mut c = proc::command(painter()?);
    c.arg("--diffusion-model").arg(model(&MODEL)?).arg("--llm").arg(model(&READER)?);
    c.arg("--vae").arg(model(&DECODER)?).args(["--cfg-scale", "1", "--steps", "9", "--vae-tiling", "--offload-to-cpu"]);
    c.args(["-W", &w.to_string(), "-H", &h.to_string(), "-s", &seed.to_string()]);
    c.arg(format!("--prompt={prompt}")).arg("-o").arg(out);
    let ran = c.output().context("cannot run the picture program")?;
    if !ran.status.success() || !out.is_file() {
        let text = [ran.stdout, ran.stderr].concat();
        let text = String::from_utf8_lossy(&text);
        let why = text.lines().rev().find(|l| l.to_lowercase().contains("error")).unwrap_or("no picture came out");
        bail!("the picture failed: {} | --with gemini", why.trim());
    }
    Ok(())
}

/// The last part of kind `kind` the model answered with.
fn answer<'a>(v: &'a Value, kind: &str) -> Option<&'a Value> {
    let steps = v["steps"].as_array()?;
    let parts = steps.iter().filter(|s| s["type"] == "model_output").filter_map(|s| s["content"].as_array());
    parts.flatten().rfind(|p| p["type"] == kind)
}

/// The id in `.../files/<id>:download?alt=media`.
fn file_id(uri: &str) -> Option<&str> {
    let id = uri.rsplit_once("files/")?.1.split([':', '?', '/']).next()?;
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(id)
}

fn order(a: &ImagineArgs, (w, h): (u32, u32), large: bool) -> Result<Value> {
    let mut input = Vec::new();
    if let Some(p) = &a.from {
        let bytes = std::fs::read(p).with_context(|| format!("cannot read {}", p.display()))?;
        let mime = match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => "image/png",
            [0xff, 0xd8, ..] => "image/jpeg",
            [b'R', b'I', b'F', b'F', ..] => "image/webp",
            _ => bail!("{} is no PNG, JPEG or WebP", p.display()),
        };
        input.push(json!({ "type": "image", "mime_type": mime, "data": STANDARD.encode(bytes) }));
    }
    input.push(json!({ "type": "text", "text": a.prompt }));
    let mut format = json!({ "aspect_ratio": shape(w, h, a.clip.is_some()) });
    if let Some(s) = a.clip {
        format["type"] = json!("video");
        format["duration"] = json!(format!("{s}s"));
        format["delivery"] = json!("uri");
    } else {
        format["type"] = json!("image");
        format["image_size"] = json!(if large { "2K" } else { "1K" });
        if a.transparent {
            format["background"] = json!("transparent");
        }
    }
    let name = if a.clip.is_some() { CLIPS } else { PICTURES };
    Ok(json!({ "model": name, "input": input, "response_format": format }))
}

fn ask_google(a: &ImagineArgs, size: (u32, u32), large: bool, stem: &Path) -> Result<PathBuf> {
    let head = format!("x-goog-api-key: {}", key("GEMINI_API_KEY")?);
    let v: Value =
        serde_json::from_slice(&post(&format!("{API}/interactions"), &head, Some(&order(a, size, large)?))?)?;
    let kind = if a.clip.is_some() { "video" } else { "image" };
    let part = answer(&v, kind).with_context(|| format!("Gemini sent no {kind}, say it differently"))?;
    let bytes = if let Some(data) = part["data"].as_str() {
        STANDARD.decode(data)?
    } else {
        let id = part["uri"].as_str().and_then(file_id).context("Gemini sent no file")?;
        fetch_clip(&head, id)?
    };
    let end = match bytes.as_slice() {
        [0x89, b'P', ..] => "png",
        [0xff, 0xd8, ..] => "jpg",
        [b'R', b'I', b'F', b'F', ..] => "webp",
        _ if a.clip.is_some() => "mp4",
        _ => bail!("Gemini sent something that is no picture"),
    };
    let file = stem.with_extension(end);
    std::fs::write(&file, bytes)?;
    Ok(file)
}

fn fetch_clip(head: &str, id: &str) -> Result<Vec<u8>> {
    for _ in 0..120 {
        let v: Value = serde_json::from_slice(&post(&format!("{API}/files/{id}"), head, None)?)?;
        match v["state"].as_str() {
            Some("ACTIVE") => return post(&format!("{API}/files/{id}:download?alt=media"), head, None),
            Some("FAILED") => bail!("Gemini could not make the clip"),
            _ => std::thread::sleep(Duration::from_secs(5)),
        }
    }
    bail!("the clip is not ready after 10 minutes, it stays at Google as files/{id}")
}

/// Makes the file without touching the project; the same order again gives
/// the file that is already there.
pub(crate) fn prepare(base: &Path, size: (u32, u32), a: &ImagineArgs) -> Result<PathBuf> {
    if a.prompt.trim().is_empty() {
        bail!("say what the picture shows");
    }
    if let Some(s) = a.clip
        && !(3..=15).contains(&s)
    {
        bail!("a clip is 3 to 15 seconds long");
    }
    let google = match (a.with.as_deref(), a.clip) {
        (Some("gemini"), _) | (None, Some(_)) => true,
        (None | Some("local"), None) => false,
        (Some("local"), Some(_)) => bail!("clips only work with gemini | a picture with punch moves too"),
        (Some(other), _) => bail!("no '{other}' | local gemini"),
    };
    if !google && (a.from.is_some() || a.transparent) {
        bail!("from and transparent need --with gemini");
    }
    let large = size.0.max(size.1) > 1280;
    let from = a.from.as_ref().map(std::fs::read).transpose().context("cannot read the picture to start from")?;
    let order = json!([a.prompt, a.clip, google, a.transparent, a.seed, size.0, size.1]).to_string();
    let hash = models::sha256_hex(&[order.as_bytes(), from.as_deref().unwrap_or_default()].concat());
    let dir = base.join("media");
    let stem = dir.join(format!("ai-{}", &hash[..12]));
    if let Some(f) = ["png", "jpg", "webp", "mp4"].iter().map(|e| stem.with_extension(e)).find(|f| f.is_file()) {
        return Ok(f);
    }
    if google && !a.paid {
        let price = a.clip.map_or(PICTURE[usize::from(large)], |s| f64::from(s) * SECOND);
        bail!("this costs about ${price:.2} on the user's Google key: ask the user, then --paid");
    }
    if !google && !ready() {
        bail!("pictures on this PC need 6 GB once: ask the user, then `setup pictures` | --with gemini costs money");
    }
    std::fs::create_dir_all(&dir)?;
    let file = if google {
        ask_google(a, size, large, &stem)?
    } else {
        let part = dir.join(format!("ai-{}.part.png", &hash[..12]));
        let painted = paint(&a.prompt, local_size(size.0, size.1), a.seed.unwrap_or(42), &part);
        if painted.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        painted?;
        let file = stem.with_extension("png");
        std::fs::rename(&part, &file)?;
        file
    };
    let by = match (google, a.clip) {
        (true, Some(_)) => CLIPS,
        (true, None) => PICTURES,
        _ => "Z-Image Turbo",
    };
    let mut list = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("SOURCES.txt"))?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    writeln!(list, "{name} made with AI ({by}): {}", a.prompt.replace(['\n', '\r'], " "))?;
    Ok(file)
}

pub fn imagine(a: ImagineArgs) -> Result<Value> {
    let mut doc = Doc::open(&a.project)?;
    let size = (doc.project.settings.width, doc.project.settings.height);
    let file = prepare(&doc.base, size, &a)?;
    let mut r = json!({ "file": media_ref(&doc.base, &file) });
    if let Some(at) = a.at {
        let name = a.prompt.chars().take(40).collect();
        let o = AddOpts { at: Some(at), duration: a.length, name: Some(name), ..AddOpts::default() };
        let applied = doc.with("add from AI", |ed, base| add_media(ed, base, &file, &o))?;
        r["placed"] = doc.report(&applied);
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Value) -> ImagineArgs {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn sizes_fit_the_canvas() {
        assert_eq!(local_size(1920, 1080), (1360, 768));
        assert_eq!(local_size(1080, 1080), (1024, 1024));
        assert_eq!(shape(1080, 1920, false), "9:16");
        assert_eq!(shape(1080, 1080, true), "16:9");
    }

    #[test]
    fn money_needs_a_yes() {
        let dir = tempfile::tempdir().unwrap();
        let a = args(json!({ "project": "x", "prompt": "a cat", "clip": 10 }));
        let e = prepare(dir.path(), (1920, 1080), &a).unwrap_err().to_string();
        assert!(e.contains("$0.70") && e.contains("--paid"), "{e}");
        let a = args(json!({ "project": "x", "prompt": "a cat", "with": "gemini" }));
        assert!(prepare(dir.path(), (1920, 1080), &a).unwrap_err().to_string().contains("$0.05"));
        assert!(!dir.path().join("media").exists());
    }

    #[test]
    fn reads_the_answer() {
        let v = json!({ "steps": [
            { "type": "user_input", "content": [{ "type": "image", "data": "no" }] },
            { "type": "model_output", "content": [{ "type": "image", "data": "yes" }] },
        ]});
        assert_eq!(answer(&v, "image").unwrap()["data"], "yes");
        assert_eq!(file_id("https://x/v1beta/files/ab-1:download?alt=media"), Some("ab-1"));
        assert_eq!(file_id("files/ab-1"), Some("ab-1"));
        assert_eq!(file_id("files/a b"), None);
    }

    #[test]
    fn orders_what_was_asked() {
        let a = args(json!({ "project": "x", "prompt": "a cat", "transparent": true }));
        let v = order(&a, (1920, 1080), true).unwrap();
        assert_eq!(v["response_format"]["background"], "transparent");
        assert_eq!(v["response_format"]["image_size"], "2K");
        assert_eq!(v["model"], PICTURES);
    }
}
