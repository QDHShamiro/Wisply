use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::thread;
use std::time::Duration;

use image::{DynamicImage, RgbImage};
use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::super::web::{distinct_moved, fine};
use super::listen::{self, Heard};
use super::tools::{self, Seg};
use super::watch::{Job, Kind, by_link};

const KEEP: &[&str] =
    &["title", "uploader", "duration", "chapters", "webpage_url", "width", "height", "language", "is_live"];
const PROBE_WAIT: Duration = Duration::from_secs(120);
/// A page takes 6 to 17 s. A link that a model can open by itself need not wait for a stuck one.
const LINK_WAIT: Duration = Duration::from_secs(40);
const FILE_PROBE_WAIT: Duration = Duration::from_secs(60);
const VIDEO_WAIT: Duration = Duration::from_secs(300);
const FRAME_WAIT: Duration = Duration::from_secs(90);
/// Frames straight from a stream; after that the whole video is loaded instead.
const STREAM_WAIT: Duration = Duration::from_secs(45);
/// Its servers slow down a request without an end.
const SLOWED: &str = "googlevideo.com";
pub const LIVE_S: u64 = 45;
const STREAM_S: f64 = 10800.0;
const SHORT_S: f64 = 180.0;
const DOWNLOAD_MAX_S: f64 = 900.0;
const READ_WIDTH: u32 = 960;
const MAX_HEIGHT: i64 = 720;
const GRABBERS: usize = 4;
#[cfg(windows)]
const READERS: usize = 4;
const BATCH: usize = 6;
const LOADERS: usize = 8;
const FFMPEG_THREADS: &str = "2";
const PICTURES: usize = 12;
/// The words of the whole video.
pub const WORDS: &str = "speech.json";
/// A clip this short shows little in more pictures than these.
const CLIP_S: f64 = 60.0;
const CLIP_PICTURES: usize = 6;
const MIN_MOVED: f64 = 0.0008;
const VIDEO_FORMAT: &str = "bv*[height<=720][ext=mp4]/bv*[height<=720]/b[height<=720]/b[width<=720]/b";
const TRY_PAGE: &str = "wisply open <url>, then wisply watch e40 (plays it in the browser)";

static DURATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Duration: (\d+):(\d\d):(\d\d(?:\.\d+)?)").expect("duration"));
static SIZE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Video:.*?(\d{2,5})x(\d{2,5})").expect("size"));

pub type Tile = (f64, RgbImage);

pub struct Seen {
    pub tiles: Vec<Tile>,
    pub readable: bool,
    pub how: &'static str,
    /// Why these are not the frames that were asked for.
    pub note: Option<String>,
}

fn load(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn save(path: &Path, data: &Value) {
    let _ = wisply_core::save(path, data.to_string());
}

fn board_of(info: &Value) -> Value {
    let formats = info["formats"].as_array().cloned().unwrap_or_default();
    let best = formats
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
        manual.iter().filter(|k| k.as_str() == *x || k.starts_with(&format!("{x}-"))).for_each(|k| add(k));
    }
    manual.iter().for_each(|k| add(k));
    auto.iter().filter(|k| k.ends_with("-orig~auto") && lang.is_none_or(|l| k.starts_with(l))).for_each(|k| add(k));
    for x in &first {
        auto.iter().filter(|k| k.as_str() == format!("{x}~auto")).for_each(|k| add(k));
    }
    auto.iter().filter(|k| k.ends_with("-orig~auto")).for_each(|k| add(k));
    ranked
}

fn stream_of(info: &Value) -> Value {
    let formats = info["formats"].as_array().cloned().unwrap_or_default();
    let best = formats
        .iter()
        .filter(|f| {
            let h = f["height"].as_i64().unwrap_or(0);
            !matches!(f["vcodec"].as_str(), None | Some("none"))
                && matches!(f["protocol"].as_str(), Some("https" | "http"))
                && h > 0
                && h <= MAX_HEIGHT
        })
        .max_by_key(|f| f["height"].as_i64().unwrap_or(0));
    let Some(best) = best else { return Value::Null };
    let heads: String = best["http_headers"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{k}: {}\r\n", v.as_str().unwrap_or("")))
        .collect();
    json!([best["url"], heads])
}

fn has_tracks(info: &Value) -> bool {
    ["subtitles", "automatic_captions"].iter().any(|k| info[*k].as_object().is_some_and(|t| !t.is_empty()))
}

/// True when the voice comes only together with the picture. A track called "audio" is the song (TikTok).
fn one_piece(info: &Value) -> bool {
    let formats = info["formats"].as_array().map_or(&[][..], Vec::as_slice);
    let has = |f: &Value, codec: &str| f[codec].as_str().is_some_and(|c| c != "none");
    formats.iter().any(|f| has(f, "vcodec") && has(f, "acodec"))
        && !formats.iter().any(|f| f["vcodec"] == "none" && has(f, "acodec") && f["format_id"] != "audio")
}

/// Reads the page and keeps it in the folder, so that the downloads after it need not read it again. Some sites
/// (TikTok) list their captions only when they are asked for.
fn probe_url(home: &Path, url: &str, dir: &Path, limit: Duration) -> Result<Value, Fail> {
    let args = ["-J", "--write-subs", "--no-playlist", "--no-warnings", url].map(String::from);
    let ran = tools::run_ytdlp(home, &args, limit)?;
    // a page that could not be read comes as `null`: kept, it would stand for the video for hours
    let Some(info) = serde_json::from_str::<Value>(&ran.out).ok().filter(Value::is_object) else {
        if ran.walled() {
            return Err(tools::wall_fail());
        }
        return Err(Fail::hint(format!("could not read the video: {}", ran.why()), TRY_PAGE));
    };
    let _ = wisply_core::save(dir.join(tools::PAGE), &ran.bytes);
    let mut meta: Map<String, Value> = KEEP.iter().map(|k| (k.to_string(), info[*k].clone())).collect();
    meta.insert("board".into(), board_of(&info));
    meta.insert("subs".into(), subs_of(&info));
    meta.insert("stream".into(), stream_of(&info));
    meta.insert("tracks".into(), has_tracks(&info).into());
    meta.insert("both".into(), one_piece(&info).into());
    meta.insert("at".into(), json!(wisply_memory::now()));
    Ok(Value::Object(meta))
}

fn probe_file(home: &Path, path: &Path) -> Result<Value, Fail> {
    let args = ["-hide_banner", "-i", path.display().to_string().as_str()].map(String::from);
    let ran = tools::run(&tools::need_ffmpeg(home)?, &args, FILE_PROBE_WAIT)?;
    let (dur, size) = (DURATION.captures(&ran.err), SIZE.captures(&ran.err));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if dur.is_none() && size.is_none() {
        return Err(Fail::new(format!("not a video ffmpeg can read: {name}")));
    }
    let n = |m: &regex::Captures, i: usize| m[i].parse::<f64>().unwrap_or(0.0);
    let duration = dur.map_or(0.0, |m| n(&m, 1) * 3600.0 + n(&m, 2) * 60.0 + n(&m, 3));
    Ok(json!({"title": name, "duration": duration, "width": size.as_ref().map(|m| n(m, 1) as i64),
        "height": size.as_ref().map(|m| n(m, 2) as i64), "audio": ran.err.contains("Audio:"), "at": wisply_memory::now()}))
}

/// The data that an earlier call has read. An empty page, as a blocked link left it before, does not count.
pub fn stored_meta(job: &Job, dir: &Path) -> Option<Value> {
    load(&dir.join("meta.json")).filter(|m| {
        let fresh = wisply_memory::now() - m["at"].as_f64().unwrap_or(0.0) <= STREAM_S;
        matches!(job.kind, Kind::File(_)) || fresh && !(m["title"].is_null() && m["duration"].is_null())
    })
}

pub fn meta_of(home: &Path, job: &Job, dir: &Path) -> Result<Value, Fail> {
    if let Some(meta) = stored_meta(job, dir) {
        return Ok(meta);
    }
    let meta = match &job.kind {
        Kind::Url(url) => probe_url(home, url, dir, if by_link(job) { LINK_WAIT } else { PROBE_WAIT })?,
        Kind::File(file) => probe_file(home, file)?,
    };
    save(&dir.join("meta.json"), &meta);
    Ok(meta)
}

fn page_subs(meta: &Value, lang: Option<&str>) -> Option<Heard> {
    let tracks = meta["subs"].as_object()?;
    let keys: Vec<String> = tracks.keys().cloned().collect();
    for key in sub_order(&keys, lang, meta["language"].as_str()) {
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

fn heard_json(h: &Heard) -> Value {
    json!([h.segs, h.lang, h.engine])
}

fn heard_from(v: &Value) -> Option<Heard> {
    let segs: Vec<Seg> = serde_json::from_value(v[0].clone()).ok()?;
    Some(Heard { segs, lang: v[1].as_str().unwrap_or("?").into(), engine: v[2].as_str().unwrap_or("").into() })
}

/// A short clip whose voice comes only with the picture: one download serves the frames and the sound.
fn shared(meta: &Value) -> bool {
    meta["both"] == true && meta["duration"].as_f64().is_some_and(|d| d > 0.0 && d <= SHORT_S)
}

/// The words that an earlier call wrote down.
pub fn stored_words(dir: &Path) -> Option<Heard> {
    load(&dir.join(WORDS)).as_ref().and_then(heard_from)
}

/// The words that cost no speech model: written down by an earlier call, else the captions of the link.
pub fn words_of(home: &Path, job: &Job, meta: &Value, dir: &Path) -> Option<Heard> {
    if let Some(h) = stored_words(dir) {
        return Some(h);
    }
    let (Kind::Url(url), lang) = (&job.kind, job.lang.as_deref()) else { return None };
    let found = page_subs(meta, lang).or_else(|| {
        let none = meta["tracks"] == false;
        if none { None } else { listen::captions(home, url, lang, dir).ok().flatten() }
    })?;
    save(&dir.join(WORDS), &heard_json(&found));
    Some(found)
}

pub fn speech(home: &Path, job: &Job, meta: &Value, dir: &Path, lo: f64, hi: Option<f64>) -> Result<Heard, Fail> {
    let zoomed = job.lo.is_some() || job.hi.is_some();
    let whole = dir.join(WORDS);
    if let Some(h) = words_of(home, job, meta, dir) {
        return Ok(h);
    }
    let lang = job.lang.as_deref();
    if matches!(job.kind, Kind::File(_)) && meta["audio"] == false {
        return Ok(Heard { segs: Vec::new(), lang: "?".into(), engine: "no sound track".into() });
    }
    let tag = format!("{}-{}", lo as i64, hi.unwrap_or(0.0) as i64);
    let part = dir.join(format!("speech-{tag}.json"));
    if zoomed && let Some(h) = load(&part).as_ref().and_then(heard_from) {
        return Ok(h);
    }
    let tmp = dir.join(if zoomed { format!("a-{tag}") } else { "a-all".into() });
    let _ = fs::create_dir_all(&tmp);
    let cut = zoomed && tools::ffmpeg(home).is_some();
    let (a, b) = if cut { (Some(lo), hi) } else { (None, None) };
    let (path, offset) = match &job.kind {
        Kind::File(file) => (listen::shrink(home, file, &tmp), 0.0),
        Kind::Url(_) if shared(meta) => {
            let video = PathBuf::from(media_of(home, job, meta, dir, false)?.0);
            let path = listen::shrink_part(home, &video, &tmp, a, b);
            if path == video && probe_file(home, &video).is_ok_and(|m| m["audio"] == false) {
                return Ok(Heard { segs: Vec::new(), lang: "?".into(), engine: "no sound track".into() });
            }
            let offset = if cut && path != video { lo } else { 0.0 };
            (path, offset)
        }
        Kind::Url(url) => {
            let got = listen::fetch_audio(home, url, dir, &tmp, a, b)?;
            (listen::shrink(home, &got, &tmp), if cut { lo } else { 0.0 })
        }
    };
    let mut h = listen::transcribe(home, &path, lang, job.local_audio)?;
    h.segs.iter_mut().for_each(|s| s.0 += offset);
    if !h.engine.contains("incomplete") {
        save(if zoomed && matches!(job.kind, Kind::Url(_)) { &part } else { &whole }, &heard_json(&h));
    }
    Ok(h)
}

pub fn live_capture(home: &Path, job: &Job, dir: &Path) -> Result<(Vec<Tile>, Result<Heard, Fail>), Fail> {
    let Kind::Url(url) = &job.kind else { return Err(Fail::new("a live stream needs a link")) };
    let args = ["-g", "-f", "best[height<=480]/best", "--no-playlist", "--no-warnings"].map(String::from);
    let ran = tools::run_on(home, dir, url, &args, PROBE_WAIT)?;
    let manifest = ran
        .out
        .lines()
        .find(|l| l.starts_with("http"))
        .map(String::from)
        .ok_or_else(|| Fail::new(format!("no stream address for the live stream: {}", ran.why())))?;
    let ffmpeg = tools::need_ffmpeg(home)?;
    let shot = dir.join("live.jpg");
    let scale = format!("scale={READ_WIDTH}:-2");
    let args: Vec<String> = ["-y", "-loglevel", "error", "-nostdin", "-i", manifest.as_str(), "-frames:v", "1", "-vf"]
        .into_iter()
        .chain([scale.as_str(), shot.display().to_string().as_str()])
        .map(String::from)
        .collect();
    tools::run(&ffmpeg, &args, FRAME_WAIT)?;
    let img = image::open(&shot).map_err(|e| Fail::new(format!("no picture from the live stream ({e})")))?;
    let audio = dir.join("live.ogg");
    let secs = LIVE_S.to_string();
    let args: Vec<String> = [
        "-y",
        "-loglevel",
        "error",
        "-nostdin",
        "-i",
        manifest.as_str(),
        "-t",
        secs.as_str(),
        "-vn",
        "-ac",
        "1",
        "-ar",
        "16000",
        "-c:a",
        "libopus",
        "-b:a",
        "24k",
        audio.display().to_string().as_str(),
    ]
    .map(String::from)
    .to_vec();
    tools::run(&ffmpeg, &args, Duration::from_secs(LIVE_S + 90))?;
    let heard = listen::transcribe(home, &audio, job.lang.as_deref(), job.local_audio);
    Ok((vec![(0.0, img.to_rgb8())], heard))
}

pub fn spread(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    let span = (hi - lo).max(0.1);
    (0..n).map(|i| lo + span * (i as f64 + 0.5) / n as f64).collect()
}

/// One picture sheet of the site, from the folder or the net.
fn board_sheet(url: &str, path: &Path) -> Option<RgbImage> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(_) => {
            let raw = tools::fetch(url).ok()?;
            let _ = wisply_core::save(path, &raw);
            raw
        }
    };
    let img = image::load_from_memory(&raw).ok();
    if img.is_none() {
        let _ = fs::remove_file(path);
    }
    img.map(|i| i.to_rgb8())
}

fn board_sheets(frags: &[(String, f64)], wanted: &[usize], dir: &Path) -> HashMap<usize, RgbImage> {
    let mut out = HashMap::new();
    for group in wanted.chunks(LOADERS) {
        thread::scope(|s| {
            let one = |i: usize| Some((i, board_sheet(&frags[i].0, &dir.join(format!("sb-{i}.jpg")))?));
            let runs: Vec<_> = group.iter().map(|&i| s.spawn(move || one(i))).collect();
            out.extend(runs.into_iter().filter_map(|r| r.join().ok().flatten()));
        });
    }
    out
}

fn board_tiles(board: &Value, times: &[f64], dir: &Path) -> Vec<Tile> {
    let frags: Vec<(String, f64)> = serde_json::from_value(board["frags"].clone()).unwrap_or_default();
    let (rows, cols) =
        (board["rows"].as_u64().unwrap_or(1).max(1) as u32, board["cols"].as_u64().unwrap_or(1).max(1) as u32);
    let mut starts = Vec::with_capacity(frags.len());
    let mut t = 0.0;
    for (_, d) in &frags {
        starts.push(t);
        t += d;
    }
    let place = |at: f64| starts.iter().rposition(|s| *s <= at).unwrap_or(0);
    let mut wanted: Vec<usize> = times.iter().map(|at| place(*at)).filter(|i| *i < frags.len()).collect();
    wanted.sort_unstable();
    wanted.dedup();
    let sheets = board_sheets(&frags, &wanted, dir);
    let mut tiles = Vec::new();
    for at in times {
        let i = place(*at);
        let Some(img) = sheets.get(&i) else { continue };
        let len = frags[i].1;
        let (w, h) = (img.width() / cols, img.height() / rows);
        let per = board["fps"].as_f64().filter(|f| *f > 0.0).map_or(len / f64::from(rows * cols), |f| 1.0 / f);
        let have = if per > 0.0 { ((len / per).round() as u32).clamp(1, rows * cols) } else { rows * cols };
        let j = if per > 0.0 { (((at - starts[i]) / per) as u32).min(have - 1) } else { 0 };
        let (r, c) = (j / cols, j % cols);
        tiles.push((*at, image::imageops::crop_imm(img, c * w, r * h, w, h).to_image()));
    }
    tiles
}

fn media_of(home: &Path, job: &Job, meta: &Value, dir: &Path, stream: bool) -> Result<(String, Option<String>), Fail> {
    let url = match &job.kind {
        Kind::File(file) => return Ok((file.display().to_string(), None)),
        Kind::Url(url) => url,
    };
    let dur = meta["duration"].as_f64().unwrap_or(0.0);
    let live = meta["stream"]
        .as_array()
        .filter(|s| s.len() == 2)
        .map(|s| (s[0].as_str().unwrap_or("").to_string(), s[1].as_str().map(String::from)));
    if stream
        && dur > SHORT_S
        && let Some(live) = live.clone()
    {
        return Ok(live);
    }
    if dur <= DOWNLOAD_MAX_S {
        // the frames and the sound may ask for the same file at the same moment
        let gate = fs::File::create(dir.join("load.lock"));
        let _ = gate.as_ref().map(fs::File::lock);
        if let Some(have) = listen::first_file(dir, "video.") {
            return Ok((have.display().to_string(), None));
        }
        let out = dir.join("video.%(ext)s").display().to_string();
        let mut args: Vec<String> =
            ["-f", VIDEO_FORMAT, "--no-playlist", "--quiet", "--no-warnings", "-o", out.as_str()]
                .map(String::from)
                .to_vec();
        if let Some(ff) = tools::ffmpeg(home) {
            args.extend(["--ffmpeg-location".into(), ff.display().to_string()]);
        }
        let ran = tools::run_on(home, dir, url, &args, VIDEO_WAIT)?;
        return listen::first_file(dir, "video.")
            .map(|p| (p.display().to_string(), None))
            .ok_or_else(|| Fail::new(format!("could not download the video: {}", ran.why())));
    }
    live.ok_or_else(|| Fail::hint("no video stream to take frames from", TRY_PAGE))
}

pub fn download(home: &Path, job: &Job, meta: &Value, dir: &Path) -> Result<PathBuf, Fail> {
    let (path, _) = media_of(home, job, meta, dir, false)?;
    let path = PathBuf::from(path);
    if !path.is_file() {
        return Err(Fail::hint(
            "the video is too long to download",
            "wisply watch <url> --from 1:00 --to 5:00 --frames",
        ));
    }
    Ok(path)
}

fn frame_path(dir: &Path, at: f64) -> PathBuf {
    dir.join(format!("f-{}-{READ_WIDTH}.jpg", (at * 1000.0) as i64))
}

/// One ffmpeg call for one frame at each time. `heads` belong to a stream; `pieces` asks for it bit by bit.
fn grab_args(src: &str, heads: Option<&str>, pieces: bool, times: &[f64], dir: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-y", "-loglevel", "error", "-nostdin"].map(String::from).to_vec();
    for at in times {
        args.extend(["-threads".into(), FFMPEG_THREADS.into()]);
        args.extend(["-an".into(), "-sn".into(), "-ss".into(), format!("{at:.3}")]);
        if let Some(h) = heads.filter(|h| !h.is_empty()) {
            args.extend(["-headers".into(), h.to_string()]);
        }
        if pieces {
            args.extend([tools::PIECES.into(), tools::PIECE_BYTES.into()]);
        }
        args.extend(["-i".into(), src.to_string()]);
    }
    let scale = format!("scale={READ_WIDTH}:-2");
    for (i, at) in times.iter().enumerate() {
        args.extend(["-map".into(), format!("{i}:v:0"), "-frames:v".into(), "1".into(), "-vf".into(), scale.clone()]);
        args.extend(["-q:v".into(), "4".into(), frame_path(dir, *at).display().to_string()]);
    }
    args
}

fn grab_batch(exe: &Path, src: &str, heads: Option<&str>, times: &[f64], dir: &Path) {
    let missing: Vec<f64> = times.iter().copied().filter(|at| !frame_path(dir, *at).is_file()).collect();
    if missing.is_empty() {
        return;
    }
    let args = grab_args(src, heads, heads.is_some() && tools::bounded(exe), &missing, dir);
    let late = tools::run(exe, &args, if heads.is_some() { STREAM_WAIT } else { FRAME_WAIT }).is_err();
    let lost: Vec<f64> = missing.iter().copied().filter(|at| !frame_path(dir, *at).is_file()).collect();
    if late || lost.len() < missing.len() || missing.len() == 1 {
        return;
    }
    for at in lost {
        grab_batch(exe, src, heads, &[at], dir);
    }
}

fn grab(home: &Path, src: &str, heads: Option<&str>, times: &[f64], dir: &Path) -> Result<Vec<Tile>, Fail> {
    let exe = tools::need_ffmpeg(home)?;
    let exe = &exe;
    let per = times.len().div_ceil(GRABBERS).clamp(1, BATCH);
    for group in times.chunks(per * GRABBERS) {
        thread::scope(|s| {
            for part in group.chunks(per) {
                s.spawn(move || grab_batch(exe, src, heads, part, dir));
            }
        });
    }
    let mut got: Vec<Tile> = Vec::new();
    for at in times {
        if let Ok(img) = image::open(frame_path(dir, *at)) {
            got.push((*at, img.to_rgb8()));
        }
    }
    Ok(got)
}

fn pick(tiles: Vec<Tile>, n: usize) -> Vec<Tile> {
    if tiles.len() <= 1 {
        return tiles;
    }
    let thumbs: Vec<Vec<u8>> = tiles.iter().map(|(_, img)| fine(&DynamicImage::ImageRgb8(img.clone()))).collect();
    let keep = distinct_moved(&thumbs, n, MIN_MOVED);
    tiles.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, t)| t).collect()
}

fn frames_at(home: &Path, job: &Job, meta: &Value, dir: &Path, times: &[f64]) -> Result<Vec<Tile>, Fail> {
    let (mut src, mut heads) = media_of(home, job, meta, dir, true)?;
    let short = meta["duration"].as_f64().is_some_and(|d| d <= DOWNLOAD_MAX_S);
    if short && heads.is_some() && src.contains(SLOWED) && !tools::bounded(&tools::need_ffmpeg(home)?) {
        (src, heads) = media_of(home, job, meta, dir, false)?;
    }
    let mut got = grab(home, &src, heads.as_deref(), times, dir)?;
    if got.is_empty() && heads.is_some() && short {
        let (src, heads) = media_of(home, job, meta, dir, false)?;
        got = grab(home, &src, heads.as_deref(), times, dir)?;
    }
    if got.is_empty() {
        return Err(Fail::hint("ffmpeg got no frames from the video", TRY_PAGE));
    }
    Ok(got)
}

pub fn pictures(home: &Path, job: &Job, meta: &Value, dir: &Path, lo: f64, hi: Option<f64>) -> Result<Seen, Fail> {
    if !job.at.is_empty() {
        return real_or_board(meta, dir, &job.at, "at", frames_at(home, job, meta, dir, &job.at));
    }
    let end = hi.or(meta["duration"].as_f64()).filter(|e| *e > 0.0);
    let Some(end) = end else {
        return Err(Fail::hint("the video has no known length (a live stream?)", "wisply watch <url> --at 0:10,0:20"));
    };
    let zoomed = job.lo.is_some() || job.hi.is_some();
    let count = job.count.unwrap_or(if end - lo <= CLIP_S && !zoomed { CLIP_PICTURES } else { PICTURES });
    if meta["board"].is_object() && !zoomed && !job.text {
        let tiles = board_tiles(&meta["board"], &spread(lo, end, count * 3), dir);
        if !tiles.is_empty() {
            return Ok(Seen { tiles: pick(tiles, count), readable: false, how: "storyboard", note: None });
        }
    }
    let times = spread(lo, end, count * if zoomed { 1 } else { 2 });
    let got = frames_at(home, job, meta, dir, &times).map(|tiles| pick(tiles, count));
    real_or_board(meta, dir, &times, "video", got)
}

/// The frames of the video, or the preview images of the site for the same times when the frames cannot be had.
fn real_or_board(
    meta: &Value,
    dir: &Path,
    times: &[f64],
    how: &'static str,
    got: Result<Vec<Tile>, Fail>,
) -> Result<Seen, Fail> {
    let why = match got {
        Ok(tiles) => return Ok(Seen { tiles, readable: true, how, note: None }),
        Err(why) => why,
    };
    let tiles = if meta["board"].is_object() { board_tiles(&meta["board"], times, dir) } else { Vec::new() };
    if tiles.is_empty() {
        return Err(why);
    }
    let note = Some(format!("small preview images instead of the real frames: {}", why.msg));
    Ok(Seen { tiles, readable: false, how: "previews", note })
}

/// True when a line of screen text says something that no line before it has said. `lean` compares word by word, so
/// that captions burned into the picture do not come once for each frame.
#[cfg_attr(not(windows), allow(dead_code))]
fn says_more(line: &str, seen: &mut HashSet<String>, lean: bool) -> bool {
    let line = line.to_lowercase();
    if line.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return false;
    }
    if !lean {
        return seen.insert(line.chars().filter(|c| c.is_alphanumeric()).collect());
    }
    let words = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    // every word is noted, not only the first new one
    words.filter(|w| seen.insert(w.to_string())).count() > 0
}

#[cfg(windows)]
pub fn read_text(tiles: &[Tile], lean: bool) -> Vec<String> {
    let mut read: Vec<Option<Vec<String>>> = Vec::with_capacity(tiles.len());
    for chunk in tiles.chunks(READERS) {
        thread::scope(|s| {
            let jobs: Vec<_> =
                chunk.iter().map(|(_, img)| s.spawn(move || super::super::desk::ocr_lines(img).ok())).collect();
            read.extend(jobs.into_iter().map(|j| j.join().ok().flatten()));
        });
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for ((at, _), lines) in tiles.iter().zip(read) {
        let Some(lines) = lines else { break };
        let new: Vec<String> = lines
            .into_iter()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| says_more(line, &mut seen, lean))
            .collect();
        if !new.is_empty() {
            rows.push(format!("{} {}", tools::clock(*at), new.join(" | ")));
        }
    }
    rows
}

#[cfg(not(windows))]
pub fn read_text(_: &[Tile], _: bool) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtitles_rank_like_2x_and_frames_spread_evenly() {
        let tracks: Vec<String> = ["en~auto", "de", "fr", "en-orig~auto", "en-US"].map(String::from).to_vec();
        assert_eq!(sub_order(&tracks, None, Some("en")), vec!["en-US", "de", "fr", "en-orig~auto", "en~auto"]);
        assert_eq!(sub_order(&tracks, Some("fr"), None)[0], "fr");
        assert_eq!(spread(0.0, 10.0, 2), vec![2.5, 7.5]);
        let info = json!({"formats": [
            {"format_note": "storyboard", "fragments": [{"path": "a.jpg", "duration": 10.0}], "columns": 5, "rows": 5, "width": 80, "fragment_base_url": "https://x/"},
            {"vcodec": "avc1", "protocol": "https", "height": 480, "url": "u480", "http_headers": {"A": "b"}},
            {"vcodec": "avc1", "protocol": "https", "height": 1080, "url": "u1080"}
        ], "subtitles": {"de": [{"ext": "vtt", "url": "s"}]}, "automatic_captions": {"ja": [{"ext": "vtt", "url": "j"}]}});
        assert_eq!(board_of(&info)["frags"], json!([["https://x/a.jpg", 10.0]]));
        assert_eq!(stream_of(&info), json!(["u480", "A: b\r\n"]));
        assert_eq!(subs_of(&info), json!({"de": "s"}));
    }

    #[test]
    fn screen_text_comes_once() {
        let kept = |lean: bool| {
            let mut seen = HashSet::new();
            let lines = [
                "Stone Sword 5 coins",
                "stone sword",
                "Sword: Stone",
                "Stone Sword 7 coins",
                "ok",
                "Stone Sword 5 coins",
            ];
            lines.into_iter().filter(|l| says_more(l, &mut seen, lean)).collect::<Vec<_>>()
        };
        assert_eq!(kept(true), vec!["Stone Sword 5 coins", "Stone Sword 7 coins"]);
        assert_eq!(kept(false), vec!["Stone Sword 5 coins", "stone sword", "Sword: Stone", "Stone Sword 7 coins"]);
    }

    #[test]
    fn preview_images_stand_in_for_frames_that_do_not_come() {
        let dir = std::env::temp_dir().join(format!("wisply-board-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..2u8 {
            let img = RgbImage::from_fn(40, 20, |x, _| image::Rgb([if x < 20 { 10 } else { 200 }, i, 0]));
            image::DynamicImage::ImageRgb8(img)
                .save_with_format(dir.join(format!("sb-{i}.jpg")), image::ImageFormat::Png)
                .unwrap();
        }
        let board = json!({"rows": 1, "cols": 2, "fps": 0.1, "frags": [["x:", 20.0], ["x:", 20.0]]});
        let meta = json!({"board": board});
        let held = || Err(Fail::new("ffmpeg is held back"));
        let seen = real_or_board(&meta, &dir, &[2.0, 12.0, 35.0], "at", held()).ok().unwrap();
        let red: Vec<u8> = seen.tiles.iter().map(|(_, t)| t.get_pixel(5, 5)[0]).collect();
        let sheet: Vec<u8> = seen.tiles.iter().map(|(_, t)| t.get_pixel(5, 5)[1]).collect();
        assert_eq!((red, sheet), (vec![10, 200, 200], vec![0, 0, 1]));
        assert!(!seen.readable && seen.note.is_some_and(|n| n.ends_with("ffmpeg is held back")));
        assert!(real_or_board(&json!({}), &dir, &[2.0], "at", held()).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stream_is_asked_for_in_pieces_and_a_file_is_not() {
        let dir = Path::new("frames");
        let stream = grab_args("https://v/x", Some("A: b\r\n"), true, &[1.0, 2.5], dir);
        let at = |args: &[String], word: &str| args.iter().filter(|a| *a == word).count();
        assert_eq!((at(&stream, tools::PIECES), at(&stream, "-i"), at(&stream, "-frames:v")), (2, 2, 2));
        let first = stream.iter().position(|a| a == tools::PIECES).unwrap();
        assert!(first < stream.iter().position(|a| a == "-i").unwrap(), "{stream:?}");
        let file = grab_args("clip.mp4", None, false, &[1.0], dir);
        assert_eq!((at(&file, tools::PIECES), at(&file, "-headers"), at(&file, "-i")), (0, 0, 1));
        assert!(!tools::bounded(Path::new("no-such-ffmpeg")));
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
        assert!(shared(&json!({"both": true, "duration": 38})));
        for not in [json!({"both": true, "duration": 181}), json!({"both": true}), json!({"duration": 38})] {
            assert!(!shared(&not), "{not}");
        }
    }
}
