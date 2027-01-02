//! Encoding raw I420 frames to a video file through an ffmpeg pipe.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::proc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    #[default]
    H264,
    Hevc,
    Av1,
    /// WebM (VP9 + Opus).
    Vp9,
    /// ProRes 422 HQ for further editing.
    Prores,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct EncodeOptions {
    #[serde(default)]
    pub codec: Codec,
    /// 0 (best) .. 51 (smallest). Around 18-23 looks great for social media.
    #[serde(default = "default_quality")]
    pub quality: u8,
    /// Use the GPU encoder (NVENC, Quick Sync, AMF) when it works.
    #[serde(default = "default_true")]
    pub hardware: bool,
    /// Audio file to mux in (already encoded, copied as is).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<PathBuf>,
}

fn default_quality() -> u8 {
    20
}
fn default_true() -> bool {
    true
}

impl Default for EncodeOptions {
    fn default() -> Self {
        EncodeOptions { codec: Codec::H264, quality: 20, hardware: true, audio: None }
    }
}

/// Frame rate as ffmpeg likes it: `30`, `30000/1001`, or a decimal.
pub fn fps_str(f: f64) -> String {
    if (f - f.round()).abs() < 1e-6 {
        return format!("{}", f.round() as i64);
    }
    let ntsc = f * 1001.0 / 1000.0;
    if (ntsc - ntsc.round()).abs() < 1e-3 {
        return format!("{}/1001", ntsc.round() as i64 * 1000);
    }
    format!("{f:.6}")
}

/// Names of encoders this ffmpeg build has.
pub fn encoders() -> &'static Vec<String> {
    static E: OnceLock<Vec<String>> = OnceLock::new();
    E.get_or_init(|| {
        let out = proc::ffmpeg().arg("-encoders").output();
        let Ok(out) = out else { return Vec::new() };
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| {
                let mut it = l.split_whitespace();
                let flags = it.next()?;
                (flags.len() == 6 && (flags.starts_with('V') || flags.starts_with('A')))
                    .then(|| it.next().map(String::from))?
            })
            .collect()
    })
}

/// An encoder that works on this PC, with its settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub name: String,
    /// It is a part of the graphics card or the processor.
    pub hardware: bool,
    pub args: Vec<String>,
    pub pix_fmt: &'static str,
}

impl Choice {
    fn new(name: &str, args: &[&str]) -> Choice {
        Choice {
            name: name.to_string(),
            hardware: false,
            args: args.iter().map(|a| a.to_string()).collect(),
            pix_fmt: "yuv420p",
        }
    }

    /// Name and settings; two videos with the same text can be joined.
    pub fn describe(&self) -> String {
        format!("{} {}", self.name, self.args.join(" "))
    }

    /// The hardware encoder `name` at quality `q`.
    fn hardware(name: &str, q: u8) -> Choice {
        let quality = media_foundation_quality(q).to_string();
        let q = q.min(51).to_string();
        let choice = if name.ends_with("_nvenc") {
            let rate = ["-rc", "vbr", "-cq", &q, "-b:v", "0", "-spatial-aq", "1"];
            // At p5 and above the encoder of a GTX 1060 stops for good now and
            // then while something else computes on the card.
            Choice::new(name, &[&["-preset", "p4", "-tune", "hq"], &rate[..]].concat())
        } else if name.ends_with("_qsv") {
            Choice::new(name, &["-preset", "medium", "-global_quality", &q])
        } else if name.ends_with("_mf") {
            // Without the first one Windows may take its slow software
            // encoder, without the profile the simplest kind of H.264. The
            // key frames are as far apart as the ones of x264.
            let mode = ["-hw_encoding", "1", "-profile:v", "100", "-g", "250"];
            let rate = ["-rate_control", "quality", "-quality", &quality];
            // It leaves out the colours, and players would guess them.
            let colors = ["-bsf:v", BT709];
            Choice { pix_fmt: "nv12", ..Choice::new(name, &[&mode[..], &rate, &colors].concat()) }
        } else {
            let rate = ["-rc", "cqp", "-qp_i", &q, "-qp_p", &q];
            Choice::new(name, &[&["-quality", "quality"], &rate[..]].concat())
        };
        Choice { hardware: true, ..choice }
    }

    /// Checks with a tiny encode that this really works at a picture size: a
    /// build can list NVENC without a matching graphics card, and many cards
    /// stop at 4096 pixels. Done once per encoder and size.
    fn works(&self, (w, h): (u32, u32)) -> bool {
        static CACHE: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        let key = format!("{} {w}x{h}", self.name);
        if let Some(v) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return *v;
        }
        let ok = encoders().contains(&self.name)
            && proc::ffmpeg()
                .args(["-f", "lavfi", "-i"])
                .arg(format!("color=c=black:s={w}x{h}:r=30:d=0.1"))
                .args(["-c:v", &self.name])
                .args(&self.args)
                .args(["-pix_fmt", self.pix_fmt, "-f", "null", "-"])
                .output()
                .is_ok_and(|o| o.status.success());
        cache.lock().unwrap_or_else(|e| e.into_inner()).insert(key, ok);
        ok
    }
}

/// Writes the colour space into an H.264 stream.
const BT709: &str = "h264_metadata=video_full_range_flag=0:colour_primaries=1\
    :transfer_characteristics=1:matrix_coefficients=1";

/// Media Foundation counts quality from 1 to 100 (best).
fn media_foundation_quality(q: u8) -> i32 {
    (80 + (20 - q.min(51) as i32) * 2).clamp(1, 100)
}

/// True when this hardware encoder works on this PC.
pub fn encoder_works(name: &str) -> bool {
    Choice::hardware(name, default_quality()).works((1920, 1080))
}

/// Picks the encoder for pictures of `size`.
pub fn choose(opts: &EncodeOptions, size: (u32, u32)) -> Choice {
    // Media Foundation is part of Windows and reaches the graphics card
    // where this ffmpeg is too new for its driver.
    let hw: &[&str] = match opts.codec {
        Codec::H264 => &["h264_nvenc", "h264_qsv", "h264_amf", "h264_mf"],
        Codec::Hevc => &["hevc_nvenc", "hevc_qsv", "hevc_amf"],
        Codec::Av1 => &["av1_nvenc", "av1_qsv", "av1_amf"],
        _ => &[],
    };
    if opts.hardware && std::env::var("WISPLY_MOTION_NO_HW_ENCODE").is_err() {
        let hw = hw.iter().map(|name| Choice::hardware(name, opts.quality));
        if let Some(found) = hw.into_iter().find(|c| c.works(size)) {
            return found;
        }
    }
    let q = opts.quality.min(51).to_string();
    match opts.codec {
        Codec::H264 => Choice::new("libx264", &["-preset", "fast", "-crf", &q]),
        Codec::Hevc => {
            // Else pictures from before a key frame may need it, and an
            // export that broke off could not go on from there.
            let closed = ["-x265-params", "open-gop=0"];
            let rate = ["-preset", "fast", "-crf", &q];
            Choice::new("libx265", &[&rate[..], &closed].concat())
        }
        Codec::Av1 => Choice::new("libsvtav1", &["-preset", "8", "-crf", &q]),
        Codec::Vp9 => {
            let speed = ["-row-mt", "1", "-deadline", "good", "-cpu-used", "4"];
            Choice::new("libvpx-vp9", &[&["-crf", &q, "-b:v", "0"], &speed[..]].concat())
        }
        Codec::Prores => Choice { pix_fmt: "yuv422p10le", ..Choice::new("prores_ks", &["-profile:v", "3"]) },
    }
}

/// Ends an encoder that takes no more frames. It counts its own naps and not
/// the clock: a PC that slept or a program that was paused is no reason.
struct Watch {
    child: Mutex<Child>,
    /// Naps until the end, 0 while nobody waits for the encoder.
    left: AtomicU32,
    watched: bool,
}

impl Watch {
    const NAP: Duration = Duration::from_millis(500);

    fn start(child: Child, watched: bool) -> Arc<Watch> {
        let watch = Arc::new(Watch { child: Mutex::new(child), left: AtomicU32::new(0), watched });
        let mine = watch.clone();
        if watched {
            std::thread::spawn(move || {
                while Arc::strong_count(&mine) > 1 {
                    std::thread::sleep(Watch::NAP);
                    let left = mine.left.load(Ordering::Relaxed);
                    if left > 1 {
                        let _ = mine.left.compare_exchange(left, left - 1, Ordering::Relaxed, Ordering::Relaxed);
                    } else if left == 1 {
                        let _ = mine.child().kill();
                    }
                }
            });
        }
        watch
    }

    fn child(&self) -> MutexGuard<'_, Child> {
        self.child.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn within(&self, limit: Duration) {
        self.left.store((limit.as_millis() / Watch::NAP.as_millis()) as u32, Ordering::Relaxed);
    }

    fn rest(&self) {
        self.left.store(0, Ordering::Relaxed);
    }

    /// Waits without keeping the child to itself.
    fn wait(&self) -> std::io::Result<ExitStatus> {
        if !self.watched {
            return self.child().wait();
        }
        loop {
            if let Some(status) = self.child().try_wait()? {
                self.rest();
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

/// Longest wait of one frame for a hardware encoder.
const FRAME_LIMIT: Duration = Duration::from_secs(30);
/// Longest wait for its last frames and the end of the file.
const END_LIMIT: Duration = Duration::from_secs(180);

/// Sends raw I420 frames to ffmpeg, which encodes and muxes them.
pub struct Encoder {
    watch: Arc<Watch>,
    stdin: Option<ChildStdin>,
    err: Option<JoinHandle<String>>,
    frame_len: usize,
    pub frames: u64,
    pub encoder: String,
    out: PathBuf,
}

impl Encoder {
    pub fn spawn(out: &Path, width: u32, height: u32, fps: f64, opts: &EncodeOptions) -> Result<Encoder> {
        let choice = choose(opts, (width, height));
        Encoder::start(out, (width, height), fps, &choice, opts.audio.as_deref())
    }

    /// Like [`Encoder::spawn`], with an encoder that is chosen already.
    pub fn start(
        out: &Path,
        (width, height): (u32, u32),
        fps: f64,
        choice: &Choice,
        audio: Option<&Path>,
    ) -> Result<Encoder> {
        if width % 2 == 1 || height % 2 == 1 {
            bail!("video size must be even, got {width}x{height}");
        }
        let mut cmd = proc::ffmpeg();
        cmd.args(["-y", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", &format!("{width}x{height}")]);
        cmd.args(["-r", &fps_str(fps), "-color_range", "tv", "-colorspace", "bt709"]);
        cmd.args(["-color_primaries", "bt709", "-color_trc", "bt709", "-i", "-"]);
        if let Some(a) = audio {
            cmd.arg("-i").arg(a);
        }
        cmd.args(["-map", "0:v:0"]);
        if audio.is_some() {
            cmd.args(["-map", "1:a:0"]);
        }
        cmd.args(["-c:v", &choice.name]);
        cmd.args(&choice.args);
        cmd.args([
            "-pix_fmt",
            choice.pix_fmt,
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
        ]);
        if audio.is_some() {
            let webm = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("webm"));
            if webm {
                cmd.args(["-c:a", "libopus", "-b:a", "160k"]);
            } else {
                cmd.args(["-c:a", "copy"]);
            }
        }
        let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "mp4" || ext == "mov" || ext == "m4v" {
            cmd.args(["-movflags", "+faststart"]);
        }
        cmd.arg(out);
        cmd.stdin(Stdio::piped());
        let mut child = cmd.spawn().context("cannot start ffmpeg (is it installed?)")?;
        let err = Some(proc::drain_stderr(child.stderr.take()));
        let stdin = child.stdin.take();
        Ok(Encoder {
            watch: Watch::start(child, choice.hardware),
            stdin,
            err,
            frame_len: crate::decode::frame_len(width, height, crate::decode::PixelFormat::I420),
            frames: 0,
            encoder: choice.name.clone(),
            out: out.to_path_buf(),
        })
    }

    pub fn write_frame(&mut self, i420: &[u8]) -> Result<()> {
        if i420.len() != self.frame_len {
            bail!("frame has {} bytes, expected {}", i420.len(), self.frame_len);
        }
        let Some(stdin) = self.stdin.as_mut() else { bail!("encoder already finished") };
        self.watch.within(FRAME_LIMIT);
        let sent = stdin.write_all(i420);
        self.watch.rest();
        if let Err(e) = sent {
            let msg = self.fail_message();
            bail!("encoder stopped ({e}): {msg}");
        }
        self.frames += 1;
        Ok(())
    }

    fn fail_message(&mut self) -> String {
        self.stdin = None;
        self.watch.within(FRAME_LIMIT);
        let _ = self.watch.wait();
        self.err.take().and_then(|e| e.join().ok()).unwrap_or_default()
    }

    pub fn finish(mut self) -> Result<PathBuf> {
        self.stdin = None;
        self.watch.within(END_LIMIT);
        let status = self.watch.wait()?;
        let msg = self.err.take().and_then(|e| e.join().ok()).unwrap_or_default();
        if !status.success() {
            bail!("ffmpeg failed to write {}: {msg}", self.out.display());
        }
        Ok(self.out.clone())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if self.stdin.is_some() {
            // Dropped without finish (error or cancel): stop ffmpeg.
            self.stdin = None;
            proc::kill(&mut self.watch.child());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encoder_that_stands_still_is_ended() {
        let mut cmd = proc::ffmpeg();
        cmd.args(["-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", "64x64", "-i", "-", "-f", "null", "-"]);
        let Ok(mut child) = cmd.stdin(Stdio::piped()).spawn() else {
            eprintln!("skipped: no ffmpeg");
            return;
        };
        // It waits for a frame that never comes.
        let _open = child.stdin.take();
        let watch = Watch::start(child, true);
        let start = std::time::Instant::now();
        watch.within(Duration::from_secs(1));
        assert!(!watch.wait().unwrap().success());
        assert!(start.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn fps_strings() {
        assert_eq!(fps_str(30.0), "30");
        assert_eq!(fps_str(29.97002997), "30000/1001");
        assert_eq!(fps_str(23.976), "24000/1001");
        assert_eq!(fps_str(12.5), "12.500000");
    }
}
