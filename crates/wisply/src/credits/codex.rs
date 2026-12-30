//! Codex on an OpenAI key. Codex does not read the key from the environment, it reads `$CODEX_HOME/auth.json`, so the
//! key lives in a Codex home of Wisply's own (`~/.wisply/codex-home`), put there with `codex login --with-api-key` (the
//! key goes through stdin). A Codex run that Wisply starts gets `CODEX_HOME` pointed there; the user's own ChatGPT
//! login in `~/.codex` is never touched. Every session in that home ran on the key, so the spend is simply the sum of
//! its logs.

use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use serde_json::Value;
use wisply_core::stamp_secs;

pub const DIR: &str = "codex-home";
const MAX_FILE: u64 = 64 << 20;
const MILLION: f64 = 1_000_000.0;
/// cached input tokens cost a tenth of fresh ones
const CACHED: f64 = 0.1;
const DEPTH: usize = 6;

pub fn dir(home: &Path) -> PathBuf {
    home.join(DIR)
}

pub fn ready(home: &Path) -> bool {
    dir(home).join("auth.json").is_file()
}

fn exe() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["codex.exe", "codex.cmd"] } else { &["codex"] };
    env::split_paths(&env::var_os("PATH")?).find_map(|d| names.iter().map(|n| d.join(n)).find(|p| p.is_file()))
}

/// Stores the key in the Codex home of Wisply. The key travels through stdin, never through the command line.
pub fn login(home: &Path, key: &str) -> Result<(), String> {
    let exe = exe().ok_or("codex is not installed -> try: install Codex, then wisply credits key openai again")?;
    let target = dir(home);
    fs::create_dir_all(&target).map_err(|e| format!("could not create {}: {e}", target.display()))?;
    let mut cmd = Command::new(exe);
    cmd.args(["login", "--with-api-key"])
        .env("CODEX_HOME", &target)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::hidden::hide(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("could not start codex: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(key.as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    let done = child.wait().map_err(|e| format!("codex login failed: {e}"))?;
    if done.success() && ready(home) {
        Ok(())
    } else {
        Err("codex did not take the key -> try: wisply credits key openai".into())
    }
}

pub fn logout(home: &Path) {
    for name in ["auth.json", "auth.json.lock", "auth.lock"] {
        let _ = fs::remove_file(dir(home).join(name));
    }
}

fn count(usage: &Value, key: &str) -> f64 {
    usage.get(key).and_then(Value::as_f64).unwrap_or(0.0).max(0.0)
}

/// Dollars of one `total_token_usage`: the input tokens include the cached ones, the output tokens the reasoning.
pub fn usd(usage: &Value, price_in: f64, price_out: f64) -> f64 {
    let input = count(usage, "input_tokens");
    let cached = count(usage, "cached_input_tokens").min(input);
    ((input - cached) * price_in + cached * price_in * CACHED + count(usage, "output_tokens") * price_out) / MILLION
}

/// The last running total a session wrote.
fn total_of(text: &str) -> Option<Value> {
    text.lines().rev().find_map(|line| {
        if !line.contains("total_token_usage") {
            return None;
        }
        let v: Value = serde_json::from_str(line).ok()?;
        v.pointer("/payload/info/total_token_usage").cloned()
    })
}

fn read(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut text = String::new();
    if path.extension().is_some_and(|e| e == "zst") {
        zstd::stream::read::Decoder::new(file).ok()?.take(MAX_FILE).read_to_string(&mut text).ok()?;
    } else {
        file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    }
    Some(text)
}

fn files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                files(&path, depth - 1, out);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("rollout-") && (n.ends_with(".jsonl") || n.ends_with(".jsonl.zst")))
        {
            out.push(path);
        }
    }
}

/// Dollars the sessions in Wisply's Codex home cost since `from` (`YYYY-MM-DDTHH:MM:SS`, UTC).
pub fn since(home: &Path, from: &str, price_in: f64, price_out: f64) -> f64 {
    let from_secs = stamp_secs(&from.replace('T', " ")).unwrap_or(0);
    let mut paths = Vec::new();
    files(&dir(home).join("sessions"), DEPTH, &mut paths);
    paths
        .iter()
        .filter(|p| {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .is_some_and(|d| d.as_secs() as i64 >= from_secs)
        })
        .filter_map(|p| read(p).as_deref().and_then(total_of))
        .map(|u| usd(&u, price_in, price_out))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(input: u64, cached: u64, output: u64) -> String {
        json!({"type": "event_msg", "payload": {"type": "token_count", "info": {"total_token_usage":
            {"input_tokens": input, "cached_input_tokens": cached, "output_tokens": output,
             "reasoning_output_tokens": 0, "total_tokens": input + output}}}})
        .to_string()
    }

    #[test]
    fn cached_input_costs_a_tenth() {
        let u = json!({"input_tokens": 1_000_000, "cached_input_tokens": 1_000_000, "output_tokens": 0});
        assert!((usd(&u, 2.0, 10.0) - 0.2).abs() < 1e-9);
        let u = json!({"input_tokens": 1_000_000, "cached_input_tokens": 0, "output_tokens": 1_000_000});
        assert!((usd(&u, 2.0, 10.0) - 12.0).abs() < 1e-9);
        assert_eq!(usd(&json!({}), 2.0, 10.0), 0.0);
        let odd = json!({"input_tokens": 10, "cached_input_tokens": 99});
        assert!(usd(&odd, 2.0, 10.0) >= 0.0);
    }

    #[test]
    fn a_session_counts_by_its_last_total() {
        let text = format!("{}\nnoise\n{}\n{}\n", line(100, 0, 10), line(500, 100, 50), "{\"type\":\"other\"}");
        let total = total_of(&text).unwrap();
        assert_eq!(total["input_tokens"], 500);
        assert!(total_of("nothing here\n").is_none());
    }

    #[test]
    fn the_sessions_of_the_codex_home_are_summed_plain_and_packed() {
        let home = env::temp_dir().join(format!("wisply-credit-codex-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let day = dir(&home).join("sessions").join("2026").join("12").join("03");
        fs::create_dir_all(&day).unwrap();
        fs::write(day.join("rollout-a.jsonl"), line(1_000_000, 0, 0)).unwrap();
        let mut enc =
            zstd::stream::write::Encoder::new(File::create(day.join("rollout-b.jsonl.zst")).unwrap(), 3).unwrap();
        enc.write_all(line(0, 0, 1_000_000).as_bytes()).unwrap();
        enc.finish().unwrap();
        fs::write(day.join("notes.txt"), line(9_000_000, 0, 0)).unwrap();
        let got = since(&home, "2000-01-01T00:00:00", 2.0, 10.0);
        assert!((got - 12.0).abs() < 1e-9, "got {got}");
        assert_eq!(since(&home, "2999-01-01T00:00:00", 2.0, 10.0), 0.0);
        assert!(!ready(&home));
        let _ = fs::remove_dir_all(&home);
    }
}
