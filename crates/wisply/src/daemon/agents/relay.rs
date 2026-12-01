use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig};
use wisply_proto::random_token;

use crate::daemon::config;

const KEY_FILE: &str = "relay.key";
const POLL_WAIT: Duration = Duration::from_secs(40);
const PUSH_WAIT: Duration = Duration::from_secs(30);
const LOCAL_WAIT: Duration = Duration::from_secs(120);
const CHUNK: usize = 256 * 1024;
const JOBS_MAX: usize = 48;
const BACKOFF_MAX: u64 = 30;
const BODY_LIMIT: u64 = 64 * 1024 * 1024;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(POLL_WAIT))
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static STATE: Mutex<String> = Mutex::new(String::new());

fn key_path(home: &Path) -> PathBuf {
    home.join("agents").join(KEY_FILE)
}

pub fn key(home: &Path) -> Option<String> {
    fs::read_to_string(key_path(home)).ok().map(|k| k.trim().to_string()).filter(|k| k.len() >= 32)
}

pub fn ensure_key(home: &Path) -> Result<String, String> {
    if let Some(k) = key(home) {
        return Ok(k);
    }
    let k = random_token().map_err(|e| e.to_string())?;
    let path = key_path(home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&path, &k).map_err(|e| e.to_string())?;
    Ok(k)
}

pub fn base(home: &Path) -> Option<String> {
    let url = config::text(&config::load(home), "phone_relay");
    let url = url.trim().trim_end_matches('/');
    (url.starts_with("https://") || url.starts_with("http://127.0.0.1")).then(|| url.to_string())
}

pub fn phone_url(home: &Path) -> Option<String> {
    Some(format!("{}/r/{}", base(home)?, wisply_relay::room_of(&key(home)?)))
}

pub fn state() -> String {
    STATE.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn note(text: &str) {
    *STATE.lock().unwrap_or_else(PoisonError::into_inner) = text.to_string();
}

pub fn stop() {
    if let Some(flag) = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).take() {
        flag.store(true, Ordering::SeqCst);
    }
    note("");
}

pub fn start(home: &Path, port: u16) {
    let (Some(base), Some(key)) = (base(home), key(home)) else { return };
    let mut slot = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.is_some() {
        return;
    }
    let flag = Arc::new(AtomicBool::new(false));
    *slot = Some(Arc::clone(&flag));
    let local = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let _ = thread::Builder::new().name("phone-relay".into()).spawn(move || poll(&base, &key, local, &flag));
}

fn poll(base: &str, key: &str, local: SocketAddr, stop: &AtomicBool) {
    let jobs = Arc::new(AtomicUsize::new(0));
    let auth = format!("Bearer {key}");
    let mut backoff = 1;
    note(&format!("connecting to {base}"));
    while !stop.load(Ordering::SeqCst) {
        let res = AGENT.get(format!("{base}/pc/next")).header("Authorization", &auth).call();
        match res {
            Ok(mut r) if r.status() == 200 => {
                backoff = 1;
                note(&format!("online via {base}"));
                let id = r.headers().get("x-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                let raw = r.body_mut().with_config().limit(BODY_LIMIT).read_to_vec().unwrap_or_default();
                if id.is_empty() || jobs.load(Ordering::SeqCst) >= JOBS_MAX {
                    continue;
                }
                jobs.fetch_add(1, Ordering::SeqCst);
                let (base, auth, mine) = (base.to_string(), auth.clone(), Arc::clone(&jobs));
                let spawned = thread::Builder::new().name("phone-relay-job".into()).spawn(move || {
                    job(&base, &auth, &id, &raw, local);
                    mine.fetch_sub(1, Ordering::SeqCst);
                });
                if spawned.is_err() {
                    jobs.fetch_sub(1, Ordering::SeqCst);
                }
            }
            Ok(r) if r.status() == 204 => {
                backoff = 1;
                note(&format!("online via {base}"));
            }
            Ok(r) => {
                note(&format!("relay said {} (is this PC key in the relay keys file?)", r.status().as_u16()));
                nap(stop, backoff);
                backoff = (backoff * 2).min(BACKOFF_MAX);
            }
            Err(e) => {
                note(&format!("relay not reachable: {e}"));
                nap(stop, backoff);
                backoff = (backoff * 2).min(BACKOFF_MAX);
            }
        }
    }
}

fn nap(stop: &AtomicBool, secs: u64) {
    for _ in 0..secs * 10 {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn push(base: &str, auth: &str, id: &str, data: &[u8], end: bool) -> bool {
    let req = AGENT
        .post(format!("{base}/pc/data/{id}"))
        .header("Authorization", auth)
        .header("X-End", if end { "1" } else { "0" })
        .config()
        .timeout_global(Some(PUSH_WAIT))
        .build();
    req.send(data).is_ok_and(|r| r.status() == 200)
}

fn job(base: &str, auth: &str, id: &str, raw: &[u8], local: SocketAddr) {
    let Ok(mut conn) = TcpStream::connect_timeout(&local, Duration::from_secs(3)) else {
        let body = "{\"error\":\"wisply phone API is off\"}";
        let reply = format!(
            "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        push(base, auth, id, reply.as_bytes(), true);
        return;
    };
    let _ = conn.set_read_timeout(Some(LOCAL_WAIT));
    if conn.write_all(raw).and_then(|()| conn.flush()).is_err() {
        push(base, auth, id, b"", true);
        return;
    }
    let mut buf = vec![0u8; CHUNK];
    loop {
        match conn.read(&mut buf) {
            Ok(0) | Err(_) => {
                push(base, auth, id, b"", true);
                return;
            }
            Ok(n) => {
                if !push(base, auth, id, &buf[..n], false) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;

    use wisply_relay::hub::Hub;
    use wisply_relay::serve;

    use super::*;

    fn fetch(addr: SocketAddr, raw: &str) -> String {
        let mut c = TcpStream::connect(addr).unwrap();
        c.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        let _ = c.read_to_string(&mut out);
        out
    }

    #[test]
    fn a_phone_request_goes_through_the_relay_to_the_local_api_and_back() {
        let pc = TcpListener::bind("127.0.0.1:0").unwrap();
        let local = pc.local_addr().unwrap();
        thread::spawn(move || {
            for mut c in pc.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = c.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let body =
                    if head.starts_with("GET /v1/status ") && head.contains("Bearer phone") { "yes" } else { "no" };
                let _ = c.write_all(
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                        .as_bytes(),
                );
            }
        });
        let key = "k".repeat(64);
        let relay = TcpListener::bind("127.0.0.1:0").unwrap();
        let raddr = relay.local_addr().unwrap();
        let hub = Arc::new(Hub::new(std::slice::from_ref(&key)));
        thread::spawn(move || serve::run(&relay, &hub));
        let base = format!("http://{raddr}");
        let flag = Arc::new(AtomicBool::new(false));
        let (b, k, f) = (base.clone(), key.clone(), Arc::clone(&flag));
        thread::spawn(move || poll(&b, &k, local, &f));
        let room = wisply_relay::room_of(&key);
        let mut answer = String::new();
        for _ in 0..50 {
            answer = fetch(raddr, &format!("GET /r/{room}/v1/status HTTP/1.1\r\nAuthorization: Bearer phone\r\n\r\n"));
            if !answer.contains("pc offline") {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        flag.store(true, Ordering::SeqCst);
        assert!(answer.starts_with("HTTP/1.1 200 OK") && answer.ends_with("yes"), "{answer}");
        let wrong = fetch(raddr, "GET /pc/next HTTP/1.1\r\nAuthorization: Bearer nope\r\n\r\n");
        assert!(wrong.starts_with("HTTP/1.1 401"), "{wrong}");
    }
}
