use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_memory::VEC_DIM;

use super::super::config;
use super::super::local::{self, Kind};

const QUERY_PREFIX: &str = "Instruct: Given a question, find the notes that answer it\nQuery: ";
const EMBED_CHARS: usize = 1200;
const PROBE_LOCAL: Duration = Duration::from_millis(1500);
const PROBE_REMOTE: Duration = Duration::from_secs(3);
const RECHECK: Duration = Duration::from_secs(60);
const BACKOFF: Duration = Duration::from_secs(30);
const OWN_MODEL: &str = "embed";
const OWN_WAIT: Duration = Duration::from_secs(4);
/// One note at a time: the own server has two slots, so the index fills one and a question always finds the other.
const OWN_BATCH: usize = 1;
pub const OWN_HINT: &str = "wisply local get --only embed";
const LOCAL_HOSTS: &[&str] = &["127.0.0.1", "localhost", "[::1]"];

struct State {
    probed: Option<(Instant, String, bool)>,
    down: Option<(Instant, String)>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { probed: None, down: None }));
static AGENT: LazyLock<ureq::Agent> =
    LazyLock::new(|| ureq::Agent::config_builder().http_status_as_error(true).build().into());

fn api(home: &Path) -> Option<(String, String)> {
    let cfg = config::load(home);
    let base = config::text(&cfg, "memory_api");
    let model = config::text(&cfg, "memory_api_embed");
    let base = base.trim_end_matches('/');
    let base = base.strip_suffix("/v1").unwrap_or(base);
    (!base.is_empty() && !model.is_empty()).then(|| (base.to_string(), model))
}

/// How recall finds notes right now, for `doctor`.
#[derive(Debug, PartialEq, Eq)]
pub enum Search {
    /// By meaning, through the named model.
    Meaning(String),
    /// Words only, the text says what is missing.
    Words(String),
    /// Words only while the named game runs: the own model pauses for it.
    Paused(String),
}

pub fn search_mode(home: &Path) -> Search {
    let set = api(home);
    if let Some((base, model)) = &set
        && reachable(base)
    {
        return Search::Meaning(format!("{model} at {}", shown(base)));
    }
    let away = set.as_ref().map(|(base, _)| format!(", {} is not reachable", shown(base))).unwrap_or_default();
    if !local::get::installed(home, Kind::Embed) {
        return Search::Words(format!("Wisply's own model is not loaded{away}"));
    }
    match local::paused_by(home) {
        Some(game) => Search::Paused(game),
        None => Search::Meaning(format!("Wisply's own model, started when recall needs it{away}")),
    }
}

fn local(base: &str) -> bool {
    let host = base.split("://").nth(1).unwrap_or(base).split(['/', ':']).next().unwrap_or("");
    LOCAL_HOSTS.contains(&host) || base.contains("://[::1]")
}

fn probe(base: &str) -> bool {
    let wait = if local(base) { PROBE_LOCAL } else { PROBE_REMOTE };
    AGENT.get(format!("{base}/v1/models")).config().timeout_global(Some(wait)).build().call().is_ok()
}

fn reachable(base: &str) -> bool {
    let fresh =
        STATE.lock().ok().and_then(|s| s.probed.clone()).filter(|(at, b, _)| b == base && at.elapsed() < RECHECK);
    if let Some((_, _, ok)) = fresh {
        return ok;
    }
    let ok = probe(base);
    if let Ok(mut s) = STATE.lock() {
        s.probed = Some((Instant::now(), base.to_string(), ok));
    }
    ok
}

fn own(home: &Path, wait: Duration) -> Option<String> {
    if !local::get::installed(home, Kind::Embed) {
        return None;
    }
    let (send, recv) = std::sync::mpsc::channel();
    let owner = home.to_path_buf();
    let start = move || {
        let _ = send.send(local::ensure(&owner, Kind::Embed).ok());
    };
    std::thread::Builder::new().name("embed-start".into()).spawn(start).ok()?;
    recv.recv_timeout(wait).ok().flatten()
}

/// Decided without starting anything: a model that is still starting must not turn a small batch into a big one.
pub fn batch(home: &Path, most: usize) -> usize {
    let remote = api(home).is_some_and(|(base, _)| reachable(&base));
    if remote { most } else { OWN_BATCH.min(most) }
}

fn target(home: &Path, wait: Duration) -> Option<(String, String, bool)> {
    if let Some((base, model)) = api(home)
        && reachable(&base)
    {
        return Some((base, model, false));
    }
    own(home, wait).map(|url| (url, OWN_MODEL.to_string(), true))
}

fn reason(err: &ureq::Error) -> String {
    match err {
        ureq::Error::StatusCode(503) => "the model is paused".into(),
        ureq::Error::StatusCode(code) => format!("the model answered {code}"),
        ureq::Error::Timeout(_) => "the model did not answer in time".into(),
        _ => "the model is not reachable".into(),
    }
}

fn normalized(raw: &Value) -> Option<Vec<f32>> {
    let mut v: Vec<f32> = raw.as_array()?.iter().take(VEC_DIM).map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
    if v.len() != VEC_DIM {
        return None;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter_mut().for_each(|x| *x /= norm);
    Some(v)
}

fn shown(base: &str) -> &str {
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    let host = rest.split('/').next().unwrap_or(rest);
    host.rsplit_once('@').map_or(host, |(_, h)| h)
}

pub fn status(home: &Path) -> String {
    let ours = local::get::installed(home, Kind::Embed);
    let Some((base, model)) = api(home) else {
        return if ours {
            "Wisply's own model, started when recall needs it (wisply local)".into()
        } else {
            format!(
                "none set, recall finds words only ({OWN_HINT}, or wisply config memory_api <url>, memory_api_embed <model>)"
            )
        };
    };
    let at = format!("{model} at {}", shown(&base));
    if let Some((until, why)) = STATE.lock().ok().and_then(|s| s.down.clone())
        && Instant::now() < until
    {
        return format!("{at}: {why}");
    }
    if reachable(&base) {
        format!("{at}: ready")
    } else if ours {
        format!("{at}: not reachable, Wisply's own model steps in (wisply local)")
    } else {
        format!("{at}: not reachable ({OWN_HINT} loads Wisply's own)")
    }
}

pub fn ready(home: &Path) -> bool {
    let down = STATE.lock().ok().and_then(|s| s.down.clone()).is_some_and(|(until, _)| Instant::now() < until);
    !down && target(home, OWN_WAIT).is_some()
}

/// Starts Wisply's own model in the background, without waiting, when it is set up and no set server answers, so the
/// first Spark miss on a page finds it loaded instead of waiting out its load. Nothing starts while a game runs.
pub fn warm(home: &Path) {
    if api(home).is_none() && local::get::installed(home, Kind::Embed) {
        let _ = own(home, Duration::ZERO);
    }
}

pub fn embed(home: &Path, texts: &[String], query: bool, budget: Duration) -> Result<Vec<Vec<f32>>, String> {
    embed_with(home, texts, if query { QUERY_PREFIX } else { "" }, budget, OWN_WAIT)
}

/// The vector of one question for a caller that can do without: a model that sleeps gets only `wait` to come up.
pub fn query(home: &Path, text: &str, budget: Duration, wait: Duration) -> Option<Vec<f32>> {
    embed_with(home, &[text.to_string()], QUERY_PREFIX, budget, wait).ok()?.pop()
}

/// Embeds with its own instruction in front of every text, and waits at most `wait` for Wisply's own model to
/// come up. A model that is still loading then keeps loading in the background, so the next call finds it ready.
pub fn embed_with(
    home: &Path,
    texts: &[String],
    prefix: &str,
    budget: Duration,
    wait: Duration,
) -> Result<Vec<Vec<f32>>, String> {
    if let Some((until, why)) = STATE.lock().ok().and_then(|s| s.down.clone())
        && Instant::now() < until
    {
        return Err(why);
    }
    let Some((base, model, ours)) = target(home, wait) else {
        let why = if api(home).is_some() { "the model is not reachable" } else { "the model is not running" };
        return Err(why.into());
    };
    send(home, (&base, &model, ours), texts, prefix, budget)
}

static FRONT: AtomicUsize = AtomicUsize::new(0);

/// Held while someone waits on the model (a missed click): the background index of notes sends nothing new.
pub struct Front;

impl Drop for Front {
    fn drop(&mut self) {
        FRONT.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn front() -> Front {
    FRONT.fetch_add(1, Ordering::SeqCst);
    Front
}

pub fn held() -> bool {
    FRONT.load(Ordering::SeqCst) > 0
}

/// Embeds with Wisply's own model only, never with a model API from the config: for callers whose thresholds were
/// measured on that model. Skips the probe of the config's API, which can take a second and a half on Windows.
pub fn embed_own(home: &Path, texts: &[String], budget: Duration, wait: Duration) -> Result<Vec<Vec<f32>>, String> {
    let base = own(home, wait).ok_or("Wisply's own model is not running")?;
    send(home, (&base, OWN_MODEL, true), texts, "", budget)
}

fn send(
    home: &Path,
    (base, model, ours): (&str, &str, bool),
    texts: &[String],
    prefix: &str,
    budget: Duration,
) -> Result<Vec<Vec<f32>>, String> {
    let items: Vec<String> =
        texts.iter().map(|t| format!("{prefix}{}", t.chars().take(EMBED_CHARS).collect::<String>())).collect();
    let body = json!({"model": model, "input": items}).to_string();
    if ours {
        local::flight(home, Kind::Embed, true);
    }
    let sent = AGENT
        .post(format!("{base}/v1/embeddings"))
        .config()
        .timeout_global(Some(budget))
        .build()
        .header("Content-Type", "application/json")
        .send(&body);
    let read = sent.and_then(|mut r| r.body_mut().read_to_string());
    if ours {
        local::flight(home, Kind::Embed, false);
    }
    let text = match read {
        Ok(text) => text,
        Err(e) => {
            let why = reason(&e);
            // The own model that runs late is busy, not gone: the next question may try again.
            let busy = ours && matches!(e, ureq::Error::Timeout(_));
            if !busy && let Ok(mut s) = STATE.lock() {
                s.down = Some((Instant::now() + BACKOFF, why.clone()));
            }
            return Err(why);
        }
    };
    let data: Value = serde_json::from_str(&text).map_err(|_| "the model sent no embeddings".to_string())?;
    let mut rows: Vec<&Value> =
        data.get("data").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    rows.sort_by_key(|d| d.get("index").and_then(Value::as_i64).unwrap_or(0));
    let vecs: Option<Vec<Vec<f32>>> = rows.iter().map(|d| d.get("embedding").and_then(normalized)).collect();
    match vecs {
        Some(v) if v.len() == texts.len() => Ok(v),
        _ => Err("the model sent no embeddings".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_are_cut_and_normalized() {
        let raw = json!((0..300).map(|i| if i < 2 { 3.0 } else { 0.0 }).collect::<Vec<f64>>());
        let v = normalized(&raw).unwrap();
        assert_eq!(v.len(), VEC_DIM);
        assert!((v[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6 && v[2] == 0.0);
        assert!(normalized(&json!([1.0, 2.0])).is_none());
        assert_eq!(shown("https://user:key@api.example.com/v1"), "api.example.com");
        assert!(local("http://127.0.0.1:9930") && local("http://localhost/v1") && !local("https://api.example.com"));
    }

    #[test]
    fn without_a_reachable_api_the_batch_stays_small() {
        let home = std::env::temp_dir().join(format!("wisply-embed-batch-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(batch(&home, 32), OWN_BATCH);
        assert_eq!(batch(&home, 1), 1);
        let _ = std::fs::remove_dir_all(&home);
    }
}
