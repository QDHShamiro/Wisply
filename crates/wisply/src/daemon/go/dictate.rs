//! Speech into a text field: live words while the user talks, each sentence once more by Whisper on this PC.
//! The sound stays in memory and is gone with the talk.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::local::{self, Kind, Why};
use super::super::media::multipart;
use super::ears::{self, Piece};
use crate::voice::{ASR_RATE, AUDIO_RATE, AudioKind, clean, record, wav};

const NEXT_WAIT: Duration = Duration::from_secs(3);
const NEXT_LOOK: Duration = Duration::from_millis(30);
/// The microphone closes when no window asks for the text any more.
const LEFT: Duration = Duration::from_secs(6);
const QUIET: Duration = Duration::from_secs(60);
const MAX_TALK: Duration = Duration::from_secs(600);
const WRITE_WAIT: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(1);
const SECOND: usize = ASR_RATE as usize * 2;
/// Whisper understands a bit of a sentence badly, so it waits for the next one.
const PASS_MIN: usize = SECOND * 2;
const PASS_MAX: usize = SECOND * 25;
/// Whisper reads 50 frames a second and takes as long for silence as for words, so it only gets what was said.
const FRAMES: usize = 50;
const FRAMES_SPARE: usize = 192;
const FRAMES_MIN: usize = 384;
const FRAMES_MAX: usize = 1500;
const FILE: &str = "WISPLY_MIC_FILE";
const WAV_HEAD: usize = 44;
const FILE_STEP: Duration = Duration::from_millis(20);

struct Talk {
    id: u64,
    rev: u64,
    state: &'static str,
    note: String,
    stop: bool,
    parts: Vec<String>,
    live: String,
    asked: Instant,
    spoke: Instant,
}

static LAST: AtomicU64 = AtomicU64::new(0);
static TALK: Mutex<Option<Talk>> = Mutex::new(None);

struct Pass {
    first: usize,
    last: usize,
    pcm: Vec<u8>,
}

fn small(block: &[f32]) -> Vec<u8> {
    let step = (AUDIO_RATE / ASR_RATE).max(1) as usize;
    let mono: Vec<f32> = block.as_chunks::<2>().0.iter().map(|[l, r]| f32::midpoint(*l, *r)).collect();
    mono.chunks(step)
        .flat_map(|c| {
            let v = c.iter().sum::<f32>() / c.len() as f32;
            ((v.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16).to_le_bytes()
        })
        .collect()
}

/// Nothing when another talk has begun.
fn with<R>(id: u64, act: impl FnOnce(&mut Talk) -> R) -> Option<R> {
    let mut slot = TALK.lock().unwrap_or_else(PoisonError::into_inner);
    slot.as_mut().filter(|t| t.id == id).map(act)
}

fn change(id: u64, act: impl FnOnce(&mut Talk)) -> bool {
    with(id, |t| {
        act(t);
        t.rev += 1;
    })
    .is_some()
}

fn goes_on(id: u64) -> bool {
    with(id, |t| !t.stop && t.asked.elapsed() < LEFT && t.spoke.elapsed() < QUIET).unwrap_or(false)
}

fn from_file(path: &str, id: u64, send: &Sender<Vec<u8>>) -> Result<(), String> {
    let sound = std::fs::read(path).map_err(|e| e.to_string())?;
    change(id, |t| t.state = "hear");
    for block in sound.get(WAV_HEAD..).unwrap_or_default().chunks(SECOND / 50) {
        if !goes_on(id) || send.send(block.to_vec()).is_err() {
            break;
        }
        thread::sleep(FILE_STEP);
    }
    Ok(())
}

fn listen(id: u64, send: &Sender<Vec<u8>>) -> Result<(), String> {
    if let Ok(path) = std::env::var(FILE) {
        return from_file(&path, id, send);
    }
    let t0 = Instant::now();
    let mut open = false;
    record(&AudioKind::Mic, "", 2, |block| {
        if !open {
            open = true;
            change(id, |t| t.state = "hear");
        }
        send.send(small(block)).is_ok() && goes_on(id) && t0.elapsed() < MAX_TALK
    })
}

fn frames(bytes: usize) -> usize {
    (bytes * FRAMES / SECOND + FRAMES_SPARE).clamp(FRAMES_MIN, FRAMES_MAX)
}

/// The text and its language, both empty when there were no words in the sound.
fn whisper(url: &str, pcm: &[u8], lang: &str) -> Result<(String, String), String> {
    let frames = frames(pcm.len()).to_string();
    let fields = [("response_format", "verbose_json"), ("language", lang), ("audio_ctx", &frames)];
    let (body, kind) = multipart(&fields, "talk.wav", &wav(pcm));
    let mut got = ureq::post(format!("{url}/v1/audio/transcriptions"))
        .config()
        .timeout_global(Some(WRITE_WAIT))
        .build()
        .header("Content-Type", kind)
        .send(&body[..])
        .map_err(|e| e.to_string())?;
    let told = got.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&told).map_err(|e| e.to_string())?;
    let text = v["text"].as_str().ok_or("the speech model sent no text")?;
    let text = clean(&text.split_whitespace().collect::<Vec<_>>().join(" "), "");
    let lang = if text.is_empty() { "" } else { v["detected_language"].as_str().unwrap_or("") };
    Ok((text, lang.to_string()))
}

/// Starts the model. One that fell over at the start gets a second try: on a full PC that is often enough.
fn wake(home: &Path) -> Result<String, Why> {
    local::asked();
    match local::ensure(home, Kind::Asr) {
        Err(Why::Failed(first)) => {
            eprintln!("wisply daemon: microphone: {first}, trying once more");
            thread::sleep(AGAIN);
            local::ensure(home, Kind::Asr)
        }
        other => other,
    }
}

fn why_not(why: &Why) -> &'static str {
    match why {
        Why::Gaming => "game",
        Why::NotInstalled => "rough",
        Why::Failed(text) => {
            eprintln!("wisply daemon: microphone: {text}");
            "down"
        }
    }
}

/// Takes together what waits, so that a slow PC catches up.
fn next_pass(waiting: &Receiver<Pass>, kept: &mut Option<Pass>) -> Option<Pass> {
    let mut pass = kept.take().or_else(|| waiting.recv().ok())?;
    loop {
        let next = if pass.pcm.len() < PASS_MIN { waiting.recv().ok() } else { waiting.try_recv().ok() };
        let Some(next) = next else { return Some(pass) };
        if pass.pcm.len() + next.pcm.len() > PASS_MAX {
            *kept = Some(next);
            return Some(pass);
        }
        pass.last = next.last;
        pass.pcm.extend(next.pcm);
    }
}

fn write(home: &Path, id: u64, waiting: &Receiver<Pass>) {
    let mut url = match wake(home) {
        Ok(url) => url,
        Err(why) => {
            change(id, |t| t.note = why_not(&why).into());
            return;
        }
    };
    local::flight(home, Kind::Asr, true);
    let (mut lang, mut kept) = (String::from("auto"), None);
    while let Some(pass) = next_pass(waiting, &mut kept) {
        if with(id, |_| ()).is_none() {
            break;
        }
        local::asked();
        let got = whisper(&url, &pass.pcm, &lang).or_else(|first| {
            eprintln!("wisply daemon: microphone: {first}, trying once more");
            url = wake(home).map_err(|why| why_not(&why))?;
            whisper(&url, &pass.pcm, &lang).map_err(|e| why_not(&Why::Failed(e)))
        });
        let (text, told) = match got {
            Ok(got) => got,
            Err(note) => {
                change(id, |t| t.note = note.into());
                continue;
            }
        };
        if text.is_empty() {
            continue;
        }
        if !told.is_empty() {
            lang = told;
        }
        change(id, |t| put(&mut t.parts, &pass, text));
    }
    local::flight(home, Kind::Asr, false);
}

fn put(parts: &mut [String], pass: &Pass, text: String) {
    for part in &mut parts[pass.first..=pass.last] {
        part.clear();
    }
    parts[pass.first] = text;
}

fn hear(home: &Path, id: u64, blocks: &Receiver<Vec<u8>>, out: &Sender<Pass>) {
    let mut take = |piece| {
        change(id, |t| match piece {
            Piece::Live(text) => {
                if t.live != text {
                    t.spoke = Instant::now();
                }
                t.live = text;
            }
            Piece::Sentence(text, pcm) => {
                t.live.clear();
                t.spoke = Instant::now();
                t.parts.push(text);
                let at = t.parts.len() - 1;
                let _ = out.send(Pass { first: at, last: at, pcm });
            }
        });
    };
    if ears::ready(home) && ears::dictate(home, blocks, &mut take).is_ok() {
        return;
    }
    let mut pcm = Vec::new();
    while let Ok(block) = blocks.recv() {
        with(id, |t| t.spoke = Instant::now());
        pcm.extend(block);
    }
    take(Piece::Sentence(String::new(), pcm));
}

fn run(home: &Path, id: u64) {
    let (send, blocks) = mpsc::channel();
    let (out, waiting) = mpsc::channel();
    thread::scope(|s| {
        s.spawn(move || {
            let heard = listen(id, &send);
            change(id, |t| {
                t.state = "tidy";
                if let Err(why) = heard {
                    (t.state, t.note) = ("failed", why);
                }
            });
        });
        s.spawn(move || write(home, id, &waiting));
        hear(home, id, &blocks, &out);
        drop(out);
    });
    change(id, |t| {
        if t.state != "failed" {
            t.state = "done";
        }
    });
}

fn words(t: &Talk) -> String {
    t.parts.iter().chain([&t.live]).filter(|p| !p.is_empty()).map(String::as_str).collect::<Vec<_>>().join(" ")
}

pub fn start(home: &Path) -> Result<Value, String> {
    if !ears::ready(home) && !local::get::installed(home, Kind::Asr) {
        return Err("speech is not set up on this PC yet. In a terminal: wisply local get --only asr".into());
    }
    let now = Instant::now();
    let id = {
        let mut slot = TALK.lock().unwrap_or_else(PoisonError::into_inner);
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let (note, parts, live) = (String::new(), Vec::new(), String::new());
        *slot = Some(Talk { id, rev: 1, state: "open", note, stop: false, parts, live, asked: now, spoke: now });
        id
    };
    let live = ears::ready(home);
    let home = home.to_path_buf();
    thread::Builder::new().name("dictate".into()).spawn(move || run(&home, id)).map_err(|e| e.to_string())?;
    Ok(json!({"id": id, "live": live}))
}

pub fn next(id: u64, rev: u64) -> Value {
    let until = Instant::now() + NEXT_WAIT;
    loop {
        let told = with(id, |t| {
            t.asked = Instant::now();
            let new = t.rev != rev || t.asked > until;
            new.then(|| json!({"rev": t.rev, "state": t.state, "note": t.note, "text": words(t)}))
        });
        match told {
            None => return json!({"rev": rev, "state": "gone", "note": "", "text": ""}),
            Some(Some(v)) => return v,
            Some(None) => thread::sleep(NEXT_LOOK),
        }
    }
}

/// Dropped is a talk nobody wants the text of.
pub fn stop(id: u64, dropped: bool) {
    with(id, |t| t.stop = true);
    if dropped {
        TALK.lock().unwrap_or_else(PoisonError::into_inner).take_if(|t| t.id == id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(at: usize, seconds: usize) -> Pass {
        Pass { first: at, last: at, pcm: vec![0; SECOND * seconds] }
    }

    #[test]
    fn short_bits_wait_for_the_next_and_a_long_queue_goes_in_parts() {
        let (send, waiting) = mpsc::channel();
        for (at, seconds) in [1, 6, 15, 9].into_iter().enumerate() {
            send.send(pass(at, seconds)).unwrap();
        }
        drop(send);
        let mut kept = None;
        let all: Vec<_> = std::iter::from_fn(|| next_pass(&waiting, &mut kept))
            .map(|p| (p.first, p.last, p.pcm.len() / SECOND))
            .collect();
        assert_eq!(all, [(0, 2, 22), (3, 3, 9)]);
    }

    #[test]
    fn a_better_text_takes_the_place_of_all_its_sentences() {
        let mut parts: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        put(&mut parts, &pass(0, 1), "A.".into());
        assert_eq!(parts, ["A.", "b", "c"]);
        put(&mut parts, &Pass { first: 1, last: 2, pcm: Vec::new() }, "B c.".into());
        assert_eq!(parts, ["A.", "B c.", ""]);
    }

    #[test]
    fn a_model_that_is_gone_is_an_error_and_not_silence() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(whisper(&format!("http://127.0.0.1:{port}"), &[0; 64], "auto").is_err());
        assert_eq!(why_not(&Why::Failed("x".into())), "down");
        assert_eq!(why_not(&Why::Gaming), "game");
    }

    #[test]
    fn whisper_gets_a_window_as_long_as_the_talk() {
        assert_eq!(frames(SECOND), FRAMES_MIN);
        assert_eq!(frames(SECOND * 10), 692);
        assert_eq!(frames(SECOND * 60), FRAMES_MAX);
    }
}
