use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use super::super::local::get;
use super::vosk::{Model, Recognizer};

const KEEP: Duration = Duration::from_secs(180);
const SHOW_EVERY: Duration = Duration::from_millis(200);
/// How much sound from before the first word goes along, half a second.
const BEFORE: usize = 16_000;
const GERMAN: u16 = 0x07;
const PRIMARY: u16 = 0x3FF;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

struct Ears {
    free: Recognizer,
    _model: Model,
}

static EARS: Mutex<Option<Ears>> = Mutex::new(None);
static USES: AtomicU64 = AtomicU64::new(0);

pub enum Piece {
    Live(String),
    Sentence(String, Vec<u8>),
}

pub fn lang() -> &'static str {
    if unsafe { GetUserDefaultUILanguage() } & PRIMARY == GERMAN { "de" } else { "en" }
}

pub fn ready(home: &Path) -> bool {
    get::talk_files(home, lang()).is_some()
}

fn open(home: &Path) -> Result<Ears, String> {
    let (dll, dir) = get::talk_files(home, lang()).ok_or("the speech model is not installed")?;
    let model = Model::open(&dll, &dir)?;
    let free = model.listen().ok_or("the speech model does not start")?;
    Ok(Ears { free, _model: model })
}

fn close_later() {
    let mine = USES.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = thread::Builder::new().name("go-ears".into()).spawn(move || {
        thread::sleep(KEEP);
        if USES.load(Ordering::SeqCst) == mine {
            EARS.lock().unwrap_or_else(PoisonError::into_inner).take();
        }
    });
}

/// Hears until the sound ends, word by word and then sentence by sentence.
pub fn dictate(home: &Path, blocks: &mpsc::Receiver<Vec<u8>>, take: &mut impl FnMut(Piece)) -> Result<(), String> {
    let mut slot = EARS.lock().unwrap_or_else(PoisonError::into_inner);
    let ears = match slot.as_mut() {
        Some(ears) => ears,
        None => slot.insert(open(home)?),
    };
    let (mut pcm, mut shown) = (Vec::new(), Instant::now());
    while let Ok(block) = blocks.recv() {
        pcm.extend_from_slice(&block);
        if ears.free.feed(&block) {
            let said = ears.free.sentence();
            if said.is_empty() {
                pcm.drain(..pcm.len().saturating_sub(BEFORE));
            } else {
                take(Piece::Sentence(said, std::mem::take(&mut pcm)));
            }
        } else if shown.elapsed() >= SHOW_EVERY {
            shown = Instant::now();
            take(Piece::Live(ears.free.so_far()));
        }
    }
    let said = ears.free.done();
    if !said.is_empty() {
        take(Piece::Sentence(said, pcm));
    }
    close_later();
    Ok(())
}
