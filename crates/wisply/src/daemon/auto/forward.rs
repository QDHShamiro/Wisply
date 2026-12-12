//! Sends one request on to Anthropic and streams the answer back while counting its tokens.

use std::io::Read;
use std::net::TcpStream;
use std::sync::LazyLock;
use std::time::Duration;

use serde_json::Value;

use super::http::{self, Request};

const SKIP_REQ: [&str; 11] = [
    "host",
    "connection",
    "content-length",
    "accept-encoding",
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
const KEEP_BODY: usize = 1 << 20;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(CONNECT_WAIT)).build().into()
});

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Usage {
    pub model: String,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Usage {
    fn take(&mut self, usage: &Value) {
        let n = |k: &str| usage.get(k).and_then(Value::as_u64);
        self.input = n("input_tokens").unwrap_or(self.input);
        self.output = n("output_tokens").unwrap_or(self.output);
        self.cache_read = n("cache_read_input_tokens").unwrap_or(self.cache_read);
        self.cache_write = n("cache_creation_input_tokens").unwrap_or(self.cache_write);
    }

    fn line(&mut self, line: &str) {
        let Some(data) = line.strip_prefix("data:") else { return };
        if !data.contains("\"usage\"") && !data.contains("\"model\"") {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(data.trim()) else { return };
        if let Some(usage) = v.pointer("/message/usage").or_else(|| v.get("usage")) {
            self.take(usage);
        }
        if let Some(model) = v.pointer("/message/model").and_then(Value::as_str) {
            self.model = model.to_string();
        }
    }
}

/// Reads token counts out of what streams by, without holding it up.
#[derive(Default)]
pub struct Tee {
    pub usage: Usage,
    pending: Vec<u8>,
    kept: Vec<u8>,
    sse: bool,
}

impl Tee {
    pub fn feed(&mut self, data: &[u8]) {
        if self.kept.len() < KEEP_BODY {
            let room = KEEP_BODY - self.kept.len();
            self.kept.extend_from_slice(&data[..data.len().min(room)]);
        }
        self.pending.extend_from_slice(data);
        while let Some(i) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=i).collect();
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end();
            if text.starts_with("data:") || text.starts_with("event:") {
                self.sse = true;
            }
            self.usage.line(text);
        }
        if self.pending.len() > KEEP_BODY {
            self.pending.clear();
        }
    }

    pub fn finish(mut self) -> Usage {
        if !self.sse
            && let Ok(v) = serde_json::from_slice::<Value>(&self.kept)
        {
            if let Some(usage) = v.get("usage") {
                self.usage.take(usage);
            }
            if let Some(model) = v.get("model").and_then(Value::as_str) {
                self.usage.model = model.to_string();
            }
        }
        self.usage
    }
}

pub struct Done {
    pub status: u16,
    pub usage: Usage,
    /// The answer of Anthropic when it refused a request we had changed and `hold` asked us to keep it back.
    pub refused: Option<String>,
    /// The refusal is the Claude usage limit (hours), not a short rate limit Claude Code waits out itself.
    pub limit: bool,
}

/// Statuses that mean "this request is not valid for that model", not "try again later".
fn rejected(status: u16) -> bool {
    matches!(status, 400 | 404 | 422)
}

/// Anthropic has no room on that model right now (rate limit or overloaded).
pub fn busy(status: u16) -> bool {
    matches!(status, 429 | 529)
}

/// A `retry-after` this long means the limit of the plan, not a burst.
const LONG_LIMIT_S: u64 = 60;

/// The Claude usage limit: Anthropic marks it in the unified rate limit header, a long `retry-after` or the text.
pub fn usage_limit(status: u16, headers: &[(String, String)], text: &str) -> bool {
    if status != 429 {
        return false;
    }
    let header = |name: &str| {
        headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_ascii_lowercase())
    };
    header("anthropic-ratelimit-unified-status").is_some_and(|v| v == "rejected")
        || header("retry-after").and_then(|v| v.parse::<u64>().ok()).is_some_and(|s| s >= LONG_LIMIT_S)
        || text.to_ascii_lowercase().contains("usage limit")
}

/// `Err` only before the client got a single byte, so the caller can still answer with an error of its own.
pub fn forward(conn: &mut TcpStream, req: &Request, body: Vec<u8>, base: &str, hold: bool) -> Result<Done, String> {
    let url = format!("{}{}", base.trim_end_matches('/'), req.target);
    let mut built = ureq::http::Request::builder().method(req.method.as_str()).uri(url.as_str());
    for (k, v) in &req.headers {
        if !SKIP_REQ.contains(&k.to_lowercase().as_str()) {
            built = built.header(k.as_str(), v.as_str());
        }
    }
    built = built.header("accept-encoding", "identity");
    let request = built.body(body).map_err(|e| format!("bad request: {e}"))?;
    let response = AGENT.run(request).map_err(|e| format!("cannot reach {base}: {e}"))?;
    let (parts, body) = response.into_parts();
    let status = parts.status.as_u16();
    let headers: Vec<(String, String)> = parts
        .headers
        .iter()
        .filter(|(k, _)| !SKIP_RESP.contains(&k.as_str()))
        .filter_map(|(k, v)| Some((k.as_str().to_string(), v.to_str().ok()?.to_string())))
        .collect();
    let mut reader = body.into_reader();
    if hold && (rejected(status) || busy(status)) {
        let mut text = String::new();
        let _ = reader.by_ref().take(64 * 1024).read_to_string(&mut text);
        let limit = usage_limit(status, &headers, &text);
        return Ok(Done { status, usage: Usage::default(), refused: Some(text), limit });
    }
    http::start_stream(conn, status, &headers).map_err(|e| format!("client gone: {e}"))?;
    let mut tee = Tee::default();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                tee.feed(&chunk[..n]);
                if http::write_chunk(conn, &chunk[..n]).is_err() {
                    return Ok(Done { status, usage: tee.finish(), refused: None, limit: false });
                }
            }
            Err(_) => break,
        }
    }
    http::end_stream(conn);
    Ok(Done { status, usage: tee.finish(), refused: None, limit: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_gives_its_tokens() {
        let mut tee = Tee::default();
        let sse = "event: message_start\n\
data: {\"type\":\"message_start\",\"message\":{\"model\":\"claude-sonnet-5-5\",\"usage\":{\"input_tokens\":12,\"cache_read_input_tokens\":900,\"cache_creation_input_tokens\":30,\"output_tokens\":1}}}\n\n\
event: message_delta\n\
data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":77}}\n\n";
        let (a, b) = sse.split_at(100);
        tee.feed(a.as_bytes());
        tee.feed(b.as_bytes());
        let u = tee.finish();
        assert_eq!(
            u,
            Usage { model: "claude-sonnet-5-5".into(), input: 12, output: 77, cache_read: 900, cache_write: 30 }
        );
    }

    #[test]
    fn only_the_plan_limit_counts_as_the_usage_limit() {
        let h = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert!(usage_limit(429, &h("anthropic-ratelimit-unified-status", "rejected"), ""));
        assert!(usage_limit(429, &h("Retry-After", "3600"), ""));
        assert!(usage_limit(429, &[], r#"{"error":{"message":"Claude usage limit reached"}}"#));
        assert!(!usage_limit(429, &h("retry-after", "5"), "rate limited"), "a short burst limit is waited out");
        assert!(!usage_limit(529, &h("anthropic-ratelimit-unified-status", "rejected"), ""));
    }

    #[test]
    fn a_plain_answer_gives_its_tokens_too() {
        let mut tee = Tee::default();
        tee.feed(br#"{"model":"claude-haiku-5-5","usage":{"input_tokens":5,"output_tokens":9}}"#);
        let u = tee.finish();
        assert_eq!((u.model.as_str(), u.input, u.output), ("claude-haiku-5-5", 5, 9));
    }
}
