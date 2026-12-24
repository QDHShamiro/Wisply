//! Spoken words from the phone become text on this PC. The text goes back to the phone, nothing is sent by itself.

use std::fs;

use serde_json::json;

use super::api::{Api, Reply, fail};
use super::files::{param, parts_dir};
use crate::call::random_hex;

const KINDS: [&str; 8] = ["webm", "ogg", "mp4", "m4a", "mp3", "aac", "wav", "3gp"];

pub fn route(api: &Api, method: &str, parts: &[&str], query: &str, body: &[u8]) -> Option<Reply> {
    if method != "POST" || parts != ["v1", "speech"] {
        return None;
    }
    let kind = param(query, "type").filter(|k| KINDS.contains(&k.as_str()));
    let Some(kind) = kind.filter(|_| !body.is_empty()) else { return Some(fail(400, "sound needed")) };
    let lang = param(query, "lang").filter(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_lowercase()));
    let dir = parts_dir(&api.home).join(format!("speech-{}", random_hex(12)));
    let file = dir.join(format!("said.{kind}"));
    if fs::create_dir_all(&dir).and_then(|()| fs::write(&file, body)).is_err() {
        let _ = fs::remove_dir_all(&dir);
        return Some(fail(500, "could not save"));
    }
    Some(Reply::Slow(Box::new(move |api| {
        let got = api.backend.speech(&file, lang.as_deref());
        let _ = fs::remove_dir_all(&dir);
        match got {
            Ok(text) => json!({"text": text}),
            Err(e) => json!({"error": e.text().trim_start_matches("err: ")}),
        }
    })))
}
