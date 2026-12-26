//! One call for a video. The pictures and the words are read side by side, and whoever asked looks at them himself. A
//! cloud model only opens a link that cannot be loaded here.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::thread;
use std::time::{Duration, Instant};

use image::DynamicImage;
use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::super::channels::ledger;
use super::super::doctor::ytdlp;
use super::super::hosts::lock;
use super::cache::{folder, gate};
use super::find::{self, Spot};
use super::gemini;
use super::halves::{self, Patience};
use super::listen::Heard;
use super::look::Area;
use super::page;
use super::scan::Video;
use super::scenes::{self, SHORT_S, Seen};
use super::tell::Story;
use super::tools::{self, clock, moved, times_in};
use super::words;

const AT_ONCE: usize = 8;
/// Agents give a call about a minute, and the shell of Claude Code ends one after two.
const PATIENCE: Duration = Duration::from_secs(45);
const WANTED_PATIENCE: Duration = Duration::from_secs(90);
/// After a slow page both halves still get this long.
const LEAST_PATIENCE: Duration = Duration::from_secs(20);
/// Captions are there in a second or two. Without them a model has to listen first, and the pictures go ahead.
const CAPTIONS_PATIENCE: Duration = Duration::from_secs(20);
const CLIP_PATIENCE: Duration = Duration::from_secs(12);
const LONG_PATIENCE: Duration = Duration::from_secs(4);
const LATE: &str = "still loading, the same command in a minute has it";
/// A spot is looked at from a little before its first word on.
const BEFORE_S: f64 = 1.0;
const GEMINI_MAX_S: f64 = 2700.0;
const ANSWER: &str = "answer-";
const DESCRIBE: &str = "Describe this video for someone who cannot see or hear it. Plain text, no tables. Sections: \
Summary (2-3 sentences). Scenes: one line each, starting with its time as minutes:seconds, for example 2:41. \
Text on screen: the important text with its time. Speech: the key things said with their time. Under 350 words.";
const ASK: &str = "Answer the question about this video completely but compactly. Cite times as minutes:seconds, for \
example 2:41. Plain text.\nQuestion: ";
/// How far a time may lie outside the part and still belong to it.
const SLACK_S: f64 = 2.0;

static YOUTUBE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^https?://(?:www\.|m\.)?(?:youtube\.com/(?:watch\?(?:.*&)?v=|shorts/|live/)|youtu\.be/)([\w-]{6,})",
    )
    .expect("youtube")
});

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
    /// One motion picture by picture.
    pub slow: bool,
    pub region: Option<Area>,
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

impl Job {
    pub fn of(kind: Kind, key: impl Into<String>) -> Job {
        Job {
            kind,
            key: key.into(),
            lo: None,
            hi: None,
            at: Vec::new(),
            slow: false,
            region: None,
            full: false,
            text: false,
            lang: None,
            local: false,
            local_audio: false,
            count: None,
            question: None,
            fps: None,
            frames: false,
        }
    }

    pub fn is_link(&self) -> bool {
        matches!(self.kind, Kind::Url(_))
    }

    /// True for a call that names the pictures it wants.
    fn names_pictures(&self) -> bool {
        !self.at.is_empty() || self.slow || self.region.is_some() || self.fps.is_some()
    }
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

/// The link of a call that a model can still serve when the video cannot be loaded, whatever the reason: it opens
/// YouTube by itself, and nothing is sent but the link.
fn open_link(job: &Job) -> Option<String> {
    let Kind::Url(url) = &job.kind else { return None };
    if job.frames || job.local || job.names_pictures() { None } else { youtube(url) }
}

pub fn by_link(job: &Job) -> bool {
    open_link(job).is_some()
}

fn prompt_of(job: &Job) -> String {
    let ask = job.question.as_deref().map_or(DESCRIBE.to_string(), |q| format!("{ASK}{}", wisply_memory::scrub(q)));
    part_note(job.lo, job.hi) + &ask
}

/// What a model says that opens the link by itself.
fn told_by_model(home: &Path, job: &Job, dir: &Path, link: &str) -> Result<Vec<String>, Fail> {
    let dur = page::stored_meta(job, dir).and_then(|m| m["duration"].as_f64()).unwrap_or(0.0);
    if job.hi.unwrap_or(f64::MAX).min(dur) - job.lo.unwrap_or(0.0) > GEMINI_MAX_S {
        return Err(Fail::hint("too long for the model", "wisply watch <link> --from 10:00 --to 40:00"));
    }
    let g = gemini::gemini(home)?;
    let shape = format!("{:?}|{:?}|{:?}", job.lo, job.hi, job.lang);
    let memo = dir.join(format!("{ANSWER}{:016x}.txt", crate::hook::fnv(&[&prompt_of(job), &shape, &g.model])));
    let same = gate(&memo);
    let _same = lock(&same);
    let head = format!("[watch] {}", source(job));
    if let Some((by, text)) = fs::read_to_string(&memo).ok().as_deref().and_then(|t| t.split_once('\n')) {
        return Ok(vec![head, format!("answer ({by}, cached):"), text.to_string()]);
    }
    let mut part = gemini::linked(None, link);
    let mut cut = Map::new();
    for (key, at) in [("start_offset", job.lo), ("end_offset", job.hi)] {
        if let Some(at) = at {
            cut.insert(key.into(), json!(format!("{at}s")));
        }
    }
    if !cut.is_empty() {
        part["video_metadata"] = Value::Object(cut);
    }
    let a = g.ask(home, vec![part, json!({"text": prompt_of(job)})], job.text)?;
    let text = whole_times(a.text, job.lo.unwrap_or(0.0), job.hi);
    let by = format!("Gemini {}", a.model);
    let _ = fs::write(&memo, format!("{by}\n{text}"));
    Ok(vec![head, format!("answer ({by}, {} tokens, call {} today):", a.tokens, a.calls), text])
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

fn plain(f: &Fail) -> String {
    f.text().trim_start_matches("err: ").to_string()
}

fn run(home: &Path, job: &Job) -> Result<Done, Fail> {
    let dir = folder(home, job)?;
    let load = || {
        let busy = gate(&dir);
        let _busy = lock(&busy);
        let done = look(home, job, &dir);
        if job.is_link() {
            ytdlp::modernize(home);
        }
        ledger::note(home, "video", "frames", done.is_ok(), done.as_ref().err().map_or("", |f| f.msg.as_str()));
        done
    };
    let Some(link) = open_link(job) else { return load() };
    // YouTube wants a login, and nothing of this video is known from before
    let shut = tools::walled() && page::stored_meta(job, &dir).is_none();
    let why = match if shut { Err(tools::wall_fail()) } else { load() } {
        Ok(done) => return Ok(done),
        Err(why) => why,
    };
    let began = Instant::now();
    match told_by_model(home, job, &dir, &link) {
        Ok(mut lines) => {
            ledger::note(home, "video", "gemini", true, "");
            lines.push(format!("! no frames ({}): Gemini watched it instead, opening the link by itself", why.msg));
            Ok(Done { lines, sheet: None, steps: vec![step("model", began.elapsed())] })
        }
        Err(f) => {
            ledger::note(home, "video", "gemini", false, &f.msg);
            let mut done = if shut { load() } else { Err(why) };
            if let Err(last) = &mut done {
                last.msg = format!("{} (Gemini: {})", last.msg, plain(&f));
            }
            done
        }
    }
}

fn step(name: &str, took: Duration) -> (String, u64) {
    (name.to_string(), u64::try_from(took.as_millis()).unwrap_or(u64::MAX))
}

/// A video with its page, for the threads that may go on after the call.
struct Reading {
    home: PathBuf,
    job: Job,
    meta: Value,
    dir: PathBuf,
    lo: f64,
    hi: Option<f64>,
}

impl Reading {
    fn video(&self) -> Video<'_> {
        Video { home: &self.home, job: &self.job, meta: &self.meta, dir: &self.dir }
    }

    fn sound(&self) -> Result<Heard, Fail> {
        words::speech(&self.video(), self.lo, self.hi)
    }

    /// The pictures with the text on them. It is read right after they are there, beside the work on the sound.
    fn sight(&self, parts: &[(f64, f64)]) -> Result<(Seen, Vec<String>), Fail> {
        let seen = scenes::pictures(&self.video(), self.lo, self.hi, parts)?;
        let text =
            if seen.readable { scenes::read_text(&seen.tiles, !self.job.full && !self.job.text) } else { Vec::new() };
        Ok((seen, text))
    }

    /// How long each half is waited for once the other one is there.
    fn patience(&self, began: Instant) -> Patience {
        let left = |all: Duration| all.saturating_sub(began.elapsed()).max(LEAST_PATIENCE);
        let job = &self.job;
        let span = self.hi.map_or(f64::MAX, |hi| hi - self.lo);
        let written =
            self.dir.join(words::WORDS).is_file() || self.meta["subs"].as_object().is_some_and(|s| !s.is_empty());
        let sound = match () {
            () if job.question.is_some() || job.full => left(WANTED_PATIENCE),
            () if written => CAPTIONS_PATIENCE,
            () if span <= SHORT_S => CLIP_PATIENCE,
            () => LONG_PATIENCE,
        };
        let wanted = job.frames || job.text || job.names_pictures();
        Patience { sound, sight: left(if wanted { WANTED_PATIENCE } else { PATIENCE }) }
    }
}

type Sight = Result<(Seen, Vec<String>), Fail>;
type Sound = Result<Heard, Fail>;

fn look(home: &Path, job: &Job, dir: &Path) -> Result<Done, Fail> {
    let began = Instant::now();
    let meta = page::meta_of(home, job, dir)?;
    let mut steps = vec![step("page", began.elapsed())];
    let dur = meta["duration"].as_f64().unwrap_or(0.0);
    let lo = job.lo.unwrap_or(0.0).max(0.0);
    let hi = [job.hi, Some(dur)].into_iter().flatten().filter(|x| *x > 0.0).reduce(f64::min);
    let live = dur <= 0.0 && meta["is_live"].as_bool() == Some(true);
    let all = Arc::new(Reading { home: home.into(), job: job.clone(), meta, dir: dir.into(), lo, hi });
    let (sound, sight, spots) = if live {
        let (seen, heard) = scenes::live(&all.video())?;
        let text = scenes::read_text(&seen.tiles, true);
        (Some(heard).filter(|_| !job.frames), Ok((seen, text)), Vec::new())
    } else {
        read(&all, began, &mut steps)
    };
    let mut notes = Vec::new();
    let heard = sound.and_then(|got| got.map_err(|f| notes.push(format!("sound: {}", plain(&f)))).ok());
    let (seen, text) = match sight {
        Ok((seen, text)) => {
            notes.extend(seen.note.clone().map(|n| format!("frames: {n}")));
            (Some(seen), text)
        }
        // nothing of the video could be read
        Err(f) if heard.is_none() => {
            let more: String = notes.iter().map(|n| format!(" ({n})")).collect();
            return Err(Fail { msg: f.msg.clone() + &more, ..f });
        }
        Err(f) => {
            notes.push(format!("frames: {}", plain(&f)));
            (None, Vec::new())
        }
    };
    if job.question.is_some() && spots.is_empty() && !job.names_pictures() && heard.is_some() {
        notes.push("nothing is said about that: the whole video instead".into());
    }
    let mut done = Story { job, meta: &all.meta, seen, text, heard, spots, lo, hi, notes }.told();
    done.steps = steps;
    Ok(done)
}

/// Both halves of a video. The sound is `None` when nobody wants it.
fn read(all: &Arc<Reading>, began: Instant, steps: &mut Vec<(String, u64)>) -> (Option<Sound>, Sight, Vec<Spot>) {
    let job = &all.job;
    let (ears, eyes) = (gate(&all.dir.join("sound")), gate(&all.dir.join("sight")));
    let (mine, same) = (all.clone(), all.clone());
    let sound = move || mine.sound();
    let patience = all.patience(began);
    let late = || Err(Fail::new(LATE));
    let mut took = |name: &str, half: Option<Duration>| steps.extend(half.map(|t| step(name, t)));
    // where a question is spoken of is known only after the words are there
    if let Some(question) = job.question.as_deref().filter(|_| !job.names_pictures()) {
        let heard = halves::one((ears, sound), patience.sound);
        took("sound", heard.as_ref().map(|h| h.1));
        let heard = heard.map_or_else(late, |h| h.0);
        let spots =
            heard.as_ref().map(|h| find::spots(&all.home, question, &h.segs, all.lo, all.hi)).unwrap_or_default();
        let parts: Vec<(f64, f64)> = spots.iter().map(|s| ((s.lo - BEFORE_S).max(all.lo), s.hi + BEFORE_S)).collect();
        let seen = halves::one((eyes, move || same.sight(&parts)), patience.sight);
        took("frames", seen.as_ref().map(|s| s.1));
        return (Some(heard), seen.map_or_else(late_sight, |s| s.0), spots);
    }
    let sight = move || same.sight(&[]);
    if job.frames {
        let seen = halves::one((eyes, sight), patience.sight);
        took("frames", seen.as_ref().map(|s| s.1));
        return (None, seen.map_or_else(late_sight, |s| s.0), Vec::new());
    }
    let (heard, seen) = halves::read((ears, sound), (eyes, sight), &patience);
    took("sound", heard.as_ref().map(|h| h.1));
    took("frames", seen.as_ref().map(|s| s.1));
    (Some(heard.map_or_else(late, |h| h.0)), seen.map_or_else(late_sight, |s| s.0), Vec::new())
}

fn late_sight() -> Sight {
    Err(Fail::new(LATE))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn job(target: &str) -> Job {
        let kind = if target.contains("://") { Kind::Url(target.into()) } else { Kind::File(PathBuf::from(target)) };
        Job::of(kind, target)
    }

    #[test]
    fn a_blocked_link_may_be_opened_by_the_model_unless_all_stays_here() {
        let tube = "https://youtu.be/abcdefgh";
        assert!(by_link(&Job { local_audio: true, ..job(tube) }), "only the link goes out");
        assert!(!by_link(&Job { local: true, ..job(tube) }));
        for frames in [
            Job { frames: true, ..job(tube) },
            Job { at: vec![1.0], ..job(tube) },
            Job { slow: true, lo: Some(1.0), ..job(tube) },
        ] {
            assert!(!by_link(&frames), "a model gives no frames");
        }
        assert!(!by_link(&job("https://www.tiktok.com/@a/video/1")));
        assert!(!by_link(&job("clip.mp4")));
    }

    #[test]
    fn captions_are_waited_for_and_a_long_video_without_them_shows_its_pictures_first() {
        let sound = |subs: Value, hi: f64, job: Job| {
            let meta = json!({"subs": subs});
            let r = Reading { home: "no-home".into(), job, meta, dir: "no-dir".into(), lo: 0.0, hi: Some(hi) };
            r.patience(Instant::now()).sound
        };
        let tube = || job("https://youtu.be/abcdefgh");
        assert_eq!(sound(json!({"en": "x"}), 900.0, tube()), CAPTIONS_PATIENCE);
        assert_eq!(sound(json!({}), 900.0, tube()), LONG_PATIENCE);
        assert_eq!(sound(json!({}), 40.0, tube()), CLIP_PATIENCE);
        assert!(sound(json!({}), 900.0, Job { question: Some("why?".into()), ..tube() }) > PATIENCE);
    }

    #[test]
    fn youtube_links_are_known_in_every_form() {
        for (url, id) in [
            ("https://youtu.be/abcdefgh?t=3", "abcdefgh"),
            ("https://m.youtube.com/shorts/xyz123_-", "xyz123_-"),
            ("https://www.youtube.com/watch?list=1&v=QQQQQQ", "QQQQQQ"),
        ] {
            assert_eq!(youtube(url), Some(format!("https://www.youtube.com/watch?v={id}")));
        }
        assert!(youtube("https://vimeo.com/123").is_none());
    }
}
