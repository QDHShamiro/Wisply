use super::*;

#[cfg(target_os = "macos")]
mod safari;
#[cfg(not(windows))]
mod webkit;
#[cfg(not(windows))]
pub use webkit::follow;

const FRAME_WAIT: Duration = Duration::from_secs(3);
const WORLD: &str = "wisply";

pub(super) struct Frame {
    pub fid: usize,
    session: Option<String>,
    id: String,
    url: String,
    root: bool,
    /// Which child of which child of the top page it is.
    #[cfg(not(windows))]
    path: Vec<u64>,
}

pub(super) fn split(r: &str) -> Option<(usize, &str)> {
    let (f, e) = r.split_once('.')?;
    let fid = f.strip_prefix('f')?.parse().ok()?;
    (e.starts_with('e') && e[1..].bytes().all(|c| c.is_ascii_digit()) && e.len() > 1).then_some((fid, e))
}

fn attach(b: &Browser, tab: &Tab) -> Result<(), String> {
    if !b.use_cdp {
        return Err(format!("frames need the Windows engine {USE_BRAVE}"));
    }
    if !tab.attached.swap(true, SeqCst) {
        let auto = json!({"autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true});
        if let Err(e) = b.cdp(tab, "Target.setAutoAttach", auto) {
            tab.attached.store(false, SeqCst);
            return Err(e);
        }
        thread::sleep(Duration::from_millis(120));
    }
    Ok(())
}

fn walk(node: &Value, session: &Option<String>, root: bool, keep_root: bool, out: &mut Vec<Frame>) {
    let (id, url) = (s(&node["frame"], "id"), s(&node["frame"], "url"));
    if !id.is_empty() && (!root || keep_root) {
        out.push(Frame {
            fid: 0,
            session: session.clone(),
            id: id.to_string(),
            url: url.to_string(),
            root,
            #[cfg(not(windows))]
            path: Vec::new(),
        });
    }
    for child in node.get("childFrames").and_then(Value::as_array).into_iter().flatten() {
        walk(child, session, false, keep_root, out);
    }
}

fn all(b: &Browser, tab: &Tab) -> Result<Vec<Frame>, String> {
    #[cfg(not(windows))]
    if !b.use_cdp {
        return webkit::all(b, tab);
    }
    attach(b, tab)?;
    let mut out = Vec::new();
    let top = b.cdp(tab, "Page.getFrameTree", json!({}))?;
    walk(&top["frameTree"], &None, true, false, &mut out);
    for sess in lock(&tab.sessions).clone() {
        let inner = Some(sess.id);
        if let Ok(tree) = b.cdp_in(tab, inner.as_deref(), "Page.getFrameTree", json!({})) {
            walk(&tree["frameTree"], &inner, true, true, &mut out);
        }
    }
    number(tab, &mut out);
    Ok(out)
}

/// A frame keeps its number for as long as it lives.
fn number(tab: &Tab, frames: &mut [Frame]) {
    let mut known = lock(&tab.frames);
    for f in frames {
        f.fid = match known.iter().position(|k| *k == f.id) {
            Some(at) => at + 1,
            None => {
                known.push(f.id.clone());
                known.len()
            }
        };
    }
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_lowercase()
}

pub(super) fn find(b: &Browser, tab: &Tab, host: &str) -> Result<Frame, String> {
    let bare = host.split_once("://").map_or(host, |(_, r)| r);
    let want = bare.trim_end_matches(['.', '…']).to_lowercase();
    if want.is_empty() {
        return Err("--frame needs a host -> try: wisply snap (iframe lines name it)".into());
    }
    let end = Instant::now() + FRAME_WAIT;
    loop {
        let mut frames: Vec<Frame> = all(b, tab)?.into_iter().filter(|f| !f.url.is_empty()).collect();
        let hit = frames.iter().position(|f| f.url.to_lowercase().contains(&want)).or_else(|| {
            frames.iter().position(|f| {
                let h = host_of(&f.url);
                !h.is_empty() && (h.starts_with(&want) || want.starts_with(&h))
            })
        });
        if let Some(at) = hit {
            return Ok(frames.swap_remove(at));
        }
        if Instant::now() >= end {
            let mut hosts: Vec<String> = Vec::new();
            for h in frames.iter().map(|f| host_of(&f.url)).filter(|h| !h.is_empty()) {
                if !hosts.contains(&h) && hosts.len() < 6 {
                    hosts.push(h);
                }
            }
            let now = if hosts.is_empty() {
                " (no frames yet: the page may still be loading)".to_string()
            } else {
                format!(" (frames now: {})", hosts.join(", "))
            };
            return Err(format!("no frame matching {host}{now} -> try: wisply snap"));
        }
        thread::sleep(Duration::from_millis(200));
    }
}

fn by_fid(b: &Browser, tab: &Tab, fid: usize) -> Result<Frame, String> {
    all(b, tab)?.into_iter().find(|f| f.fid == fid).ok_or(format!("frame f{fid} is gone -> try: wisply snap"))
}

pub(super) fn call(b: &Browser, tab: &Tab, fr: &Frame, f: &str, args: &Value, ms: u64) -> Out {
    #[cfg(not(windows))]
    if !b.use_cdp {
        return webkit::call(b, tab, fr, f, args, ms);
    }
    let sess = fr.session.as_deref();
    let made = b.cdp_in(tab, sess, "Page.createIsolatedWorld", json!({"frameId": fr.id, "worldName": WORLD}));
    let world = made.map_err(|_| format!("frame f{} is gone -> try: wisply snap", fr.fid))?;
    let ctx = world.get("executionContextId").cloned().unwrap_or(Value::Null);
    let expr = format!(
        "(async()=>{{if(!window.__wcall)return{{__missing:true}};try{{return{{v:await window.__wcall({},{args})}}}}catch(e){{return{{__error:String((e&&e.message)||e).slice(0,400)}}}}}})()",
        json!(f)
    );
    let run = |code: &str| {
        let params =
            json!({"expression": code, "contextId": ctx, "awaitPromise": true, "returnByValue": true, "timeout": ms});
        b.cdp_in(tab, sess, "Runtime.evaluate", params)
    };
    let mut r = run(&expr)?;
    if r.pointer("/result/value/__missing").is_some() {
        run(&format!("window.__wframe=1;window.ipc={{postMessage(){{}}}};{}", crate::bundle(tab.id)))?;
        r = run(&expr)?;
    }
    if let Some(e) = thrown(&r) {
        return Err(format!("page script error: {e} -> try: wisply text or wisply shot"));
    }
    let v = r.pointer("/result/value").cloned().unwrap_or(Value::Null);
    if v.get("__missing").is_some() {
        return Err("cannot script this frame -> try: wisply shot".into());
    }
    match v.get("__error").and_then(Value::as_str) {
        Some(e) if f.starts_with("fmt.") || f.starts_with("dom.") => Err(e.to_string()),
        Some(e) => Err(format!("page script error: {e} -> try: wisply text or wisply shot")),
        None => Ok(v.get("v").cloned().unwrap_or(Value::Null)),
    }
}

fn owner_box(b: &Browser, tab: &Tab, session: Option<&str>, frame: &str) -> Result<(f64, f64), String> {
    let gone = |_| "the frame is not on the page any more -> try: wisply snap".to_string();
    let owner = b.cdp_in(tab, session, "DOM.getFrameOwner", json!({"frameId": frame})).map_err(gone)?;
    let model = b
        .cdp_in(tab, session, "DOM.getBoxModel", json!({"backendNodeId": owner.get("backendNodeId")}))
        .map_err(gone)?;
    let at = |i: usize| model.pointer(&format!("/model/content/{i}")).and_then(Value::as_f64).unwrap_or(0.0);
    Ok((at(0), at(1)))
}

fn root_origin(b: &Browser, tab: &Tab, session: Option<&str>, depth: u32) -> Result<(f64, f64), String> {
    let Some(sid) = session else { return Ok((0.0, 0.0)) };
    let found = lock(&tab.sessions).iter().find(|s| s.id == sid).cloned();
    let sess = found.filter(|_| depth < 8).ok_or("the frame is not on the page any more -> try: wisply snap")?;
    let (x, y) = owner_box(b, tab, sess.parent.as_deref(), &sess.target)?;
    let (ux, uy) = root_origin(b, tab, sess.parent.as_deref(), depth + 1)?;
    Ok((x + ux, y + uy))
}

fn origin(b: &Browser, tab: &Tab, fr: &Frame) -> Result<(f64, f64), String> {
    #[cfg(not(windows))]
    if !b.use_cdp {
        return webkit::origin(b, tab, fr);
    }
    let up = root_origin(b, tab, fr.session.as_deref(), 0)?;
    if fr.root {
        return Ok(up);
    }
    let (x, y) = owner_box(b, tab, fr.session.as_deref(), &fr.id)?;
    Ok((x + up.0, y + up.1))
}

fn tag(text: &str, fid: usize) -> String {
    let own = |line: &str| {
        let digits = line.strip_prefix('e').map_or(0, |r| r.bytes().take_while(u8::is_ascii_digit).count());
        digits > 0 && line.as_bytes().get(1 + digits) == Some(&b' ')
    };
    text.split('\n').map(|l| if own(l) { format!("f{fid}.{l}") } else { l.to_string() }).collect::<Vec<_>>().join("\n")
}

pub(super) fn page(b: &Browser, tab: &Tab, fid: usize, f: &str, args: Value, ms: u64) -> Out {
    let fr = by_fid(b, tab, fid)?;
    #[cfg(not(windows))]
    if !b.use_cdp && f == "act.focusFor" {
        webkit::focus(b, tab, &fr)?;
    }
    let mut res = call(b, tab, &fr, f, &args, ms)?;
    if res.get("x").is_some_and(Value::is_number) && res.get("y").is_some_and(Value::is_number) {
        let (ox, oy) = origin(b, tab, &fr)?;
        res["x"] = json!((num(&res, "x") + ox).round());
        res["y"] = json!((num(&res, "y") + oy).round());
    }
    if let Some(line) = res.get("line").and_then(Value::as_str).map(|l| tag(l, fid)) {
        res["line"] = json!(line);
    }
    Ok(match res {
        Value::String(text) => json!(tag(&text, fid)),
        other => other,
    })
}

pub(super) fn snap(b: &Browser, tab: &Tab, a: &Value) -> Out {
    let host = s(a, "frame");
    let fr = find(b, tab, host)?;
    let mut opts = a.clone();
    opts["force"] = json!(true);
    let res = call(b, tab, &fr, "fmt.snap", &json!([opts]), CALL_MS)?;
    let text = tag(s(&res, "out"), fr.fid);
    let head = format!("[{}]", tab.name());
    Ok(json!(match text.strip_prefix(&head) {
        Some(rest) => format!("[{} frame {host}]{rest}", tab.name()),
        None => text,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_refs_split_into_frame_and_ref() {
        assert_eq!(split("f2.e14"), Some((2, "e14")));
        assert_eq!(split("e14"), None);
        assert_eq!(split("f2.e"), None);
        assert_eq!(split("foo.bar"), None);
    }

    #[test]
    fn only_ref_lines_get_the_frame_prefix() {
        assert_eq!(
            tag("[t1] Page - x\ne3 button \"Go\"\nelse text\ne4x no", 2),
            "[t1] Page - x\nf2.e3 button \"Go\"\nelse text\ne4x no"
        );
    }

    #[test]
    fn hosts_are_read_from_urls() {
        assert_eq!(host_of("http://Localhost:8080/frame?x=1"), "localhost:8080");
        assert_eq!(host_of("about:blank"), "about:blank");
    }
}
