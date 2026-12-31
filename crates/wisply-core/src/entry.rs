use std::fs::{self, DirEntry, File, Metadata};
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::time::UNIX_EPOCH;

const LINE_BUFFER: usize = 256 * 1024;

/// Size and dates of a file in a folder listing. Windows tells them with the listing, so thousands of files are looked
/// at without opening one. A link counts as the file it leads to.
pub fn entry_meta(entry: &DirEntry) -> Option<Metadata> {
    if entry.file_type().ok()?.is_symlink() { fs::metadata(entry.path()).ok() } else { entry.metadata().ok() }
}

/// When a file changed (seconds since 1970) and how big it is.
pub fn stamp_of(meta: &Metadata) -> Option<(u64, u64)> {
    Some((meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs(), meta.len()))
}

/// Every line of a file, one after the other: a chat can have more than a gigabyte, and only its longest line is held.
pub fn each_line(path: &Path, mut line: impl FnMut(&str)) -> io::Result<()> {
    let mut file = BufReader::with_capacity(LINE_BUFFER, File::open(path)?);
    let mut raw = Vec::new();
    while file.read_until(b'\n', &mut raw)? > 0 {
        let end = raw.strip_suffix(b"\n").unwrap_or(&raw);
        line(&String::from_utf8_lossy(end.strip_suffix(b"\r").unwrap_or(end)));
        raw.clear();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(dir: &Path) -> Option<(u64, u64)> {
        fs::read_dir(dir).unwrap().flatten().find_map(|e| stamp_of(&entry_meta(&e)?))
    }

    #[test]
    fn a_listing_tells_the_same_as_the_file() {
        let dir = std::env::temp_dir().join(format!("wisply-entry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("one.jsonl");
        for text in ["four", "now it is longer"] {
            fs::write(&file, text).unwrap();
            let real = stamp_of(&fs::metadata(&file).unwrap());
            assert_eq!(only(&dir), real);
            assert_eq!(real.map(|(_, len)| len), Some(text.len() as u64));
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_line_reads_the_same_lines_as_the_whole_text() {
        let file = std::env::temp_dir().join(format!("wisply-each-line-{}", std::process::id()));
        let long = "y".repeat(LINE_BUFFER * 2 + 9);
        for text in ["", "one", "one\n", "one\r\n\ntwo\r\n", &format!("a\n{long}\nlast without an end")] {
            std::fs::write(&file, text).unwrap();
            let mut got = Vec::new();
            each_line(&file, |l| got.push(l.to_string())).unwrap();
            assert_eq!(got, text.lines().collect::<Vec<_>>());
        }
        std::fs::remove_file(&file).unwrap();
        assert!(each_line(&file, |_| ()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_counts_as_the_file_it_leads_to() {
        let base = std::env::temp_dir().join(format!("wisply-entry-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("links")).unwrap();
        fs::write(base.join("real"), "sixteen letters!").unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("links").join("a")).unwrap();
        assert_eq!(only(&base.join("links")).map(|(_, len)| len), Some(16));
        fs::remove_dir_all(&base).unwrap();
    }
}
