//! Loads what the microphone of the window needs, when the user asks for it there.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::thread;

use serde_json::{Value, json};

use super::{Kind, get};

const MB: u64 = 1 << 20;

struct Load {
    busy: bool,
    /// Bytes that were missing when it began.
    size: u64,
    error: String,
}

static LOAD: Mutex<Load> = Mutex::new(Load { busy: false, size: 0, error: String::new() });

fn left(home: &Path, lang: &str) -> u64 {
    get::missing(home, Kind::Asr) + get::talk_missing(home, lang)
}

fn percent(size: u64, left: u64, loaded: u64) -> u64 {
    let open = left.saturating_sub(loaded).min(size);
    ((size - open) * 100).checked_div(size).unwrap_or(0).min(99)
}

/// `words`: the PC can write down what was said. `live`: it also shows the words while the user talks.
pub fn now(home: &Path, lang: &str) -> Value {
    let left = left(home, lang);
    let load = LOAD.lock().unwrap_or_else(PoisonError::into_inner);
    let done = if load.busy { percent(load.size, left, get::loaded(home)) } else { 0 };
    json!({
        "words": get::installed(home, Kind::Asr),
        "live": get::talk_files(home, lang).is_some(),
        "mb": left.div_ceil(MB),
        "busy": load.busy,
        "percent": done,
        "error": load.error,
    })
}

fn load(home: &Path, lang: &str) -> Result<(), String> {
    if !get::installed(home, Kind::Asr) {
        get::run(home, Some(Kind::Asr), &mut |_| {})?;
    }
    if get::talk_missing(home, lang) > 0 { get::get_talk(home, lang, &mut |_| {}) } else { Ok(()) }
}

/// Starts the download, or leaves the running one alone.
pub fn want(home: &Path, lang: &'static str) -> Result<Value, String> {
    {
        let mut slot = LOAD.lock().unwrap_or_else(PoisonError::into_inner);
        if !slot.busy {
            *slot = Load { busy: true, size: left(home, lang), error: String::new() };
            let owner = home.to_path_buf();
            let began = thread::Builder::new().name("speech-get".into()).spawn(move || {
                let error = load(&owner, lang).err().unwrap_or_default();
                let mut slot = LOAD.lock().unwrap_or_else(PoisonError::into_inner);
                (slot.busy, slot.error) = (false, error);
            });
            if let Err(e) = began {
                slot.busy = false;
                return Err(e.to_string());
            }
        }
    }
    Ok(now(home, lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_follows_the_bytes_and_is_full_only_at_the_end() {
        assert_eq!(percent(200, 200, 0), 0);
        assert_eq!(percent(200, 200, 50), 25);
        assert_eq!(percent(200, 60, 10), 75);
        assert_eq!(percent(200, 0, 0), 99, "unpacking still goes on");
        assert_eq!(percent(0, 0, 0), 0);
        assert_eq!(percent(100, 300, 0), 0);
    }

    #[test]
    fn an_empty_home_says_what_is_missing() {
        let home = std::env::temp_dir().join(format!("wisply-speech-{}", std::process::id()));
        let told = now(&home, "de");
        assert_eq!(told["live"], false);
        assert_eq!(told["busy"], false);
        #[cfg(all(windows, target_arch = "x86_64"))]
        assert!(told["mb"].as_u64().is_some_and(|mb| mb > 100), "{told}");
    }
}
