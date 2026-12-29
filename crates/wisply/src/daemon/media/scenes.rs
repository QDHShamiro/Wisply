//! Which pictures of a video are shown: its scenes, the ones at asked times, or one motion slowly.

use std::collections::HashSet;
use std::thread;
use std::time::Duration;

use image::{RgbImage, imageops};
use wisply_core::Fail;

use super::super::game;
use super::beats::{self, Beats};
use super::listen::{self, Heard};
use super::look::{self, Look};
use super::scan::{self, Board, Cut, Tile, Video, spread};
use super::tools::{self, clock, fine_clock};
use super::watch::Kind;

/// Up to this length all of a video or a part is looked at, eight pictures a second.
pub const SHORT_S: f64 = 180.0;
const RATE: f64 = 8.0;
/// A tile on the sheet costs 66 tokens in this size, on its side as well.
const TILE: (u32, u32) = (308, 168);
const TILE_TOKENS: u32 = 66;
/// More than eight phone pictures get narrower.
const SLIM: (usize, u32) = (8, 45);
/// A picture for reading is taken in this size and shown as large as the sheet allows.
const READ: (u32, u32) = (1344, 756);
const ONE_TOKENS: u32 = 756;
const FEW: (usize, u32) = (4, 180);
/// So many pictures of one area are large enough to read.
const AREAS: usize = 4;
/// At most so many single spots are shown slowly in one call.
const SPOTS: usize = 6;
const CLIP: usize = 6;
const PART: usize = 9;
const MIDDLE_S: f64 = 600.0;
const LONG: usize = 12;
/// Of the pictures for a question so many at most show where it is spoken of.
const SPOKEN: usize = 3;
/// Two times this close show the same picture.
const APART_S: f64 = 2.0;
/// Without preview images so many frames are taken for one that is shown.
const CHOICE: usize = 4;
const SLOW: usize = 12;
const SLOW_LEAST: usize = 4;
const SLOW_MOST: usize = 24;
const SLOW_BEFORE_S: f64 = 0.4;
const SLOW_S: f64 = 1.2;
const SLOW_RATE_MAX: f64 = 60.0;
const BUSY_S: f64 = 1.2;
const BUSY: usize = 3;
const BEAT_CUTS: usize = 3;
const LIVE_S: u64 = 45;
const LIVE_WAIT: Duration = Duration::from_secs(120);
const FRAME_WAIT: Duration = Duration::from_secs(90);
#[cfg(windows)]
const READERS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    /// The scenes of the video, or of a part.
    Scenes,
    /// The same from the small preview images of the site.
    Previews,
    /// The frames at the asked times.
    At,
    Slow,
    Live,
}

pub struct Seen {
    pub tiles: Vec<Tile>,
    pub stamps: Vec<String>,
    /// How much the sheet may cost.
    pub tokens: u32,
    /// Large enough to read the text on them.
    pub readable: bool,
    pub how: How,
    /// The last picture shows the whole way of what moves.
    pub trail: bool,
    /// Where it moves fastest.
    pub busy: Vec<f64>,
    /// What the music and the cuts do, in one line.
    pub beat: Option<String>,
    /// Why these are not the frames that were asked for.
    pub note: Option<String>,
}

fn tall(tiles: &[Tile]) -> bool {
    tiles.first().is_some_and(|(_, t)| t.height() > t.width())
}

fn tokens_for(tiles: &[Tile]) -> u32 {
    let each = if tall(tiles) && tiles.len() > SLIM.0 { SLIM.1 } else { TILE_TOKENS };
    tiles.len() as u32 * each
}

/// The pictures without the black bars that all of them have.
pub fn trimmed(tiles: Vec<Tile>) -> Vec<Tile> {
    let Some((x, y, w, h)) = look::inside_bars(&tiles.iter().map(|(_, t)| t).collect::<Vec<_>>()) else {
        return tiles;
    };
    tiles.into_iter().map(|(at, t)| (at, imageops::crop_imm(&t, x, y, w, h).to_image())).collect()
}

impl Seen {
    fn of(tiles: Vec<Tile>, how: How) -> Seen {
        // the asked frames stay whole: a part of them is named after what is seen there
        let tiles = if how == How::At { tiles } else { trimmed(tiles) };
        Seen {
            stamps: tiles.iter().map(|(t, _)| clock(*t)).collect(),
            tokens: tokens_for(&tiles),
            tiles,
            readable: false,
            how,
            trail: false,
            busy: Vec::new(),
            beat: None,
            note: None,
        }
    }
}

/// The pictures for a call, of all between `lo` and `hi`. `parts` are spots a question is spoken of at: some of the
/// pictures show them.
pub fn pictures(v: &Video, lo: f64, hi: Option<f64>, parts: &[(f64, f64)]) -> Result<Seen, Fail> {
    if v.job.slow || v.job.fps.is_some() {
        return slow(v, lo, hi);
    }
    if !v.job.at.is_empty() {
        return large(v);
    }
    let Some(end) = hi.or(v.meta["duration"].as_f64()).filter(|e| *e > lo) else {
        return Err(Fail::hint("the video has no known length (a live stream?)", "wisply watch <url> --at 0:10,0:20"));
    };
    // what answers a question is often seen where nobody talks about it, so it gets all of the video
    let asked = v.job.question.is_some();
    let zoomed = v.job.lo.is_some() || v.job.hi.is_some();
    let count = v.job.count.unwrap_or(match end - lo {
        _ if v.job.region.is_some() => AREAS,
        span if asked && span > SHORT_S => LONG,
        _ if asked || zoomed => PART,
        span if span <= SHORT_S => CLIP,
        span if span <= MIDDLE_S => PART,
        _ => LONG,
    });
    let board = Board::of(v.meta).filter(|_| v.job.region.is_none());
    // next to a game the small pictures have to do, they need no video to be read
    let light = board.is_some() && !zoomed && !v.job.text && !game::playing().is_empty();
    if end - lo > SHORT_S || light {
        return wide(v, board.as_ref(), (lo, end), parts, count);
    }
    match dense(v, (lo, end), parts, count) {
        Err(why) if board.is_some() => {
            let mut seen = wide(v, board.as_ref(), (lo, end), parts, count).map_err(|_| why.clone())?;
            seen.note.get_or_insert(format!("small preview images instead of the real frames: {}", why.msg));
            Ok(seen)
        }
        other => other,
    }
}

/// The times of `count` pictures of `all`. Up to `SPOKEN` of them show what is new among the spoken spots, `near`.
fn choose(all: &[Look], near: &[Look], cuts: &[f64], count: usize) -> Vec<f64> {
    let times = |looks: &[Look], n: usize| -> Vec<f64> {
        if n == 0 { Vec::new() } else { look::scenes(looks, cuts, n).into_iter().map(|i| looks[i].at).collect() }
    };
    let spoken = times(near, SPOKEN.min(count / 3));
    let mut out = times(all, count - spoken.len());
    for at in spoken {
        if out.iter().all(|t| (t - at).abs() >= APART_S) {
            out.push(at);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

fn within(at: f64, parts: &[(f64, f64)]) -> bool {
    parts.iter().any(|(lo, hi)| at >= *lo && at <= *hi)
}

/// A clip or a part: everything is looked at once, and the pictures are taken from that.
fn dense(v: &Video, (lo, end): (f64, f64), parts: &[(f64, f64)], count: usize) -> Result<Seen, Fail> {
    let cut = Cut { area: v.job.region, ..Cut::plain(TILE.0, TILE.1) };
    let sharp = v.job.text || cut.area.is_some();
    let musical = v.job.question.is_none() && !sharp;
    let (strip, beats) = thread::scope(|s| {
        let beats = musical.then(|| s.spawn(|| beats_of(v, lo, end - lo)));
        let strip = scan::strip(v, "small", (lo, end - lo), RATE, &cut);
        (strip, beats.and_then(|b| b.join().ok().flatten()))
    });
    let strip = strip?;
    let looks = strip.looks();
    let cuts = look::cuts(&looks);
    let busy = look::busy(&looks, &cuts, BUSY_S, BUSY);
    let upright = strip.tile(0).is_some_and(|(_, t)| t.height() > t.width());
    // a phone clip is told in its cuts
    let count = if upright && v.job.count.is_none() { (cuts.len() + 1).clamp(count.min(LONG), LONG) } else { count };
    let near: Vec<Look> = looks.iter().filter(|l| within(l.at, parts)).cloned().collect();
    let times = choose(&looks, &near, &cuts, count);
    let small = |times: &[f64]| times.iter().filter_map(|at| strip.tile(strip.near(*at))).collect::<Vec<Tile>>();
    let mut seen =
        if sharp { readable(v, &times, How::Scenes, || small(&times))? } else { Seen::of(small(&times), How::Scenes) };
    if seen.tiles.is_empty() {
        return Err(Fail::new("no picture could be read from the video"));
    }
    seen.beat = beats.and_then(|b| told(b, &cuts, lo));
    seen.busy = busy;
    Ok(seen)
}

fn beats_of(v: &Video, lo: f64, span: f64) -> Option<Beats> {
    let sound = scan::sound(v)?;
    beats::read(v.home, &sound.src, sound.heads.as_deref(), lo, span)
}

/// Loud spots without a beat are only somebody talking, and one or two cuts are seen on the pictures.
fn told(mut beats: Beats, cuts: &[f64], lo: f64) -> Option<String> {
    if beats.beat.is_none() {
        beats.loud.clear();
        if cuts.len() < BEAT_CUTS {
            return None;
        }
    }
    beats::line(&beats, cuts, lo)
}

/// The same scenes large enough to read, or what `small` has when they cannot be had.
fn readable(v: &Video, times: &[f64], how: How, small: impl FnOnce() -> Vec<Tile>) -> Result<Seen, Fail> {
    let cut = Cut { area: v.job.region, ..Cut::plain(READ.0, READ.1) };
    match scan::grab(v, "sharp", times, &cut) {
        Ok(tiles) => {
            let mut seen = Seen { readable: true, ..Seen::of(tiles, how) };
            if how == How::At || cut.area.is_some() {
                seen.tokens = match seen.tiles.len() {
                    1 => ONE_TOKENS,
                    n if n <= FEW.0 => n as u32 * FEW.1,
                    _ => seen.tokens,
                };
            }
            Ok(seen)
        }
        Err(why) => {
            let tiles = small();
            if tiles.is_empty() {
                return Err(why);
            }
            let note = Some(format!("small preview images instead of the real frames: {}", why.msg));
            Ok(Seen { note, ..Seen::of(tiles, How::Previews) })
        }
    }
}

/// A long video: the preview images of the site show where something changes, else frames spread over it.
fn wide(
    v: &Video,
    board: Option<&Board>,
    (lo, end): (f64, f64),
    parts: &[(f64, f64)],
    count: usize,
) -> Result<Seen, Fail> {
    if let Some(board) = board {
        let looks = board.looks(&[(lo, end)], v.dir);
        let near = if parts.is_empty() { Vec::new() } else { board.looks(parts, v.dir) };
        let times = choose(&looks, &near, &[], count);
        let small = || board.tiles(&times, v.dir);
        if v.job.text && !times.is_empty() {
            return readable(v, &times, How::Scenes, small);
        }
        let tiles = small();
        if !tiles.is_empty() {
            return Ok(Seen::of(tiles, How::Previews));
        }
    }
    let mut times = spread(lo, end, count * CHOICE);
    let each = (SPOKEN * CHOICE).div_ceil(parts.len().max(1));
    times.extend(parts.iter().flat_map(|(lo, hi)| spread(*lo, *hi, each)));
    times.sort_by(f64::total_cmp);
    let cut = Cut { area: v.job.region, ..Cut::plain(TILE.0, TILE.1) };
    let tiles = scan::grab(v, "small", &times, &cut)?;
    let looks: Vec<Look> = tiles.iter().map(|(at, img)| Look::of(*at, img)).collect();
    let near: Vec<Look> = looks.iter().filter(|l| within(l.at, parts)).cloned().collect();
    let chosen = choose(&looks, &near, &[], count);
    let tiles: Vec<Tile> = tiles.into_iter().filter(|(at, _)| chosen.contains(at)).collect();
    if v.job.text || cut.area.is_some() {
        let times: Vec<f64> = tiles.iter().map(|t| t.0).collect();
        return readable(v, &times, How::Scenes, || tiles);
    }
    Ok(Seen::of(tiles, How::Scenes))
}

/// The frames at the asked times, as large as their number allows.
fn large(v: &Video) -> Result<Seen, Fail> {
    let at = &v.job.at;
    let mut seen = readable(v, at, How::At, || Board::of(v.meta).map_or(Vec::new(), |b| b.tiles(at, v.dir)))?;
    if at.iter().any(|t| t.fract() > 0.0) {
        seen.stamps = seen.tiles.iter().map(|(t, _)| fine_clock(*t)).collect();
    }
    Ok(seen)
}

/// One motion picture by picture, and its whole way in the last one when the camera stands still.
fn slow(v: &Video, lo: f64, hi: Option<f64>) -> Result<Seen, Fail> {
    // without an end a motion is meant, with a rate all of it
    let end = hi.filter(|_| v.job.hi.is_some() || v.job.fps.is_some());
    let spots: Vec<(f64, f64)> = if v.job.at.is_empty() {
        vec![(lo, end.map_or(SLOW_S, |hi| (hi - lo).max(0.1)))]
    } else {
        v.job.at.iter().take(SPOTS).map(|at| ((at - SLOW_BEFORE_S).max(0.0), SLOW_S)).collect()
    };
    let mut notes: Vec<String> = Vec::new();
    if v.job.at.len() > SPOTS {
        notes.push(format!("only the first {SPOTS} times"));
    }
    let each = (v.job.count.unwrap_or(SLOW) / spots.len()).max(SLOW_LEAST);
    let cut = Cut { area: v.job.region, ..Cut::plain(TILE.0, TILE.1) };
    let which = if cut.area.is_some() { "sharp" } else { "small" };
    let mut tiles: Vec<Tile> = Vec::new();
    for (from, span) in &spots {
        let rate = v.job.fps.unwrap_or(each as f64 / span).min(SLOW_RATE_MAX);
        let many = if v.job.fps.is_some() { ((rate * span).round() as usize).clamp(1, SLOW_MOST) } else { each };
        if rate * span > SLOW_MOST as f64 + 1.0 {
            notes.push(format!("{SLOW_MOST} frames at most, so only up to {}", fine_clock(from + many as f64 / rate)));
        }
        let strip = scan::strip(v, which, (*from, many as f64 / rate), rate, &cut)?;
        tiles.extend((0..strip.len().min(many)).filter_map(|i| strip.tile(i)));
    }
    let one = spots.len() == 1;
    let way = if one { look::trail(&tiles.iter().map(|(_, t)| t).collect::<Vec<&RgbImage>>()) } else { None };
    let mut stamps: Vec<String> = tiles.iter().map(|(t, _)| fine_clock(*t)).collect();
    let trail = way.is_some();
    if let Some(way) = way {
        let looks: Vec<Look> = tiles.iter().map(|(at, t)| Look::of(*at, t)).collect();
        if let Some(i) = look::least_new(&looks) {
            tiles.remove(i);
            stamps.remove(i);
        }
        let last = tiles.last().map_or(lo, |t| t.0);
        tiles.push((last, way));
        stamps.push(String::new());
    }
    let note = (!notes.is_empty()).then(|| notes.join(", "));
    Ok(Seen { stamps, trail, note, ..Seen::of(tiles, How::Slow) })
}

/// A live stream has no past to look at: one frame of now and the next seconds of its sound.
pub fn live(v: &Video) -> Result<(Seen, Result<Heard, Fail>), Fail> {
    let Kind::Url(url) = &v.job.kind else { return Err(Fail::new("a live stream needs a link")) };
    let args = ["-g", "-f", "best[height<=720]/best", "--no-playlist", "--no-warnings"].map(String::from);
    let ran = tools::run_on(v.home, v.dir, url, &args, LIVE_WAIT)?;
    let from = ran
        .out
        .lines()
        .find(|l| l.starts_with("http"))
        .map(String::from)
        .ok_or_else(|| Fail::new(format!("no stream address for the live stream: {}", ran.why())))?;
    let ffmpeg = tools::need_ffmpeg(v.home)?;
    let call = |before: &[&str], after: &[&str], limit: Duration| {
        let input = ["-i", &from];
        let all = ["-y", "-loglevel", "error", "-nostdin"].iter().chain(before).chain(&input).chain(after);
        tools::run(&ffmpeg, &all.map(|a| a.to_string()).collect::<Vec<_>>(), limit)
    };
    let (shot, audio) = (v.dir.join("live.jpg"), v.dir.join("live.ogg"));
    let (shot_to, audio_to) = (shot.display().to_string(), audio.display().to_string());
    call(&[], &["-frames:v", "1", "-q:v", "3", &shot_to], FRAME_WAIT)?;
    let img = image::open(&shot).map_err(|e| Fail::new(format!("no picture from the live stream ({e})")))?;
    let seen = Seen { readable: true, tokens: ONE_TOKENS, ..Seen::of(vec![(0.0, img.to_rgb8())], How::Live) };
    if v.job.frames {
        return Ok((seen, Err(Fail::new("not asked for"))));
    }
    let long = LIVE_S.to_string();
    let voice = ["-t", &long, "-vn", "-ac", "1", "-ar", "16000", "-c:a", "libopus", "-b:a", "24k"];
    call(&[], &[&voice[..], &[&audio_to]].concat(), Duration::from_secs(LIVE_S + 90))?;
    Ok((seen, listen::transcribe(v.home, &audio, v.job.lang.as_deref(), v.job.local_audio)))
}

/// True when a line of screen text says something that no line before it has said. `lean` compares word by word, so
/// that captions burned into the picture do not come once for each frame.
#[cfg_attr(not(windows), allow(dead_code))]
fn says_more(line: &str, seen: &mut HashSet<String>, lean: bool) -> bool {
    let line = line.to_lowercase();
    if line.chars().filter(|c| c.is_alphanumeric()).count() < 3 {
        return false;
    }
    if !lean {
        return seen.insert(line.chars().filter(|c| c.is_alphanumeric()).collect());
    }
    let words = line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    // every word is noted, not only the first new one
    words.filter(|w| seen.insert(w.to_string())).count() > 0
}

#[cfg(windows)]
pub fn read_text(tiles: &[Tile], lean: bool) -> Vec<String> {
    let mut read: Vec<Option<Vec<String>>> = Vec::with_capacity(tiles.len());
    for chunk in tiles.chunks(READERS) {
        thread::scope(|s| {
            let jobs: Vec<_> =
                chunk.iter().map(|(_, img)| s.spawn(move || super::super::desk::ocr_lines(img).ok())).collect();
            read.extend(jobs.into_iter().map(|j| j.join().ok().flatten()));
        });
    }
    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for ((at, _), lines) in tiles.iter().zip(read) {
        let Some(lines) = lines else { break };
        let new: Vec<String> = lines
            .into_iter()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| says_more(line, &mut seen, lean))
            .collect();
        if !new.is_empty() {
            rows.push(format!("{} {}", clock(*at), new.join(" | ")));
        }
    }
    rows
}

#[cfg(not(windows))]
pub fn read_text(_: &[Tile], _: bool) -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::json;

    use super::super::watch::Job;
    use super::*;

    #[test]
    fn screen_text_comes_once() {
        let kept = |lean: bool| {
            let mut seen = HashSet::new();
            let lines = [
                "Stone Sword 5 coins",
                "stone sword",
                "Sword: Stone",
                "Stone Sword 7 coins",
                "ok",
                "Stone Sword 5 coins",
            ];
            lines.into_iter().filter(|l| says_more(l, &mut seen, lean)).collect::<Vec<_>>()
        };
        assert_eq!(kept(true), vec!["Stone Sword 5 coins", "Stone Sword 7 coins"]);
        assert_eq!(kept(false), vec!["Stone Sword 5 coins", "stone sword", "Sword: Stone", "Stone Sword 7 coins"]);
    }

    #[test]
    fn a_sheet_costs_what_its_pictures_are_worth() {
        let tiles = |n: usize, w: u32, h: u32| vec![(0.0, RgbImage::new(w, h)); n];
        assert_eq!(tokens_for(&tiles(6, 308, 173)), 396);
        assert_eq!(tokens_for(&tiles(12, 308, 173)), 792);
        assert_eq!(tokens_for(&tiles(8, 168, 299)), 528);
        assert_eq!(tokens_for(&tiles(12, 168, 299)), 540);
    }

    #[test]
    fn a_long_video_is_told_by_its_preview_images() {
        let dir = std::env::temp_dir().join(format!("wisply-wide-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for i in 0..2u8 {
            let img = RgbImage::from_fn(256, 72, |x, y| {
                let on = (x / if x < 128 { 8 } else { 16 } + y / (8 + u32::from(i) * 12)).is_multiple_of(2);
                image::Rgb([if on { 230 } else { 20 }; 3])
            });
            image::DynamicImage::ImageRgb8(img)
                .save_with_format(dir.join(format!("sb-{i}.jpg")), image::ImageFormat::Png)
                .unwrap();
        }
        let board = json!({"rows": 1, "cols": 2, "fps": 0.01, "frags": [["x:", 200.0], ["x:", 200.0]]});
        let (meta, job) =
            (json!({"board": board, "duration": 400.0}), Job::of(Kind::Url("https://a.de/v".into()), "k"));
        let v = Video { home: Path::new("no-home"), job: &job, meta: &meta, dir: &dir };
        let seen = pictures(&v, 0.0, None, &[]).ok().unwrap();
        assert!(seen.how == How::Previews && !seen.readable && seen.note.is_none());
        assert_eq!(seen.stamps, vec!["0:00", "1:40", "3:20", "5:00"]);
        let seen = pictures(&v, 0.0, None, &[(210.0, 390.0)]).ok().unwrap();
        assert_eq!(seen.stamps, vec!["0:00", "1:40", "3:20", "5:00"], "a spoken spot takes nothing away");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_question_gets_all_of_the_video_and_the_spoken_spots() {
        let look = |at: u32| {
            let img = RgbImage::from_fn(256, 144, |x, y| {
                image::Rgb([if (x / (4 + at % 23) + y / (3 + at / 7)).is_multiple_of(2) { 230 } else { 20 }; 3])
            });
            Look::of(f64::from(at), &img)
        };
        let all: Vec<Look> = (0..100).map(look).collect();
        let near: Vec<Look> = all.iter().filter(|l| within(l.at, &[(40.0, 49.0)])).cloned().collect();
        let got = choose(&all, &near, &[], 9);
        assert!(got.len() <= 9 && got.windows(2).all(|p| p[0] < p[1]), "{got:?}");
        assert!(got.iter().any(|t| (40.0..=49.0).contains(t)), "the spoken spot: {got:?}");
        assert!(got.iter().any(|t| *t < 30.0) && got.iter().any(|t| *t > 70.0), "the rest of the video: {got:?}");
        assert_eq!(choose(&all, &[], &[], 2).len(), 2);
    }

    #[test]
    fn talk_has_no_beat() {
        let beats = |beat| Beats { beat, loud: vec![1.0] };
        assert_eq!(told(beats(None), &[2.0], 0.0), None);
        assert!(!told(beats(None), &[2.0, 3.0, 4.0], 0.0).unwrap().contains("loud"));
        assert!(told(beats(Some((120.0, 0.5))), &[], 0.0).unwrap().contains("loud"));
    }
}
