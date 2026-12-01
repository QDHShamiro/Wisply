mod report;
mod review;
mod video;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use base64::Engine;
use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail, Flag, local_parts};

use super::ctx::{Ctx, now};
use super::{Daemon, Out, web};

const USAGE: &str = "wisply proof start [name] | stop | status | cancel | review [folder] [--model opus]";
const STEPS: &[&str] = &[
    "open", "click", "type", "fill", "press", "select", "check", "hover", "drag", "scroll", "back", "forward",
    "reload", "expect", "wait", "upload", "dialog", "dismiss", "search",
];
const SECRET_WORDS: &[&str] = &["pass", "secret", "token", "key", "pin", "card", "cvv", "iban", "otp", "code"];
const UNKNOWN_CMD: &str = "unknown browser command";
const DIR: &str = "proof";
const FRAMES: &str = "frames";
const SHOTS: &str = "steps";
const LAST_FRAME_S: f64 = 1.5;
const SLIDE_S: f64 = 1.5;
const DRAIN_ROUNDS: usize = 60;
const ARG_CHARS: usize = 120;
const NOTE_CHARS: usize = 160;
const KEEP_DAYS: u64 = 14;

struct Step {
    t: f64,
    cmd: String,
    args: Vec<String>,
    ok: bool,
    note: String,
    image: Option<String>,
}

struct Proof {
    name: String,
    dir: PathBuf,
    t0: f64,
    video: bool,
    steps: Vec<Step>,
    frames: Vec<(f64, String)>,
    errors: Vec<(f64, String, String)>,
}

static PROOF: Mutex<Option<Proof>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Proof>> {
    PROOF.lock().unwrap_or_else(PoisonError::into_inner)
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn short(s: &str, n: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n { format!("{}...", one.chars().take(n).collect::<String>()) } else { one }
}

fn secret_label(label: &str) -> bool {
    let l = label.to_lowercase();
    SECRET_WORDS.iter().any(|w| l.contains(w))
}

fn masked(c: &Call) -> Vec<String> {
    let hide = c.flags.contains_key("secret") || c.flags.contains_key("env");
    c.pos
        .iter()
        .enumerate()
        .map(|(i, p)| match c.name.as_str() {
            "type" if i > 0 && hide => "***".to_string(),
            "fill" => match p.split_once('=') {
                Some((label, _)) if hide || secret_label(label) => format!("{label}=***"),
                _ => short(p, ARG_CHARS),
            },
            _ => short(p, ARG_CHARS),
        })
        .collect()
}

fn counts(c: &Call) -> bool {
    STEPS.contains(&c.name.as_str())
        && !matches!(c.flags.get("on"), Some(Flag::Val(on)) if on != "web")
        && !c.pos.first().is_some_and(|p| p == "ci" || p == "until")
}

fn slug(s: &str) -> String {
    let out: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    out.chars().take(40).collect()
}

fn folder_name(at: f64, name: &str) -> String {
    let [_, mo, d, h, mi, s] = local_parts(at);
    let base = format!("{mo:02}{d:02}-{h:02}{mi:02}{s:02}");
    if name.is_empty() { base } else { format!("{base}-{}", slug(name)) }
}

fn decode(b64: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()
}

fn unsupported(f: &Fail) -> bool {
    f.text().contains(UNKNOWN_CMD)
}

fn take_batch(p: &mut Proof, msg: &Map<String, Value>) -> Result<(), Fail> {
    let fdir = p.dir.join(FRAMES);
    for f in msg.get("frames").and_then(Value::as_array).into_iter().flatten() {
        let (Some(t), Some(bytes)) = (f["t"].as_f64(), f["data"].as_str().and_then(decode)) else { continue };
        let file = format!("{:06}.jpg", p.frames.len() + 1);
        fs::write(fdir.join(&file), bytes).map_err(|e| Fail::new(format!("cannot save a frame: {e}")))?;
        p.frames.push((t / 1000.0, file));
    }
    for e in msg.get("errors").and_then(Value::as_array).into_iter().flatten() {
        let t = e["t"].as_f64().unwrap_or(0.0) / 1000.0;
        p.errors.push((t, e["kind"].as_str().unwrap_or("").to_string(), e["text"].as_str().unwrap_or("").to_string()));
    }
    Ok(())
}

fn drain(d: &Daemon, ctx: &mut Ctx) -> Option<Map<String, Value>> {
    web::call(d, ctx, "proof-drain", web::obj(json!({"follow": true, "shot": true})), web::CALL_TIMEOUT).ok()
}

fn shot_now(d: &Daemon, ctx: &mut Ctx) -> Option<Vec<u8>> {
    let msg = web::call(d, ctx, "shot", web::obj(json!({"quality": 70})), web::CALL_TIMEOUT).ok()?;
    msg.get("image").and_then(Value::as_str).and_then(decode)
}

fn prune(home: &Path) {
    let Ok(entries) = fs::read_dir(home.join(DIR)) else { return };
    let limit = std::time::Duration::from_secs(KEEP_DAYS * 86_400);
    for dir in entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let old = fs::metadata(&dir)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|a| a > limit);
        let unfinished = !dir.join("steps.md").is_file();
        if old || unfinished {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

fn start(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    if let Some(p) = lock().as_ref() {
        return Err(Fail::hint(format!("already proving \"{}\"", p.name), "wisply proof stop"));
    }
    if !web::any_browser(d) {
        return Err(Fail::hint("no browser is connected", "wisply open <url> first, then wisply proof start"));
    }
    prune(&d.home);
    let name = c.pos.get(1).cloned().unwrap_or_default();
    let t0 = now();
    let dir = d.home.join(DIR).join(folder_name(t0, &name));
    fs::create_dir_all(dir.join(FRAMES))
        .and_then(|()| fs::create_dir_all(dir.join(SHOTS)))
        .map_err(|e| Fail::new(format!("cannot create {}: {e}", dir.display())))?;
    let video = match web::call(d, ctx, "proof-start", Map::new(), web::CALL_TIMEOUT) {
        Ok(_) => true,
        Err(f) if unsupported(&f) => false,
        Err(f) => {
            let _ = fs::remove_dir_all(&dir);
            return Err(f);
        }
    };
    if !video {
        let _ = web::call(d, ctx, "console", Map::new(), web::CALL_TIMEOUT);
    }
    let shown = if name.is_empty() { folder_name(t0, "") } else { name.clone() };
    *lock() =
        Some(Proof { name: shown.clone(), dir, t0, video, steps: Vec::new(), frames: Vec::new(), errors: Vec::new() });
    let how = if video {
        "video of the tab, a screenshot per step, errors"
    } else {
        "a screenshot per step (this browser films no video)"
    };
    Ok(format!("proving \"{shown}\" ({how}) -> run the test now, then: wisply proof stop"))
}

pub fn note(d: &Daemon, ctx: &mut Ctx, c: &Call, result: Result<&str, &str>) {
    if !counts(c) {
        return;
    }
    let (video, dir, n) = match lock().as_ref() {
        Some(p) => (p.video, p.dir.clone(), p.steps.len() + 1),
        None => return,
    };
    let batch = if video { drain(d, ctx) } else { None };
    let fresh = batch.as_ref().and_then(|m| m.get("shot")).and_then(Value::as_str).and_then(decode);
    if let (Some(msg), Some(p)) = (batch.as_ref(), lock().as_mut()) {
        let _ = take_batch(p, msg);
    }
    let file = format!("{n:02}-{}.jpg", slug(&c.name));
    let target = dir.join(SHOTS).join(&file);
    let saved = fresh.or_else(|| shot_now(d, ctx)).is_some_and(|bytes| fs::write(&target, bytes).is_ok());
    let (ok, text) = match result {
        Ok(t) => (true, t),
        Err(t) => (false, t),
    };
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let first = if first.trim() == "ok" { "" } else { first };
    let first = first.strip_prefix("ok ").or_else(|| first.strip_prefix("err: ")).unwrap_or(first);
    let note = short(first, NOTE_CHARS);
    if let Some(p) = lock().as_mut() {
        p.steps.push(Step {
            t: now(),
            cmd: c.name.clone(),
            args: masked(c),
            ok,
            note,
            image: saved.then(|| format!("{SHOTS}/{file}")),
        });
    }
}

fn finish_drain(d: &Daemon, ctx: &mut Ctx, p: &mut Proof) {
    if p.video {
        for _ in 0..DRAIN_ROUNDS {
            let Ok(msg) = web::call(d, ctx, "proof-stop", Map::new(), web::CALL_TIMEOUT) else { break };
            let _ = take_batch(p, &msg);
            if !msg.get("more").and_then(Value::as_bool).unwrap_or(false) {
                break;
            }
        }
    } else if let Ok(msg) = web::call(d, ctx, "console", Map::new(), web::CALL_TIMEOUT) {
        let at = now();
        let real = |l: &&str| ["error", "exception", "assert"].iter().any(|k| l.trim_start().starts_with(k));
        for line in web::text_of(&msg, "out").lines().filter(real) {
            p.errors.push((at, "console".into(), short(line, 300)));
        }
    }
}

fn mb(path: &Path) -> String {
    fs::metadata(path).map_or_else(|_| "?".into(), |m| format!("{:.1} MB", m.len() as f64 / 1_048_576.0))
}

fn video_list(p: &Proof) -> Option<String> {
    if p.frames.len() >= 2 {
        let mut items: Vec<(f64, String)> = p.frames.iter().map(|(t, f)| (*t, format!("{FRAMES}/{f}"))).collect();
        items.extend(p.steps.iter().filter_map(|s| s.image.clone().map(|f| (s.t, f))));
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        return Some(video::concat_list(&items, LAST_FRAME_S));
    }
    let slides: Vec<(f64, String)> =
        p.steps.iter().filter_map(|s| s.image.clone()).enumerate().map(|(i, f)| (i as f64 * SLIDE_S, f)).collect();
    (slides.len() >= 2).then(|| video::concat_list(&slides, SLIDE_S))
}

fn film(home: &Path, p: &Proof) -> Result<bool, String> {
    let made = match video_list(p) {
        Some(list) => video::encode(home, &p.dir, &list).map(|()| true).map_err(|f| f.text()),
        None => Ok(false),
    };
    if made == Ok(true) || p.frames.is_empty() {
        let _ = fs::remove_dir_all(p.dir.join(FRAMES));
    }
    made
}

fn summary(p: &Proof, took: f64, video: &Result<bool, String>, video_note: Option<&str>) -> String {
    let failed = p.steps.iter().filter(|s| !s.ok).count();
    let mut out = format!(
        "proof saved: {} ({}, {}, {failed} failed, {})",
        p.dir.display(),
        clock(took),
        web::plural(p.steps.len() as i64, "step"),
        web::plural(p.errors.len() as i64, "error")
    );
    for (t, kind, text) in p.errors.iter().take(3) {
        let _ = write!(
            out,
            "
! {} {kind}: {}",
            clock(t - p.t0),
            short(text, 140)
        );
    }
    if p.errors.len() > 3 {
        let _ = write!(
            out,
            "
! ... {} more in errors.md",
            p.errors.len() - 3
        );
    }
    let _ = match (video, video_note) {
        (Ok(true), Some(v)) => write!(
            out,
            "
{v}, steps.md, report.html -> check it: wisply proof review"
        ),
        (Err(why), _) => write!(
            out,
            "
no video ({why}), steps.md and report.html are there -> wisply proof review"
        ),
        _ => write!(
            out,
            "
steps.md, report.html -> wisply proof review"
        ),
    };
    if p.steps.is_empty() {
        out.push_str(
            "
! no browser step ran while proving; steps count only between proof start and stop",
        );
    }
    out
}

fn stop(d: &Daemon, ctx: &mut Ctx) -> Result<String, Fail> {
    let Some(mut p) = lock().take() else {
        return Err(Fail::hint("not proving anything", "wisply proof start [name]"));
    };
    finish_drain(d, ctx, &mut p);
    let took = now() - p.t0;
    let video = film(&d.home, &p);
    let video_note = (video == Ok(true)).then(|| format!("video.mp4 ({})", mb(&p.dir.join("video.mp4"))));
    let write = |file: &str, text: String| {
        fs::write(p.dir.join(file), text).map_err(|e| Fail::new(format!("cannot write {file}: {e}")))
    };
    write("steps.md", report::steps_md(&p, took, video_note.as_deref()))?;
    write("errors.md", report::errors_md(&p))?;
    write("report.html", report::report_html(&p, took, video == Ok(true)))?;
    Ok(summary(&p, took, &video, video_note.as_deref()))
}

fn cancel(d: &Daemon, ctx: &mut Ctx) -> Result<String, Fail> {
    let Some(p) = lock().take() else { return Err(Fail::hint("not proving anything", "wisply proof start [name]")) };
    if p.video {
        let _ = web::call(d, ctx, "proof-stop", Map::new(), web::CALL_TIMEOUT);
    }
    let _ = fs::remove_dir_all(&p.dir);
    Ok(format!("proof \"{}\" cancelled, nothing kept", p.name))
}

fn status() -> String {
    match lock().as_ref() {
        Some(p) => format!(
            "proving \"{}\" for {}, {} steps, {} errors so far ({})",
            p.name,
            clock(now() - p.t0),
            p.steps.len(),
            p.errors.len(),
            if p.video { "video" } else { "screenshots" }
        ),
        None => "not proving -> wisply proof start [name]".into(),
    }
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let sub = c.pos.first().map_or_else(|| "status".to_string(), |p| p.to_lowercase());
    let text = match sub.as_str() {
        "start" => start(d, ctx, c)?,
        "stop" => stop(d, ctx)?,
        "cancel" => cancel(d, ctx)?,
        "status" => status(),
        "review" => review::review(d, c)?,
        _ => return Err(Fail::hint(format!("unknown proof command '{sub}'"), USAGE)),
    };
    Ok(Out::Text(text))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn call(name: &str, pos: &[&str], flags: &[(&str, Flag)]) -> Call {
        Call {
            name: name.into(),
            pos: pos.iter().map(|p| p.to_string()).collect(),
            flags: flags.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<BTreeMap<_, _>>(),
        }
    }

    #[test]
    fn secrets_never_reach_the_proof() {
        let fill = call("fill", &["Email=a@b.de", "Password=hunter2", "PIN=1234"], &[]);
        assert_eq!(masked(&fill), ["Email=a@b.de", "Password=***", "PIN=***"]);
        let typed = call("type", &["e5", "hunter2"], &[("secret", Flag::On)]);
        assert_eq!(masked(&typed), ["e5", "***"]);
        let plain = call("type", &["e5", "hello"], &[]);
        assert_eq!(masked(&plain), ["e5", "hello"]);
        let all = call("fill", &["Name=x"], &[("secret", Flag::On)]);
        assert_eq!(masked(&all), ["Name=***"]);
    }

    #[test]
    fn only_web_steps_count() {
        assert!(counts(&call("click", &["e4"], &[])));
        assert!(counts(&call("click", &["e4"], &[("on", Flag::Val("web".into()))])));
        assert!(!counts(&call("click", &["d4"], &[("on", Flag::Val("app".into()))])));
        assert!(!counts(&call("snap", &[], &[])));
        assert!(!counts(&call("wait", &["ci"], &[])));
    }

    #[test]
    fn names_and_clock() {
        assert_eq!(slug("Login Test #2!"), "login-test-2");
        assert_eq!(clock(75.9), "1:15");
        assert_eq!(short("a  b\nc", 10), "a b c");
        assert_eq!(short("abcdef", 3), "abc...");
        assert!(folder_name(1.9e9, "x y").ends_with("-x-y"));
    }
}
