use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::{Map, Value};
use ureq::tls::{RootCerts, TlsConfig};
use wisply_core::local_now;

use super::super::docs::Kind as Lang;
use super::super::web::html_text;
use super::question::{Question, epoch, re};

pub const BASE_VAR: &str = "WISPLY_RESEARCH_BASE";
const TIMEOUT: Duration = Duration::from_secs(4);
const BODY_MAX: u64 = 3_000_000;
const PAGE_PAUSE: u64 = 1800;
const API_PAUSE: u64 = 90;
const STATE: &str = "research/engines.json";
const PER_ENGINE: usize = 10;
const WORDINGS: usize = 3;
const SNIPPET: usize = 400;
const BODY_CHARS: usize = 6000;
const ANSWERS: usize = 3;
const UA: &str = concat!("wisply-research/", env!("CARGO_PKG_VERSION"));

static ANCHOR: LazyLock<Regex> = LazyLock::new(|| re(r#"(?is)<a\s[^>]*?href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a>"#));
static SNIP: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?is)<(?:td|div|p|a)[^>]*class=["'][^"']*snippet[^"']*["'][^>]*>(.*?)</(?:td|div|p|a)>"#));
static STAMP: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{4}-\d{2}-\d{2})T\d{2}:"));
static TAGS: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<[^>]*>"));
static SPACE: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
static ASKED: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^https?://(?:www\.)?((?:[\w-]+\.)?(?:stackexchange|stackoverflow|superuser|serverfault|askubuntu)\.com)/(?:questions|q)/(\d+)",
    )
});
static CAPTCHA: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)captcha|unusual traffic|are you a robot|verify you are human|anomaly-modal|challenge-form")
});
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});
const FEW_STARS: u64 = 3;
const PRODUCTS: &[(&str, &str)] = &[
    ("node", "nodejs"),
    ("node.js", "nodejs"),
    ("postgres", "postgresql"),
    ("java", "openjdk-builds-from-oracle"),
    ("jdk", "openjdk-builds-from-oracle"),
    ("golang", "go"),
    ("c#", "dotnet"),
    (".net", "dotnet"),
];
const RELEASES: usize = 6;
static WRITING: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    DuckDuckGo,
    Brave,
    WikipediaEn,
    WikipediaDe,
    HackerNews,
    Repos,
    Issues,
    StackOverflow,
    Crates,
    Npm,
    PyPi,
    Mdn,
    Versions,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub url: String,
    pub title: String,
    pub snippet: String,
    pub date: Option<String>,
    pub ready: bool,
    pub package: Option<String>,
    pub boost: f64,
}

pub struct Answer {
    pub votes: i64,
    pub accepted: bool,
    pub text: String,
}

pub enum Outcome {
    Hits(Vec<Hit>),
    Blocked(String),
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub engine: Engine,
    pub queries: Vec<String>,
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "duckduckgo",
            Engine::Brave => "brave",
            Engine::WikipediaEn => "wikipedia-en",
            Engine::WikipediaDe => "wikipedia-de",
            Engine::HackerNews => "hackernews",
            Engine::Repos => "github",
            Engine::Issues => "github-issues",
            Engine::StackOverflow => "stackoverflow",
            Engine::Crates => "crates.io",
            Engine::Npm => "npm",
            Engine::PyPi => "pypi",
            Engine::Mdn => "mdn",
            Engine::Versions => "endoflife.date",
        }
    }

    pub fn is_page(self) -> bool {
        matches!(self, Engine::DuckDuckGo | Engine::Brave)
    }

    fn host(self) -> &'static str {
        match self {
            Engine::DuckDuckGo => "duckduckgo.com",
            Engine::Brave => "brave.com",
            Engine::WikipediaEn => "en.wikipedia.org",
            Engine::WikipediaDe => "de.wikipedia.org",
            Engine::HackerNews => "news.ycombinator.com",
            Engine::Repos | Engine::Issues => "github.com",
            Engine::StackOverflow => "stackoverflow.com",
            Engine::Crates => "crates.io",
            Engine::Npm => "npmjs.com",
            Engine::PyPi => "pypi.org",
            Engine::Mdn => "developer.mozilla.org",
            Engine::Versions => "endoflife.date",
        }
    }

    fn address(self, query: &str, since: Option<&str>) -> String {
        let q = quote(query);
        let secs = since.and_then(epoch).unwrap_or_default();
        let dated = |some: String| if since.is_some() { some } else { String::new() };
        let from = since.unwrap_or_default();
        let today = &local_now()[..10];
        match self {
            Engine::DuckDuckGo => {
                format!("https://lite.duckduckgo.com/lite/?q={q}{}", dated(format!("&df={from}..{today}")))
            }
            Engine::Brave => {
                format!("https://search.brave.com/search?source=web&q={q}{}", dated(format!("&tf={from}to{today}")))
            }
            Engine::WikipediaEn | Engine::WikipediaDe => {
                format!("https://{}/w/api.php?action=query&list=search&format=json&srlimit=3&srsearch={q}", self.host())
            }
            Engine::HackerNews => format!(
                "https://hn.algolia.com/api/v1/search?tags=story&hitsPerPage=6&query={q}{}",
                dated(format!("&numericFilters=created_at_i%3E{secs}"))
            ),
            Engine::Repos => format!(
                "https://api.github.com/search/repositories?per_page=6&q={q}{}",
                dated(format!("+pushed%3A%3E%3D{from}"))
            ),
            Engine::Issues => format!(
                "https://api.github.com/search/issues?per_page=6&q={q}+is%3Aissue{}",
                dated(format!("+updated%3A%3E%3D{from}"))
            ),
            Engine::StackOverflow => format!(
                "https://api.stackexchange.com/2.3/search/advanced?order=desc&sort=relevance&site=stackoverflow&pagesize=6&filter=withbody&q={q}{}",
                dated(format!("&fromdate={secs}"))
            ),
            Engine::Crates => format!("https://crates.io/api/v1/crates?per_page=10&sort=downloads&q={q}"),
            Engine::Npm => format!("https://registry.npmjs.org/-/v1/search?size=5&text={q}"),
            Engine::PyPi => format!("https://pypi.org/pypi/{q}/json"),
            Engine::Mdn => format!("https://developer.mozilla.org/api/v1/search?locale=en-US&q={q}"),
            Engine::Versions => format!("https://endoflife.date/api/{}.json", product(query)),
        }
    }
}

fn product(name: &str) -> String {
    let known = PRODUCTS.iter().find(|(said, _)| *said == name).map_or(name, |(_, id)| id);
    quote(known).to_lowercase()
}

pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(b)),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn unquote(text: &str) -> String {
    let b = text.as_bytes();
    let hex = |c: u8| char::from(c).to_digit(16);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
            continue;
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
    let host = host.rsplit_once('@').map_or(host.as_str(), |(_, h)| h).split(':').next().unwrap_or("").to_string();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

pub fn asked_on(url: &str) -> Option<(String, u64)> {
    let c = ASKED.captures(url)?;
    let site = c[1].strip_suffix(".stackexchange.com").or_else(|| c[1].strip_suffix(".com")).unwrap_or(&c[1]);
    Some((site.to_string(), c[2].parse().ok()?))
}

fn on_site(engine: Engine, queries: Vec<String>, site: Option<&str>) -> Option<Ask> {
    let ask = |queries| Some(Ask { engine, queries });
    let Some(site) = site else { return ask(queries) };
    let bare = site.split_once("://").map_or(site, |(_, r)| r).trim_start_matches("www.");
    if engine.is_page() {
        return ask(queries.iter().map(|q| format!("{q} site:{bare}")).collect());
    }
    let (host, path) = bare.split_once('/').unwrap_or((bare, ""));
    if !(engine.host().ends_with(host) || host.ends_with(engine.host())) {
        return None;
    }
    match (engine, path.split('/').filter(|p| !p.is_empty()).collect::<Vec<_>>().as_slice()) {
        (Engine::Repos, [_, ..]) => None,
        (Engine::Issues, [owner, repo, ..]) => {
            ask(queries.iter().map(|q| format!("{q} repo:{owner}/{repo}")).collect())
        }
        _ => ask(queries),
    }
}

pub fn plan(q: &Question) -> Vec<Ask> {
    let en = q.english();
    let mut out: Vec<(Engine, Vec<String>)> = Vec::new();
    for w in q.wordings.iter().take(WORDINGS) {
        out.push((Engine::DuckDuckGo, vec![w.search_text(q.phrase.as_deref())]));
    }
    let exact = q.phrase.iter().map(|p| format!("\"{p}\""));
    if !en.german {
        out.push((Engine::StackOverflow, en.ladder()));
    }
    if q.trouble {
        out.push((Engine::Issues, exact.chain(en.ladder()).take(2).collect()));
    } else {
        if q.technical {
            out.push((Engine::Repos, en.ladder().into_iter().take(2).collect()));
        }
        if !en.german {
            out.push((Engine::HackerNews, en.ladder().into_iter().take(1).collect()));
            out.push((Engine::WikipediaEn, vec![en.keys(4)]));
        }
        if let Some(de) = q.german() {
            out.push((Engine::WikipediaDe, vec![de.keys(4)]));
        }
        match q.lang {
            Some(Lang::Cargo) => out.push((Engine::Crates, en.package_words())),
            Some(Lang::Npm) => out.push((Engine::Npm, en.package_words())),
            Some(Lang::Pip) if !q.package => out.push((Engine::PyPi, en.names())),
            _ => {}
        }
        if q.version {
            out.push((Engine::Versions, en.products()));
        }
    }
    if q.web {
        out.push((Engine::Mdn, en.ladder()));
    }
    out.into_iter()
        .filter(|(_, queries)| !queries.is_empty())
        .filter_map(|(e, queries)| on_site(e, queries, q.site.as_deref()))
        .collect()
}

pub fn known(q: &Question) -> Vec<Hit> {
    let page = |code: &String| Hit {
        url: format!("https://doc.rust-lang.org/error_codes/{code}.html"),
        title: format!("Rust error code {code}"),
        boost: 1.0,
        ..Hit::default()
    };
    if q.site.is_some() { Vec::new() } else { q.rust_code.iter().map(page).collect() }
}

pub fn again(q: &Question, more: &[String]) -> Vec<Ask> {
    let en = q.english();
    let mut texts = vec![en.keys(3)];
    if !more.is_empty() {
        texts.insert(0, format!("{} {}", en.keys(4), more.join(" ")));
    }
    texts.retain(|t| !t.is_empty() && q.wordings.iter().all(|w| w.text != *t));
    texts.truncate(2);
    texts.into_iter().filter_map(|t| on_site(Engine::DuckDuckGo, vec![t], q.site.as_deref())).collect()
}

pub fn spare(q: &Question) -> Vec<Ask> {
    let en = q.english();
    [(Engine::Brave, en.search_text(q.phrase.as_deref())), (Engine::DuckDuckGo, en.keys(4))]
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
        .filter_map(|(e, text)| on_site(e, vec![text], q.site.as_deref()))
        .collect()
}

fn fetch(url: &str) -> Result<String, Outcome> {
    let res = AGENT.get(url).header("User-Agent", UA).header("Accept-Language", "en-US,en;q=0.8,de;q=0.6").call();
    let mut res = res.map_err(|e| match e {
        ureq::Error::StatusCode(code @ (403 | 429 | 451 | 503)) => Outcome::Blocked(format!("http {code}")),
        ureq::Error::StatusCode(400) if url.contains("stackexchange") => Outcome::Blocked("http 400".into()),
        _ => Outcome::Failed,
    })?;
    let mut raw = Vec::new();
    res.body_mut().as_reader().take(BODY_MAX).read_to_end(&mut raw).map_err(|_| Outcome::Failed)?;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

pub fn ask(a: &Ask, since: Option<&str>, base: Option<&str>) -> Outcome {
    for q in &a.queries {
        let url = match base {
            Some(base) => format!("{}/{}?q={}", base.trim_end_matches('/'), a.engine.name(), quote(q)),
            None => a.engine.address(q, since),
        };
        let said = fetch(&url).map(|body| match a.engine {
            Engine::Versions => releases(q, &body),
            _ => parse(a.engine, &body),
        });
        match said {
            Ok(Outcome::Hits(hits)) if hits.is_empty() => {}
            Ok(done) => return done,
            Err(Outcome::Failed) if matches!(a.engine, Engine::PyPi | Engine::Versions) => {}
            Err(fail) => return fail,
        }
    }
    Outcome::Hits(Vec::new())
}

pub fn answers(site: &str, ids: &[u64], base: Option<&str>) -> HashMap<u64, Vec<Answer>> {
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(";");
    let url = match base {
        Some(base) => format!("{}/answers?ids={list}", base.trim_end_matches('/')),
        None => format!(
            "https://api.stackexchange.com/2.3/questions/{list}/answers?order=desc&sort=votes&pagesize=40&filter=withbody&site={site}"
        ),
    };
    let mut out: HashMap<u64, Vec<Answer>> = HashMap::new();
    let Ok(body) = fetch(&url) else { return out };
    let Ok(v) = serde_json::from_str::<Value>(&body) else { return out };
    for a in list_of(&v, &["items"]) {
        let Some(id) = a["question_id"].as_u64() else { continue };
        let own = out.entry(id).or_default();
        let accepted = a["is_accepted"].as_bool().unwrap_or(false);
        if own.len() < ANSWERS || accepted {
            let text = html_text(&text_of(a, "body"), "https://stackoverflow.com");
            own.push(Answer { votes: a["score"].as_i64().unwrap_or(0), accepted, text });
        }
    }
    for own in out.values_mut() {
        own.sort_by_key(|a| (!a.accepted, -a.votes));
    }
    out
}

pub fn pypi_text(name: &str) -> Option<(String, Option<String>)> {
    let v: Value = serde_json::from_str(&fetch(&format!("https://pypi.org/pypi/{}/json", quote(name))).ok()?).ok()?;
    let about = text_of(&v["info"], "description");
    Some((about, day_of(&v["urls"][0], "upload_time")))
}

pub fn parse(engine: Engine, body: &str) -> Outcome {
    if engine.is_page() {
        let hits = page_hits(body, engine.host());
        return if hits.is_empty() && CAPTCHA.is_match(body) {
            Outcome::Blocked("captcha".into())
        } else {
            Outcome::Hits(hits.into_iter().take(PER_ENGINE).collect())
        };
    }
    match serde_json::from_str::<Value>(body) {
        Ok(v) => Outcome::Hits(api_hits(engine, &v).into_iter().take(PER_ENGINE).collect()),
        Err(_) => Outcome::Failed,
    }
}

fn releases(name: &str, body: &str) -> Outcome {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Outcome::Failed };
    let today = &local_now()[..10];
    let over = |r: &Value| r["eol"].as_bool().unwrap_or(false) || r["eol"].as_str().is_some_and(|d| d <= today);
    let line = |r: &Value| {
        let latest = Some(text_of(r, "latest")).filter(|l| !l.is_empty()).unwrap_or_else(|| text_of(r, "cycle"));
        let day = day_of(r, "latestReleaseDate").or_else(|| day_of(r, "releaseDate")).unwrap_or_default();
        let lts = match (&r["lts"], day_of(r, "lts")) {
            (Value::Bool(true), _) => ", LTS".to_string(),
            (_, Some(d)) => format!(", LTS {} {d}", if d.as_str() <= today { "since" } else { "from" }),
            _ => String::new(),
        };
        let end = match day_of(r, "eol") {
            Some(d) if over(r) => format!(", support ended {d}"),
            Some(d) => format!(", supported until {d}"),
            None if over(r) => ", no longer supported".into(),
            None => String::new(),
        };
        (latest, day, format!("{lts}{end}"))
    };
    let all = v.as_array().map_or(&[][..], Vec::as_slice);
    let Some(newest) = all.first() else { return Outcome::Failed };
    let (latest, day, more) = line(newest);
    let mut text = format!("The latest stable release of {name} is version {latest}, released {day}{more}.");
    for r in all.iter().skip(1).filter(|r| !over(r)).chain(all.iter().skip(1).filter(|r| over(r))).take(RELEASES - 1) {
        let (latest, day, more) = line(r);
        text.push_str(&format!("\n- {}: {latest}, released {day}{more}", text_of(r, "cycle")));
    }
    Outcome::Hits(vec![Hit {
        url: format!("https://endoflife.date/{}", product(name)),
        title: format!("{name} releases and support dates"),
        snippet: text,
        date: Some(day).filter(|d| !d.is_empty()),
        ready: true,
        boost: 1.0,
        ..Hit::default()
    }])
}

fn clean(html: &str) -> String {
    let text = TAGS.replace_all(html, "");
    let text = text
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&");
    SPACE.replace_all(&text, " ").trim().to_string()
}

fn cut(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

fn real_target(href: &str) -> String {
    let href = href.replace("&amp;", "&");
    let href = if href.starts_with("//") { format!("https:{href}") } else { href };
    if host_of(&href).ends_with("duckduckgo.com")
        && let Some(target) = href.split(['?', '&']).find_map(|kv| kv.strip_prefix("uddg="))
    {
        return unquote(target);
    }
    href
}

pub fn page_hits(body: &str, own: &str) -> Vec<Hit> {
    let mut seen = HashSet::new();
    let mut out: Vec<Hit> = Vec::new();
    let anchors: Vec<_> = ANCHOR.captures_iter(body).collect();
    for (i, cap) in anchors.iter().enumerate() {
        let url = real_target(&cap[1]);
        let host = host_of(&url);
        if !url.starts_with("http") || host.is_empty() || host == own || host.ends_with(&format!(".{own}")) {
            continue;
        }
        let title = clean(&cap[2]);
        if title.chars().count() < 8 || (title.starts_with("http") && title.chars().count() < 25) {
            continue;
        }
        if !seen.insert(url.trim_end_matches('/').to_string()) {
            continue;
        }
        let from = cap.get(0).map_or(0, |m| m.end());
        let to = anchors.get(i + 1).and_then(|c| c.get(0)).map_or(body.len(), |m| m.start());
        let rest = &body[from..to.max(from)];
        let snippet = SNIP.captures(rest).map_or_else(|| clean(rest), |c| clean(&c[1]));
        let date = STAMP.captures(rest).map(|c| c[1].to_string());
        out.push(Hit { url, title, snippet: cut(&snippet, SNIPPET), date, ..Hit::default() });
    }
    out
}

fn list_of<'a>(v: &'a Value, path: &[&str]) -> &'a [Value] {
    path.iter().try_fold(v, |acc, key| acc.get(*key)).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn text_of(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn day_of(v: &Value, key: &str) -> Option<String> {
    let text = text_of(v, key);
    (text.len() >= 10 && text.is_char_boundary(10)).then(|| text[..10].to_string())
}

fn thousands(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{}k", n / 1_000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn liked(n: u64, much: f64) -> f64 {
    ((n as f64).ln_1p() / much.ln()).min(1.0)
}

fn package(name: String, url: String, about: String, tail: String, date: Option<String>) -> Hit {
    let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
    let snippet = format!("{about} ({tail})");
    Hit { url, title: name.clone(), snippet, date, ready: true, package: Some(name), ..Hit::default() }
}

fn api_hits(engine: Engine, v: &Value) -> Vec<Hit> {
    let hits: Vec<Hit> = match engine {
        Engine::WikipediaEn | Engine::WikipediaDe => list_of(v, &["query", "search"])
            .iter()
            .map(|r| {
                let title = text_of(r, "title");
                let url = format!("https://{}/wiki/{}", engine.host(), title.replace(' ', "_"));
                Hit { url, title, snippet: clean(&text_of(r, "snippet")), ..Hit::default() }
            })
            .collect(),
        Engine::Repos => list_of(v, &["items"])
            .iter()
            .map(|r| {
                let n = r["stargazers_count"].as_u64().unwrap_or(0);
                let stars = thousands(n);
                Hit {
                    url: text_of(r, "html_url"),
                    title: text_of(r, "full_name"),
                    snippet: format!("{} ({stars} stars)", cut(&text_of(r, "description"), SNIPPET)),
                    date: day_of(r, "pushed_at"),
                    boost: if n < FEW_STARS { -0.4 } else { liked(n, 1e5) },
                    ..Hit::default()
                }
            })
            .collect(),
        Engine::Issues => list_of(v, &["items"])
            .iter()
            .filter(|r| r.get("pull_request").is_none())
            .map(|r| Hit {
                url: text_of(r, "html_url"),
                title: format!("{} ({})", clean(&text_of(r, "title")), text_of(r, "state")),
                snippet: cut(&text_of(r, "body"), BODY_CHARS),
                date: day_of(r, "updated_at"),
                ..Hit::default()
            })
            .collect(),
        Engine::StackOverflow => list_of(v, &["items"])
            .iter()
            .filter(|r| r["answer_count"].as_u64().unwrap_or(0) > 0)
            .map(|r| Hit {
                url: text_of(r, "link"),
                title: clean(&text_of(r, "title")),
                snippet: cut(&html_text(&text_of(r, "body"), "https://stackoverflow.com"), BODY_CHARS),
                date: r["last_activity_date"].as_i64().map(super::question::day),
                boost: liked(r["score"].as_u64().unwrap_or(0), 1e3),
                ..Hit::default()
            })
            .collect(),
        Engine::HackerNews => list_of(v, &["hits"])
            .iter()
            .map(|r| {
                let url = text_of(r, "url");
                let own = format!("https://news.ycombinator.com/item?id={}", text_of(r, "objectID"));
                Hit {
                    url: if url.is_empty() { own } else { url },
                    title: clean(&text_of(r, "title")),
                    snippet: cut(&clean(&text_of(r, "story_text")), SNIPPET),
                    date: day_of(r, "created_at"),
                    ..Hit::default()
                }
            })
            .collect(),
        Engine::Crates => list_of(v, &["crates"])
            .iter()
            .map(|r| {
                let name = text_of(r, "name");
                let n = r["recent_downloads"].as_u64().unwrap_or(0);
                let tail =
                    format!("Rust crate {}, {} downloads in 90 days", text_of(r, "max_stable_version"), thousands(n));
                let url = format!("https://crates.io/crates/{name}");
                let hit = package(name, url, text_of(r, "description"), tail, day_of(r, "updated_at"));
                Hit { boost: liked(n, 1e8), ..hit }
            })
            .collect(),
        Engine::Npm => list_of(v, &["objects"])
            .iter()
            .map(|r| {
                let p = &r["package"];
                let name = text_of(p, "name");
                let n = r["downloads"]["weekly"].as_u64().unwrap_or(0);
                let tail = format!("npm package {}, {} downloads a week", text_of(p, "version"), thousands(n));
                let url = format!("https://www.npmjs.com/package/{name}");
                let hit = package(name, url, text_of(p, "description"), tail, day_of(p, "date"));
                Hit { boost: liked(n, 1e8), ..hit }
            })
            .collect(),
        Engine::PyPi => {
            let info = &v["info"];
            let name = text_of(info, "name");
            let tail = format!("PyPI {}, Python {}", text_of(info, "version"), text_of(info, "requires_python"));
            let url = format!("https://pypi.org/project/{name}");
            let hit = package(name, url, text_of(info, "summary"), tail, day_of(&v["urls"][0], "upload_time"));
            vec![hit]
        }
        Engine::Mdn => list_of(v, &["documents"])
            .iter()
            .map(|r| Hit {
                url: format!("https://developer.mozilla.org{}", text_of(r, "mdn_url")),
                title: text_of(r, "title"),
                snippet: clean(&text_of(r, "summary")),
                ..Hit::default()
            })
            .collect(),
        Engine::DuckDuckGo | Engine::Brave | Engine::Versions => Vec::new(),
    };
    hits.into_iter().filter(|h| !h.url.is_empty() && !h.title.is_empty()).collect()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn load(home: &Path) -> Map<String, Value> {
    fs::read_to_string(home.join(STATE))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn blocked(home: &Path, engine: Engine) -> bool {
    load(home).get(engine.name()).and_then(Value::as_u64).is_some_and(|until| until > now())
}

pub fn mark(home: &Path, engine: Engine, block: bool) {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut state = load(home);
    if block {
        let pause = if engine.is_page() || engine == Engine::StackOverflow { PAGE_PAUSE } else { API_PAUSE };
        state.insert(engine.name().into(), Value::from(now() + pause));
    } else if state.remove(engine.name()).is_none() {
        return;
    }
    let path = home.join(STATE);
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = wisply_core::save(path, Value::Object(state).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(engine: Engine, body: &str) -> Vec<Hit> {
        match parse(engine, body) {
            Outcome::Hits(h) => h,
            _ => panic!("no hits"),
        }
    }

    fn question(text: &str, site: Option<&str>) -> Question {
        Question::new(&[text.to_string()], site, None, None)
    }

    fn engines(asks: &[Ask]) -> Vec<&'static str> {
        asks.iter().map(|a| a.engine.name()).collect()
    }

    #[test]
    fn result_pages_give_real_links_and_their_text() {
        let lite = "<td><a rel=\"nofollow\" href=\"//duckduckgo.com/l/?uddg=https%3A%2F%2Fsqlite.org%2Fwal.html&amp;rut=x\" class='result-link'>Write-Ahead Logging</a></td>\
            <tr><td class='result-snippet'>Checkpoint <b>starvation</b> &amp; readers.</td></tr>\
            <span class='link-text'>sqlite.org/wal.html</span><span class='timestamp'>2025-04-21T00:00:00.0000000</span>\
            <a href=\"https://duckduckgo.com/y.js?ad=1\">Sponsored result here</a>";
        let got = hits(Engine::DuckDuckGo, lite);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].url, "https://sqlite.org/wal.html");
        assert_eq!(got[0].snippet, "Checkpoint starvation & readers.");
        assert_eq!(got[0].date.as_deref(), Some("2025-04-21"));
        assert!(matches!(parse(Engine::Brave, "<form id=captcha>"), Outcome::Blocked(_)));
    }

    #[test]
    fn apis_become_hits() {
        let wiki = r#"{"query":{"search":[{"title":"Rust (programming language)","snippet":"a <b>language</b>"}]}}"#;
        assert_eq!(hits(Engine::WikipediaEn, wiki)[0].url, "https://en.wikipedia.org/wiki/Rust_(programming_language)");
        let gh = r#"{"items":[{"html_url":"https://github.com/x/y","full_name":"x/y","description":"Folia lib","stargazers_count":1234,"pushed_at":"2026-02-01T00:00:00Z"}]}"#;
        let h = &hits(Engine::Repos, gh)[0];
        assert_eq!((h.snippet.as_str(), h.date.as_deref()), ("Folia lib (1k stars)", Some("2026-02-01")));
        let hn = r#"{"hits":[{"url":"","objectID":"42","title":"Ask HN"}]}"#;
        assert_eq!(hits(Engine::HackerNews, hn)[0].url, "https://news.ycombinator.com/item?id=42");
        let so = r#"{"items":[{"link":"https://stackoverflow.com/questions/1/a","title":"A &lt;b&gt;","body":"<p>x</p>","answer_count":2,"last_activity_date":1700000000},{"link":"u","title":"t","answer_count":0}]}"#;
        let h = hits(Engine::StackOverflow, so);
        assert_eq!((h.len(), h[0].title.as_str(), h[0].date.as_deref()), (1, "A <b>", Some("2023-11-15")));
        let krate = r#"{"crates":[{"name":"ureq","description":"Simple HTTP","max_stable_version":"3.1.2","recent_downloads":12000000,"updated_at":"2026-01-02T03:04:05Z"}]}"#;
        let h = &hits(Engine::Crates, krate)[0];
        assert_eq!(h.snippet, "Simple HTTP (Rust crate 3.1.2, 12.0M downloads in 90 days)");
        assert!(h.ready && h.package.as_deref() == Some("ureq"));
    }

    #[test]
    fn a_question_goes_only_where_it_can_be_answered() {
        let asks = plan(&question("error[E0502]: cannot borrow `v` as mutable because it is also borrowed", None));
        assert_eq!(engines(&asks), ["duckduckgo", "stackoverflow", "github-issues"]);
        assert!(asks[2].queries[0].starts_with("\"cannot borrow v as mutable"), "{asks:?}");
        let asks = plan(&question("rust http client crate", None));
        assert!(engines(&asks).contains(&"crates.io") && engines(&asks).contains(&"github"), "{asks:?}");
        let asks = plan(&question("Wie hoch ist der Mindestlohn 2027", None));
        assert_eq!(engines(&asks), ["duckduckgo", "wikipedia-de"]);
        let asks = plan(&question("css grid subgrid", None));
        assert!(engines(&asks).contains(&"mdn"), "{asks:?}");
    }

    #[test]
    fn releases_become_one_plain_answer() {
        let body = r#"[{"cycle":"1.100","releaseDate":"2026-11-12","eol":false,"latest":"1.100.1","latestReleaseDate":"2026-11-27","lts":false},
            {"cycle":"1.2","releaseDate":"2020-01-01","eol":"2020-02-01","latest":"1.2.3","latestReleaseDate":"2020-01-05","lts":true}]"#;
        let Outcome::Hits(hits) = releases("rust", body) else { panic!("no releases") };
        assert_eq!(
            hits[0].snippet,
            "The latest stable release of rust is version 1.100.1, released 2026-11-27.\n\
             - 1.2: 1.2.3, released 2020-01-05, LTS, support ended 2020-02-01"
        );
        assert!(hits[0].ready && hits[0].url == "https://endoflife.date/rust");
        assert_eq!(Engine::Versions.address("node", None), "https://endoflife.date/api/nodejs.json");
        let asks = plan(&question("latest stable rust version", None));
        assert!(asks.iter().any(|a| a.engine == Engine::Versions && a.queries[0] == "rust"), "{asks:?}");
        let asks = plan(&question("python library extract text from pdf", None));
        assert!(!engines(&asks).contains(&"pypi"), "{asks:?}");
        let page = known(&question("error[E0502]: cannot borrow `v` as mutable", None));
        assert_eq!(page[0].url, "https://doc.rust-lang.org/error_codes/E0502.html");
    }

    #[test]
    fn one_site_keeps_to_that_site() {
        let asks = plan(&question("wal crash", Some("https://github.com/rust-lang/rust")));
        assert_eq!(engines(&asks), ["duckduckgo", "github-issues"]);
        assert_eq!(asks[0].queries, ["wal crash site:github.com/rust-lang/rust"]);
        assert!(asks[1].queries[0].ends_with(" repo:rust-lang/rust"), "{asks:?}");
        assert_eq!(engines(&plan(&question("wal crash", Some("sqlite.org")))), ["duckduckgo"]);
    }

    #[test]
    fn addresses_carry_the_words_and_the_date() {
        let url = Engine::DuckDuckGo.address("a b&c", Some("2026-01-01"));
        assert!(url.contains("?q=a+b%26c&df=2026-01-01.."), "{url}");
        assert!(Engine::HackerNews.address("a", Some("2026-01-01")).contains("created_at_i%3E17"));
        assert!(!Engine::Issues.address("a", None).contains("updated"));
        assert_eq!(unquote("a+b%26c"), "a b&c");
        assert_eq!(host_of("https://www.Example.com:8080/a"), "example.com");
        assert_eq!(asked_on("https://stackoverflow.com/questions/12/x"), Some(("stackoverflow".into(), 12)));
        assert_eq!(asked_on("https://unix.stackexchange.com/q/7"), Some(("unix".into(), 7)));
        assert_eq!(asked_on("https://stackoverflow.com/tags"), None);
    }
}
