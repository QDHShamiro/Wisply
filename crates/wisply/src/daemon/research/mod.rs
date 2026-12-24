mod engines;
mod kept;
mod pages;
mod question;
mod rank;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use wisply_core::{Call, Fail};

use super::ctx::Ctx;
use super::docs::project_kind;
use super::{Daemon, Out, Pending, web};
use engines::{Ask, Engine, Hit, Outcome};
use pages::{Page, Pool};
use question::Question;
use rank::Ranking;

const DOMAINS: &str = "research/domains.txt";
const SEARCH_WAIT: Duration = Duration::from_secs(5);
const READ_LEAST: Duration = Duration::from_secs(4);
const LATE: Duration = Duration::from_millis(500);
const TICK: Duration = Duration::from_millis(40);
const SPARE_TIME: Duration = Duration::from_secs(25);
const TITLE_MAX: usize = 80;
const EXPAND: usize = 2;
const CLOSEST: usize = 2;
const WEAKER: f64 = 0.62;
const THIN: usize = 2;
const NO_WEB: &str = "no search engine answered (bot check)";
const GOOGLE: &str = "https://www.google.com/search?hl=en&q=";
const GOOGLE_JS: &str = "[...document.querySelectorAll('a h3')].map(h => { \
    const a = h.closest('a'); const box = a.closest('[data-hveid]') || a.parentElement.parentElement; \
    const flat = t => (t || '').replace(/\\s+/g, ' ').trim(); \
    return [a.href, flat(h.textContent), flat(box.innerText).slice(0, 400)].join('\\t') }).join('\\n')";

struct Level {
    rank: usize,
    read: usize,
    enough: usize,
    budget: Duration,
    sources: usize,
    first: usize,
    other: usize,
    quotes: usize,
    size: usize,
}

const QUICK: Level = Level {
    rank: 0,
    read: 5,
    enough: 1,
    budget: Duration::from_secs(9),
    sources: 2,
    first: 380,
    other: 220,
    quotes: 1,
    size: 900,
};
const NORMAL: Level = Level {
    rank: 1,
    read: 8,
    enough: 3,
    budget: Duration::from_secs(15),
    sources: 5,
    first: 420,
    other: 260,
    quotes: 1,
    size: 1500,
};
const DEEP: Level = Level {
    rank: 2,
    read: 12,
    enough: 7,
    budget: Duration::from_secs(30),
    sources: 8,
    first: 420,
    other: 420,
    quotes: 2,
    size: 5000,
};

struct Job {
    home: PathBuf,
    q: Question,
    level: &'static Level,
    base: Option<String>,
    extra: Vec<(String, f64)>,
    started: Instant,
}

#[derive(Clone, Default)]
struct Found {
    pages: Vec<Page>,
    package: Option<String>,
    notes: Vec<String>,
    good: usize,
    web: bool,
    direct: Vec<&'static str>,
}

impl Found {
    fn without_web(&self) -> String {
        match self.direct.as_slice() {
            [] => format!("{NO_WEB}, the other sources had nothing either"),
            some => format!("{NO_WEB}, only {} did", some.join(", ")),
        }
    }

    fn is_thin(&self, level: &Level) -> bool {
        self.good == 0 || (!self.web && self.good < THIN.min(level.enough))
    }
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let asked: Vec<String> = c.pos.iter().filter(|q| q.chars().any(char::is_alphanumeric)).cloned().collect();
    let example = "wisply research \"folia region scheduler run task\" --since 2025";
    if asked.is_empty() {
        return Err(Fail::hint("research needs a question", example));
    }
    let level = match (c.on("quick"), c.on("deep")) {
        (true, _) => &QUICK,
        (_, true) => &DEEP,
        _ => &NORMAL,
    };
    let since = match c.val("since").filter(|s| !s.trim().is_empty()) {
        Some(s) => Some(question::since(s).ok_or_else(|| {
            Fail::hint(format!("--since cannot read \"{}\"", web::head(s, 40)), "--since 2026, 2026-06 or 30d")
        })?),
        None => None,
    };
    let q = Question::new(
        &asked,
        c.val("site").map(str::trim).filter(|s| !s.is_empty()),
        since,
        project_kind(Path::new(&ctx.cwd)),
    );
    if q.wordings.is_empty() {
        return Err(Fail::hint("nothing to search for is left without paths, addresses and secrets", example));
    }
    if !c.on("fresh")
        && let Some(report) = kept::find(&d.home, &q, level.rank)
    {
        return Ok(Out::Text(report));
    }
    let job = Arc::new(Job {
        home: d.home.clone(),
        q,
        level,
        base: std::env::var(engines::BASE_VAR).ok().filter(|b| !b.is_empty()),
        extra: domains(&d.home),
        started: Instant::now(),
    });
    let mut work = start(&job, |job| gather(&job))?;
    let mut browser = job.base.is_none();
    let mut before: Option<Found> = None;
    Ok(Out::Wait(Pending::new(level.budget + SPARE_TIME, TICK, move |d, ctx, last| match work.try_recv() {
        Ok(found) => {
            let early = job.started.elapsed() < level.budget;
            if found.is_thin(level) && std::mem::take(&mut browser) && early && web::any_browser(d) {
                let hits = google(d, ctx, &job.q);
                if !hits.is_empty() {
                    before = Some(found.clone());
                    work = start(&job, move |job| after_google(&job, found, hits))?;
                    return Ok(None);
                }
            }
            report(&job, &found).map(Some)
        }
        Err(TryRecvError::Empty) if last => match before.take() {
            Some(found) => report(&job, &found).map(Some),
            None => Err(Fail::new("research took too long")),
        },
        Err(TryRecvError::Empty) => Ok(None),
        Err(TryRecvError::Disconnected) => Err(Fail::new("research failed: the worker stopped")),
    })))
}

pub fn note(home: &Path, asked: &str) -> PathBuf {
    kept::file(home, &Question::new(&[asked.to_string()], None, None, None), QUICK.rank)
}

fn start(job: &Arc<Job>, work: impl FnOnce(Arc<Job>) -> Found + Send + 'static) -> Result<Receiver<Found>, Fail> {
    let (tx, rx) = mpsc::channel();
    let job = job.clone();
    thread::Builder::new()
        .name("research".into())
        .spawn(move || {
            let _ = tx.send(work(job));
        })
        .map_err(|e| Fail::new(format!("research could not start a worker: {e}")))?;
    Ok(rx)
}

fn gather(job: &Job) -> Found {
    let (q, level) = (&job.q, job.level);
    let mut deadline = job.started + level.budget;
    let mut found = Found::default();
    let mut pool = Pool::default();
    if job.base.is_none() {
        pool.add(Engine::DuckDuckGo, engines::known(q), q);
    }
    found.web = search(job, engines::plan(q), &mut pool, &mut found);
    if !found.web {
        found.web = search(job, engines::spare(q), &mut pool, &mut found);
        deadline = deadline.max(Instant::now() + READ_LEAST);
    }
    if !found.web && job.base.is_none() {
        found.notes = vec![found.without_web()];
    }
    read(job, &mut pool, &mut found, deadline);
    if (found.good < level.enough || level.rank == DEEP.rank) && Instant::now() < deadline {
        let more = if level.rank == QUICK.rank { Vec::new() } else { ranking(job, &found.pages).expand(EXPAND) };
        let before = pool.len();
        search(job, engines::again(q, &more), &mut pool, &mut found);
        if before + pool.len() > 0 {
            read(job, &mut pool, &mut found, deadline);
        }
    }
    found
}

fn after_google(job: &Job, mut found: Found, hits: Vec<Hit>) -> Found {
    let mut pool = Pool::default();
    pool.add(Engine::DuckDuckGo, hits, &job.q);
    found.notes = vec!["Google ran in your browser, the free sources had too little".into()];
    found.web = true;
    read(job, &mut pool, &mut found, Instant::now() + job.level.budget);
    found
}

fn ranking<'a>(job: &'a Job, pages: &[Page]) -> Ranking<'a> {
    Ranking::new(&job.q, pages, |host| pages::prior(host, &job.extra))
}

fn read(job: &Job, pool: &mut Pool, found: &mut Found, deadline: Instant) {
    let todo = pool.take(&job.extra, job.level.read);
    let want = job.level.sources.saturating_sub(found.good).max(1);
    found.pages.extend(pages::read_all(todo, &job.q, want, deadline, job.base.as_deref()));
    found.good = ranking(job, &found.pages).good();
}

fn search(job: &Job, asks: Vec<Ask>, pool: &mut Pool, found: &mut Found) -> bool {
    let (tx, rx) = mpsc::channel();
    let mut open = 0;
    let mut pages_open = 0;
    for ask in asks.into_iter().filter(|a| !engines::blocked(&job.home, a.engine)) {
        let (tx, since, base) = (tx.clone(), job.q.since.clone(), job.base.clone());
        open += 1;
        pages_open += usize::from(ask.engine.is_page());
        let _ = thread::Builder::new().name("research-ask".into()).spawn(move || {
            let _ = tx.send((ask.engine, engines::ask(&ask, since.as_deref(), base.as_deref())));
        });
    }
    drop(tx);
    let mut until = Instant::now() + SEARCH_WAIT;
    let mut web = false;
    while open > 0 {
        let Ok((engine, outcome)) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) else { break };
        open -= 1;
        match outcome {
            Outcome::Hits(hits) => {
                if !hits.is_empty() {
                    engines::mark(&job.home, engine, false);
                    web |= engine.is_page();
                    if !engine.is_page() && !found.direct.contains(&engine.name()) {
                        found.direct.push(engine.name());
                    }
                }
                pool.add(engine, hits, &job.q);
            }
            Outcome::Blocked(why) => {
                engines::mark(&job.home, engine, true);
                if engine.is_page() {
                    found.notes.push(format!("{} blocked ({})", engine.name(), web::head(&why, 40)));
                }
            }
            Outcome::Failed => {}
        }
        if engine.is_page() {
            pages_open -= 1;
            if pages_open == 0 {
                until = until.min(Instant::now() + LATE);
            }
        }
    }
    let words: Vec<String> = job.q.wordings.iter().flat_map(|w| w.names()).collect();
    found.package = found.package.take().or_else(|| pool.package_named(&words));
    web
}

fn google(d: &Daemon, ctx: &mut Ctx, q: &Question) -> Vec<Hit> {
    let mut text = q.wordings[0].search_text(q.phrase.as_deref());
    if let Some(site) = &q.site {
        text.push_str(&format!(" site:{site}"));
    }
    if let Some(since) = &q.since {
        text.push_str(&format!(" after:{since}"));
    }
    let Ok(said) = web::browser_js(d, ctx, &format!("{GOOGLE}{}", engines::quote(&text)), GOOGLE_JS) else {
        return Vec::new();
    };
    said.lines()
        .filter_map(|l| {
            let mut parts = l.splitn(3, '\t');
            let (url, title) = (parts.next()?.trim(), parts.next()?.trim());
            let fits = url.starts_with("http") && !engines::host_of(url).contains("google.") && !title.is_empty();
            fits.then(|| Hit {
                url: url.into(),
                title: title.into(),
                snippet: parts.next().unwrap_or("").trim().into(),
                ..Hit::default()
            })
        })
        .collect()
}

fn one_line(text: &str, n: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= n { flat } else { format!("{} …", web::head(&flat, n).trim_end()) }
}

fn count(text: &str) -> usize {
    text.chars().count()
}

fn source(n: usize, page: &Page, dated: bool, quotes: &[String]) -> String {
    let date = match &page.date {
        Some(d) => format!(" · {d}"),
        None if dated => " · no date".into(),
        None => String::new(),
    };
    let part = if page.snippet { " · only the search text, the page gave none" } else { "" };
    let mut out = format!("[{n}] {} · {}{date}{part}", one_line(&page.title, TITLE_MAX), page.url);
    for quote in quotes {
        for line in quote.lines() {
            out.push_str(&format!("\n  {line}"));
        }
    }
    out
}

fn report(job: &Job, found: &Found) -> Result<String, Fail> {
    let (q, level) = (&job.q, job.level);
    let blocked = found.notes.iter().map(|n| format!("\n! {n}")).collect::<String>();
    let ranking = ranking(job, &found.pages);
    if ranking.order.is_empty() {
        let read = found.pages.len();
        return Err(Fail::hint(
            format!("research found nothing that fits ({read} pages read){blocked}"),
            "ask in other words or in English, or without --site and --since",
        ));
    }
    let good = ranking.good();
    let texts = kept::texts(&job.home, &found.pages);
    let head = format!(
        "{} of {} pages fit, {:.1} s{}{blocked}",
        good,
        found.pages.len(),
        job.started.elapsed().as_secs_f64(),
        if good == 0 { ". Nothing fits well, this is the closest:" } else { "" }
    );
    let shown = if good == 0 { CLOSEST } else { good.min(level.sources) };
    let best = ranking.order.iter().take(shown).find_map(|j| found.pages[j.page].package.as_ref());
    let package = if q.package { best } else { found.package.as_ref() };
    let docs = package.filter(|_| q.lang.is_some()).map(|p| {
        let rest: Vec<String> = q.english().names().into_iter().filter(|w| w != p).collect();
        format!("how to use it: wisply docs {p} \"{}\"\n", rest.join(" "))
    });
    let foot =
        format!("{}one page: wisply read <url> -q \"…\" · all texts: {}", docs.unwrap_or_default(), texts.display());
    let room = level.size.saturating_sub(count(&head) + count(&foot) + 2);
    let dated = q.fresh || q.since.is_some();
    let best = ranking.order[0].score;
    let mut out: Vec<String> = Vec::new();
    let mut used = 0;
    for j in ranking.order.iter().take(shown) {
        if level.rank < DEEP.rank && !out.is_empty() && j.score < best * WEAKER {
            break;
        }
        let page = &found.pages[j.page];
        let limit = if out.is_empty() { level.first } else { level.other };
        let mut quotes = ranking.quotes(j.page, limit, level.quotes);
        let mut text = source(out.len() + 1, page, dated, &quotes);
        while quotes.len() > 1 && used + count(&text) > room {
            quotes.pop();
            text = source(out.len() + 1, page, dated, &quotes);
        }
        if !out.is_empty() && used + count(&text) > room {
            continue;
        }
        used += count(&text) + 1;
        out.push(text);
    }
    let body = format!("{head}\n{}\n{foot}", out.join("\n"));
    if good > 0 {
        kept::keep(&job.home, q, level.rank, &body);
    }
    Ok(body)
}

fn domains(home: &Path) -> Vec<(String, f64)> {
    let Ok(text) = fs::read_to_string(home.join(DOMAINS)) else { return Vec::new() };
    text.lines()
        .map(str::trim)
        .filter_map(|l| {
            let (sign, host) = l.split_at(l.find(|c: char| c != '+' && c != '-')?);
            let v = match sign {
                "+" => 0.3,
                "++" => 0.6,
                "-" => -0.5,
                "--" => -1.0,
                _ => return None,
            };
            Some((engines::host_of(host.trim()), v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(home: &Path, text: &str, level: &'static Level) -> Job {
        Job {
            home: home.to_path_buf(),
            q: Question::new(&[text.to_string()], None, None, None),
            level,
            base: None,
            extra: Vec::new(),
            started: Instant::now(),
        }
    }

    fn page(n: usize, text: &str) -> Page {
        Page {
            url: format!("https://site{n}.com/a"),
            title: format!("Page {n}"),
            text: text.into(),
            score: 0.02,
            ..Page::default()
        }
    }

    #[test]
    fn without_a_search_engine_only_what_answered_is_named() {
        let some = Found { direct: vec!["stackoverflow", "github"], ..Found::default() };
        assert_eq!(some.without_web(), "no search engine answered (bot check), only stackoverflow, github did");
        assert!(Found::default().without_web().ends_with("the other sources had nothing either"));
    }

    #[test]
    fn the_domain_list_is_read() {
        let home = std::env::temp_dir().join(format!("wisply-research-{}", std::process::id()));
        fs::create_dir_all(home.join("research")).unwrap();
        fs::write(home.join(DOMAINS), "+docs.example.com\n--spam.example\nnot a rule\n").unwrap();
        assert_eq!(domains(&home), [("docs.example.com".to_string(), 0.3), ("spam.example".to_string(), -1.0)]);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_report_stays_short_and_says_when_nothing_fits() {
        let home = std::env::temp_dir().join(format!("wisply-report-{}", std::process::id()));
        let kinds = ["global", "entity", "async", "delayed", "repeating", "nested", "cancelled", "chunk"];
        let pages: Vec<Page> = kinds
            .iter()
            .enumerate()
            .map(|(n, k)| {
                let tail = (0..30).map(|i| format!("{k}{i}")).collect::<Vec<_>>().join(" ");
                page(n, &format!("The folia scheduler runs {k} tasks. {tail}.\n\nMore {k} words."))
            })
            .collect();
        for level in [&QUICK, &NORMAL, &DEEP] {
            let job = job(&home, "folia scheduler", level);
            let found = Found { pages: pages.clone(), good: 8, ..Found::default() };
            let said = report(&job, &found).unwrap();
            assert!(count(&said) <= level.size, "{} of {}\n{said}", count(&said), level.size);
            assert!(said.starts_with("8 of 8 pages fit") && said.contains("\n[1] Page "), "{said}");
            assert!(kept::file(&home, &job.q, level.rank).is_file());
        }
        let odd = job(&home, "kafka consumer lag metrics", &NORMAL);
        let found = Found { pages: vec![page(1, "Bread is baked in an oven for an hour.")], ..Found::default() };
        assert!(report(&odd, &found).unwrap_err().text().contains("nothing that fits (1 pages read)"));
        let _ = fs::remove_dir_all(&home);
    }
}
