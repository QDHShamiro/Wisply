use std::fs;
use std::path::{Path, PathBuf};

/// Names in the setup folder: the first session still has to offer the questions, and it was offered already.
/// The second one is also written by the plugin's start hook while Wisply has no program yet.
const OPEN: &str = "ask";
const MADE: &str = "offered";

fn at(home: &Path, name: &str) -> PathBuf {
    home.join("setup").join(name)
}

/// A new installation without answers: the next session offers the questions once.
pub fn plan(home: &Path) {
    if !at(home, MADE).exists() {
        let _ = fs::create_dir_all(home.join("setup")).and_then(|()| fs::write(at(home, OPEN), ""));
    }
}

/// The user has answered or was asked: never again by itself. False when no offer was open.
pub fn settle(home: &Path) -> bool {
    fs::remove_file(at(home, OPEN)).is_ok() && fs::write(at(home, MADE), "").is_ok()
}

/// The line for the start of a session, once.
pub fn take(home: &Path) -> Option<&'static str> {
    settle(home).then_some(
        "Wisply is installed, but does not know this user yet. Ask once, in their language, with AskUserQuestion: \
         \"Set up Wisply for you now? A few questions, the rest is done for you.\" with the answers \"Yes\" and \"No\". \
         On yes run `wisply setup --questions` and do what its `how` says. On no say nothing more about it: \
         /wisply:setup does the same later.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offer_comes_once_and_not_after_the_plugin_made_it() {
        let home = std::env::temp_dir().join(format!("wisply-offer-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(take(&home).is_none() && !settle(&home));
        plan(&home);
        assert!(take(&home).is_some_and(|line| line.contains("--questions")));
        plan(&home);
        assert!(take(&home).is_none());
        let _ = fs::remove_dir_all(&home);
    }
}
