use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;

use crate::ROOM_LEN;
use crate::hub::{Chunk, Hub, Push, Refused};
use crate::wire::{self, Request};

const POLL_WAIT: Duration = Duration::from_secs(25);
const FIRST_WAIT: Duration = Duration::from_secs(30);
const IDLE_WAIT: Duration = Duration::from_secs(150);
const READ_WAIT: Duration = Duration::from_secs(30);
const WRITE_WAIT: Duration = Duration::from_secs(30);
const CONNS_MAX: usize = 512;
const DENY_NAP: Duration = Duration::from_millis(400);

pub fn run(listener: &TcpListener, hub: &Arc<Hub>) {
    let live = Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming().flatten() {
        if live.load(Ordering::SeqCst) >= CONNS_MAX {
            continue;
        }
        live.fetch_add(1, Ordering::SeqCst);
        let (hub, mine) = (Arc::clone(hub), Arc::clone(&live));
        let spawned = thread::Builder::new().name("relay-conn".into()).spawn(move || {
            one(&hub, conn);
            mine.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            live.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn one(hub: &Hub, mut conn: TcpStream) {
    let _ = conn.set_read_timeout(Some(READ_WAIT));
    let _ = conn.set_write_timeout(Some(WRITE_WAIT));
    let out = match wire::read(&mut conn) {
        Ok(req) => route(hub, &req, &mut conn),
        Err(code) => Some(wire::json(code, "{\"error\":\"bad request\"}")),
    };
    if let Some(bytes) = out {
        let _ = conn.write_all(&bytes);
        let _ = conn.flush();
    }
}

fn route(hub: &Hub, req: &Request, conn: &mut TcpStream) -> Option<Vec<u8>> {
    let path = req.target.split('?').next().unwrap_or("");
    if path == "/health" {
        return Some(wire::response(200, &[("Content-Type", "text/plain".into())], b"ok"));
    }
    if let Some(rest) = req.target.strip_prefix("/r/") {
        return phone(hub, req, rest, conn);
    }
    let Some(room) = req.bearer().and_then(|k| hub.room_for_key(k)) else {
        thread::sleep(DENY_NAP);
        return Some(wire::json(401, "{\"error\":\"unauthorized\"}"));
    };
    match (req.method.as_str(), path) {
        ("GET", "/pc/next") => Some(match hub.next_job(&room, POLL_WAIT) {
            Some(job) => wire::response(
                200,
                &[("Content-Type", "application/octet-stream".into()), ("X-Id", job.id.to_string())],
                &job.raw,
            ),
            None => wire::response(204, &[], b""),
        }),
        ("POST", p) if p.starts_with("/pc/data/") => {
            let Ok(id) = p["/pc/data/".len()..].parse::<u64>() else {
                return Some(wire::json(400, "{\"error\":\"bad id\"}"));
            };
            let end = req.header("x-end").is_some_and(|v| v == "1");
            Some(match hub.push(&room, id, req.body.clone(), end) {
                Push::Sent => wire::response(200, &[], b""),
                Push::Gone => wire::json(410, "{\"error\":\"phone gone\"}"),
            })
        }
        _ => Some(wire::json(404, "{\"error\":\"not found\"}")),
    }
}

fn split_room(rest: &str) -> Option<(&str, String)> {
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (room, tail) = rest.split_at(cut);
    if room.len() != ROOM_LEN || !room.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let target = match tail.chars().next() {
        Some('/') => tail.to_string(),
        _ => format!("/{tail}"),
    };
    Some((room, target))
}

fn phone(hub: &Hub, req: &Request, rest: &str, conn: &mut TcpStream) -> Option<Vec<u8>> {
    let Some((room, target)) = split_room(rest) else {
        return Some(wire::json(404, "{\"error\":\"not found\"}"));
    };
    let (id, rx) = match hub.submit(room, req.forward(&target)) {
        Ok(pair) => pair,
        Err(Refused::NoRoom) => return Some(wire::json(404, "{\"error\":\"not found\"}")),
        Err(Refused::Offline) => return Some(wire::json(503, "{\"error\":\"pc offline\"}")),
        Err(Refused::Full) => return Some(wire::json(429, "{\"error\":\"busy\"}")),
    };
    let mut wait = FIRST_WAIT;
    let mut wrote = false;
    loop {
        match rx.recv_timeout(wait) {
            Ok(Chunk::Data(bytes)) => {
                wrote = true;
                wait = IDLE_WAIT;
                if conn.write_all(&bytes).and_then(|()| conn.flush()).is_err() {
                    break;
                }
            }
            Ok(Chunk::End) => break,
            Err(RecvTimeoutError::Timeout) if !wrote => {
                hub.forget(room, id);
                return Some(wire::json(504, "{\"error\":\"pc slow\"}"));
            }
            Err(_) => break,
        }
    }
    hub.forget(room, id);
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_is_cut_off_the_target() {
        let room = "a".repeat(ROOM_LEN);
        assert_eq!(split_room(&format!("{room}/v1/agents?x=1")), Some((room.as_str(), "/v1/agents?x=1".into())));
        assert_eq!(split_room(&format!("{room}?x")), Some((room.as_str(), "/?x".into())));
        assert_eq!(split_room(&room), Some((room.as_str(), "/".into())));
        assert_eq!(split_room("zz/v1"), None);
        assert_eq!(split_room(&format!("{}/v1", "g".repeat(ROOM_LEN))), None);
    }
}
