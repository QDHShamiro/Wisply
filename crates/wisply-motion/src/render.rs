//! Renders projects to video files, one or several after the other.

use std::collections::BTreeSet;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::Args;
use motion_media::{Codec, EncodeOptions};
use motion_render::{Cancelled, ExportOptions, ExportReport, Exporter, Progress};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::media::side_file;
use crate::store::Doc;

#[derive(Debug, Clone, Copy, clap::ValueEnum, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CodecArg {
    H264,
    Hevc,
    Av1,
    Vp9,
    Prores,
}

impl CodecArg {
    fn codec(self) -> Codec {
        match self {
            CodecArg::H264 => Codec::H264,
            CodecArg::Hevc => Codec::Hevc,
            CodecArg::Av1 => Codec::Av1,
            CodecArg::Vp9 => Codec::Vp9,
            CodecArg::Prores => Codec::Prores,
        }
    }

    /// Kind of file it goes into when nobody asks for another one.
    fn extension(self) -> &'static str {
        match self {
            CodecArg::Vp9 => "webm",
            CodecArg::Prores => "mov",
            _ => "mp4",
        }
    }
}

/// Export projects to video files, one after the other. Uses the GPU for the
/// picture and the hardware encoder when it works. Returns speed and settings
/// used. A render that was stopped goes on where it was when it is asked for
/// again, and a video that is up to date is left as it is.
#[derive(Debug, Default, Args, Deserialize, JsonSchema)]
pub struct RenderArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    /// More project files, rendered after the first one.
    #[serde(default)]
    pub more: Vec<PathBuf>,
    /// Output file: .mp4, .mov, .mkv or .webm (default `<project>.mp4`). For
    /// several projects: the folder their videos go to.
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// Default: h264 (vp9 for .webm).
    #[arg(long)]
    pub codec: Option<CodecArg>,
    /// 0 = best .. 51 = smallest; 18-23 is good.
    #[arg(long)]
    pub quality: Option<u8>,
    /// Start of the part to export in seconds.
    #[arg(long)]
    pub from: Option<f64>,
    /// End of the part to export in seconds.
    #[arg(long)]
    pub to: Option<f64>,
    /// Size factor, e.g. 0.5 for a quick draft.
    #[arg(long)]
    pub scale: Option<f64>,
    /// Never use the GPU encoder.
    #[arg(long)]
    #[serde(default)]
    pub no_hardware: bool,
    /// Render every frame again, also what an earlier render has left.
    #[arg(long)]
    #[serde(default)]
    pub fresh: bool,
    /// Master the soundtrack to this loudness in LUFS (EBU R128): -10.5
    /// for social video, -14 for YouTube; 0 = off. Overrides the project.
    #[arg(long)]
    pub loudness: Option<f64>,
    /// True-peak ceiling in dBTP for loudness mastering (default -1.5).
    #[arg(long)]
    pub true_peak: Option<f64>,
}

impl RenderArgs {
    /// The videos to make, with every project as it is now. Fails when one
    /// of them could not even begin.
    pub fn jobs(&self) -> Result<Vec<Job>> {
        let to_folder = !self.more.is_empty() || self.out.as_ref().is_some_and(|o| o.is_dir());
        let mut taken = BTreeSet::new();
        let mut jobs = Vec::new();
        for project in std::iter::once(&self.project).chain(&self.more) {
            let doc = self.open(project)?;
            let beside = side_file(&doc, self.codec.map_or("mp4", CodecArg::extension));
            let out = match &self.out {
                Some(dir) if to_folder => dir.join(beside.file_name().context("no file name")?),
                Some(file) => file.clone(),
                None => beside,
            };
            if !taken.insert(std::path::absolute(&out)?) {
                bail!("two of the projects would become {}", out.display());
            }
            let opts = self.options(&out)?;
            jobs.push(Job { doc, out, opts });
        }
        Ok(jobs)
    }

    fn open(&self, project: &Path) -> Result<Doc> {
        let mut doc = Doc::open(project)?;
        if self.loudness.is_some() || self.true_peak.is_some() {
            // Checked like set_settings, but only for this export.
            let op = motion_core::Op::SetSettings {
                width: None,
                height: None,
                fps: None,
                background: None,
                motion_blur: None,
                shutter_angle: None,
                blur_samples: None,
                loudness: self.loudness,
                true_peak: self.true_peak,
            };
            motion_core::ops::apply(&mut doc.project, &op)?;
        }
        Ok(doc)
    }

    fn options(&self, out: &Path) -> Result<ExportOptions> {
        let webm = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("webm"));
        let codec = match self.codec {
            Some(c) => c.codec(),
            None if webm => Codec::Vp9,
            None => Codec::H264,
        };
        if webm != (codec == Codec::Vp9) {
            bail!(".webm files need codec vp9 (and vp9 needs .webm)");
        }
        let mut encode = EncodeOptions { codec, hardware: !self.no_hardware, ..Default::default() };
        if let Some(q) = self.quality {
            encode.quality = q.min(51);
        }
        Ok(ExportOptions {
            encode,
            from: self.from.unwrap_or(0.0),
            to: self.to,
            scale: self.scale.unwrap_or(1.0),
            fresh: self.fresh,
        })
    }
}

/// A video to make from a project as it was when it was asked for.
pub struct Job {
    pub doc: Doc,
    pub out: PathBuf,
    opts: ExportOptions,
}

impl Job {
    /// Renders the video. `progress` returns false to cancel.
    pub fn render(&self, exporter: &mut Exporter, progress: &mut dyn FnMut(Progress) -> bool) -> Result<ExportReport> {
        let doc = &self.doc;
        exporter.export(&doc.project, &doc.base, &self.out, &self.opts, progress)
    }
}

/// How far a list of videos has come.
pub struct Status<'a> {
    pub job: &'a Job,
    /// Videos before this one.
    pub before: usize,
    pub count: usize,
    pub progress: Progress,
}

impl Status<'_> {
    /// For people: `edit.motion.json: 12.5%, 80 of 640 frames, 1:05 left`.
    pub fn text(&self) -> String {
        let Progress { done, total, left } = self.progress;
        let name = self.job.doc.path.file_name().unwrap_or_default();
        let which = if self.count > 1 { format!("{} of {}, ", self.before + 1, self.count) } else { String::new() };
        let percent = done as f64 / total.max(1) as f64 * 100.0;
        let left = left.map(|s| format!(", {} left", clock(s)));
        format!(
            "{}: {which}{percent:.1}%, {done} of {total} frames{}",
            name.to_string_lossy(),
            left.unwrap_or_default()
        )
    }
}

/// `1:05` or `2:01:05`.
fn clock(secs: f64) -> String {
    let s = secs.ceil() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// One line about a render: `video x.mp4 3.1s (9.7x) h264_nvenc`.
pub fn short(v: &Value) -> String {
    let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let num = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let mut out =
        format!("video {} {:.1}s ({:.1}x) {}", text("output"), num("seconds"), num("realtime"), text("encoder"));
    for w in v["warnings"].as_array().into_iter().flatten() {
        out += &format!("\nwarn: {}", w.as_str().unwrap_or(""));
    }
    out
}

/// Renders in a terminal: shows how far it is, and Ctrl+C stops it.
pub fn render(a: RenderArgs) -> Result<Value> {
    static STOP: AtomicBool = AtomicBool::new(false);
    // Fails only when there is a handler already.
    let _ = ctrlc::set_handler(|| {
        if STOP.swap(true, Ordering::Relaxed) {
            std::process::exit(130);
        }
        eprintln!("\nstopping; press Ctrl+C again to end at once");
    });
    let mut line = Line::default();
    let report = run(&a, &mut |s| {
        line.show(&s);
        !STOP.load(Ordering::Relaxed)
    });
    line.end();
    report
}

/// The line in the terminal that says how far a render is.
#[derive(Default)]
struct Line {
    /// When it was written last, for which video and frame.
    last: Option<(Instant, usize, u64)>,
}

impl Line {
    fn show(&mut self, s: &Status) {
        let Progress { done, total, .. } = s.progress;
        let same = |(_, video, _): &(Instant, usize, u64)| *video == s.before;
        let due = self
            .last
            .filter(same)
            .is_none_or(|(at, _, shown)| at.elapsed() >= Duration::from_millis(250) || done == total && shown != done);
        let mut err = io::stderr();
        if !due || !err.is_terminal() {
            return;
        }
        if !self.last.as_ref().is_none_or(same) {
            self.end();
        }
        self.last = Some((Instant::now(), s.before, done));
        let _ = write!(err, "\r{:<79}", s.text());
        let _ = err.flush();
    }

    /// Leaves the line as it is and begins a new one.
    fn end(&mut self) {
        if self.last.take().is_some() {
            eprintln!();
        }
    }
}

/// Renders all videos of `a`; one that fails does not stop the others.
/// `watch` returns false to cancel.
pub fn run(a: &RenderArgs, watch: &mut dyn FnMut(Status) -> bool) -> Result<Value> {
    let jobs = a.jobs()?;
    let count = jobs.len();
    let mut exporter = Exporter::default();
    let mut reports = Vec::new();
    let mut failed = Vec::new();
    for (before, job) in jobs.iter().enumerate() {
        let mut progress = |progress| watch(Status { job, before, count, progress });
        match job.render(&mut exporter, &mut progress) {
            Ok(r) => reports.push(r),
            Err(e) if count == 1 || e.is::<Cancelled>() => return Err(e),
            Err(e) => failed.push(format!("{}: {e:#}", job.doc.path.display())),
        }
    }
    if !failed.is_empty() {
        let done: Vec<&str> = reports.iter().map(|r| r.output.as_str()).collect();
        bail!(
            "{} of {count} videos failed:\n- {}\ndone: {}",
            failed.len(),
            failed.join("\n- "),
            if done.is_empty() { "none".into() } else { done.join(", ") }
        );
    }
    if let (1, Some(report)) = (count, reports.first()) {
        return Ok(serde_json::to_value(report)?);
    }
    Ok(json!({ "videos": reports }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Value) -> RenderArgs {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn every_project_gets_a_file_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            motion_core::Project::with_size(64, 36, 30.0).save(&path).unwrap();
            path
        };
        let (a, b, twin) = (file("a.motion.json"), file("b.motion.json"), file("x/a.motion.json"));
        let outs = |v: Value| -> Vec<PathBuf> {
            let jobs = args(v).jobs().unwrap();
            jobs.into_iter().map(|j| j.out).collect()
        };
        let at = |name: &str| dir.path().join(name);
        assert_eq!(outs(json!({ "project": a })), [at("a.mp4")]);
        assert_eq!(outs(json!({ "project": a, "codec": "vp9" })), [at("a.webm")]);
        assert_eq!(outs(json!({ "project": a, "out": at("film.mov") })), [at("film.mov")]);
        // A folder, also one that is not there yet for several projects.
        assert_eq!(outs(json!({ "project": a, "out": dir.path() })), [at("a.mp4")]);
        assert_eq!(
            outs(json!({ "project": a, "more": [b], "out": at("new") })),
            [at("new").join("a.mp4"), at("new").join("b.mp4")]
        );
        assert_eq!(outs(json!({ "project": a, "more": [twin] })), [at("a.mp4"), at("x").join("a.mp4")]);
        let fails = |v: Value| args(v).jobs().err().expect("an error").to_string();
        let e = fails(json!({ "project": a, "more": [twin], "out": at("new") }));
        assert!(e.contains("two of the projects"), "{e}");
        let e = fails(json!({ "project": a, "more": [at("c.motion.json")] }));
        assert!(e.contains("not found"), "{e}");
    }

    #[test]
    fn the_time_left_is_easy_to_read() {
        assert_eq!(clock(0.2), "0:01");
        assert_eq!(clock(65.0), "1:05");
        assert_eq!(clock(7265.0), "2:01:05");
    }
}
