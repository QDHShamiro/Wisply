//! Files that go to a session with a message: a picture from the clipboard gets a file first, and every picture a small
//! preview.

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::{ImageFormat, ImageReader};
use wisply_core::Fail;

const FOLDER: &str = "files";
const SIZE_MAX: u64 = 32 << 20;
const NAME_MAX: usize = 60;
const KEPT: Duration = Duration::from_secs(14 * 24 * 3600);
const EDGE: u32 = 480;
const EDGE_FULL: u32 = 2400;
const RAW_MAX: u64 = 12 << 20;
/// What the window shows without help.
const SHOWN: &[(&str, &str)] =
    &[("png", "png"), ("jpg", "jpeg"), ("jpeg", "jpeg"), ("gif", "gif"), ("webp", "webp"), ("svg", "svg+xml")];

/// The name without anything a path could be made of.
fn plain_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '-' })
        .take(NAME_MAX)
        .collect();
    let name = name.trim_matches(['.', '-']);
    if name.is_empty() { "file".into() } else { name.to_string() }
}

fn clean(dir: &Path) {
    let old =
        |f: &fs::DirEntry| f.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|a| a > KEPT));
    for file in fs::read_dir(dir).into_iter().flatten().flatten().filter(old) {
        let _ = fs::remove_file(file.path());
    }
}

/// Writes what came as base64 to a file of its own and says where it is. Files go again after two weeks.
pub fn save(home: &Path, name: &str, data: &str) -> Result<String, Fail> {
    if data.len() as u64 > SIZE_MAX / 3 * 4 {
        return Err(Fail::new(format!("this file is over {} MB", SIZE_MAX >> 20)));
    }
    let raw = STANDARD.decode(data.trim()).map_err(|_| Fail::new("this file came broken"))?;
    if raw.is_empty() {
        return Err(Fail::new("this file is empty"));
    }
    let dir = home.join("agents").join(FOLDER);
    let failed = |e: std::io::Error| Fail::new(format!("could not keep the file: {e}"));
    fs::create_dir_all(&dir).map_err(failed)?;
    clean(&dir);
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = dir.join(format!("{at}-{}", plain_name(name)));
    fs::write(&path, raw).map_err(failed)?;
    Ok(path.display().to_string())
}

/// A picture as an address the window can show: a small copy, or as it is.
pub fn picture(path: &Path, full: bool) -> Result<String, Fail> {
    let no = |_| Fail::new("no picture");
    // A path to another computer would sign in there, and it may come from the text of a talk.
    let far = path.to_string_lossy().replace('\\', "/").starts_with("//");
    if far || !path.is_absolute() {
        return Err(Fail::new("no picture"));
    }
    let len = fs::metadata(path).map_err(no)?.len();
    if len > SIZE_MAX {
        return Err(Fail::new("no picture"));
    }
    let end = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let kind = SHOWN.iter().find(|(e, _)| *e == end).map(|(_, kind)| *kind);
    if let Some(kind) = kind.filter(|k| len <= RAW_MAX && (full || *k == "svg+xml")) {
        return Ok(format!("data:image/{kind};base64,{}", STANDARD.encode(fs::read(path).map_err(no)?)));
    }
    let edge = if full { EDGE_FULL } else { EDGE };
    let picture = ImageReader::open(path).and_then(ImageReader::with_guessed_format).map_err(no)?;
    let picture = picture.decode().map_err(|_| Fail::new("no picture"))?;
    let mut out = Cursor::new(Vec::new());
    picture.thumbnail(edge, edge).write_to(&mut out, ImageFormat::Png).map_err(|_| Fail::new("no picture"))?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(out.into_inner())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_stays_in_its_folder_and_a_picture_gets_small() {
        let home = std::env::temp_dir().join(format!("wisply-keep-{}", std::process::id()));
        assert!(save(&home, "a", "%%").is_err() && save(&home, "a", "").is_err());
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(900, 300).write_to(&mut png, ImageFormat::Png).unwrap();
        let path = save(&home, r"..\..\Bild 1.png", &STANDARD.encode(png.into_inner())).unwrap();
        let path = Path::new(&path);
        assert_eq!(path.parent().unwrap(), home.join("agents").join(FOLDER));
        assert!(path.to_string_lossy().ends_with("-Bild-1.png"));
        let shown = picture(path, false).unwrap();
        assert_eq!(picture(path, true).unwrap().split_once(',').unwrap().1, STANDARD.encode(fs::read(path).unwrap()));
        let raw = STANDARD.decode(shown.strip_prefix("data:image/png;base64,").unwrap()).unwrap();
        let shown = image::load_from_memory(&raw).unwrap();
        assert_eq!((shown.width(), shown.height()), (480, 160));
        let text = save(&home, "", &STANDARD.encode("text")).unwrap();
        assert!(picture(Path::new(&text), false).is_err() && text.ends_with("-file"));
        for bad in ["x.png", r"\\far\share\x.png", "//far/share/x.png"] {
            assert!(picture(Path::new(bad), true).is_err(), "{bad}");
        }
        fs::remove_dir_all(&home).unwrap();
    }
}
