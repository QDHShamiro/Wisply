//! Files the editor can add: folders to look through, small pictures of
//! them and files dropped onto the page.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::json;

use super::frames::jpeg;
use super::http::Body;

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "svg"];
const VIDEOS: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v"];
const SOUNDS: &[&str] = &["mp3", "wav", "m4a", "flac", "ogg", "opus", "aac"];
const MOST: usize = 400;

fn kind(p: &Path) -> Option<&'static str> {
    let e = p.extension()?.to_str()?.to_ascii_lowercase();
    let is = |list: &[&str]| list.contains(&e.as_str());
    match () {
        () if is(VIDEOS) => Some("video"),
        () if is(PICTURES) => Some("image"),
        () if is(SOUNDS) => Some("audio"),
        () => None,
    }
}

pub fn list(base: &Path, dir: &str) -> Result<Body> {
    let dir = if dir.is_empty() { base.to_path_buf() } else { PathBuf::from(dir) };
    let (mut folders, mut files) = (Vec::new(), Vec::new());
    for e in std::fs::read_dir(&dir).with_context(|| format!("cannot open {}", dir.display()))?.flatten() {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if name.starts_with(['.', '$']) {
            continue;
        }
        if path.is_dir() {
            folders.push((name.to_lowercase(), json!({ "name": name, "path": path, "kind": "folder" })));
        } else if let Some(kind) = kind(&path) {
            let age = e.metadata().and_then(|m| m.modified()).ok();
            files.push((age, json!({ "name": name, "path": path, "kind": kind })));
        }
    }
    folders.sort_by(|a, b| a.0.cmp(&b.0));
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    let all = folders.into_iter().map(|f| f.1).chain(files.into_iter().map(|f| f.1));
    let home = std::env::home_dir().unwrap_or_default();
    let places: Vec<_> = ["Videos", "Movies", "Pictures", "Music", "Downloads", "Desktop"]
        .iter()
        .map(|n| home.join(n))
        .filter(|p| p.is_dir())
        .collect();
    Ok(Body::json(&json!({
        "dir": dir, "up": dir.parent(), "project": base, "places": places,
        "files": all.take(MOST).collect::<Vec<_>>(),
    })))
}

/// A small picture of a file at second `t`.
pub fn thumb(path: &Path, t: f64) -> Result<Body> {
    let info = motion_media::probe(path)?;
    if info.width == 0 || info.height == 0 {
        bail!("no picture");
    }
    let h = 108;
    let w = (f64::from(info.width) / f64::from(info.height) * f64::from(h)).clamp(16.0, 400.0) as u32 / 2 * 2;
    let f = motion_media::decode::decode_image(path, w, h, t.clamp(0.0, (info.duration - 0.05).max(0.0)))?;
    Ok(Body::data("image/jpeg", jpeg(w, h, &f.data)?, "Cache-Control: max-age=3600\r\n".into()))
}

/// Saves a dropped file next to the project and returns where it is.
pub fn keep(base: &Path, name: &str, len: u64, from: &mut impl Read) -> Result<PathBuf> {
    let clean: String = name.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).collect();
    let clean = clean.trim_matches(['.', ' ']);
    let wish = Path::new(clean);
    if kind(wish).is_none() {
        bail!("{name} is no video, picture or sound");
    }
    let dir = base.join("media");
    std::fs::create_dir_all(&dir)?;
    let (stem, ext) = (wish.file_stem().unwrap_or_default(), wish.extension().unwrap_or_default());
    let mut n = 1;
    let (path, mut file) = loop {
        let tail = if n == 1 { String::new() } else { format!("-{n}") };
        let path = dir.join(format!("{}{tail}.{}", stem.to_string_lossy(), ext.to_string_lossy()));
        match std::fs::File::create_new(&path) {
            Ok(f) => break (path, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => n += 1,
            Err(e) => return Err(e.into()),
        }
    };
    let saved = std::io::copy(&mut from.take(len), &mut file).and_then(|got| file.flush().map(|()| got));
    if saved.as_ref().is_ok_and(|got| *got == len) {
        return Ok(path);
    }
    drop(file);
    let _ = std::fs::remove_file(&path);
    bail!("{name} did not arrive whole")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_stay_in_the_media_folder() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, data: &[u8], len: u64| keep(dir.path(), name, len, &mut &data[..]);
        let a = put("../../a.mp4", b"one", 3).unwrap();
        assert_eq!(a.parent().unwrap(), dir.path().join("media"));
        let b = put("../../a.mp4", b"two", 3).unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read(a).unwrap(), b"one");
        assert!(put("run.exe", b"x", 1).is_err());
        assert!(put("half.mp4", b"x", 9).is_err());
        assert!(!dir.path().join("media/half.mp4").exists());
    }
}
