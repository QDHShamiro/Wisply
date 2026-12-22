//! Where to search: the project of `--dir` or of the current folder. A question asked outside of any project goes to
//! the one it names, never through a whole home folder.

use std::env;
use std::path::{Path, PathBuf};

use wisply_core::Fail;

use super::Ask;
use super::search::{self, Search};
use crate::daemon::memory::code;

/// Known projects named in the hint.
const KNOWN: usize = 6;
/// A shorter folder name is an everyday word too often.
const NAME_CHARS: usize = 4;

#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    pub root: PathBuf,
    /// The caller stands somewhere else, so the reply says where its paths start.
    pub other: bool,
}

impl Place {
    pub fn told(&self, text: &str) -> String {
        if self.other { format!("in {}:\n{text}", slashed(&self.root)) } else { text.to_string() }
    }
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn find(home: &Path, ask: &Ask) -> Result<Place, Fail> {
    let base = match &ask.dir {
        Some(dir) => PathBuf::from(dir),
        None => env::current_dir().map_err(|e| Fail::new(format!("no current folder ({e})")))?,
    };
    if !base.is_dir() {
        return Err(Fail::hint(format!("{} is not a folder", base.display()), "wisply scout help"));
    }
    match wisply_memory::root_of(&base) {
        Some(root) => Ok(Place { root, other: false }),
        None if ask.dir.is_some() => Ok(Place { root: base, other: false }),
        None => choose(base, home.parent(), &ask.question, &code::recent(home)),
    }
}

/// The question has the name of the project's folder as a word, or as a part of one (`sculta-core`).
fn names(question: &str, root: &Path) -> bool {
    let Some(name) = root.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return false };
    let question = question.to_lowercase();
    let word = |c: char| !c.is_alphanumeric() && !"-_".contains(c);
    let says = question.split(word).any(|w| w == name || w.split(['-', '_']).any(|part| part == name));
    says && name.chars().count() >= NAME_CHARS && !search::is_common(&name)
}

/// For a folder that is no project. `user` is the home folder of the user, where a search would never end.
pub(super) fn choose(base: PathBuf, user: Option<&Path>, question: &str, known: &[PathBuf]) -> Result<Place, Fail> {
    let low = |path: &Path| slashed(path).to_lowercase();
    let named = known.iter().find(|root| names(question, root));
    let here = |root: &PathBuf| root.file_name().is_some_and(|n| low(&base).contains(&low(Path::new(n))));
    let other = |root: &PathBuf| Ok(Place { root: root.clone(), other: true });
    if let Some(root) = named.filter(|root| !here(root)) {
        return other(root);
    }
    if user.is_none_or(|user| low(user) != low(&base)) && Search::new(&base).is_some() {
        return Ok(Place { root: base, other: false });
    }
    if let Some(root) = named {
        return other(root);
    }
    let used: Vec<String> = known.iter().take(KNOWN).map(|root| slashed(root)).collect();
    let used = if used.is_empty() { String::new() } else { format!("; used lately: {}", used.join(", ")) };
    Err(Fail::hint(
        format!("{} is no project with code", base.display()),
        format!("wisply scout --dir <project folder> \"<question>\"{used}"),
    ))
}
