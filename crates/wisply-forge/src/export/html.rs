//! `-o model.html`: one file with the model and a viewer in it. It opens with a double click, needs
//! no library and no network (the page forbids itself every request), on the desk and on a phone.

use crate::pipeline::Model;
use crate::tex::Tex;

const PAGE: &str = include_str!("view/view.html");
const CSS: &str = include_str!("view/view.css");
const JS: &str = include_str!("view/view.js");

pub fn write(model: &Model, texs: &[Option<Tex>]) -> Vec<u8> {
    let glb = base64(&super::glb::write(model, texs));
    let mut out = String::with_capacity(glb.len() + PAGE.len() + CSS.len() + JS.len());
    // one pass over the page, so nothing inside a value is ever taken for a placeholder
    let mut rest = PAGE;
    while let Some((head, tail)) = rest.split_once("{{") {
        let (key, after) = tail.split_once("}}").unwrap_or((tail, ""));
        out.push_str(head);
        match key {
            "title" => out.push_str(&escape(&model.name)),
            "css" => out.push_str(CSS),
            "js" => out.push_str(JS),
            "glb" => out.push_str(&glb),
            _ => {}
        }
        rest = after;
    }
    out.push_str(rest);
    out.into_bytes()
}

/// Text for a place between tags or inside a quoted attribute.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                out.push(ABC[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_and_escape() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(escape("<b a=\"1\">'&"), "&lt;b a=&quot;1&quot;&gt;&#39;&amp;");
    }
}
