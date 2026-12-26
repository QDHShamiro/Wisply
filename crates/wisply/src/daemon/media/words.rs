//! What is said in a video, the cheapest way first: written down by an earlier call, the captions of the page, a
//! speech model.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::listen::{self, Heard};
use super::page;
use super::scan::{self, Video};
use super::scenes::SHORT_S;
use super::tools::{self, Seg};
use super::watch::Kind;

/// The words of the whole video.
pub const WORDS: &str = "speech.json";

fn load(path: &Path) -> Option<Heard> {
    let kept: Value = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    let segs: Vec<Seg> = serde_json::from_value(kept[0].clone()).ok()?;
    let word = |i: usize, other: &str| kept[i].as_str().unwrap_or(other).to_string();
    Some(Heard { segs, lang: word(1, "?"), engine: word(2, "") })
}

fn save(path: &Path, h: &Heard) {
    let _ = wisply_core::save(path, json!([h.segs, h.lang, h.engine]).to_string());
}

fn page_subs(meta: &Value, lang: Option<&str>) -> Option<Heard> {
    let tracks = meta["subs"].as_object()?;
    let keys: Vec<String> = tracks.keys().cloned().collect();
    for key in page::sub_order(&keys, lang, meta["language"].as_str()) {
        let Some(url) = tracks[&key].as_str() else { continue };
        let Ok(raw) = tools::fetch(url) else { continue };
        let segs = tools::vtt_segments(&String::from_utf8_lossy(&raw));
        if !segs.is_empty() {
            let lang = key.split('~').next().unwrap_or("").replace("-orig", "");
            let engine = if key.ends_with("~auto") { "captions (auto)" } else { "captions" };
            return Some(Heard { segs, lang, engine: engine.into() });
        }
    }
    None
}

/// A short clip whose voice comes only with the picture: one download serves the frames and the sound.
fn shared(meta: &Value) -> bool {
    meta["both"] == true && meta["duration"].as_f64().is_some_and(|d| d > 0.0 && d <= SHORT_S)
}

fn silent() -> Heard {
    Heard { segs: Vec::new(), lang: "?".into(), engine: "no sound track".into() }
}

/// The words that cost no speech model.
fn free(v: &Video) -> Option<Heard> {
    let whole = v.dir.join(WORDS);
    if let Some(h) = load(&whole) {
        return Some(h);
    }
    let (Kind::Url(url), lang) = (&v.job.kind, v.job.lang.as_deref()) else { return None };
    let found = page_subs(v.meta, lang).or_else(|| {
        let none = v.meta["tracks"] == false;
        if none { None } else { listen::captions(v.home, url, lang, v.dir).ok().flatten() }
    })?;
    save(&whole, &found);
    Some(found)
}

pub fn speech(v: &Video, lo: f64, hi: Option<f64>) -> Result<Heard, Fail> {
    if let Some(h) = free(v) {
        return Ok(h);
    }
    let Video { home, job, meta, dir } = *v;
    if matches!(job.kind, Kind::File(_)) && meta["audio"] == false {
        return Ok(silent());
    }
    let zoomed = job.lo.is_some() || job.hi.is_some();
    let tag = format!("{}-{}", lo as i64, hi.unwrap_or(0.0) as i64);
    let part = dir.join(format!("speech-{tag}.json"));
    if zoomed && let Some(h) = load(&part) {
        return Ok(h);
    }
    let tmp = dir.join(if zoomed { format!("a-{tag}") } else { "a-all".into() });
    let _ = fs::create_dir_all(&tmp);
    let cut = zoomed && tools::ffmpeg(home).is_some();
    let (a, b) = if cut { (Some(lo), hi) } else { (None, None) };
    let (path, offset): (PathBuf, f64) = match &job.kind {
        Kind::File(file) => (listen::shrink(home, file, &tmp), 0.0),
        Kind::Url(_) if shared(meta) => {
            let video = scan::download(v)?;
            let path = listen::shrink_part(home, &video, &tmp, a, b);
            if path == video && page::probe_file(home, &video).is_ok_and(|m| m["audio"] == false) {
                return Ok(silent());
            }
            let offset = if cut && path != video { lo } else { 0.0 };
            (path, offset)
        }
        Kind::Url(url) => {
            let got = listen::fetch_audio(home, url, dir, &tmp, a, b)?;
            (listen::shrink(home, &got, &tmp), if cut { lo } else { 0.0 })
        }
    };
    let mut h = listen::transcribe(home, &path, job.lang.as_deref(), job.local_audio)?;
    h.segs.iter_mut().for_each(|s| s.0 += offset);
    if !h.engine.contains("incomplete") {
        save(&if zoomed && matches!(job.kind, Kind::Url(_)) { part } else { dir.join(WORDS) }, &h);
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_download_serves_a_short_clip() {
        assert!(shared(&json!({"both": true, "duration": 38})));
        for not in [json!({"both": true, "duration": 181}), json!({"both": true}), json!({"duration": 38})] {
            assert!(!shared(&not), "{not}");
        }
    }

    #[test]
    fn words_are_kept() {
        let path = std::env::temp_dir().join(format!("wisply-words-{}.json", std::process::id()));
        save(&path, &Heard { segs: vec![(1.5, "hi".into())], lang: "en".into(), engine: "captions".into() });
        let h = load(&path).unwrap();
        assert_eq!((h.segs, h.lang.as_str(), h.engine.as_str()), (vec![(1.5, "hi".to_string())], "en", "captions"));
        let _ = fs::remove_file(path);
    }
}
