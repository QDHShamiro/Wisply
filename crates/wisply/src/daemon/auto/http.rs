//! The little HTTP the Weiche speaks on 127.0.0.1: read one request, write one answer (plain or chunked).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

const HEAD_MAX: usize = 64 * 1024;
const BODY_MAX: usize = 256 * 1024 * 1024;
const READ_WAIT: Duration = Duration::from_secs(120);

pub struct Request {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// The path without the query.
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Reads one request. `Err(status)` says what to answer when it is not a request we can take.
pub fn read_request(conn: &mut TcpStream) -> Result<Request, u16> {
    let _ = conn.set_read_timeout(Some(READ_WAIT));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    let end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            break i;
        }
        if buf.len() > HEAD_MAX {
            return Err(431);
        }
        match conn.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(400),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or("").to_string(), first.next().unwrap_or("").to_string());
    if method.is_empty() || target.is_empty() {
        return Err(400);
    }
    let headers: Vec<(String, String)> =
        lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let mut req = Request { method, target, headers, body: Vec::new() };
    let rest = buf[end + 4..].to_vec();
    let chunked = req.header("transfer-encoding").is_some_and(|v| v.to_lowercase().contains("chunked"));
    if chunked {
        req.body = read_chunked(conn, rest)?;
    } else {
        let want: usize = req.header("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
        if want > BODY_MAX {
            return Err(413);
        }
        req.body = rest;
        while req.body.len() < want {
            match conn.read(&mut chunk) {
                Ok(0) | Err(_) => return Err(400),
                Ok(n) => req.body.extend_from_slice(&chunk[..n]),
            }
        }
        req.body.truncate(want);
    }
    if req.header("expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")) {
        let _ = conn.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
    }
    Ok(req)
}

fn read_chunked(conn: &mut TcpStream, mut have: Vec<u8>) -> Result<Vec<u8>, u16> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let line_end = loop {
            if let Some(i) = find(&have, b"\r\n") {
                break i;
            }
            match conn.read(&mut chunk) {
                Ok(0) | Err(_) => return Err(400),
                Ok(n) => have.extend_from_slice(&chunk[..n]),
            }
        };
        let size_text = String::from_utf8_lossy(&have[..line_end]).to_string();
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16).map_err(|_| 400u16)?;
        have.drain(..line_end + 2);
        if size == 0 {
            return Ok(out);
        }
        if out.len() + size > BODY_MAX {
            return Err(413);
        }
        while have.len() < size + 2 {
            match conn.read(&mut chunk) {
                Ok(0) | Err(_) => return Err(400),
                Ok(n) => have.extend_from_slice(&chunk[..n]),
            }
        }
        out.extend_from_slice(&have[..size]);
        have.drain(..size + 2);
    }
}

pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        529 => "Overloaded",
        _ => "Status",
    }
}

/// A short answer with a body we made ourselves.
pub fn reply(conn: &mut TcpStream, status: u16, ctype: &str, body: &str) {
    let head = format!(
        "HTTP/1.1 {status} {}\r\ncontent-type: {ctype}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        reason(status),
        body.len()
    );
    let _ = conn.write_all(head.as_bytes());
    let _ = conn.write_all(body.as_bytes());
}

/// An Anthropic-shaped error, so Claude Code shows something it understands.
pub fn error(conn: &mut TcpStream, status: u16, text: &str) {
    let body = serde_json::json!({"type": "error", "error": {"type": "api_error", "message": text}}).to_string();
    reply(conn, status, "application/json", &body);
}

/// The head of a streamed answer: chunked, closed at the end.
pub fn start_stream(conn: &mut TcpStream, status: u16, headers: &[(String, String)]) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("transfer-encoding: chunked\r\nconnection: close\r\n\r\n");
    conn.write_all(head.as_bytes())
}

pub fn write_chunk(conn: &mut TcpStream, data: &[u8]) -> std::io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    conn.write_all(format!("{:x}\r\n", data.len()).as_bytes())?;
    conn.write_all(data)?;
    conn.write_all(b"\r\n")?;
    conn.flush()
}

pub fn end_stream(conn: &mut TcpStream) {
    let _ = conn.write_all(b"0\r\n\r\n");
    let _ = conn.flush();
}
