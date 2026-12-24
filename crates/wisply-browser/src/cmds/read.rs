use super::*;

pub(super) fn spec(a: &Value) -> (Value, String) {
    let pick = |k: &str| a.get(k).filter(|_| on(a, k)).cloned().unwrap_or(Value::Null);
    let what = ["text", "ref", "css"].iter().map(|k| s(a, k)).find(|v| !v.is_empty()).unwrap_or("").to_string();
    (json!({"text": pick("text"), "ref": pick("ref"), "css": pick("css"), "gone": on(a, "gone")}), what)
}

pub(super) fn wait(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let ms = if num(a, "timeout") > 0.0 { num(a, "timeout") as u64 } else { 10_000 };
    let t0 = Instant::now();
    let took = || t0.elapsed().as_millis() as u64;
    if num(a, "ms") > 0.0 {
        thread::sleep(Duration::from_millis((num(a, "ms") as u64).min(60_000)));
        return Ok(json!(format!("ok ({} ms)", show(a.get("ms")))));
    }
    let (want, gone) = (s(a, "url").to_lowercase(), on(a, "gone"));
    if !want.is_empty() {
        while took() < ms {
            stopped(b)?;
            let url = tab.url();
            if url.to_lowercase().contains(&want) != gone {
                return Ok(json!(format!("ok ({} ms) -> {}", took(), short(&url, 80))));
            }
            thread::sleep(Duration::from_millis(100));
        }
        return Err(format!(
            "timeout after {ms} ms waiting for url {}{}",
            if gone { "to leave " } else { "" },
            s(a, "url")
        ));
    }
    let (spec, what) = spec(a);
    while took() < ms {
        let left = (ms - took()).min(4000);
        match b.call(tab, "act.waitFor", json!([spec, left]), left + 3000) {
            Ok(r) if on(&r, "ok") => return Ok(json!(format!("ok ({} ms)", took()))),
            Ok(_) => {}
            Err(_) => thread::sleep(Duration::from_millis(150)),
        }
        stopped(b)?;
    }
    Err(format!("timeout after {ms} ms waiting for {}{what}", if gone { "gone " } else { "" }))
}

pub(super) fn expect(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let (want, gone) = (s(a, "url").to_lowercase(), on(a, "gone"));
    if !want.is_empty() {
        let url = tab.url();
        return if url.to_lowercase().contains(&want) != gone {
            Ok(json!("ok"))
        } else {
            Err(format!("fail: url is {}", short(&url, 80)))
        };
    }
    let (spec, what) = spec(a);
    if on(&page(b, tab, "act.waitFor", json!([spec, 0]))?, "ok") {
        return Ok(json!("ok"));
    }
    Err(format!("fail: {}{what}", if gone { "still present: " } else { "not found: " }))
}

pub(super) fn text(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    if !on(a, "raw") {
        b.eval(tab, format!("if(!globalThis.Defuddle){{{}}}", crate::DEFUDDLE));
    }
    b.call(tab, "fmt.text", json!([a]), 25_000)
}

pub(super) fn table(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let res = page(b, tab, "act.table", json!([a.get("target")]))?;
    if on(&res, "none") {
        return Err("no table found -> try: wisply snap".into());
    }
    let rows = list(&res, "rows");
    Ok(json!(format!("{} table {} rows\n{}", s(&res, "ref"), rows.len(), rows.join("\n"))))
}

/// What the engines say to a `return` outside of every function. They read all of the code first, so nothing ran yet.
const LOOSE: [&str; 3] = ["Illegal return", "return not in function", "Return statements are only"];

pub(super) fn loose(said: &str) -> bool {
    LOOSE.iter().any(|w| said.contains(w))
}

pub(super) fn as_body(code: &str) -> String {
    format!("(async()=>{{{code}\n}})()")
}

pub(super) fn wrap(code: &str) -> String {
    let declares = code.split(['\n', ';', '{', '}']).any(|part| {
        ["const", "let", "class"]
            .iter()
            .any(|k| part.trim_start().strip_prefix(k).is_some_and(|r| r.starts_with(char::is_whitespace)))
    });
    if declares { format!("{{{code}\n}}") } else { code.to_string() }
}

pub(super) fn thrown(r: &Value) -> Option<String> {
    let d = r.get("exceptionDetails")?;
    let said = d.pointer("/exception/description").and_then(Value::as_str).unwrap_or_else(|| s(d, "text"));
    Some(said.lines().next().unwrap_or("").to_string())
}

pub(super) fn js_text(said: &str, lost: &str) -> String {
    if lost.is_empty() { format!("js: {said}") } else { format!("js: {said}\n{lost}") }
}

/// Without a debugger the page evaluates the code itself, unless its policy refuses that.
pub(super) fn in_page(b: &Browser, tab: &Tab, code: &str, ms: u64) -> Out {
    match b.call(tab, "dom.js", json!([code]), ms) {
        Err(e) if e == crate::strict::REFUSED => past_policy(b, tab, code, ms),
        other => other,
    }
}

#[cfg(not(windows))]
fn past_policy(b: &Browser, tab: &Tab, code: &str, ms: u64) -> Out {
    let mut unread = String::new();
    for reading in crate::strict::readings(code) {
        match b.outside(tab, code, &reading, ms) {
            Err(e) if e.contains(crate::strict::UNREAD) && !e.starts_with("js: ") => unread = e,
            Err(e) if e == crate::page::NAVIGATED => return Err(crate::page::GONE.into()),
            other => return other,
        }
    }
    Err(format!("js: {}", crate::strict::fault(&unread)))
}

#[cfg(windows)]
fn past_policy(_: &Browser, _: &Tab, _: &str, _: u64) -> Out {
    Err("js: this page forbids running code this way -> try: unset WISPLY_BROWSER_DOM".into())
}

/// Whether a `return` stands outside of every function only the engine knows for sure, so it is asked: the code runs as
/// it is, and as the body of a function when the engine refuses it for that.
fn evaluated(b: &Browser, tab: &Tab, code: &str) -> Out {
    let console = code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|t| t == "await");
    let ask = |expression: String, console: bool| {
        let params = json!({"expression": expression, "awaitPromise": true, "returnByValue": !console, "userGesture": true, "replMode": console, "timeout": 15000});
        b.cdp(tab, "Runtime.evaluate", params)
    };
    let r = ask(wrap(code), console)?;
    if thrown(&r).is_some_and(|said| loose(&said)) {
        return ask(as_body(code), false);
    }
    // With `await` at the top a promise as the last value comes back unopened.
    match r.pointer("/result/objectId") {
        Some(id) if thrown(&r).is_none() && r.pointer("/result/type") == Some(&json!("object")) => {
            let open = json!({"objectId": id, "functionDeclaration": "function(){return this}", "awaitPromise": true, "returnByValue": true, "userGesture": true});
            b.cdp(tab, "Runtime.callFunctionOn", open)
        }
        _ => Ok(r),
    }
}

pub(super) fn js(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "js")?;
    let code = s(a, "code");
    if !b.use_cdp {
        return in_page(b, tab, code, 20_000);
    }
    let r = evaluated(b, tab, code)?;
    if let Some(e) = thrown(&r) {
        return Err(js_text(&e, &hint(b, tab, "act.lost", json!([e, code]))));
    }
    let v = r.get("result").cloned().unwrap_or(Value::Null);
    Ok(json!(match v.get("value") {
        _ if s(&v, "type") == "undefined" => "undefined".to_string(),
        None =>
            if s(&v, "description").is_empty() {
                s(&v, "type").to_string()
            } else {
                s(&v, "description").to_string()
            },
        Some(Value::String(t)) => t.clone(),
        Some(other) => other.to_string(),
    }))
}

pub(super) fn fetch(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "fetch")?;
    let method = if s(a, "method").is_empty() { "GET" } else { s(a, "method") };
    let mut init = json!({"method": method, "credentials": if on(a, "cookies") { "include" } else { "same-origin" }});
    let body = s(a, "body");
    if !body.is_empty() {
        let kind = if body.trim_start().starts_with(['{', '[']) {
            "application/json"
        } else {
            "application/x-www-form-urlencoded"
        };
        init["body"] = json!(body);
        init["headers"] = json!({"content-type": kind});
    }
    let expr = format!(
        "fetch({},{init}).then(async r=>({{status:r.status,type:r.headers.get('content-type')||'',text:await r.text(),url:r.url}}))",
        json!(s(a, "url"))
    );
    if !b.use_cdp {
        let raw = in_page(b, tab, &expr, 25_000).map_err(|e| e.replacen("js: ", "fetch failed: ", 1))?;
        let got: Value = raw.as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
        return Ok(json!({"fetch": got}));
    }
    let r = b.cdp(
        tab,
        "Runtime.evaluate",
        json!({"expression": expr, "awaitPromise": true, "returnByValue": true, "timeout": 20000}),
    )?;
    if let Some(e) = thrown(&r) {
        return Err(format!("fetch failed: {e}"));
    }
    Ok(json!({"fetch": r.pointer("/result/value")}))
}

pub(super) fn files_word(n: usize, at: &str) -> String {
    format!("ok ({n} file{} set on {at})", if n == 1 { "" } else { "s" })
}

pub(super) const MARKED: &str = "(function markedIn(doc, id) { const el = doc.querySelector('[data-lt-mark=\"' + id + '\"]'); if (el) { el.removeAttribute('data-lt-mark'); return el; } for (const f of doc.querySelectorAll('iframe, frame')) { try { const hit = f.contentDocument && markedIn(f.contentDocument, id); if (hit) return hit; } catch (e) {} } return null; })";

pub(super) fn upload(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "upload")?;
    let r = s(a, "ref");
    let inner = frame::split(r).map(|(fid, _)| fid);
    let id = format!("u{}", Instant::now().elapsed().as_nanos() + u128::from(std::process::id()));
    let pick = "wisply snap -f \"upload|file\", then wisply upload <ref> <file>";
    let m = page(b, tab, "act.mark", json!([r, id, true]))?;
    if on(&m, "many") {
        return Err(format!(
            "{} file fields on this page, so Wisply needs the one to use -> try: {pick}",
            show(m.get("many"))
        ));
    }
    if on(&m, "gone") {
        return Err(if on(&m, "css") {
            format!("nothing on the page matches {r} -> try: {pick}")
        } else {
            format!("{r} is gone -> try: wisply snap")
        });
    }
    if on(&m, "nofile") {
        return Err(if r.is_empty() {
            format!("no file field on this page -> try: {pick}")
        } else {
            format!("no file input at or near {r} -> try: the upload button or its label")
        });
    }
    let at = if r.is_empty() { "the file field" } else { r };
    if !b.use_cdp || inner.is_some() {
        let Some(data) = a.get("data").and_then(Value::as_array) else {
            return Err(format!("an upload here needs the file data, at most 8 MB {USE_BRAVE}"));
        };
        let said = match inner {
            Some(fid) => frame::page(b, tab, fid, "dom.setFiles", json!([id, data]), 30_000)?,
            None => b.call(tab, "dom.setFiles", json!([id, data]), 30_000)?,
        };
        return if s(&said, "").is_empty() && said.as_str().unwrap_or("").is_empty() {
            Ok(json!(files_word(data.len(), at)))
        } else {
            Err(show(Some(&said)))
        };
    }
    let done = (|| {
        b.cdp(tab, "DOM.getDocument", json!({"depth": 0}))?;
        let found =
            b.cdp(tab, "Runtime.evaluate", json!({"expression": format!("{MARKED}(document, {})", json!(id))}))?;
        let object = found.pointer("/result/objectId").cloned().ok_or("file input not reachable (inside a frame?)")?;
        b.cdp(tab, "DOM.setFileInputFiles", json!({"objectId": object, "files": a.get("files")}))
    })();
    let _ = page(b, tab, "act.unmark", json!([]));
    done?;
    Ok(json!(files_word(a.get("files").and_then(Value::as_array).map_or(0, Vec::len), at)))
}

pub(super) fn viewport(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let (w, h) = (num(a, "width"), num(a, "height"));
    if tab.theirs.load(SeqCst) {
        return Err(format!(
            "{} is in a window of yours, which keeps its size -> try: wisply open <url> --new",
            tab.name()
        ));
    }
    if !b.use_cdp {
        let to = if w == 0.0 { crate::SIZE } else { (w, h) };
        b.resize(tab, to.0, to.1);
        let is = num(&b.call(tab, "dom.size", json!([to.0]), CALL_MS)?, "w");
        return match w {
            _ if (is - to.0).abs() > 1.0 => Err(format!("the page stays {is:.0} wide {USE_BRAVE}")),
            0.0 => Ok(json!("ok (viewport reset)")),
            _ => Ok(json!(format!("ok (viewport {w:.0}x{h:.0}, until wisply viewport reset)"))),
        };
    }
    if w == 0.0 {
        b.cdp(tab, "Emulation.clearDeviceMetricsOverride", json!({}))?;
        let _ = b.cdp(tab, "Emulation.setTouchEmulationEnabled", json!({"enabled": false}));
        return Ok(json!("ok (viewport reset)"));
    }
    let mobile = w <= 600.0;
    b.cdp(
        tab,
        "Emulation.setDeviceMetricsOverride",
        json!({"width": w, "height": h, "deviceScaleFactor": 0, "mobile": mobile}),
    )?;
    let _ = b.cdp(
        tab,
        "Emulation.setTouchEmulationEnabled",
        json!({"enabled": mobile, "maxTouchPoints": if mobile { 5 } else { 1 }}),
    );
    thread::sleep(Duration::from_millis(120));
    Ok(json!(format!(
        "ok (viewport {w:.0}x{h:.0}{}, until wisply viewport reset or 5 min idle)",
        if mobile { ", mobile" } else { "" }
    )))
}

pub(super) fn dismiss(b: &Browser, tab: &Arc<Tab>) -> Out {
    guard(b, tab, "dismiss")?;
    let r = page(b, tab, "act.dismiss", json!([]))?;
    if on(&r, "none") {
        return Ok(json!("no cookie banner found"));
    }
    let _ = page(b, tab, "act.settle", json!([200, 1500]));
    Ok(json!(format!("ok ({} \"{}\")", s(&r, "kind"), s(&r, "clicked"))))
}

pub(super) const RELOAD_PICTURES: &str =
    "for (const i of document.images) if (!i.naturalWidth) { const s = i.src; i.src = ''; i.src = s; }";

/// An element, or without one all that is in view, where no debugger takes the picture.
fn drawn(b: &Browser, tab: &Tab, r: &str) -> Out {
    if r.is_empty() {
        return b.picture(tab, None);
    }
    let v = rect(b, tab, r, "is gone -> try: wisply snap")?;
    let (w, h) = (num(&v, "w"), num(&v, "h"));
    let view = b.call(tab, "dom.size", json!([]), CALL_MS)?;
    let area = [num(&v, "x") - w / 2.0, num(&v, "y") - h / 2.0, w, h];
    let area = crate::picture::within(area, (num(&view, "w"), num(&view, "h")))
        .ok_or_else(|| format!("{r} is not in view -> try: wisply shot"))?;
    b.picture(tab, Some(area))
}

pub(super) fn clip_shot(b: &Browser, tab: &Arc<Tab>, r: &str, quality: f64) -> Out {
    if !b.use_cdp {
        return drawn(b, tab, r);
    }
    let v = rect(b, tab, r, "is gone -> try: wisply snap")?;
    let m = b.cdp(tab, "Page.getLayoutMetrics", json!({}))?;
    let vp = m.get("cssVisualViewport").or_else(|| m.get("visualViewport")).cloned().unwrap_or(Value::Null);
    let (w, h) = (num(&v, "w"), num(&v, "h"));
    let clip = json!({"x": num(&v, "x") - w / 2.0 + num(&vp, "pageX"), "y": num(&v, "y") - h / 2.0 + num(&vp, "pageY"), "width": w.max(1.0), "height": h.max(1.0), "scale": 1});
    let img = b.cdp(tab, "Page.captureScreenshot", json!({"format": "jpeg", "quality": quality, "clip": clip}))?;
    Ok(img.get("data").cloned().unwrap_or(Value::Null))
}

pub(super) fn pdf(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    if b.is_safari() {
        return Err(format!("Safari makes a pdf only from its own menu (File > Export as PDF) {USE_BRAVE}"));
    }
    let (background, landscape) = (a.get("background") != Some(&json!(false)), on(a, "landscape"));
    if !b.use_cdp {
        let data = printed(b, tab, landscape, background)?;
        return Ok(json!({"out": "ok", "data": data}));
    }
    let params = json!({"printBackground": background, "landscape": landscape, "preferCSSPageSize": true});
    let r = b.cdp(tab, "Page.printToPDF", params)?;
    Ok(json!({"out": "ok", "data": r.get("data").cloned().unwrap_or(Value::Null)}))
}

/// Safari shows a site's cookies to nobody but the page, and the page does not see the ones meant for its server alone.
fn page_cookies(b: &Browser, tab: &Tab, url: &str) -> Out {
    let (at, page) = (crate::url::host(url), crate::url::host(&tab.url()));
    if at != page {
        return Err(format!("Safari shows the cookies of the open page only -> try: wisply open {}", short(url, 80)));
    }
    let said = b.call(tab, "dom.js", json!(["document.cookie"]), CALL_MS)?;
    let rows: Vec<Value> = said
        .as_str()
        .unwrap_or("")
        .split("; ")
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| {
            json!({"name": name, "value": value, "domain": at, "path": "/", "session": true, "httpOnly": false,
                   "secure": url.starts_with("https:")})
        })
        .collect();
    Ok(json!({"out": "ok", "url": url, "cookies": rows}))
}

pub(super) fn cookies(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    if b.is_safari() {
        let url = if s(a, "url").is_empty() { tab.url() } else { s(a, "url").to_string() };
        return page_cookies(b, tab, &url);
    }
    let url = if s(a, "url").is_empty() { tab.url() } else { s(a, "url").to_string() };
    if !url.starts_with("http") {
        return Err(format!(
            "cookies need a web page (http or https), this tab shows {} -> try: wisply cookies <url>",
            if url.is_empty() { "nothing" } else { &url }
        ));
    }
    let rows = if b.use_cdp {
        b.cdp(tab, "Network.getCookies", json!({"urls": [url]}))?.get("cookies").cloned().unwrap_or(json!([]))
    } else {
        jar(b, tab, &url)?
    };
    Ok(json!({"out": "ok", "url": url, "cookies": rows}))
}

#[cfg(not(windows))]
fn printed(b: &Browser, tab: &Tab, landscape: bool, background: bool) -> Out {
    let data = b.native(Some(tab), crate::tools::Job::Pdf { landscape, background }, 45_000)?;
    let _ = b.call(tab, "fmt.onScreen", json!([1000]), 3000);
    Ok(data)
}

#[cfg(not(windows))]
fn jar(b: &Browser, tab: &Tab, url: &str) -> Out {
    b.native(Some(tab), crate::tools::Job::Cookies { url: url.to_string() }, CALL_MS)
}

#[cfg(windows)]
fn printed(_: &Browser, _: &Tab, _: bool, _: bool) -> Out {
    Err(format!("pdf needs the debugger -> try: {}", &USE_BRAVE[8..]))
}

#[cfg(windows)]
fn jar(_: &Browser, _: &Tab, _: &str) -> Out {
    Err(format!("cookies need the debugger -> try: {}", &USE_BRAVE[8..]))
}

pub(super) fn shot(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    if !tab.full.swap(true, SeqCst) && b.lean.load(SeqCst) && !b.shown.load(SeqCst) {
        b.eval(tab, RELOAD_PICTURES.to_string());
        let _ = page(b, tab, "act.settle", json!([300, 2500]));
    }
    let quality = if num(a, "quality") > 0.0 { num(a, "quality") } else { 70.0 };
    let (r, marks) = (s(a, "ref"), on(a, "marks"));
    if !r.is_empty() && !marks {
        return Ok(json!({"image": clip_shot(b, tab, r, quality)?}));
    }
    let mut crop = Value::Null;
    if !r.is_empty() && b.use_cdp {
        let v = rect(b, tab, r, "is gone -> try: wisply snap")?;
        let (w, h) = (num(&v, "w"), num(&v, "h"));
        crop = json!({"x": num(&v, "x") - w / 2.0, "y": num(&v, "y") - h / 2.0, "w": w, "h": h});
    }
    let mut n = Value::from(0);
    if marks {
        page(b, tab, "snap", json!([{"force": true}]))?;
        n = page(b, tab, "act.marks", json!([true]))?.get("n").cloned().unwrap_or(Value::from(0));
    }
    let taken = (|| {
        if !b.use_cdp {
            return Ok(json!({"image": drawn(b, tab, r)?, "marks": n}));
        }
        let m = b.cdp(tab, "Page.getLayoutMetrics", json!({}))?;
        let vp = m.get("cssVisualViewport").or_else(|| m.get("visualViewport")).cloned().unwrap_or(Value::Null);
        let img = b.cdp(tab, "Page.captureScreenshot", json!({"format": "jpeg", "quality": quality}))?;
        Ok::<Value, String>(
            json!({"image": img.get("data"), "crop": crop, "vw": vp.get("clientWidth"), "vh": vp.get("clientHeight"), "marks": n}),
        )
    })();
    if marks {
        let _ = page(b, tab, "act.marks", json!([false]));
    }
    taken
}
