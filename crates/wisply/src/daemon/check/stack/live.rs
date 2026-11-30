use std::fs;
use std::time::SystemTime;

use regex::Regex;

use super::super::bench::raw_tokens;
use super::super::serve::{Server, Site};
use super::{Fact, Job, Row, said};
use crate::daemon::ctx::Ctx;
use crate::daemon::memory::index::vault;
use crate::daemon::tokens::{IMAGE, SCREENSHOT};
use crate::daemon::{Daemon, web};

const PAGE: &str = "look at a page";
const VIDEO: &str = "video";
const RESEARCH: &str = "research";
const NEEDS: &str = "needs the browser, wisply setup";
const SEEN: [&str; 7] = ["Sign in", "Delete all", "Open modal", "Dark mode", "Email", "Password", "Country"];
const CAPTION: &str = "Hello from the caption track";
const SHOTS: usize = 6;
const QUESTION: &str = "what is the model context protocol";
const TEXTS: &str = "full texts: ";
const SAVED: &str = "saved: vault ";

fn shot_cost() -> usize {
    usize::try_from(SCREENSHOT).unwrap_or_default()
}

fn sheet_cost() -> usize {
    let sheet = IMAGE.iter().find(|(name, _)| *name == "frames").map_or(0, |(_, tokens)| *tokens);
    usize::try_from(sheet).unwrap_or_default()
}

fn page(d: &Daemon, ctx: &mut Ctx, base: &str) -> Job {
    let facts: Vec<Fact> = SEEN.iter().map(|f| Fact::text(f)).collect();
    let shot = shot_cost();
    let mut job = Job::new(PAGE, "the small test page that ships with wisply", facts.len());
    match said(d, ctx, &["open", base, "--new"]) {
        Ok((out, ms)) => {
            job.rows.push(Row::fixed("one screenshot + the page text", shot + raw_tokens(d, ctx)));
            job.rows.push(Row::wisply("wisply open <url>", &out, ms, &facts));
        }
        Err(e) => job.notes.push(format!("wisply open failed ({e})")),
    }
    job.notes.push(format!("a screenshot is counted as ~{shot} tokens; real sites: wisply bench --real"));
    job
}

fn video(d: &Daemon, ctx: &mut Ctx) -> Job {
    let facts = vec![Fact::text(CAPTION)];
    let (shot, sheet) = (shot_cost(), sheet_cost());
    let mut job = Job::new(VIDEO, format!("the test clip on that page, {SHOTS} moments"), facts.len());
    job.rows.push(Row::fixed(&format!("{SHOTS} screenshots"), SHOTS * shot));
    let count = SHOTS.to_string();
    let found = said(d, ctx, &["snap", "-f", "video"]).and_then(|(out, _)| {
        let at = Regex::new(r"(?m)^(e\d+) video").ok().and_then(|re| re.captures(&out).map(|c| c[1].to_string()));
        at.ok_or_else(|| "no video on the test page".to_string())
    });
    match found.and_then(|at| said(d, ctx, &["frames", &at, "--count", &count, "--every", "300"])) {
        Ok((out, ms)) => {
            let mut row = Row::wisply("wisply frames <video>", &out, ms, &facts);
            row.tokens += sheet;
            job.rows.push(row);
        }
        Err(e) => job.notes.push(format!("wisply frames failed ({e})")),
    }
    job.notes.push(format!("pictures have fixed costs here: a screenshot ~{shot} tokens, the frame sheet ~{sheet}"));
    job
}

pub fn browser(d: &Daemon, ctx: &mut Ctx) -> Vec<Job> {
    if !web::any_browser(d) {
        return vec![Job::skip(PAGE, NEEDS), Job::skip(VIDEO, NEEDS)];
    }
    let server = match Server::start(Site::Fixture) {
        Ok(s) => s,
        Err(e) => {
            let why = format!("test server: {e}");
            return vec![Job::skip(PAGE, why.clone()), Job::skip(VIDEO, why)];
        }
    };
    let jobs = vec![page(d, ctx, &server.base), video(d, ctx)];
    let _ = said(d, ctx, &["close"]);
    jobs
}

fn forget(d: &Daemon, out: &str, started: SystemTime) {
    let Some(name) = out.lines().find_map(|l| l.strip_prefix(SAVED)) else { return };
    let file = vault(&d.home).join(name.trim());
    if fs::metadata(&file).and_then(|m| m.created()).is_ok_and(|made| made >= started) {
        let _ = fs::remove_file(file);
    }
}

pub fn research(d: &Daemon, ctx: &mut Ctx, net: bool) -> Job {
    if !net {
        return Job::skip(RESEARCH, "live web, add --net");
    }
    let mut job = Job::new(RESEARCH, format!("\"{QUESTION}\" on the live web, the numbers change with the web"), 0);
    let started = SystemTime::now();
    match said(d, ctx, &["research", QUESTION, "--quick", "--fresh"]) {
        Ok((out, ms)) => {
            let read =
                out.lines().find_map(|l| l.split_once(TEXTS)).and_then(|(_, p)| fs::read_to_string(p.trim()).ok());
            job.rows.extend(read.map(|text| Row::hand("read the pages it read", &text, &[])));
            job.rows.push(Row::wisply("wisply research --quick", &out, ms, &[]));
            forget(d, &out, started);
        }
        Err(e) => job.notes.push(format!("wisply research failed ({e})")),
    }
    job
}
