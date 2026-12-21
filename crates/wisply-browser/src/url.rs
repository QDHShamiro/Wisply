const TRACKING: &[&str] = &["utm_", "fbclid", "gclid", "mc_", "ref_", "igshid"];
const SECRET: &[&str] = &[
    "access_token",
    "accesstoken",
    "id_token",
    "idtoken",
    "refresh_token",
    "refreshtoken",
    "auth_token",
    "authtoken",
    "token",
    "code",
    "sig",
    "signature",
    "key",
    "api_key",
    "apikey",
    "secret",
    "password",
    "pass",
    "otp",
    "x-amz-signature",
    "x-amz-credential",
    "x-amz-security-token",
    "x-goog-signature",
    "x-goog-credential",
];

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max.saturating_sub(3)).collect();
    format!("{head}...")
}

pub fn trunc(s: &str, max: usize) -> String {
    cut(s, max)
}

fn query(q: &str) -> String {
    let mut kept = Vec::new();
    for pair in q.split('&').filter(|p| !p.is_empty()) {
        let key = pair.split('=').next().unwrap_or("").to_lowercase();
        if key == "si" || TRACKING.iter().any(|t| key.starts_with(t)) {
            continue;
        }
        if SECRET.contains(&key.as_str()) {
            kept.push(format!("{}=***", pair.split('=').next().unwrap_or("")));
        } else {
            kept.push(pair.to_string());
        }
    }
    kept.join("&")
}

pub fn short(url: &str, max: usize) -> String {
    if url.starts_with("about:") || url.starts_with("data:") {
        return url.chars().take(max).collect();
    }
    let Some((_, rest)) = url.split_once("://") else { return url.chars().take(max).collect() };
    let (main, hash) = rest.split_once('#').map_or((rest, None), |(m, h)| (m, Some(h)));
    let (path, q) = main.split_once('?').map_or((main, ""), |(p, q)| (p, q));
    let (host, tail) = path.split_once('/').map_or((path, ""), |(h, t)| (h, t));
    let host = host.rsplit('@').next().unwrap_or(host);
    let mut s = host.strip_prefix("www.").unwrap_or(host).to_string();
    let tail = tail.trim_end_matches('/');
    if !tail.is_empty() {
        s.push('/');
        s.push_str(tail);
    }
    let q = query(q);
    if !q.is_empty() {
        s.push('?');
        s.push_str(&q);
    }
    if let Some(h) = hash.filter(|h| !h.is_empty()) {
        s.push('#');
        s.push_str(h);
    }
    cut(&s, max)
}

pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_lowercase();
    host.strip_prefix("www.").unwrap_or(&host).to_string()
}

pub fn page_key(url: &str) -> String {
    url.split('#').next().unwrap_or(url).to_string()
}

/// True for an address wry cannot pass on as a request (no host, like `file:///C:/page.html`): it drops the page's
/// messages then, so the browser needs its own receiver for them.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn hostless(url: &str) -> bool {
    wry::http::Request::builder().uri(url).body(()).is_err()
}

pub fn with_scheme(url: &str) -> String {
    let u = url.trim();
    let has = u.split_once(':').is_some_and(|(s, rest)| {
        !s.is_empty()
            && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && (rest.starts_with("//") || ["about", "data", "file", "blob"].contains(&s))
    });
    if has { u.to_string() } else { format!("https://{u}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_page_needs_its_own_receiver_and_a_web_page_does_not() {
        assert!(hostless("file:///E:/FeatureGod/live/spark/page.html"));
        assert!(hostless("file:///home/me/page.html"));
        assert!(!hostless("https://example.com/a?b=1"));
        assert!(!hostless("http://127.0.0.1:8765/page.html"));
    }

    #[test]
    fn short_drops_noise_and_hides_secrets() {
        assert_eq!(
            short("https://www.example.com/a/b/?utm_source=x&q=1&token=abc#top", 80),
            "example.com/a/b?q=1&token=***#top"
        );
        assert_eq!(short("https://example.com/", 80), "example.com");
        assert_eq!(short("about:blank", 60), "about:blank");
        assert_eq!(short("https://example.com/abcdefghij", 14), "example.com...");
    }

    #[test]
    fn host_is_bare() {
        assert_eq!(host("https://user@www.Example.com:8443/x?y#z"), "example.com");
        assert_eq!(host("example.org/path"), "example.org");
    }

    #[test]
    fn scheme_is_added_only_when_missing() {
        assert_eq!(with_scheme("example.com/a"), "https://example.com/a");
        assert_eq!(with_scheme("http://example.com"), "http://example.com");
        assert_eq!(with_scheme("about:blank"), "about:blank");
        assert_eq!(with_scheme("localhost:3000/x"), "https://localhost:3000/x");
    }
}
