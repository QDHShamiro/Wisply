//! Links: the video or the sound behind a TikTok, YouTube or Instagram link
//! as a file of the project (`grab`), and what makes an existing video look
//! the way it does, as numbers to build a new one from (`learn`).

use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
use motion_core::{Clip, Project, Track, TrackKind};
use motion_media::proc;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::edit::{AddOpts, add_media};
use crate::store::{Doc, base_of, media_ref};

const MOST: &str = "800M";
/// How different two frames are where a cut lies, 0 to 1.
const CUT: f64 = 0.28;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    #[default]
    Video,
    Sound,
}

/// Load the video (without watermark) or only the sound behind a link of
/// TikTok, YouTube, Instagram and others into `media/` next to the project.
/// With --at it is placed in the project too. From YouTube only what its
/// maker put under a free licence, or what you say you may use (--allowed).
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct GrabArgs {
    /// Project file (`*.motion.json`), or a folder for the file.
    pub project: PathBuf,
    pub link: String,
    /// `video` or `sound`.
    #[arg(long, value_enum, default_value = "video")]
    #[serde(default)]
    pub only: Part,
    /// Second of the timeline to place it at.
    #[arg(long)]
    pub at: Option<f64>,
    /// The user has the right to use it.
    #[arg(long)]
    #[serde(default)]
    pub allowed: bool,
}

/// Measure the style of a video (file or link) to make one like it: shape,
/// cuts and their lengths, tempo of the music, how many cuts land on a beat,
/// loudness. Also writes one picture with all shots to look at.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct LearnArgs {
    /// Video file or link.
    pub video: String,
    /// Picture to write (default: next to the video).
    #[arg(short, long)]
    pub out: Option<PathBuf>,
}

fn is_link(s: &str) -> bool {
    (s.starts_with("https://") || s.starts_with("http://")) && !s.contains(char::is_whitespace)
}

fn is_youtube(link: &str) -> bool {
    let host = link.split('/').nth(2).unwrap_or("").rsplit('@').next().unwrap_or("").to_lowercase();
    let host = host.split(':').next().unwrap_or("");
    ["youtube.com", "youtu.be", "youtube-nocookie.com"].iter().any(|y| host == *y || host.ends_with(&format!(".{y}")))
}

/// yt-dlp: `WISPLY_YTDLP`, the newest copy Wisply keeps, or the one on PATH.
fn loader() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("WISPLY_YTDLP").map(PathBuf::from).filter(|p| p.is_file()) {
        return Ok(p);
    }
    let exe = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if let Some(bin) = home.map(|h| h.join(".wisply").join("bin")) {
        let folders = std::fs::read_dir(&bin).into_iter().flatten().flatten().map(|e| e.path());
        let mut own: Vec<PathBuf> = folders
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("yt-dlp-")))
            .flat_map(|p| [exe, "yt-dlp_macos", "yt-dlp_linux", "yt-dlp_linux_aarch64"].map(|n| p.join(n)))
            .chain([bin.join(exe)])
            .filter(|p| p.is_file())
            .collect();
        own.sort();
        if let Some(p) = own.pop() {
            return Ok(p);
        }
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join(exe))
        .find(|p| p.is_file())
        .context("links need yt-dlp, which Wisply installs: wisply doctor --fix")
}

/// What a link turned into.
struct Got {
    file: PathBuf,
    title: String,
    by: String,
    licence: Option<String>,
}

fn load(link: &str, dir: &Path, only: Part, allowed: bool) -> Result<Got> {
    if !is_link(link) {
        bail!("{link} is no link: it starts with https://");
    }
    std::fs::create_dir_all(dir)?;
    let mut c = proc::command(loader()?);
    c.args(["--ignore-config", "--no-playlist", "--no-warnings", "--no-progress", "--max-filesize", MOST]);
    c.args(["--windows-filenames", "--no-simulate", "--no-overwrites", "--encoding", "utf-8"]);
    c.arg("--ffmpeg-location").arg(proc::ffmpeg_path());
    c.args(["--print", "before_dl:%(.{title,uploader,license})j", "--print", "after_move:filepath"]);
    match only {
        Part::Sound => c.args(["-f", "ba/b", "-x", "--audio-format", "m4a"]),
        Part::Video => c.args([
            "-f",
            "bv*[format_note!*=watermark][vcodec^=avc][height<=1920]+ba/b[format_note!*=watermark][vcodec^=h264]/bv*[format_note!*=watermark]+ba/b[format_note!*=watermark]",
            "--merge-output-format",
            "mp4",
        ]),
    };
    if is_youtube(link) && !allowed {
        c.args(["--match-filters", "license*=?Creative Commons"]);
    }
    c.arg("-o").arg(dir.join("%(title).60B-%(id)s.%(ext)s")).arg("--").arg(link);
    let out = c.output().context("cannot start yt-dlp")?;
    let text = String::from_utf8_lossy(&out.stdout);
    let about: Option<Value> = text.lines().find_map(|l| serde_json::from_str(l).ok().filter(Value::is_object));
    let file = text.lines().rev().map(|l| PathBuf::from(l.trim())).find(|p| p.is_file());
    match (about, file) {
        (Some(v), Some(file)) => {
            let word = |k: &str| v[k].as_str().map(|s| s.replace(['\n', '\r'], " "));
            Ok(Got {
                file,
                title: word("title").unwrap_or_default(),
                by: word("uploader").unwrap_or_else(|| "unknown".into()),
                licence: word("license"),
            })
        }
        _ if out.status.success() && is_youtube(link) && !allowed => bail!(
            "its maker gave no free licence, so it is not loaded | the user has the right to use it: --allowed | free ones: wisply motion sounds <words>"
        ),
        _ => {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("the link did not load: {}", err.lines().last().unwrap_or("no file came").trim())
        }
    }
}

pub fn grab(a: GrabArgs) -> Result<Value> {
    let project = a.project.to_string_lossy().ends_with(".motion.json");
    let dir = if project { base_of(&a.project).join("media") } else { a.project.clone() };
    if a.at.is_some() && !project {
        bail!("--at needs a project file (*.motion.json)");
    }
    let mut doc = project.then(|| Doc::open(&a.project)).transpose()?;
    let got = load(&a.link, &dir, a.only, a.allowed)?;
    let rights = match &got.licence {
        Some(l) => l.clone(),
        None if a.allowed => "the user says it may be used".into(),
        None => "no licence named".into(),
    };
    let mut list = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("SOURCES.txt"))?;
    writeln!(list, "{} by {}, {}, {rights}", got.title, got.by, a.link)?;
    let mut r = json!({
        "file": got.file, "title": got.title, "by": got.by, "licence": rights,
        "duration": motion_ai::round(motion_media::probe(&got.file)?.duration),
    });
    if let (Some(at), Some(doc)) = (a.at, doc.as_mut()) {
        let o = AddOpts { at: Some(at), name: Some(got.title), ..AddOpts::default() };
        let applied = doc.with("add from a link", |ed, base| add_media(ed, base, &got.file, &o))?;
        r["placed"] = doc.report(&applied);
    }
    Ok(r)
}

/// Seconds at which the picture changes at once.
fn cuts(video: &Path) -> Result<Vec<f64>> {
    let _slot = proc::JobSlots::global().acquire();
    let mut c = proc::ffmpeg();
    c.arg("-i").arg(video).args(["-an", "-sn", "-vf"]);
    c.arg(format!("scale=192:-2,select='gt(scene,{CUT})',metadata=print:file=-"));
    let out = c.args(["-f", "null", "-"]).output().context("cannot start ffmpeg")?;
    if !out.status.success() {
        bail!("cannot read {}: {}", video.display(), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(cut_times(&String::from_utf8_lossy(&out.stdout)))
}

/// Reads ffmpeg's list; a flash that gives two marks within 0.12 s is one.
fn cut_times(list: &str) -> Vec<f64> {
    let mut all: Vec<f64> = Vec::new();
    for t in list.lines().filter_map(|l| l.split("pts_time:").nth(1)?.split_whitespace().next()?.parse().ok()) {
        if all.last().is_none_or(|l| t - l > 0.12) {
            all.push(t);
        }
    }
    all
}

/// How many of `cuts` are within 70 ms of a beat.
fn on_beat(cuts: &[f64], beats: &[f64]) -> usize {
    cuts.iter().filter(|c| beats.iter().any(|b| (*b - **c).abs() <= 0.07)).count()
}

pub fn learn(a: LearnArgs) -> Result<Value> {
    let video = if is_link(&a.video) {
        let dir = motion_media::fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?.join("learned");
        load(&a.video, &dir, Part::Video, true)?.file
    } else {
        PathBuf::from(&a.video)
    };
    let info = motion_media::probe(&video)?;
    if info.width == 0 || info.duration <= 0.0 {
        bail!("{} has no moving picture", video.display());
    }
    let cuts = cuts(&video)?;
    let mut edges = vec![0.0];
    edges.extend(&cuts);
    edges.push(info.duration);
    let mut lengths: Vec<f64> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    let first = lengths[0];
    lengths.sort_by(f64::total_cmp);
    let sheet = a.out.unwrap_or_else(|| video.with_extension("shots.png"));
    shots(&video, &info, &edges, &sheet)?;
    let list: Vec<String> = cuts.iter().take(80).map(|c| format!("{c:.2}")).collect();
    let mut lines = vec![
        format!("{}x{} {:.3} fps, {:.1}s", info.width, info.height, info.fps, info.duration),
        format!(
            "{} shots, first {first:.1}s, middle length {:.2}s, shortest {:.2}s, longest {:.2}s",
            lengths.len(),
            lengths[lengths.len() / 2],
            lengths[0],
            lengths[lengths.len() - 1]
        ),
        format!("cuts at {}", if list.is_empty() { "none".into() } else { list.join(" ") }),
    ];
    if info.has_audio {
        let b = crate::ai::file_beats(&video)?;
        if b.bpm > 0.0 && !b.beats.is_empty() {
            let drops: Vec<String> = b.drops.iter().map(|d| format!("{d:.2}")).collect();
            lines.push(format!(
                "music {:.0} bpm, {} of {} cuts on a beat{}",
                b.bpm,
                on_beat(&cuts, &b.beats),
                cuts.len(),
                if drops.is_empty() { String::new() } else { format!(", drops at {}", drops.join(" ")) }
            ));
        }
    } else {
        lines.push("no sound".into());
    }
    lines.push(format!("look at {} for captions, colours and effects", sheet.display()));
    Ok(Value::String(lines.join("\n")))
}

/// One picture with the middle of every shot, through a throwaway project.
fn shots(video: &Path, info: &motion_media::MediaInfo, edges: &[f64], out: &Path) -> Result<()> {
    const MOST_SHOTS: usize = 20;
    const EACH: f64 = 1.0;
    let base = video.parent().unwrap_or(Path::new("."));
    let all: Vec<(f64, f64)> = edges.windows(2).map(|w| (w[0], w[1])).collect();
    let count = all.len().clamp(8, MOST_SHOTS);
    let at = |i: usize| match all.len() {
        n if n >= count => {
            let (a, b) = all[i * n / count];
            f64::midpoint(a, b)
        }
        _ => info.duration * (i as f64 + 0.5) / count as f64,
    };
    let clips = (0..count).map(|i| {
        let mut c = Clip::media(media_ref(base, video), i as f64 * EACH, EACH);
        (c.id, c.in_point) = (format!("s{i}"), (at(i) - EACH / 2.0).clamp(0.0, (info.duration - EACH).max(0.0)));
        c.duration = EACH.min(info.duration);
        c
    });
    let text =
        json!({ "settings": { "width": info.width / 2 * 2, "height": info.height / 2 * 2, "fps": 30 }, "tracks": [] });
    let mut p = Project::from_json(&text.to_string())?;
    p.tracks.push(Track {
        id: "v1".into(),
        kind: TrackKind::Video,
        name: None,
        muted: false,
        hidden: false,
        clips: clips.collect(),
    });
    let file = base.join(format!(".learn-{}.motion.json", std::process::id()));
    std::fs::write(&file, p.to_json())?;
    let mut args = crate::media::SheetArgs::of(&file, out);
    args.count = count;
    let made = crate::media::sheet(args);
    let _ = std::fs::remove_file(&file);
    made.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_links_and_youtube() {
        assert!(is_link("https://www.tiktok.com/@a/video/1") && !is_link("clip.mp4") && !is_link("https://a b"));
        assert!(is_youtube("https://www.youtube.com/watch?v=1") && is_youtube("https://youtu.be/1"));
        assert!(!is_youtube("https://youtube.com.example.org/1") && !is_youtube("https://notyoutube.com/1"));
    }

    #[test]
    fn a_flash_is_one_cut() {
        let list = "frame:0 pts:1 pts_time:1.5\nlavfi.scene_score=0.4\nframe:1 pts:2 pts_time:1.56\nframe:2 pts:3 pts_time:3\n";
        assert_eq!(cut_times(list), [1.5, 3.0]);
    }

    #[test]
    fn counts_cuts_on_the_beat() {
        assert_eq!(on_beat(&[1.02, 1.3, 2.0], &[0.5, 1.0, 1.5, 2.0]), 2);
    }
}
