use std::fs::{self, DirEntry, Metadata};
use std::time::UNIX_EPOCH;

/// Size and dates of a file in a folder listing. Windows tells them with the listing, so thousands of files are looked
/// at without opening one. A link counts as the file it leads to.
pub fn entry_meta(entry: &DirEntry) -> Option<Metadata> {
    if entry.file_type().ok()?.is_symlink() { fs::metadata(entry.path()).ok() } else { entry.metadata().ok() }
}

/// When a file changed (seconds since 1970) and how big it is.
pub fn stamp_of(meta: &Metadata) -> Option<(u64, u64)> {
    Some((meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs(), meta.len()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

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
