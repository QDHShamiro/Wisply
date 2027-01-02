//! Export: GPU frames go to the encoder while the sound is mixed, then one
//! fast lossless remux makes the final file.

use std::collections::{BTreeSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use crossbeam_channel::{Receiver, Sender};
use motion_core::{Level, Project};
use motion_media::encode::{self, Choice};
use motion_media::html::{self, PageWay, PainterLost, stamp};
use motion_media::{EncodeOptions, Encoder, HtmlRenderer, MasterReport, Mixdown, Mixer, parts};
use motion_plugins::Registry;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::draft::{Draft, slowly};
use crate::gpu::{Download, fetch};
use crate::text::font_file;
use crate::{RenderOptions, Renderer};

/// Frames that wait for the GPU or the encoder.
const QUEUE: usize = 5;

/// Longest wait for the check of the pages after the last frame.
const CHECK: Duration = Duration::from_secs(20);

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub encode: EncodeOptions,
    /// Only export this part of the timeline (seconds).
    pub from: f64,
    pub to: Option<f64>,
    /// Output scale (0.5 = half size).
    pub scale: f64,
    /// Render everything, also what is there from an earlier export.
    pub fresh: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions { encode: EncodeOptions::default(), from: 0.0, to: None, scale: 1.0, fresh: false }
    }
}

/// How far an export has come.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Progress {
    /// Frames that are done, of `total`.
    pub done: u64,
    pub total: u64,
    /// Seconds the rest will take, once that can be told.
    pub left: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportReport {
    pub output: String,
    pub frames: u64,
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub seconds: f64,
    /// Rendered frames per second.
    pub fps: f64,
    /// > 1 means faster than real time.
    pub realtime: f64,
    pub encoder: String,
    pub gpu: String,
    pub audio: bool,
    /// Loudness mastering of the soundtrack, when the project sets a target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loudness: Option<MasterReport>,
    /// Frames that were there already, from an export that was stopped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resumed: Option<u64>,
    /// Set when nothing has changed since this video was exported, so it
    /// was left as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
    pub warnings: Vec<String>,
}

/// The export was stopped on request. The same export goes on from there.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cancelled; the same render goes on from here")
    }
}

impl std::error::Error for Cancelled {}

/// The hardware encoder stopped before the video was done.
#[derive(Debug)]
struct EncoderLost(String);

impl std::fmt::Display for EncoderLost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the hardware encoder stopped: {}", self.0)
    }
}

impl std::error::Error for EncoderLost {}

/// Renders `project` to `out`. `progress` returns false to cancel.
pub fn export(
    project: &Project,
    base: &Path,
    out: &Path,
    opts: &ExportOptions,
    progress: &mut dyn FnMut(Progress) -> bool,
) -> Result<ExportReport> {
    Exporter::default().export(project, base, out, opts, progress)
}

/// Exports one video after the other. The GPU and the browser stay ready in
/// between, so all but the first start at once.
pub struct Exporter {
    renderer: Option<Renderer>,
    /// Picks the encoder.
    choose: fn(&EncodeOptions, (u32, u32)) -> Choice,
}

impl Default for Exporter {
    fn default() -> Self {
        Exporter { renderer: None, choose: encode::choose }
    }
}

impl Exporter {
    /// See [`export`].
    pub fn export(
        &mut self,
        project: &Project,
        base: &Path,
        out: &Path,
        opts: &ExportOptions,
        progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<ExportReport> {
        let film = Film::new(project, base, out, opts)?;
        let mut report = self.make(&film, progress);
        if let Err(e) = &report
            && e.is::<EncoderLost>()
        {
            let why = format!("{e}; encoded in software instead");
            let mut opts = opts.clone();
            opts.encode.hardware = false;
            let film = Film { opts: &opts, ..film };
            report = self.make(&film, progress);
            if let Ok(r) = &mut report {
                r.warnings.push(why);
            }
        }
        if report.as_ref().is_err_and(|e| !e.is::<Cancelled>()) {
            // Whatever went wrong, the next one gets a new GPU and browser.
            self.renderer = None;
        }
        report
    }

    fn make(&mut self, film: &Film, progress: &mut dyn FnMut(Progress) -> bool) -> Result<ExportReport> {
        let started = Instant::now();
        let choose = self.choose;
        // Each of these can take a second.
        let (renderer, choice, mixer) = std::thread::scope(|s| {
            let choice = s.spawn(|| {
                let choice = choose(&film.opts.encode, film.size);
                let inputs = film.inputs(&choice);
                (choice, inputs)
            });
            let mixer = s.spawn(|| film.mixer());
            (self.renderer(film), choice.join(), mixer.join())
        });
        let renderer = renderer?;
        let (choice, inputs) = choice.map_err(|_| anyhow!("the encoder check crashed"))?;
        let mixer = mixer.map_err(|_| anyhow!("audio thread crashed"))??;
        let inputs = format!("{} {}", inputs?, renderer.gpu.driver);

        let mut draft = Draft::open(film.base, film.out, inputs, film.fps, film.opts.fresh)?;
        if let Some(report) = draft.unchanged(film.out) {
            return Ok(ExportReport { seconds: started.elapsed().as_secs_f64(), unchanged: true, ..report });
        }
        let resumed = draft.frames();
        let sound = draft.file(if film.webm() { "sound.opus" } else { "sound.m4a" });
        let stop = AtomicBool::new(false);
        let (picture, sound) = std::thread::scope(|s| {
            let sound = s.spawn(|| mixer.mixdown(&sound, &|| stop.load(Ordering::Relaxed)));
            let picture = film.picture(renderer, &mut draft, &choice, progress);
            stop.store(picture.is_err(), Ordering::Relaxed);
            (picture, sound.join())
        });
        picture?;
        let sound: Option<Mixdown> = sound.map_err(|_| anyhow!("audio thread crashed"))?.context("audio mix failed")?;
        progress(Progress { done: film.total, total: film.total, left: Some(0.0) });
        film.join(&draft, sound.as_ref().map(|s| s.path.as_path()))?;

        let secs = started.elapsed().as_secs_f64().max(1e-9);
        // An export that began again has drawn all of it.
        let resumed = Some(resumed).filter(|&n| n > 0 && draft.parts().len() > 1);
        let drawn = (film.total - resumed.unwrap_or(0)) as f64;
        let report = ExportReport {
            output: film.out.display().to_string(),
            frames: film.total,
            width: film.size.0,
            height: film.size.1,
            duration: film.end - film.from,
            seconds: secs,
            fps: drawn / secs,
            realtime: drawn / film.fps / secs,
            encoder: choice.name.clone(),
            gpu: format!("{} ({})", renderer.gpu.adapter, renderer.gpu.backend),
            audio: sound.is_some(),
            loudness: sound.and_then(|s| s.master),
            resumed,
            unchanged: false,
            warnings: draft.warnings().iter().cloned().collect(),
        };
        draft.finish(film.out, &report);
        Ok(report)
    }

    /// The renderer, with a browser on its way when `film` needs one.
    fn renderer(&mut self, film: &Film) -> Result<&mut Renderer> {
        let warm = |pages: &mut HtmlRenderer| {
            if !film.pages().is_empty() {
                pages.warm_up();
            }
        };
        if let Some(r) = &mut self.renderer {
            warm(r.pages());
        } else {
            let mut pages = HtmlRenderer::default();
            warm(&mut pages);
            let new = Renderer::with_pages(film.base, film.render_options(), pages)?;
            self.renderer = Some(new);
        }
        self.renderer.as_mut().context("no renderer")
    }
}

/// One video to export.
struct Film<'a> {
    project: &'a Project,
    base: &'a Path,
    out: &'a Path,
    opts: &'a ExportOptions,
    size: (u32, u32),
    fps: f64,
    from: f64,
    end: f64,
    total: u64,
}

impl<'a> Film<'a> {
    fn new(project: &'a Project, base: &'a Path, out: &'a Path, opts: &'a ExportOptions) -> Result<Film<'a>> {
        let errors: Vec<String> =
            motion_core::validate(project).into_iter().filter(|i| i.level == Level::Error).map(|i| i.message).collect();
        if !errors.is_empty() {
            bail!("project has errors:\n- {}", errors.join("\n- "));
        }
        let fps = project.settings.fps;
        let length = project.duration();
        let end = opts.to.unwrap_or(length).min(length);
        let from = opts.from.clamp(0.0, end.max(0.0));
        let total = ((end - from) * fps).round().max(0.0) as u64;
        if total == 0 {
            bail!("nothing to export: the timeline is empty");
        }
        if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Film {
            project,
            base,
            out,
            opts,
            size: crate::render::canvas_size(project, opts.scale),
            fps,
            from,
            end,
            total,
        })
    }

    fn webm(&self) -> bool {
        let ext = self.out.extension();
        ext.is_some_and(|e| e.eq_ignore_ascii_case("webm"))
    }

    fn render_options(&self) -> RenderOptions {
        RenderOptions { scale: self.opts.scale, proxies: false, lookahead: 3.0 }
    }

    fn mixer(&self) -> Result<Mixer> {
        let mut mixer = Mixer::new(self.project, self.base)?;
        mixer.seek(self.from);
        mixer.set_end(self.end);
        Ok(mixer)
    }

    /// HTML pages on the timeline.
    fn pages(&self) -> BTreeSet<PathBuf> {
        let clips = self.project.all_clips().into_iter();
        clips
            .filter_map(|c| c.src.as_deref())
            .map(|src| motion_media::resolve(self.base, src))
            .filter(|file| html::is_html_path(file))
            .collect()
    }

    /// Stands for everything that goes into the video, except for the files
    /// that only its pages know about.
    fn inputs(&self, choice: &Choice) -> Result<String> {
        let project = serde_json::to_value(self.project)?;
        let mut files: BTreeSet<PathBuf> = std::env::current_exe().into_iter().collect();
        files.extend(html::find_browser());
        let mut names = BTreeSet::new();
        texts(&project, &mut names);
        let named = names.into_iter().filter(|n| n.contains('.'));
        files.extend(named.map(|n| self.base.join(n)).filter(|f| f.is_file()));
        let clips = self.project.all_clips().into_iter();
        let fonts: BTreeSet<&str> = clips.filter_map(|c| Some(&*c.text.as_ref()?.font)).collect();
        files.extend(fonts.into_iter().filter_map(|f| font_file(f, self.base)));

        let mut h = DefaultHasher::new();
        project.to_string().hash(&mut h);
        (self.from.to_bits(), self.total, self.size, self.webm()).hash(&mut h);
        (choice.describe(), motion_media::ffmpeg_version()).hash(&mut h);
        html::painter_allowed().hash(&mut h);
        for plugin in Registry::load(&[self.base.join("plugins")]).plugins.values() {
            (serde_json::to_string(&plugin.manifest)?, &plugin.source).hash(&mut h);
        }
        for file in files {
            (stamp(&file), file).hash(&mut h);
        }
        Ok(format!("{:016x}", h.finish()))
    }

    /// Draws all frames that `draft` does not have yet.
    fn picture(
        &self,
        renderer: &mut Renderer,
        draft: &mut Draft,
        choice: &Choice,
        progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<()> {
        while draft.frames() < self.total {
            let ways = draft.ways().clone();
            renderer.begin(self.base, self.render_options(), self.from, self.fps, ways);
            let encoder = Encoder::start(&draft.next_part(), self.size, self.fps, choice, None)?;
            let writer = Writer::start(encoder, renderer.gpu.device.clone())?;
            let drawn = self.frames(renderer, draft, &writer, progress);
            // What is there after a cancel or an error is good to go on with.
            let written = writer.finish();
            if let Ok(frames) = written {
                draft.add_part(frames)?;
            }
            match drawn.as_ref().err().and_then(|e| e.downcast_ref()) {
                // Again from the start, for a page that looks the same from
                // its first frame to its last.
                Some(lost @ PainterLost { page, .. }) => {
                    let mut ways = draft.ways().clone();
                    let pages = page.clone().map_or_else(|| self.pages(), |p| [p].into());
                    ways.extend(pages.into_iter().map(|p| (p, PageWay::Tabs)));
                    draft.start_over(ways)?;
                    draft.warn(slowly(lost))?;
                }
                None => {
                    drawn?;
                    written.map_err(|e| match choice.hardware {
                        true => EncoderLost(format!("{e:#}")).into(),
                        false => e,
                    })?;
                }
            }
        }
        Ok(())
    }

    /// Draws the missing frames in order. Ends early when the writer does.
    fn frames(
        &self,
        renderer: &mut Renderer,
        draft: &mut Draft,
        writer: &Writer,
        progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<()> {
        let mut pace = Pace::default();
        let total = self.total;
        for done in draft.frames()..total {
            let left = pace.left(Instant::now(), done, total);
            if !progress(Progress { done, total, left }) {
                return Err(Cancelled.into());
            }
            renderer.downloads.extend(writer.spare.try_iter());
            let t = self.from + done as f64 / self.fps;
            let frame = renderer.start_i420(self.project, t).with_context(|| format!("frame {done} at {t:.3}s"))?;
            draft.note(renderer)?;
            if writer.frames.send(frame).is_err() {
                return Ok(());
            }
        }
        let (done, total) = (self.total, self.total);
        let until = Instant::now() + CHECK;
        while !renderer.pages().checked()? && Instant::now() < until {
            let left = Some(0.0);
            if !progress(Progress { done, total, left }) {
                return Err(Cancelled.into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    /// Makes the final file. An older one is only replaced when that worked.
    fn join(&self, draft: &Draft, sound: Option<&Path>) -> Result<()> {
        let name = self.out.file_name().context("the output has no name")?;
        let new = self.out.with_file_name(format!(".fw-new-{}", name.to_string_lossy()));
        let joined = parts::join(&draft.parts(), self.fps, sound, &new).and_then(|()| {
            std::fs::rename(&new, self.out).with_context(|| {
                let out = self.out.display();
                format!("cannot write {out}; is it open in another program?")
            })
        });
        if joined.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        joined
    }
}

/// All texts in `v`.
fn texts<'v>(v: &'v Value, found: &mut BTreeSet<&'v str>) {
    match v {
        Value::String(s) => {
            found.insert(s);
        }
        Value::Array(list) => list.iter().for_each(|v| texts(v, found)),
        Value::Object(map) => map.values().for_each(|v| texts(v, found)),
        _ => {}
    }
}

/// Fetches the frames from the GPU and encodes them, in a thread of its own.
struct Writer {
    frames: Sender<Download>,
    /// Buffers of frames that are fetched, to use again.
    spare: Receiver<wgpu::Buffer>,
    thread: JoinHandle<Result<u64>>,
}

impl Writer {
    fn start(mut encoder: Encoder, device: wgpu::Device) -> Result<Writer> {
        let (frames, queue) = crossbeam_channel::bounded::<Download>(QUEUE);
        let (back, spare) = crossbeam_channel::unbounded();
        let thread = std::thread::Builder::new().name("fw-encode".into()).spawn(move || {
            let mut pixels = Vec::new();
            for frame in queue {
                let _ = back.send(fetch(&device, frame, &mut pixels)?);
                encoder.write_frame(&pixels)?;
            }
            let frames = encoder.frames;
            encoder.finish()?;
            Ok(frames)
        })?;
        Ok(Writer { frames, spare, thread })
    }

    /// Waits for the encoder. Gives the number of frames it has written.
    fn finish(self) -> Result<u64> {
        drop(self.frames);
        let written = self.thread.join();
        written.map_err(|_| anyhow!("encoder thread crashed"))?
    }
}

/// Tells how long the rest takes from the pace of the last seconds.
#[derive(Default)]
struct Pace {
    marks: VecDeque<(Instant, u64)>,
}

impl Pace {
    const SPAN: Duration = Duration::from_secs(10);

    fn left(&mut self, now: Instant, done: u64, total: u64) -> Option<f64> {
        self.marks.push_back((now, done));
        while self.marks.get(1).is_some_and(|m| now - m.0 >= Pace::SPAN) {
            self.marks.pop_front();
        }
        let &(then, before) = self.marks.front()?;
        let secs = (now - then).as_secs_f64();
        let pace = (done - before) as f64 / secs;
        (secs >= 1.0 && done > before).then(|| total.saturating_sub(done) as f64 / pace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hardware encoder that stops after five frames.
    fn broken(opts: &EncodeOptions, size: (u32, u32)) -> Choice {
        let software = EncodeOptions { hardware: false, ..opts.clone() };
        let mut choice = encode::choose(&software, size);
        if opts.hardware {
            choice.hardware = true;
            choice.args.extend(["-frames:v".into(), "5".into()]);
        }
        choice
    }

    #[test]
    fn a_hardware_encoder_that_stops_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        if Renderer::new(base, RenderOptions::default()).is_err() || !encode_works() {
            eprintln!("skipped: no GPU or no ffmpeg");
            return;
        }
        let mut project = Project::with_size(320, 180, 30.0);
        let clips = r##"{"id":"v1","kind":"video","clips":[
            {"id":"c1","start":0,"duration":4,"color":"#3366cc"}]}"##;
        project.tracks = vec![serde_json::from_str(clips).unwrap()];
        let mut exporter = Exporter { choose: broken, ..Default::default() };
        let out = base.join("out.mp4");
        let opts = ExportOptions::default();
        let report = exporter.export(&project, base, &out, &opts, &mut |_| true).unwrap();
        assert_eq!((report.frames, report.encoder.as_str()), (120, "libx264"));
        let [warning] = &report.warnings[..] else {
            panic!("{:?}", report.warnings);
        };
        assert!(warning.contains("hardware encoder stopped"), "{warning}");
        let length = motion_media::probe(&out).unwrap().duration;
        assert!((length - 4.0).abs() < 0.05, "{length} seconds");
    }

    fn encode_works() -> bool {
        encode::encoders().iter().any(|e| e == "libx264")
    }

    #[test]
    fn the_time_left_follows_the_pace_of_the_last_seconds() {
        let start = Instant::now();
        let at = |secs: f64| start + Duration::from_secs_f64(secs);
        let mut pace = Pace::default();
        assert_eq!(pace.left(at(0.0), 0, 1000), None);
        assert_eq!(pace.left(at(0.5), 5, 1000), None, "too early to tell");
        // 10 frames per second.
        assert_eq!(pace.left(at(2.0), 20, 1000), Some(98.0));
        for s in 3..=10 {
            pace.left(at(s as f64), s * 10, 1000);
        }
        // Then 50 per second: the slow start is forgotten after ten seconds.
        let mut left = None;
        for s in 11..=20 {
            left = pace.left(at(s as f64), 100 + (s - 10) * 50, 1000);
        }
        assert_eq!(left, Some(400.0 / 50.0));
    }
}
