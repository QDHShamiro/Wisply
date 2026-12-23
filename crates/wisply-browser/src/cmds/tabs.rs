use super::*;

pub(super) fn tab_line(b: &Browser, t: &Tab) -> String {
    let group = lock(&t.group).clone();
    let label = group
        .map(|g| format!("L{}", g.strip_prefix("Wisply #").or_else(|| g.strip_prefix(GROUP)).unwrap_or(&g)))
        .unwrap_or_default();
    let (used, seen) = (b.is_target(t.id), if b.is_safari() { t.front.load(SeqCst) } else { b.is_target(t.id) });
    let flags = format!("{label}{}{}", if used { "*" } else { "" }, if seen { "a" } else { "" });
    let title: String = t.title().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(50).collect();
    format!("{}{}{flags} {title} - {}", t.name(), if flags.is_empty() { "" } else { " " }, short(&t.url(), 60))
}

pub(super) fn tabs(b: &Browser, a: &Value) -> Out {
    let all = b.tabs();
    if on(a, "rows") {
        let rows: Vec<Value> = all
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"id": t.name(), "win": 1, "index": i, "active": b.is_target(t.id), "target": b.is_target(t.id)}))
            .collect();
        return Ok(json!({"out": "", "rows": rows}));
    }
    let listed = |t: &Tab| on(a, "all") || !t.theirs.load(SeqCst) || t.front.load(SeqCst) || b.is_target(t.id);
    let mut lines: Vec<String> = all.iter().filter(|t| listed(t)).map(|t| tab_line(b, t)).collect();
    let more = all.len() - lines.len();
    if more > 0 {
        lines.push(format!("+{more} other tabs of yours (wisply tabs --all lists them)"));
    }
    Ok(json!(lines.join("\n")))
}

pub(super) fn in_group(t: &Tab, label: &str) -> bool {
    lock(&t.group).as_deref().is_some_and(|g| label.is_empty() || g == label)
}

pub(super) fn only(a: &Value) -> Option<Vec<u32>> {
    a.get("only").and_then(Value::as_array).map(|ids| ids.iter().filter_map(|x| tab_id(&show(Some(x)))).collect())
}

pub(super) fn group_tabs(b: &Browser, a: &Value) -> Vec<Arc<Tab>> {
    let only = only(a);
    b.tabs()
        .into_iter()
        .filter(|t| in_group(t, s(a, "group")) && only.as_ref().is_none_or(|o| o.contains(&t.id)))
        .collect()
}

pub(super) fn cleanup(b: &Browser, a: &Value) -> Out {
    let mine = group_tabs(b, a);
    let shut: Vec<String> =
        if a.get("close") == Some(&Value::Bool(false)) { Vec::new() } else { mine.iter().map(|t| t.name()).collect() };
    if !shut.is_empty() {
        for t in &mine {
            b.close_tab(t.id);
        }
    }
    let kept = mine.len() - shut.len();
    Ok(json!({"out": "", "closed": shut.len(), "kept": kept, "why": vec!["front"; kept], "focus": [], "shut": shut}))
}

pub(super) fn keep(b: &Browser, a: &Value) -> Out {
    let picked = match tab_id(s(a, "id")) {
        Some(id) if !s(a, "id").is_empty() => b.tab(id).into_iter().collect(),
        _ => group_tabs(b, a),
    };
    for t in &picked {
        *lock(&t.group) = None;
    }
    Ok(json!({"out": "", "kept": picked.len()}))
}

pub(super) fn close_url(b: &Browser, a: &Value) -> Out {
    let bare = |u: &str| u.split_once("://").map_or(u, |(_, r)| r).to_string();
    let path = bare(s(a, "prefix"));
    let ours = |t: &Tab| !t.theirs.load(SeqCst) && !path.is_empty() && bare(&t.url()).starts_with(&path);
    let mut hits: Vec<Arc<Tab>> = b.tabs().into_iter().filter(|t| ours(t)).collect();
    hits.reverse();
    let n = if on(a, "all") { hits.len() } else { hits.len().min(1) };
    for t in hits.iter().take(n) {
        b.close_tab(t.id);
    }
    Ok(json!(format!("closed {n}")))
}

pub(super) fn close(b: &Browser, a: &Value, requested: Option<&str>) -> Out {
    let id = s(a, "id");
    let tab = if id.is_empty() {
        need_tab(b, requested)?
    } else {
        tab_id(id).and_then(|n| b.tab(n)).ok_or(format!("no tab {id} -> try: wisply tabs"))?
    };
    if tab.theirs.load(SeqCst) && !on(a, "force") {
        return Err(format!("{} is not a Wisply tab -> add --force to close it anyway", tab.name()));
    }
    b.close_tab(tab.id);
    let next = b.target().map(|t| format!(", target now {}", t.name())).unwrap_or_default();
    Ok(json!(format!("closed {}{next}", tab.name())))
}

pub(super) fn pick_tab(b: &Browser, a: &Value) -> Out {
    let id = show(a.get("id"));
    let t = tab_id(&id).and_then(|n| b.tab(n)).ok_or(format!("no tab {id} -> try: wisply tabs"))?;
    b.set_target(Some(t.id));
    Ok(json!(format!("target {} {} - {}", t.name(), trunc(&t.title(), 50), short(&t.url(), 60))))
}

pub(super) fn config(b: &Browser, a: &Value) -> Out {
    let mut cfg = lock(&b.cfg);
    cfg.blocklist = list(a, "blocklist");
    cfg.risk = list(a, "risk");
    cfg.tabs = num(a, "tabs") as usize;
    Ok(json!({}))
}

pub(super) fn downloads(b: &Browser) -> Out {
    let all = lock(&b.downloads);
    if all.is_empty() {
        return Ok(json!("no downloads"));
    }
    Ok(json!(all.iter().rev().take(8).cloned().collect::<Vec<_>>().join("\n")))
}
