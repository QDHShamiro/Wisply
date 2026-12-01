use std::io::Read;

pub const HEAD_MAX: usize = 16 * 1024;
pub const BODY_MAX: usize = 48 * 1024 * 1024;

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

    pub fn bearer(&self) -> Option<&str> {
        self.header("authorization").and_then(|v| v.strip_prefix("Bearer ")).map(str::trim)
    }

    pub fn forward(&self, target: &str) -> Vec<u8> {
        let mut out = format!("{} {target} HTTP/1.1\r\n", self.method);
        for (k, v) in &self.headers {
            let low = k.to_ascii_lowercase();
            if matches!(low.as_str(), "connection" | "keep-alive" | "upgrade" | "content-length")
                || low.starts_with("x-forwarded")
            {
                continue;
            }
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", self.body.len()));
        let mut raw = out.into_bytes();
        raw.extend_from_slice(&self.body);
        raw
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn read<R: Read>(conn: &mut R) -> Result<Request, u16> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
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
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) || !target.starts_with('/') {
        return Err(400);
    }
    let mut headers = Vec::new();
    let mut length = 0usize;
    for line in lines {
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim().to_string(), v.trim().to_string());
        if k.eq_ignore_ascii_case("transfer-encoding") {
            return Err(411);
        }
        if k.eq_ignore_ascii_case("content-length") {
            length = v.parse().map_err(|_| 400u16)?;
        }
        headers.push((k, v));
    }
    if length > BODY_MAX {
        return Err(413);
    }
    let mut body = buf[end + 4..].to_vec();
    while body.len() < length {
        match conn.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(400),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(length);
    Ok(Request { method, target, headers, body })
}

pub fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        410 => "Gone",
        411 => "Length Required",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Error",
    }
}

pub fn response(code: u16, extra: &[(&str, String)], body: &[u8]) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {code} {}\r\n", reason(code));
    for (k, v) in extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

pub fn json(code: u16, body: &str) -> Vec<u8> {
    response(code, &[("Content-Type", "application/json".into())], body.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_and_forwarded_without_proxy_headers() {
        let raw = b"POST /r/ab/v1/x?y=1 HTTP/1.1\r\nHost: h\r\nAuthorization: Bearer t\r\nX-Forwarded-For: 1.2.3.4\r\nConnection: keep-alive\r\nContent-Length: 2\r\n\r\nhi";
        let req = read(&mut &raw[..]).unwrap();
        assert_eq!((req.method.as_str(), req.target.as_str(), req.bearer()), ("POST", "/r/ab/v1/x?y=1", Some("t")));
        let out = String::from_utf8(req.forward("/v1/x?y=1")).unwrap();
        assert!(out.starts_with("POST /v1/x?y=1 HTTP/1.1\r\n"), "{out}");
        assert!(out.contains("Authorization: Bearer t\r\n") && out.contains("Connection: close\r\n"));
        assert!(!out.contains("1.2.3.4") && !out.contains("keep-alive"));
        assert!(out.ends_with("Content-Length: 2\r\nConnection: close\r\n\r\nhi"));
    }

    #[test]
    fn broken_requests_are_refused() {
        assert_eq!(read(&mut &b"get / HTTP/1.1\r\n\r\n"[..]).err(), Some(400));
        assert_eq!(read(&mut &b"GET x HTTP/1.1\r\n\r\n"[..]).err(), Some(400));
        assert_eq!(read(&mut &b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"[..]).err(), Some(411));
        let big = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", BODY_MAX + 1);
        assert_eq!(read(&mut big.as_bytes()).err(), Some(413));
        assert_eq!(read(&mut &b"GET / HTTP/1.1\r\n"[..]).err(), Some(400));
    }
}
