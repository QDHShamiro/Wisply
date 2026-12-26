use std::collections::HashSet;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, Rgb, RgbImage};
use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail, Flag, out_file};

use super::super::ctx::Ctx;
use super::super::media::tools::{clock, seconds};
use super::super::{Daemon, config};
use super::url::local_file;
use super::{REF_RE, call, head, num, number, obj, text_of};

const SHOT_KINDS: &[&str] = &["png", "jpg", "jpeg", "webp"];
const SMALL_WIDTH: u32 = 768;
const JPEG_QUALITY: u8 = 70;
const PRINT: (u32, u32) = (48, 27);
const THUMB: (u32, u32) = (32, 18);
const STEP: u8 = 24;
const TOKEN_PX: u32 = 28;
pub const FINE: (u32, u32) = (128, 72);
const SHEET_W: u32 = 1008;
const SHEET_ROWS_MAX: u32 = 28;
const TILE_MIN: u32 = 5;
/// Claude reads a picture up to 1568 px and 1568 tokens as it is and makes a bigger one smaller.
const SHEET_ROWS_TALL: u32 = 56;
const SHEET_TOKENS: u32 = 1568;
/// So much a tile may be flatter than its picture before it gets a black edge instead.
const SQUEEZE: f64 = 0.035;
const SNAP_SLACK: u32 = 3;
const CAPTION_CHARS: usize = 140;
const GLYPH_SCALE: u32 = 2;
const GLYPH_ADVANCE: u32 = 6 * GLYPH_SCALE;
const GLYPHS: &[(char, [u8; 7])] = &[
    ('0', [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E]),
    ('1', [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E]),
    ('2', [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F]),
    ('3', [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E]),
    ('4', [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02]),
    ('5', [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E]),
    ('6', [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E]),
    ('7', [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08]),
    ('8', [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E]),
    ('9', [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C]),
    (':', [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00]),
    ('.', [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C]),
    ('-', [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00]),
    ('A', [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11]),
    ('B', [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E]),
    ('?', [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04]),
];

pub fn shot(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let out = out_path(ctx, c, SHOT_KINDS, "wisply shot --out C:/shots/page.png")?;
    let reference = c.pos.first().filter(|p| REF_RE.is_match(p)).cloned();
    let msg = call(d, ctx, "shot", obj(json!({"ref": reference, "marks": c.on("marks")})), 30.0)?;
    let img = crop(decode(text_of(&msg, "image"))?, &msg);
    let width = width(d, c, None)?;
    let key = format!("web-{}", reference.as_deref().unwrap_or("view"));
    let mut res = save_image(d, ctx, &img, &key, c.on("if-changed"), width, threshold(c)?, out)?;
    if c.on("marks") {
        res.push_str(&format!("\n{} orange labels = e-refs (label 12 -> wisply click e12)", num(msg.get("marks"))));
    }
    Ok(res)
}

pub fn save_picture(
    d: &Daemon,
    ctx: &mut Ctx,
    c: &Call,
    img: &DynamicImage,
    key: &str,
    hint: &str,
) -> Result<String, Fail> {
    let out = out_path(ctx, c, SHOT_KINDS, hint)?;
    save_image(d, ctx, img, key, c.on("if-changed"), width(d, c, None)?, threshold(c)?, out)
}

pub fn fine(img: &DynamicImage) -> Vec<u8> {
    luma(img, FINE, None)
}

fn snap(len: u32) -> u32 {
    if len > TOKEN_PX && len % TOKEN_PX <= SNAP_SLACK { len - len % TOKEN_PX } else { len }
}

pub fn fitted(img: &DynamicImage, width: u32) -> DynamicImage {
    let w = match (img.width() > width, width >= TOKEN_PX) {
        (true, true) => width / TOKEN_PX * TOKEN_PX,
        (true, false) => width,
        (false, _) => img.width(),
    };
    let h = (f64::from(img.height()) * f64::from(w) / f64::from(img.width().max(1))).round().max(1.0) as u32;
    let (w, h) = (snap(w), snap(h));
    if (w, h) == (img.width(), img.height()) {
        return img.clone();
    }
    img.resize_exact(w, h, FilterType::Lanczos3)
}

pub fn save_sheet(d: &Daemon, ctx: &mut Ctx, img: &DynamicImage, key: &str) -> Result<String, Fail> {
    save_image(d, ctx, img, key, false, width(d, &Call::default(), None)?, 0.0, None)
}

pub fn image_note(d: &Daemon, ctx: &mut Ctx, raw: &[u8]) -> Result<String, Fail> {
    let img = image::load_from_memory(raw)
        .map_err(|e| Fail::new(format!("not a readable image ({})", head(&e.to_string(), 80))))?;
    save_image(d, ctx, &img, "image", false, width(d, &Call::default(), None)?, 0.0, None)
}

pub fn out_path(ctx: &Ctx, c: &Call, kinds: &[&str], hint: &str) -> Result<Option<PathBuf>, Fail> {
    let raw = match c.flags.get("out") {
        None => return Ok(None),
        Some(Flag::On) => "",
        Some(Flag::Val(v)) => v.as_str(),
    };
    let path = local_file(ctx, raw);
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if raw.is_empty() || !kinds.contains(&ext.as_str()) {
        let list: Vec<String> = kinds.iter().map(|k| format!(".{k}")).collect();
        return Err(Fail::hint(format!("--out needs a file name ending in {}", list.join(", ")), hint));
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    Ok(Some(path))
}

fn decode(data: &str) -> Result<DynamicImage, Fail> {
    let data = if data.starts_with("data:") { data.split_once(',').map_or(data, |(_, b)| b) } else { data };
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|_| Fail::new("the browser sent no readable picture"))?;
    image::load_from_memory(&raw).map_err(|e| Fail::new(format!("the browser sent no readable picture ({e})")))
}

fn crop(img: DynamicImage, msg: &Map<String, Value>) -> DynamicImage {
    let vw = msg.get("vw").and_then(Value::as_f64).unwrap_or(0.0);
    let Some(Value::Object(area)) = msg.get("crop") else { return img };
    if vw <= 0.0 {
        return img;
    }
    let s = f64::from(img.width()) / vw;
    let at = |k: &str| area.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let x0 = (at("x") * s).max(0.0) as u32;
    let y0 = (at("y") * s).max(0.0) as u32;
    let x1 = ((at("x") + at("w")) * s).min(w) as u32;
    let y1 = ((at("y") + at("h")) * s).min(h) as u32;
    if x1 > x0 && y1 > y0 { img.crop_imm(x0, y0, x1 - x0, y1 - y0) } else { img }
}

fn width(d: &Daemon, c: &Call, small: Option<bool>) -> Result<u32, Fail> {
    if let Some(n) = number(c, "width")?.filter(|n| *n > 0) {
        return Ok(u32::try_from(n).unwrap_or(u32::MAX));
    }
    if small == Some(true) {
        return Ok(SMALL_WIDTH);
    }
    let cfg = config::load(&d.home);
    let n = cfg.get("shot_width").and_then(Value::as_i64).filter(|n| *n > 0).unwrap_or(config::SHOT_WIDTH);
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

fn threshold(c: &Call) -> Result<f64, Fail> {
    let raw = match c.flags.get("threshold") {
        None => return Ok(0.0),
        Some(Flag::On) => return Ok(2.0),
        Some(Flag::Val(v)) => v,
    };
    raw.trim_end_matches('%')
        .trim()
        .parse::<f64>()
        .map(|v| v.clamp(0.0, 100.0))
        .map_err(|_| Fail::hint("--threshold needs a percent of the picture", "wisply shot --threshold 2"))
}

fn luma(img: &DynamicImage, size: (u32, u32), step: Option<u8>) -> Vec<u8> {
    let small = imageops::resize(&img.to_luma8(), size.0, size.1, FilterType::Triangle);
    let raw = small.into_raw();
    match step {
        Some(step) => raw.into_iter().map(|v| v / step * step).collect(),
        None => raw,
    }
}

#[allow(clippy::too_many_arguments)]
fn save_image(
    d: &Daemon,
    ctx: &mut Ctx,
    img: &DynamicImage,
    key: &str,
    if_changed: bool,
    width: u32,
    threshold: f64,
    out: Option<PathBuf>,
) -> Result<String, Fail> {
    let img = fitted(img, width);
    let print = luma(&img, PRINT, Some(STEP));
    if (if_changed || threshold > 0.0)
        && let Some(old) = ctx.shots.get(key).filter(|old| old.len() == print.len())
    {
        let changed = old.iter().zip(&print).filter(|(a, b)| a != b).count();
        let moved = changed as f64 * 100.0 / print.len() as f64;
        if moved <= threshold {
            if changed == 0 {
                return Ok(format!("unchanged since the last shot of {key} (no new image)"));
            }
            return Ok(format!(
                "unchanged since the last shot of {key} ({moved:.1}% moved, under --threshold {threshold}; no new image)"
            ));
        }
    }
    ctx.shots.insert(key.to_string(), print);
    let path = out.unwrap_or_else(|| out_file(&d.home.join("out"), &format!("shot-{key}"), "jpg"));
    write_image(&img, &path).map_err(|e| Fail::new(format!("cannot save {} ({e})", path.display())))?;
    ctx.image = path.display().to_string();
    let (w, h) = (img.width(), img.height());
    let cost = w.div_ceil(TOKEN_PX) * h.div_ceil(TOKEN_PX);
    let shown = path.to_string_lossy().replace('\\', "/");
    Ok(format!("shot {shown} ({w}x{h}, ~{cost} image tokens; open it with the Read tool)"))
}

fn write_image(img: &DynamicImage, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let rgb = img.to_rgb8();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "jpg" || ext == "jpeg" {
        let file = fs::File::create(path).map_err(|e| e.to_string())?;
        let mut writer = BufWriter::new(file);
        return JpegEncoder::new_with_quality(&mut writer, JPEG_QUALITY).encode_image(&rgb).map_err(|e| e.to_string());
    }
    rgb.save(path).map_err(|e| e.to_string())
}

pub fn distinct(thumbs: &[Vec<u8>], n: usize) -> Vec<usize> {
    let gap =
        |a: usize, b: usize| thumbs[a].iter().zip(&thumbs[b]).map(|(x, y)| u32::from(x.abs_diff(*y))).sum::<u32>();
    let mut chosen = vec![0];
    while chosen.len() < n.min(thumbs.len()) {
        let mut best: Option<(u32, usize)> = None;
        for i in (0..thumbs.len()).filter(|i| !chosen.contains(i)) {
            let near = chosen.iter().map(|&j| gap(i, j)).min().unwrap_or(0);
            if best.is_none_or(|(b, _)| near > b) {
                best = Some((near, i));
            }
        }
        match best {
            Some((_, i)) => chosen.push(i),
            None => break,
        }
    }
    chosen.sort_unstable();
    chosen
}

fn only<T>(all: Vec<T>, keep: &[usize]) -> Vec<T> {
    all.into_iter().enumerate().filter(|(i, _)| keep.contains(i)).map(|(_, v)| v).collect()
}

fn fill(sheet: &mut RgbImage, x0: u32, y0: u32, x1: u32, y1: u32, color: Rgb<u8>) {
    for y in y0..y1.min(sheet.height()) {
        for x in x0..x1.min(sheet.width()) {
            sheet.put_pixel(x, y, color);
        }
    }
}

fn stamp(sheet: &mut RgbImage, x: u32, y: u32, text: &str) {
    for (k, ch) in text.chars().enumerate() {
        let Some((_, rows)) = GLYPHS.iter().find(|(g, _)| *g == ch) else { continue };
        let left = x + k as u32 * GLYPH_ADVANCE;
        for (r, bits) in rows.iter().enumerate() {
            for b in 0..5u32 {
                if bits & (0x10 >> b) != 0 {
                    let (px, py) = (left + b * GLYPH_SCALE, y + r as u32 * GLYPH_SCALE);
                    fill(sheet, px, py, px + GLYPH_SCALE, py + GLYPH_SCALE, Rgb([255, 255, 255]));
                }
            }
        }
    }
}

fn grid(n: u32, aspect: f64, width: u32) -> (u32, u32, u32) {
    let units = (width / TOKEN_PX).max(1);
    let mut best = None;
    for cols in 1..=n.min(6) {
        if cols > 1 && !units.is_multiple_of(cols) {
            continue;
        }
        let tw = units / cols * TOKEN_PX;
        let th = ((f64::from(tw) / aspect / f64::from(TOKEN_PX)).ceil() as u32).max(1) * TOKEN_PX;
        let rows = n.div_ceil(cols);
        let big = tw >= 3 * width / 10;
        let fits = rows * th <= SHEET_ROWS_MAX * TOKEN_PX;
        let waste = cols * rows - n;
        let score = (u32::from(!fits), u32::from(!big), waste, cols);
        if best.is_none_or(|(s, _, _, _)| score < s) {
            best = Some((score, cols, tw, th));
        }
    }
    match best {
        Some(((unfit, ..), cols, tw, th)) if unfit == 0 || aspect >= 1.0 => (cols, tw, th),
        _ => tall(n, aspect, units),
    }
}

/// The layout for pictures that are too tall for the usual one, as phone clips: the widest tiles whose rows still fit.
fn tall(n: u32, aspect: f64, units: u32) -> (u32, u32, u32) {
    let height = |tw: u32| ((f64::from(tw) / aspect).ceil() as u32).max(1);
    let fit = |cols: u32| {
        let most = SHEET_ROWS_MAX / n.div_ceil(cols).max(1);
        (((f64::from(most) * aspect) as u32).min(units / cols), cols)
    };
    let widest = (1..=n.clamp(1, 9)).map(fit).max_by_key(|(tw, cols)| (*tw, u32::MAX - cols));
    let (tw, cols) =
        widest.filter(|(tw, _)| *tw >= TILE_MIN).unwrap_or((TILE_MIN, (units / TILE_MIN).clamp(1, n.max(1))));
    (cols, tw * TOKEN_PX, height(tw) * TOKEN_PX)
}

pub fn sheet_in(tiles: &[DynamicImage], stamps: &[String], width: u32) -> RgbImage {
    let first = &tiles[0];
    let aspect = f64::from(first.width().max(1)) / f64::from(first.height().max(1));
    let width = (width / TOKEN_PX).max(1) * TOKEN_PX;
    let (cols, tw, th) = grid(tiles.len() as u32, aspect, width);
    tiled(tiles, stamps, (cols, tw, th))
}

/// A sheet for pictures that a model reads: the largest tiles that cost at most about `tokens` together.
pub fn sheet_for(tiles: &[DynamicImage], stamps: &[String], tokens: u32) -> RgbImage {
    let aspect = f64::from(tiles[0].width().max(1)) / f64::from(tiles[0].height().max(1));
    tiled(tiles, stamps, layout(tiles.len() as u32, aspect, tokens))
}

/// A sheet whose rows belong together, so that the number of columns is given. No tile gets larger than its picture.
pub fn sheet_rows(tiles: &[DynamicImage], stamps: &[String], cols: u32) -> RgbImage {
    let aspect = f64::from(tiles[0].width().max(1)) / f64::from(tiles[0].height().max(1));
    let w = (SHEET_W / TOKEN_PX / cols.max(1)).min(tiles[0].width().div_ceil(TOKEN_PX)).max(1);
    tiled(tiles, stamps, (cols, w * TOKEN_PX, lines_for(w, aspect) * TOKEN_PX))
}

/// How many token rows a tile of this width needs. A little is squeezed rather than paid for.
fn lines_for(w: u32, aspect: f64) -> u32 {
    let exact = f64::from(w) / aspect;
    let less = exact.floor().max(1.0);
    if exact - less <= SQUEEZE * exact { less as u32 } else { less as u32 + 1 }
}

/// How many tiles lie side by side, and the size of one.
fn layout(n: u32, aspect: f64, tokens: u32) -> (u32, u32, u32) {
    let units = SHEET_W / TOKEN_PX;
    let most = tokens.min(SHEET_TOKENS);
    let (mut top, mut best) = ((0, 0, 0), None);
    for cols in 1..=n.min(units / TILE_MIN) {
        for w in TILE_MIN..=units / cols {
            let (h, rows) = (lines_for(w, aspect), n.div_ceil(cols));
            // the empty places of the last row are paid for too
            if cols * rows * w * h > most || rows * h > SHEET_ROWS_TALL {
                break;
            }
            let score = (w, u32::MAX - (cols * rows - n), cols);
            if score > top {
                (top, best) = (score, Some((cols, w * TOKEN_PX, h * TOKEN_PX)));
            }
        }
    }
    best.unwrap_or_else(|| smallest(n, aspect))
}

/// The cheapest layout, for more pictures than their tokens can pay.
fn smallest(n: u32, aspect: f64) -> (u32, u32, u32) {
    let h = lines_for(TILE_MIN, aspect);
    let fits = (1..=n.min(SHEET_W / TOKEN_PX / TILE_MIN)).filter(|cols| n.div_ceil(*cols) * h <= SHEET_ROWS_TALL);
    let cols = fits.min_by_key(|cols| (cols * n.div_ceil(*cols), n - cols));
    cols.map_or_else(|| grid(n, aspect, SHEET_W), |cols| (cols, TILE_MIN * TOKEN_PX, h * TOKEN_PX))
}

fn tiled(tiles: &[DynamicImage], stamps: &[String], (cols, tw, th): (u32, u32, u32)) -> RgbImage {
    let rows = (tiles.len() as u32).div_ceil(cols);
    let mut sheet = RgbImage::new(cols * tw, rows * th);
    for (i, (tile, label)) in tiles.iter().zip(stamps).enumerate() {
        let (x, y) = (i as u32 % cols * tw, i as u32 / cols * th);
        let tall = f64::from(tile.height()) * f64::from(tw) / f64::from(tile.width().max(1));
        let (mut w, mut h) = (tw, tall.round().max(1.0) as u32);
        if h > th {
            // a little is squeezed, a picture of another shape keeps its own
            w = if tall * (1.0 - 2.0 * SQUEEZE) > f64::from(th) {
                (f64::from(tw * th) / tall).max(1.0) as u32
            } else {
                tw
            };
            h = th;
        }
        let small = imageops::resize(&tile.to_rgb8(), w, h, FilterType::CatmullRom);
        imageops::replace(&mut sheet, &small, i64::from(x), i64::from(y));
        let wide = (8 + GLYPH_ADVANCE * label.chars().count() as u32).min(tw);
        fill(&mut sheet, x, y, x + wide, y + (7 * GLYPH_SCALE + 4).min(h), Rgb([0, 0, 0]));
        stamp(&mut sheet, x + 4, y + 2, label);
    }
    sheet
}

pub fn frames(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let mut reference = c.pos.first().cloned().unwrap_or_default();
    let count = number(c, "count")?.unwrap_or(6).clamp(2, 12);
    let every = number(c, "every")?.unwrap_or(1500).clamp(200, 10_000);
    let (scenes, live) = (c.on("scenes"), c.on("live"));
    let range = seconds(c.val("from")).and_then(|lo| seconds(c.val("to")).map(|hi| (lo, hi)));
    let (lo, hi) = range
        .map_err(|()| Fail::hint("--from and --to take seconds or m:ss", "wisply frames e40 --from 1:30 --to 2:00"))?;
    let samples = if scenes { count * 4 } else { count };
    let timeout = 30 + if live { count * every / 1000 } else { samples * 8 };
    let args = obj(json!({"ref": reference, "count": count, "every": every, "live": live, "from": lo, "to": hi,
        "samples": samples}));
    let msg = call(d, ctx, "frames", args, timeout as f64)?;
    if let Some(found) = msg.get("ref").and_then(Value::as_str) {
        reference = found.to_string();
    }
    let mut frames: Vec<Map<String, Value>> = match msg.get("frames") {
        Some(Value::Array(list)) => list.iter().filter_map(|f| f.as_object().cloned()).collect(),
        _ => Vec::new(),
    };
    if frames.is_empty() {
        return Err(Fail::hint("no frames captured", format!("wisply shot {reference}")));
    }
    let mut tiles = frames.iter().map(|f| decode(text_of(f, "image"))).collect::<Result<Vec<_>, _>>()?;
    let moving = msg.get("live").and_then(Value::as_bool).unwrap_or(false);
    let mut thumbs: Vec<Vec<u8>> = tiles.iter().map(|t| luma(t, THUMB, None)).collect();
    if scenes && !moving {
        let keep = distinct(&thumbs, usize::try_from(count).unwrap_or(6));
        (tiles, frames, thumbs) = (only(tiles, &keep), only(frames, &keep), only(thumbs, &keep));
    }
    let stamps: Vec<String> = frames
        .iter()
        .map(|f| text_of(f, "media").split('/').next().unwrap_or("").split(' ').next().unwrap_or("").to_string())
        .map(|s| if s.is_empty() { "?".into() } else { s })
        .collect();
    let width = width(d, c, Some(c.on("small")))?;
    let res = save_image(
        d,
        ctx,
        &DynamicImage::ImageRgb8(sheet_in(&tiles, &stamps, width)),
        &format!("frames-{reference}"),
        false,
        width,
        0.0,
        None,
    )?;
    let looks: HashSet<Vec<u8>> = thumbs.iter().map(|t| t.iter().map(|v| v / STEP * STEP).collect()).collect();
    let same_stamp = stamps.iter().collect::<HashSet<_>>().len() == 1 && stamps[0].contains(':');
    let note = match (looks.len() == 1 || same_stamp, moving) {
        (false, _) => String::new(),
        (true, true) => format!(
            " | the video did not move (paused or not playing) -> try: click {reference} or press k, then frames again"
        ),
        (true, false) => {
            format!(" | all frames look the same (black or not decoding) -> try: wisply frames {reference} --live")
        }
    };
    let mode = if moving {
        format!("live, every {:.1} s{}", every as f64 / 1000.0, if live { "" } else { ", video not seekable" })
    } else {
        let duration = msg.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
        let span = format!("{}-{} of {}", clock(lo.unwrap_or(0.0)), clock(hi.unwrap_or(duration)), clock(duration));
        let lead = if scenes {
            format!("{} distinct scenes from {samples} samples, ", tiles.len())
        } else {
            "spread over ".into()
        };
        format!("{lead}{span}")
    };
    let mut lines = vec![
        res.replacen("shot ", "frames ", 1),
        format!("{} frames ({mode}) at {}{note}", tiles.len(), stamps.join(" ")),
    ];
    let caps: Vec<String> = stamps
        .iter()
        .zip(&frames)
        .filter(|(_, f)| !text_of(f, "cap").is_empty())
        .map(|(s, f)| format!("{s} {}", head(text_of(f, "cap"), CAPTION_CHARS)))
        .collect();
    if !caps.is_empty() {
        lines.push("captions:".into());
        lines.extend(caps);
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_scenes_read_like_2x() {
        assert_eq!(seconds(Some("1:02:03")), Ok(Some(3723.0)));
        assert_eq!(seconds(None), Ok(None));
        assert_eq!(clock(83.9), "1:23");
        let thumbs = vec![vec![0u8; 4], vec![1; 4], vec![200; 4], vec![90; 4], vec![201; 4]];
        assert_eq!(distinct(&thumbs, 3), vec![0, 3, 4]);
        assert_eq!(distinct(&thumbs, 9), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn sizes_follow_the_token_grid() {
        let wide = DynamicImage::ImageRgb8(RgbImage::new(1600, 900));
        let fit = fitted(&wide, 1024);
        assert_eq!(fit.width(), 1008);
        assert_eq!(fitted(&DynamicImage::ImageRgb8(RgbImage::new(960, 540)), 1024).width(), 960);
        let (cols, tw, th) = grid(12, 16.0 / 9.0, 1008);
        assert_eq!((cols, tw % TOKEN_PX, th % TOKEN_PX), (3, 0, 0));
        let (cols, _, _) = grid(12, 1.0, 1008);
        assert_eq!(cols, 4);
        assert_eq!(grid(1, 1.5, 1008).0, 1);
        let cost = |n: u32| {
            let (cols, tw, th) = grid(n, 9.0 / 16.0, 1008);
            assert!(cols * tw <= 1008 && tw >= TILE_MIN * TOKEN_PX, "{n}: {cols} x {tw}");
            cols * tw / TOKEN_PX * (n.div_ceil(cols) * th / TOKEN_PX)
        };
        for n in 1..=24 {
            assert!(cost(n) <= 1300, "{n} phone pictures cost {}", cost(n));
        }
        assert_eq!(cost(12), 792);
        assert_eq!(grid(2, 16.0 / 9.0, 756).1, 756, "wide pictures keep their width");
    }

    #[test]
    fn contact_sheets_have_stamped_tiles() {
        let tile = DynamicImage::ImageRgb8(RgbImage::from_pixel(800, 450, Rgb([90, 90, 90])));
        let tiles = vec![tile.clone(), tile.clone(), tile];
        let stamps = vec!["0:01".to_string(), "?".into(), "1:23".into()];
        let sheet = sheet_in(&tiles, &stamps, SHEET_W);
        assert_eq!(sheet.dimensions(), (1008, 196));
        assert_eq!(sheet.get_pixel(1, 1), &Rgb([0, 0, 0]));
        assert_eq!(sheet.get_pixel(200, 100), &Rgb([90, 90, 90]));
        let white =
            (0..30u32).flat_map(|x| (0..18u32).map(move |y| (x, y))).any(|(x, y)| sheet.get_pixel(x, y)[0] == 255);
        assert!(white);
    }
    #[test]
    fn a_sheet_for_a_model_keeps_to_its_tokens() {
        let cost = |(cols, tw, th): (u32, u32, u32), n: u32| cols * tw / TOKEN_PX * (n.div_ceil(cols) * th / TOKEN_PX);
        for aspect in [16.0 / 9.0, 4.0 / 3.0, 1.0, 9.0 / 16.0] {
            for n in 1..=24 {
                for most in [600, 1200, 1500] {
                    let one = layout(n, aspect, most);
                    let whole = one.1.is_multiple_of(TOKEN_PX) && one.2.is_multiple_of(TOKEN_PX);
                    assert!(whole && one.0 <= n, "{one:?}");
                    // more than 12 may need more than that even with the smallest tiles
                    let least = if n > 12 { (n + 2) * TILE_MIN * lines_for(TILE_MIN, aspect) } else { 0 };
                    assert!(cost(one, n) <= most.max(least), "{n} of {aspect:.2} cost {} of {most}", cost(one, n));
                }
            }
        }
        let (few, many) = (layout(6, 16.0 / 9.0, 600), layout(12, 16.0 / 9.0, 600));
        assert!(few.1 > many.1, "fewer pictures are larger: {few:?} {many:?}");
        assert!(layout(1, 16.0 / 9.0, 1500).1 >= 1008);
    }
}
