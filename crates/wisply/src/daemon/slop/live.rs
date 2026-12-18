use std::path::Path;
use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use regex::Regex;
use serde_json::Value;

use super::super::secure::allow::{self, Site};
use super::super::secure::fetch::{Client, Resp};
use super::super::secure::{scan as secure_scan, site};
use super::facts::{self, Facts};
use super::files::{self, Ignore};
use super::probe::{self, Backend};
use super::report::{Hit, Meta, Report, Sev};
use super::rules::{CLIENT, CODE, CSS, HTML, MARKUP};
use super::scan::{Source, rule_hits};

const MAX_HOPS: usize = 4;
const ASSETS: usize = 12;
const PAGE_LIMIT: u64 = 2_000_000;
const ASSET_LIMIT: u64 = 3_000_000;
const CHUNK: usize = 2000;
const HEAVY_JS: usize = 500_000;
const HEAVY_HTML: usize = 500_000;
const SMALL: usize = 10_000;
const LONG_CACHE: u64 = 2_592_000;
const AGENT: &str = "wisply-slop/1 (reads public files like a browser)";

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "sec.bundle-secret",
        sev: Sev::High,
        why: "a secret key is inside the JavaScript every visitor downloads",
        fix: "move the call to your server, keep the key in a server env variable and rotate it now",
    },
    Meta {
        id: "sec.bundle-service-key",
        sev: Sev::High,
        why: "the Supabase service_role key is in the website code; it skips every access rule",
        fix: "use only the anon or publishable key in the browser and rotate the service key now",
    },
    Meta {
        id: "sec.site",
        sev: Sev::Medium,
        why: "the live site check found a problem",
        fix: "see the note on the line",
    },
    Meta {
        id: "speed.heavy-js",
        sev: Sev::Medium,
        why: "the start page loads a lot of JavaScript",
        fix: "split code per page, drop unused libraries and lazy-load the rest; aim for under 300 KB",
    },
    Meta {
        id: "speed.heavy-html",
        sev: Sev::Low,
        why: "the HTML of the start page is very large",
        fix: "do not inline big data or images; load them when needed",
    },
    Meta {
        id: "speed.no-compression",
        sev: Sev::Medium,
        why: "text files are sent without gzip or brotli",
        fix: "turn on brotli or gzip on the server or CDN",
    },
    Meta {
        id: "speed.no-cache",
        sev: Sev::Low,
        why: "hashed build files are not cached for long",
        fix: "send Cache-Control: public, max-age=31536000, immutable for hashed files",
    },
];

fn meta(id: &str) -> &'static Meta {
    CHECKS.iter().find(|m| m.id == id).expect("live check id")
}

static SCRIPT_SRC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)<script\b[^>]*\ssrc\s*=\s*["']([^"']+)["']"#).expect("script"));
static LINK_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<link\b[^>]*>").expect("link"));
static HREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\shref\s*=\s*["']([^"']+)["']"#).expect("href"));
static HASHED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[.-][A-Za-z0-9_-]{8,}\.(?:js|mjs|css)$").expect("hashed"));
static MAX_AGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"max-age=(\d+)").expect("max-age"));
pub static JWT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}").expect("jwt"));

pub struct Opts {
    pub attack: bool,
    pub perf: bool,
    pub skip: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Asset {
    Script,
    Style,
}

pub struct Fetched {
    pub path: String,
    pub resp: Resp,
}

pub fn origin(url: &str) -> &str {
    let from = url.find("://").map_or(0, |i| i + 3);
    url[from..].find('/').map_or(url, |i| &url[..from + i])
}

pub fn host_of(url: &str) -> &str {
    let from = url.find("://").map_or(0, |i| i + 3);
    url[from..].split(['/', '?', '#']).next().unwrap_or("")
}

pub fn absolute(from: &str, loc: &str) -> String {
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return loc.to_string();
    }
    if let Some(rest) = loc.strip_prefix("//") {
        let scheme = from.split("://").next().unwrap_or("https");
        return format!("{scheme}://{rest}");
    }
    if loc.starts_with('/') {
        return format!("{}{loc}", origin(from));
    }
    let base = from.split(['?', '#']).next().unwrap_or(from);
    let dir = if base.len() > origin(base).len() { base.rsplit_once('/').map_or(base, |(d, _)| d) } else { base };
    format!("{dir}/{loc}")
}

fn same_site(a: &str, b: &str) -> bool {
    a.trim_start_matches("www.").eq_ignore_ascii_case(b.trim_start_matches("www."))
}

pub fn path_of(url: &str) -> String {
    let rest = &url[origin(url).len()..];
    if rest.is_empty() { "/".into() } else { rest.split('#').next().unwrap_or(rest).to_string() }
}

fn open(client: &mut Client, site: &Site, report: &mut Report) -> Result<(String, Resp), String> {
    let schemes: Vec<String> = site.scheme.clone().map_or_else(|| vec!["https".into(), "http".into()], |s| vec![s]);
    let mut last = String::new();
    'scheme: for scheme in schemes {
        let mut url = format!("{scheme}://{}/", site.host);
        for _ in 0..MAX_HOPS {
            let resp = match client.fetch(&url, &[], PAGE_LIMIT) {
                Ok((resp, _)) => resp,
                Err(e) => {
                    last = e;
                    continue 'scheme;
                }
            };
            let next = match (resp.status, resp.header("location")) {
                (301 | 302 | 303 | 307 | 308, Some(loc)) => absolute(&url, loc),
                _ => return Ok((url, resp)),
            };
            if !same_site(host_of(&next), &site.host) {
                report.notes.push(format!("the start page redirects to {}, not followed", host_of(&next)));
                return Ok((url, resp));
            }
            url = next;
        }
        return Err("too many redirects".into());
    }
    Err(format!("{} is not reachable: {}", site.host, last.chars().take(160).collect::<String>()))
}

fn assets(page_url: &str, html: &str) -> Vec<(String, Asset)> {
    let mut out: Vec<(String, Asset)> = Vec::new();
    let found = SCRIPT_SRC.captures_iter(html).map(|c| (c[1].to_string(), Asset::Script));
    let links = LINK_TAG.find_iter(html).filter_map(|m| {
        let tag = m.as_str().to_lowercase();
        let kind = if tag.contains("stylesheet") {
            Asset::Style
        } else if tag.contains("modulepreload") || (tag.contains("preload") && tag.contains("script")) {
            Asset::Script
        } else {
            return None;
        };
        HREF.captures(m.as_str()).map(|c| (c[1].to_string(), kind))
    });
    let host = host_of(page_url).to_string();
    for (src, kind) in found.chain(links) {
        let url = absolute(page_url, &src.replace("&amp;", "&"));
        let local = host_of(&url).eq_ignore_ascii_case(&host);
        if local && !out.iter().any(|(u, _)| *u == url) {
            out.push((url, kind));
        }
    }
    out.truncate(ASSETS);
    out
}

pub fn chunked(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / CHUNK + 1);
    for line in text.lines() {
        let mut rest = line;
        while rest.len() > CHUNK {
            let mut edge = CHUNK;
            while !rest.is_char_boundary(edge) {
                edge -= 1;
            }
            let cut = rest[..edge].rfind([';', ',', '}', '{']).filter(|i| *i + 400 > edge).map_or(edge, |i| i + 1);
            out.push_str(&rest[..cut]);
            out.push('\n');
            rest = &rest[cut..];
        }
        out.push_str(rest);
        out.push('\n');
    }
    out
}

pub fn claims(token: &str) -> Option<Value> {
    let part = token.split('.').nth(1)?;
    let raw = URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&raw).ok()
}

fn secret_hits(name: &str, text: &str, backend: &Backend) -> Vec<Hit> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for why in secure_scan::secrets_in_line(line, false) {
            let google = why.starts_with("Google API key");
            if why.starts_with("JWT") || (google && backend.project.is_some()) {
                continue;
            }
            let sev = Sev::parse(secure_scan::secret_sev(&why).word()).unwrap_or(Sev::High);
            let hit = meta("sec.bundle-secret").hit(name, i + 1).unit("part").more(why).sev(sev);
            out.push(if google { hit.sev(Sev::Low).more("restrict it to your domain in Google Cloud") } else { hit });
        }
        for m in JWT.find_iter(line) {
            let role = claims(m.as_str()).and_then(|c| c.get("role").and_then(Value::as_str).map(String::from));
            match role.as_deref() {
                Some("service_role") => out.push(meta("sec.bundle-service-key").hit(name, i + 1).unit("part")),
                Some("anon" | "authenticated") => {}
                _ => out.push(meta("sec.bundle-secret").hit(name, i + 1).unit("part").more("a JWT").sev(Sev::Low)),
            }
        }
    }
    out
}

fn compressed(resp: &Resp) -> bool {
    resp.header("content-encoding").is_some()
        || resp.all("vary").iter().any(|v| v.to_lowercase().contains("accept-encoding"))
}

fn long_cache(resp: &Resp) -> bool {
    let cache = resp.header("cache-control").unwrap_or("").to_lowercase();
    let age = MAX_AGE.captures(&cache).and_then(|c| c[1].parse::<u64>().ok()).unwrap_or(0);
    cache.contains("immutable") || age >= LONG_CACHE
}

fn weight_hits(page: &Fetched, files: &[(Fetched, Asset)]) -> Vec<Hit> {
    let mut out = Vec::new();
    let js: Vec<&Fetched> = files.iter().filter(|(_, k)| *k == Asset::Script).map(|(f, _)| f).collect();
    let total: usize = js.iter().map(|f| f.resp.body.len()).sum();
    if total > HEAVY_JS {
        let detail = format!("{} KB in {} files, unzipped", total / 1000, js.len());
        out.push(meta("speed.heavy-js").hit("/", 0).more(detail));
    }
    if page.resp.body.len() > HEAVY_HTML {
        out.push(meta("speed.heavy-html").hit("/", 0).more(format!("{} KB", page.resp.body.len() / 1000)));
    }
    let all = std::iter::once(page).chain(files.iter().map(|(f, _)| f));
    if let Some(plain) =
        all.filter(|f| f.resp.body.len() > SMALL && f.resp.status == 200).find(|f| !compressed(&f.resp))
    {
        out.push(meta("speed.no-compression").hit(plain.path.clone(), 0));
    }
    let hashed = files.iter().map(|(f, _)| f).filter(|f| HASHED.is_match(f.path.split('?').next().unwrap_or("")));
    if let Some(short) = hashed.filter(|f| f.resp.status == 200).find(|f| !long_cache(&f.resp)) {
        let cache = short.resp.header("cache-control").unwrap_or("none").to_string();
        out.push(meta("speed.no-cache").hit(short.path.clone(), 0).more(format!("Cache-Control: {cache}")));
    }
    out
}

fn look_hits(page: &Fetched, files: &[(Fetched, Asset)], ignore: &Ignore, facts: &mut Facts) -> Vec<Hit> {
    let html = page.resp.text();
    let lang = files::language(&html, MARKUP);
    let mut src = Source::new("/", &html, MARKUP | HTML);
    src.lang = lang;
    let mut out = rule_hits(&src, ignore);
    facts.name("index.html", false);
    facts.see("index.html", &html, MARKUP | HTML, lang, false);
    for (f, kind) in files {
        let text = chunked(&f.resp.text());
        let mask = if *kind == Asset::Style { CSS } else { MARKUP | CODE | CLIENT };
        let src = Source { unit: "part", ..Source::new(&f.path, &text, mask) };
        out.extend(rule_hits(&src, ignore).into_iter().filter(|h| !h.rule.starts_with("code.")));
        if *kind == Asset::Style {
            facts.see(&f.path, &text, CSS, None, false);
        }
    }
    out
}

fn extras(client: &mut Client, base: &str, html: &str, facts: &mut Facts) -> usize {
    let mut asked = 0;
    let wanted = [("/robots.txt", "robots.txt", "user-agent"), ("/sitemap.xml", "sitemap.xml", "<")];
    for (path, name, proof) in wanted {
        asked += 1;
        if let Ok((r, _)) = client.fetch(&format!("{base}{path}"), &[], 200_000)
            && r.status == 200
            && r.text().to_lowercase().contains(proof)
            && !r.header("content-type").is_some_and(|t| t.contains("html") && !name.ends_with(".xml"))
        {
            facts.name(name, false);
        }
    }
    if !html.to_lowercase().contains("icon") {
        asked += 1;
        if let Ok((r, _)) = client.fetch(&format!("{base}/favicon.ico"), &[], 100_000)
            && r.status == 200
            && !r.header("content-type").is_some_and(|t| t.contains("html"))
        {
            facts.name("favicon.ico", false);
        }
    }
    asked
}

fn site_hits(home: &Path, site: &Site) -> Result<(Vec<Hit>, usize), String> {
    let found = site::check(home, site)?;
    let hits = found
        .found
        .into_iter()
        .map(|f| {
            let sev = Sev::parse(f.sev.word()).unwrap_or(Sev::Medium);
            Hit::new(sev, "sec.site", f.file, 0, f.why, f.fix)
        })
        .collect();
    Ok((hits, found.checked.len()))
}

pub fn check(home: &Path, site: &Site, opts: &Opts) -> Result<Report, String> {
    let allowed = allow::permitted(home, &site.host);
    if opts.attack && !allowed {
        return Err(format!("{} is not in your allowed sites, attack tests only run on your own", site.host));
    }
    let ignore = Ignore::load(Path::new("\u{0}none"), &opts.skip);
    let mut report = Report::new(site.host.clone());
    let mut client = Client::named(AGENT);
    let (url, resp) = open(&mut client, site, &mut report)?;
    if resp.status >= 400 {
        report.notes.push(format!("the start page answered {}", resp.status));
    }
    let base = origin(&url).to_string();
    let page = Fetched { path: path_of(&url), resp };
    let html = page.resp.text();
    let mut files = Vec::new();
    for (asset, kind) in assets(&url, &html) {
        if let Ok((resp, _)) = client.fetch(&asset, &[], ASSET_LIMIT)
            && resp.status == 200
        {
            files.push((Fetched { path: path_of(&asset), resp }, kind));
        }
    }
    let bundle: String = files.iter().map(|(f, _)| f.resp.text()).chain([html.clone()]).collect::<Vec<_>>().join("\n");
    let backend = Backend::find(&bundle);
    let mut facts = Facts::default();
    let mut hits = look_hits(&page, &files, &ignore, &mut facts);
    for (f, kind) in &files {
        if *kind == Asset::Script {
            hits.extend(secret_hits(&f.path, &chunked(&f.resp.text()), &backend));
        }
    }
    hits.extend(secret_hits("/", &html, &backend));
    hits.extend(weight_hits(&page, &files));
    let asked = extras(&mut client, &base, &html, &mut facts);
    let project = facts.finish(0).into_iter().map(|mut h| {
        if h.file == "index.html" {
            h.file = "/".into();
        }
        h
    });
    hits.extend(project);
    hits.extend(facts::combos(&hits));
    let scripts = files.iter().filter(|(_, k)| *k == Asset::Script).count();
    let styles = files.len() - scripts;
    report.checked.push(format!("start page, {scripts} scripts, {styles} styles, {asked} more files"));
    if allowed {
        match site_hits(home, site) {
            Ok((found, _)) => {
                hits.extend(found);
                report.checked.push("headers, cookies, https and exposed files".into());
            }
            Err(why) => report.notes.push(format!("site check skipped: {why}")),
        }
    } else {
        report.notes.push(format!(
            "only public files were read; for headers, .env/.git and attack tests on your own site run: wisply secure allow {}",
            site.host
        ));
    }
    if opts.attack {
        let (found, checked, notes) = probe::attack(&mut client, home, &url, &backend, &bundle);
        hits.extend(found);
        report.checked.extend(checked);
        report.notes.extend(notes);
    } else if backend.any() && allowed {
        report.notes.push("a Supabase or Firebase backend was found; test its access rules with --attack".into());
    }
    if opts.perf {
        let (found, checked) = probe::timing(&mut client, &url);
        hits.extend(found);
        report.checked.extend(checked);
    }
    report.hits.extend(hits.into_iter().filter(|h| !ignore.rule(&h.rule)));
    report.sorted();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_resolve_and_only_same_host_assets_are_kept() {
        assert_eq!(absolute("https://a.com/x/y.html", "z.js"), "https://a.com/x/z.js");
        assert_eq!(absolute("https://a.com/", "/s.css"), "https://a.com/s.css");
        assert_eq!(absolute("https://a.com", "s.css"), "https://a.com/s.css");
        assert_eq!(absolute("https://a.com/", "//cdn.b.com/x.js"), "https://cdn.b.com/x.js");
        assert_eq!(path_of("https://a.com"), "/");
        assert!(same_site("www.a.com", "a.com"));
        let html = r#"<script src="/assets/index-BHvXxBfA.js"></script><script src="https://cdn.x.com/a.js"></script>
<link href="/assets/index-C1b2c3d4.css" rel="stylesheet"><link rel="modulepreload" href="/assets/v-Dk3k3k3k.js"><link rel="icon" href="/f.svg">"#;
        let got: Vec<String> = assets("https://a.com/", html).into_iter().map(|(u, _)| path_of(&u)).collect();
        assert_eq!(got, ["/assets/index-BHvXxBfA.js", "/assets/index-C1b2c3d4.css", "/assets/v-Dk3k3k3k.js"]);
        assert!(HASHED.is_match("/assets/index-BHvXxBfA.js"));
        assert!(!HASHED.is_match("/main.js"));
    }

    #[test]
    fn long_lines_split_at_code_edges_and_service_keys_are_caught() {
        let line = "a=1;".repeat(1500);
        let parts = chunked(&line);
        assert!(parts.lines().all(|l| l.len() <= CHUNK && l.ends_with(';')));
        assert_eq!(parts.replace('\n', ""), line);
        let head = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
        let body = |role: &str| {
            URL_SAFE_NO_PAD.encode(format!(r#"{{"iss":"supabase","ref":"abcdefghijklmnopqrst","role":"{role}"}}"#))
        };
        let sig = "s".repeat(43);
        let text =
            format!("const a=\"{head}.{}.{sig}\";\nconst b=\"{head}.{}.{sig}\";", body("anon"), body("service_role"));
        let hits = secret_hits("/app.js", &text, &Backend::default());
        let ids: Vec<&str> = hits.iter().map(|h| h.rule.as_str()).collect();
        assert_eq!(ids, ["sec.bundle-service-key"], "{hits:?}");
        assert_eq!(hits[0].at(), "/app.js:part2");
    }
}
