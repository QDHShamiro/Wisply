//! Sends one request on to Anthropic as it came and streams the answer back.

use std::io::Read;
use std::net::TcpStream;
use std::sync::LazyLock;
use std::time::Duration;

use super::http::{self, Request};

const SKIP_REQ: [&str; 10] = [
    "host",
    "connection",
    "content-length",
    "transfer-encoding",
    "keep-alive",
    "proxy-connection",
    "te",
    "upgrade",
    "expect",
    "trailer",
];
const SKIP_RESP: [&str; 6] =
    ["connection", "transfer-encoding", "content-length", "keep-alive", "content-encoding", "trailer"];
const CONNECT_WAIT: Duration = Duration::from_secs(15);

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(CONNECT_WAIT)).build().into()
});

/// `Err` only before the client got a single byte, so the caller can still answer with an error of its own.
pub fn forward(conn: &mut TcpStream, req: &Request, body: Vec<u8>, base: &str) -> Result<(), String> {
    let url = format!("{}{}", base.trim_end_matches('/'), req.target);
    let mut built = ureq::http::Request::builder().method(req.method.as_str()).uri(url.as_str());
    for (k, v) in &req.headers {
        let low = k.to_lowercase();
        if low != "accept-encoding" && !SKIP_REQ.contains(&low.as_str()) {
            built = built.header(k.as_str(), v.as_str());
        }
    }
    built = built.header("accept-encoding", "identity");
    let request = built.body(body).map_err(|e| format!("bad request: {e}"))?;
    let response = AGENT.run(request).map_err(|e| format!("cannot reach {base}: {e}"))?;
    let (parts, body) = response.into_parts();
    let headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .filter(|(k, _)| !SKIP_RESP.contains(&k.as_str()))
        .filter_map(|(k, v)| Some((k.as_str().to_string(), v.to_str().ok()?.to_string())))
        .collect();
    http::start_stream(conn, parts.status.as_u16(), &headers).map_err(|e| format!("client gone: {e}"))?;
    let mut reader = body.into_reader();
    let mut chunk = [0u8; 16 * 1024];
    while let Ok(n) = reader.read(&mut chunk) {
        if n == 0 {
            http::end_stream(conn);
            break;
        }
        if http::write_chunk(conn, &chunk[..n]).is_err() {
            break;
        }
    }
    Ok(())
}
