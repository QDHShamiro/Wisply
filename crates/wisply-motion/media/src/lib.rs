//! Wisply Motion media I/O. Everything goes through FFmpeg child processes:
//! any codec FFmpeg knows works, hardware decode/encode is used when it
//! works, and a broken file can never crash the editor.

pub mod audio;
pub mod bake;
pub mod decode;
pub mod dsp;
pub mod encode;
pub mod fetch;
pub mod html;
pub mod loudness;
pub mod master;
pub mod parts;
pub mod picture;
pub mod probe;
pub mod proc;
pub mod proxy;
pub mod sfx;
pub mod stacked;
pub mod sticker;
pub mod svg;

pub use audio::{Mixdown, Mixer, decode_mono, resolve};
pub use decode::{Frame, PixelFormat, VideoReader, decode_image, frame_len};
pub use encode::{Codec, EncodeOptions, Encoder, encoder_works, fps_str};
pub use html::{HtmlRenderer, find_browser, is_html_path};
pub use loudness::{Measurement, measure_file};
pub use master::{Master, MasterReport};
pub use picture::write_png;
pub use probe::{MediaInfo, is_image_path, probe};

/// First line of what ffmpeg says about its version.
pub fn ffmpeg_version() -> Option<String> {
    let out = proc::ffmpeg().arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    Some(text.lines().next().unwrap_or("").to_string())
}

/// Short report of what this PC's ffmpeg can do (for `wisply motion doctor`).
pub fn doctor() -> serde_json::Value {
    let hw: Vec<&str> = ["h264_nvenc", "hevc_nvenc", "av1_nvenc", "h264_qsv", "h264_amf", "h264_mf"]
        .into_iter()
        .filter(|e| encoder_works(e))
        .collect();
    serde_json::json!({
        "ffmpeg": ffmpeg_version(),
        "hardware_encoders": hw,
        "h264_encoder": encode::choose(&EncodeOptions::default(), (1920, 1080)).name,
    })
}
