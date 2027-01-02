//! Wisply Motion's own folder for downloaded models and assets, plus a small
//! download helper that uses curl (built into Windows 10+, macOS and Linux).

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Wisply Motion's own folder: `WISPLY_MOTION_HOME`, else `~/.wisply-motion`.
pub fn home() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("WISPLY_MOTION_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h));
    }
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(".wisply-motion"))
}

/// Downloads `url` to `file` through a `.part` file next to it, so a broken
/// download never looks finished. Fails when it is bigger than `max_bytes`.
pub fn download(url: &str, file: &Path, max_bytes: u64) -> Result<()> {
    curl(url, file, &["--max-filesize", &max_bytes.to_string()])
}

/// Downloads `bytes` bytes of `url` from `start` on.
pub fn download_part(url: &str, file: &Path, start: u64, bytes: u64) -> Result<()> {
    let end = start + bytes.max(1) - 1;
    curl(url, file, &["--max-filesize", &bytes.to_string(), "--range", &format!("{start}-{end}")])
}

fn curl(url: &str, file: &Path, more: &[&str]) -> Result<()> {
    let dir = file.parent().context("download target has no folder")?;
    std::fs::create_dir_all(dir)?;
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let out = Command::new("curl")
        .args(["-fsSL", "--retry", "2"])
        .args(more)
        .arg("-o")
        .arg(&part)
        .arg(url)
        .output()
        .context("cannot run curl, which downloads need")?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&part);
        bail!("download failed: {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    std::fs::rename(&part, file).with_context(|| format!("cannot move the download to {}", file.display()))
}
