//! What the page of a video says: its title and chapters, where its captions, preview images and streams are, and
//! which spots are watched again and again.

use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::tools;
use super::watch::{Job, Kind, by_link, youtube};

const KEEP: &[&str] =
    &["title", "uploader", "duration", "chapters", "webpage_url", "width", "height", "language", "is_live"];
/// Data that an older Wisply has written lacks the streams.
const VERSION: i64 = 2;
const PROBE_WAIT: Duration = Duration::from_secs(120);
/// A page takes 6 to 17 s. A link that a model can open by itself need not wait for a stuck one.
const LINK_WAIT: Duration = Duration::from_secs(40);
const QUICK_WAIT: Duration = Duration::from_secs(25);
const FILE_PROBE_WAIT: Duration = Duration::from_secs(60);
/// The page as one player app gets it: 3 s instead of 8, with all that is needed here.
const QUICK: &str = "youtube:player_client=visionos;skip=hls,dash,translated_subs";
/// Nobody reads the machine translations, and looking them up takes a second.
const USUAL: &str = "youtube:skip=translated_subs";
const STREAM_S: f64 = 10800.0;
/// How many lines the shorter side of a stream may have: for an overview, and for a closer look.
const SMALL: i64 = 360;
const SHARP: i64 = 1080;
const VOICE_LEAST: f64 = 45.0;
const PEAKS: usize = 3;
/// So much more than usual a spot has to be watched, and it is no news that the start is.
const PEAK_OVER: f64 = 0.12;
const PEAK_FROM: f64 = 0.04;
const PEAK_APART: f64 = 0.06;
pub const TRY_PAGE: &str = "wisply open <url>, then wisply watch e40 (plays it in the browser)";

static DURATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Duration: (\d+):(\d\d):(\d\d(?:\.\d+)?)").expect("duration"));
static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Video:.*?(\d{2,5})x(\d{2,5})").expect("size"));

/// Where ffmpeg reads from: a file, or a stream with the headers it wants.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub src: String,
    pub heads: Option<String>,
}

fn formats(info: &Value) -> &[Value] {
    info["formats"].as_array().map_or(&[], Vec::as_slice)
}

fn has(format: &Value, codec: &str) -> bool {
    format[codec].as_str().is_some_and(|c| c != "none")
}

fn plain(format: &Value) -> bool {
    matches!(format["protocol"].as_str(), Some("https" | "http"))
}

fn board_of(info: &Value) -> Value {
    let best = formats(info)
        .iter()
        .filter(|f| {
            f["format_note"] == "storyboard" && f["fragments"].is_array() && f["columns"].is_i64() && f["rows"].is_i64()
        })
        .max_by_key(|f| f["width"].as_i64().unwrap_or(0));
    let Some(best) = best else { return Value::Null };
    let base = best["fragment_base_url"].as_str().or(best["url"].as_str()).unwrap_or("").to_string();
    let frags: Vec<Value> = best["fragments"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|fr| {
            let url = fr["url"]
                .as_str()
                .map(String::from)
                .unwrap_or_else(|| format!("{base}{}", fr["path"].as_str().unwrap_or("")));
            json!([url, fr["duration"].as_f64().unwrap_or(0.0)])
        })
        .collect();
    json!({"rows": best["rows"], "cols": best["columns"], "fps": best["fps"], "frags": frags})
}

fn subs_of(info: &Value) -> Value {
    let want: Vec<&str> = [info["language"].as_str(), Some("de"), Some("en")].into_iter().flatten().collect();
    let mut out = Map::new();
    for (kind, tag) in [("subtitles", ""), ("automatic_captions", "~auto")] {
        for (code, tracks) in info[kind].as_object().into_iter().flatten() {
            if !tag.is_empty() && !want.contains(&code.as_str()) && !code.ends_with("-orig") {
                continue;
            }
            let url =
                tracks.as_array().into_iter().flatten().find(|t| t["ext"] == "vtt").and_then(|t| t["url"].as_str());
            if let Some(url) = url {
                out.insert(format!("{code}{tag}"), json!(url));
            }
        }
    }
    Value::Object(out)
}

/// `en` of `en-US`, `en-orig` and `en~auto`.
fn tongue(code: &str) -> &str {
    code.split(['-', '~']).next().unwrap_or(code)
}

/// The caption tracks, the best one first: written by hand before made by a machine, and in the language of the video.
/// A video with dubbed voices has a machine track for each of them.
pub fn sub_order(tracks: &[String], lang: Option<&str>, original: Option<&str>) -> Vec<String> {
    let first: Vec<&str> = [lang, original, Some("de"), Some("en")].into_iter().flatten().collect();
    let manual: Vec<&String> = tracks.iter().filter(|k| !k.ends_with("~auto")).collect();
    let auto: Vec<&String> = tracks.iter().filter(|k| k.ends_with("~auto")).collect();
    let mut ranked: Vec<String> = Vec::new();
    let mut add = |k: &String| {
        if !ranked.contains(k) {
            ranked.push(k.clone());
        }
    };
    for x in &first {
        manual.iter().filter(|k| k.as_str() == *x).for_each(|k| add(k));
        manual.iter().filter(|k| tongue(k) == tongue(x)).for_each(|k| add(k));
    }
    manual.iter().for_each(|k| add(k));
    let mut spoken: Vec<&&String> = auto.iter().filter(|k| k.ends_with("-orig~auto")).collect();
    spoken.sort_by_key(|k| first.iter().position(|x| tongue(k) == tongue(x)).unwrap_or(first.len()));
    spoken.iter().filter(|k| lang.is_none_or(|l| tongue(k) == tongue(l))).for_each(|k| add(k));
    for x in &first {
        auto.iter().filter(|k| k.as_str() == format!("{x}~auto")).for_each(|k| add(k));
    }
    spoken.iter().for_each(|k| add(k));
    ranked
}

fn source_json(format: &Value) -> Value {
    let heads: String = format["http_headers"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{k}: {}\r\n", v.as_str().unwrap_or("")))
        .collect();
    json!([format["url"], heads])
}

/// The sharpest stream whose shorter side has at most `most` lines, so that a phone clip counts like any other.
fn stream_of(info: &Value, most: i64) -> Value {
    let side = |f: &Value| {
        let (w, h) = (f["width"].as_i64().unwrap_or(0), f["height"].as_i64().unwrap_or(0));
        if w > 0 { w.min(h) } else { h }
    };
    let easy = |f: &Value| f["vcodec"].as_str().is_some_and(|c| c.starts_with("avc") || c.starts_with("h264"));
    let all = formats(info).iter().filter(|f| has(f, "vcodec") && plain(f) && side(f) > 0);
    let fits = all.clone().filter(|f| side(f) <= most).max_by_key(|f| (side(f), easy(f)));
    let best = fits.or_else(|| all.min_by_key(|f| (side(f), !easy(f))));
    best.map_or(Value::Null, source_json)
}

/// The lightest sound track of the video itself, for its beats.
fn voice_of(info: &Value) -> Value {
    let rate = |f: &Value| f["abr"].as_f64().or(f["tbr"].as_f64()).unwrap_or(0.0);
    let wanted = |f: &Value| f["language_preference"].as_i64().unwrap_or(-1);
    let tracks = formats(info).iter().filter(|f| f["vcodec"] == "none" && has(f, "acodec") && plain(f));
    let best = tracks.min_by(|a, b| {
        let key = |f: &Value| (-wanted(f), rate(f) < VOICE_LEAST);
        key(a).cmp(&key(b)).then(rate(a).total_cmp(&rate(b)))
    });
    best.map_or(Value::Null, source_json)
}

fn has_tracks(info: &Value) -> bool {
    ["subtitles", "automatic_captions"].iter().any(|k| info[*k].as_object().is_some_and(|t| !t.is_empty()))
}

/// True when the voice comes only together with the picture. A track called "audio" is the song (TikTok).
fn one_piece(info: &Value) -> bool {
    let all = formats(info);
    all.iter().any(|f| has(f, "vcodec") && has(f, "acodec"))
        && !all.iter().any(|f| f["vcodec"] == "none" && has(f, "acodec") && f["format_id"] != "audio")
}

/// The spots that are watched again more than the rest, in the order of the video.
fn peaks_of(info: &Value) -> Vec<f64> {
    let all: Vec<(f64, f64)> = info["heatmap"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["start_time"].as_f64()?, p["value"].as_f64()?)))
        .collect();
    let Some(end) = all.last().map(|p| p.0).filter(|end| *end > 0.0) else { return Vec::new() };
    let usual = all.iter().map(|p| p.1).sum::<f64>() / all.len() as f64;
    let mut order: Vec<&(f64, f64)> =
        all.iter().filter(|p| p.0 >= end * PEAK_FROM && p.1 > usual + PEAK_OVER).collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut out: Vec<f64> = Vec::new();
    for (at, _) in order {
        if out.len() < PEAKS && out.iter().all(|t| (t - at).abs() >= end * PEAK_APART) {
            out.push(*at);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

fn meta_from(info: &Value, quick: bool) -> Value {
    let mut meta: Map<String, Value> = KEEP.iter().map(|k| (k.to_string(), info[*k].clone())).collect();
    let more = [
        ("v", json!(VERSION)),
        ("quick", json!(quick)),
        ("board", board_of(info)),
        ("subs", subs_of(info)),
        ("small", stream_of(info, SMALL)),
        ("sharp", stream_of(info, SHARP)),
        ("voice", voice_of(info)),
        ("peaks", json!(peaks_of(info))),
        ("tracks", json!(has_tracks(info))),
        ("both", json!(one_piece(info))),
        ("at", json!(wisply_memory::now())),
    ];
    meta.extend(more.map(|(k, v)| (k.to_string(), v)));
    Value::Object(meta)
}

/// Reads the page and keeps it in the folder, so that the downloads after it need not read it again. Some sites
/// (TikTok) list their captions only when they are asked for.
fn probe_url(home: &Path, url: &str, dir: &Path, limit: Duration, quick: bool) -> Result<Value, Fail> {
    let mut args = vec!["-J", "--no-playlist", "--no-warnings"];
    match youtube(url) {
        Some(_) => args.extend(["--extractor-args", if quick { QUICK } else { USUAL }]),
        None => args.push("--write-subs"),
    }
    let args: Vec<String> = args.into_iter().chain([url]).map(String::from).collect();
    let ran =
        if quick { tools::run(&tools::ytdlp(home)?, &args, limit)? } else { tools::run_ytdlp(home, &args, limit)? };
    // a page that could not be read comes as `null`: kept, it would stand for the video for hours
    let Some(info) = serde_json::from_str::<Value>(&ran.out).ok().filter(Value::is_object) else {
        if ran.walled() {
            return Err(tools::wall_fail());
        }
        return Err(Fail::hint(format!("could not read the video: {}", ran.why()), TRY_PAGE));
    };
    if quick && (info["is_live"] == true || stream_of(&info, SHARP).is_null()) {
        return Err(Fail::new("the quick page has no streams"));
    }
    let _ = wisply_core::save(dir.join(tools::PAGE), &ran.bytes);
    Ok(meta_from(&info, quick))
}

pub fn probe_file(home: &Path, path: &Path) -> Result<Value, Fail> {
    let args = ["-hide_banner", "-i", path.display().to_string().as_str()].map(String::from);
    let ran = tools::run(&tools::need_ffmpeg(home)?, &args, FILE_PROBE_WAIT)?;
    let (dur, size) = (DURATION.captures(&ran.err), SIZE.captures(&ran.err));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if dur.is_none() && size.is_none() {
        return Err(Fail::new(format!("not a video ffmpeg can read: {name}")));
    }
    let n = |m: &regex::Captures, i: usize| m[i].parse::<f64>().unwrap_or(0.0);
    let duration = dur.map_or(0.0, |m| n(&m, 1) * 3600.0 + n(&m, 2) * 60.0 + n(&m, 3));
    Ok(json!({"v": VERSION, "title": name, "duration": duration, "width": size.as_ref().map(|m| n(m, 1) as i64),
        "height": size.as_ref().map(|m| n(m, 2) as i64), "audio": ran.err.contains("Audio:"), "at": wisply_memory::now()}))
}

/// The data that an earlier call has read. An empty page, as a blocked link left it before, does not count.
pub fn stored_meta(job: &Job, dir: &Path) -> Option<Value> {
    let meta: Value = serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).ok()?).ok()?;
    let fresh = wisply_memory::now() - meta["at"].as_f64().unwrap_or(0.0) <= STREAM_S;
    let full = !(meta["title"].is_null() && meta["duration"].is_null());
    (meta["v"] == VERSION && (matches!(job.kind, Kind::File(_)) || fresh && full)).then_some(meta)
}

fn keep(dir: &Path, meta: Value) -> Value {
    let _ = wisply_core::save(dir.join("meta.json"), meta.to_string());
    meta
}

pub fn meta_of(home: &Path, job: &Job, dir: &Path) -> Result<Value, Fail> {
    if let Some(meta) = stored_meta(job, dir) {
        return Ok(meta);
    }
    let url = match &job.kind {
        Kind::File(file) => return Ok(keep(dir, probe_file(home, file)?)),
        Kind::Url(url) => url,
    };
    if youtube(url).is_some() {
        match probe_url(home, url, dir, QUICK_WAIT, true) {
            Ok(meta) => return Ok(keep(dir, meta)),
            Err(f) if tools::walled() => return Err(f),
            Err(_) => {}
        }
    }
    Ok(keep(dir, probe_url(home, url, dir, if by_link(job) { LINK_WAIT } else { PROBE_WAIT }, false)?))
}

/// The page once more in the usual way, when the streams of the quick one give nothing. `None` when it was read so.
pub fn renewed(home: &Path, job: &Job, meta: &Value, dir: &Path) -> Option<Value> {
    let Kind::Url(url) = &job.kind else { return None };
    if meta["quick"] != true {
        return None;
    }
    // the other half may have read it meanwhile
    if let Some(new) = stored_meta(job, dir).filter(|m| m["quick"] != true) {
        return Some(new);
    }
    Some(keep(dir, probe_url(home, url, dir, PROBE_WAIT, false).ok()?))
}

pub fn stream(meta: &Value, which: &str) -> Option<Source> {
    let src = meta[which][0].as_str().filter(|u| !u.is_empty())?;
    Some(Source { src: src.into(), heads: Some(meta[which][1].as_str().unwrap_or("").into()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captions_come_in_the_language_of_the_video() {
        let all = |list: &[&str]| list.iter().map(|t| t.to_string()).collect::<Vec<String>>();
        let tracks = all(&["en~auto", "de", "fr", "en-orig~auto", "en-US"]);
        assert_eq!(sub_order(&tracks, None, Some("en")), all(&["en-US", "de", "fr", "en-orig~auto", "en~auto"]));
        assert_eq!(sub_order(&tracks, Some("fr"), None)[0], "fr");
        let dubbed = all(&["ar-orig~auto", "de-DE-orig~auto", "en-orig~auto", "nl-NL-orig~auto"]);
        assert_eq!(sub_order(&dubbed, None, Some("en-US"))[0], "en-orig~auto");
        assert_eq!(sub_order(&dubbed, None, None)[0], "de-DE-orig~auto");
        assert_eq!(sub_order(&dubbed, Some("nl"), Some("en-US"))[0], "nl-NL-orig~auto");
        assert_eq!(sub_order(&all(&["de", "en"]), None, Some("en-US"))[0], "en");
    }

    #[test]
    fn a_page_gives_its_preview_images_and_the_streams_of_two_sizes() {
        let video = |w: i64, h: i64, codec: &str, url: &str| json!({"vcodec": codec, "acodec": "none", "protocol": "https", "width": w, "height": h, "url": url, "http_headers": {"A": "b"}});
        let info = json!({"title": "x", "formats": [
            {"format_note": "storyboard", "fragments": [{"path": "a.jpg", "duration": 10.0}], "columns": 5, "rows": 5, "width": 80, "fragment_base_url": "https://x/"},
            video(640, 360, "vp9", "v360"), video(640, 360, "avc1.4", "a360"), video(1920, 1080, "avc1.6", "a1080"), video(3840, 2160, "vp9", "v2160"),
            {"vcodec": "none", "acodec": "opus", "protocol": "https", "abr": 128.0, "url": "loud", "language_preference": 10},
            {"vcodec": "none", "acodec": "opus", "protocol": "https", "abr": 50.0, "url": "light", "language_preference": 10},
            {"vcodec": "none", "acodec": "opus", "protocol": "https", "abr": 50.0, "url": "dubbed", "language_preference": -1}
        ], "subtitles": {"de": [{"ext": "vtt", "url": "s"}]}, "automatic_captions": {"ja": [{"ext": "vtt", "url": "j"}]}});
        let meta = meta_from(&info, true);
        assert_eq!(meta["board"]["frags"], json!([["https://x/a.jpg", 10.0]]));
        assert_eq!(meta["subs"], json!({"de": "s"}));
        let url = |which: &str| stream(&meta, which).map(|s| (s.src, s.heads));
        assert_eq!(url("small"), Some(("a360".into(), Some("A: b\r\n".into()))));
        assert_eq!(url("sharp").unwrap().0, "a1080");
        assert_eq!(url("voice").unwrap().0, "light");
        let phone = json!({"formats": [video(576, 1024, "h264", "p576"), video(1080, 1920, "h265", "p1080")]});
        assert_eq!(stream_of(&phone, SHARP)[0], "p1080");
        assert_eq!(stream_of(&phone, SMALL)[0], "p576", "the smallest one when all are bigger");
        assert_eq!(stream(&json!({"small": null}), "small"), None);
    }

    #[test]
    fn a_page_tells_whether_it_has_captions_and_where_its_voice_is() {
        let song = json!({"format_id": "audio", "vcodec": "none", "acodec": "mp3"});
        let clip = json!({"format_id": "h264_540p", "vcodec": "h264", "acodec": "aac"});
        let tiktok = json!({"formats": [song, clip], "subtitles": {}, "automatic_captions": {}});
        assert!(one_piece(&tiktok) && !has_tracks(&tiktok));
        let voice = json!({"format_id": "140", "vcodec": "none", "acodec": "mp4a.40.2"});
        let youtube = json!({"formats": [voice, clip], "subtitles": {}, "automatic_captions": {"en-orig": []}});
        assert!(!one_piece(&youtube) && has_tracks(&youtube));
        let slides = json!({"formats": [song], "subtitles": {"eng-US": []}});
        assert!(!one_piece(&slides) && has_tracks(&slides));
        assert!(!one_piece(&json!({})) && !has_tracks(&json!({})));
    }

    #[test]
    fn spots_that_are_watched_again_are_named_but_not_the_start() {
        let value = |i: i32| match i {
            0 | 1 => 1.0,
            40..=42 => 0.7,
            80 => 0.9,
            _ => 0.2,
        };
        let map: Vec<Value> = (0..100).map(|i| json!({"start_time": f64::from(i) * 6.0, "value": value(i)})).collect();
        assert_eq!(peaks_of(&json!({"heatmap": map})), vec![240.0, 480.0]);
        assert!(peaks_of(&json!({"heatmap": null})).is_empty());
    }

    #[test]
    fn an_empty_page_and_one_of_an_older_wisply_are_read_again() {
        let dir = std::env::temp_dir().join(format!("wisply-meta-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let tube = Job::of(Kind::Url("https://youtu.be/abcdefgh".into()), "x");
        let kept = |title: Value, version: i64| {
            let meta = json!({"v": version, "title": title, "duration": null, "at": wisply_memory::now()});
            fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
            stored_meta(&tube, &dir).is_some()
        };
        assert!(!kept(Value::Null, VERSION));
        assert!(!kept(json!("Shop"), VERSION - 1));
        assert!(kept(json!("Shop"), VERSION));
        let _ = fs::remove_dir_all(&dir);
    }
}
