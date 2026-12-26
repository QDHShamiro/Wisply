//! Pictures out of a video: a steady strip of a part from one ffmpeg, single frames at given times, and the preview
//! sheets of the site.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use image::{DynamicImage, RgbImage, imageops};
use serde_json::Value;
use wisply_core::Fail;

use super::super::web::fine;
use super::listen;
use super::look::{Area, Look};
use super::page::{self, Source, TRY_PAGE};
use super::tools;
use super::watch::{Job, Kind};

const VIDEO_WAIT: Duration = Duration::from_secs(300);
const FRAME_WAIT: Duration = Duration::from_secs(90);
/// Frames straight from a stream; after that another way is tried.
const STREAM_WAIT: Duration = Duration::from_secs(45);
/// Its servers slow down a request without an end.
const SLOWED: &str = "googlevideo.com";
/// A stream of the quick page now and then gives nothing, and all of it when it is asked again.
const TRIES: usize = 2;
const DOWNLOAD_MAX_S: f64 = 1800.0;
const VIDEO_FORMAT: &str = "bv*[ext=mp4]/bv*/b";
/// For everything of the video at once, a clip is loaded no sharper than this.
const VIDEO_SORT: &str = "res:1080,vcodec:h264";
const GRABBERS: usize = 4;
const BATCH: usize = 6;
const LOADERS: usize = 8;
const READERS: usize = 4;
const FFMPEG_THREADS: &str = "2";
const JPEG_START: &[u8] = &[0xFF, 0xD8, 0xFF];
/// So many preview sheets are read for one overview, spread over the video.
const SHEETS: usize = 48;

pub type Tile = (f64, RgbImage);

/// A video with what its page said and the folder that keeps its pieces.
#[derive(Clone, Copy)]
pub struct Video<'a> {
    pub home: &'a Path,
    pub job: &'a Job,
    pub meta: &'a Value,
    pub dir: &'a Path,
}

/// How wide the pictures are, and which part of the video they show.
#[derive(Clone, Copy)]
pub struct Cut {
    pub wide: u32,
    pub tall: u32,
    pub area: Option<Area>,
}

impl Cut {
    pub fn plain(wide: u32, tall: u32) -> Cut {
        Cut { wide, tall, area: None }
    }

    fn filter(&self) -> String {
        let scale = format!("scale='min(iw,if(gt(iw,ih),{},{}))':-2:flags=area", self.wide, self.tall);
        self.area.map_or(String::new(), |a| format!("{},", a.filter())) + &scale
    }

    fn tag(&self) -> String {
        self.area.map_or(String::new(), |a| format!("{}-", a.tag())) + &self.wide.to_string()
    }
}

/// True for a video of the net whose streams only the downloader may read.
fn whole_only(meta: &Value) -> bool {
    meta["both"] == true || page::stream(meta, "small").is_none()
}

fn seconds(meta: &Value) -> f64 {
    meta["duration"].as_f64().unwrap_or(0.0)
}

/// Loads the video once; the pictures and the sound may ask for it at the same moment.
pub fn download(v: &Video) -> Result<PathBuf, Fail> {
    let Video { home, job, meta, dir } = *v;
    let url = match &job.kind {
        Kind::File(file) => return Ok(file.clone()),
        Kind::Url(url) => url,
    };
    let gate = fs::File::create(dir.join("load.lock"));
    let _ = gate.as_ref().map(fs::File::lock);
    if let Some(have) = listen::first_file(dir, "video.") {
        return Ok(have);
    }
    if seconds(meta) > DOWNLOAD_MAX_S {
        return Err(Fail::hint("the video is too long to load as a whole", TRY_PAGE));
    }
    let out = dir.join("video.%(ext)s").display().to_string();
    let mut args: Vec<String> =
        ["-f", VIDEO_FORMAT, "-S", VIDEO_SORT, "--no-playlist", "--quiet", "--no-warnings", "-o", out.as_str()]
            .map(String::from)
            .to_vec();
    if let Some(ff) = tools::ffmpeg(home) {
        args.extend(["--ffmpeg-location".into(), ff.display().to_string()]);
    }
    let ran = tools::run_on(home, dir, url, &args, VIDEO_WAIT)?;
    listen::first_file(dir, "video.").ok_or_else(|| Fail::new(format!("could not download the video: {}", ran.why())))
}

/// Hands a source of the video to `take` until one gives something: the file, the stream of the page, the one of the
/// page read in the usual way, and at last the whole video.
fn from_video<T>(v: &Video, which: &str, take: impl Fn(&Source) -> Option<T>) -> Result<T, Fail> {
    let Video { home, job, meta, dir } = *v;
    let of_file = |path: PathBuf| Source { src: path.display().to_string(), heads: None };
    let nothing = || Fail::hint("ffmpeg got no pictures from the video", TRY_PAGE);
    if let Kind::File(file) = &job.kind {
        return take(&of_file(file.clone())).ok_or_else(nothing);
    }
    if let Some(have) = listen::first_file(dir, "video.")
        && let Some(got) = take(&of_file(have))
    {
        return Ok(got);
    }
    let short = seconds(meta) <= DOWNLOAD_MAX_S;
    if whole_only(meta) && short {
        return take(&of_file(download(v)?)).ok_or_else(nothing);
    }
    let ffmpeg = tools::need_ffmpeg(home)?;
    let usable = |s: &Source| !short || !s.src.contains(SLOWED) || tools::bounded(&ffmpeg);
    let from = |meta: &Value, tries: usize| {
        let stream = page::stream(meta, which).filter(usable)?;
        (0..tries).find_map(|_| take(&stream))
    };
    if let Some(got) = from(meta, if meta["quick"] == true { TRIES } else { 1 }) {
        return Ok(got);
    }
    if let Some(got) = page::renewed(home, job, meta, dir).and_then(|new| from(&new, 1)) {
        return Ok(got);
    }
    if !short {
        return Err(nothing());
    }
    take(&of_file(download(v)?)).ok_or_else(nothing)
}

/// Where the sound of the video can be read, for its beats.
pub fn sound(v: &Video) -> Option<Source> {
    let of_file = |path: PathBuf| Source { src: path.display().to_string(), heads: None };
    if let Kind::File(file) = &v.job.kind {
        return (v.meta["audio"] != false).then(|| of_file(file.clone()));
    }
    if whole_only(v.meta) { download(v).ok().map(of_file) } else { page::stream(v.meta, "voice") }
}

/// The pictures in the output of ffmpeg. The two bytes at the start of one cannot stand inside another.
fn pieces(raw: &[u8]) -> Vec<Vec<u8>> {
    let starts: Vec<usize> =
        raw.windows(JPEG_START.len()).enumerate().filter(|(_, w)| *w == JPEG_START).map(|(i, _)| i).collect();
    let ends = starts.iter().skip(1).copied().chain([raw.len()]);
    starts.iter().zip(ends).map(|(from, to)| raw[*from..to].to_vec()).collect()
}

/// A part of a video at a steady rate.
pub struct Strip {
    lo: f64,
    rate: f64,
    jpegs: Vec<Vec<u8>>,
}

impl Strip {
    pub fn at(&self, i: usize) -> f64 {
        self.lo + i as f64 / self.rate
    }

    pub fn len(&self) -> usize {
        self.jpegs.len()
    }

    /// Which picture is shown at this time.
    pub fn near(&self, at: f64) -> usize {
        (((at - self.lo) * self.rate).round().max(0.0) as usize).min(self.len().saturating_sub(1))
    }

    pub fn tile(&self, i: usize) -> Option<Tile> {
        let img = image::load_from_memory(self.jpegs.get(i)?).ok()?;
        Some((self.at(i), img.to_rgb8()))
    }

    pub fn looks(&self) -> Vec<Look> {
        let per = self.jpegs.len().div_ceil(READERS).max(1);
        thread::scope(|s| {
            let part = |k: usize, jpegs: &[Vec<u8>]| -> Vec<Look> {
                let one = |(i, raw): (usize, &Vec<u8>)| {
                    let img = image::load_from_memory(raw).ok()?;
                    Some(Look::new(self.at(k * per + i), fine(&img)))
                };
                jpegs.iter().enumerate().filter_map(one).collect()
            };
            let runs: Vec<_> =
                self.jpegs.chunks(per).enumerate().map(|(k, jpegs)| s.spawn(move || part(k, jpegs))).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap_or_default()).collect()
        })
    }
}

/// Reads `span` seconds from `lo` on with one ffmpeg and keeps them as one file.
pub fn strip(v: &Video, which: &str, (lo, span): (f64, f64), rate: f64, cut: &Cut) -> Result<Strip, Fail> {
    let name = format!("strip-{:.0}-{:.0}-{:.0}-{}.mjpeg", lo * 1000.0, span * 1000.0, rate * 100.0, cut.tag());
    let path = v.dir.join(name);
    let of = |raw: &[u8]| Strip { lo, rate, jpegs: pieces(raw) };
    if let Some(strip) = fs::read(&path).ok().map(|raw| of(&raw)).filter(|s| !s.jpegs.is_empty()) {
        return Ok(strip);
    }
    let ffmpeg = tools::need_ffmpeg(v.home)?;
    let filter = format!("fps={rate:.3},{}", cut.filter());
    let take = |source: &Source| {
        let mut args = tools::input(&ffmpeg, &source.src, source.heads.as_deref(), lo, Some(span));
        args.extend(
            ["-an", "-sn", "-vf", &filter, "-q:v", "3", "-c:v", "mjpeg", "-f", "image2pipe", "-"].map(String::from),
        );
        let limit = if source.heads.is_some() { STREAM_WAIT } else { FRAME_WAIT };
        let ran = tools::run(&ffmpeg, &args, limit).ok()?;
        let strip = of(&ran.bytes);
        (!strip.jpegs.is_empty()).then(|| {
            let _ = wisply_core::save(&path, &ran.bytes);
            strip
        })
    };
    from_video(v, which, take)
}

fn frame_path(dir: &Path, at: f64, cut: &Cut) -> PathBuf {
    dir.join(format!("f-{}-{}.jpg", (at * 1000.0) as i64, cut.tag()))
}

/// One ffmpeg call for one frame at each time.
fn grab_args(ffmpeg: &Path, source: &Source, times: &[f64], cut: &Cut, dir: &Path) -> Vec<String> {
    let mut args = vec!["-y".to_string()];
    for at in times {
        args.extend(["-threads", FFMPEG_THREADS, "-an", "-sn"].map(String::from));
        args.extend(tools::input(ffmpeg, &source.src, source.heads.as_deref(), *at, None));
    }
    for (i, at) in times.iter().enumerate() {
        args.extend(["-map".into(), format!("{i}:v:0"), "-frames:v".into(), "1".into(), "-vf".into(), cut.filter()]);
        args.extend(["-q:v".into(), "3".into(), frame_path(dir, *at, cut).display().to_string()]);
    }
    args
}

fn grab_batch(ffmpeg: &Path, source: &Source, times: &[f64], cut: &Cut, dir: &Path) {
    let missing = || times.iter().copied().filter(|at| !frame_path(dir, *at, cut).is_file()).collect::<Vec<f64>>();
    let wanted = missing();
    if wanted.is_empty() {
        return;
    }
    let args = grab_args(ffmpeg, source, &wanted, cut, dir);
    let late = tools::run(ffmpeg, &args, if source.heads.is_some() { STREAM_WAIT } else { FRAME_WAIT }).is_err();
    let lost = missing();
    if late || lost.len() < wanted.len() || wanted.len() == 1 {
        return;
    }
    for at in lost {
        grab_batch(ffmpeg, source, &[at], cut, dir);
    }
}

/// The frames of the video at these times. One that lies behind the end is left out.
pub fn grab(v: &Video, which: &str, times: &[f64], cut: &Cut) -> Result<Vec<Tile>, Fail> {
    let (ffmpeg, dir) = (tools::need_ffmpeg(v.home)?, v.dir);
    let have = || -> Vec<Tile> {
        let one = |at: &f64| Some((*at, image::open(frame_path(dir, *at, cut)).ok()?.to_rgb8()));
        times.iter().filter_map(one).collect()
    };
    let got = have();
    if got.len() == times.len() {
        return Ok(got);
    }
    let per = times.len().div_ceil(GRABBERS).clamp(1, BATCH);
    from_video(v, which, |source| {
        for group in times.chunks(per * GRABBERS) {
            thread::scope(|s| {
                for part in group.chunks(per) {
                    let ffmpeg = &ffmpeg;
                    s.spawn(move || grab_batch(ffmpeg, source, part, cut, dir));
                }
            });
        }
        Some(have()).filter(|got| !got.is_empty())
    })
}

/// The preview images of the site: many small ones on each sheet.
pub struct Board {
    frags: Vec<(String, f64)>,
    starts: Vec<f64>,
    rows: u32,
    cols: u32,
    fps: f64,
}

/// Where a preview image lies: its time, its sheet and its place there.
type Spot = (f64, usize, u32);

impl Board {
    pub fn of(meta: &Value) -> Option<Board> {
        let board = &meta["board"];
        let frags: Vec<(String, f64)> = serde_json::from_value(board["frags"].clone()).ok()?;
        let side = |key: &str| board[key].as_u64().unwrap_or(1).clamp(1, 20) as u32;
        let mut starts = Vec::with_capacity(frags.len());
        let mut t = 0.0;
        for (_, long) in &frags {
            starts.push(t);
            t += long;
        }
        let fps = board["fps"].as_f64().unwrap_or(0.0);
        (!frags.is_empty()).then(|| Board { frags, starts, rows: side("rows"), cols: side("cols"), fps })
    }

    fn step(&self, sheet: usize) -> f64 {
        let all = f64::from(self.rows * self.cols);
        if self.fps > 0.0 { 1.0 / self.fps } else { (self.frags[sheet].1 / all).max(0.01) }
    }

    /// Every preview image between two times.
    fn between(&self, lo: f64, hi: f64) -> Vec<Spot> {
        let mut out = Vec::new();
        for (i, start) in self.starts.iter().enumerate() {
            let step = self.step(i);
            let have = ((self.frags[i].1 / step).round() as u32).clamp(1, self.rows * self.cols);
            let times = (0..have).map(|j| (start + f64::from(j) * step, i, j));
            out.extend(times.filter(|(at, ..)| *at + step > lo && *at < hi));
        }
        out
    }

    /// The one that is shown at this time.
    fn near(&self, at: f64) -> Option<Spot> {
        let i = self.starts.iter().rposition(|s| *s <= at)?;
        let have = ((self.frags[i].1 / self.step(i)).round() as u32).clamp(1, self.rows * self.cols);
        Some((at, i, (((at - self.starts[i]) / self.step(i)) as u32).min(have - 1)))
    }

    fn crop(&self, sheet: &RgbImage, place: u32) -> RgbImage {
        let (w, h) = (sheet.width() / self.cols, sheet.height() / self.rows);
        imageops::crop_imm(sheet, place % self.cols * w, place / self.cols * h, w, h).to_image()
    }

    /// Turns each preview image into something small, so that the sheets need not stay in the memory.
    fn each<T: Send>(&self, spots: &[Spot], dir: &Path, make: impl Fn(f64, RgbImage) -> T + Sync) -> Vec<T> {
        let mut by_sheet: BTreeMap<usize, Vec<(usize, Spot)>> = BTreeMap::new();
        spots.iter().enumerate().for_each(|(k, s)| by_sheet.entry(s.1).or_default().push((k, *s)));
        let sheets: Vec<(usize, Vec<(usize, Spot)>)> = by_sheet.into_iter().collect();
        let one = |i: usize, spots: &[(usize, Spot)]| -> Vec<(usize, T)> {
            let Some(img) = board_sheet(&self.frags[i].0, &dir.join(format!("sb-{i}.jpg"))) else { return Vec::new() };
            spots.iter().map(|(k, (at, _, j))| (*k, make(*at, self.crop(&img, *j)))).collect()
        };
        let mut out: Vec<(usize, T)> = Vec::new();
        for group in sheets.chunks(LOADERS) {
            thread::scope(|s| {
                let one = &one;
                let runs: Vec<_> = group.iter().map(|(i, spots)| s.spawn(move || one(*i, spots))).collect();
                out.extend(runs.into_iter().flat_map(|r| r.join().unwrap_or_default()));
            });
        }
        out.sort_by_key(|(k, _)| *k);
        out.into_iter().map(|(_, made)| made).collect()
    }

    /// A small copy of each preview image within these parts; of a very long video of some sheets only.
    pub fn looks(&self, parts: &[(f64, f64)], dir: &Path) -> Vec<Look> {
        let mut spots: Vec<Spot> = parts.iter().flat_map(|(lo, hi)| self.between(*lo, *hi)).collect();
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        spots.dedup_by_key(|s| (s.1, s.2));
        let mut sheets: Vec<usize> = spots.iter().map(|s| s.1).collect();
        sheets.dedup();
        if sheets.len() > SHEETS {
            let kept: Vec<usize> = (0..SHEETS).map(|k| sheets[k * sheets.len() / SHEETS]).collect();
            spots.retain(|s| kept.contains(&s.1));
        }
        self.each(&spots, dir, |at, img| Look::new(at, fine(&DynamicImage::ImageRgb8(img))))
    }

    pub fn tiles(&self, times: &[f64], dir: &Path) -> Vec<Tile> {
        let spots: Vec<Spot> = times.iter().filter_map(|at| self.near(*at)).collect();
        self.each(&spots, dir, |at, img| (at, img))
    }
}

/// One picture sheet of the site, from the folder or the net.
fn board_sheet(url: &str, path: &Path) -> Option<RgbImage> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(_) => {
            let raw = tools::fetch(url).ok()?;
            let _ = wisply_core::save(path, &raw);
            raw
        }
    };
    let img = image::load_from_memory(&raw).ok();
    if img.is_none() {
        let _ = fs::remove_file(path);
    }
    img.map(|i| i.to_rgb8())
}

pub fn spread(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    let span = (hi - lo).max(0.1);
    (0..n).map(|i| lo + span * (i as f64 + 0.5) / n as f64).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Two sheets with two preview images each: the red tells the place, the green the sheet.
    pub fn board(dir: &Path) -> Value {
        for i in 0..2u8 {
            let img = RgbImage::from_fn(40, 20, |x, _| image::Rgb([if x < 20 { 10 } else { 200 }, i, 0]));
            let path = dir.join(format!("sb-{i}.jpg"));
            DynamicImage::ImageRgb8(img).save_with_format(path, image::ImageFormat::Png).unwrap();
        }
        json!({"rows": 1, "cols": 2, "fps": 0.1, "frags": [["x:", 20.0], ["x:", 20.0]]})
    }

    #[test]
    fn preview_images_are_found_by_their_time() {
        let dir = std::env::temp_dir().join(format!("wisply-board-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let sheets = Board::of(&json!({"board": board(&dir)})).unwrap();
        let tiles = sheets.tiles(&[2.0, 12.0, 35.0], &dir);
        let place: Vec<(u8, u8)> = tiles.iter().map(|(_, t)| (t.get_pixel(5, 5)[0], t.get_pixel(5, 5)[1])).collect();
        assert_eq!(place, vec![(10, 0), (200, 0), (200, 1)]);
        let times = |parts: &[(f64, f64)]| sheets.looks(parts, &dir).iter().map(|l| l.at).collect::<Vec<_>>();
        assert_eq!(times(&[(0.0, 40.0)]), vec![0.0, 10.0, 20.0, 30.0]);
        assert_eq!(times(&[(32.0, 35.0), (5.0, 12.0)]), vec![0.0, 10.0, 30.0]);
        assert!(Board::of(&json!({"board": null})).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_strip_is_cut_into_its_pictures_with_their_times() {
        let one = |v: u8| {
            let mut raw = std::io::Cursor::new(Vec::new());
            let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 18, image::Rgb([v; 3])));
            img.write_to(&mut raw, image::ImageFormat::Jpeg).unwrap();
            raw.into_inner()
        };
        let strip = Strip { lo: 60.0, rate: 8.0, jpegs: pieces(&[one(10), one(100), one(200)].concat()) };
        assert_eq!(strip.len(), 3);
        let (at, img) = strip.tile(2).unwrap();
        assert!(at == 60.25 && strip.near(60.24) == 2 && strip.near(99.0) == 2 && img.get_pixel(3, 3)[0] > 190);
        assert_eq!(strip.looks().iter().map(|l| l.at).collect::<Vec<_>>(), vec![60.0, 60.125, 60.25]);
        assert!(pieces(b"no picture").is_empty() && strip.tile(3).is_none());
    }

    #[test]
    fn a_stream_is_asked_for_in_pieces_and_a_file_is_not() {
        let (dir, cut) = (Path::new("frames"), Cut::plain(308, 168));
        let source = |heads: Option<&str>| Source { src: "clip".into(), heads: heads.map(String::from) };
        let args = |heads| grab_args(Path::new("no-such-ffmpeg"), &source(heads), &[1.0, 2.5], &cut, dir);
        let count = |args: &[String], word: &str| args.iter().filter(|a| *a == word).count();
        let (stream, file) = (args(Some("A: b\r\n")), args(None));
        assert_eq!((count(&stream, "-headers"), count(&stream, "-i"), count(&stream, "-frames:v")), (2, 2, 2));
        assert_eq!((count(&file, "-headers"), count(&file, "-i"), count(&file, tools::PIECES)), (0, 2, 0));
        assert!(!tools::bounded(Path::new("no-such-ffmpeg")));
        assert_eq!(spread(0.0, 10.0, 2), vec![2.5, 7.5]);
    }

    #[test]
    fn a_part_of_the_picture_is_cut_before_it_is_made_smaller() {
        let area = Area::read("hotbar").ok();
        let cut = Cut { area, ..Cut::plain(1008, 560) };
        assert!(cut.filter().starts_with("crop=iw*0.4600") && cut.filter().contains(",scale='min(iw,"));
        assert_ne!(cut.tag(), Cut::plain(1008, 560).tag());
    }
}
