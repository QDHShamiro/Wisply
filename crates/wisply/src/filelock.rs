//! A file lock with a time limit that waits in line instead of polling.

use std::fs::File;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

/// Locks `file`, or gives up with None when other holders keep it longer than `wait`.
/// A free lock is taken at once. Otherwise a helper thread waits for it with a blocking lock, which the system hands on
/// in turn, so a writer that comes straight back cannot starve the others the way polling with try_lock and sleep did.
/// After a timeout that thread takes the lock once and lets it go; it ends with the process at the latest.
pub fn within(file: File, wait: Duration) -> Option<File> {
    if file.try_lock().is_ok() {
        return Some(file);
    }
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if file.lock().is_ok() {
            let _ = tx.send(file);
        }
    });
    rx.recv_timeout(wait).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::time::Instant;

    fn open(path: &std::path::Path) -> File {
        OpenOptions::new().create(true).truncate(false).read(true).write(true).open(path).unwrap()
    }

    #[test]
    fn a_held_lock_times_out_and_a_freed_one_is_taken() {
        let path = std::env::temp_dir().join(format!("wisply-filelock-{}", std::process::id()));
        let held = within(open(&path), Duration::from_secs(1)).unwrap();
        let start = Instant::now();
        assert!(within(open(&path), Duration::from_millis(150)).is_none());
        assert!(start.elapsed() >= Duration::from_millis(150));
        let waiter = {
            let path = path.clone();
            thread::spawn(move || within(open(&path), Duration::from_secs(5)).is_some())
        };
        thread::sleep(Duration::from_millis(100));
        drop(held);
        assert!(waiter.join().unwrap());
        let _ = fs::remove_file(&path);
    }
}
