//! The frame commands in Safari: `js/safari-frame.js` goes from the page into the frames of its own site. Safari keeps
//! the frames of other sites shut, and the answer says where such a page can be read instead.

use super::*;

/// What the page says about a frame that has no page functions yet.
const BARE: &str = "__bare";
pub(super) const SHUT: &str = "Safari keeps Wisply out of this frame";

pub(super) fn ask(b: &Browser, tab: &Tab, id: &str, f: &str, args: &Value, ms: u64) -> Out {
    let go = |driver: Value| b.call(tab, "safari.into", json!([id, f, args, driver]), ms);
    match go(Value::Null) {
        Err(e) if e == BARE => go(json!(crate::safari_driver())),
        told => told,
    }
}

pub(super) fn all(b: &Browser, tab: &Tab) -> Result<Vec<Frame>, String> {
    let told = b.call(tab, "safari.frames", json!([]), CALL_MS)?;
    let frame = |f: &Value| Frame {
        fid: 0,
        session: None,
        id: s(f, "id").to_string(),
        url: s(f, "url").to_string(),
        root: false,
        path: f["path"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect(),
    };
    let mut out: Vec<Frame> = told.as_array().into_iter().flatten().map(frame).collect();
    number(tab, &mut out);
    Ok(out)
}
