use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::hosts::yes;

pub const SHOT_WIDTH: i64 = 1024;
pub const NAV_LINES: usize = 40;
const NAV_CHARS: usize = 1600;
const SNAP_TOP: i64 = 15;
const FOCUS_MODES: [&str; 3] = ["never", "away", "idle"];
const UPDATE_MODES: [&str; 3] = ["auto", "notify", "off"];
const PUSH_MODES: [&str; 2] = ["off", "ntfy"];
const GAME_MODES: [&str; 2] = ["pause", "allow"];
const ASR_MODES: [&str; 2] = ["local", "groq"];
/// `job_*` keys: when heavy jobs wait for an idle PC, which helper model starts and which AI app runs it.
const JOB_CHOICES: [(&str, &[&str]); 3] = [
    ("job_idle", &["auto", "always", "off"]),
    ("job_model", &["auto", "haiku", "sonnet"]),
    ("job_with", &["auto", "claude", "codex"]),
];
pub(crate) const RISK_WORDS: &[&str] = &[
    "buy",
    "purchase",
    "pay",
    "checkout",
    "place order",
    "order now",
    "subscribe",
    "delete",
    "remove account",
    "close account",
    "transfer",
    "wire",
    "merge pull request",
    "confirm merge",
    "squash and merge",
    "rebase and merge",
    "kaufen",
    "bezahlen",
    "zahlungspflichtig",
    "jetzt bestellen",
    "abonnieren",
    "löschen",
    "konto schließen",
    "überweisen",
];

fn defaults() -> Map<String, Value> {
    let pairs = [
        ("browser", json!("auto")),
        ("browser_tabs", json!(0)),
        ("pointer", json!(true)),
        ("ocr_lang", json!("auto")),
        ("shot_width", json!(SHOT_WIDTH)),
        ("learn", json!(true)),
        ("cleanup", json!(true)),
        ("web_tests", json!(true)),
        ("audio", json!("auto")),
        ("whisper_api", json!("")),
        ("whisper_model", json!("whisper-1")),
        ("window", json!(true)),
        ("focus", json!("never")),
        ("brain", json!(true)),
        ("snap_top", json!(SNAP_TOP)),
        ("memory", json!(true)),
        ("memory_learn", json!(true)),
        ("memory_api", json!("")),
        ("memory_api_model", json!("")),
        ("memory_api_embed", json!("")),
        ("memory_server", json!("")),
        ("memory_model", json!("")),
        ("memory_embed", json!("")),
        ("memory_chain", json!("gemini,local")),
        ("memory_private", json!("")),
        ("gemini", json!(true)),
        ("gemini_model", json!("gemini-3.5-flash-lite")),
        ("models_dir", json!("")),
        ("vault", json!("")),
        ("vault_inbox", json!("Inbox")),
        ("memory_files", json!("")),
        ("update", json!("auto")),
        ("agents", json!(true)),
        ("archive", json!(true)),
        ("archive_dir", json!("")),
        ("agents_resume", json!(true)),
        ("agents_notify", json!(true)),
        ("agents_end_days", json!(7)),
        ("agents_rotate", json!(false)),
        ("agents_rotate_tokens", json!(100_000)),
        ("fallback", json!(false)),
        ("fallback_port", json!(9947)),
        ("fallback_small_chain", json!("groq,openrouter,nvidia,local")),
        ("fallback_big_chain", json!("local,openrouter,nvidia")),
        ("fallback_local_url", json!("http://127.0.0.1:9930/v1/chat/completions")),
        ("fallback_local_model", json!("auto")),
        ("fallback_local_ctx", json!(65536)),
        ("fallback_game_local", json!("ask")),
        ("fallback_ask_wait", json!(90)),
        ("fallback_custom", json!("[]")),
        ("fallback_upstream", json!("")),
        ("agents_work", json!("")),
        ("agents_lock", json!("")),
        ("phone_api", json!(false)),
        ("phone_port", json!(47841)),
        ("phone_bind", json!("")),
        ("phone_tailscale", json!(true)),
        ("phone_relay", json!("")),
        ("phone_roots", json!("")),
        ("phone_apps", json!("")),
        ("phone_permit", json!(true)),
        ("calendar_feeds", json!("")),
        ("plan_hours", json!("08:00-22:00")),
        ("push", json!("off")),
        ("push_server", json!("")),
        ("push_topic", json!("")),
        ("secure", json!(true)),
        ("servers", json!(true)),
        ("servers_file", json!("")),
        ("skill_sync", json!(true)),
        ("list_tidy", json!(true)),
        ("codemode", json!(true)),
        ("codemode_save", json!(true)),
        ("job_idle", json!("auto")),
        ("job_model", json!("auto")),
        ("job_notify", json!(true)),
        ("job_with", json!("auto")),
        ("scout_hint", json!(true)),
        ("scout_ready", json!(true)),
        ("short_answers", json!(true)),
        ("folder_hint", json!(true)),
        ("coach", json!(true)),
        ("coldcache", json!(true)),
        ("quickstatus", json!(true)),
        ("helper_wait", json!(true)),
        ("short_summary", json!(true)),
        ("rc_name", json!("")),
        ("rc_start", json!(false)),
        ("local_ram_mb", json!(0)),
        ("local_idle_s", json!(120)),
        ("local_threads", json!(0)),
        ("local_game", json!("pause")),
        ("local_llm_start_mb", json!(0)),
        ("local_asr_start_mb", json!(0)),
        ("local_embed_start_mb", json!(0)),
        ("voice_asr", json!("local")),
        ("pyramid", json!(true)),
    ];
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

pub fn load(home: &Path) -> Map<String, Value> {
    let mut cfg = defaults();
    if let Ok(text) = fs::read_to_string(home.join("config.json"))
        && let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(&text)
    {
        cfg.extend(saved);
    }
    cfg
}

/// Whether the user (or a command of theirs) wrote this key; otherwise its default holds.
pub fn is_set(home: &Path, key: &str) -> bool {
    let saved = fs::read_to_string(home.join("config.json")).ok();
    saved.and_then(|t| serde_json::from_str::<Value>(&t).ok()).is_some_and(|v| v.get(key).is_some())
}

/// Drops keys of a version before from `config.json`; what the user set besides them stays as it is.
pub fn forget(home: &Path, keys: &[&str]) {
    let path = home.join("config.json");
    let Ok(text) = fs::read_to_string(&path) else { return };
    let Ok(Value::Object(mut saved)) = serde_json::from_str::<Value>(&text) else { return };
    let before = saved.len();
    saved.retain(|k, _| !keys.contains(&k.as_str()));
    if saved.len() != before {
        let _ = wisply_core::save(&path, serde_json::to_string_pretty(&Value::Object(saved)).unwrap_or_default());
    }
}

pub fn on(cfg: &Map<String, Value>, key: &str) -> bool {
    cfg.get(key).is_none_or(yes)
}

pub fn text(cfg: &Map<String, Value>, key: &str) -> String {
    match cfg.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn paths(cfg: &Map<String, Value>, key: &str) -> Vec<PathBuf> {
    let listed: Vec<String> = match cfg.get(key) {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).map(String::from).collect(),
        Some(Value::String(s)) => s.split([';', '\n']).map(String::from).collect(),
        _ => Vec::new(),
    };
    listed
        .iter()
        .map(|p| p.trim().trim_matches('"'))
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
            Some(rest) => wisply_proto::user_dir().join(rest),
            None => PathBuf::from(p),
        })
        .collect()
}

pub fn payload(home: &Path) -> Value {
    let cfg = load(home);
    json!({"blocklist": blocklist(home), "risk": RISK_WORDS, "pointer": on(&cfg, "pointer"),
           "window": on(&cfg, "window"), "navLines": NAV_LINES, "navChars": NAV_CHARS,
           "tabs": cfg.get("browser_tabs").and_then(Value::as_u64).unwrap_or(0)})
}

pub fn blocklist(home: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(home.join("blocklist.txt")) else { return Vec::new() };
    text.lines()
        .map(str::trim)
        .filter(|r| !r.is_empty() && !r.starts_with('#'))
        .map(|r| r.to_lowercase().trim_start_matches('.').to_string())
        .collect()
}

pub fn command(home: &Path, pos: &[String]) -> Result<(String, bool), Fail> {
    if pos.first().is_some_and(|k| k == "compact") {
        let text = crate::setup::compact::command(&crate::setup::claude_env::settings_file(), &pos[1..]);
        return text.map(|t| (t, false)).map_err(Fail::new);
    }
    if pos.first().is_some_and(|k| k == "models") {
        let text = crate::setup::models::command(&crate::setup::claude_env::settings_file(), &pos[1..]);
        return text.map(|t| (t, false)).map_err(Fail::new);
    }
    let mut cfg = load(home);
    let dumps = |v: &Value| serde_json::to_string(v).unwrap_or_default();
    let Some(key) = pos.first() else {
        let mut keys: Vec<&String> = cfg.keys().collect();
        keys.sort();
        let lines: Vec<String> = keys.iter().map(|k| format!("{k} = {}", dumps(&cfg[k.as_str()]))).collect();
        return Ok((lines.join("\n"), false));
    };
    let all = defaults();
    let Some(default) = all.get(key.as_str()) else {
        let mut keys: Vec<&str> = all.keys().map(String::as_str).collect();
        keys.sort_unstable();
        return Err(Fail::hint(format!("unknown config key '{key}'"), format!("one of: {}", keys.join(", "))));
    };
    if pos.len() == 1 {
        return Ok((format!("{key} = {}", dumps(cfg.get(key.as_str()).unwrap_or(&Value::Null))), false));
    }
    let raw = pos[1..].join(" ");
    let val = match default {
        Value::Bool(_) => match raw.to_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => json!(true),
            "0" | "false" | "off" | "no" => json!(false),
            _ => return Err(Fail::hint(format!("{key} is on or off"), format!("wisply config {key} on"))),
        },
        Value::Number(_) => match raw.trim().parse::<i64>() {
            Ok(n) => json!(n),
            Err(_) => {
                return Err(Fail::hint(
                    format!("{key} takes a whole number"),
                    format!("wisply config {key} {default}"),
                ));
            }
        },
        _ => json!(raw),
    };
    if key == "focus" && !FOCUS_MODES.contains(&raw.as_str()) {
        return Err(Fail::hint(format!("focus is one of {}", FOCUS_MODES.join(", ")), "wisply config focus never"));
    }
    if key == "update" && !UPDATE_MODES.contains(&raw.as_str()) {
        return Err(Fail::hint(format!("update is one of {}", UPDATE_MODES.join(", ")), "wisply config update auto"));
    }
    if key == "push" && !PUSH_MODES.contains(&raw.to_lowercase().as_str()) {
        return Err(Fail::hint(format!("push is one of {}", PUSH_MODES.join(", ")), "wisply config push ntfy"));
    }
    if key == "local_game" && !GAME_MODES.contains(&raw.as_str()) {
        return Err(Fail::hint(
            format!("local_game is one of {}", GAME_MODES.join(", ")),
            "wisply config local_game pause",
        ));
    }
    if key == "voice_asr" && !ASR_MODES.contains(&raw.as_str()) {
        return Err(Fail::hint(
            format!("voice_asr is one of {}", ASR_MODES.join(", ")),
            "wisply config voice_asr local",
        ));
    }
    if let Some((_, modes)) = JOB_CHOICES.iter().find(|(name, _)| name == key)
        && !modes.contains(&raw.to_lowercase().as_str())
    {
        return Err(Fail::hint(
            format!("{key} is one of {}", modes.join(", ")),
            format!("wisply config {key} {}", modes[0]),
        ));
    }
    let val = if JOB_CHOICES.iter().any(|(name, _)| name == key) { json!(raw.to_lowercase()) } else { val };
    let line = format!("{key} = {}", dumps(&val));
    cfg.insert(key.clone(), val);
    let pretty = serde_json::to_string_pretty(&Value::Object(cfg)).unwrap_or_default();
    let path = home.join("config.json");
    fs::create_dir_all(home)
        .and_then(|()| wisply_core::save(&path, pretty))
        .map_err(|e| Fail::new(format!("cannot save {}: {e}", path.display())))?;
    let line = match rc_changed(home, key) {
        Some(more) => format!(
            "{line}
{more}"
        ),
        None => line,
    };
    Ok((line, true))
}

/// `rc_start` takes effect at once: the sign-in entry for `wisply rc` comes or goes.
fn rc_changed(home: &Path, key: &str) -> Option<String> {
    if key != "rc_start" {
        return None;
    }
    Some(super::claude::autostart(home, on(&load(home), "rc_start"))).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("lt-config-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        home
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn config_reads_and_writes_like_2x() {
        let h = home("rw");
        let (all, changed) = command(&h, &[]).unwrap();
        assert!(
            !changed
                && all.starts_with(
                    "agents = true
agents_end_days = 7
agents_lock = \"\"
agents_notify = true
agents_resume = true
agents_rotate = false
agents_rotate_tokens = 100000
agents_work = \"\"
archive = true
archive_dir = \"\"
audio = \"auto\"
brain = true
browser = \"auto\""
                ),
            "{all}"
        );
        assert_eq!(command(&h, &args(&["shot_width"])).unwrap(), ("shot_width = 1024".into(), false));
        assert_eq!(command(&h, &args(&["pointer", "off"])).unwrap(), ("pointer = false".into(), true));
        assert_eq!(command(&h, &args(&["shot_width", "800"])).unwrap(), ("shot_width = 800".into(), true));
        assert!(!on(&load(&h), "pointer") && on(&load(&h), "window"));
        assert_eq!(text(&load(&h), "browser"), "auto");
        let fail = |a: &[&str]| command(&h, &args(a)).unwrap_err().text();
        assert!(fail(&["nope"]).starts_with(
            "err: unknown config key 'nope' -> try: one of: agents, agents_end_days, agents_lock, agents_notify, agents_resume, agents_rotate, agents_rotate_tokens, agents_work, archive, archive_dir, audio, brain"
        ));
        assert_eq!(
            fail(&["focus", "sometimes"]),
            "err: focus is one of never, away, idle -> try: wisply config focus never"
        );
        assert!(fail(&["shot_width", "big"]).starts_with("err: shot_width takes a whole number"));
        assert_eq!(fail(&["window", "maybe"]), "err: window is on or off -> try: wisply config window on");
        assert_eq!(
            fail(&["job_model", "opus"]),
            "err: job_model is one of auto, haiku, sonnet -> try: wisply config job_model auto"
        );
        assert_eq!(command(&h, &args(&["job_with", "Codex"])).unwrap(), ("job_with = \"codex\"".into(), true));
        assert_eq!(command(&h, &args(&["job_notify", "off"])).unwrap(), ("job_notify = false".into(), true));
        assert!(on(&load(&h), "window"));
        assert_eq!(command(&h, &args(&["window", "No"])).unwrap(), ("window = false".into(), true));
        assert_eq!(command(&h, &args(&["window", "YES"])).unwrap(), ("window = true".into(), true));
        fs::write(h.join("blocklist.txt"), "# no\n.Bank.example\n\nshop.test \n").unwrap();
        assert_eq!(payload(&h)["blocklist"], json!(["bank.example", "shop.test"]));
        assert_eq!(payload(&h)["pointer"], json!(false));
        assert_eq!(payload(&h)["tabs"], json!(0));
        assert_eq!(command(&h, &args(&["browser_tabs", "4"])).unwrap(), ("browser_tabs = 4".into(), true));
        assert_eq!(payload(&h)["tabs"], json!(4));
        assert_eq!(command(&h, &args(&["browser_tabs", "-1"])).unwrap(), ("browser_tabs = -1".into(), true));
        assert_eq!(payload(&h)["tabs"], json!(0));
        fs::remove_dir_all(&h).unwrap();
    }
}
