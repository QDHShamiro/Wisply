//! Judges pictures without a model: which ones show something new, which are empty or blurred, where a video cuts and
//! where it moves fast.

use image::{DynamicImage, RgbImage, imageops};
use wisply_core::Fail;

use super::super::web::{FINE, fine};

/// A pixel that differs by this much belongs to something else.
const STEP: u8 = 40;
/// Below these a picture shows nothing: black, white, one colour, or out of focus.
const FLAT: f64 = 10.0;
const DULL: f64 = 1.0;
/// A picture counts as new when more of it differs than between two usual neighbours, at most this share.
const NEW_MOST: f64 = 0.12;
const NEW_LEAST: f64 = 0.01;
const NEW_TIMES: f64 = 1.5;
/// How many pictures stand for one that may be shown.
const CHOICE: usize = 8;
const CUT: f64 = 0.3;
const CUT_TIMES: f64 = 4.0;
const CUT_NEAR: usize = 5;
/// How much faster than usual a spot has to move to be named.
const BUSY_TIMES: f64 = 1.8;
const BUSY_LEAST: f64 = 0.01;
const BAR_DARK: u8 = 24;
const BAR_LEAST: f64 = 0.03;
const TRAIL_STEP: u16 = 60;
/// With less than this moving there is no trail, with more the whole picture moves.
const TRAIL: std::ops::Range<f64> = 0.002..0.35;

/// A small grey copy of the picture at one time.
pub struct Look {
    pub at: f64,
    gray: Vec<u8>,
    edge: f64,
    flat: bool,
}

impl Look {
    pub fn new(at: f64, gray: Vec<u8>) -> Look {
        let n = gray.len().max(1) as f64;
        let mean = gray.iter().map(|v| f64::from(*v)).sum::<f64>() / n;
        let spread = (gray.iter().map(|v| (f64::from(*v) - mean).powi(2)).sum::<f64>() / n).sqrt();
        let edge = edges(&gray, FINE.0 as usize);
        Look { at, gray, edge, flat: spread < FLAT || edge < DULL }
    }

    pub fn of(at: f64, img: &RgbImage) -> Look {
        Look::new(at, fine(&DynamicImage::ImageRgb8(img.clone())))
    }
}

/// How hard the lines in a picture are: a blurred one has few.
fn edges(gray: &[u8], width: usize) -> f64 {
    let across: u64 = gray.chunks(width).flat_map(|row| row.windows(2)).map(|p| u64::from(p[0].abs_diff(p[1]))).sum();
    let down: u64 = gray.iter().zip(gray.iter().skip(width)).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    (across + down) as f64 / gray.len().max(1) as f64
}

/// The share of the picture that is different.
fn gap(a: &Look, b: &Look) -> f64 {
    let moved = a.gray.iter().zip(&b.gray).filter(|(x, y)| x.abs_diff(**y) > STEP).count();
    moved as f64 / a.gray.len().max(1) as f64
}

fn median(mut all: Vec<f64>) -> f64 {
    if all.is_empty() {
        return 0.0;
    }
    let mid = all.len() / 2;
    *all.select_nth_unstable_by(mid, f64::total_cmp).1
}

/// The sharpest picture of each stretch: a stretch ends at a cut, or when it gets longer than `most` seconds.
fn stretches(looks: &[Look], cuts: &[f64], most: f64) -> Vec<usize> {
    let mut out = Vec::new();
    let mut from = 0;
    for i in 1..=looks.len() {
        let ends = i == looks.len()
            || looks[i].at - looks[from].at >= most
            || cuts.iter().any(|c| *c > looks[i - 1].at && *c <= looks[i].at);
        if !ends {
            continue;
        }
        // the first and the last pictures of a scene are often half of a transition
        let margin = (i - from) / 4;
        let inner = from + margin..i - margin;
        out.extend(inner.filter(|k| !looks[*k].flat).max_by(|a, b| looks[*a].edge.total_cmp(&looks[*b].edge)));
        from = i;
    }
    out
}

/// Up to `n` pictures that show the video: each one new against the others, sharp, and spread over the time. A video
/// in which nothing changes gets one.
pub fn scenes(looks: &[Look], cuts: &[f64], n: usize) -> Vec<usize> {
    let (Some(first), Some(last)) = (looks.first(), looks.last()) else { return Vec::new() };
    let span = (last.at - first.at).max(0.1);
    let all = stretches(looks, cuts, span / (n.max(1) * CHOICE) as f64);
    if all.is_empty() {
        return vec![looks.len() / 2];
    }
    let still = median(all.windows(2).map(|p| gap(&looks[p[0]], &looks[p[1]])).collect());
    let least = (NEW_TIMES * still).min(NEW_MOST) + NEW_LEAST;
    let usual = median(all.iter().map(|i| looks[*i].edge).collect()).max(DULL);
    let clear = |i: usize| (looks[i].edge / usual).clamp(0.3, 1.0);
    let piece = span / n.max(1) as f64;
    let opening = all.iter().copied().take_while(|i| looks[*i].at - first.at <= piece / 2.0);
    let mut chosen = vec![opening.max_by(|a, b| clear(*a).total_cmp(&clear(*b)).then(b.cmp(a))).unwrap_or(all[0])];
    // for each picture the nearest chosen one: once by its look, once also by its time
    let mut near = vec![(f64::MAX, f64::MAX); all.len()];
    while chosen.len() < n {
        let new = chosen[chosen.len() - 1];
        for (k, i) in all.iter().enumerate() {
            let look = gap(&looks[*i], &looks[new]);
            let apart = ((looks[*i].at - looks[new].at).abs() / piece).min(1.0).sqrt();
            near[k] = (near[k].0.min(look), near[k].1.min(look * apart * clear(*i)));
        }
        let open = (0..all.len()).filter(|k| near[*k].0 >= least && !chosen.contains(&all[*k]));
        match open.max_by(|a, b| near[*a].1.total_cmp(&near[*b].1)) {
            Some(k) => chosen.push(all[k]),
            None => break,
        }
    }
    chosen.sort_unstable();
    chosen
}

/// The picture that shows the least new after the one before it.
pub fn least_new(looks: &[Look]) -> Option<usize> {
    (1..looks.len()).min_by(|a, b| gap(&looks[*a - 1], &looks[*a]).total_cmp(&gap(&looks[*b - 1], &looks[*b])))
}

/// The times at which the picture jumps to another one. A single flash is none.
pub fn cuts(looks: &[Look]) -> Vec<f64> {
    let gaps: Vec<f64> = looks.windows(2).map(|p| gap(&p[0], &p[1])).collect();
    let mut out: Vec<f64> = Vec::new();
    for (i, g) in gaps.iter().enumerate() {
        let around = gaps[i.saturating_sub(CUT_NEAR)..(i + CUT_NEAR + 1).min(gaps.len())].to_vec();
        let stays = i == 0 || looks.get(i + 2).is_none_or(|after| gap(&looks[i], after) > CUT);
        if *g > CUT && *g > CUT_TIMES * median(around) && stays {
            out.push(looks[i + 1].at);
        }
    }
    out
}

/// Where most happens within `width` seconds, the busiest spot first. Cuts do not count as motion.
pub fn busy(looks: &[Look], cuts: &[f64], width: f64, most: usize) -> Vec<f64> {
    let (Some(first), Some(last)) = (looks.first(), looks.last()) else { return Vec::new() };
    let span = last.at - first.at;
    if looks.len() < 4 || span <= width {
        return Vec::new();
    }
    let step = span / (looks.len() - 1) as f64;
    let wide = ((width / step).round() as usize).clamp(1, looks.len() - 1);
    let moved: Vec<f64> = looks
        .windows(2)
        .map(|p| if cuts.iter().any(|c| *c > p[0].at && *c <= p[1].at) { 0.0 } else { gap(&p[0], &p[1]) })
        .collect();
    let sums: Vec<f64> = moved.windows(wide).map(|w| w.iter().sum::<f64>() / wide as f64).collect();
    let least = (BUSY_TIMES * median(sums.clone())).max(BUSY_LEAST);
    let mut order: Vec<usize> = (0..sums.len()).filter(|i| sums[*i] > least).collect();
    order.sort_by(|a, b| sums[*b].total_cmp(&sums[*a]));
    let mut out: Vec<f64> = Vec::new();
    for i in order {
        let at = looks[i].at;
        if out.len() < most && out.iter().all(|t| (t - at).abs() >= (span / 8.0).max(width)) {
            out.push(at);
        }
    }
    out
}

/// The part of the pictures inside the black bars that all of them have, as x, y, width and height.
pub fn inside_bars(tiles: &[&RgbImage]) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = tiles.first()?.dimensions();
    if tiles.iter().any(|t| t.dimensions() != (w, h)) {
        return None;
    }
    let dark = |x: u32, y: u32| tiles.iter().all(|t| t.get_pixel(x, y).0.iter().all(|v| *v < BAR_DARK));
    let row = |y: u32| (0..w).step_by(4).all(|x| dark(x, y));
    let col = |x: u32| (0..h).step_by(4).all(|y| dark(x, y));
    let top = (0..h).take_while(|y| row(*y)).count() as u32;
    if top == h {
        return None;
    }
    let bottom = (0..h).rev().take_while(|y| row(*y)).count() as u32;
    let left = (0..w).take_while(|x| col(*x)).count() as u32;
    let right = (0..w).rev().take_while(|x| col(*x)).count() as u32;
    let big = |a: u32, b: u32, all: u32| f64::from(a.min(b)) >= BAR_LEAST * f64::from(all);
    let (top, bottom) = if big(top, bottom, h) { (top, bottom) } else { (0, 0) };
    let (left, right) = if big(left, right, w) { (left, right) } else { (0, 0) };
    let inner = (left, top, w - left - right, h - top - bottom);
    (inner != (0, 0, w, h)).then_some(inner)
}

/// The whole way of what moves in one picture: the still background, and on it the moving things of each time, the
/// later the stronger. `None` when nothing moves or when the camera does.
pub fn trail(tiles: &[&RgbImage]) -> Option<RgbImage> {
    let (w, h) = tiles.first()?.dimensions();
    if tiles.len() < 3 || tiles.iter().any(|t| t.dimensions() != (w, h)) {
        return None;
    }
    let mut out = RgbImage::new(w, h);
    let mut moved = 0usize;
    let mut one = vec![0u8; tiles.len()];
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        for (c, value) in pixel.0.iter_mut().enumerate() {
            one.iter_mut().zip(tiles).for_each(|(v, t)| *v = t.get_pixel(x, y)[c]);
            one.sort_unstable();
            *value = one[one.len() / 2];
        }
        let still = pixel.0;
        for (i, tile) in tiles.iter().enumerate() {
            let now = tile.get_pixel(x, y).0;
            if now.iter().zip(&still).map(|(a, b)| u16::from(a.abs_diff(*b))).sum::<u16>() <= TRAIL_STEP {
                continue;
            }
            moved += 1;
            let part = 0.4 + 0.6 * (i + 1) as f32 / tiles.len() as f32;
            for (value, new) in pixel.0.iter_mut().zip(now) {
                *value = (f32::from(*value) * (1.0 - part) + f32::from(new) * part) as u8;
            }
        }
    }
    let share = moved as f64 / (f64::from(w) * f64::from(h) * tiles.len() as f64);
    TRAIL.contains(&share).then_some(out)
}

/// A part of the picture, in shares of its width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

const AREAS: &[(&str, [f64; 4])] = &[
    ("top", [0.0, 0.0, 1.0, 0.5]),
    ("bottom", [0.0, 0.5, 1.0, 0.5]),
    ("left", [0.0, 0.0, 0.5, 1.0]),
    ("right", [0.5, 0.0, 0.5, 1.0]),
    ("top-left", [0.0, 0.0, 0.5, 0.5]),
    ("top-right", [0.5, 0.0, 0.5, 0.5]),
    ("bottom-left", [0.0, 0.5, 0.5, 0.5]),
    ("bottom-right", [0.5, 0.5, 0.5, 0.5]),
    ("center", [0.25, 0.25, 0.5, 0.5]),
    ("hotbar", [0.27, 0.8, 0.46, 0.2]),
    ("crosshair", [0.36, 0.3, 0.28, 0.4]),
];
const AREA_HINT: &str =
    "wisply watch <link> --at 1:23 --region bottom-left (or hotbar, center, 10,80,40,20 in percent)";

impl Area {
    pub fn read(text: &str) -> Result<Area, Fail> {
        let text = text.trim().to_lowercase();
        if let Some((_, [x, y, w, h])) = AREAS.iter().find(|(name, _)| *name == text) {
            return Ok(Area { x: *x, y: *y, w: *w, h: *h });
        }
        let bad = || Fail::hint("--region takes a name or x,y,width,height in percent", AREA_HINT);
        let part = |p: &str| p.trim().trim_end_matches('%').parse::<f64>().map(|v| v / 100.0);
        let parts = text.split(',').map(part).collect::<Result<Vec<f64>, _>>().map_err(|_| bad())?;
        let [x, y, w, h] = parts[..] else { return Err(bad()) };
        let fits = |from: f64, len: f64| from >= 0.0 && len >= 0.01 && from + len <= 1.001;
        if fits(x, w) && fits(y, h) { Ok(Area { x, y, w, h }) } else { Err(bad()) }
    }

    /// The ffmpeg filter that cuts this part out.
    pub fn filter(&self) -> String {
        format!("crop=iw*{:.4}:ih*{:.4}:iw*{:.4}:ih*{:.4}", self.w.min(1.0), self.h.min(1.0), self.x, self.y)
    }

    /// Tells the files of this part from those of the whole picture.
    pub fn tag(&self) -> String {
        [self.x, self.y, self.w, self.h].map(|v| format!("{:.0}", v * 1000.0)).join("_")
    }

    pub fn cut(&self, img: &RgbImage) -> RgbImage {
        let (w, h) = (f64::from(img.width()), f64::from(img.height()));
        let size = |len: f64, all: f64| ((len * all) as u32).max(1);
        let (x, y) = ((self.x * w) as u32, (self.y * h) as u32);
        imageops::crop_imm(img, x, y, size(self.w, w), size(self.h, h)).to_image()
    }
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    /// A picture with a grid as its background and a bright box at `x`.
    fn boxed(shade: u8, x: u32) -> RgbImage {
        RgbImage::from_fn(256, 144, |px, py| {
            let lit = (x..x + 40).contains(&px) && (50..90).contains(&py);
            let line = if (px / 8 + py / 8) % 2 == 0 { shade } else { shade.saturating_add(50) };
            Rgb([if lit { 255 } else { line }; 3])
        })
    }

    fn blurred(shade: u8) -> RgbImage {
        RgbImage::from_fn(256, 144, |px, _| Rgb([shade.saturating_add((px / 4) as u8); 3]))
    }

    fn looks(all: &[RgbImage], step: f64) -> Vec<Look> {
        all.iter().enumerate().map(|(i, img)| Look::of(i as f64 * step, img)).collect()
    }

    #[test]
    fn a_video_in_which_nothing_changes_gets_one_picture_and_each_new_scene_gets_its_own() {
        let same: Vec<RgbImage> = (0..40).map(|i| boxed(60, 100 + i % 3)).collect();
        assert_eq!(scenes(&looks(&same, 1.0), &[], 6).len(), 1);
        let mut three = same.clone();
        three[14..27].fill(boxed(150, 20));
        three[27..].fill(boxed(5, 200));
        let got = scenes(&looks(&three, 1.0), &[], 6);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[0] < 14 && (14..27).contains(&got[1]) && got[2] >= 27, "{got:?}");
    }

    #[test]
    fn black_and_blurred_pictures_are_left_out() {
        let mut all: Vec<RgbImage> = (0..24).map(|i| boxed(if i < 12 { 40 } else { 150 }, 20 + i * 8)).collect();
        all[0] = RgbImage::new(256, 144);
        all[11] = blurred(90);
        all[23] = RgbImage::from_pixel(256, 144, Rgb([255; 3]));
        let got = scenes(&looks(&all, 1.0), &[], 3);
        assert!(got.len() == 3 && got.iter().all(|i| ![0, 11, 23].contains(i)), "{got:?}");
        let black = vec![RgbImage::new(256, 144); 5];
        assert_eq!(scenes(&looks(&black, 1.0), &[], 3), vec![2], "something is always shown");
        assert!(scenes(&[], &[], 3).is_empty());
    }

    #[test]
    fn a_cut_is_found_and_a_flash_is_none() {
        let mut all: Vec<RgbImage> = (0..30).map(|i| boxed(40, 60 + i)).collect();
        all[8] = RgbImage::from_pixel(256, 144, Rgb([255; 3]));
        all[18..].iter_mut().enumerate().for_each(|(i, img)| *img = boxed(190, 20 + i as u32));
        let looks = looks(&all, 0.1);
        let got = cuts(&looks);
        assert!(got.len() == 1 && (got[0] - 1.8).abs() < 0.01, "{got:?}");
    }

    #[test]
    fn the_busiest_spot_is_named_and_a_cut_is_not_one() {
        let at = |i: u32| if (20..28).contains(&i) { 20 + (i - 20) * 25 } else { 20 };
        let mut all: Vec<RgbImage> = (0..60).map(|i| boxed(40, at(i))).collect();
        all[45..].fill(boxed(190, 20));
        let looks = looks(&all, 0.1);
        let got = busy(&looks, &cuts(&looks), 0.8, 2);
        assert!(got.len() == 1 && (1.7..2.4).contains(&got[0]), "{got:?}");
        assert!(busy(&looks[..3], &[], 0.8, 2).is_empty());
    }

    #[test]
    fn shared_bars_go_and_a_dark_scene_keeps_its_size() {
        let bars =
            |shade: u8| RgbImage::from_fn(200, 100, |_, y| Rgb([if (12..88).contains(&y) { shade } else { 3 }; 3]));
        let (a, b, black) = (bars(120), bars(60), RgbImage::new(200, 100));
        assert_eq!(inside_bars(&[&a, &b, &black]), Some((0, 12, 200, 76)));
        let full = RgbImage::from_pixel(200, 100, Rgb([90; 3]));
        assert_eq!(inside_bars(&[&a, &full]), None);
        assert_eq!(inside_bars(&[&black]), None);
        assert_eq!(inside_bars(&[]), None);
    }

    #[test]
    fn a_trail_shows_the_whole_way_only_when_the_background_stands_still() {
        let all: Vec<RgbImage> = (0..6).map(|i| boxed(40, 10 + i * 40)).collect();
        let shown = trail(&all.iter().collect::<Vec<_>>()).unwrap();
        for i in 0..5 {
            let (first, next) = (shown.get_pixel(30 + i * 40, 70)[0], shown.get_pixel(30 + (i + 1) * 40, 70)[0]);
            assert!(first > 120 && next > first, "{first} {next}");
        }
        let still = vec![boxed(40, 10); 6];
        assert!(trail(&still.iter().collect::<Vec<_>>()).is_none());
        let camera: Vec<RgbImage> = (0..6).map(|i| boxed(i * 40, 10)).collect();
        assert!(trail(&camera.iter().collect::<Vec<_>>()).is_none());
    }

    #[test]
    fn a_region_has_a_name_or_numbers_in_percent() {
        assert_eq!(Area::read("Hotbar").unwrap(), Area { x: 0.27, y: 0.8, w: 0.46, h: 0.2 });
        let own = Area::read("10, 80%,40,20").unwrap();
        assert_eq!(own.filter(), "crop=iw*0.4000:ih*0.2000:iw*0.1000:ih*0.8000");
        assert_eq!(own.tag(), "100_800_400_200");
        assert_eq!(own.cut(&RgbImage::new(200, 100)).dimensions(), (80, 20));
        for bad in ["", "sky", "1,2,3", "50,50,60,10", "0,0,0,10", "-5,0,10,10"] {
            assert!(Area::read(bad).is_err(), "{bad}");
        }
    }
}
