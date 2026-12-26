mod beats;
mod cache;
mod compare;
mod find;
pub mod gemini;
mod halves;
mod listen;
mod look;
#[cfg(test)]
mod measure;
mod page;
mod scan;
mod scenes;
mod tell;
pub mod tools;
mod watch;
mod words;

use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::Duration;

use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail, Flag, out_file};

use super::channels::ledger;
use super::ctx::Ctx;
use super::doctor::ytdlp;
use super::{Daemon, Out, Pending, config, route, web};
#[cfg(windows)]
pub(crate) use listen::transcribe;
use listen::{Job as ListenJob, Live, Src};
#[cfg(windows)]
pub use listen::{multipart, spoken, whisper_service};
use look::Area;
use watch::{Done, Job, Kind};

const LISTEN_WAIT: Duration = Duration::from_secs(900);
const WATCH_WAIT: Duration = Duration::from_secs(900);
const ASK_WAIT: Duration = Duration::from_secs(300);
const LONG_WAIT: Duration = Duration::from_secs(4 * 3600);
const LINK_WAIT: Duration = Duration::from_secs(3600);

/// Whether the user wants no recording to leave this PC (`wisply config audio local`).
pub(crate) fn stays_here(home: &Path) -> bool {
    config::text(&config::load(home), "audio") == "local"
}

/// What is said in a short recording. The folder it lies in takes the smaller copy for the speech model.
pub(crate) fn said(home: &Path, file: &Path, lang: Option<&str>) -> Result<String, Fail> {
    let small = listen::shrink(home, file, file.parent().unwrap_or(home));
    let heard = listen::transcribe(home, &small, lang, stays_here(home)).map_err(|e| match e.hint.as_deref() {
        Some(listen::NO_ASR) => Fail::hint(e.msg, "once on the PC: wisply local get --only asr"),
        _ => e,
    })?;
    let words = heard.segs.iter().map(|(_, text)| text.trim()).collect::<Vec<_>>().join(" ");
    if words.trim().is_empty() { Err(Fail::new("no words heard")) } else { Ok(words.trim().to_string()) }
}

fn media_seconds(home: &Path, file: &Path) -> Option<f64> {
    let exe = tools::ffmpeg(home)?;
    let args = ["-hide_banner".to_string(), "-i".to_string(), file.display().to_string()];
    let ran = tools::run(&exe, &args, Duration::from_secs(30)).ok()?;
    let rest = ran.err.split("Duration: ").nth(1)?;
    let mut parts = rest.split(',').next()?.trim().split(':').map(|p| p.parse::<f64>().ok());
    Some(parts.next()?? * 3600.0 + parts.next()?? * 60.0 + parts.next()??)
}

fn wait_for_file(home: &Path, file: &Path, base: Duration) -> Duration {
    let wanted = media_seconds(home, file).map_or(base, |s| Duration::from_secs_f64(s * 1.5 + 300.0));
    wanted.clamp(base, LONG_WAIT)
}

const FIRST_TICK: Duration = Duration::from_millis(20);
const TICK: Duration = Duration::from_millis(250);
const LISTEN_CHARS: usize = 1800;
const WATCH_CHARS: usize = 9000;
/// What one of several videos may say at least.
const SHARE_CHARS: usize = 800;
const CUES_TIMEOUT: f64 = 20.0;
const FRAMES_MIN: i64 = 4;
const FRAMES_MAX: i64 = 24;
const FPS_MAX: f64 = 24.0;
const SHORTER: &str = "try a shorter part with --from/--to";
const TIMES_HINT: &str = "wisply watch <link> --from 1:30 --to 2:00";
const SLOW_HINT: &str = "wisply watch <link> --at 1:23 --slow | --from 1:23 --to 1:25 --slow";
const COMPARE_HINT: &str = "wisply watch <link> mine.mp4 --compare --from 7:19,0:00 --to 7:30";
const ASK_PROMPT: &str =
    "Answer the question about this screenshot. Name visible labels exactly as written. Plain text, short.\nQuestion: ";

static SINGLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^https?://(?:www\.|m\.)?(?:youtube\.com/(?:watch|shorts/|live/)|youtu\.be/|tiktok\.com/@[^/]+/video/|vimeo\.com/\d|(?:x|twitter)\.com/[^/]+/status/|instagram\.com/(?:reels?|p)/|twitch\.tv/[^/]+/clip/|clips\.twitch\.tv/)",
    )
    .expect("single")
});
static VIDEO_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(mp4|mov|mkv|webm|avi|m4v|wmv|flv|mpe?g|ts|gif|mp3|m4a|wav|ogg|opus|flac)$").expect("file")
});
static LOCAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([a-zA-Z]:|\.{1,2}[\\/]|[\\/~])").expect("local"));

pub fn background<T: Send + 'static>(
    name: &'static str,
    limit: Duration,
    hint: &'static str,
    work: impl FnOnce() -> Result<T, Fail> + Send + 'static,
    mut finish: impl FnMut(&Daemon, &mut Ctx, T) -> Result<String, Fail> + Send + 'static,
) -> Pending {
    let (tx, rx) = mpsc::channel();
    let started = thread::Builder::new().name(name.into()).spawn(move || {
        let got = panic::catch_unwind(AssertUnwindSafe(work))
            .unwrap_or_else(|p| Err(Fail::new(format!("{name} failed: {}", super::panic_text(&*p)))));
        let _ = tx.send(got);
    });
    let mut broken = started.is_err();
    Pending::soon(limit, FIRST_TICK, TICK, move |d, ctx, last| {
        if broken {
            return Err(Fail::new(format!("{name} could not start a worker")));
        }
        match rx.try_recv() {
            Ok(Ok(v)) => finish(d, ctx, v).map(Some),
            Ok(Err(f)) => Err(f),
            Err(TryRecvError::Empty) if last => {
                Err(Fail::hint(format!("{name} took longer than {} s", limit.as_secs()), hint))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => {
                broken = true;
                Err(Fail::new(format!("{name} failed: the worker stopped")))
            }
        }
    })
}

fn scratch(home: &Path, name: &str) -> PathBuf {
    let dir = out_file(&home.join("out"), name, "d");
    let _ = fs::create_dir_all(&dir);
    dir
}

type Times = (Option<f64>, Option<f64>, Vec<f64>);

fn times(c: &Call) -> Result<Times, Fail> {
    let bad = || Fail::hint("--from, --to and --at take seconds or m:ss", TIMES_HINT);
    let lo = tools::seconds(c.val("from")).map_err(|()| bad())?;
    let hi = tools::seconds(c.val("to")).map_err(|()| bad())?;
    let at = list(c, "at").map_err(|()| bad())?;
    Ok((lo, hi, at))
}

/// Several times in one flag.
fn list(c: &Call, key: &str) -> Result<Vec<f64>, ()> {
    let one = |x: &str| tools::seconds(Some(x.trim())).map(Option::unwrap_or_default);
    c.val(key).into_iter().flat_map(|all| all.split(',')).filter(|x| !x.trim().is_empty()).map(one).collect()
}

/// The start of the part in each of two videos and how long it is. One start alone is the one in the first video.
fn pair_times(c: &Call) -> Result<([f64; 2], Option<f64>), Fail> {
    let bad = || Fail::hint("--compare takes a start for each video, --to is the end in the first one", COMPARE_HINT);
    let from = list(c, "from").map_err(|()| bad())?;
    let from = match from[..] {
        [] => [0.0, 0.0],
        [a] => [a, 0.0],
        [a, b] => [a, b],
        _ => return Err(bad()),
    };
    let to = tools::seconds(c.val("to")).map_err(|()| bad())?;
    if to.is_some_and(|to| to <= from[0]) {
        return Err(bad());
    }
    Ok((from, to.map(|to| to - from[0])))
}

fn question(c: &Call) -> Option<String> {
    asked_after(c, 1)
}

/// The words after the first `n` ones.
fn asked_after(c: &Call, n: usize) -> Option<String> {
    let q = c.pos.get(n..).map(|rest| rest.join(" ")).unwrap_or_default();
    (!q.trim().is_empty()).then(|| q.trim().to_string())
}

/// How many words at the front are videos: links and files that exist. The question begins after them.
fn videos(pos: &[String], is_file: impl Fn(&str) -> bool) -> usize {
    let link = |t: &str| t.contains("://") && !t.contains(char::is_whitespace);
    let more = pos.iter().skip(1).take_while(|t| link(t) || VIDEO_FILE.is_match(t) && is_file(t));
    pos.len().min(1) + more.count()
}

fn local_audio(d: &Daemon, c: &Call) -> bool {
    c.on("local") || stays_here(&d.home)
}

fn lang(c: &Call) -> Option<String> {
    c.val("lang").map(str::to_lowercase).filter(|l| !l.is_empty())
}

fn looks_like_url(target: &str) -> bool {
    !target.chars().any(char::is_whitespace)
        && (target.contains("://") || (target.contains('.') && !LOCAL.is_match(target) && !VIDEO_FILE.is_match(target)))
}

fn file_of(ctx: &Ctx, target: &str) -> Result<Option<PathBuf>, Fail> {
    if target.contains("://") {
        return Ok(None);
    }
    let path = web::local_file(ctx, target);
    if path.is_file() {
        return Ok(Some(path));
    }
    if VIDEO_FILE.is_match(target) && (LOCAL.is_match(target) || !target.contains(['/', '\\'])) {
        return Err(Fail::hint(
            format!("no file {target}"),
            "check the path (a relative path starts in the folder wisply runs from)",
        ));
    }
    Ok(None)
}

fn place(d: &Daemon, ctx: &mut Ctx) -> Result<Map<String, Value>, Fail> {
    let msg = web::call(d, ctx, "where", Map::new(), web::CALL_TIMEOUT)?;
    Ok(msg.get("where").and_then(Value::as_object).cloned().unwrap_or_default())
}

fn page_head(place: &Map<String, Value>) -> String {
    let title: String = web::text_of(place, "title").chars().take(60).collect();
    let url = web::text_of(place, "url");
    let url = url.split_once("://").map_or(url, |(_, r)| r);
    let url: String = url.strip_prefix("www.").unwrap_or(url).chars().take(70).collect();
    let tab = Some(web::text_of(place, "tab")).filter(|t| !t.is_empty()).unwrap_or("t?");
    format!("[{tab}] {title} - {url}")
}

/// Whether the video is a link or a file and not one on the page.
pub fn elsewhere(c: &Call) -> bool {
    c.pos.first().is_some_and(|t| !t.is_empty() && !web::REF_RE.is_match(t))
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    match c.name.as_str() {
        "listen" => listen(d, ctx, c, String::new()),
        "frames" if elsewhere(c) => watch(d, ctx, c),
        "frames" => with_sound(d, ctx, c),
        _ => watch(d, ctx, c),
    }
}

fn with_sound(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let mut quiet = c.clone();
    quiet.flags.remove("audio");
    let seen = match web::run(d, ctx, &quiet)? {
        Out::Text(text) => text,
        other => return Ok(other),
    };
    let mut call =
        Call { name: "listen".into(), pos: c.pos.first().cloned().into_iter().collect(), flags: c.flags.clone() };
    call.flags.remove("audio");
    match listen(d, ctx, &call, seen.clone()) {
        Ok(out) => Ok(out),
        Err(f) => Ok(Out::Text(format!("{seen}\naudio: {}", f.text()))),
    }
}

fn listen(d: &Daemon, ctx: &mut Ctx, c: &Call, before: String) -> Result<Out, Fail> {
    let (lo, hi, _) = times(c)
        .map_err(|_| Fail::hint("--from and --to take seconds or m:ss", "wisply listen --from 1:30 --to 2:00"))?;
    let target = c.pos.first().map(String::as_str).filter(|t| !t.is_empty());
    let mut job = ListenJob {
        src: Src::Url(String::new()),
        lo,
        hi,
        lang: lang(c),
        local: local_audio(d, c),
        live: c.on("live"),
        question: question(c),
    };
    let reference = target.filter(|t| web::REF_RE.is_match(t));
    let file = match target.filter(|_| reference.is_none()) {
        Some(t) => file_of(ctx, t)?,
        None => None,
    };
    let head = if let Some(file) = file {
        let head = format!("[file] {}", file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        job.src = Src::File(file);
        head
    } else if let Some(t) = target.filter(|t| reference.is_none() && looks_like_url(t)) {
        let url = web::normalize_url(t);
        web::leak_check(d, &url, c)?;
        job.src = Src::Url(url.clone());
        format!("[url] {}", url.chars().take(90).collect::<String>())
    } else {
        let here = place(d, ctx)?;
        let head = page_head(&here);
        let mut reference = reference.map(String::from);
        let mut duration = 0.0;
        if !job.live {
            let got =
                web::call(d, ctx, "media-audio", web::obj(json!({"ref": reference, "op": "cues"})), CUES_TIMEOUT)?;
            reference = got.get("ref").and_then(Value::as_str).map(String::from).or(reference);
            duration = got.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
            let segs: Vec<(f64, String)> = got
                .get("cues")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|cue| Some((cue.get(0)?.as_f64()?, cue.get(1)?.as_str()?.to_string())))
                .collect();
            if !segs.is_empty() && job.question.is_none() {
                let lines = tools::lines_of(&segs, 0.0, lo, hi).join("\n");
                let lang = got.get("lang").and_then(Value::as_str).unwrap_or("?");
                let text = format!(
                    "{before}{}{head}\ntranscript ({lang}, captions on the page):\n{lines}",
                    if before.is_empty() { "" } else { "\n" }
                );
                return Ok(Out::Text(web::capped(d, ctx, &text, "listen", None, LISTEN_CHARS)));
            }
        }
        let tab = Some(web::text_of(&here, "tab").to_string()).filter(|t| !t.is_empty());
        job.src =
            Src::Page(Live { host: web::session_host(d, ctx)?, tab, group: ctx.group.clone(), reference, duration });
        head
    };
    let home = d.home.clone();
    let wait = match &job.src {
        Src::File(file) => wait_for_file(&home, file, LISTEN_WAIT),
        Src::Url(_) => LINK_WAIT,
        Src::Page(_) => LISTEN_WAIT,
    };
    let dir = scratch(&home, "listen");
    let page = match &job.src {
        Src::Url(url) if !job.local && web::any_browser(d) => Some(url.clone()),
        _ => None,
    };
    let url_job = matches!(job.src, Src::Url(_));
    let fallback = page.is_some();
    let page_url = page.unwrap_or_default();
    let question = job.question.clone();
    let work = move || {
        let got = listen::run(&home, &job, &dir);
        let _ = fs::remove_dir_all(&dir);
        if url_job {
            ytdlp::modernize(&home);
        }
        match got {
            Err(f) if fallback => Ok(Err(f)),
            other => other.map(Ok),
        }
    };
    let finish = move |d: &Daemon, ctx: &mut Ctx, got: Result<String, Fail>| {
        let text = match got {
            Ok(text) => {
                if url_job {
                    ledger::note(&d.home, "audio", "yt-dlp", true, "");
                }
                text
            }
            Err(f) => {
                ledger::note(&d.home, "audio", "yt-dlp", false, &f.msg);
                page_captions(d, ctx, &page_url, &f, (lo, hi), question.as_deref())?
            }
        };
        let lead = if before.is_empty() { String::new() } else { format!("{before}\n") };
        Ok(web::capped(d, ctx, &format!("{lead}{head}\n{text}"), "listen", None, LISTEN_CHARS))
    };
    Ok(Out::Wait(background("listen", wait, SHORTER, work, finish)))
}

fn page_captions(
    d: &Daemon,
    ctx: &mut Ctx,
    target: &str,
    failed: &Fail,
    (lo, hi): (Option<f64>, Option<f64>),
    question: Option<&str>,
) -> Result<String, Fail> {
    let t0 = std::time::Instant::now();
    let url = target;
    let live = Fail::hint(
        failed.msg.clone(),
        format!("wisply open {url}, then wisply listen --live (records the sound in the browser)"),
    );
    web::call(d, ctx, "open", web::obj(json!({"url": url, "new": true, "quiet": true})), CUES_TIMEOUT * 2.0)
        .map_err(|_| live.clone())?;
    let got = web::call(d, ctx, "media-audio", web::obj(json!({"ref": null, "op": "cues"})), CUES_TIMEOUT)
        .map_err(|_| live.clone())?;
    let segs: Vec<(f64, String)> = got
        .get("cues")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|cue| Some((cue.get(0)?.as_f64()?, cue.get(1)?.as_str()?.to_string())))
        .collect();
    if segs.is_empty() {
        ledger::note(&d.home, "audio", "browser", false, "no captions on the page");
        return Err(live);
    }
    ledger::note(&d.home, "audio", "browser", true, "");
    let lines = tools::lines_of(&segs, 0.0, lo, hi);
    if let Some(q) = question {
        return listen::ask_text(&d.home, q, &lines, t0);
    }
    let lang = got.get("lang").and_then(Value::as_str).unwrap_or("?");
    let why: String = failed.msg.chars().take(120).collect();
    Ok(format!("transcript ({lang}, captions on the page in the browser; yt-dlp: {why}):\n{}", lines.join("\n")))
}

fn number(c: &Call, key: &str) -> Result<Option<f64>, Fail> {
    match c.flags.get(key) {
        Some(Flag::Val(v)) => v
            .parse::<f64>()
            .map(Some)
            .map_err(|_| Fail::hint(format!("--{key} takes a number"), format!("wisply watch <link> --{key} 1"))),
        Some(Flag::On) => Err(Fail::hint(format!("--{key} takes a number"), format!("wisply watch <link> --{key} 1"))),
        None => Ok(None),
    }
}

fn watch(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let pair = c.on("compare").then(|| pair_times(c)).transpose()?;
    let (lo, hi, at) = if pair.is_some() { (None, None, Vec::new()) } else { times(c)? };
    let region = c.val("region").map(Area::read).transpose()?;
    if c.on("slow") && lo.is_none() && at.is_empty() {
        return Err(Fail::hint("--slow needs a time or a part", SLOW_HINT));
    }
    let count = web::number(c, "count")?.map(|n| n.clamp(FRAMES_MIN, FRAMES_MAX) as usize);
    let fps = number(c, "fps")?.map(|f| f.clamp(0.01, FPS_MAX));
    let target = c.pos.first().map(String::as_str).filter(|t| !t.is_empty());
    let page_link = target
        .filter(|t| web::REF_RE.is_match(t) && !c.on("live"))
        .and_then(|_| place(d, ctx).ok())
        .map(|here| web::text_of(&here, "url").to_string())
        .filter(|url| SINGLE.is_match(url));
    let kind = match target {
        Some(_) if page_link.is_some() => {
            let url = web::normalize_url(&page_link.unwrap_or_default());
            web::leak_check(d, &url, c)?;
            Kind::Url(url)
        }
        Some(t) if web::REF_RE.is_match(t) => {
            let mut frames = Call { name: "frames".into(), pos: vec![t.to_string()], flags: c.flags.clone() };
            frames.flags.insert("scenes".into(), Flag::On);
            frames.flags.insert("audio".into(), Flag::On);
            return with_sound(d, ctx, &frames);
        }
        Some(t) => kind_of(d, ctx, c, t)?,
        None => {
            let url = web::text_of(&place(d, ctx)?, "url").to_string();
            if !SINGLE.is_match(&url) {
                return Err(Fail::hint(
                    "watch needs a link, a video file or a video on the page",
                    "wisply watch https://youtu.be/x | watch clip.mp4 | snap --media, then watch e40",
                ));
            }
            Kind::Url(url)
        }
    };
    let named = videos(&c.pos, |t| web::local_file(ctx, t).is_file());
    let mut kinds = vec![kind];
    for t in c.pos.iter().take(named).skip(1) {
        kinds.push(kind_of(d, ctx, c, t)?);
    }
    let (local_audio, question) = (local_audio(d, c), asked_after(c, named.max(1)));
    let jobs: Vec<Job> = kinds
        .into_iter()
        .map(|kind| Job {
            lo,
            hi,
            at: at.clone(),
            slow: c.on("slow"),
            region,
            full: c.on("full"),
            text: c.on("text"),
            lang: lang(c),
            local: c.on("local"),
            local_audio,
            count,
            question: question.clone(),
            fps,
            frames: c.on("frames"),
            ..Job::of(kind.clone(), key_of(&kind))
        })
        .collect();
    let home = d.home.clone();
    let waits = jobs.iter().map(|job| match &job.kind {
        Kind::File(file) => wait_for_file(&home, file, WATCH_WAIT),
        Kind::Url(_) => LINK_WAIT,
    });
    let wait = waits.max().unwrap_or(LINK_WAIT);
    if let Some((from, span)) = pair {
        let work = move || compare::run(&home, &jobs, from, span);
        let done = |d: &Daemon, ctx: &mut Ctx, done| shown(d, ctx, done, WATCH_CHARS);
        return Ok(Out::Wait(background("watch", wait, SHORTER, work, done)));
    }
    let names: Vec<String> = jobs.iter().map(watch::source).collect();
    let pending = background(
        "watch",
        wait,
        SHORTER,
        move || Ok(watch::run_all(&home, &jobs)),
        move |d, ctx, mut all| {
            if all.len() == 1 {
                return shown(d, ctx, all.remove(0)?, WATCH_CHARS);
            }
            if all.iter().all(Result::is_err) {
                let why: Vec<String> = names.iter().zip(&all).map(|(n, r)| failed(n, r.as_ref().err())).collect();
                return Err(Fail::new(why.join("\n")));
            }
            let share = (WATCH_CHARS / all.len()).max(SHARE_CHARS);
            let mut blocks = Vec::new();
            for (name, got) in names.iter().zip(all) {
                blocks.push(match got {
                    Ok(done) => shown(d, ctx, done, share)?,
                    Err(f) => format!("[watch] {}", failed(name, Some(&f))),
                });
            }
            Ok(blocks.join("\n\n"))
        },
    );
    Ok(Out::Wait(pending))
}

fn failed(name: &str, why: Option<&Fail>) -> String {
    format!("{name}: {}", why.map(Fail::text).unwrap_or_default().trim_start_matches("err: "))
}

fn shown(d: &Daemon, ctx: &mut Ctx, done: Done, chars: usize) -> Result<String, Fail> {
    web::steps::add(&mut ctx.steps, done.steps);
    let mut lines = done.lines;
    if let Some((img, desc, at)) = done.sheet {
        let saved = web::save_sheet(d, ctx, &img, "watch")?;
        lines.insert(at.min(lines.len()), format!("{}: {desc}", saved.replacen("shot ", "frames ", 1)));
    }
    Ok(web::capped(d, ctx, &lines.join("\n"), "watch", None, chars))
}

fn kind_of(d: &Daemon, ctx: &Ctx, c: &Call, target: &str) -> Result<Kind, Fail> {
    if let Some(file) = file_of(ctx, target)? {
        return Ok(Kind::File(file));
    }
    if !looks_like_url(target) {
        return Err(Fail::hint(
            format!("no video file or link {target}"),
            "wisply watch https://youtu.be/x | watch clip.mp4",
        ));
    }
    let url = web::normalize_url(target);
    web::leak_check(d, &url, c)?;
    Ok(Kind::Url(url))
}

/// What the folder of a video is named after: a changed file is another video.
fn key_of(kind: &Kind) -> String {
    let file = match kind {
        Kind::Url(url) => return url.clone(),
        Kind::File(file) => file,
    };
    let meta = fs::metadata(file).ok();
    let stamp =
        meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    format!("{}|{}|{}", file.display(), meta.map_or(0, |m| m.len()), stamp.map_or(0, |s| s.as_secs()))
}

pub fn ask_shot(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let Some(q) = c.val("ask").filter(|q| !q.trim().is_empty()).map(String::from) else {
        return Err(Fail::hint("--ask needs a question", "wisply shot --ask \"what does the error say?\""));
    };
    let g = gemini::gemini(&d.home)?;
    let mut plain = c.clone();
    plain.flags.remove("ask");
    plain.flags.remove("if-changed");
    plain.flags.remove("threshold");
    let shot = match route::route(d, ctx, &plain)? {
        Out::Text(text) => text,
        other => return Ok(other),
    };
    let path = PathBuf::from(std::mem::take(&mut ctx.image));
    let raw = fs::read(&path).map_err(|_| Fail::new(format!("the screenshot was not saved ({shot})")))?;
    let home = d.home.clone();
    let work = move || {
        let parts = vec![
            gemini::inline("image/jpeg", &raw),
            json!({"text": format!("{ASK_PROMPT}{}", wisply_memory::scrub(&q))}),
        ];
        g.ask(&home, parts, true)
    };
    let pending = background("shot --ask", ASK_WAIT, "ask again in a minute", work, move |_, _, a| {
        Ok(format!("{shot}\nanswer (Gemini {}, {} tokens, call {} today):\n{}", a.model, a.tokens, a.calls, a.text))
    });
    Ok(Out::Wait(pending))
}

pub fn usage(home: &Path) -> Option<String> {
    gemini::usage(home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comparison_has_a_start_for_each_video() {
        let call = |from: &str, to: &str| {
            let mut c = Call { name: "watch".into(), ..Call::default() };
            for (key, v) in [("from", from), ("to", to)] {
                if !v.is_empty() {
                    c.flags.insert(key.into(), Flag::Val(v.into()));
                }
            }
            pair_times(&c).ok()
        };
        assert_eq!(call("7:19,0:02", "7:30"), Some(([439.0, 2.0], Some(11.0))));
        assert_eq!(call("7:19", ""), Some(([439.0, 0.0], None)));
        assert_eq!(call("", ""), Some(([0.0, 0.0], None)));
        assert_eq!(call("7:19,0:02", "7:00"), None);
        assert_eq!(call("1,2,3", ""), None);
    }

    #[test]
    fn the_question_begins_after_the_last_video() {
        let count = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            videos(&words, |t| t == "b.mp4")
        };
        assert_eq!(count(&[]), 0);
        assert_eq!(count(&["https://a.de/1", "what is this?"]), 1);
        assert_eq!(count(&["https://a.de/1", "https://a.de/2", "b.mp4", "what", "is", "https://a.de/3"]), 3);
        assert_eq!(
            count(&["b.mp4", "gone.mp4", "https://a.de/2"]),
            1,
            "a file that is not there is part of the question"
        );
        assert_eq!(count(&["b.mp4", "is https://a.de/2 the same?"]), 1);
    }
}
