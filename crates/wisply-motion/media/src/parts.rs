//! A video encoded in more than one run. Every run writes a NUT file, which
//! keeps exact times and can be read when it breaks off. Such a file is cut
//! at its last key frame, the next run goes on from there, and in the end
//! all of them are joined without encoding again.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};

use crate::proc;

/// File extension of a part.
pub const EXT: &str = "nut";

/// One run of the encoder.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub file: PathBuf,
    pub frames: u64,
}

/// Frames at the start of `file` that are whole and need nothing after them.
fn whole_frames(file: &Path, fps: f64) -> Result<u64> {
    let mut cmd = proc::ffprobe();
    cmd.args(["-select_streams", "v:0", "-of", "csv=p=0"]).args(["-show_entries", "packet=pts_time,flags"]).arg(file);
    let list = run(cmd, "cannot read an unfinished part")?;
    let packets = list.lines().map_while(|line| {
        let (time, flags) = line.split_once(',')?;
        Some((time.parse::<f64>().ok()?, flags.starts_with('K')))
    });
    Ok(before_last_key(packets, fps))
}

/// Number of packets before the last key frame, when they hold exactly the
/// first pictures. A key frame with pictures from before it in later packets
/// does not count.
fn before_last_key(packets: impl Iterator<Item = (f64, bool)>, fps: f64) -> u64 {
    let (mut start, mut newest, mut whole) = (None, -1, 0);
    for (n, (time, key)) in packets.enumerate() {
        let start = *start.get_or_insert(time);
        let shown = ((time - start) * fps).round() as i64;
        if key && newest == n as i64 - 1 && shown == n as i64 {
            whole = n as u64;
        }
        newest = newest.max(shown);
    }
    whole
}

/// Saves what is whole of `file`, a run that broke off, as `out`. None when
/// that is not a single key frame distance.
pub fn rescue(file: &Path, fps: f64, out: &Path) -> Result<Option<Part>> {
    let frames = whole_frames(file, fps)?;
    if frames == 0 {
        return Ok(None);
    }
    let mut cmd = proc::ffmpeg();
    cmd.arg("-y").arg("-i").arg(file);
    cmd.args(["-map", "0:v:0", "-c", "copy", "-frames:v"]).arg(frames.to_string()).args(["-f", "nut"]).arg(out);
    run(cmd, "cannot cut an unfinished part")?;
    let file = out.to_path_buf();
    Ok(Some(Part { file, frames }))
}

/// Joins the parts of a video and its sound into `out`.
pub fn join(parts: &[Part], fps: f64, audio: Option<&Path>, out: &Path) -> Result<()> {
    let first = parts.first().ok_or_else(|| anyhow!("no video to join"))?;
    let mut cmd = proc::ffmpeg();
    cmd.arg("-y");
    if parts.len() > 1 {
        let list = first.file.with_file_name("join.txt");
        std::fs::write(&list, script(parts, fps)?)?;
        cmd.args(["-f", "concat", "-safe", "0", "-i"]).arg(list);
    } else {
        cmd.arg("-i").arg(&first.file);
    }
    if let Some(audio) = audio {
        cmd.arg("-i").arg(audio).args(["-map", "0:v:0", "-map", "1:a:0", "-shortest"]);
    }
    cmd.args(["-c", "copy"]);
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("");
    if ["mp4", "mov", "m4v"].iter().any(|e| ext.eq_ignore_ascii_case(e)) {
        cmd.args(["-movflags", "+faststart"]);
        // NUT has its own name for HEVC, which Apple players do not know.
        if codec(&first.file)? == "hevc" {
            cmd.args(["-tag:v", "hvc1"]);
        }
    }
    cmd.arg(out);
    run(cmd, "final mux failed").map(|_| ())
}

/// The list for ffmpeg's concat reader. Lengths come from the frame count,
/// so every part starts exactly on its frame.
fn script(parts: &[Part], fps: f64) -> Result<String> {
    let mut list = String::from("ffconcat version 1.0\n");
    for part in parts {
        let name = part.file.file_name().and_then(|n| n.to_str());
        let name = name.context("a part has no name")?;
        let secs = part.frames as f64 / fps;
        list.push_str(&format!("file {name}\nduration {secs:.6}\n"));
    }
    Ok(list)
}

fn codec(file: &Path) -> Result<String> {
    let mut cmd = proc::ffprobe();
    cmd.args(["-select_streams", "v:0", "-of", "csv=p=0"]).args(["-show_entries", "stream=codec_name"]).arg(file);
    Ok(run(cmd, "cannot read a part")?.trim().to_string())
}

fn run(mut cmd: Command, failed: &str) -> Result<String> {
    let o = cmd.output().context("cannot start ffmpeg")?;
    if !o.status.success() {
        bail!("{failed}: {}", String::from_utf8_lossy(&o.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{Codec, EncodeOptions, Encoder, choose, encoders};

    fn whole(frames: &[(i64, bool)]) -> u64 {
        // A stream with reordered pictures starts later than zero.
        let packets = frames.iter().map(|&(n, key)| ((n + 2) as f64 / 60.0, key));
        before_last_key(packets, 60.0)
    }

    #[test]
    fn a_broken_off_file_is_kept_up_to_its_last_key_frame() {
        assert_eq!(whole(&[]), 0);
        assert_eq!(whole(&[(0, true), (1, false)]), 0);
        assert_eq!(whole(&[(0, true), (1, false), (2, true), (3, false)]), 2);
        // Pictures are packed in another order than they are shown.
        let reordered = [(0, true), (3, false), (1, false), (2, false), (4, true)];
        assert_eq!(whole(&reordered), 4);
        // Picture 2 comes after the key frame 3 that it needs.
        assert_eq!(whole(&[(0, true), (1, false), (3, true), (2, false)]), 0);
    }

    /// A PC that went down: the file has its length, but the end of it never
    /// reached the disk.
    #[test]
    fn a_part_that_ends_in_zeros_is_rescued() {
        let dir = tempfile::tempdir().unwrap();
        let [file, out] = ["part.nut", "out.nut"].map(|n| dir.path().join(n));
        let mut cmd = proc::ffmpeg();
        cmd.args(["-f", "lavfi", "-i", "testsrc=s=320x180:r=30:d=4"]).args(["-c:v", "mpeg4", "-g", "10"]).arg(&file);
        if !cmd.output().is_ok_and(|o| o.status.success()) {
            eprintln!("skipped: no ffmpeg");
            return;
        }
        let mut bytes = std::fs::read(&file).unwrap();
        let half = bytes.len() / 2;
        bytes[half..].fill(0);
        std::fs::write(&file, bytes).unwrap();
        let part = rescue(&file, 30.0, &out).unwrap().expect("half of it");
        assert!((20..100).contains(&part.frames), "{}", part.frames);
        assert_eq!(part.frames % 10, 0, "it ends before a key frame");
        // It has the frames it should have, and they can be shown.
        let mut cmd = proc::ffprobe();
        cmd.args(["-count_frames", "-select_streams", "v:0"])
            .args(["-of", "csv=p=0", "-show_entries", "stream=nb_read_frames"])
            .arg(&out);
        let shown = run(cmd, "cannot read it").unwrap();
        assert_eq!(shown.trim(), part.frames.to_string());
    }

    /// A run that broke off goes on from a key frame that no picture before
    /// it needs. Not every encoder makes those by itself.
    #[test]
    fn every_codec_can_go_on_after_a_break() {
        let dir = tempfile::tempdir().unwrap();
        let size = (320, 180);
        for (codec, ext, tag) in [
            (Codec::H264, "mp4", "avc1"),
            (Codec::Hevc, "mp4", "hvc1"),
            (Codec::Av1, "mp4", "av01"),
            (Codec::Prores, "mov", "apch"),
            (Codec::Vp9, "webm", "[0][0][0][0]"),
        ] {
            for hardware in [false, true] {
                let opts = EncodeOptions { codec, hardware, ..Default::default() };
                let choice = choose(&opts, size);
                let name = &choice.name;
                let out = dir.path().join(format!("{name}.{ext}"));
                if out.exists() {
                    continue;
                }
                if !encoders().contains(name) {
                    eprintln!("skipped: this ffmpeg has no {name}");
                    continue;
                }
                let file = dir.path().join(format!("{name}.nut"));
                let mut enc = Encoder::start(&file, size, 30.0, &choice, None).unwrap();
                let frames = 360;
                for n in 0..frames as usize {
                    // Stripes that move.
                    let stripes = (0..320 * 180 * 3 / 2).map(|i| ((i + n * 3) % 64 * 4) as u8);
                    enc.write_frame(&stripes.collect::<Vec<_>>()).unwrap();
                }
                enc.finish().unwrap();
                let whole = whole_frames(&file, 30.0).unwrap();
                assert!(whole > 0, "{name} makes no such key frame");
                // Players look for the usual name of the codec.
                join(&[Part { file, frames }], 30.0, None, &out).unwrap();
                let mut cmd = proc::ffprobe();
                cmd.args(["-select_streams", "v:0", "-of", "csv=p=0"])
                    .args(["-show_entries", "stream=codec_tag_string"])
                    .arg(&out);
                assert_eq!(run(cmd, "cannot read it").unwrap().trim(), tag, "{name}");
            }
        }
    }

    #[test]
    fn the_script_gives_every_part_its_exact_length() {
        let part = |n: u64, frames| Part { file: format!("some folder/{n}.nut").into(), frames };
        let text = script(&[part(0, 119), part(1, 1)], 60.0).unwrap();
        assert_eq!(text, "ffconcat version 1.0\nfile 0.nut\nduration 1.983333\nfile 1.nut\nduration 0.016667\n");
    }
}
