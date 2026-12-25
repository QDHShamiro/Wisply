use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{Value, json};
use wisply_core::Fail;

use super::super::STOPPED;
use super::super::config;
use super::super::hosts::{Called, Host};
use super::super::memory::chat::api_key;
use super::gemini::{self, Answer};
use super::tools::{self, Seg, lines_of};

const CLOUDS: [(&str, &str, &str, &str); 2] = [
    ("GROQ_API_KEY", "https://api.groq.com/openai/v1/audio/transcriptions", "whisper-large-v3-turbo", "groq"),
    ("OPENAI_API_KEY", "https://api.openai.com/v1/audio/transcriptions", "whisper-1", "openai"),
];
/// The voice: a sound track of its own, else the video. A track that is just called "audio" (TikTok) is only the
/// song under the clip, so it comes last.
const SOUND_FORMAT: &str = "ba[format_id!=audio]/b[width<=720]/b/ba";
const CAPTION_WAIT: Duration = Duration::from_secs(120);
const AUDIO_WAIT: Duration = Duration::from_secs(240);
const CHUNK_S: f64 = 60.0;
const GEMINI_PART_S: f64 = 120.0;
const PARTS_AT_ONCE: usize = 8;
const ASK_TRANSCRIBE: &str = "Transcribe this audio word for word in its original language. One line per sentence or phrase, each line starting with its time as m:ss. No other text. If nothing is spoken, write only: (no speech)";
const MIN_PART_BYTES: u64 = 64_000;
const SHRINK_WAIT: Duration = Duration::from_secs(300);
const ASR_WAIT: Duration = Duration::from_secs(600);
pub const MAX_LIVE_S: f64 = 600.0;
const LIVE_SPARE_S: f64 = 45.0;
const LIVE_DEFAULT_S: f64 = 60.0;
const LIVE_MIN_S: f64 = 5.0;
const EMPTY_BYTES: usize = 1000;
const NO_SPEECH: &str = "(no speech: only music or silence; on-screen text: wisply frames)";
pub(super) const NO_ASR: &str = "wisply listen <link|file> --local (on this PC, no key; once: wisply local get --only asr, default: wisply config audio local), or set GROQ_API_KEY (free key: console.groq.com/keys) or wisply config whisper_api <LocalAI url>";
const ASK_AUDIO: &str = "Answer the question about this audio. Quote what is said, with times as minutes:seconds (for example 2:41) where it helps. Plain text, complete but compact.\nQuestion: ";
const ASK_TEXT: &str = "Answer the question about this transcript (lines start with m:ss). Plain text, complete but compact, cite times.\nQuestion: ";

static AGENT: LazyLock<ureq::Agent> =
    LazyLock::new(|| ureq::Agent::config_builder().http_status_as_error(false).build().into());
static SPLITS: AtomicUsize = AtomicUsize::new(0);

pub struct Live {
    pub host: Arc<Host>,
    pub tab: Option<String>,
    pub group: String,
    pub reference: Option<String>,
    pub duration: f64,
}

pub enum Src {
    File(PathBuf),
    Url(String),
    Page(Live),
}

pub struct Job {
    pub src: Src,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    pub lang: Option<String>,
    pub local: bool,
    pub live: bool,
    pub question: Option<String>,
}

pub struct Heard {
    pub segs: Vec<Seg>,
    pub lang: String,
    pub engine: String,
}

pub fn captions(home: &Path, url: &str, lang: Option<&str>, dir: &Path) -> Result<Option<Heard>, Fail> {
    let mut langs: Vec<String> = lang.map(|l| format!("{l}.*")).into_iter().collect();
    langs.extend(["de.*".to_string(), "en.*".to_string()]);
    let out = dir.join("sub").display().to_string();
    let joined = langs.join(",");
    let own_file = dir.join("sub-language.txt").display().to_string();
    let args = [
        "--skip-download",
        "--write-info-json",
        "--ignore-errors",
        "--print-to-file",
        "%(language)s",
        own_file.as_str(),
        "--write-subs",
        "--write-auto-subs",
        "--sub-langs",
        joined.as_str(),
        "--sub-format",
        "vtt",
        "--no-playlist",
        "--quiet",
        "--no-warnings",
        "-o",
        out.as_str(),
        url,
    ];
    tools::run_ytdlp(home, &args.map(String::from), CAPTION_WAIT)?;
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect::<Vec<PathBuf>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("sub"))
                && p.extension().is_some_and(|e| e == "vtt")
        })
        .collect();
    let own = fs::read_to_string(dir.join("sub-language.txt"))
        .ok()
        .and_then(|t| t.trim().split('-').next().map(str::to_lowercase))
        .filter(|l| !l.is_empty() && l != "na");
    let order: Vec<String> = lang
        .map(|l| format!(".{l}."))
        .into_iter()
        .chain(own.iter().flat_map(|l| [format!(".{l}-orig."), format!(".{l}."), format!(".{l}-")]))
        .chain(["-orig.", ".en.", ".de.", ".en-", ".de-"].map(String::from))
        .collect();
    let rank = |p: &PathBuf| {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        order.iter().position(|part| name.contains(part.as_str())).unwrap_or(99)
    };
    files.sort_by_key(|p| (rank(p), p.clone()));
    for file in files {
        let segs = tools::vtt_segments(&String::from_utf8_lossy(&fs::read(&file).unwrap_or_default()));
        if !segs.is_empty() {
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let got = name.split('.').nth(1).filter(|_| name.matches('.').count() >= 2).map(String::from);
            return Ok(Some(Heard {
                segs,
                lang: got.or(lang.map(String::from)).unwrap_or("?".into()),
                engine: "captions".into(),
            }));
        }
    }
    Ok(None)
}

/// Downloads the sound into `dir`; `page` is the folder in which the page may lie already.
pub fn fetch_audio(
    home: &Path,
    url: &str,
    page: &Path,
    dir: &Path,
    lo: Option<f64>,
    hi: Option<f64>,
) -> Result<PathBuf, Fail> {
    let out = dir.join("audio.%(ext)s").display().to_string();
    let mut args: Vec<String> = ["-f", SOUND_FORMAT, "--no-playlist", "--quiet", "--no-warnings", "-o", out.as_str()]
        .map(String::from)
        .to_vec();
    if (lo.is_some() || hi.is_some())
        && let Some(ffmpeg) = tools::ffmpeg(home)
    {
        let end = hi.map_or("inf".to_string(), |h| h.to_string());
        args.extend(["--download-sections".into(), format!("*{}-{end}", lo.unwrap_or(0.0))]);
        if super::watch::youtube(url).is_some() && tools::bounded(&ffmpeg) {
            let pieces = format!("ffmpeg_i:{} {}", tools::PIECES, tools::PIECE_BYTES);
            let quick = [args.as_slice(), &["--downloader-args".to_string(), pieces]].concat();
            let _ = tools::run_on(home, page, url, &quick, AUDIO_WAIT);
            if let Some(got) = first_file(dir, "audio.") {
                return Ok(got);
            }
        }
    }
    let ran = tools::run_on(home, page, url, &args, AUDIO_WAIT)?;
    first_file(dir, "audio.").ok_or_else(|| Fail::new(format!("could not download the audio: {}", ran.why())))
}

pub fn first_file(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            name.starts_with(prefix) && !name.ends_with(".part") && fs::metadata(p).is_ok_and(|m| m.len() > 0)
        })
        .collect();
    found.sort();
    found.into_iter().next()
}

pub fn shrink(home: &Path, path: &Path, dir: &Path) -> PathBuf {
    shrink_part(home, path, dir, None, None)
}

/// The sound of a file, or of a part of it, as a small track for the speech models; the file itself when that
/// fails.
pub fn shrink_part(home: &Path, path: &Path, dir: &Path, lo: Option<f64>, hi: Option<f64>) -> PathBuf {
    let Some(exe) = tools::ffmpeg(home) else { return path.to_path_buf() };
    let out = dir.join("speech.ogg");
    let from = lo.unwrap_or(0.0);
    let mut args: Vec<String> = ["-y", "-loglevel", "error"].map(String::from).to_vec();
    if from > 0.0 {
        args.extend(["-ss".into(), from.to_string()]);
    }
    if let Some(hi) = hi {
        args.extend(["-t".into(), (hi - from).max(0.1).to_string()]);
    }
    let sound = [
        "-i",
        path.display().to_string().as_str(),
        "-vn",
        "-ac",
        "1",
        "-ar",
        "16000",
        "-c:a",
        "libopus",
        "-b:a",
        "24k",
        out.display().to_string().as_str(),
    ]
    .map(String::from);
    args.extend(sound);
    let ok = tools::run(&exe, &args, SHRINK_WAIT).is_ok_and(|r| r.ok);
    if ok && fs::metadata(&out).is_ok_and(|m| m.len() > 0) { out } else { path.to_path_buf() }
}

pub fn multipart(fields: &[(&str, &str)], filename: &str, data: &[u8]) -> (Vec<u8>, String) {
    let boundary = format!("wisply{:x}{:x}", std::process::id(), wisply_memory::now().to_bits());
    let mut body = Vec::with_capacity(data.len() + 1024);
    for (k, v) in fields {
        body.extend(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes());
    }
    body.extend(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n")
            .as_bytes(),
    );
    body.extend(data);
    body.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
    (body, format!("multipart/form-data; boundary={boundary}"))
}

fn num(seg: &Value, key: &str) -> f64 {
    seg.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn spoken(seg: &Value) -> bool {
    let (none, logprob) = (num(seg, "no_speech_prob"), num(seg, "avg_logprob"));
    none < 0.6 && !(logprob < -1.0 && none > 0.3) && num(seg, "compression_ratio") < 2.4
}

pub fn read_segments(data: &Value, engine: &str, lang: Option<&str>) -> Heard {
    let raw: Vec<&Value> =
        data.get("segments").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let mut segs: Vec<Seg> = raw
        .iter()
        .filter(|s| spoken(s))
        .map(|s| (num(s, "start"), s.get("text").and_then(Value::as_str).unwrap_or("").to_string()))
        .collect();
    if raw.is_empty() {
        segs = vec![(0.0, data.get("text").and_then(Value::as_str).unwrap_or("").to_string())];
    }
    let unsure = raw.iter().filter(|s| !spoken(s) || num(s, "no_speech_prob") > 0.3).count();
    let note =
        if !raw.is_empty() && unsure * 2 >= raw.len() { ", mostly music: sung words may be misheard" } else { "" };
    let lang = data.get("language").and_then(Value::as_str).or(lang).unwrap_or("?").to_string();
    Heard { segs, lang, engine: format!("{engine}{note}") }
}

fn post_audio(
    url: &str,
    auth: Option<String>,
    model: &str,
    lang: Option<&str>,
    path: &Path,
) -> Result<Value, (u16, String)> {
    let mut fields = vec![("model", model), ("response_format", "verbose_json"), ("temperature", "0")];
    if let Some(lang) = lang {
        fields.push(("language", lang));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "audio".into());
    let raw = fs::read(path).map_err(|e| (0, e.to_string()))?;
    let (body, ctype) = multipart(&fields, &name, &raw);
    let mut req = AGENT.post(url).config().timeout_global(Some(ASR_WAIT)).build().header("Content-Type", ctype);
    if let Some(auth) = auth {
        req = req.header("Authorization", auth);
    }
    let mut resp = req.send(&body[..]).map_err(|e| (0, e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().with_config().limit(u64::MAX).read_to_string().unwrap_or_default();
    if status != 200 {
        return Err((status, tools::last_line(&text)));
    }
    serde_json::from_str(&text).map_err(|_| (status, "no JSON".into()))
}

pub fn whisper_service(home: &Path) -> (String, String) {
    let cfg = config::load(home);
    let base = config::text(&cfg, "whisper_api");
    let base = base.trim_end_matches('/');
    (base.strip_suffix("/v1").unwrap_or(base).to_string(), config::text(&cfg, "whisper_model"))
}

fn with_tried(mut f: Fail, tried: &[String]) -> Fail {
    if !tried.is_empty() {
        f.msg = format!("{} (tried before: {})", f.msg, tried.join(", "));
    }
    f
}

pub fn transcribe(home: &Path, path: &Path, lang: Option<&str>, local: bool) -> Result<Heard, Fail> {
    let mut tried = Vec::new();
    if !local {
        for (env, url, model, name) in CLOUDS {
            let Some(key) = api_key(env) else { continue };
            match post_audio(url, Some(format!("Bearer {key}")), model, lang, path) {
                Ok(data) => return Ok(read_segments(&data, &format!("{name} {model}"), lang)),
                Err((401, _)) => return Err(Fail::hint(format!("the {name} key was refused"), NO_ASR)),
                Err((413, _)) => {
                    return Err(Fail::hint(
                        format!("the audio is too big for {name}"),
                        "listen to a part with --from/--to",
                    ));
                }
                Err((status, why)) => {
                    tried.push(format!("{name} failed, {status}: {why}"));
                    break;
                }
            }
        }
    }
    if !local && let Ok(g) = gemini::gemini(home) {
        match gemini_transcript(&g, home, path) {
            Ok(heard) => return Ok(heard),
            Err(f) => tried.push(format!("Gemini failed, {}", f.msg)),
        }
    }
    local_transcript(home, path, lang).map_err(|f| with_tried(f, &tried))
}

fn local_transcript(home: &Path, path: &Path, lang: Option<&str>) -> Result<Heard, Fail> {
    let (mut base, model) = whisper_service(home);
    let mut busy = None;
    if base.is_empty() {
        let kind = crate::daemon::local::Kind::Asr;
        base = match crate::local::ensure(home, kind) {
            Ok(url) => {
                busy = Some(crate::local::busy(home, kind));
                url
            }
            Err(crate::daemon::local::Why::NotInstalled) => {
                return Err(Fail::hint("no speech-to-text service", NO_ASR));
            }
            Err(crate::daemon::local::Why::Gaming) => {
                return Err(Fail::hint(
                    "local speech-to-text is paused while a game runs",
                    "wisply config local_game allow (runs it during a game), or close the game",
                ));
            }
            Err(why) => return Err(Fail::hint(why.line(), NO_ASR)),
        };
    }
    let mut url = format!("{base}/v1/audio/transcriptions");
    let parts = busy.is_some().then(|| local_parts(home, path)).flatten();
    let files = parts.as_ref().map_or_else(|| vec![path.to_path_buf()], |p| p.files.clone());
    let kind = crate::daemon::local::Kind::Asr;
    let mut heard: Option<Heard> = None;
    let mut failure = None;
    for (i, file) in files.iter().enumerate() {
        if i > 0 && busy.is_some() {
            busy = Some(crate::local::busy(home, kind));
        }
        let mut posted = post_audio(&url, None, &model, lang, file);
        if matches!(posted, Err((0, _)))
            && busy.is_some()
            && let Ok(again) = crate::local::ensure(home, kind)
        {
            busy = Some(crate::local::busy(home, kind));
            url = format!("{again}/v1/audio/transcriptions");
            posted = post_audio(&url, None, &model, lang, file);
        }
        match posted {
            Ok(data) => {
                let got = read_segments(&data, &format!("{model} at {base}"), lang);
                let shift = i as f64 * CHUNK_S;
                match heard.as_mut() {
                    None => {
                        heard = Some(Heard {
                            segs: got.segs.into_iter().map(|(t, x)| (t + shift, x)).collect(),
                            lang: got.lang,
                            engine: got.engine,
                        })
                    }
                    Some(all) => all.segs.extend(got.segs.into_iter().map(|(t, x)| (t + shift, x))),
                }
            }
            Err((status, why)) => {
                failure = Some(format!(
                    "speech-to-text at {base} failed ({status}: {why}) in part {} of {}",
                    i + 1,
                    files.len()
                ));
                break;
            }
        }
    }
    drop(busy);
    if let Some(p) = parts {
        let _ = fs::remove_dir_all(p.dir);
    }
    match (heard, failure) {
        (Some(mut h), Some(why)) => {
            h.engine = format!("{}, incomplete: {why}", h.engine);
            Ok(h)
        }
        (Some(h), None) => Ok(h),
        (None, Some(why)) => Err(Fail::new(why)),
        (None, None) => Err(Fail::new("speech-to-text got no audio")),
    }
}

struct Parts {
    dir: PathBuf,
    files: Vec<PathBuf>,
}

fn split_audio(home: &Path, path: &Path, seconds: f64, codec: &[&str], ext: &str) -> Option<Parts> {
    let exe = tools::ffmpeg(home)?;
    // one folder for each call: two videos at once would delete each other's parts
    let nth = SPLITS.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("wisply-asr-{}-{nth}-{ext}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).ok()?;
    let pattern = dir.join(format!("part%04d.{ext}")).display().to_string();
    let every = seconds.to_string();
    let mut args: Vec<String> =
        ["-y", "-loglevel", "error", "-i", path.display().to_string().as_str(), "-vn", "-ac", "1", "-ar", "16000"]
            .map(String::from)
            .to_vec();
    args.extend(codec.iter().map(|c| c.to_string()));
    args.extend(["-f", "segment", "-segment_time", every.as_str(), pattern.as_str()].map(String::from));
    let ok = tools::run(&exe, &args, SHRINK_WAIT).is_ok_and(|r| r.ok);
    let mut files: Vec<PathBuf> = fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).collect();
    files.sort();
    drop_scraps(&mut files, MIN_PART_BYTES / 4);
    if ok && !files.is_empty() { Some(Parts { dir, files }) } else { None }
}

/// The short rest at the end of a long recording holds no words. A short recording of its own does: "yes" takes a second.
fn worth_hearing(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let long = |f: &PathBuf| fs::metadata(f).is_ok_and(|m| m.len() > MIN_PART_BYTES);
    files.into_iter().enumerate().filter(|(i, f)| *i == 0 || long(f)).map(|(_, f)| f).collect()
}

fn local_parts(home: &Path, path: &Path) -> Option<Parts> {
    let mut parts = split_audio(home, path, CHUNK_S, &["-c:a", "pcm_s16le"], "wav")?;
    parts.files = worth_hearing(parts.files);
    (!parts.files.is_empty()).then_some(parts)
}

fn drop_scraps(files: &mut Vec<PathBuf>, min: u64) {
    let mut first = true;
    files.retain(|f| std::mem::take(&mut first) || fs::metadata(f).is_ok_and(|m| m.len() > min));
}

static INLINE_STAMP: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"\b\d{1,2}:\d{2}(?::\d{2})?\s*").unwrap_or_else(|_| unreachable!()));

fn timed_lines(text: &str, shift: f64) -> Vec<Seg> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('[');
        let Some((stamp, said)) = line.split_once(char::is_whitespace) else { continue };
        let nums: Vec<f64> = stamp.trim_end_matches([']', ':']).split(':').filter_map(|n| n.parse().ok()).collect();
        let secs = match nums.as_slice() {
            [m, s] => m * 60.0 + s,
            [h, m, s] => h * 3600.0 + m * 60.0 + s,
            _ => continue,
        };
        let said = INLINE_STAMP.replace_all(said, "");
        let said = said.trim();
        if !said.is_empty() && !said.eq_ignore_ascii_case("(no speech)") {
            out.push((secs + shift, said.to_string()));
        }
    }
    out
}

fn gemini_transcript(g: &gemini::Gemini, home: &Path, path: &Path) -> Result<Heard, Fail> {
    let parts = split_audio(home, path, GEMINI_PART_S, &["-c:a", "libopus", "-b:a", "24k"], "ogg")
        .ok_or_else(|| Fail::new("could not cut the audio"))?;
    let mut segs: Vec<Seg> = Vec::new();
    let mut failure = None;
    let mut model = g.model.clone();
    let mut said: Vec<Result<Answer, Fail>> = Vec::new();
    for (nth, group) in parts.files.chunks(PARTS_AT_ONCE).enumerate() {
        if said.iter().any(Result::is_err) {
            break;
        }
        let (g, dir) = (&g, &parts.dir);
        thread::scope(|s| {
            let ask = |i: usize, file: &Path| {
                let part = g.file_part(file, "audio/ogg", &dir.join(format!("gemini-{i}.json")))?;
                g.ask(home, vec![part, json!({"text": ASK_TRANSCRIBE})], false)
            };
            let first = nth * PARTS_AT_ONCE;
            let runs: Vec<_> =
                group.iter().enumerate().map(|(i, file)| s.spawn(move || ask(first + i, file))).collect();
            said.extend(runs.into_iter().map(|r| r.join().unwrap_or_else(|_| Err(Fail::new("worker stopped")))));
        });
    }
    for (i, asked) in said.into_iter().enumerate() {
        match asked {
            Ok(a) => {
                model = a.model;
                let shift = i as f64 * GEMINI_PART_S;
                let lines = timed_lines(&a.text, shift);
                if lines.is_empty() && !a.text.to_lowercase().contains("no speech") {
                    segs.push((shift, a.text.trim().to_string()));
                } else {
                    segs.extend(lines);
                }
            }
            Err(f) => {
                failure =
                    Some(format!("part {} of {}: {}", i + 1, parts.files.len(), f.text().trim_start_matches("err: ")));
                break;
            }
        }
    }
    let _ = fs::remove_dir_all(&parts.dir);
    if let Some(why) = failure {
        return Err(Fail::new(why));
    }
    if segs.is_empty() {
        return Err(Fail::new("Gemini heard no speech"));
    }
    let engine = format!("Gemini {model}, fast: a few words may be skipped, --local for every word");
    Ok(Heard { segs, lang: "?".into(), engine })
}

fn capture(live: &Live, ms: f64, lo: Option<f64>, dir: &Path) -> Result<(PathBuf, f64, bool), Fail> {
    let args = json!({"ref": live.reference, "op": "record", "ms": ms as i64, "from": lo});
    let wait = Duration::from_secs_f64(ms / 1000.0 + LIVE_SPARE_S);
    let msg = match live.host.call("media-audio", args, live.tab.as_deref(), wait, Some(live.group.as_str())) {
        Ok(msg) => msg,
        Err(Called::Timeout) => return Err(Fail::new("recording timed out")),
        Err(Called::Aborted) => return Err(Fail::uncounted(STOPPED)),
    };
    if msg.get("ok").and_then(Value::as_bool) == Some(false) || msg.get("error").is_some_and(|e| !e.is_null()) {
        let why = msg.get("error").and_then(Value::as_str).unwrap_or("recording failed");
        return Err(Fail::new(why.to_string()));
    }
    let raw = base64::engine::general_purpose::STANDARD
        .decode(msg.get("audio").and_then(Value::as_str).unwrap_or(""))
        .unwrap_or_default();
    if raw.len() < EMPTY_BYTES {
        return Err(Fail::hint(
            "the recording is empty (the video did not play)",
            "click play once in the browser, then listen again",
        ));
    }
    let path = dir.join("live.webm");
    fs::write(&path, raw).map_err(|e| Fail::new(format!("cannot save the recording ({e})")))?;
    let start = msg.get("start").and_then(Value::as_f64).unwrap_or(0.0);
    Ok((path, start, msg.get("blocked").and_then(Value::as_bool).unwrap_or(false)))
}

fn answered(a: &Answer, took: f64) -> String {
    format!("answer (Gemini {}, {} tokens, call {} today, {took:.1} s):\n{}", a.model, a.tokens, a.calls, a.text)
}

pub fn ask_text(home: &Path, question: &str, lines: &[String], took: Instant) -> Result<String, Fail> {
    let g = gemini::gemini(home)?;
    let prompt = format!("{ASK_TEXT}{}\n\n{}", wisply_memory::scrub(question), lines.join("\n"));
    let a = g.ask(home, vec![json!({"text": prompt})], false)?;
    Ok(answered(&a, took.elapsed().as_secs_f64()))
}

pub fn run(home: &Path, job: &Job, dir: &Path) -> Result<String, Fail> {
    let t0 = Instant::now();
    let (lo, hi, lang) = (job.lo, job.hi, job.lang.as_deref());
    let (path, offset, note) = match &job.src {
        Src::File(file) => (shrink(home, file, dir), 0.0, String::new()),
        Src::Url(url) => {
            if let Ok(Some(heard)) = captions(home, url, lang, dir) {
                let lines = lines_of(&heard.segs, 0.0, lo, hi);
                if let Some(q) = &job.question {
                    return ask_text(home, q, &lines, t0);
                }
                let took = t0.elapsed().as_secs_f64();
                return Ok(format!("transcript ({}, captions, {took:.1} s):\n{}", heard.lang, lines.join("\n")));
            }
            let path = fetch_audio(home, url, dir, dir, lo, hi)?;
            (shrink(home, &path, dir), lo.unwrap_or(0.0), String::new())
        }
        Src::Page(live) => {
            let span = match (hi, live.duration) {
                (Some(hi), _) => hi - lo.unwrap_or(0.0),
                (None, d) if d > 0.0 => (d - lo.unwrap_or(0.0)).max(LIVE_MIN_S),
                _ => LIVE_DEFAULT_S,
            };
            let (path, start, blocked) = capture(live, span.min(MAX_LIVE_S) * 1000.0, lo, dir)?;
            let note = if blocked { "recorded live, the page kept it muted" } else { "recorded live" };
            (shrink(home, &path, dir), start, note.to_string())
        }
    };
    let note = if note.is_empty() { String::new() } else { format!(", {note}") };
    if let Some(q) = &job.question {
        let g = gemini::gemini(home)?;
        let part = g.file_part(&path, "audio/ogg", &dir.join("gemini-file.json"))?;
        let mut a =
            g.ask(home, vec![part, json!({"text": format!("{ASK_AUDIO}{}", wisply_memory::scrub(q))})], false)?;
        a.text = tools::moved(&a.text, offset); // the model hears a file that begins with the part
        return Ok(answered(&a, t0.elapsed().as_secs_f64()));
    }
    let heard = transcribe(home, &path, lang, job.local)?;
    let lines = lines_of(&heard.segs, offset, None, None);
    let text = if lines.is_empty() { NO_SPEECH.to_string() } else { lines.join("\n") };
    let took = t0.elapsed().as_secs_f64();
    Ok(format!("transcript ({}, {}{note}, {took:.1} s):\n{text}", heard.lang, heard.engine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_error_names_what_was_tried_before() {
        let f = || Fail::hint("no speech-to-text service", NO_ASR);
        assert_eq!(with_tried(f(), &[]), f());
        let why = with_tried(f(), &["Groq failed, 429: slow down".into(), "Gemini failed, quota".into()]);
        assert_eq!(
            why.msg,
            "no speech-to-text service (tried before: Groq failed, 429: slow down, Gemini failed, quota)"
        );
        assert_eq!(why.hint, f().hint);
    }

    #[test]
    fn a_short_recording_stays_and_a_scrap_at_the_end_goes() {
        let dir = std::env::temp_dir().join(format!("wisply-scraps-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, size: usize| {
            fs::write(dir.join(name), vec![0u8; size]).unwrap();
            dir.join(name)
        };
        let mut short = vec![file("a", 10)];
        drop_scraps(&mut short, 100);
        assert_eq!(short.len(), 1);
        let mut long = vec![file("a", 200), file("b", 200), file("c", 10)];
        drop_scraps(&mut long, 100);
        assert_eq!(long, [dir.join("a"), dir.join("b")]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gemini_lines_lose_inline_stamps_and_get_the_part_offset() {
        let got = timed_lines("0:00 0:00hi there 0:03bye\n[1:05] ok\n0:09 (no speech)\nnoise", 120.0);
        assert_eq!(got, vec![(120.0, "hi there bye".into()), (185.0, "ok".into())]);
    }

    #[test]
    fn whisper_segments_drop_music_and_note_it() {
        let data = json!({"language": "en", "segments": [
            {"start": 1.0, "text": " hi", "no_speech_prob": 0.1, "avg_logprob": -0.2, "compression_ratio": 1.2},
            {"start": 5.0, "text": " la la", "no_speech_prob": 0.7, "avg_logprob": -1.5, "compression_ratio": 1.0},
            {"start": 9.0, "text": " oh", "no_speech_prob": 0.35, "avg_logprob": -0.5, "compression_ratio": 1.0}
        ]});
        let heard = read_segments(&data, "groq w", None);
        assert_eq!(heard.segs, vec![(1.0, " hi".into()), (9.0, " oh".into())]);
        assert_eq!(heard.engine, "groq w, mostly music: sung words may be misheard");
        assert_eq!(heard.lang, "en");
        let plain = read_segments(&json!({"text": "all"}), "x", Some("de"));
        assert_eq!((plain.segs, plain.lang), (vec![(0.0, "all".into())], "de".into()));
        let (body, ctype) = multipart(&[("model", "m")], "a.ogg", b"DATA");
        let text = String::from_utf8_lossy(&body);
        let boundary = ctype.split("boundary=").nth(1).unwrap();
        assert!(text.starts_with(&format!("--{boundary}\r\n")) && text.ends_with(&format!("--{boundary}--\r\n")));
        assert!(
            text.contains("name=\"model\"\r\n\r\nm\r\n")
                && text.contains("filename=\"a.ogg\"")
                && text.contains("DATA")
        );
    }

    #[test]
    fn a_short_answer_is_heard_and_a_short_rest_is_not() {
        let dir = std::env::temp_dir().join(format!("wisply-asr-short-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let part = |name: &str, bytes: usize| {
            let f = dir.join(name);
            fs::write(&f, vec![0u8; bytes]).unwrap();
            f
        };
        let (yes, minute, rest) = (part("yes.wav", 32_078), part("part0.wav", 1_920_044), part("part1.wav", 32_078));
        assert_eq!(worth_hearing(vec![yes.clone()]), [yes]);
        assert_eq!(worth_hearing(vec![minute.clone(), rest]), [minute]);
        let _ = fs::remove_dir_all(&dir);
    }
}
