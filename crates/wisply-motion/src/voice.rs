//! Spoken lines: `say` turns text into a voice, on this PC or through a
//! service with the user's own key. Every line is kept next to the project
//! with the time of each word, so it is made once and captions need no
//! speech recognition.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use clap::Args;
use motion_ai::transcript::{Word, whisper_available};
use motion_core::{Clip, Project, Track, TrackKind};
use motion_media::{fetch, proc};
use motion_vision::models::check_file;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::setup_whisper::folder_with;
use crate::sound::Sound;
use crate::store::{Doc, media_ref};

pub(crate) const DIR: &str = "voice";
const RATE: u32 = 16_000;
/// Loudest sample of a spoken line in the mix.
const PEAK: f32 = 0.8;

/// Speak a line and put it into the video. Voices on this PC: f1 to f5
/// (women) and m1 to m5 (men) in 31 languages (200 MB once),
/// qwen or qwen:ryan (most natural, 1.3 GB). With an own
/// key: gemini:Kore (GEMINI_API_KEY, free tier), elevenlabs:<voice id>
/// (ELEVENLABS_API_KEY), openai:nova (OPENAI_API_KEY, costs money, needs
/// --paid). Captions of it: `captions`.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct SayArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    pub text: String,
    /// Voice, default f1.
    #[arg(long)]
    pub voice: Option<String>,
    /// Second it starts at (default: after the last spoken line).
    #[arg(long)]
    pub at: Option<f64>,
    /// Language code (default: guessed, German or English).
    #[arg(long)]
    pub lang: Option<String>,
    /// How fast, 1 = normal.
    #[arg(long)]
    pub speed: Option<f64>,
    /// The user agreed to pay for it.
    #[arg(long)]
    #[serde(default)]
    pub paid: bool,
}

pub(crate) struct Pin {
    pub url: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

const CRISP: &str = "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.61";

/// The speech program (CrispASR, MIT); `gpu` takes the build that can use
/// the graphics card.
fn program(os: &str, arch: &str, gpu: bool) -> Option<(&'static str, u64, &'static str)> {
    Some(match (os, arch, gpu) {
        ("windows", "x86_64", false) => (
            "crispasr-windows-x86_64-cpu.zip",
            10_057_571,
            "35dcb2920a5b0f8f2f9c4f70245baa3ba02b3ad67658e6415273898bb9ae7dee",
        ),
        ("windows", "x86_64", true) => (
            "crispasr-windows-x86_64-vulkan.zip",
            38_348_609,
            "528de6bcf1c98691a7c6900ab2599c194725b62613b77429ea534b43b70a8071",
        ),
        ("linux", "x86_64", false) => (
            "crispasr-linux-x86_64.tar.gz",
            46_010_891,
            "f1ada06d9b60820d5367df9b1b4f53aca3197000c2228821a9faa93cc8de474b",
        ),
        ("linux", "x86_64", true) => (
            "crispasr-linux-x86_64-vulkan.tar.gz",
            73_376_746,
            "479b57c950200bd191a06682e1b08a46b99c21768c23bc0984a88ca9a20b33c3",
        ),
        ("linux", "aarch64", _) => (
            "crispasr-linux-arm64.tar.gz",
            30_906_736,
            "fb5bf3d8f1e7f31d6975a41fb6d03a27859d27018e195eee296d90b182ffa00c",
        ),
        ("macos", "aarch64", _) => (
            "crispasr-macos-arm64.tar.gz",
            19_436_865,
            "d01952d298a0e9f865b0bb73fb83996acc9e54119445e6582405fdc6068f3e5e",
        ),
        ("macos", _, _) => (
            "crispasr-macos-x86_64.tar.gz",
            20_039_007,
            "d6b3e562658f5e87e3ca7925cce2685f22867e7545665e671523013403de6409",
        ),
        _ => return None,
    })
}

const SMALL: Pin = Pin {
    url: "https://huggingface.co/cstr/supertonic-3-GGUF/resolve/48637a734ddbb66b9f3032313cf0535a0c753d97/supertonic3-f16.gguf",
    file: "supertonic3-f16.gguf",
    bytes: 200_332_512,
    sha256: "46d3fed1cfd60bd631cdd9f618426c5c072f92b8fed3b0c3fdedf6e43869ceff",
};
const QWEN: Pin = Pin {
    url: "https://huggingface.co/cstr/qwen3-tts-0.6b-customvoice-GGUF/resolve/29094dcb46f19b0898616aa9aeb876aa9aa6e086/qwen3-tts-12hz-0.6b-customvoice-q8_0.gguf",
    file: "qwen3-tts-12hz-0.6b-customvoice-q8_0.gguf",
    bytes: 967_980_192,
    sha256: "5227dcbc4df7c5533341d111cc469fa491a48e722b23dd10f553181b52dff2d9",
};
const QWEN_CODEC: Pin = Pin {
    url: "https://huggingface.co/cstr/qwen3-tts-tokenizer-12hz-GGUF/resolve/344e279551177654762e5c7d39e217834325f222/qwen3-tts-tokenizer-12hz.gguf",
    file: "qwen3-tts-tokenizer-12hz.gguf",
    bytes: 358_453_280,
    sha256: "70dc95dbfdd9aa5d9d406236ff771d061bf17b0cda02a72513953355606e719b",
};
const QWEN_VOICES: &[&str] = &["ryan", "aiden", "vivian", "serena", "uncle_fu", "dylan", "eric", "ono_anna", "sohee"];

#[derive(Debug, Clone, PartialEq)]
enum Voice {
    Small(String),
    Qwen(String),
    Gemini(String),
    ElevenLabs(String),
    OpenAi(String),
}

impl Voice {
    fn parse(s: &str) -> Result<Voice> {
        let (kind, name) = s.split_once(':').unwrap_or((s, ""));
        let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
        let or = |d: &str| if name.is_empty() { d.to_string() } else { name.to_string() };
        let low = kind.to_lowercase();
        Ok(match low.as_str() {
            _ if !plain => bail!("'{name}' is no voice name"),
            "f1" | "f2" | "f3" | "f4" | "f5" | "m1" | "m2" | "m3" | "m4" | "m5" => Voice::Small(low.to_uppercase()),
            "qwen" => {
                let v = or("ryan").to_lowercase();
                if !QWEN_VOICES.contains(&v.as_str()) {
                    bail!("qwen has no voice '{v}' | {}", QWEN_VOICES.join(" "));
                }
                Voice::Qwen(v)
            }
            "gemini" => Voice::Gemini(or("Kore")),
            "elevenlabs" if !name.is_empty() => Voice::ElevenLabs(name.into()),
            "elevenlabs" => bail!("elevenlabs needs the id of a voice: elevenlabs:<voice id>"),
            "openai" => Voice::OpenAi(or("nova")),
            _ => bail!("no voice '{s}' | f1-f5 m1-m5 qwen gemini:Kore elevenlabs:<voice id> openai:nova"),
        })
    }
}

pub(crate) fn model(pin: &Pin) -> Result<PathBuf> {
    let home = fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?;
    let file = home.join("models").join(pin.file);
    if std::fs::metadata(&file).is_ok_and(|m| m.len() == pin.bytes) {
        return Ok(file);
    }
    get(pin.url, &file, pin.bytes, pin.sha256)?;
    Ok(file)
}

fn get(url: &str, file: &Path, bytes: u64, sha256: &str) -> Result<()> {
    fetch::download(url, file, bytes + (1 << 20))?;
    if let Err(e) = check_file(file, bytes, sha256) {
        let _ = std::fs::remove_file(file);
        bail!("the download was not what it should be and is deleted: {e:#}");
    }
    Ok(())
}

/// The speech program on this PC, downloaded the first time.
fn speaker(gpu: bool) -> Result<PathBuf> {
    const EXE: &str = if cfg!(windows) { "crispasr.exe" } else { "crispasr" };
    if let Some(p) = std::env::var_os("WISPLY_MOTION_SPEAKER").map(PathBuf::from).filter(|p| p.is_file()) {
        return Ok(p);
    }
    let (file, bytes, sha256) = program(std::env::consts::OS, std::env::consts::ARCH, gpu)
        .context("no voices for this system, use one with a key: gemini:Kore")?;
    unpacked(&format!("{CRISP}/{file}"), file, bytes, sha256, if gpu { "speaker-gpu" } else { "speaker" }, EXE)
}

/// The program `exe` out of the checked archive at `url`, kept in `folder`
/// of the home folder.
pub(crate) fn unpacked(url: &str, file: &str, bytes: u64, sha256: &str, folder: &str, exe: &str) -> Result<PathBuf> {
    let home = fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?;
    let dir = home.join(folder);
    if let Some(d) = folder_with(&dir, exe, 3) {
        return Ok(d.join(exe));
    }
    let stage = home.join(format!("{folder}.part-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&stage);
    let archive = stage.join(file);
    let done = get(url, &archive, bytes, sha256).and_then(|()| {
        let out = match proc::command("tar".into()).arg("-xf").arg(&archive).arg("-C").arg(&stage).output()? {
            o if !o.status.success() && file.ends_with(".zip") => {
                proc::command("unzip".into()).arg("-q").arg(&archive).arg("-d").arg(&stage).output()?
            }
            o => o,
        };
        if !out.status.success() {
            bail!("unpacking {file} failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        std::fs::remove_file(&archive)?;
        folder_with(&stage, exe, 3).with_context(|| format!("{exe} is missing in {file}"))?;
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&stage, &dir).with_context(|| format!("cannot write {}", dir.display()))
    });
    let _ = std::fs::remove_dir_all(&stage);
    done?;
    Ok(folder_with(&dir, exe, 3).with_context(|| format!("{exe} is gone"))?.join(exe))
}

fn local(voice: &Voice, text: &str, lang: &str, speed: f64, out: &Path) -> Result<()> {
    let _slot = proc::JobSlots::global().acquire();
    let mut c = proc::command(speaker(matches!(voice, Voice::Qwen(_)))?);
    match voice {
        Voice::Small(name) => {
            c.args(["--backend", "supertonic", "--voice", name, "--tts-speed", &format!("{speed:.3}")]);
            c.arg("-m").arg(model(&SMALL)?);
        }
        Voice::Qwen(name) => {
            c.args(["--backend", "qwen3-tts-customvoice", "--voice", name]).arg("-m").arg(model(&QWEN)?);
            c.arg("--codec-model").arg(model(&QWEN_CODEC)?);
        }
        _ => bail!("this voice does not speak on this PC"),
    }
    c.args(["-l", lang, "--seed", "7", "--tts"]).arg(text).arg("--tts-output").arg(out);
    let ran = c.output().context("cannot start the speech program")?;
    if !ran.status.success() || !out.is_file() {
        let err = String::from_utf8_lossy(&ran.stderr);
        bail!("the voice failed: {}", err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no words").trim());
    }
    Ok(())
}

pub(crate) fn key(name: &str) -> Result<String> {
    let k = std::env::var(name).unwrap_or_default();
    if k.trim().is_empty() || k.contains(['"', '\n', '\r', '\\']) {
        bail!(
            "this needs the user's own key in {name}, set as an environment variable | `setup list` shows what works without one"
        );
    }
    Ok(k.trim().into())
}

/// A request through curl. The key goes in by stdin, never on the command
/// line, where other programs could read it.
pub(crate) fn post(url: &str, header: &str, body: Option<&Value>) -> Result<Vec<u8>> {
    let mut file = tempfile::NamedTempFile::new()?;
    let mut c = proc::command("curl".into());
    c.args(["-sS", "--fail-with-body", "--max-time", "600", "-K", "-", "-H", "Content-Type: application/json"]);
    if let Some(b) = body {
        file.write_all(b.to_string().as_bytes())?;
        file.flush()?;
        c.arg("--data-binary").arg(format!("@{}", file.path().display()));
    }
    let mut child = c.arg(url).stdin(Stdio::piped()).spawn().context("cannot run curl")?;
    child.stdin.take().context("no way to curl")?.write_all(format!("header = \"{header}\"\n").as_bytes())?;
    let out = child.wait_with_output()?;
    if !out.status.success() {
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        let why = [&v["error"]["message"], &v["detail"]["message"]].into_iter().find_map(Value::as_str);
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("the service refused: {}", why.unwrap_or(err.trim()).chars().take(300).collect::<String>());
    }
    Ok(out.stdout)
}

fn online(voice: &Voice, text: &str, speed: f64, paid: bool, out: &Path) -> Result<()> {
    if !paid {
        bail!(
            "this voice can cost money on the user's own key ({} characters{}): ask the user, then paid | free: f1 m1 qwen",
            text.chars().count(),
            if matches!(voice, Voice::Gemini(_)) {
                ", about $0.005 per 10 s, nothing on Google's free tier"
            } else {
                ""
            }
        );
    }
    let raw = out.with_extension("raw");
    let (bytes, pcm) = match voice {
        Voice::Gemini(name) => {
            const API: &str = "https://generativelanguage.googleapis.com/v1beta";
            let head = format!("x-goog-api-key: {}", key("GEMINI_API_KEY")?);
            let list: Value = serde_json::from_slice(&post(&format!("{API}/models?pageSize=1000"), &head, None)?)?;
            let names = list["models"].as_array().into_iter().flatten().filter_map(|m| m["name"].as_str());
            let model = names
                .filter(|n| n.contains("flash") && n.contains("tts") && !n.contains("live"))
                .max()
                .context("Gemini has no voice for this key")?;
            let body = json!({
                "contents": [{ "parts": [{ "text": text }] }],
                "generationConfig": {
                    "responseModalities": ["AUDIO"],
                    "speechConfig": { "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": name } } },
                },
            });
            let v: Value =
                serde_json::from_slice(&post(&format!("{API}/{model}:generateContent"), &head, Some(&body))?)?;
            let data = v["candidates"][0]["content"]["parts"][0]["inlineData"]["data"].as_str();
            let data = data.context("Gemini sent no sound")?;
            (base64::engine::general_purpose::STANDARD.decode(data)?, true)
        }
        Voice::ElevenLabs(id) => {
            let head = format!("xi-api-key: {}", key("ELEVENLABS_API_KEY")?);
            let body = json!({ "text": text, "model_id": "eleven_multilingual_v2" });
            (post(&format!("https://api.elevenlabs.io/v1/text-to-speech/{id}"), &head, Some(&body))?, false)
        }
        Voice::OpenAi(name) => {
            let head = format!("Authorization: Bearer {}", key("OPENAI_API_KEY")?);
            let body = json!({ "model": "gpt-4o-mini-tts", "voice": name, "input": text, "response_format": "wav" });
            (post("https://api.openai.com/v1/audio/speech", &head, Some(&body))?, false)
        }
        _ => bail!("this voice speaks on this PC"),
    };
    std::fs::write(&raw, bytes)?;
    let mut c = proc::ffmpeg();
    if pcm {
        c.args(["-f", "s16le", "-ar", "24000", "-ac", "1"]);
    }
    c.arg("-i").arg(&raw);
    if (speed - 1.0).abs() > 0.01 {
        c.args(["-af", &format!("atempo={speed:.3}")]);
    }
    let ran = c.args(["-ac", "1", "-c:a", "pcm_s16le", "-y"]).arg(out).output()?;
    let _ = std::fs::remove_file(&raw);
    if !ran.status.success() {
        bail!("the sound of the service is broken: {}", String::from_utf8_lossy(&ran.stderr).trim());
    }
    Ok(())
}

/// German or English, by the small words and letters in it.
fn guess(text: &str) -> &'static str {
    const DE: &[&str] = &[
        "der", "die", "das", "und", "ist", "nicht", "ein", "eine", "mit", "ich", "du", "wir", "für", "auf", "so",
        "dein", "deine", "zu", "von", "im", "den", "jetzt", "es", "sich", "wie", "auch",
    ];
    const EN: &[&str] = &[
        "the", "and", "is", "not", "a", "with", "i", "you", "we", "for", "on", "your", "to", "of", "in", "now", "it",
        "how", "this", "that", "are",
    ];
    let low = text.to_lowercase();
    let count = |l: &[&str]| low.split(|c: char| !c.is_alphabetic()).filter(|w| l.contains(w)).count();
    let marks = low.chars().filter(|c| "äöüß".contains(*c)).count();
    if count(DE) + marks > count(EN) { "de" } else { "en" }
}

/// What is asked of a voice.
pub(crate) struct Line<'a> {
    pub text: &'a str,
    pub voice: &'a str,
    pub lang: Option<&'a str>,
    pub speed: f64,
    pub paid: bool,
}

/// Speaks a line, or takes the one spoken before.
pub(crate) fn speak(base: &Path, l: &Line) -> Result<Sound> {
    let text = l.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !text.chars().any(char::is_alphanumeric) {
        bail!("there is nothing to say");
    }
    if !(0.5..=2.0).contains(&l.speed) {
        bail!("speed={} is not between 0.5 and 2", l.speed);
    }
    let voice = Voice::parse(l.voice)?;
    let lang = l.lang.unwrap_or_else(|| guess(&text));
    if lang.len() > 8 || !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        bail!("'{lang}' is no language code, like de or en");
    }
    let mark = motion_vision::models::sha256_hex(format!("{voice:?}|{lang}|{:.3}|{text}", l.speed).as_bytes());
    let words: Vec<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).take(4).collect();
    let dir = base.join(DIR);
    let file = dir.join(format!("{}-{}.wav", words.join("-").to_lowercase(), &mark[..10]));
    let side = file.with_extension("words.json");
    let reused = file.is_file() && side.is_file();
    if !reused {
        std::fs::create_dir_all(&dir)?;
        let part = file.with_extension("part.wav");
        match voice {
            Voice::Small(_) | Voice::Qwen(_) => local(&voice, &text, lang, l.speed, &part)?,
            _ => online(&voice, &text, l.speed, l.paid, &part)?,
        }
        let words = timed(&part, &text, lang)?;
        std::fs::write(&side, serde_json::to_string(&words)?)?;
        std::fs::rename(&part, &file)?;
    }
    let pcm = motion_media::decode_mono(&file, RATE, 0.0, None)?;
    let (from, to) = voiced(&pcm);
    let peak = pcm.iter().fold(1e-3f32, |m, v| m.max(v.abs()));
    Ok(Sound {
        name: text.chars().take(40).collect(),
        src: media_ref(base, &file),
        from,
        length: to - from,
        hit: 0.0,
        volume: (f64::from(PEAK / peak) * 100.0).round().clamp(10.0, 400.0) / 100.0,
        reused,
    })
}

/// Where speaking begins and ends.
fn voiced(pcm: &[f32]) -> (f64, f64) {
    const STEP: usize = RATE as usize / 100;
    let loud: Vec<f32> =
        pcm.chunks(STEP).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let most = loud.iter().copied().fold(1e-4f32, f32::max);
    let first = loud.iter().position(|v| *v > most * 0.03).unwrap_or(0).saturating_sub(3);
    let last = loud.iter().rposition(|v| *v > most * 0.02).unwrap_or(loud.len()) + 6;
    let end = pcm.len() as f64 / f64::from(RATE);
    (first as f64 / 100.0, (last as f64 / 100.0).min(end).max(first as f64 / 100.0 + 0.05).min(end.max(0.05)))
}

/// The words of `text` with their times: heard by speech recognition when
/// there is one, else shared out over the sound by their length.
fn timed(file: &Path, text: &str, lang: &str) -> Result<Vec<Word>> {
    let pcm = motion_media::decode_mono(file, RATE, 0.0, None)?;
    let span = voiced(&pcm);
    let plain = spread(text, span);
    if !whisper_available() {
        return Ok(plain);
    }
    let o = motion_ai::transcript::TranscribeOptions { language: lang.into(), ..Default::default() };
    Ok(motion_ai::transcript::transcribe_file(file, &o).map_or(plain, |t| align(text, &t.words, span)))
}

fn bare(w: &str) -> String {
    w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// No word is spoken faster, in seconds.
const SHORTEST: f64 = 0.06;

/// Shares `span` out to the words by their letters, with a breath after
/// commas and full stops.
fn spread(text: &str, (from, to): (f64, f64)) -> Vec<Word> {
    let weight = |w: &str| {
        let pause = if w.ends_with(['.', '!', '?', ':']) {
            5.0
        } else if w.ends_with([',', ';']) {
            2.5
        } else {
            0.0
        };
        (w.chars().count() as f64 + 1.5, pause)
    };
    let all: Vec<&str> = text.split_whitespace().collect();
    let sum: f64 =
        all.iter().map(|w| weight(w)).map(|(a, b)| a + b).sum::<f64>() - all.last().map_or(0.0, |w| weight(w).1);
    let (mut t, per) = (from, (to - from) / sum.max(1.0));
    let mut out = Vec::new();
    for w in all {
        let (len, pause) = weight(w);
        out.push(Word { text: w.into(), start: t, end: t + len * per });
        t += (len + pause) * per;
    }
    out
}

/// The true words with the times of the heard ones. What was heard
/// differently shares the gap between its neighbours.
fn align(text: &str, heard: &[Word], span: (f64, f64)) -> Vec<Word> {
    let want: Vec<&str> = text.split_whitespace().collect();
    let (a, b): (Vec<String>, Vec<String>) =
        (want.iter().map(|w| bare(w)).collect(), heard.iter().map(|w| bare(&w.text)).collect());
    let mut best = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            best[i][j] = if !a[i].is_empty() && a[i] == b[j] {
                best[i + 1][j + 1] + 1
            } else {
                best[i + 1][j].max(best[i][j + 1])
            };
        }
    }
    let mut times: Vec<Option<(f64, f64)>> = vec![None; a.len()];
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if !a[i].is_empty() && a[i] == b[j] {
            // Speech recognition misplaces first and last words now and then.
            let (s, e) = (heard[j].start.max(span.0), heard[j].end.min(span.1));
            times[i] = (e - s >= SHORTEST).then_some((s, e));
            (i, j) = (i + 1, j + 1);
        } else if best[i + 1][j] >= best[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut out: Vec<Word> = Vec::new();
    let mut i = 0;
    while i < want.len() {
        if let Some((s, e)) = times[i] {
            let s = s.max(out.last().map_or(span.0, |w| w.start));
            out.push(Word { text: want[i].into(), start: s, end: e.max(s) });
            i += 1;
            continue;
        }
        let next = (i..want.len()).find(|k| times[*k].is_some()).unwrap_or(want.len());
        let from = out.last().map_or(span.0, |w| w.end);
        let to = times.get(next).copied().flatten().map_or(span.1, |t| t.0);
        out.extend(spread(&want[i..next].join(" "), (from, to.max(from))));
        i = next;
    }
    widen(&mut out);
    out
}

/// Words with no time of their own take a part of their neighbour's.
fn widen(words: &mut [Word]) {
    for i in 0..words.len() {
        if words[i].end - words[i].start >= SHORTEST || words.len() < 2 {
            continue;
        }
        let pair = if i + 1 < words.len() { i..i + 2 } else { i - 1..i + 1 };
        let span = (words[pair.start].start, words[pair.end - 1].end);
        let text = format!("{} {}", words[pair.start].text, words[pair.end - 1].text);
        for (w, new) in words[pair].iter_mut().zip(spread(&text, span)) {
            *w = new;
        }
    }
}

/// Every word spoken by `say` in the project, at its time in the video.
pub(crate) fn spoken(base: &Path, p: &Project) -> Vec<Word> {
    let mut out = Vec::new();
    gather(base, &p.tracks, 0.0, (0.0, p.duration()), &mut out);
    out.sort_by(|a: &Word, b| a.start.total_cmp(&b.start));
    out
}

fn is_voice(c: &Clip) -> bool {
    c.src.as_deref().is_some_and(|s| s.starts_with(&format!("{DIR}/")))
}

/// Where the words heard in the recording `src` are kept.
fn heard_in(base: &Path, src: &str) -> PathBuf {
    let size = std::fs::metadata(motion_media::resolve(base, src)).map_or(0, |m| m.len());
    let mark = motion_vision::models::sha256_hex(format!("{src}|{size}").as_bytes());
    base.join(DIR).join(format!("heard-{}.words.json", &mark[..10]))
}

/// Writes down what is said in the recording `src`, once; nothing without
/// speech recognition on this PC.
pub(crate) fn hear(base: &Path, src: &str, lang: Option<&str>) -> Result<()> {
    let side = heard_in(base, src);
    if side.is_file() || !whisper_available() {
        return Ok(());
    }
    let o = motion_ai::transcript::TranscribeOptions { language: lang.unwrap_or("").into(), ..Default::default() };
    let t = motion_ai::transcript::transcribe_file(&motion_media::resolve(base, src), &o)?;
    std::fs::create_dir_all(base.join(DIR))?;
    std::fs::write(side, serde_json::to_string(&t.words)?)?;
    Ok(())
}

fn gather(base: &Path, tracks: &[Track], zero: f64, (lo, hi): (f64, f64), out: &mut Vec<Word>) {
    for c in tracks.iter().filter(|t| !t.hidden && !t.muted).flat_map(|t| &t.clips) {
        let (start, end) = (zero + c.start, (zero + c.end()).min(hi));
        if let Some(src) = c.src.as_deref() {
            let side = if is_voice(c) { base.join(src).with_extension("words.json") } else { heard_in(base, src) };
            let words: Option<Vec<Word>> =
                std::fs::read_to_string(side).ok().and_then(|s| serde_json::from_str(&s).ok());
            let speed = c.speed.at(0.0).max(0.01);
            out.extend(words.into_iter().flatten().filter_map(|w| {
                let at = |t: f64| start + (t - c.in_point) / speed;
                let (s, e) = (at(w.start).max(start).max(lo), at(w.end).min(end));
                (e > s + 0.02).then_some(Word { text: w.text, start: s, end: e })
            }));
        }
        if !c.scene.is_empty() {
            gather(base, &c.scene, start - c.in_point, (start.max(lo), end), out);
        }
    }
}

/// Makes the line of `a` without touching the project.
pub(crate) fn prepare(base: &Path, a: &SayArgs) -> Result<Sound> {
    let line = Line {
        text: &a.text,
        voice: a.voice.as_deref().unwrap_or("f1"),
        lang: a.lang.as_deref(),
        speed: a.speed.unwrap_or(1.0),
        paid: a.paid,
    };
    speak(base, &line)
}

pub fn say(a: SayArgs) -> Result<Value> {
    let mut doc = Doc::open(&a.project)?;
    let sound = prepare(&doc.base, &a)?;
    let tracks = doc.project.tracks.iter().filter(|t| t.kind == TrackKind::Audio);
    let last = tracks
        .flat_map(|t| &t.clips)
        .filter(|c| is_voice(c))
        .map(Clip::end)
        .fold(None, |m: Option<f64>, e| Some(m.map_or(e, |m| m.max(e))));
    let at = a.at.unwrap_or(last.map_or(0.0, |e| e + 0.25));
    crate::sound::place_sfx(&mut doc, &sound, false, &[at], None)
}

/// The `setup voice` and `setup qwen` targets.
pub(crate) fn install(qwen: bool) -> Result<Value> {
    speaker(qwen)?;
    let pins: &[&Pin] = if qwen { &[&QWEN, &QWEN_CODEC] } else { &[&SMALL] };
    for p in pins {
        model(p)?;
    }
    let licence = if qwen { "Apache-2.0" } else { "OpenRAIL-M (Supertonic 3 by Supertone, no harmful use)" };
    Ok(json!({ "ready": if qwen { "qwen" } else { "voice" }, "licence": licence }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(text: &str, start: f64, end: f64) -> Word {
        Word { text: text.into(), start, end }
    }

    #[test]
    fn voices_by_name() {
        assert_eq!(Voice::parse("F2").unwrap(), Voice::Small("F2".into()));
        assert_eq!(Voice::parse("qwen").unwrap(), Voice::Qwen("ryan".into()));
        assert_eq!(Voice::parse("gemini:Puck").unwrap(), Voice::Gemini("Puck".into()));
        for bad in ["f9", "qwen:bob", "elevenlabs", "elevenlabs:../x", "gemini:a b"] {
            assert!(Voice::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn guesses_the_language() {
        assert_eq!(guess("Das ist jetzt viel schneller."), "de");
        assert_eq!(guess("This is how you do it"), "en");
        assert_eq!(guess("Größe zählt"), "de");
    }

    #[test]
    fn words_share_the_sound() {
        let all = spread("Hi, this works.", (1.0, 3.0));
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].start, 1.0);
        assert!((all[2].end - 3.0).abs() < 1e-9 && all[1].start > all[0].end);
    }

    #[test]
    fn true_words_get_the_heard_times() {
        let heard = [w("Mit", 0.1, 0.3), w("Whisply", 0.35, 0.8), w("geht's", 0.9, 1.2), w("los", 1.2, 1.5)];
        let all = align("Mit Wisply Motion geht's los!", &heard, (0.1, 1.5));
        let texts: Vec<&str> = all.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["Mit", "Wisply", "Motion", "geht's", "los!"]);
        assert_eq!((all[1].start, all[3].start, all[4].end), (0.3, 0.9, 1.5));
        assert!(all.windows(2).all(|p| p[0].end <= p[1].start + 1e-9), "{all:?}");
    }

    #[test]
    fn no_word_is_left_without_time() {
        let heard = [w("Drei", 0.5, 0.5), w("Fehler", 0.54, 0.9), w("kaputt", 1.0, 1.4), w("machen", 1.9, 2.1)];
        let all = align("Drei Fehler, kaputt machen.", &heard, (0.5, 1.45));
        assert!(all.iter().all(|w| w.end - w.start > 0.06 && w.end <= 1.45 + 1e-9), "{all:?}");
        assert!(all.windows(2).all(|p| p[0].end <= p[1].start + 1e-9), "{all:?}");
    }

    #[test]
    fn captions_find_lines_inside_scenes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(DIR)).unwrap();
        let side = serde_json::to_string(&[w("Hallo", 0.2, 0.6), w("Welt", 0.7, 1.0)]).unwrap();
        std::fs::write(dir.path().join(DIR).join("x.words.json"), side).unwrap();
        let text = r##"{"settings":{"width":640,"height":360,"fps":30},"tracks":[{"id":"v1","kind":"video","clips":[
            {"id":"s","start":2,"duration":3,"scene":[{"id":"a1","kind":"audio","clips":[{"id":"v","src":"voice/x.wav","start":1,"in":0.2,"duration":1}]}]}]}]}"##;
        let all = spoken(dir.path(), &Project::from_json(text).unwrap());
        assert_eq!(all.len(), 2);
        assert!((all[0].start - 3.0).abs() < 1e-9 && (all[1].start - 3.5).abs() < 1e-9, "{all:?}");
    }

    #[test]
    fn every_download_is_pinned() {
        for (os, arch) in [
            ("windows", "x86_64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("macos", "aarch64"),
            ("macos", "x86_64"),
        ] {
            for gpu in [false, true] {
                assert_eq!(program(os, arch, gpu).unwrap().2.len(), 64);
            }
        }
        assert!([&SMALL, &QWEN, &QWEN_CODEC].iter().all(|p| p.sha256.len() == 64 && p.url.ends_with(p.file)));
    }
}
