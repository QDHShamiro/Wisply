use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use flate2::read::ZlibDecoder;
use regex::bytes::Regex;

use super::files::Kind;
use super::report::{Hit, Meta, Sev};

const HEAD: u64 = 4_000_000;
const MOOV: u64 = 64_000_000;
const SIDE_BOX: u64 = 4_000_000;
const TEXT_LIMIT: u64 = 1_000_000;
const BIG_IMAGE: u64 = 500_000;
const HUGE_IMAGE: u64 = 1_000_000;
const WIDE: u32 = 2560;
const BIG_VIDEO: u64 = 10_000_000;
const PROMPT_KEYS: &[&str] =
    &["parameters", "prompt", "workflow", "invokeai_metadata", "sd-metadata", "dream", "generation_data", "comfyui"];

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "media.prompt-in-file",
        sev: Sev::Low,
        why: "the image still holds the generator prompt and settings in its metadata",
        fix: "if you do not want to share the prompt, export a copy without metadata",
    },
    Meta {
        id: "media.c2pa",
        sev: Sev::Info,
        why: "the file carries a C2PA content credential (where it came from)",
        fix: "keep it; it is an honest record of origin",
    },
    Meta {
        id: "media.ai-label",
        sev: Sev::Info,
        why: "the metadata marks the file as AI-generated",
        fix: "keep it, and label AI pictures honestly where you show them",
    },
    Meta {
        id: "media.ai-tool",
        sev: Sev::Info,
        why: "the metadata names an AI image or video tool",
        fix: "fine if you show AI use; edit and finish the piece so it does not look like a raw export",
    },
    Meta {
        id: "speed.big-image",
        sev: Sev::Low,
        why: "a large image file on the website",
        fix: "export WebP or AVIF at most 2x the shown size, ideally under 200 KB",
    },
    Meta {
        id: "speed.huge-image",
        sev: Sev::Low,
        why: "the image is wider than any screen needs",
        fix: "scale it to at most 2560 px wide, or serve sizes with srcset",
    },
    Meta {
        id: "media.low-res-video",
        sev: Sev::Medium,
        why: "the video resolution is low, it looks blurry on phones",
        fix: "export at least 1080p (1080x1920 for TikTok, Reels and Shorts)",
    },
    Meta {
        id: "media.low-fps",
        sev: Sev::Low,
        why: "the frame rate is under 24 fps, motion looks choppy",
        fix: "export at 30 or 60 fps",
    },
    Meta {
        id: "media.no-audio",
        sev: Sev::Low,
        why: "the video has no sound track",
        fix: "add voice, music or real sound; silent clips feel unfinished",
    },
    Meta {
        id: "media.low-bitrate",
        sev: Sev::Medium,
        why: "the bitrate is low for this resolution, it will look blocky",
        fix: "export with about 8-12 Mbps at 1080p",
    },
    Meta {
        id: "speed.big-video",
        sev: Sev::Medium,
        why: "a large video file on the website",
        fix: "compress it (H.264 or AV1), keep hero videos under 5 MB and add a poster image",
    },
    Meta {
        id: "media.ai-clip-shape",
        sev: Sev::Info,
        why: "length and silence match a raw AI video generator export",
        fix: "edit it: cut to the beat, add real sound, mix in real footage",
    },
];

fn meta(id: &str) -> &'static Meta {
    CHECKS.iter().find(|m| m.id == id).expect("visual check id")
}

static AI_TOOL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i-u)\b(midjourney|dall.{0,2}e|openai|chatgpt|stable.?diffusion|sdxl|firefly|novelai|ideogram|leonardo\.ai|imagen|synthid|bing image creator|microsoft designer|sora|runwayml|kling|pika labs|dream machine|hailuo|minimax|google veo|veo ?[23]|grok|flux\.1|black forest labs|recraft|krea|comfyui|automatic1111|invokeai|fooocus|gemini|nano.?banana|seedream|seedance|hunyuan)\b",
    )
    .expect("ai tool")
});
static PROMPT_MARK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i-u)steps: ?\d+, ?sampler:|negative prompt:|"class_type"|"negative_prompt"|"sampler_name""#)
        .expect("prompt mark")
});
static AI_SOURCE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u)(?:compositeWith)?[tT]rainedAlgorithmicMedia|digitalsourcetype/algorithmicMedia").expect("source")
});

#[derive(Default)]
struct Seen {
    width: u32,
    height: u32,
    keys: Vec<String>,
    meta: Vec<u8>,
    c2pa: bool,
}

fn be32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn be16(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 2).map_or(0, |s| u32::from(u16::from_be_bytes([s[0], s[1]])))
}

fn le16(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 2).map_or(0, |s| u32::from(u16::from_le_bytes([s[0], s[1]])))
}

fn le24(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 3).map_or(0, |s| u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

fn inflate(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let _ = ZlibDecoder::new(data).take(TEXT_LIMIT).read_to_end(&mut out);
    out
}

fn png(raw: &[u8], seen: &mut Seen) {
    let mut i = 8;
    while i + 12 <= raw.len() {
        let len = be32(raw, i) as usize;
        let kind = &raw[i + 4..i + 8];
        let Some(data) = raw.get(i + 8..i + 8 + len) else { break };
        match kind {
            b"IHDR" => (seen.width, seen.height) = (be32(data, 0), be32(data, 4)),
            b"tEXt" | b"zTXt" | b"iTXt" => {
                let cut = data.iter().position(|b| *b == 0).unwrap_or(data.len());
                seen.keys.push(String::from_utf8_lossy(&data[..cut]).to_lowercase());
                let rest = data.get(cut + 1..).unwrap_or_default();
                match kind {
                    b"zTXt" => seen.meta.extend(inflate(rest.get(1..).unwrap_or_default())),
                    b"iTXt" if rest.first() == Some(&1) => {
                        let mut parts = rest.get(2..).unwrap_or_default().splitn(3, |b| *b == 0);
                        let text = parts.nth(2).unwrap_or_default();
                        seen.meta.extend(inflate(text));
                    }
                    _ => seen.meta.extend_from_slice(rest),
                }
                seen.meta.push(b'\n');
            }
            b"eXIf" => seen.meta.extend_from_slice(data),
            b"caBX" => seen.c2pa = true,
            b"IDAT" | b"IEND" => {}
            _ => {}
        }
        i += 12 + len;
    }
}

fn jpeg(raw: &[u8], seen: &mut Seen) {
    let mut i = 2;
    while i + 4 <= raw.len() && raw[i] == 0xFF {
        let marker = raw[i + 1];
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            i += 2;
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        let len = be16(raw, i + 2) as usize;
        let Some(data) = raw.get(i + 4..i + 2 + len) else { break };
        match marker {
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                (seen.height, seen.width) = (be16(data, 1), be16(data, 3));
            }
            0xE1..=0xEF | 0xFE => {
                if marker == 0xEB && data.windows(4).any(|w| w == b"c2pa") {
                    seen.c2pa = true;
                }
                seen.meta.extend_from_slice(data);
                seen.meta.push(b'\n');
            }
            _ => {}
        }
        i += 2 + len;
    }
}

fn webp(raw: &[u8], seen: &mut Seen) {
    let mut i = 12;
    while i + 8 <= raw.len() {
        let len = u32::from_le_bytes([raw[i + 4], raw[i + 5], raw[i + 6], raw[i + 7]]) as usize;
        let Some(data) = raw.get(i + 8..i + 8 + len) else { break };
        match &raw[i..i + 4] {
            b"VP8X" => (seen.width, seen.height) = (le24(data, 4) + 1, le24(data, 7) + 1),
            b"VP8L" if data.len() >= 5 => {
                let bits = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
                (seen.width, seen.height) = ((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1);
            }
            b"VP8 " if seen.width == 0 => (seen.width, seen.height) = (le16(data, 6) & 0x3FFF, le16(data, 8) & 0x3FFF),
            b"EXIF" | b"XMP " => seen.meta.extend_from_slice(data),
            b"C2PA" => seen.c2pa = true,
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
}

fn bmff_image(raw: &[u8], seen: &mut Seen) {
    if let Some(at) = raw.windows(4).position(|w| w == b"ispe") {
        (seen.width, seen.height) = (be32(raw, at + 8), be32(raw, at + 12));
    }
    let end = raw.len().min(2_000_000);
    seen.meta.extend_from_slice(&raw[..end]);
    seen.c2pa |= raw[..end].windows(4).any(|w| w == b"c2pa");
}

fn read_head(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut raw = Vec::new();
    File::open(path).ok()?.take(limit).read_to_end(&mut raw).ok()?;
    Some(raw)
}

fn image(path: &Path) -> Seen {
    let mut seen = Seen::default();
    let Some(raw) = read_head(path, HEAD) else { return seen };
    if raw.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(&raw, &mut seen);
    } else if raw.starts_with(&[0xFF, 0xD8]) {
        jpeg(&raw, &mut seen);
    } else if raw.starts_with(b"RIFF") && raw.get(8..12) == Some(b"WEBP") {
        webp(&raw, &mut seen);
    } else if raw.starts_with(b"GIF8") {
        (seen.width, seen.height) = (le16(&raw, 6), le16(&raw, 8));
    } else if raw.get(4..8) == Some(b"ftyp") {
        bmff_image(&raw, &mut seen);
    }
    seen
}

fn origin_hits(name: &str, seen: &Seen) -> Vec<Hit> {
    let mut out = Vec::new();
    let stripped: Vec<u8> = seen.meta.iter().copied().filter(|b| *b != 0).collect();
    let prompt_key = seen.keys.iter().find(|k| PROMPT_KEYS.contains(&k.as_str()));
    if let Some(key) = prompt_key {
        out.push(meta("media.prompt-in-file").hit(name, 0).more(format!("'{key}' field")));
    } else if PROMPT_MARK.is_match(&stripped) {
        out.push(meta("media.prompt-in-file").hit(name, 0));
    }
    if seen.c2pa || stripped.windows(6).any(|w| w == b"c2pa.a" || w == b"c2pa.c" || w == b"urn:c2") {
        out.push(meta("media.c2pa").hit(name, 0));
    }
    if AI_SOURCE.is_match(&stripped) {
        out.push(meta("media.ai-label").hit(name, 0));
    }
    if let Some(m) = AI_TOOL.find(&stripped) {
        let tool = String::from_utf8_lossy(m.as_bytes()).into_owned();
        out.push(meta("media.ai-tool").hit(name, 0).more(tool));
    }
    out
}

fn image_hits(path: &Path, name: &str, served: bool) -> Vec<Hit> {
    let seen = image(path);
    let mut out = origin_hits(name, &seen);
    if !served {
        return out;
    }
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let low = name.to_lowercase();
    let icon = low.contains("favicon") || low.contains("apple-touch") || low.contains("og-image");
    if size > BIG_IMAGE && !icon {
        let hit = meta("speed.big-image").hit(name, 0).more(format!("{} KB", size / 1000));
        out.push(if size > HUGE_IMAGE { hit.sev(Sev::Medium) } else { hit });
    }
    if seen.width > WIDE {
        out.push(meta("speed.huge-image").hit(name, 0).more(format!("{}x{} px", seen.width, seen.height)));
    }
    out
}

fn children(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 8 <= data.len() {
        let size = u64::from(be32(data, i));
        let kind = [data[i + 4], data[i + 5], data[i + 6], data[i + 7]];
        let (head, size) = match size {
            1 if i + 16 <= data.len() => (16usize, u64::from(be32(data, i + 8)) << 32 | u64::from(be32(data, i + 12))),
            0 => (8, (data.len() - i) as u64),
            n => (8, n),
        };
        let end = i as u64 + size;
        if size < head as u64 || end > data.len() as u64 {
            break;
        }
        out.push((kind, &data[i + head..end as usize]));
        i = end as usize;
    }
    out
}

#[derive(Default, Debug)]
struct Track {
    handler: [u8; 4],
    width: u32,
    height: u32,
    timescale: u32,
    duration: u64,
    samples: u64,
}

fn time_fields(body: &[u8]) -> (u32, u64) {
    if body.first() == Some(&1) {
        (be32(body, 20), u64::from(be32(body, 24)) << 32 | u64::from(be32(body, 28)))
    } else {
        (be32(body, 12), u64::from(be32(body, 16)))
    }
}

fn track(data: &[u8]) -> Track {
    let mut t = Track::default();
    let mut stack = vec![data];
    while let Some(d) = stack.pop() {
        for (kind, body) in children(d) {
            match &kind {
                b"mdia" | b"minf" | b"stbl" => stack.push(body),
                b"tkhd" => {
                    let at = if body.first() == Some(&1) { 88 } else { 76 };
                    (t.width, t.height) = (be32(body, at) >> 16, be32(body, at + 4) >> 16);
                }
                b"mdhd" => (t.timescale, t.duration) = time_fields(body),
                b"hdlr" => t.handler = [body[8], body[9], body[10], body[11]],
                b"stts" => {
                    let n = be32(body, 4) as usize;
                    t.samples = (0..n.min(100_000)).map(|e| u64::from(be32(body, 8 + e * 8))).sum();
                }
                b"stsd" if t.width == 0 => (t.width, t.height) = (be16(body, 40), be16(body, 42)),
                _ => {}
            }
        }
    }
    t
}

#[derive(Default, Debug)]
struct Movie {
    seconds: f64,
    tracks: Vec<Track>,
    meta: Vec<u8>,
}

fn read_box(file: &mut File, at: u64, len: u64, limit: u64) -> Option<Vec<u8>> {
    if len > limit {
        return None;
    }
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut data = vec![0u8; len as usize];
    file.read_exact(&mut data).ok()?;
    Some(data)
}

fn movie(path: &Path) -> Option<Movie> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let mut m = Movie::default();
    let mut at = 0u64;
    for _ in 0..64 {
        if at + 8 > size {
            break;
        }
        let head = read_box(&mut file, at, 16.min(size - at), 16)?;
        let mut len = u64::from(be32(&head, 0));
        let kind = [head[4], head[5], head[6], head[7]];
        let mut skip = 8;
        if len == 1 {
            len = u64::from(be32(&head, 8)) << 32 | u64::from(be32(&head, 12));
            skip = 16;
        } else if len == 0 {
            len = size - at;
        }
        if len < skip {
            break;
        }
        match &kind {
            b"moov" => {
                let body = read_box(&mut file, at + skip, len - skip, MOOV)?;
                for (k, child) in children(&body) {
                    match &k {
                        b"mvhd" => {
                            let (scale, dur) = time_fields(child);
                            m.seconds = if scale > 0 { dur as f64 / f64::from(scale) } else { 0.0 };
                        }
                        b"trak" => m.tracks.push(track(child)),
                        b"udta" | b"meta" | b"uuid" => m.meta.extend_from_slice(child),
                        _ => {}
                    }
                }
            }
            b"uuid" | b"udta" | b"meta" => {
                if let Some(body) = read_box(&mut file, at + skip, len - skip, SIDE_BOX) {
                    m.meta.extend_from_slice(&body);
                }
            }
            _ => {}
        }
        at += len;
    }
    Some(m)
}

fn video_hits(path: &Path, name: &str, served: bool) -> Vec<Hit> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut out = Vec::new();
    if served && size > BIG_VIDEO {
        out.push(meta("speed.big-video").hit(name, 0).more(format!("{} MB", size / 1_000_000)));
    }
    let low = name.to_lowercase();
    if !(low.ends_with(".mp4") || low.ends_with(".mov") || low.ends_with(".m4v")) {
        return out;
    }
    let Some(m) = movie(path) else { return out };
    let seen = Seen { meta: m.meta.clone(), ..Seen::default() };
    out.extend(origin_hits(name, &seen));
    let Some(v) = m.tracks.iter().find(|t| &t.handler == b"vide") else { return out };
    let audio = m.tracks.iter().any(|t| &t.handler == b"soun");
    let short = v.width.min(v.height);
    let seconds =
        if v.timescale > 0 && v.duration > 0 { v.duration as f64 / f64::from(v.timescale) } else { m.seconds };
    if short > 0 && (short < 480 || (!served && short < 720)) {
        let hit = meta("media.low-res-video").hit(name, 0).more(format!("{}x{}", v.width, v.height));
        out.push(if served { hit.sev(Sev::Low) } else { hit });
    }
    if seconds > 0.5 && v.samples > 1 {
        let fps = v.samples as f64 / seconds;
        if fps < 23.5 {
            out.push(meta("media.low-fps").hit(name, 0).more(format!("{fps:.0} fps")));
        }
    }
    if !served && !audio && seconds > 1.0 {
        out.push(meta("media.no-audio").hit(name, 0));
    }
    if !served && short >= 1080 && seconds > 1.0 {
        let mbps = size as f64 * 8.0 / seconds / 1_000_000.0;
        if mbps < 1.5 {
            out.push(meta("media.low-bitrate").hit(name, 0).more(format!("{mbps:.1} Mbps")));
        }
    }
    if !audio && [5.0, 8.0, 10.0].iter().any(|s| (seconds - s).abs() < 0.12) {
        out.push(meta("media.ai-clip-shape").hit(name, 0).more(format!("{seconds:.1} s")));
    }
    out
}

pub fn check(path: &Path, name: &str, kind: Kind, served: bool) -> Vec<Hit> {
    match kind {
        Kind::Image => image_hits(path, name, served),
        Kind::Video => video_hits(path, name, served),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(data);
        out.extend([0u8; 4]);
        out
    }

    fn mp4_box(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    }

    fn write(name: &str, data: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("slop-visual-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, data).unwrap();
        path
    }

    #[test]
    fn a_png_with_a_prompt_and_a_wide_canvas_is_reported() {
        let mut ihdr = 4000u32.to_be_bytes().to_vec();
        ihdr.extend(3000u32.to_be_bytes());
        ihdr.extend([8, 6, 0, 0, 0]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(chunk(b"IHDR", &ihdr));
        png.extend(chunk(b"tEXt", b"parameters\0a castle, Steps: 20, Sampler: Euler a"));
        png.extend(chunk(b"tEXt", b"Software\0NovelAI"));
        png.extend(vec![0u8; 600_000]);
        let path = write("hero.png", &png);
        let hits = check(&path, "public/hero.png", Kind::Image, true);
        let ids: Vec<&str> = hits.iter().map(|h| h.rule.as_str()).collect();
        for want in ["media.prompt-in-file", "media.ai-tool", "speed.big-image", "speed.huge-image"] {
            assert!(ids.contains(&want), "missing {want} in {ids:?}");
        }
        let quiet = check(&path, "docs/hero.png", Kind::Image, false);
        assert!(quiet.iter().all(|h| !h.rule.starts_with("speed.")));
    }

    #[test]
    fn a_silent_low_res_eight_second_clip_is_reported() {
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(480u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(854u32 << 16).to_be_bytes());
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mdhd[16..20].copy_from_slice(&8000u32.to_be_bytes());
        let mut hdlr = vec![0u8; 24];
        hdlr[8..12].copy_from_slice(b"vide");
        let mut stts = vec![0u8; 16];
        stts[4..8].copy_from_slice(&1u32.to_be_bytes());
        stts[8..12].copy_from_slice(&120u32.to_be_bytes());
        let stbl = mp4_box(b"stbl", &mp4_box(b"stts", &stts));
        let minf = mp4_box(b"minf", &stbl);
        let mut mdia_body = mp4_box(b"mdhd", &mdhd);
        mdia_body.extend(mp4_box(b"hdlr", &hdlr));
        mdia_body.extend(minf);
        let mut trak_body = mp4_box(b"tkhd", &tkhd);
        trak_body.extend(mp4_box(b"mdia", &mdia_body));
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&8000u32.to_be_bytes());
        let mut moov_body = mp4_box(b"mvhd", &mvhd);
        moov_body.extend(mp4_box(b"trak", &trak_body));
        let tool = mp4_box(b"\xa9too", &mp4_box(b"data", b"\0\0\0\x01\0\0\0\0Kling AI 2.1"));
        moov_body.extend(mp4_box(b"udta", &mp4_box(b"meta", &[&[0u8; 4][..], &mp4_box(b"ilst", &tool)].concat())));
        let mut file = mp4_box(b"ftyp", b"isom\0\0\0\0isom");
        file.extend(mp4_box(b"moov", &moov_body));
        file.extend(mp4_box(b"mdat", &[0u8; 64]));
        let path = write("clip.mp4", &file);
        let hits = check(&path, "clip.mp4", Kind::Video, false);
        let ids: Vec<&str> = hits.iter().map(|h| h.rule.as_str()).collect();
        for want in ["media.low-res-video", "media.low-fps", "media.no-audio", "media.ai-clip-shape", "media.ai-tool"] {
            assert!(ids.contains(&want), "missing {want} in {ids:?}");
        }
        assert!(hits.iter().any(|h| h.why.contains("15 fps")), "{hits:?}");
    }
}
