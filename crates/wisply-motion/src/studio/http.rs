//! Just enough HTTP/1.1 for the editor's own page.

use std::io::{BufRead, Read, Write};

use anyhow::{Context, Result, bail};
use serde_json::Value;

const MAX_HEAD: u64 = 32 << 10;
const MAX_JSON: u64 = 8 << 20;

pub struct Request {
    pub method: String,
    pub path: String,
    query: String,
    pub host: String,
    pub origin: Option<String>,
    /// Bytes of the body not read yet.
    pub left: u64,
}

pub enum Body {
    Bytes {
        status: u16,
        kind: &'static str,
        data: Vec<u8>,
        extra: String,
    },
    /// The sound of the project from this second on.
    Sound(f64),
}

impl Body {
    pub fn text(kind: &'static str, s: &str) -> Body {
        Body::Bytes { status: 200, kind, data: s.as_bytes().to_vec(), extra: String::new() }
    }

    pub fn json(v: &Value) -> Body {
        Body::text("application/json", &v.to_string())
    }

    pub fn data(kind: &'static str, data: Vec<u8>, extra: String) -> Body {
        Body::Bytes { status: 200, kind, data, extra }
    }

    pub fn error(status: u16, s: &str) -> Body {
        Body::Bytes { status, kind: "text/plain; charset=utf-8", data: s.as_bytes().to_vec(), extra: String::new() }
    }
}

impl Request {
    pub fn query(&self, name: &str) -> String {
        let hit = self.query.split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == name);
        hit.map(|(_, v)| decode(v)).unwrap_or_default()
    }

    pub fn num(&self, name: &str) -> f64 {
        self.query(name).parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or(0.0)
    }

    pub fn json(&mut self, r: &mut impl Read) -> Result<Value> {
        if self.left > MAX_JSON {
            bail!("too long");
        }
        let mut b = vec![0; self.left as usize];
        r.read_exact(&mut b)?;
        self.left = 0;
        if b.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&b).context("not JSON")
    }
}

/// The next request on a connection, `None` when it is closed.
pub fn read(r: &mut impl BufRead) -> Result<Option<Request>> {
    let mut head = r.take(MAX_HEAD);
    let mut line = String::new();
    if head.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(url)) = (parts.next(), parts.next()) else { bail!("bad request") };
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut req = Request {
        method: method.into(),
        path: path.into(),
        query: query.into(),
        host: String::new(),
        origin: None,
        left: 0,
    };
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            bail!("the request ends too early");
        }
        let line = line.trim_end();
        if line.is_empty() {
            return Ok(Some(req));
        }
        let (k, v) = line.split_once(':').context("bad header")?;
        match k.to_ascii_lowercase().as_str() {
            "host" => req.host = v.trim().into(),
            "origin" => req.origin = Some(v.trim().into()),
            "content-length" => req.left = v.trim().parse().context("bad length")?,
            "transfer-encoding" => bail!("send a length"),
            _ => {}
        }
    }
}

/// Head of an answer that is written bit by bit. The length is a must: a
/// child process can hold the connection open, so its end says nothing.
pub fn head(w: &mut impl Write, kind: &str, len: usize) -> Result<()> {
    write!(
        w,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {len}\r\n\r\n"
    )?;
    Ok(())
}

pub fn write(w: &mut impl Write, body: Body) -> Result<()> {
    let Body::Bytes { status, kind, data, extra } = body else { return Ok(()) };
    let word = if status == 200 { "OK" } else { "Error" };
    let n = data.len();
    let cache = if extra.contains("Cache-Control") { "" } else { "Cache-Control: no-store\r\n" };
    let mut out = format!(
        "HTTP/1.1 {status} {word}\r\nContent-Type: {kind}\r\nContent-Length: {n}\r\n{cache}\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n{extra}\r\n"
    )
    .into_bytes();
    out.extend(data);
    w.write_all(&out)?;
    Ok(())
}

pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|c| (*c as char).to_digit(16));
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 2;
            }
            (b'+', ..) => out.push(b' '),
            (c, ..) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_read_one_after_the_other() {
        let mut r =
            &b"POST /a?t=1.5&src=C%3A%2Fa+b HTTP/1.1\r\nHost: x\r\nContent-Length: 2\r\n\r\n{}GET /b HTTP/1.1\r\n\r\n"
                [..];
        let mut a = read(&mut r).unwrap().unwrap();
        assert_eq!((a.num("t"), a.query("src").as_str(), a.num("none")), (1.5, "C:/a b", 0.0));
        assert!(a.json(&mut r).unwrap().is_object());
        assert_eq!(read(&mut r).unwrap().unwrap().path, "/b");
        assert!(read(&mut r).unwrap().is_none());
    }

    #[test]
    fn percent_signs_without_a_code_stay() {
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%E2%9C%93"), "\u{2713}");
    }
}
