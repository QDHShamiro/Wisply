//! The frame commands on WebKit: the frames report to `webframes`, the host asks them one by one.

use super::*;
use crate::page::{GONE, NAVIGATED, NO_FRAME};

/// How long a frame may take to say where it is before it counts as gone.
const WHO_MS: u64 = 700;

fn ask(b: &Browser, tab: &Tab, id: &str, f: &str, args: &Value, ms: u64) -> Out {
    #[cfg(target_os = "macos")]
    if b.is_safari() {
        return safari::ask(b, tab, id, f, args, ms);
    }
    b.finish(b.ask_frame(tab, id, f, args), ms)
}

pub(super) fn all(b: &Browser, tab: &Tab) -> Result<Vec<Frame>, String> {
    #[cfg(target_os = "macos")]
    if b.is_safari() {
        return safari::all(b, tab);
    }
    let ids = lock(&tab.children).clone();
    let asked: Vec<_> = ids.iter().map(|id| b.ask_frame(tab, id, "who", &json!([]))).collect();
    let mut out = Vec::new();
    for (id, waiter) in ids.into_iter().zip(asked) {
        match b.finish(waiter, WHO_MS) {
            Ok(who) => {
                let path = who["path"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                let url = s(&who, "url").to_string();
                out.push(Frame { fid: 0, session: None, id, url, root: false, path });
            }
            Err(e) if e.starts_with("dialog open") => return Err(e),
            Err(_) => lock(&tab.children).retain(|k| *k != id),
        }
    }
    number(tab, &mut out);
    Ok(out)
}

pub(super) fn call(b: &Browser, tab: &Tab, fr: &Frame, f: &str, args: &Value, ms: u64) -> Out {
    ask(b, tab, &fr.id, f, args, ms).map_err(|e| match e.as_str() {
        NAVIGATED => GONE.into(),
        NO_FRAME => format!("frame f{} is gone -> try: wisply snap", fr.fid),
        _ if f.starts_with("fmt.") || f.starts_with("dom.") => e,
        #[cfg(target_os = "macos")]
        _ if e.starts_with(safari::SHUT) || e == GONE => e,
        _ if e.starts_with("dialog open") || e.starts_with("page did not answer") => e,
        _ => format!("page script error: {e} -> try: wisply text or wisply shot"),
    })
}

/// Runs a driver function in the document around the frame at `path`: the top page or another frame.
fn around(b: &Browser, tab: &Tab, frames: &[Frame], path: &[u64], f: &str) -> Out {
    let (at, up) = path.split_last().ok_or("not a frame")?;
    let args = json!([at]);
    if up.is_empty() {
        return b.call(tab, f, args, CALL_MS);
    }
    let gone = "the frame around it is gone -> try: wisply snap";
    let parent = frames.iter().find(|fr| fr.path == up).ok_or(gone)?;
    ask(b, tab, &parent.id, f, &args, CALL_MS)
}

/// Where the frame's view starts on the top page, inner frames first: scrolling one into view can move the outer.
pub(super) fn origin(b: &Browser, tab: &Tab, fr: &Frame) -> Result<(f64, f64), String> {
    let frames = all(b, tab)?;
    let (mut x, mut y) = (0.0, 0.0);
    for end in (1..=fr.path.len()).rev() {
        let at = around(b, tab, &frames, &fr.path[..end], "dom.frameBox")?;
        x += num(&at, "x");
        y += num(&at, "y");
    }
    Ok((x, y))
}

/// Typed text goes where the top page's focus leads, so the frames on the way get it first.
pub(super) fn focus(b: &Browser, tab: &Tab, fr: &Frame) -> Result<(), String> {
    let frames = all(b, tab)?;
    for end in 1..=fr.path.len() {
        around(b, tab, &frames, &fr.path[..end], "dom.focusFrame")?;
    }
    Ok(())
}

/// Input without a debugger lands on the frame element; `into` names the frame it was meant for.
pub fn follow(b: &Browser, tab: &Tab, f: &str, mut args: Value, mut res: Value) -> Result<(), String> {
    let mut path = Vec::new();
    while let Some(at) = res.get("into").and_then(Value::as_u64).filter(|_| path.len() < 8) {
        path.push(at);
        let Some(fr) = all(b, tab)?.into_iter().find(|fr| fr.path == path) else { break };
        if res.get("x").is_some() {
            args[0] = res["x"].clone();
            args[1] = res["y"].clone();
        }
        res = call(b, tab, &fr, f, &args, CALL_MS)?;
    }
    Ok(())
}
