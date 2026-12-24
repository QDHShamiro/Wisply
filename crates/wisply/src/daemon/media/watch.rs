use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use image::DynamicImage;
use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::super::channels::ledger;
use super::super::doctor::ytdlp;
use super::super::hosts::lock;
use super::super::web::sheet;
use super::gemini::{self, Gemini};
use super::halves::{self, Patience};
use super::listen::Heard;
use super::scenes::{self, Seen, Tile};
use super::tools::{clock, moved, noise, times_in};

/// Videos and pictures are big and quickly made again; the words and the answers cost calls.
const KEEP_FILES: Duration = Duration::from_secs(24 * 3600);
const KEEP_WORDS: Duration = Duration::from_secs(7 * 24 * 3600);
const AT_ONCE: usize = 8;
/// Agents give a call about a minute, and the shell of Claude Code ends one after two.
const PATIENCE: Duration = Duration::from_secs(45);
const WANTED_PATIENCE: Duration = Duration::from_secs(90);
/// After a slow page both halves still get this long.
const LEAST_PATIENCE: Duration = Duration::from_secs(20);
const LATE: &str = "still loading, the same command in a minute has it";
/// From this length on the times of the general hint are inside the video.
const CLOSER_S: f64 = 165.0;
const WORDS_S: f64 = 10.0;
const WORDS_MIN: usize = 15;
const SKIM_LEAST: usize = 60;
const SKIM_CHARS: usize = 2400;
const FULL_CHARS: usize = 12000;
const TEXT_CHARS: usize = 1200;
const GEMINI_MAX_S: f64 = 2700.0;
const TEXT_FULL_CHARS: usize = 8000;
const PARAGRAPH_S: f64 = 30.0;
const SKIM_ROW: usize = 150;
const SKIM_CUT: usize = 140;
const OVERLAP_WORDS: usize = 12;
const CHAPTERS: usize = 15;
const ANSWER: &str = "answer-";
const DESCRIBE: &str = "Describe this video for someone who cannot see or hear it. Plain text, no tables. Sections: \
Summary (2-3 sentences). Scenes: one line each, starting with its time as minutes:seconds, for example 2:41. \
Text on screen: the important text with its time. Speech: the key things said with their time. Under 350 words.";
const ASK: &str = "Answer the question about this video completely but compactly. Cite times as minutes:seconds, for \
example 2:41. Plain text.\nQuestion: ";
/// The one word that says: these words are not enough.
const PICTURE: &str = "PICTURE";
const ASK_WORDS: &str = "Below are the captions of a video with their times. You do not see the video. Answer the \
question from them completely but compactly. Cite times as minutes:seconds, for example 2:41. Plain text. If the \
question is about something that is seen, or the captions do not answer it, reply only with the word PICTURE.\n\
Question: ";
/// How far a time may lie outside the part and still belong to it.
const SLACK_S: f64 = 2.0;

static YOUTUBE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^https?://(?:www\.|m\.)?(?:youtube\.com/(?:watch\?(?:.*&)?v=|shorts/|live/)|youtu\.be/)([\w-]{6,})",
    )
    .expect("youtube")
});
type Gates = Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>;

static BOXES: LazyLock<Gates> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone)]
pub enum Kind {
    Url(String),
    File(PathBuf),
}

#[derive(Clone)]
pub struct Job {
    pub kind: Kind,
    pub key: String,
    pub lo: Option<f64>,
    pub hi: Option<f64>,
    pub at: Vec<f64>,
    pub full: bool,
    pub text: bool,
    pub lang: Option<String>,
    /// Nothing but words goes to a cloud model.
    pub local: bool,
    /// The sound stays on this PC.
    pub local_audio: bool,
    pub count: Option<usize>,
    pub question: Option<String>,
    pub fps: Option<f64>,
    pub frames: bool,
}

pub struct Done {
    pub lines: Vec<String>,
    pub sheet: Option<(DynamicImage, String, usize)>,
    /// Where the time went, for the log.
    pub steps: Vec<(String, u64)>,
}

pub fn youtube(url: &str) -> Option<String> {
    YOUTUBE.captures(url).map(|m| format!("https://www.youtube.com/watch?v={}", &m[1]))
}

fn mime(path: &Path) -> &'static str {
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        Some("wmv") => "video/x-ms-wmv",
        Some("flv") => "video/x-flv",
        Some("mpg" | "mpeg") => "video/mpeg",
        Some("3gp") => "video/3gpp",
        _ => "video/mp4",
    }
}

fn short(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.strip_prefix("www.").unwrap_or(rest).chars().take(70).collect()
}

pub fn source(job: &Job) -> String {
    match &job.kind {
        Kind::Url(url) => short(url),
        Kind::File(file) => file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

fn prune(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let changed = entry.metadata().and_then(|m| m.modified()).ok();
        let Some(age) = changed.and_then(|t| SystemTime::now().duration_since(t).ok()) else { continue };
        if age > KEEP_WORDS {
            let _ = fs::remove_dir_all(entry.path());
        } else if age > KEEP_FILES {
            drop_files(&entry.path());
        }
    }
}

/// Empties the folder of a video down to its words and answers.
fn drop_files(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == scenes::WORDS || name.starts_with(ANSWER) {
            continue;
        }
        let path = entry.path();
        let _ = if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
    }
}

/// The lock for a folder or for one answer. Who wants the same thing at the same time waits and finds it there.
fn gate(path: &Path) -> Arc<Mutex<()>> {
    let mut gates = lock(&BOXES);
    gates.retain(|_, g| Arc::strong_count(g) > 1);
    gates.entry(path.to_path_buf()).or_default().clone()
}

/// Tells the model that it gets a part only. Without it the times count from the start of the part now and then.
fn part_note(lo: Option<f64>, hi: Option<f64>) -> String {
    if lo.is_none() && hi.is_none() {
        return String::new();
    }
    let (from, to) = (clock(lo.unwrap_or(0.0)), hi.map_or("the end".to_string(), clock));
    format!("You get only the part from {from} to {to} of a longer video. Give the times of the whole video.\n")
}

/// The answer with the times of the whole video. They are moved only when none of them can belong to the part.
fn whole_times(text: String, lo: f64, hi: Option<f64>) -> String {
    let times = times_in(&text);
    let last = hi.map_or(f64::MAX, |hi| hi - lo + SLACK_S);
    let from_part = !times.is_empty() && times.iter().all(|t| *t < lo - SLACK_S && *t <= last);
    if from_part { moved(&text, lo) } else { text }
}

/// What a cloud model may be asked with.
#[derive(Debug, PartialEq)]
struct Ways {
    words: bool,
    video: bool,
}

/// When the sound has to stay here, a model may still open a YouTube link by itself: nothing is sent but the link.
fn ways(job: &Job) -> Ways {
    let plain = !job.frames && !job.local && job.at.is_empty();
    let asks = job.question.is_some();
    Ways {
        words: plain && asks && !job.text && job.fps.is_none(),
        video: plain && (!job.local_audio || asks && opens(job)),
    }
}

/// True for a call that a model can still serve when the video cannot be loaded, whatever the reason.
pub fn by_link(job: &Job) -> bool {
    !job.frames && !job.local && job.at.is_empty() && opens(job)
}

/// True for a link that the model opens by itself.
fn opens(job: &Job) -> bool {
    matches!(&job.kind, Kind::Url(url) if youtube(url).is_some())
}

fn prompt_of(job: &Job) -> String {
    let ask = job.question.as_deref().map_or(DESCRIBE.to_string(), |q| format!("{ASK}{}", wisply_memory::scrub(q)));
    part_note(job.lo, job.hi) + &ask
}

fn wants_picture(answer: &str) -> bool {
    answer.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with(PICTURE)
}

/// The question with the title and the words of the video, or `None` when hardly anything is said.
fn words_prompt(job: &Job, title: &str, heard: &Heard) -> Option<String> {
    let question = job.question.as_deref()?;
    let said = paragraphs(&heard.segs, job.lo.unwrap_or(0.0), job.hi, WORDS_S);
    if said.iter().map(|(_, p)| p.split_whitespace().count()).sum::<usize>() < WORDS_MIN {
        return None;
    }
    let said: Vec<String> = said.iter().map(|(t, p)| format!("{} {p}", clock(*t))).collect();
    let note = part_note(job.lo, job.hi);
    Some(format!("{note}{ASK_WORDS}{}\n\nTitle: {title}\n{}", wisply_memory::scrub(question), said.join("\n")))
}

/// The answer of a cloud model: a stored one, else from the captions, else from the video itself. `None` when none of
/// this can be done, so that the frames have to do.
/// `known` is the page of an attempt before, `Some(None)` when it could not be read: it is not waited for twice.
fn asked(
    home: &Path,
    job: &Job,
    dir: &Path,
    ways: &Ways,
    mut known: Option<Option<Value>>,
) -> Result<Option<Vec<String>>, Fail> {
    let g = gemini::gemini(home)?;
    let shape = format!("{:?}|{:?}|{:?}|{}|{:?}", job.lo, job.hi, job.fps, job.text, job.lang);
    let memo = dir.join(format!("{ANSWER}{:016x}.txt", crate::hook::fnv(&[&prompt_of(job), &shape, &g.model])));
    let same = gate(&memo);
    let _same = lock(&same);
    let head = format!("[watch] {}", source(job));
    if let Some((by, text)) = fs::read_to_string(&memo).ok().as_deref().and_then(|t| t.split_once('\n')) {
        return Ok(Some(vec![head, format!("answer ({by}, cached):"), text.to_string()]));
    }
    let told = |a: gemini::Answer, from: &str, text: String| {
        let by = format!("Gemini {}{from}", a.model);
        let _ = fs::write(&memo, format!("{by}\n{text}"));
        Ok(Some(vec![head.clone(), format!("answer ({by}, {} tokens, call {} today):", a.tokens, a.calls), text]))
    };
    // only the loading is done one after the other: the model answers many questions at once
    let folder = gate(dir);
    if ways.words {
        let loaded = {
            let _busy = lock(&folder);
            match scenes::stored_words(dir) {
                Some(h) => Some((String::new(), h)),
                None => known.insert(page(home, job, dir)?).as_ref().and_then(|meta| {
                    let title = meta["title"].as_str().unwrap_or("").to_string();
                    let live = meta["is_live"].as_bool() == Some(true);
                    if live { None } else { scenes::words_of(home, job, meta, dir).map(|h| (title, h)) }
                }),
            }
        };
        if let Some(prompt) = loaded.and_then(|(title, heard)| words_prompt(job, &title, &heard)) {
            let a = g.ask(home, vec![json!({"text": prompt})], false)?;
            if !wants_picture(&a.text) {
                let text = a.text.clone();
                return told(a, " from the captions, --text looks at the picture", text);
            }
        }
    }
    if !ways.video {
        return Ok(None);
    }
    let part = {
        let _busy = lock(&folder);
        let meta = match known {
            Some(meta) => meta,
            None => page(home, job, dir)?,
        }
        .unwrap_or_default();
        let span = job.hi.unwrap_or(f64::MAX) - job.lo.unwrap_or(0.0);
        let too_long = span > GEMINI_MAX_S && meta["duration"].as_f64().unwrap_or(0.0) > GEMINI_MAX_S;
        if too_long || meta["is_live"].as_bool() == Some(true) {
            return Ok(None);
        }
        video_part(home, job, dir, &g, &meta)?
    };
    let a = g.ask(home, vec![part, json!({"text": prompt_of(job)})], job.text)?;
    let text = whole_times(a.text.clone(), job.lo.unwrap_or(0.0), job.hi);
    told(a, "", text)
}

/// True when YouTube wants a login and nothing of this video is known from before.
fn shut(job: &Job, dir: &Path) -> bool {
    super::tools::walled() && scenes::stored_meta(job, dir).is_none()
}

/// The data of the page. A link that the model opens by itself can do without it.
fn page(home: &Path, job: &Job, dir: &Path) -> Result<Option<Value>, Fail> {
    if opens(job) && shut(job, dir) {
        return Ok(None);
    }
    match scenes::meta_of(home, job, dir) {
        Ok(meta) => Ok(Some(meta)),
        Err(_) if opens(job) => Ok(None),
        Err(f) => Err(f),
    }
}

fn video_part(home: &Path, job: &Job, dir: &Path, g: &Gemini, meta: &Value) -> Result<Value, Fail> {
    let mut part = match &job.kind {
        Kind::Url(url) if youtube(url).is_some() => gemini::linked(None, &youtube(url).unwrap_or_default()),
        kind => {
            let path = match kind {
                Kind::File(file) => file.clone(),
                Kind::Url(_) => scenes::download(home, job, meta, dir)?,
            };
            g.file_part(&path, mime(&path), &dir.join("gemini-file.json"))?
        }
    };
    let mut cut = Map::new();
    if let Some(lo) = job.lo {
        cut.insert("start_offset".into(), json!(format!("{lo}s")));
    }
    if let Some(hi) = job.hi {
        cut.insert("end_offset".into(), json!(format!("{hi}s")));
    }
    if let Some(fps) = job.fps {
        cut.insert("fps".into(), json!(fps));
    }
    if !cut.is_empty() {
        part["video_metadata"] = Value::Object(cut);
    }
    Ok(part)
}

/// Several videos side by side, each with its own result, in the order of the call.
pub fn run_all(home: &Path, jobs: &[Job]) -> Vec<Result<Done, Fail>> {
    if let [job] = jobs {
        return vec![run(home, job)];
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut mine = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(job) = jobs.get(i) else { return mine };
            mine.push((i, run(home, job)));
        }
    };
    let mut done: HashMap<usize, Result<Done, Fail>> = thread::scope(|s| {
        let runs: Vec<_> = (0..jobs.len().min(AT_ONCE)).map(|_| s.spawn(work)).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap_or_default()).collect()
    });
    (0..jobs.len()).map(|i| done.remove(&i).unwrap_or_else(|| Err(Fail::new("worker stopped")))).collect()
}

pub fn run(home: &Path, job: &Job) -> Result<Done, Fail> {
    let root = home.join("watch");
    prune(&root);
    let dir = root.join(format!("{:016x}", crate::hook::fnv(&[&job.key])));
    fs::create_dir_all(&dir).map_err(|e| Fail::new(format!("cannot use {} ({e})", dir.display())))?;
    let mut notes = Vec::new();
    let (ways, began) = (ways(job), Instant::now());
    let model = |began: Instant| vec![("model".to_string(), millis(began.elapsed()))];
    let mut steps = Vec::new();
    if ways.words || ways.video {
        match asked(home, job, &dir, &ways, None) {
            Ok(Some(lines)) => {
                ledger::note(home, "video", "gemini", true, "");
                return Ok(Done { lines, sheet: None, steps: model(began) });
            }
            Ok(None) => {}
            Err(f) => {
                ledger::note(home, "video", "gemini", false, &f.msg);
                notes.push(format!("Gemini: {}; frames + transcript instead", f.text().trim_start_matches("err: ")))
            }
        }
        steps = model(began);
    }
    let load = || {
        let folder = gate(&dir);
        let _busy = lock(&folder);
        let done = frames_and_words(home, job, &dir);
        if matches!(job.kind, Kind::Url(_)) {
            ytdlp::modernize(home);
        }
        ledger::note(home, "video", "frames", done.is_ok(), done.as_ref().err().map_or("", |f| f.msg.as_str()));
        done
    };
    let spare = !ways.video && by_link(job);
    let known_shut = spare && shut(job, &dir);
    let mut done = if known_shut { Err(super::tools::wall_fail()) } else { load() };
    if let Some(why) = done.as_ref().err().filter(|_| spare).map(|f| f.msg.clone()) {
        match asked(home, job, &dir, &Ways { words: false, video: true }, Some(scenes::stored_meta(job, &dir))) {
            Ok(Some(mut lines)) => {
                ledger::note(home, "video", "gemini", true, "");
                lines.push(format!("! no frames ({why}): Gemini opened the link by itself"));
                return Ok(Done { lines, sheet: None, steps: model(began) });
            }
            Ok(None) => {}
            Err(f) => {
                ledger::note(home, "video", "gemini", false, &f.msg);
                notes.push(format!("Gemini: {}", f.text().trim_start_matches("err: ")));
            }
        }
        if known_shut {
            done = load();
        }
    }
    let mut done = done.map_err(|mut f| {
        notes.iter().for_each(|n| f.msg = format!("{} ({n})", f.msg));
        f
    })?;
    done.lines.extend(notes.into_iter().map(|n| format!("! {n}")));
    done.steps.extend(steps);
    Ok(done)
}

fn millis(took: Duration) -> u64 {
    u64::try_from(took.as_millis()).unwrap_or(u64::MAX)
}

/// The frames with the text on them. It is read right after they are there, beside the work on the sound.
fn with_text(job: &Job, seen: Seen) -> (Seen, Vec<String>) {
    let text = if seen.readable { scenes::read_text(&seen.tiles, !job.full && !job.text) } else { Vec::new() };
    (seen, text)
}

fn frames_and_words(home: &Path, job: &Job, dir: &Path) -> Result<Done, Fail> {
    let began = Instant::now();
    let meta = scenes::meta_of(home, job, dir)?;
    let mut steps = vec![("page".to_string(), millis(began.elapsed()))];
    let dur = meta["duration"].as_f64().unwrap_or(0.0);
    let lo = job.lo.unwrap_or(0.0).max(0.0);
    let hi = [job.hi, Some(dur)].into_iter().flatten().filter(|x| *x > 0.0).reduce(f64::min);
    let live = dur <= 0.0 && meta["is_live"].as_bool() == Some(true);
    let (heard, seen) = if live {
        match scenes::live_capture(home, job, dir) {
            Ok((tiles, heard)) => {
                (Some(heard), Some(Ok(with_text(job, Seen { tiles, readable: true, how: "live", note: None }))))
            }
            Err(f) => (Some(Err(Fail::new(f.text().trim_start_matches("err: ")))), Some(Err(f))),
        }
    } else {
        let all = Arc::new((home.to_path_buf(), job.clone(), meta.clone(), dir.to_path_buf()));
        let same = all.clone();
        let sound = move || scenes::speech(&all.0, &all.1, &all.2, &all.3, lo, hi);
        let sight = move || scenes::pictures(&same.0, &same.1, &same.2, &same.3, lo, hi).map(|s| with_text(&same.1, s));
        let left = |all: Duration| all.saturating_sub(began.elapsed()).max(LEAST_PATIENCE);
        let patience = Patience {
            usual: left(PATIENCE),
            wanted: left(WANTED_PATIENCE),
            sound: job.question.is_some(),
            sight: job.frames || job.text || !job.at.is_empty(),
        };
        let (heard, seen) =
            halves::read((gate(&dir.join("sound")), sound), (gate(&dir.join("sight")), sight), &patience);
        steps.extend(heard.iter().map(|(_, took)| ("sound".to_string(), millis(*took))));
        steps.extend(seen.iter().map(|(_, took)| ("frames".to_string(), millis(*took))));
        (heard.map(|h| h.0), seen.map(|s| s.0))
    };
    let mut notes = Vec::new();
    let heard = heard.unwrap_or_else(|| Err(Fail::new(LATE)));
    let heard = heard.map_err(|f| notes.push(format!("sound: {}", f.text().trim_start_matches("err: ")))).ok();
    let (tiles, text, how) = match seen.unwrap_or_else(|| Err(Fail::new(LATE))) {
        Ok((seen, text)) => {
            notes.extend(seen.note.map(|n| format!("frames: {n}")));
            (seen.tiles, text, seen.how)
        }
        Err(f) => {
            notes.push(format!("frames: {}", f.text().trim_start_matches("err: ")));
            (Vec::new(), Vec::new(), "")
        }
    };
    let mut done = compose(job, &meta, &tiles, how, &text, heard.as_ref(), lo, hi, notes);
    done.steps = steps;
    if let (Some(q), Some(h)) = (&job.question, heard.as_ref()) {
        let mut context = super::tools::lines_of(&h.segs, 0.0, job.lo, job.hi);
        if !text.is_empty() {
            context.push("text on screen:".to_string());
            context.extend(text.iter().cloned());
        }
        match super::listen::ask_text(home, q, &context, std::time::Instant::now()) {
            // the words behind the answer are only repeated when all of them are wanted
            Ok(answer) if !job.full => {
                let notes = done.lines.split_off(1).into_iter().filter(|l| l.starts_with("! "));
                done.lines.push(answer);
                done.lines.extend(notes);
            }
            Ok(answer) => done.lines.insert(1, answer),
            Err(f) => done.lines.push(format!("! question: {}", f.text().trim_start_matches("err: "))),
        }
    }
    Ok(done)
}

fn merge(words: &mut Vec<String>, new: Vec<String>) {
    let most = words.len().min(new.len()).min(OVERLAP_WORDS);
    let n = (1..=most).rev().find(|&n| words[words.len() - n..] == new[..n]).unwrap_or(0);
    words.extend(new.into_iter().skip(n));
}

pub fn paragraphs(segs: &[(f64, String)], lo: f64, hi: Option<f64>, window: f64) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    let (mut cur, mut start): (Vec<String>, Option<f64>) = (Vec::new(), None);
    for (t, text) in segs {
        if *t < lo - 1.0 || hi.is_some_and(|hi| *t > hi) {
            continue;
        }
        let words: Vec<String> = text.split_whitespace().map(String::from).collect();
        if words.is_empty() || noise(&words.join(" ")) {
            continue;
        }
        if start.is_none_or(|s| t - s >= window) {
            if let Some(s) = start.filter(|_| !cur.is_empty()) {
                out.push((s, cur.join(" ")));
            }
            (cur, start) = (Vec::new(), Some(*t));
        }
        merge(&mut cur, words);
    }
    if let Some(s) = start.filter(|_| !cur.is_empty()) {
        out.push((s, cur.join(" ")));
    }
    out
}

/// The start of a paragraph: whole sentences when one ends in time, else whole words.
fn opening(p: &str) -> String {
    if p.chars().count() <= SKIM_CUT {
        return p.to_string();
    }
    let head: String = p.chars().take(SKIM_CUT).collect();
    let ends = head.char_indices().zip(head.chars().skip(1));
    let end = ends.filter(|((_, c), next)| matches!(c, '.' | '!' | '?') && next.is_whitespace()).last();
    match end.map(|((i, _), _)| i + 1).filter(|end| *end >= SKIM_LEAST) {
        Some(end) => head[..end].to_string(),
        None => format!("{} ...", head.rsplit_once(' ').map_or(head.as_str(), |(a, _)| a)),
    }
}

pub fn transcript(segs: &[(f64, String)], lo: f64, hi: Option<f64>, budget: usize) -> (String, Option<f64>) {
    let paras = paragraphs(segs, lo, hi, PARAGRAPH_S);
    let text: Vec<String> = paras.iter().map(|(t, p)| format!("{} {p}", clock(*t))).collect();
    let text = text.join("\n");
    if text.len() <= budget || paras.is_empty() {
        return (text, None);
    }
    let span = (paras[paras.len() - 1].0 - paras[0].0).max(1.0);
    let window = (span / (budget / SKIM_ROW).max(4) as f64).max(PARAGRAPH_S);
    let rows: Vec<String> =
        paragraphs(segs, lo, hi, window).into_iter().map(|(t, p)| format!("{} {}", clock(t), opening(&p))).collect();
    (rows.join("\n"), Some(window))
}

#[allow(clippy::too_many_arguments)]
fn compose(
    job: &Job,
    meta: &Value,
    tiles: &[Tile],
    how: &str,
    text: &[String],
    heard: Option<&Heard>,
    lo: f64,
    hi: Option<f64>,
    notes: Vec<String>,
) -> Done {
    let title: String = meta["title"].as_str().unwrap_or("video").chars().take(90).collect();
    let by =
        meta["uploader"].as_str().map(|u| format!(" - {}", u.chars().take(40).collect::<String>())).unwrap_or_default();
    let link = if matches!(job.kind, Kind::Url(_)) { format!(" - {}", source(job)) } else { String::new() };
    let mut lines = vec![format!("[watch] {title}{by} - {}{link}", clock(meta["duration"].as_f64().unwrap_or(0.0)))];
    let chapters = meta["chapters"].as_array().cloned().unwrap_or_default();
    if !chapters.is_empty() {
        let shown: Vec<String> = chapters
            .iter()
            .take(CHAPTERS)
            .map(|c| {
                format!(
                    "{} {}",
                    clock(c["start_time"].as_f64().unwrap_or(0.0)),
                    c["title"].as_str().unwrap_or("").chars().take(40).collect::<String>()
                )
            })
            .collect();
        let more =
            if chapters.len() > CHAPTERS { format!(" | +{} more", chapters.len() - CHAPTERS) } else { String::new() };
        lines.push(format!("chapters: {}{more}", shown.join(" | ")));
    }
    let picture = (!tiles.is_empty()).then(|| {
        let imgs: Vec<DynamicImage> = tiles.iter().map(|(_, img)| DynamicImage::ImageRgb8(img.clone())).collect();
        let stamps: Vec<String> = tiles.iter().map(|(t, _)| clock(*t)).collect();
        let kind = match how {
            "storyboard" => "scenes from the video's preview images",
            "at" => "frames at the asked times",
            "previews" => "small preview images",
            "live" => "frame of the live stream, taken just now",
            _ => "scenes",
        };
        let desc = format!("{} {kind} at {}", tiles.len(), stamps.join(" "));
        (DynamicImage::ImageRgb8(sheet(&imgs, &stamps)), desc, lines.len())
    });
    if !text.is_empty() {
        let mut shown = text.join("\n");
        let zoomed = job.lo.is_some() || job.hi.is_some() || !job.at.is_empty();
        let limit = if job.full || zoomed { TEXT_FULL_CHARS } else { TEXT_CHARS };
        if shown.len() > limit {
            let cut = shown.char_indices().take_while(|(i, _)| *i < limit).last().map_or(0, |(i, _)| i);
            let kept = shown[..cut].rsplit_once('\n').map_or(&shown[..cut], |(a, _)| a);
            let left = shown.lines().count() - kept.lines().count();
            shown = format!("{kept}\n... (+{left} more lines of text on screen; all of it: --full or --from/--to)");
        }
        lines.extend(["text on screen:".to_string(), shown]);
    } else if how == "storyboard" {
        lines.push(
            "text on screen: not read from preview images (wisply watch ... --text reads the real frames)".into(),
        );
    }
    if let Some(h) = heard {
        let zoomed = job.lo.is_some() || job.hi.is_some() || !job.at.is_empty();
        let budget = if job.full || zoomed { FULL_CHARS } else { SKIM_CHARS };
        let (lo, hi) = match (job.at.iter().copied().reduce(f64::min), job.at.iter().copied().reduce(f64::max)) {
            (Some(a), Some(b)) => ((a - 15.0).max(0.0), Some(b + 15.0)),
            _ => (lo, hi),
        };
        let (said, window) = transcript(&h.segs, lo, hi, budget);
        let skim = window.map(|w| format!("; skim: start of every {}, all: --full", clock(w))).unwrap_or_default();
        lines.push(format!("transcript ({}, {}{skim}):", h.lang, h.engine));
        lines.push(if said.is_empty() { "(no speech: only music or silence)".into() } else { said });
    }
    lines.extend(notes.into_iter().map(|n| format!("! {n}")));
    if job.lo.is_none() && job.hi.is_none() && job.at.is_empty() {
        lines.push(closer(meta["duration"].as_f64().unwrap_or(0.0)));
    }
    Done { lines, sheet: picture, steps: Vec::new() }
}

/// How to look closer, with times that this video has.
fn closer(dur: f64) -> String {
    let at = |part: f64| clock((dur * part).floor());
    match dur {
        d if d <= 0.0 || d >= CLOSER_S => "closer: --from 1:00 --to 2:00 | exact frames: --at 1:23,2:45".into(),
        d if d >= 60.0 => format!("closer: --from {} --to {} | exact frames: --at {}", at(0.25), at(0.5), at(0.7)),
        _ => format!("exact frames: --at {},{}", at(0.3), at(0.7)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_to_look_closer_names_times_that_the_video_has() {
        assert_eq!(closer(9.4), "exact frames: --at 0:02,0:06");
        assert_eq!(closer(80.0), "closer: --from 0:20 --to 0:40 | exact frames: --at 0:56");
        for long in [0.0, 165.0, 4000.0] {
            assert_eq!(closer(long), "closer: --from 1:00 --to 2:00 | exact frames: --at 1:23,2:45");
        }
    }

    #[test]
    fn a_part_is_answered_in_the_times_of_the_whole_video() {
        let fix = |text: &str, lo: f64, hi: f64| whole_times(text.to_string(), lo, Some(hi));
        assert_eq!(fix("Between [0:01] and [0:10] an editor", 60.0, 70.0), "Between [1:01] and [1:10] an editor");
        assert_eq!(fix("1:00 a banner, 1:07 a menu", 60.0, 70.0), "1:00 a banner, 1:07 a menu");
        assert_eq!(fix("0:59 a banner", 60.0, 70.0), "0:59 a banner");
        assert_eq!(fix("3:16 it starts, a timer at 0:05", 170.0, 230.0), "3:16 it starts, a timer at 0:05");
        assert_eq!(fix("0:45 a long way from the part", 300.0, 310.0), "0:45 a long way from the part");
        assert_eq!(fix("the sign says \"0:05\"", 60.0, 70.0), "the sign says \"0:05\"");
        assert_eq!(whole_times("0:04 end".into(), 0.0, None), "0:04 end");
        assert_eq!(part_note(None, None), "");
        assert!(part_note(Some(90.0), None).starts_with("You get only the part from 1:30 to the end of"));
    }

    fn job(target: &str, question: Option<&str>) -> Job {
        let kind = if target.contains("://") { Kind::Url(target.into()) } else { Kind::File(PathBuf::from(target)) };
        Job {
            kind,
            key: target.into(),
            lo: None,
            hi: None,
            at: Vec::new(),
            full: false,
            text: false,
            lang: None,
            local: false,
            local_audio: false,
            count: None,
            question: question.map(String::from),
            fps: None,
            frames: false,
        }
    }

    #[test]
    fn a_question_goes_to_the_words_first_and_sound_that_stays_here_is_never_sent() {
        let (tube, tok) = ("https://youtu.be/abcdefgh", "https://www.tiktok.com/@a/video/1");
        let way = |words, video| Ways { words, video };
        assert_eq!(ways(&job(tube, Some("why?"))), way(true, true));
        assert_eq!(ways(&job(tube, None)), way(false, true));
        assert_eq!(ways(&Job { text: true, ..job(tube, Some("why?")) }), way(false, true));
        assert_eq!(ways(&Job { frames: true, ..job(tube, Some("why?")) }), way(false, false));
        assert_eq!(ways(&Job { local: true, local_audio: true, ..job(tube, Some("why?")) }), way(false, false));
        let quiet = |target: &str, q: Option<&str>| ways(&Job { local_audio: true, ..job(target, q) });
        assert_eq!(quiet(tube, Some("why?")), way(true, true), "only the link goes out");
        assert_eq!(quiet(tube, None), way(false, false));
        assert_eq!(quiet(tok, Some("why?")), way(true, false));
        assert_eq!(quiet("clip.mp4", Some("why?")), way(true, false));
    }

    #[test]
    fn a_blocked_link_may_be_opened_by_the_model_unless_all_stays_here() {
        let tube = "https://youtu.be/abcdefgh";
        assert!(by_link(&Job { local_audio: true, ..job(tube, None) }));
        assert!(!by_link(&Job { local: true, ..job(tube, None) }));
        assert!(!by_link(&Job { frames: true, ..job(tube, None) }), "a model gives no frames");
        assert!(!by_link(&job("https://www.tiktok.com/@a/video/1", None)));
        assert!(!by_link(&job("clip.mp4", None)));
    }

    #[test]
    fn an_empty_page_is_not_taken_for_the_video() {
        let dir = std::env::temp_dir().join(format!("wisply-meta-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let tube = job("https://youtu.be/abcdefgh", None);
        let kept = |title: Value| {
            let meta = json!({"title": title, "duration": null, "at": wisply_memory::now()});
            fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
            scenes::stored_meta(&tube, &dir).is_some()
        };
        assert!(!kept(Value::Null));
        assert!(kept(json!("Shop")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_words_are_asked_only_when_something_is_said() {
        let heard =
            |text: &str| Heard { segs: vec![(65.0, text.into())], lang: "en".into(), engine: "captions".into() };
        let asks = job("https://youtu.be/abcdefgh", Some("what is the price?"));
        assert!(words_prompt(&asks, "Shop", &heard("[Music]")).is_none());
        assert!(words_prompt(&asks, "Shop", &heard("too few words")).is_none());
        let prompt = words_prompt(&asks, "Shop", &heard(&"word ".repeat(WORDS_MIN))).unwrap();
        assert!(
            prompt.contains("Question: what is the price?") && prompt.contains("Title: Shop\n1:05 word"),
            "{prompt}"
        );
        assert!(words_prompt(&Job { hi: Some(30.0), ..asks }, "Shop", &heard(&"word ".repeat(40))).is_none());
        assert!(wants_picture("PICTURE") && wants_picture(" **PICTURE**."));
        assert!(!wants_picture("The picture shows a price of 5 at 1:05"));
    }

    #[test]
    fn old_videos_go_but_their_words_and_answers_stay() {
        let dir = std::env::temp_dir().join(format!("wisply-drop-{}", std::process::id()));
        fs::create_dir_all(dir.join("a-all")).unwrap();
        for name in ["video.mp4", "meta.json", scenes::WORDS, "answer-1.txt", "a-all/x.ogg"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        drop_files(&dir);
        let mut left: Vec<String> =
            fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, vec!["answer-1.txt", scenes::WORDS]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_skim_ends_with_a_sentence_when_one_ends() {
        let rest = " and more words that go on".repeat(8);
        let first = "This is a first sentence that is long enough to be kept here.";
        assert_eq!(opening(&format!("{first}{rest}")), first);
        assert!(opening(&format!("Short. {rest}")).ends_with(" ..."));
        assert!(opening(&format!("version 2.5{rest}")).ends_with(" ..."));
        assert_eq!(opening("all of it"), "all of it");
    }

    #[test]
    fn youtube_links_and_transcripts_read_like_2x() {
        assert_eq!(
            youtube("https://youtu.be/abcdefgh?t=3").as_deref(),
            Some("https://www.youtube.com/watch?v=abcdefgh")
        );
        assert_eq!(
            youtube("https://m.youtube.com/shorts/xyz123_-").as_deref(),
            Some("https://www.youtube.com/watch?v=xyz123_-")
        );
        assert_eq!(
            youtube("https://www.youtube.com/watch?list=1&v=QQQQQQ").as_deref(),
            Some("https://www.youtube.com/watch?v=QQQQQQ")
        );
        assert!(youtube("https://vimeo.com/123").is_none());
        let segs: Vec<(f64, String)> =
            vec![(0.0, "a b c".into()), (2.0, "b c d".into()), (40.0, "[Music]".into()), (41.0, "later".into())];
        assert_eq!(paragraphs(&segs, 0.0, None, 30.0), vec![(0.0, "a b c d".into()), (41.0, "later".into())]);
        assert_eq!(transcript(&segs, 0.0, None, 100), ("0:00 a b c d\n0:41 later".into(), None));
        let long: Vec<(f64, String)> = (0..40).map(|i| (f64::from(i) * 30.0, "word ".repeat(40))).collect();
        let (skim, window) = transcript(&long, 0.0, None, 600);
        assert!(window.is_some_and(|w| w > 30.0) && skim.lines().all(|l| l.ends_with(" ...")), "{skim}");
        assert_eq!(mime(Path::new("a.MOV")), "video/quicktime");
    }
}
