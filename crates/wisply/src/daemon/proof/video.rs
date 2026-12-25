use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use wisply_core::Fail;

use super::super::media::tools;
use super::short;

const BOX: (u32, u32) = (1280, 800);
const MAX_GAP_S: f64 = 4.0;

pub(super) fn concat_list(items: &[(f64, String)], end: f64) -> String {
    let mut out = String::new();
    for (i, (t, file)) in items.iter().enumerate() {
        let next = items.get(i + 1).map_or(t + end, |(n, _)| *n);
        let dur = (next - t).clamp(0.05, MAX_GAP_S);
        let _ = writeln!(out, "file '{}'\nduration {dur:.3}", file.replace('\\', "/"));
    }
    if let Some((_, last)) = items.last() {
        let _ = writeln!(out, "file '{}'", last.replace('\\', "/"));
    }
    out
}

pub(super) fn encode(home: &Path, dir: &Path, list: &str) -> Result<(), Fail> {
    let ffmpeg = tools::need_ffmpeg(home)?;
    let list_file = dir.join("frames.txt");
    fs::write(&list_file, list).map_err(|e| Fail::new(format!("cannot write the frame list: {e}")))?;
    let (w, h) = BOX;
    let filter = format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=white,format=yuv420p"
    );
    let mut cmd = Command::new(ffmpeg);
    cmd.current_dir(dir)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", "frames.txt", "-vf"])
        .arg(&filter)
        .args([
            "-r",
            "10",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "30",
            "-movflags",
            "+faststart",
            "video.mp4",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    crate::hidden::hide(&mut cmd);
    let out = cmd.output().map_err(|e| Fail::new(format!("cannot start ffmpeg: {e}")))?;
    let _ = fs::remove_file(&list_file);
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(Fail::new(format!("video failed: {}", short(err.lines().last().unwrap_or("ffmpeg failed"), 200))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_list_keeps_time_and_caps_gaps() {
        let items = vec![(10.0, "a.jpg".to_string()), (10.5, "b.jpg".to_string()), (30.0, "c.jpg".to_string())];
        let list = concat_list(&items, 1.5);
        assert_eq!(
            list,
            "file 'a.jpg'
duration 0.500
file 'b.jpg'
duration 4.000
file 'c.jpg'
duration 1.500
file 'c.jpg'
"
        );
        assert_eq!(concat_list(&[], 1.0), "");
    }
}
