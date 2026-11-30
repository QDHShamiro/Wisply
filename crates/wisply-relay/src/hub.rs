use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::room_of;

pub const ONLINE_FOR: Duration = Duration::from_secs(40);
const QUEUE_MAX: usize = 64;
const PIPES_MAX: usize = 96;
const PIPE_DEPTH: usize = 64;

pub enum Chunk {
    Data(Vec<u8>),
    End,
}

pub struct Job {
    pub id: u64,
    pub raw: Vec<u8>,
}

#[derive(Default)]
struct Room {
    queue: VecDeque<Job>,
    pipes: HashMap<u64, SyncSender<Chunk>>,
    last_poll: Option<Instant>,
}

pub struct Hub {
    rooms: Mutex<HashMap<String, Room>>,
    ready: Condvar,
    next: AtomicU64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    NoRoom,
    Offline,
    Full,
}

pub enum Push {
    Sent,
    Gone,
}

impl Hub {
    pub fn new(keys: &[String]) -> Self {
        let rooms = keys.iter().map(|k| (room_of(k), Room::default())).collect();
        Self { rooms: Mutex::new(rooms), ready: Condvar::new(), next: AtomicU64::new(1) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Room>> {
        self.rooms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn room_for_key(&self, key: &str) -> Option<String> {
        let room = room_of(key);
        self.lock().contains_key(&room).then_some(room)
    }

    pub fn online(&self, room: &str) -> bool {
        self.lock().get(room).and_then(|r| r.last_poll).is_some_and(|t| t.elapsed() < ONLINE_FOR)
    }

    pub fn submit(&self, room: &str, raw: Vec<u8>) -> Result<(u64, Receiver<Chunk>), Refused> {
        let mut rooms = self.lock();
        let r = rooms.get_mut(room).ok_or(Refused::NoRoom)?;
        if !r.last_poll.is_some_and(|t| t.elapsed() < ONLINE_FOR) {
            return Err(Refused::Offline);
        }
        if r.queue.len() >= QUEUE_MAX || r.pipes.len() >= PIPES_MAX {
            return Err(Refused::Full);
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = sync_channel(PIPE_DEPTH);
        r.pipes.insert(id, tx);
        r.queue.push_back(Job { id, raw });
        drop(rooms);
        self.ready.notify_all();
        Ok((id, rx))
    }

    pub fn forget(&self, room: &str, id: u64) {
        if let Some(r) = self.lock().get_mut(room) {
            r.pipes.remove(&id);
            r.queue.retain(|j| j.id != id);
        }
    }

    pub fn next_job(&self, room: &str, wait: Duration) -> Option<Job> {
        let until = Instant::now() + wait;
        let mut rooms = self.lock();
        loop {
            let r = rooms.get_mut(room)?;
            r.last_poll = Some(Instant::now());
            if let Some(job) = r.queue.pop_front() {
                return Some(job);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            rooms = self.ready.wait_timeout(rooms, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    pub fn push(&self, room: &str, id: u64, data: Vec<u8>, end: bool) -> Push {
        let tx = self.lock().get(room).and_then(|r| r.pipes.get(&id).cloned());
        let Some(tx) = tx else { return Push::Gone };
        if !data.is_empty() && tx.send(Chunk::Data(data)).is_err() {
            self.forget(room, id);
            return Push::Gone;
        }
        if end {
            let _ = tx.send(Chunk::End);
            self.forget(room, id);
        }
        Push::Sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub() -> (Hub, String, String) {
        let key = "x".repeat(40);
        let hub = Hub::new(std::slice::from_ref(&key));
        let room = hub.room_for_key(&key).unwrap();
        (hub, key, room)
    }

    #[test]
    fn a_phone_waits_for_a_pc_that_polled() {
        let (hub, _, room) = hub();
        assert_eq!(hub.submit(&room, b"GET".to_vec()).err(), Some(Refused::Offline));
        assert!(hub.next_job(&room, Duration::from_millis(1)).is_none());
        assert!(hub.online(&room));
        let (id, rx) = hub.submit(&room, b"GET /".to_vec()).unwrap();
        let job = hub.next_job(&room, Duration::from_millis(1)).unwrap();
        assert_eq!((job.id, job.raw.as_slice()), (id, b"GET /".as_slice()));
        assert!(matches!(hub.push(&room, id, b"HTTP".to_vec(), true), Push::Sent));
        assert!(matches!(rx.recv().unwrap(), Chunk::Data(d) if d == b"HTTP"));
        assert!(matches!(rx.recv().unwrap(), Chunk::End));
        assert!(matches!(hub.push(&room, id, b"late".to_vec(), false), Push::Gone));
    }

    #[test]
    fn unknown_keys_and_rooms_get_nothing() {
        let (hub, _, _) = hub();
        assert!(hub.room_for_key(&"y".repeat(40)).is_none());
        assert_eq!(hub.submit("nope", Vec::new()).err(), Some(Refused::NoRoom));
        assert!(matches!(hub.push("nope", 1, Vec::new(), true), Push::Gone));
    }

    #[test]
    fn a_gone_phone_tells_the_pc_to_stop() {
        let (hub, _, room) = hub();
        hub.next_job(&room, Duration::from_millis(1));
        let (id, rx) = hub.submit(&room, Vec::new()).unwrap();
        drop(rx);
        assert!(matches!(hub.push(&room, id, b"x".to_vec(), false), Push::Gone));
    }
}
