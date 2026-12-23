use super::*;

pub(super) fn click(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "click")?;
    let (f, option) = find_ref(b, tab, a)?;
    if let Some(option) = option {
        return select(b, tab, &json!({"ref": f, "option": option}));
    }
    let r = rect(b, tab, &f, "is gone (page changed) -> try: wisply snap")?;
    if !s(&r, "list").is_empty() && !on(a, "force") {
        return Ok(list_text(&f, s(&r, "list")).into());
    }
    if !s(&r, "covered").is_empty() && !on(a, "force") {
        return Err(covered_text(&f, s(&r, "covered"), &hint(b, tab, "act.over", json!([f]))));
    }
    if !on(a, "yes") && risky(b, s(&r, "name")) {
        return Err(format!("confirm: \"{}\" looks irreversible -> rerun with --yes", trunc(s(&r, "name"), 50)));
    }
    let (before, title) = (tab.url(), tab.title());
    let (x, y) = xy(&r);
    let watch = tab.watch();
    let button = a.get("button").and_then(Value::as_str);
    let inner = frame::split(&f).map(|(fid, r)| (fid, r.to_string()));
    if let Some((fid, _)) = &inner {
        let _ = frame::page(b, tab, *fid, "act.armClick", json!([]), CALL_MS);
    }
    if let Err(e) = input::click(b, tab, x, y, button, num(a, "count") as u64)
        && tab.dialog_line().is_none()
    {
        return Err(e);
    }
    let mut note = "";
    if let Some((fid, r)) = &inner
        && tab.dialog_line().is_none()
    {
        let seen = (0..3).any(|_| {
            thread::sleep(Duration::from_millis(60));
            frame::page(b, tab, *fid, "act.clickSeen", json!([]), CALL_MS).is_ok_and(|v| on(&v, "seen"))
        });
        if !seen && frame::page(b, tab, *fid, "act.domClick", json!([r]), CALL_MS).is_ok_and(|v| on(&v, "ok")) {
            note = " (the click did not reach the frame, so it was made inside it)";
        }
    }
    let href = s(&r, "href");
    let leaves = !href.is_empty()
        && !on(&r, "blank")
        && !href.to_lowercase().starts_with("javascript:")
        && page_key(href) != page_key(&before);
    let extra = format!("{}{note}", if s(a, "text").is_empty() { String::new() } else { format!(" {f}") });
    let target = json!({"ref": f, "line": r.get("line")});
    after(
        b,
        tab,
        After { before, extra, start_ms: if leaves { 3000 } else { 100 }, title: Some(title), target, watch: &watch },
    )
}

pub(super) fn put_text(
    b: &Browser,
    tab: &Tab,
    r: &str,
    at: (f64, f64),
    text: &str,
    append: bool,
) -> Result<(), String> {
    let fo = page(b, tab, "act.focusFor", json!([r, append]))?;
    if on(&fo, "list") {
        return Err(format!("{r} is a list, not a text field -> try: wisply select {r} \"<option>\""));
    }
    if !s(&fo, "box").is_empty() {
        return Err(format!("{r} is a {}, not a text field -> try: wisply check {r}", s(&fo, "box")));
    }
    if !on(&fo, "focused") {
        input::click(b, tab, at.0, at.1, None, 1)?;
    }
    let typed = input::insert(b, tab, text);
    let v = page(b, tab, "act.valueOf", json!([r])).unwrap_or_else(|_| json!({"value": text}));
    match v.get("value").and_then(Value::as_str) {
        Some(now) if !text.is_empty() && !now.contains(text) => {
            let full = if append { format!("{now}{text}") } else { text.to_string() };
            page(b, tab, "act.setValue", json!([r, full])).map(|_| ())
        }
        _ => typed,
    }
}

pub(super) fn seen_after(b: &Browser, tab: &Tab, f: &str, r: &str) -> Option<bool> {
    let mut seen = None;
    for i in 0..3 {
        if i > 0 {
            thread::sleep(Duration::from_millis(60));
        }
        seen = page(b, tab, f, json!([r])).ok().and_then(|v| v.get("seen").and_then(Value::as_bool));
        if seen != Some(false) {
            break;
        }
    }
    seen
}

pub(super) fn type_text(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "type")?;
    let f = resolve_ref(b, tab, a)?;
    let r = rect(b, tab, &f, "is gone -> try: wisply snap")?;
    let text = show(a.get("value"));
    put_text(b, tab, &f, xy(&r), &text, on(a, "append"))?;
    let watch = tab.watch();
    let before = tab.url();
    let mut lost = "";
    if on(a, "enter") {
        let _ = page(b, tab, "act.armKey", json!([f]));
        input::press(b, tab, "Enter")?;
        if seen_after(b, tab, "act.keySeen", &f) == Some(false) {
            let done = page(b, tab, "act.domEnter", json!([f])).unwrap_or(Value::Null);
            if on(&done, "ok") {
                lost = " (the Enter did not reach the page, so it was sent inside it)";
            }
        }
    }
    let shown =
        if on(a, "secret") { format!("{} secret chars", units(&text)) } else { format!("{} chars", units(&text)) };
    let extra = format!(" (typed {shown}){lost}");
    after(b, tab, After { before, extra, start_ms: 100, title: None, target: Value::Null, watch: &watch })
}

pub(super) fn truthy(v: &str) -> bool {
    ["1", "true", "on", "yes", "x", "checked", "an", "ja"].contains(&v.trim().to_lowercase().as_str())
}

pub(super) fn fill(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "fill")?;
    let pairs = a.get("pairs").and_then(Value::as_array).cloned().unwrap_or_default();
    let labels: Vec<&str> = pairs.iter().map(|p| s(p, "label")).collect();
    let found = page(b, tab, "act.fields", json!([labels]))?;
    let mut done: Vec<String> = Vec::new();
    let mut last = String::new();
    for (fld, pair) in found.as_array().into_iter().flatten().zip(&pairs) {
        let (value, label, r) = (show(pair.get("value")), s(fld, "label"), s(fld, "ref"));
        if on(fld, "none") {
            let filled = if done.is_empty() { "none".to_string() } else { done.join(", ") };
            return Err(format!(
                "no field for \"{label}\" (filled: {filled}) -> try: wisply snap -f {}",
                label.split(' ').next().unwrap_or("")
            ));
        }
        let at = xy(&page(b, tab, "rect", json!([r]))?);
        let role = s(fld, "role");
        if ["checkbox", "radio", "switch"].contains(&role) {
            let st = page(b, tab, "act.checked", json!([r]))?;
            if on(&st, "on") != truthy(&value) || role == "radio" {
                input::click(b, tab, at.0, at.1, None, 1)?;
            }
        } else if s(fld, "tag") == "SELECT" {
            let sel = page(b, tab, "act.selectOpt", json!([r, value]))?;
            if sel.get("missing").is_some_and(Value::is_array) {
                return Err(format!("\"{value}\" not in {label}: {}", list(&sel, "missing").join(" | ")));
            }
        } else {
            put_text(b, tab, r, at, &value, false)?;
        }
        done.push(format!("{r} {label}"));
        last = r.to_string();
    }
    let mut extra = format!(" (filled {})", done.join(", "));
    if !on(a, "submit") || last.is_empty() {
        return Ok(json!(format!("ok{extra}")));
    }
    let sub = page(b, tab, "act.submitOf", json!([last]))?;
    let sref = s(&sub, "ref");
    if !sref.is_empty() && !on(a, "yes") && risky(b, s(&sub, "name")) {
        let name = trunc(s(&sub, "name"), 50);
        return Err(format!(
            "filled, but submit \"{name}\" looks irreversible -> rerun with --yes, or: wisply click {sref} --yes"
        ));
    }
    let watch = tab.watch();
    let before = tab.url();
    if sref.is_empty() {
        input::press(b, tab, "Enter")?;
        extra.push_str(", submitted with Enter");
    } else {
        let at = xy(&page(b, tab, "rect", json!([sref]))?);
        input::click(b, tab, at.0, at.1, None, 1)?;
        extra.push_str(&format!(", submitted via {sref}"));
    }
    after(b, tab, After { before, extra, start_ms: 100, title: None, target: Value::Null, watch: &watch })
}

pub(super) fn press(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "press")?;
    let watch = tab.watch();
    let x = plain(tab, &watch, String::new());
    for k in list(a, "keys") {
        input::press(b, tab, &k)?;
    }
    after(b, tab, x)
}

pub(super) fn select(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "select")?;
    let f = resolve_ref(b, tab, a)?;
    let option = show(a.get("option"));
    let watch = tab.watch();
    let x = plain(tab, &watch, String::new());
    let sel = page(b, tab, "act.selectOpt", json!([f, option]))?;
    if on(&sel, "gone") {
        return Err(format!("{f} is gone -> try: wisply snap"));
    }
    if on(&sel, "notSelect") {
        return Err(format!("{f} is not a <select> -> click it, then click the option text"));
    }
    if sel.get("missing").is_some_and(Value::is_array) {
        return Err(format!("\"{option}\" not found, options: {}", list(&sel, "missing").join(" | ")));
    }
    after(b, tab, After { extra: format!(" (selected \"{}\")", show(sel.get("chosen"))), ..x })
}

pub(super) fn check(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "check")?;
    let f = resolve_ref(b, tab, a)?;
    let st = page(b, tab, "act.checked", json!([f]))?;
    if on(&st, "gone") {
        return Err(format!("{f} is gone -> try: wisply snap"));
    }
    let want = a.get("on") != Some(&Value::Bool(false));
    let word = if want { "on" } else { "off" };
    if st.get("on") == Some(&Value::Bool(want)) {
        return Ok(json!(format!("ok (already {word})")));
    }
    let (x, y) = xy(&page(b, tab, "rect", json!([f]))?);
    let watch = tab.watch();
    let then = plain(tab, &watch, format!(" ({word})"));
    input::click(b, tab, x, y, None, 1)?;
    after(b, tab, then)
}

pub(super) fn hover(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let f = resolve_ref(b, tab, a)?;
    let (x, y) = xy(&rect(b, tab, &f, "is gone -> try: wisply snap")?);
    let watch = tab.watch();
    let then = plain(tab, &watch, String::new());
    input::hover(b, tab, x, y)?;
    after(b, tab, then)
}

pub(super) fn drag(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    guard(b, tab, "drag")?;
    let r1 = page(b, tab, "rect", json!([s(a, "from")]))?;
    let r2 = page(b, tab, "rect", json!([s(a, "to"), {"noScroll": true}]))?;
    if on(&r1, "gone") || on(&r2, "gone") {
        return Err("a ref is gone -> try: wisply snap".into());
    }
    let watch = tab.watch();
    let then = plain(tab, &watch, String::new());
    let aim = || {
        let v = page(b, tab, "act.viewSize", json!([]))?;
        let (x, y) = xy(&r2);
        if x >= 0.0 && y >= 0.0 && x < num(&v, "w") && y < num(&v, "h") {
            return Ok((x, y));
        }
        Ok(xy(&rect(b, tab, s(a, "to"), "is gone -> try: wisply snap")?))
    };
    input::drag(b, tab, xy(&r1), aim)?;
    after(b, tab, then)
}

pub(super) fn scroll(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let info = page(b, tab, "act.scrollInfo", json!([]))?;
    let (vh, h) = (num(&info, "vh"), num(&info, "h"));
    let (mut x, mut y) = ((num(&info, "vw") / 2.0).round(), (vh / 2.0).round());
    let r = s(a, "ref");
    if !r.is_empty() {
        let v = page(b, tab, "rect", json!([r, {"noScroll": true}]))?;
        if on(&v, "gone") {
            return Err(format!("{r} is gone -> try: wisply snap"));
        }
        (x, y) = xy(&v);
    }
    let dir = if s(a, "dir").is_empty() { "down" } else { s(a, "dir") };
    let up = dir == "up";
    let end = if up || dir == "top" { "top" } else { "end" };
    let step = (vh * 0.8).round();
    let go = |dy: f64, to: Option<&str>| -> Result<Option<Value>, String> {
        let st = page(b, tab, "act.scrollBy", json!([x, y, dy, to]))?;
        if on(&st, "moved") || on(&st, "scrollable") {
            return Ok(Some(st));
        }
        let by = match to {
            Some("top") => -h,
            Some("bottom") => h,
            _ => dy,
        };
        input::wheel(b, tab, x, y, by)?;
        Ok(None)
    };
    let until = s(a, "until");
    let last = if dir == "top" || dir == "bottom" {
        go(0.0, Some(dir))?
    } else if !until.is_empty() {
        let max = if num(a, "max") > 0.0 { num(a, "max") as u32 } else { 12 };
        for i in 0..max {
            stopped(b)?;
            if on(&page(b, tab, "act.visibleText", json!([until]))?, "ok") {
                return Ok(json!(format!("found \"{}\" after {i} scrolls", trunc(until, 40))));
            }
            let st = go(if up { -step } else { step }, None)?;
            if st.is_some_and(|v| !on(&v, "moved")) {
                return Err(format!("\"{until}\" not found (reached the {end} after {i} scrolls)"));
            }
            let _ = page(b, tab, "act.settle", json!([150, 1200]));
        }
        return Err(format!("\"{until}\" not found after {max} scrolls"));
    } else {
        let px = if num(a, "delta") == 0.0 { step } else { num(a, "delta") };
        go(if up { -px } else { px }, None)?
    };
    let _ = page(b, tab, "act.settle", json!([150, 1500]));
    if let Some(st) = last {
        let note = if on(&st, "moved") { String::new() } else { format!(", already at the {end}") };
        return Ok(json!(format!("ok (scroll {}%{note})", show(st.get("pct")))));
    }
    let now = page(b, tab, "act.scrollInfo", json!([]))?;
    let pct = (num(&now, "y") / (num(&now, "h") - num(&now, "vh")).max(1.0) * 100.0).round();
    Ok(json!(format!("ok (scroll {:.0}%)", pct.clamp(0.0, 100.0))))
}
