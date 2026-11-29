use std::fs;
use std::path::Path;
use std::time::{Instant, UNIX_EPOCH};

use serde::Deserialize;

use crate::cache;
use crate::config::{Cache, Config, Ear};
use crate::job::{Job, Segment};
use crate::spawn;

#[derive(Deserialize)]
struct Heard {
    #[serde(default)]
    speech: Vec<Segment>,
}

pub fn parse(raw: &[u8]) -> Result<Vec<Segment>, String> {
    let heard: Heard = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    Ok(heard.speech.into_iter().filter(|s| !s.text.trim().is_empty()).collect())
}

fn listen(ear: &Ear, source: &Path, start: f64, end: f64) -> Result<Vec<Segment>, String> {
    let mut command = spawn::ear(&ear.exe);
    command
        .arg(source)
        .arg("--start")
        .arg(start.to_string())
        .arg("--end")
        .arg(end.to_string())
        .args(["--only", "speech", "--speech"])
        .arg(&ear.speech)
        .arg("--config")
        .arg(&ear.config);
    let out = command.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    parse(&out.stdout)
}

pub fn needed(ear: &Ear, job: &Job, end: f64) -> bool {
    ear.enabled && !job.transcript.iter().any(|s| s.end > job.start && s.start < end && !s.text.trim().is_empty())
}

fn setting_stamp(path: &Path) -> (u64, u128) {
    let Ok(meta) = fs::metadata(path) else {
        return (0, 0);
    };
    let modified = meta.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    (meta.len(), modified.map_or(0, |span| span.as_nanos()))
}

fn memory_key(ear: &Ear, source: &Path, start: f64, end: f64) -> Option<String> {
    let (size, modified) = setting_stamp(&ear.config);
    let parts = format!("ear|{}|{}|{}|{size}|{modified}", ear.speech, start.to_bits(), end.to_bits());
    cache::key(source, &parts)
}

fn remembered(settings: &Cache, key: &str) -> Option<Vec<Segment>> {
    let found: Vec<Segment> = serde_json::from_slice(&cache::load_raw(settings, key)?).ok()?;
    (!found.is_empty()).then_some(found)
}

fn remember(settings: &Cache, key: &str, segments: &[Segment]) {
    if let Ok(raw) = serde_json::to_vec(segments) {
        cache::save_raw(settings, key, &raw);
    }
}

pub fn fill(config: &Config, job: &Job, end: f64) -> (Option<Job>, f64) {
    if !needed(&config.ear, job, end) {
        return (None, 0.0);
    }
    let begun = Instant::now();
    let source = job.audio.as_deref().unwrap_or(&job.video);
    let settings = &config.ear_cache;
    let key = settings.enabled.then(|| memory_key(&config.ear, source, job.start, end)).flatten();
    if let Some(segments) = key.as_deref().and_then(|key| remembered(settings, key)) {
        let mut copy = job.clone();
        copy.transcript = segments;
        return (Some(copy), begun.elapsed().as_secs_f64());
    }
    let heard = listen(&config.ear, source, job.start, end);
    let seconds = begun.elapsed().as_secs_f64();
    match heard {
        Ok(segments) if !segments.is_empty() => {
            if let Some(key) = key.as_deref() {
                remember(settings, key, &segments);
            }
            let mut copy = job.clone();
            copy.transcript = segments;
            (Some(copy), seconds)
        }
        Ok(_) => (None, seconds),
        Err(detail) => {
            if let Some(line) = config.messages.get("ear_failed") {
                eprintln!("{}", line.replace("{detail}", &detail));
            }
            (None, seconds)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fill, memory_key, needed, parse, remember, remembered};
    use crate::config::{Cache, Ear};
    use crate::job::{Job, Segment};
    use serde_json::json;
    use std::fs;

    fn memory(name: &str) -> Cache {
        let dir = std::env::temp_dir().join(format!("pupil-ear-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Cache { enabled: true, dir, max_entries: 4 }
    }

    fn words() -> Vec<Segment> {
        vec![
            Segment { start: 1.0, end: 2.5, text: "Hello".to_string() },
            Segment { start: 3.0, end: 4.0, text: "world".to_string() },
        ]
    }

    fn job(transcript: serde_json::Value) -> Job {
        serde_json::from_value(json!({
            "video": "v.mp4", "start": 60.0, "prompt": "p", "schema": {},
            "transcript": transcript
        }))
        .expect("job")
    }

    fn ear(enabled: bool) -> Ear {
        Ear { enabled, ..Ear::default() }
    }

    #[test]
    fn heard_speech_keeps_times_and_drops_empty_lines() {
        let raw = br#"{"video": "a.mp4", "start": 60, "speech": [
            {"start": 61.5, "end": 64.0, "text": " Hello there."},
            {"start": 64.0, "end": 65.0, "text": "   "}
        ], "timing": {"audio_seconds": 5}}"#;
        let got = parse(raw).expect("parses");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].start, 61.5);
        assert_eq!(got[0].text, " Hello there.");
        assert!(parse(br#"{"video": "a.mp4"}"#).expect("parses").is_empty());
        assert!(parse(b"not json").is_err());
    }

    #[test]
    fn the_ear_listens_only_when_the_part_has_no_words() {
        let none = job(json!([]));
        let before = job(json!([{"start": 10.0, "end": 20.0, "text": "old"}]));
        let blank = job(json!([{"start": 70.0, "end": 80.0, "text": " "}]));
        let said = job(json!([{"start": 70.0, "end": 80.0, "text": "words"}]));
        assert!(needed(&ear(true), &none, 120.0));
        assert!(needed(&ear(true), &before, 120.0));
        assert!(needed(&ear(true), &blank, 120.0));
        assert!(!needed(&ear(true), &said, 120.0));
        assert!(!needed(&ear(false), &none, 120.0));
    }

    #[test]
    fn remembered_speech_comes_back_unchanged() {
        let cache = memory("back");
        remember(&cache, "k1", &words());
        let back = remembered(&cache, "k1").expect("remembered");
        assert_eq!(back.len(), 2);
        assert_eq!(back[1].start.to_bits(), 3.0f64.to_bits());
        assert_eq!(back[0].text, "Hello");
        assert!(remembered(&cache, "other").is_none());
        remember(&cache, "empty", &[]);
        assert!(remembered(&cache, "empty").is_none());
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn the_memory_key_follows_range_and_speech_model() {
        let cache = memory("key");
        fs::create_dir_all(&cache.dir).expect("dir");
        let video = cache.dir.join("clip.mp4");
        fs::write(&video, b"one").expect("write");
        let turbo = Ear { speech: "turbo".to_string(), ..Ear::default() };
        let small = Ear { speech: "small".to_string(), ..Ear::default() };
        let first = memory_key(&turbo, &video, 0.0, 120.0).expect("key");
        assert_eq!(memory_key(&turbo, &video, 0.0, 120.0), Some(first.clone()));
        assert_ne!(memory_key(&turbo, &video, 0.0, 60.0), Some(first.clone()));
        assert_ne!(memory_key(&turbo, &video, 5.0, 120.0), Some(first.clone()));
        assert_ne!(memory_key(&small, &video, 0.0, 120.0), Some(first));
        assert!(memory_key(&turbo, &cache.dir.join("missing.mp4"), 0.0, 120.0).is_none());
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn a_remembered_part_is_not_listened_to_again() {
        let cache = memory("fill");
        fs::create_dir_all(&cache.dir).expect("dir");
        let video = cache.dir.join("clip.mp4");
        fs::write(&video, b"one").expect("write");
        let mut config: crate::config::Config =
            toml::from_str(include_str!("../pupil.toml")).expect("pupil.toml parses");
        config.ear = Ear { enabled: true, speech: "turbo".to_string(), ..Ear::default() };
        config.ear_cache = cache.clone();
        let mut job = job(json!([]));
        job.video = video.clone();
        let key = memory_key(&config.ear, &video, job.start, 120.0).expect("key");
        remember(&cache, &key, &words());
        let (found, _) = fill(&config, &job, 120.0);
        let heard = found.expect("remembered words are used");
        assert_eq!(heard.transcript.len(), 2);
        assert_eq!(heard.transcript[0].text, "Hello");
        let _ = fs::remove_dir_all(&cache.dir);
    }
}
