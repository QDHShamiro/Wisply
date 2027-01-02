//! The projects that were made or opened last, one path per line, newest
//! first. The Wisply window lists them on its page Videos.

use std::path::{Path, PathBuf};

const KEEP: usize = 40;

fn file() -> Option<PathBuf> {
    Some(motion_media::fetch::home()?.join("recent.txt"))
}

fn with(old: &str, path: &str) -> String {
    let rest = old.lines().filter(|l| !l.is_empty() && *l != path);
    std::iter::once(path).chain(rest).take(KEEP).collect::<Vec<_>>().join("\n")
}

/// Puts a project on top of the list. A list that cannot be written is no
/// reason to stop the work.
pub fn note(project: &Path) {
    let Some((list, path)) = file().zip(std::path::absolute(project).ok()) else { return };
    let old = std::fs::read_to_string(&list).unwrap_or_default();
    let new = with(&old, &path.to_string_lossy());
    if new != old {
        let _ = list.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(list, new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_is_on_top_once() {
        assert_eq!(with("", "a"), "a");
        assert_eq!(with("b\na\nc", "a"), "a\nb\nc");
        let long = (0..60).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
        assert_eq!(with(&long, "x").lines().count(), KEEP);
    }
}
