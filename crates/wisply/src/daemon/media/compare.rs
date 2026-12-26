//! Two videos side by side, to see where a rebuild still differs from what it was made after.

use std::path::Path;
use std::thread;

use image::DynamicImage;
use wisply_core::Fail;

use super::super::web::sheet_rows;
use super::cache::folder;
use super::page;
use super::scan::{self, Cut, Tile, Video, spread};
use super::scenes::trimmed;
use super::tools::{clock, fine_clock};
use super::watch::{Done, Job};

const TIMES: usize = 6;
const TIMES_MOST: usize = 12;
/// How many pictures lie side by side: three wide ones or six of a phone.
const COLS: (usize, usize) = (3, 6);
const TILE: (u32, u32) = (308, 168);

struct Side {
    title: String,
    from: f64,
    long: f64,
}

/// `from` is the start in each video, `span` the length of the part, else as long as both go on.
pub fn run(home: &Path, pair: &[Job], from: [f64; 2], span: Option<f64>) -> Result<Done, Fail> {
    let [a, b] = pair else {
        return Err(Fail::hint(
            "--compare takes two videos",
            "wisply watch <link> mine.mp4 --compare --from 7:19,0:00",
        ));
    };
    let one = |job: &Job, from: f64| -> Result<_, Fail> {
        let dir = folder(home, job)?;
        let meta = page::meta_of(home, job, &dir)?;
        let title: String = meta["title"].as_str().unwrap_or("video").chars().take(50).collect();
        Ok((Side { title, from, long: meta["duration"].as_f64().unwrap_or(0.0) - from }, meta, dir))
    };
    let (left, right) = both(|| one(a, from[0]), || one(b, from[1]))?;
    let span = span.unwrap_or(left.0.long.min(right.0.long));
    if span <= 0.0 {
        return Err(Fail::hint("one of the videos ends before the part begins", "--from 7:19,0:00 --to 7:30"));
    }
    let n = a.count.unwrap_or(TIMES).min(TIMES_MOST);
    let look = |job: &Job, (side, meta, dir): &(Side, serde_json::Value, std::path::PathBuf)| {
        let v = Video { home, job, meta, dir };
        let cut = Cut { area: job.region, ..Cut::plain(TILE.0, TILE.1) };
        let times = spread(side.from, side.from + span, n);
        let got = scan::grab(&v, if cut.area.is_some() { "sharp" } else { "small" }, &times, &cut)?;
        Ok(trimmed(got))
    };
    let (up, down) = both(|| look(a, &left), || look(b, &right))?;
    let cols = if up.first().is_some_and(|(_, t)| t.height() > t.width()) { COLS.1 } else { COLS.0 };
    let show = if span < n as f64 * 2.0 { fine_clock } else { clock };
    let (imgs, stamps) = rows(&up, &down, cols, show);
    let sheet = DynamicImage::ImageRgb8(sheet_rows(&imgs, &stamps, cols as u32));
    let line = |name: &str, side: &Side| format!("{name}: {} from {}", side.title, clock(side.from));
    let head = format!("[compare] {} | {}, {} of each", line("A", &left.0), line("B", &right.0), fine_clock(span));
    let desc = format!("{} times, each row of A above the same times of B", up.len().min(down.len()));
    Ok(Done { lines: vec![head], sheet: Some((sheet, desc, 1)), steps: Vec::new() })
}

fn both<T: Send>(
    a: impl FnOnce() -> Result<T, Fail> + Send,
    b: impl FnOnce() -> Result<T, Fail> + Send,
) -> Result<(T, T), Fail> {
    let (a, b) = thread::scope(|s| {
        let a = s.spawn(a);
        let b = b();
        (a.join().unwrap_or_else(|_| Err(Fail::new("worker stopped"))), b)
    });
    Ok((a?, b?))
}

/// The pictures in the order of the sheet, the last row of each filled up, so that B stays under A.
fn rows(up: &[Tile], down: &[Tile], cols: usize, show: fn(f64) -> String) -> (Vec<DynamicImage>, Vec<String>) {
    let n = up.len().min(down.len());
    let (mut imgs, mut stamps) = (Vec::new(), Vec::new());
    for (a, b) in up[..n].chunks(cols).zip(down[..n].chunks(cols)) {
        for (name, row) in [("A", a), ("B", b)] {
            for (at, img) in row {
                imgs.push(DynamicImage::ImageRgb8(img.clone()));
                stamps.push(format!("{name} {}", show(*at)));
            }
            for _ in row.len()..cols.min(n) {
                imgs.push(DynamicImage::new_rgb8(row[0].1.width(), row[0].1.height()));
                stamps.push(String::new());
            }
        }
    }
    (imgs, stamps)
}

#[cfg(test)]
mod tests {
    use image::RgbImage;

    use super::*;

    #[test]
    fn the_rebuild_lies_under_the_original() {
        let tiles =
            |n: usize, from: f64| (0..n).map(|i| (from + i as f64, RgbImage::new(308, 173))).collect::<Vec<_>>();
        let (imgs, stamps) = rows(&tiles(4, 60.0), &tiles(5, 0.0), 3, clock);
        assert_eq!(
            stamps,
            vec!["A 1:00", "A 1:01", "A 1:02", "B 0:00", "B 0:01", "B 0:02", "A 1:03", "", "", "B 0:03", "", ""]
        );
        assert_eq!(imgs.len(), 12);
        let sheet = sheet_rows(&imgs, &stamps, 3);
        assert_eq!((sheet.width(), sheet.height()), (924, 4 * 168));
    }
}
