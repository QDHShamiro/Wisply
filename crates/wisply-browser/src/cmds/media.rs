use super::*;

const PLAY_MARKED: &str = "(() => { const v = document.querySelector('[data-lt-play]'); return v ? v.play().then(() => true, () => false) : false; })()";
const RELOAD_MEDIA: &str =
    "for (const m of document.querySelectorAll('video,audio')) if (m.error || m.networkState === 3) m.load();";
const REC_CMDS: &[&str] = &["click", "fill", "press", "scroll"];
const REC_MAX: usize = 400;

fn media(b: &Browser, tab: &Tab, args: Value, ms: u64) -> Out {
    page_ms(b, tab, "media", args, ms)
}

fn whole(b: &Browser, tab: &Tab) {
    if !tab.full.swap(true, SeqCst) && b.lean.load(SeqCst) && !b.shown.load(SeqCst) {
        b.eval(tab, RELOAD_MEDIA.to_string());
        let _ = page(b, tab, "act.settle", json!([200, 1500]));
    }
}

fn quiet<T>(b: &Browser, tab: &Tab, work: impl FnOnce() -> T) -> T {
    b.send(Ev::Mute { tab: tab.id, on: true });
    let res = work();
    b.send(Ev::Mute { tab: tab.id, on: !b.shown.load(SeqCst) });
    res
}

fn with_ref(r: &str, mut got: Value) -> Value {
    if got.is_object() {
        got["ref"] = json!(r);
    }
    got
}

pub(super) fn media_audio(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    whole(b, tab);
    let mut r = s(a, "ref").to_string();
    if r.is_empty() {
        let found = page(b, tab, "firstMedia", json!([]))?;
        if on(&found, "none") {
            return Err("no video or audio on this page -> try: wisply listen <url>".into());
        }
        r = s(&found, "ref").to_string();
    }
    if s(a, "op") == "cues" {
        return Ok(with_ref(&r, media(b, tab, json!([r, "cues"]), 8000)?));
    }
    let ms = num(a, "ms") as u64;
    quiet(b, tab, || {
        if a.get("from").is_some_and(Value::is_number) {
            media(b, tab, json!([r, "seek", a.get("from")]), 12_000)?;
        }
        let st = media(b, tab, json!([r, "mark"]), 8000).unwrap_or(Value::Null);
        let mut started = false;
        if on(&st, "paused") {
            started = if b.use_cdp {
                let params = json!({"expression": PLAY_MARKED, "awaitPromise": true, "returnByValue": true, "userGesture": true, "timeout": 5000});
                b.cdp(tab, "Runtime.evaluate", params).is_ok_and(|v| v.pointer("/result/value") == Some(&json!(true)))
            } else {
                in_page(b, tab, PLAY_MARKED, 6000).is_ok_and(|v| v == json!("true"))
            };
        }
        let _ = media(b, tab, json!([r, "unmark"]), 8000);
        let got = media(b, tab, json!([r, "record", ms]), ms + 20_000);
        if started {
            let _ = media(b, tab, json!([r, "pause"]), 8000);
        }
        Ok(with_ref(&r, got?))
    })
}

pub(super) fn frames(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let mut r = s(a, "ref").to_string();
    whole(b, tab);
    if r.is_empty() {
        let found = page(b, tab, "firstMedia", json!([true]))?;
        if on(&found, "none") {
            return Err("no video on this page -> try: wisply watch <link|file>".into());
        }
        r = s(&found, "ref").to_string();
    }
    let r = r.as_str();
    quiet(b, tab, || {
        let mut info = media(b, tab, json!([r, "info"]), CALL_MS)?;
        if on(&info, "gone") {
            return Err(format!("{r} is gone -> try: wisply snap"));
        }
        if on(&info, "notMedia") {
            return Err(format!("{r} is not a video -> try: wisply snap -f video"));
        }
        if !on(&info, "seekable") && !on(a, "live") {
            let waited = media(b, tab, json!([r, "wait"]), 8000)?;
            if let (Some(to), Some(from)) = (info.as_object_mut(), waited.as_object()) {
                to.extend(from.clone());
            }
        }
        let live = on(a, "live") || !on(&info, "seekable");
        let duration = num(&info, "duration");
        let mut out = Vec::new();
        let mut take = |st: Value| -> Result<(), String> {
            out.push(json!({"image": clip_shot(b, tab, r, 70.0)?, "media": st.get("media"), "cap": st.get("cap")}));
            Ok(())
        };
        let shots = (|| {
            if live {
                for i in 0..num(a, "count") as u64 {
                    if i > 0 {
                        thread::sleep(Duration::from_millis(num(a, "every") as u64));
                    }
                    take(media(b, tab, json!([r, "state"]), CALL_MS)?)?;
                }
                return Ok(());
            }
            let from = num(a, "from").min(duration - 0.5).max(0.0);
            let end = if num(a, "to") > 0.0 { num(a, "to") } else { duration };
            let to = end.min(duration).max(from + 0.5);
            let n = if num(a, "samples") > 0.0 { num(a, "samples") } else { num(a, "count") };
            media(b, tab, json!([r, "prime"]), 8000)?;
            for i in 0..n as u64 {
                let at = from + ((i as f64 + 0.5) * (to - from)) / n;
                take(media(b, tab, json!([r, "seek", at]), 12_000)?)?;
            }
            Ok::<(), String>(())
        })();
        let _ = media(b, tab, json!([r, "restore", if live { -1 } else { 0 }]), CALL_MS);
        shots?;
        Ok(json!({"ref": r, "frames": out, "live": live, "duration": info.get("duration")}))
    })
}

pub(super) fn rec_start(b: &Browser, tab: &Arc<Tab>) -> Out {
    let hid = !b.shown.load(SeqCst);
    let first = json!({"cmd": "open", "args": [tab.url()], "t": crate::page::now_ms()});
    *lock(&b.rec) = crate::page::Rec { on: true, tabs: vec![tab.id], steps: vec![first], hid };
    let _ = b.call(tab, "fmt.here", json!([]), CALL_MS);
    b.eval(tab, crate::rec_script());
    if hid {
        b.send(Ev::Show(Some(tab.id), false));
    }
    Ok(json!({"out": format!("{} {} - {}", tab.name(), trunc(&tab.title(), 50), short(&tab.url(), 60))}))
}

pub(super) fn rec_stop(b: &Browser) -> Out {
    let (was, tabs, hid) = {
        let rec = lock(&b.rec);
        (rec.on, rec.tabs.clone(), rec.hid)
    };
    for tab in tabs.iter().filter_map(|id| b.tab(*id)) {
        let _ = b.call(&tab, "rec.stop", json!([]), 3000);
    }
    thread::sleep(Duration::from_millis(80));
    let steps = std::mem::take(&mut *lock(&b.rec)).steps;
    if was && hid {
        b.send(Ev::Hide);
    }
    let out = if was { format!("{} browser steps", steps.len()) } else { "not recording".to_string() };
    Ok(json!({"out": out, "steps": steps}))
}

pub(super) fn rec_status(b: &Browser) -> Out {
    let rec = lock(&b.rec);
    Ok(json!(if rec.on { format!("{} browser steps", rec.steps.len()) } else { "not recording".to_string() }))
}

/// A recorded step comes from the page, so only the plain actions a person can
/// do there are taken, and only so many of them.
pub fn rec_step(b: &Browser, tab: u32, step: Option<&Value>) {
    let Some(step) = step.filter(|st| REC_CMDS.contains(&s(st, "cmd"))) else { return };
    let plain = step
        .get("args")
        .and_then(Value::as_array)
        .is_some_and(|args| args.len() <= 4 && args.iter().all(|x| x.as_str().is_some_and(|t| t.len() <= 4000)));
    let mut rec = lock(&b.rec);
    if !rec.on || !rec.tabs.contains(&tab) || !plain || rec.steps.len() >= REC_MAX {
        return;
    }
    let mut step = step.clone();
    step["t"] = json!(crate::page::now_ms());
    rec.steps.push(step);
}
