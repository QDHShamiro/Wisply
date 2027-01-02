//! `setup whisper`: installs whisper.cpp and a ggml speech model. Both come
//! from fixed addresses and are checked against a pinned size and SHA-256.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use motion_ai::transcript::{self, CPP_EXE, Whisper};
use motion_vision::models;
use serde_json::{Value, json};

/// whisper.cpp build b5907 (MIT).
const CLI_BASE: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907";
/// ggml speech models (MIT).
const MODEL_BASE: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

/// One download: file name, exact size and SHA-256.
struct Pin {
    file: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const fn pin(file: &'static str, bytes: u64, sha256: &'static str) -> Pin {
    Pin { file, bytes, sha256 }
}

const WIN_X64: Pin =
    pin("whisper-bin-x64.zip", 9_168_428, "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b");
const WIN_ARM: Pin =
    pin("whisper-bin-win-cpu-arm64.zip", 4_379_517, "4e522946827dcbc517d3cd7ee8d6cfe760e8143076924ac8513622694aa3ccfd");
const LINUX_X64: Pin = pin(
    "whisper-bin-ubuntu-x64.tar.gz",
    10_413_708,
    "a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd",
);
const LINUX_ARM: Pin = pin(
    "whisper-bin-ubuntu-arm64.tar.gz",
    4_623_550,
    "da2e86ac058e1db0281167355428665b82c0d92e4506d186a3894bec55ceefef",
);

/// Speech models by short name, smallest first.
const MODELS: [(&str, Pin); 6] = [
    ("tiny", pin("ggml-tiny.bin", 77_691_713, "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21")),
    ("base", pin("ggml-base.bin", 147_951_465, "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe")),
    ("small", pin("ggml-small.bin", 487_601_967, "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b")),
    (
        "medium",
        pin("ggml-medium.bin", 1_533_763_059, "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208"),
    ),
    (
        "large-v3-turbo",
        pin(
            "ggml-large-v3-turbo.bin",
            1_624_555_275,
            "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        ),
    ),
    (
        "large-v3",
        pin("ggml-large-v3.bin", 3_095_033_483, "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2"),
    ),
];

/// The whisper.cpp release file for a PC; macOS has none.
fn cli_pin(os: &str, arch: &str) -> Option<&'static Pin> {
    match (os, arch) {
        ("windows", "x86_64") => Some(&WIN_X64),
        ("windows", "aarch64") => Some(&WIN_ARM),
        ("linux", "x86_64") => Some(&LINUX_X64),
        ("linux", "aarch64") => Some(&LINUX_ARM),
        _ => None,
    }
}

fn model_pin(name: &str) -> Result<&'static Pin> {
    let name = transcript::model_alias(name);
    MODELS.iter().find(|(n, _)| *n == name).map(|(_, p)| p).with_context(|| {
        let names: Vec<_> = MODELS.iter().map(|(n, _)| *n).collect();
        format!("unknown model '{name}': use one of {}", names.join(", "))
    })
}

pub(crate) fn install(model: &str, force: bool) -> Result<Value> {
    let pin = model_pin(model)?;
    let home = motion_media::fetch::home().context("no home folder; set WISPLY_MOTION_HOME")?;
    let (exe, fetched_cli) = cli(&home, force)?;
    let file = transcript::models_dir(&home).join(pin.file);
    let fetched_model = force || models::check_file(&file, pin.bytes, pin.sha256).is_err();
    if fetched_model {
        fetch(&format!("{MODEL_BASE}/{}", pin.file), &file, pin)?;
    }
    let mut out = json!({
        "whisper": exe,
        "model": file,
        "bytes": pin.bytes,
        "downloaded_whisper": fetched_cli,
        "downloaded_model": fetched_model,
        "next": "wisply motion transcribe <project> (or captions / social)",
    });
    if std::env::var_os("WISPLY_MOTION_WHISPER").is_some_and(|v| !v.is_empty()) {
        out["note"] = json!("WISPLY_MOTION_WHISPER is set and wins over this install; unset it to use it");
    }
    Ok(out)
}

/// The `setup list` entry.
pub(crate) fn list_entry() -> Value {
    let found = transcript::find_whisper();
    let dir = motion_media::fetch::home().map(|h| transcript::models_dir(&h));
    let have: Vec<&str> = MODELS
        .iter()
        .filter(|(_, p)| {
            dir.as_ref().is_some_and(|d| std::fs::metadata(d.join(p.file)).is_ok_and(|m| m.len() == p.bytes))
        })
        .map(|(n, _)| *n)
        .collect();
    let installed = match &found {
        Some(Whisper::Cpp { .. }) => !have.is_empty(),
        Some(Whisper::OpenAi(_)) => true,
        None => false,
    };
    json!({
        "name": "whisper",
        "for": "speech to text: `transcribe`, `captions`, `cut-words`, `social`",
        "installed": installed,
        "program": found.map(|w| w.describe()),
        "models": have,
        "available_models": MODELS.iter().map(|(n, p)| json!({ "name": n, "bytes": p.bytes })).collect::<Vec<_>>(),
        "licence": "MIT",
    })
}

/// Downloads `url` and deletes the file again when size or hash are wrong.
fn fetch(url: &str, file: &Path, pin: &Pin) -> Result<()> {
    motion_media::fetch::download(url, file, pin.bytes + (1 << 20))?;
    if let Err(e) = models::check_file(file, pin.bytes, pin.sha256) {
        let _ = std::fs::remove_file(file);
        bail!("download of {url} rejected and deleted: {e:#}");
    }
    Ok(())
}

/// A usable `whisper-cli`: the one that is there, else a fresh download.
/// The flag says whether it was downloaded.
fn cli(home: &Path, force: bool) -> Result<(PathBuf, bool)> {
    let os = std::env::consts::OS;
    let pin = cli_pin(os, std::env::consts::ARCH);
    if !force || pin.is_none() {
        if let Some(Whisper::Cpp { exe, .. }) = transcript::installed(home) {
            return Ok((exe, false));
        }
        if let Some(Whisper::Cpp { exe, .. }) = transcript::find_whisper() {
            return Ok((exe, false));
        }
    }
    let Some(pin) = pin else {
        bail!(
            "no ready-made whisper.cpp for {os}: install it (macOS: `brew install whisper-cpp`) so `whisper-cli` is on PATH, then run setup again for the model"
        );
    };
    // Unpack next to the final folder, so a broken install never looks done.
    let stage = home.join("whisper.part");
    let _ = std::fs::remove_dir_all(&stage);
    let done = unpack(&stage, pin).and_then(|from| {
        let dir = transcript::program_dir(home);
        if dir.exists() {
            std::fs::remove_dir_all(&dir)
                .with_context(|| format!("cannot replace {}; close whisper", dir.display()))?;
        }
        std::fs::rename(&from, &dir).with_context(|| format!("cannot move whisper.cpp to {}", dir.display()))?;
        Ok(dir.join(CPP_EXE))
    });
    let _ = std::fs::remove_dir_all(&stage);
    let exe = done?;
    start(&exe)?;
    Ok((exe, true))
}

/// Downloads the release archive into `stage`, unpacks it and returns the
/// folder that holds `whisper-cli` and its libraries.
fn unpack(stage: &Path, pin: &Pin) -> Result<PathBuf> {
    let archive = stage.join(pin.file);
    fetch(&format!("{CLI_BASE}/{}", pin.file), &archive, pin)?;
    // Windows has bsdtar, which reads zip as well as tar.gz.
    let out = Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(stage)
        .output()
        .context("cannot run tar, which unpacking whisper.cpp needs")?;
    if !out.status.success() {
        bail!("unpacking {} failed: {}", pin.file, String::from_utf8_lossy(&out.stderr).trim());
    }
    std::fs::remove_file(&archive)?;
    folder_with(stage, CPP_EXE, 3).with_context(|| format!("{CPP_EXE} not found in {}", pin.file))
}

/// First folder that has a file called `name`, at most `depth` folders down.
pub(crate) fn folder_with(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    if dir.join(name).is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .find_map(|d| folder_with(&d, name, depth - 1))
}

/// Fails when the unpacked program does not run on this PC.
fn start(exe: &Path) -> Result<()> {
    let out = Command::new(exe).arg("-h").output().with_context(|| format!("cannot run {}", exe.display()))?;
    if !out.status.success() {
        bail!(
            "{} does not start on this PC ({}): {}",
            exe.display(),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_release_file_for_this_pc() {
        let name = |os, arch| cli_pin(os, arch).map(|p| p.file);
        assert_eq!(name("windows", "x86_64"), Some("whisper-bin-x64.zip"));
        assert_eq!(name("linux", "x86_64"), Some("whisper-bin-ubuntu-x64.tar.gz"));
        assert_eq!(name("macos", "aarch64"), None);
    }

    #[test]
    fn every_download_is_pinned() {
        let pins = [&WIN_X64, &WIN_ARM, &LINUX_X64, &LINUX_ARM].into_iter().chain(MODELS.iter().map(|(_, p)| p));
        for p in pins {
            assert!(p.bytes > 0, "{}", p.file);
            assert!(p.sha256.len() == 64 && p.sha256.bytes().all(|c| c.is_ascii_hexdigit()), "{}", p.file);
        }
        assert_eq!(model_pin("turbo").unwrap().file, "ggml-large-v3-turbo.bin");
        let e = model_pin("huge").err().unwrap().to_string();
        assert!(e.contains("tiny, base, small"), "{e}");
    }

    #[test]
    fn finds_the_program_folder_in_the_archive() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(folder_with(d.path(), CPP_EXE, 3), None);
        let deep = d.path().join("Release");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join(CPP_EXE), b"x").unwrap();
        assert_eq!(folder_with(d.path(), CPP_EXE, 3), Some(deep.clone()));
        assert_eq!(folder_with(d.path(), CPP_EXE, 0), None);
    }
}
