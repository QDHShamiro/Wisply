use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;

use super::super::web::fetch_page;
use super::engines::{self, Answer, Engine, Hit, asked_on, host_of};
use super::question::{Question, flat, re};
use super::rank;

const RRF_K: f64 = 60.0;
const PER_DOMAIN: usize = 2;
pub const PACKAGES: usize = 3;
const PAGE_WAIT: Duration = Duration::from_secs(7);
const ENOUGH_AFTER: Duration = Duration::from_millis(900);
const SOME_AFTER: Duration = Duration::from_millis(2800);
const TEXT_MIN: usize = 200;
const SNIPPET_MIN: usize = 60;
const TEXT_MAX: usize = 300_000;
const HIT_COVER: f64 = 0.34;
const TRUSTED: &[&str] = &[
    "wikipedia.org",
    "stackoverflow.com",
    "stackexchange.com",
    "readthedocs.io",
    "mozilla.org",
    "rust-lang.org",
    "python.org",
    "papermc.io",
    "docs.rs",
    "arxiv.org",
    "sqlite.org",
    "microsoft.com",
    "endoflife.date",
    "europa.eu",
    "bund.de",
];
const WEAK: &[&str] = &[
    "pinterest.com",
    "quora.com",
    "facebook.com",
    "instagram.com",
    "tiktok.com",
    "linkedin.com",
    "youtube.com",
    "x.com",
];
const TRACKING: &[&str] = &["utm_", "fbclid", "gclid", "ref", "ref_src", "si", "mc_cid", "mc_eid"];

static DATES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r#"(?i)(?:dateModified|article:modified_time)["']?\s*(?:content=|:)\s*["'](\d{4}-\d{2}-\d{2})"#,
        r#"(?i)(?:article:published_time|datePublished)["']?\s*(?:content=|:)\s*["'](\d{4}-\d{2}-\d{2})"#,
        r#"(?i)<(?:time|relative-time)[^>]*datetime=["'](\d{4}-\d{2}-\d{2})"#,
        r#"(?i)"(?:updated_at|created_at|pushed_at)"\s*:\s*"(\d{4}-\d{2}-\d{2})"#,
    ]
    .iter()
    .map(|p| re(p))
    .collect()
});
static PATH_DATE: LazyLock<Regex> = LazyLock::new(|| re(r"/((?:19|20)\d{2})/(\d{2})/"));
static REPO: LazyLock<Regex> = LazyLock::new(|| re(r"^https?://github\.com/([\w.-]+)/([\w.-]+?)/?$"));
static BLOB: LazyLock<Regex> = LazyLock::new(|| re(r"^https?://github\.com/([\w.-]+)/([\w.-]+)/blob/(.+)$"));
static CRATE: LazyLock<Regex> = LazyLock::new(|| re(r"^https?://(?:www\.)?crates\.io/crates/([\w-]+)"));
static NPM: LazyLock<Regex> = LazyLock::new(|| re(r"^https?://(?:www\.)?npmjs\.com/package/((?:@[\w.-]+/)?[\w.-]+)"));
static PYPI: LazyLock<Regex> = LazyLock::new(|| re(r"^https?://pypi\.org/project/([\w.-]+)"));

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub text: String,
    pub date: Option<String>,
    pub score: f64,
    pub snippet: bool,
    pub package: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub hit: Hit,
    pub score: f64,
}

#[derive(Default)]
pub struct Pool {
    by_url: HashMap<String, Candidate>,
}

pub fn normalize(url: &str) -> String {
    let (no_frag, _) = url.split_once('#').unwrap_or((url, ""));
    let (base, query) = no_frag.split_once('?').unwrap_or((no_frag, ""));
    let rest = base.split_once("://").map_or(base, |(_, r)| r);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    if let Some((site, id)) = asked_on(url) {
        return format!("https://{site}/questions/{id}");
    }
    let kept: Vec<&str> = query
        .split('&')
        .filter(|kv| !kv.is_empty())
        .filter(|kv| {
            let key = kv.split('=').next().unwrap_or("").to_lowercase();
            !TRACKING.iter().any(|t| if t.ends_with('_') { key.starts_with(t) } else { key == *t })
        })
        .collect();
    let path = path.trim_end_matches('/');
    let mut out = format!("https://{host}");
    if !path.is_empty() {
        out.push('/');
        out.push_str(path);
    }
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    out
}

pub fn prior(host: &str, extra: &[(String, f64)]) -> f64 {
    let is = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    if let Some((_, v)) = extra.iter().find(|(d, _)| is(d)) {
        return *v;
    }
    if TRUSTED.iter().any(|d| is(d)) || ["docs.", "developer.", "learn."].iter().any(|p| host.starts_with(p)) {
        0.3
    } else if WEAK.iter().any(|d| is(d)) {
        -0.5
    } else {
        0.0
    }
}

impl Pool {
    pub fn add(&mut self, engine: Engine, hits: Vec<Hit>, q: &Question) {
        for (rank, hit) in hits.into_iter().enumerate() {
            let hay = flat(&format!("{} {} {}", hit.title, hit.snippet, hit.url));
            let cover = q.cover(&hay);
            if !engine.is_page() && cover < HIT_COVER {
                continue;
            }
            let c = self.by_url.entry(normalize(&hit.url)).or_default();
            c.score += (0.4 + cover) * (1.0 + hit.boost) / (RRF_K + rank as f64 + 1.0);
            if c.hit.url.is_empty() {
                c.hit = hit;
                continue;
            }
            if hit.snippet.len() > c.hit.snippet.len() {
                c.hit.snippet = hit.snippet;
            }
            c.hit.date = c.hit.date.take().or(hit.date);
            c.hit.package = c.hit.package.take().or(hit.package);
        }
    }

    pub fn len(&self) -> usize {
        self.by_url.len()
    }

    pub fn package_named(&self, words: &[String]) -> Option<String> {
        self.by_url.values().filter_map(|c| c.hit.package.clone()).find(|p| words.contains(&p.to_lowercase()))
    }

    pub fn take(&mut self, extra: &[(String, f64)], n: usize) -> Vec<Candidate> {
        let mut all: Vec<(String, f64)> = self
            .by_url
            .iter()
            .map(|(key, c)| (key.clone(), c.score * (1.0 + prior(&host_of(&c.hit.url), extra))))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut per: HashMap<String, usize> = HashMap::new();
        all.retain(|(key, _)| {
            let n = per.entry(host_of(key)).or_default();
            *n += 1;
            *n <= if self.by_url[key].hit.package.is_some() { PACKAGES } else { PER_DOMAIN }
        });
        all.truncate(n);
        all.into_iter().filter_map(|(key, score)| self.by_url.remove(&key).map(|c| Candidate { score, ..c })).collect()
    }
}

pub fn read_all(todo: Vec<Candidate>, q: &Question, want: usize, deadline: Instant, base: Option<&str>) -> Vec<Page> {
    let (tx, rx) = mpsc::channel();
    let mut asked: HashMap<String, Vec<(u64, Candidate)>> = HashMap::new();
    let mut open = 0;
    let mut waiting = todo.clone();
    for c in todo {
        if let Some((site, id)) = asked_on(&c.hit.url) {
            asked.entry(site).or_default().push((id, c));
            continue;
        }
        let tx = tx.clone();
        open += 1;
        let _ = thread::Builder::new().name("research-read".into()).spawn(move || {
            let _ = tx.send(vec![page(c)]);
        });
    }
    for (site, list) in asked {
        let (tx, base) = (tx.clone(), base.map(str::to_string));
        open += 1;
        let _ = thread::Builder::new().name("research-answers".into()).spawn(move || {
            let ids: Vec<u64> = list.iter().map(|(id, _)| *id).collect();
            let mut said = engines::answers(&site, &ids, base.as_deref());
            let pages = list.into_iter().map(|(id, c)| question_page(c, said.remove(&id).unwrap_or_default()));
            let _ = tx.send(pages.collect());
        });
    }
    drop(tx);
    let started = Instant::now();
    let until = deadline.min(started + PAGE_WAIT);
    let old = |p: &Page| q.since.as_deref().is_some_and(|since| p.date.as_deref().is_some_and(|d| d < since));
    let mut out: Vec<Page> = Vec::new();
    let mut good = 0;
    while open > 0 {
        let mut stop = until;
        if good >= want {
            stop = stop.min(started + ENOUGH_AFTER);
        } else if good >= want.div_ceil(2) {
            stop = stop.min(started + SOME_AFTER);
        }
        let Ok(pages) = rx.recv_timeout(stop.saturating_duration_since(Instant::now())) else { break };
        open -= 1;
        for page in pages.into_iter().flatten() {
            waiting.retain(|c| c.hit.url != page.url);
            if old(&page) {
                continue;
            }
            good += usize::from(rank::fits(&page, q));
            out.push(page);
        }
    }
    if open > 0 && good < want {
        out.extend(waiting.into_iter().filter_map(snippet_page).filter(|p| !old(p)));
    }
    out
}

fn snippet_page(c: Candidate) -> Option<Page> {
    let text = c.hit.snippet;
    (text.chars().count() >= SNIPPET_MIN).then_some(Page {
        url: c.hit.url,
        title: c.hit.title,
        text,
        date: c.hit.date,
        score: c.score,
        snippet: !c.hit.ready,
        package: c.hit.package,
    })
}

fn question_page(c: Candidate, said: Vec<Answer>) -> Option<Page> {
    if said.is_empty() {
        return snippet_page(c);
    }
    let mut text = String::new();
    for a in said {
        let mark = if a.accepted { "Accepted answer" } else { "Answer" };
        text.push_str(&format!("## {mark}, {} votes\n\n{}\n\n", a.votes, a.text.trim()));
    }
    let Hit { url, title, date, .. } = c.hit;
    let title = title.trim_end_matches(" - Stack Overflow").to_string();
    Some(Page { url, title, text, date, score: c.score, ..Page::default() })
}

fn readable(url: &str) -> String {
    if let Some(c) = REPO.captures(url) {
        return format!("https://raw.githubusercontent.com/{}/{}/HEAD/README.md", &c[1], &c[2]);
    }
    if let Some(c) = BLOB.captures(url) {
        return format!("https://raw.githubusercontent.com/{}/{}/{}", &c[1], &c[2], &c[3]);
    }
    if let Some(c) = CRATE.captures(url) {
        return format!("https://docs.rs/crate/{}/latest", &c[1]);
    }
    if let Some(c) = NPM.captures(url) {
        return format!("https://unpkg.com/{}/README.md", &c[1]);
    }
    url.to_string()
}

fn body(text: &str) -> &str {
    let Some(rest) = text.trim_start().strip_prefix("---\n") else { return text };
    rest.split_once("\n---").map_or(text, |(_, body)| body.trim_start_matches('-'))
}

fn page(c: Candidate) -> Option<Page> {
    if c.hit.ready {
        return snippet_page(c);
    }
    let own = |text: String, title: &str, date: Option<String>, c: &Candidate| Page {
        url: c.hit.url.clone(),
        title: if title.trim().is_empty() { c.hit.title.clone() } else { title.trim().to_string() },
        text: body(&text).chars().take(TEXT_MAX).collect(),
        date: c.hit.date.clone().or(date),
        score: c.score,
        snippet: false,
        package: c.hit.package.clone(),
    };
    if let Some(name) = PYPI.captures(&c.hit.url) {
        return match engines::pypi_text(&name[1]) {
            Some((text, date)) if text.chars().count() >= TEXT_MIN => Some(own(text, "", date, &c)),
            _ => snippet_page(c),
        };
    }
    let place = readable(&c.hit.url);
    match fetch_page(&place) {
        Ok(f) if f.text.trim().chars().count() >= TEXT_MIN => {
            let title = if place == c.hit.url { f.title } else { String::new() };
            Some(own(f.text, &title, date(&f.place, &f.head), &c))
        }
        _ => snippet_page(c),
    }
}

pub fn date(url: &str, head: &str) -> Option<String> {
    let found = DATES.iter().find_map(|rx| rx.captures(head).map(|c| c[1].to_string()));
    let found = found.or_else(|| PATH_DATE.captures(url).map(|c| format!("{}-{}", &c[1], &c[2])))?;
    (found.as_str() <= &wisply_core::local_now()[..10]).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(text: &str) -> Question {
        Question::new(&[text.to_string()], None, None, None)
    }

    fn hit(url: &str, title: &str) -> Hit {
        Hit { url: url.into(), title: title.into(), ..Hit::default() }
    }

    #[test]
    fn the_same_page_is_one_candidate() {
        assert_eq!(normalize("https://www.A.com/x/?utm_source=q&id=3#top"), "https://a.com/x?id=3");
        assert_eq!(
            normalize("https://stackoverflow.com/questions/12/a-title?rq=1"),
            normalize("https://stackoverflow.com/q/12")
        );
        let q = question("folia scheduler");
        let mut pool = Pool::default();
        pool.add(
            Engine::DuckDuckGo,
            vec![hit("https://a.com/x", "Folia scheduler"), hit("https://b.com", "Other")],
            &q,
        );
        pool.add(Engine::Brave, vec![hit("https://www.a.com/x/", "Folia scheduler")], &q);
        assert_eq!(pool.len(), 2);
        let best = pool.take(&[], 1);
        assert_eq!(best[0].hit.url, "https://a.com/x");
        assert_eq!(pool.len(), 1);
    }

    #[test]
    fn a_hit_of_an_api_has_to_fit() {
        let q = question("ureq timeout");
        let mut pool = Pool::default();
        pool.add(Engine::HackerNews, vec![hit("https://a.com", "Cooking"), hit("https://b.com", "ureq timeouts")], &q);
        assert_eq!(pool.len(), 1);
    }

    #[test]
    fn pages_that_need_a_script_are_read_elsewhere() {
        assert_eq!(readable("https://github.com/a/b"), "https://raw.githubusercontent.com/a/b/HEAD/README.md");
        assert_eq!(readable("https://github.com/a/b/issues/3"), "https://github.com/a/b/issues/3");
        assert_eq!(
            readable("https://github.com/a/b/blob/main/x.md"),
            "https://raw.githubusercontent.com/a/b/main/x.md"
        );
        assert_eq!(readable("https://crates.io/crates/ureq"), "https://docs.rs/crate/ureq/latest");
        assert_eq!(readable("https://www.npmjs.com/package/@a/b?x"), "https://unpkg.com/@a/b/README.md");
    }

    #[test]
    fn dates_come_from_the_page_or_its_address() {
        let head = r#"<meta property="article:published_time" content="2024-01-02T03:04"><meta property="article:modified_time" content="2025-03-04">"#;
        assert_eq!(date("https://a.com", head).as_deref(), Some("2025-03-04"));
        assert_eq!(date("https://a.com/2023/05/x", "").as_deref(), Some("2023-05"));
        assert_eq!(date("https://a.com", r#"<time datetime="2999-01-01">"#), None);
    }

    #[test]
    fn the_settings_on_top_of_a_text_are_no_text() {
        assert_eq!(body("---\nname: x\n---\nReal text"), "\nReal text");
        assert_eq!(body("Plain\n---\ntext"), "Plain\n---\ntext");
    }

    #[test]
    fn answers_become_one_page() {
        let c = Candidate { hit: hit("https://stackoverflow.com/q/1", "How - Stack Overflow"), score: 1.0 };
        let said = vec![Answer { votes: 9, accepted: true, text: "Do this.".into() }];
        let page = question_page(c, said).unwrap();
        assert_eq!((page.title.as_str(), page.text.trim()), ("How", "## Accepted answer, 9 votes\n\nDo this."));
    }
}
