use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use ureq::tls::{RootCerts, TlsConfig};

use super::{Event, ics};
use crate::daemon::config;

const FRESH: Duration = Duration::from_secs(15 * 60);
const WAIT: Duration = Duration::from_secs(8);
const BODY_MAX: u64 = 5 * 1024 * 1024;
const FEEDS_MAX: usize = 8;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(WAIT))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

pub fn parse_feeds(text: &str) -> Vec<(String, String)> {
    text.split(',')
        .filter_map(|pair| pair.split_once('='))
        .map(|(n, u)| (n.trim().to_string(), u.trim().to_string()))
        .filter(|(n, u)| {
            !n.is_empty()
                && n.len() <= 24
                && !u.is_empty()
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .take(FEEDS_MAX)
        .collect()
}

fn cache(home: &Path, name: &str) -> PathBuf {
    home.join("plan-feeds").join(format!("{name}.ics"))
}

fn age(path: &Path) -> Option<Duration> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    SystemTime::now().duration_since(modified).ok()
}

fn local_path(url: &str) -> Option<PathBuf> {
    if url.starts_with("https://") || url.starts_with("http://") {
        return None;
    }
    let path = url.strip_prefix("file:///").or_else(|| url.strip_prefix("file://")).unwrap_or(url);
    Some(PathBuf::from(path))
}

fn download(url: &str) -> Option<String> {
    let mut resp = AGENT.get(url).call().ok()?;
    if resp.status().as_u16() != 200 {
        return None;
    }
    resp.body_mut().with_config().limit(BODY_MAX).read_to_string().ok()
}

fn refresh(home: &Path, name: &str, url: &str) -> Option<String> {
    let body = download(url).filter(|b| b.contains("BEGIN:VCALENDAR"))?;
    let path = cache(home, name);
    let _ = wisply_core::save(&path, &body);
    Some(body)
}

fn fetch(home: &Path, name: &str, url: &str) -> Option<String> {
    if let Some(path) = local_path(url) {
        return std::fs::read_to_string(path).ok();
    }
    let path = cache(home, name);
    let held = std::fs::read_to_string(&path).ok();
    match (&held, age(&path)) {
        (Some(_), Some(a)) if a < FRESH => held,
        (Some(_), _) => {
            let (home, name, url) = (home.to_path_buf(), name.to_string(), url.to_string());
            std::thread::spawn(move || {
                let _ = refresh(&home, &name, &url);
            });
            held
        }
        _ => refresh(home, name, url),
    }
}

pub fn load_feeds(home: &Path) -> Vec<Event> {
    let cfg = config::load(home);
    let mut out = Vec::new();
    for (name, url) in parse_feeds(&config::text(&cfg, "calendar_feeds")) {
        if let Some(body) = fetch(home, &name, &url) {
            out.extend(ics::parse(&body, &name));
        }
    }
    out
}
