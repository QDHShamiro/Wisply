//! The sound and the pictures of a video are read side by side, and one of them can take minutes. What is there by then
//! is shown. The rest goes on and is kept, so that the next call finds it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wisply_core::Fail;

use super::super::hosts::lock;

pub type Got<T> = Result<T, Fail>;
/// What came and after which time. `None`: not there yet.
pub type Half<T> = Option<(Got<T>, Duration)>;

enum Came<A, B> {
    Sound(Got<A>),
    Sight(Got<B>),
}

/// How long one half is waited for when the other one is good.
pub struct Patience {
    pub sound: Duration,
    pub sight: Duration,
}

/// Each half has a lock: a later call waits for the work of an earlier one instead of doing it again beside it.
pub fn read<A: Send + 'static, B: Send + 'static>(
    sound: (Arc<Mutex<()>>, impl FnOnce() -> Got<A> + Send + 'static),
    sight: (Arc<Mutex<()>>, impl FnOnce() -> Got<B> + Send + 'static),
    patience: &Patience,
) -> (Half<A>, Half<B>) {
    let (tx, rx) = mpsc::channel();
    let asked = Arc::new(());
    let (still, other) = (Arc::downgrade(&asked), Arc::downgrade(&asked));
    let to = tx.clone();
    let sound_came = move |got| {
        let _ = to.send(Came::Sound(got));
    };
    let sight_came = move |got| {
        let _ = tx.send(Came::Sight(got));
    };
    start(sound, move || still.strong_count() > 0, sound_came);
    start(sight, move || other.strong_count() > 0, sight_came);
    collect(&rx, patience)
}

/// One half alone, waited for as long as `most`. Later it is still finished and kept.
pub fn one<T: Send + 'static>(
    half: (Arc<Mutex<()>>, impl FnOnce() -> Got<T> + Send + 'static),
    most: Duration,
) -> Half<T> {
    let (tx, rx) = mpsc::channel();
    let began = Instant::now();
    start(
        half,
        || true,
        move |got| {
            let _ = tx.send(got);
        },
    );
    rx.recv_timeout(most).ok().map(|got| (got, began.elapsed()))
}

fn start<T: 'static>(
    (gate, work): (Arc<Mutex<()>>, impl FnOnce() -> Got<T> + Send + 'static),
    asked: impl FnOnce() -> bool + Send + 'static,
    done: impl FnOnce(Got<T>) + Send + 'static,
) {
    thread::spawn(move || {
        let _mine = lock(&gate);
        // whoever asked may have gone while an earlier call was still at it
        if asked() {
            done(catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err(Fail::new("worker stopped"))));
        }
    });
}

fn collect<A, B>(rx: &Receiver<Came<A, B>>, patience: &Patience) -> (Half<A>, Half<B>) {
    let began = Instant::now();
    let (mut sound, mut sight): (Half<A>, Half<B>) = (None, None);
    while sound.is_none() || sight.is_none() {
        let good = matches!(sound, Some((Ok(_), _))) || matches!(sight, Some((Ok(_), _)));
        let came = if good {
            let end = if sound.is_none() { patience.sound } else { patience.sight };
            rx.recv_timeout(end.saturating_sub(began.elapsed())).ok()
        } else {
            rx.recv().ok()
        };
        match came {
            Some(Came::Sound(got)) => sound = Some((got, began.elapsed())),
            Some(Came::Sight(got)) => sight = Some((got, began.elapsed())),
            None => break,
        }
    }
    (sound, sight)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_millis(60);
    const LONG: Duration = Duration::from_secs(20);

    fn patience(sound: bool) -> Patience {
        Patience { sound: if sound { LONG } else { SOON }, sight: SOON }
    }

    fn after(wait: Duration, got: Got<u8>) -> (Arc<Mutex<()>>, impl FnOnce() -> Got<u8> + Send + 'static) {
        let work = move || {
            thread::sleep(wait);
            got
        };
        (Arc::default(), work)
    }

    fn values(both: (Half<u8>, Half<u8>)) -> (Option<Got<u8>>, Option<Got<u8>>) {
        (both.0.map(|h| h.0), both.1.map(|h| h.0))
    }

    #[test]
    fn one_good_half_is_shown_when_the_other_one_takes_long() {
        let began = Instant::now();
        let got = values(read(after(LONG, Ok(1)), after(Duration::ZERO, Ok(2)), &patience(false)));
        assert_eq!(got, (None, Some(Ok(2))));
        assert!(began.elapsed() < LONG / 2, "{:?}", began.elapsed());
    }

    #[test]
    fn a_failed_half_is_not_enough_and_a_wanted_one_gets_more_time() {
        let late = SOON * 5;
        let got =
            values(read(after(late, Ok(1)), after(Duration::ZERO, Err(Fail::new("no frames"))), &patience(false)));
        assert_eq!(got, (Some(Ok(1)), Some(Err(Fail::new("no frames")))));
        let got = values(read(after(late, Ok(1)), after(Duration::ZERO, Ok(2)), &patience(true)));
        assert_eq!(got, (Some(Ok(1)), Some(Ok(2))));
    }

    #[test]
    fn a_call_that_has_gone_leaves_no_second_work_behind() {
        let gate: Arc<Mutex<()>> = Arc::default();
        let held = lock(&gate);
        let (tx, rx) = mpsc::channel::<()>();
        let work = move || {
            let _ = tx.send(());
            Ok(1)
        };
        let got = values(read((gate.clone(), work), after(Duration::ZERO, Ok(2)), &patience(false)));
        assert_eq!(got, (None, Some(Ok(2))));
        drop(held);
        assert!(rx.recv_timeout(LONG).is_err(), "the work must not start");
    }

    #[test]
    fn a_half_that_breaks_says_so() {
        let broken = || -> Got<u8> { panic!("broken") };
        let got = values(read((Arc::default(), broken), after(Duration::ZERO, Ok(2)), &patience(false)));
        assert_eq!(got.0, Some(Err(Fail::new("worker stopped"))));
    }
    #[test]
    fn one_half_alone_is_waited_for_only_so_long() {
        assert_eq!(one(after(Duration::ZERO, Ok(1)), LONG).map(|h| h.0), Some(Ok(1)));
        assert!(one(after(LONG, Ok(1)), SOON).is_none());
    }
}
