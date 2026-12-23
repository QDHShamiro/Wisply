// pdf, cookies and storage: what a page saved, and the page as a PDF file.
use std::fs;

use base64::Engine;
use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail, out_file};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::shot::out_path;
use super::{CALL_TIMEOUT, call, obj, out};

const PDF_WAIT: f64 = 60.0;
const VALUE_CHARS: usize = 80;

pub fn pdf(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let path = out_path(ctx, c, &["pdf"], "wisply pdf --out C:/docs/page.pdf")?;
    let args = obj(json!({"landscape": c.on("landscape"), "background": !c.on("no-background")}));
    let msg = call(d, ctx, "pdf", args, PDF_WAIT)?;
    let data = msg.get("data").and_then(Value::as_str).unwrap_or("");
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|_| Fail::new("the browser sent no PDF"))?;
    if !bytes.starts_with(b"%PDF") {
        return Err(Fail::new("the browser sent no PDF"));
    }
    let path = path.unwrap_or_else(|| out_file(&d.home.join("out"), "page", "pdf"));
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    fs::write(&path, &bytes).map_err(|e| Fail::new(format!("cannot write {}: {e}", path.display())))?;
    // Firefox writes the file itself and says when it left pages out.
    let note = msg.get("note").and_then(Value::as_str).map(|n| format!(" - {n}")).unwrap_or_default();
    Ok(format!("ok (PDF, {} KB): {}{note}", bytes.len().div_ceil(1024), path.display()))
}

fn field<'a>(row: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| row.get(*k))
}

fn text(row: &Value, keys: &[&str]) -> String {
    field(row, keys).and_then(Value::as_str).unwrap_or("").to_string()
}

fn flag(row: &Value, keys: &[&str]) -> bool {
    field(row, keys).and_then(Value::as_bool).unwrap_or(false)
}

fn cut(value: &str) -> String {
    let mut short: String = value.chars().take(VALUE_CHARS).collect();
    if short.len() < value.len() {
        short.push_str("...");
    }
    short
}

/// One line per cookie. The extension (chrome.cookies) and the Wisply browser (CDP) name
/// some fields differently, both are read here.
pub fn cookie_lines(rows: &[Value], values: bool) -> Vec<String> {
    let mut lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let value = text(row, &["value"]);
            let expires = field(row, &["expirationDate", "expires"]).and_then(Value::as_f64).unwrap_or(-1.0);
            let session = flag(row, &["session"]) || expires <= 0.0;
            let mut tags = Vec::new();
            if session {
                tags.push("session".to_string());
            } else {
                let [y, mo, d, ..] = wisply_core::local_parts(expires);
                tags.push(format!("expires {y:04}-{mo:02}-{d:02}"));
            }
            if flag(row, &["httpOnly"]) {
                tags.push("httpOnly".into());
            }
            if flag(row, &["secure"]) {
                tags.push("secure".into());
            }
            let shown = if values { format!(" = {}", cut(&value)) } else { format!(" ({} chars)", value.len()) };
            format!(
                "{}{shown}  {}{}  {}",
                text(row, &["name"]),
                text(row, &["domain"]),
                text(row, &["path"]),
                tags.join(", ")
            )
        })
        .collect();
    lines.sort();
    lines
}

pub fn cookies(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let mut args = Map::new();
    if let Some(url) = c.pos.first() {
        args.insert("url".into(), json!(super::normalize_url(url)));
    }
    let msg = call(d, ctx, "cookies", args, CALL_TIMEOUT)?;
    let site = msg.get("url").and_then(Value::as_str).unwrap_or("this page").to_string();
    let rows = msg.get("cookies").and_then(Value::as_array).cloned().unwrap_or_default();
    if rows.is_empty() {
        return Ok(format!("no cookies for {site}"));
    }
    let mut lines = vec![format!(
        "{} cookies for {site}{}",
        rows.len(),
        if c.on("values") { "" } else { " (--values shows them)" }
    )];
    lines.extend(cookie_lines(&rows, c.on("values")));
    Ok(lines.join("\n"))
}

/// A function body: `js` runs code with a top-level `return` as one (an IIFE's value would be lost there).
const STORAGE_JS: &str = r#"const full = __VALUES__, rows = [];
for (const [kind, store] of [["local", () => localStorage], ["session", () => sessionStorage]]) {
  let s;
  try { s = store(); } catch (e) { rows.push(kind + "Storage blocked: " + e.message); continue; }
  for (let i = 0; i < s.length; i++) {
    const k = s.key(i), v = s.getItem(k) || "";
    rows.push(kind + "  " + k + (full ? " = " + (v.length > 80 ? v.slice(0, 80) + "..." : v) : " (" + v.length + " chars)"));
  }
}
return rows.length ? location.host + ": " + rows.length + " entries\n" + rows.join("\n") : "no localStorage or sessionStorage entries on " + location.host;"#;

pub fn storage(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let code = STORAGE_JS.replace("__VALUES__", if c.on("values") { "true" } else { "false" });
    out(d, ctx, "js", obj(json!({"code": code})), CALL_TIMEOUT, 200)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_from_both_browsers_read_the_same() {
        let ext = json!({"name": "sid", "value": "abcdef", "domain": ".shop.example", "path": "/",
                         "session": true, "httpOnly": true, "secure": true});
        let cdp = json!({"name": "sid", "value": "abcdef", "domain": ".shop.example", "path": "/",
                         "expires": -1, "httpOnly": true, "secure": true});
        let a = cookie_lines(&[ext], false);
        assert_eq!(a, cookie_lines(&[cdp], false));
        assert_eq!(a[0], "sid (6 chars)  .shop.example/  session, httpOnly, secure");
        let shown = cookie_lines(&[json!({"name": "x", "value": "v", "domain": "a.b", "path": "/"})], true);
        assert!(shown[0].starts_with("x = v  a.b/"));
    }

    #[test]
    fn the_storage_code_returns_at_the_top_so_js_keeps_its_value() {
        assert!(STORAGE_JS.lines().last().unwrap().starts_with("return "));
        assert!(!STORAGE_JS.starts_with('('));
    }

    #[test]
    fn long_values_are_cut() {
        assert_eq!(cut("short"), "short");
        assert!(cut(&"y".repeat(200)).ends_with("..."));
    }
}
