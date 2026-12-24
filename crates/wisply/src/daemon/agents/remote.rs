use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wisply_pc::model::Sample;
use wisply_pc::plat::shell;

use super::api::{Api, Reply, fail};

pub const ACTIONS: &[&str] =
    &["lock", "screen-off", "vol-up", "vol-down", "mute", "play", "next", "prev", "restart", "shutdown"];
pub const RISKY: &[&str] = &["restart", "shutdown"];
const TYPE_MAX: usize = 2000;
const COMBO_MAX: usize = 40;
const NUDGE_MAX: i64 = 4000;
const WHEEL_MAX: i64 = 2400;
const WIDTH: (u32, u32, u32) = (320, 1280, 2560);
const APPS_MAX: usize = 24;
const GB: f64 = 1_073_741_824.0;
const GPU_WAIT: Duration = Duration::from_secs(2);
const GPU_KEEP: Duration = Duration::from_secs(3);

pub struct Shot {
    pub jpeg: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Input {
    Move(f64, f64),
    Nudge(i32, i32),
    Click { right: bool, double: bool },
    Down,
    Up,
    Wheel(i32),
    Type(String),
    Key(String),
}

pub fn parse_input(body: &[u8]) -> Option<Input> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let frac = |k: &str| v[k].as_f64().filter(|f| (0.0..=1.0).contains(f));
    let int = |k: &str, max: i64| v[k].as_i64().filter(|n| n.abs() <= max).map(|n| n as i32);
    match v["kind"].as_str()? {
        "move" => Some(Input::Move(frac("x")?, frac("y")?)),
        "nudge" => Some(Input::Nudge(int("dx", NUDGE_MAX)?, int("dy", NUDGE_MAX)?)),
        "click" => Some(Input::Click { right: v["button"] == "right", double: v["count"] == 2 }),
        "down" => Some(Input::Down),
        "up" => Some(Input::Up),
        "wheel" => int("delta", WHEEL_MAX).map(Input::Wheel),
        "type" => v["text"]
            .as_str()
            .filter(|t| !t.is_empty() && t.chars().count() <= TYPE_MAX)
            .map(|t| Input::Type(t.to_string())),
        "key" => v["combo"]
            .as_str()
            .map(str::trim)
            .filter(|c| !c.is_empty() && c.len() <= COMBO_MAX)
            .map(|c| Input::Key(c.to_string())),
        _ => None,
    }
}

pub fn parse_apps(text: &str) -> Vec<(String, String)> {
    text.split(',')
        .filter_map(|pair| pair.split_once('='))
        .map(|(n, p)| (n.trim().to_string(), p.trim().to_string()))
        .filter(|(n, p)| {
            !n.is_empty()
                && n.len() <= 30
                && !p.is_empty()
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        })
        .take(APPS_MAX)
        .collect()
}

fn width(query: &str) -> u32 {
    let (min, normal, max) = WIDTH;
    query.split('&').find_map(|kv| kv.strip_prefix("w=")).and_then(|v| v.parse().ok()).unwrap_or(normal).clamp(min, max)
}

/// A picture the phone shows already is not sent again.
fn picture(s: &Shot, at: Option<(f64, f64)>, query: &str) -> Value {
    let hash: String = Sha256::digest(&s.jpeg).iter().take(8).map(|b| format!("{b:02x}")).collect();
    if query.split('&').any(|kv| kv.strip_prefix("seen=") == Some(hash.as_str())) {
        return json!({"same": true, "hash": hash, "at": at});
    }
    json!({"jpeg": STANDARD.encode(&s.jpeg), "w": s.w, "h": s.h, "hash": hash, "at": at})
}

fn sure(body: &[u8]) -> bool {
    serde_json::from_slice::<Value>(body).is_ok_and(|v| v["sure"] == true)
}

pub fn route(api: &Api, method: &str, parts: &[&str], query: &str, body: &[u8]) -> Option<Reply> {
    let b = &api.backend;
    Some(match (method, parts) {
        ("GET", ["v1", "screen"]) => match b.screen(width(query)) {
            Some(s) => Reply::Json(200, picture(&s, b.cursor(), query)),
            None => fail(503, "no screen"),
        },
        ("POST", ["v1", "input"]) => match parse_input(body).map(|i| b.input(&i)) {
            None => fail(400, "bad input"),
            Some(Ok(())) => Reply::Json(202, json!({})),
            Some(Err(_)) => fail(503, "input failed"),
        },
        ("GET", ["v1", "actions"]) => {
            let apps: Vec<String> = b.apps().into_iter().map(|(n, _)| n).collect();
            Reply::Json(200, json!({"actions": ACTIONS, "risky": RISKY, "apps": apps}))
        }
        ("POST", ["v1", "actions", name]) => act(api, name, body),
        ("GET", ["v1", "pc"]) => Reply::Json(200, b.pc()),
        _ => return None,
    })
}

fn act(api: &Api, name: &str, body: &[u8]) -> Reply {
    let b = &api.backend;
    let known =
        ACTIONS.contains(&name) || name.strip_prefix("open-").is_some_and(|a| b.apps().iter().any(|(n, _)| n == a));
    if !known {
        return fail(404, "not found");
    }
    if RISKY.contains(&name) && !sure(body) {
        return fail(428, "confirm needed");
    }
    match b.action(name) {
        Ok(()) => Reply::Json(202, json!({})),
        Err(_) => fail(502, "action failed"),
    }
}

fn gb(bytes: u64) -> f64 {
    (bytes as f64 / GB * 10.0).round() / 10.0
}

type Seen = (Option<(u64, u64)>, Option<f64>);

pub fn cpu_pct(now: Option<(u64, u64)>) -> Option<f64> {
    static SEEN: Mutex<Seen> = Mutex::new((None, None));
    let now = now?;
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((pb, pt)) = g.0.filter(|p| *p != now)
        && let Some(t) = now.1.checked_sub(pt).filter(|t| *t > 0)
    {
        g.1 = Some((now.0.saturating_sub(pb) as f64 * 100.0 / t as f64).clamp(0.0, 100.0).round());
    }
    g.0 = Some(now);
    g.1
}

pub fn values(sample: Option<&Sample>, cpu: Option<f64>, gpu: Value) -> Value {
    let Some(s) = sample else { return json!({"cpu": null, "gpu": gpu}) };
    let disks: Vec<Value> =
        s.disks.iter().map(|d| json!({"mount": d.mount, "free_gb": gb(d.free), "total_gb": gb(d.total)})).collect();
    json!({
        "cpu": cpu,
        "cores": s.cores,
        "ram": {"used_gb": gb(s.mem_used), "total_gb": gb(s.mem_total)},
        "disks": disks,
        "gpu": gpu,
    })
}

pub fn parse_gpu(text: &str) -> Value {
    let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) else { return Value::Null };
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    let num = |i: usize| f.get(i).and_then(|v| v.parse::<f64>().ok());
    if f.len() < 5 {
        return Value::Null;
    }
    json!({"name": f[0], "load": num(1), "temp": num(2), "mem_used_mb": num(3), "mem_total_mb": num(4)})
}

pub fn gpu() -> Value {
    static CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, v)) = g.as_ref().filter(|(at, _)| at.elapsed() < GPU_KEEP) {
        return v.clone();
    }
    let args =
        ["--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"];
    let v = shell::run("nvidia-smi", &args, GPU_WAIT).map_or(Value::Null, |t| parse_gpu(&t));
    *g = Some((Instant::now(), v.clone()));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_input_is_checked_before_it_reaches_the_mouse() {
        let p = |s: &str| parse_input(s.as_bytes());
        assert_eq!(p(r#"{"kind":"move","x":0.5,"y":1}"#), Some(Input::Move(0.5, 1.0)));
        assert_eq!(p(r#"{"kind":"move","x":1.5,"y":0}"#), None);
        assert_eq!(
            p(r#"{"kind":"click","button":"right","count":2}"#),
            Some(Input::Click { right: true, double: true })
        );
        assert_eq!(p(r#"{"kind":"nudge","dx":-5,"dy":9}"#), Some(Input::Nudge(-5, 9)));
        assert_eq!(p(r#"{"kind":"wheel","delta":99999}"#), None);
        assert_eq!(p(r#"{"kind":"key","combo":" ctrl+c "}"#), Some(Input::Key("ctrl+c".into())));
        assert_eq!(p(r#"{"kind":"type","text":""}"#), None);
        assert_eq!(p(r#"{"kind":"rm"}"#), None);
    }

    #[test]
    fn only_simple_app_names_can_be_started_from_the_phone() {
        let apps = parse_apps("Brave=C:/b.exe, bad name=x,Steam=steam://open, =y,Code=");
        assert_eq!(apps, vec![("Brave".into(), "C:/b.exe".into()), ("Steam".into(), "steam://open".into())]);
    }

    #[test]
    fn gpu_line_and_pc_values_read_cleanly() {
        let g = parse_gpu("NVIDIA GeForce RTX 3060, 7, 42, 1762, 6144\n");
        assert_eq!(g["temp"], 42.0);
        assert_eq!(g["mem_total_mb"], 6144.0);
        assert_eq!(parse_gpu("no gpu"), Value::Null);
        let s = Sample { mem_total: 16 * 1_073_741_824, mem_used: 4 * 1_073_741_824, cores: 8, ..Sample::default() };
        let v = values(Some(&s), Some(12.0), Value::Null);
        assert_eq!(v["ram"]["total_gb"], 16.0);
        assert_eq!(v["cpu"], 12.0);
        assert_eq!(width("w=99999"), 2560);
        assert_eq!(width(""), 1280);
    }
}
