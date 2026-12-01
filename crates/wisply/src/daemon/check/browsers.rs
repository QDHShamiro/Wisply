use std::thread;
use std::time::{Duration, Instant};

use wisply_core::Fail;

use super::super::ctx::Ctx;
use super::super::hosts::OWN;
use super::super::{Daemon, config};
use super::{argv, once};

const PAGES: &[&str] = &[
    "example.com",
    "en.wikipedia.org/wiki/Web_browser",
    "github.com/rust-lang/rust",
    "news.ycombinator.com",
    "developer.mozilla.org/en-US/docs/Web/HTML",
    "www.theguardian.com/international",
    "stackoverflow.com/questions",
    "modrinth.com/plugins",
    "huggingface.co/models",
    "www.bbc.com/news",
];
const FORM: &str = "httpbin.org/forms/post";
const SETTLE: Duration = Duration::from_secs(15);
const NEAR: f64 = 0.25;
const NOISE: f64 = 1.1;

struct Round {
    name: String,
    open: Vec<u128>,
    text: Vec<u128>,
    snap: Vec<u128>,
    sizes: Vec<usize>,
    acts: Vec<String>,
    base_mb: u64,
    full_mb: u64,
}

#[cfg(windows)]
fn tree_mb(file: &str) -> u64 {
    let procs = crate::proctree::list();
    let mut pids: Vec<u32> = procs.iter().filter(|p| p.file == format!("{file}.exe")).map(|p| p.pid).collect();
    loop {
        let more: Vec<u32> =
            procs.iter().filter(|p| pids.contains(&p.parent) && !pids.contains(&p.pid)).map(|p| p.pid).collect();
        if more.is_empty() {
            break;
        }
        pids.extend(more);
    }
    pids.iter().filter_map(|pid| super::super::local::sys::rss_mb(*pid)).sum()
}

#[cfg(not(windows))]
fn tree_mb(file: &str) -> u64 {
    let Ok(out) = std::process::Command::new("ps").args(["-axo", "rss=,command="]).output() else { return 0 };
    let kb: u64 = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| line.to_lowercase().contains(file))
        .filter_map(|line| line.split_whitespace().next()?.parse::<u64>().ok())
        .sum();
    kb >> 10
}

fn process(name: &str) -> &'static str {
    if name == OWN { "wisply-browser" } else { "brave" }
}

fn timed(d: &Daemon, ctx: &mut Ctx, words: &[&str]) -> (u128, String, bool) {
    let t = Instant::now();
    let (out, err) = once(d, ctx, &argv(words));
    (t.elapsed().as_millis(), out, err)
}

fn median(mut v: Vec<u128>) -> u128 {
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0)
}

fn result_line(out: &str) -> String {
    out.lines().next().unwrap_or("").trim().to_string()
}

fn round(d: &Daemon, ctx: &mut Ctx, name: &str) -> Result<Round, Fail> {
    config::command(&d.home, &["browser".to_string(), name.to_string()])?;
    let mut r = Round {
        name: name.to_string(),
        open: Vec::new(),
        text: Vec::new(),
        snap: Vec::new(),
        sizes: Vec::new(),
        acts: Vec::new(),
        base_mb: 0,
        full_mb: 0,
    };
    let (_, first, failed) = timed(d, ctx, &["open", FORM, "--new"]);
    if failed {
        return Err(Fail::new(format!("{name} did not open the test page: {}", result_line(&first))));
    }
    for words in [&["type", "Customer name", "Max Mustermann"][..], &["check", "Bacon"], &["click", "Medium"]] {
        r.acts.push(result_line(&timed(d, ctx, words).1));
    }
    once(d, ctx, &argv(&["close"]));
    // Each browser sees every page once before the clock runs, so a fresh
    // profile is not measured against one that has the pages cached.
    for page in PAGES {
        once(d, ctx, &argv(&["open", page, "--new"]));
        once(d, ctx, &argv(&["close"]));
    }
    thread::sleep(SETTLE);
    r.base_mb = tree_mb(process(name));
    for page in PAGES {
        r.open.push(timed(d, ctx, &["open", page, "--new"]).0);
        let (ms, text, _) = timed(d, ctx, &["text"]);
        r.text.push(ms);
        r.sizes.push(text.len());
        r.snap.push(timed(d, ctx, &["snap"]).0);
    }
    thread::sleep(SETTLE);
    r.full_mb = tree_mb(process(name));
    for _ in PAGES {
        once(d, ctx, &argv(&["close"]));
    }
    Ok(r)
}

fn near(a: usize, b: usize) -> bool {
    let (a, b) = (a as f64, b as f64);
    (a - b).abs() <= a.max(b) * NEAR
}

fn verdict(ok: bool) -> &'static str {
    if ok { "PASS" } else { "FAIL" }
}

fn report(own: &Round, other: &Round) -> String {
    let own_mb = own.full_mb;
    let other_mb = other.full_mb.saturating_sub(other.base_mb);
    let ram = own_mb * 2 <= other_mb;
    let speeds = [
        ("open", median(own.open.clone()), median(other.open.clone())),
        ("text", median(own.text.clone()), median(other.text.clone())),
        ("snap", median(own.snap.clone()), median(other.snap.clone())),
    ];
    let fast = speeds.iter().all(|(_, a, b)| (*a as f64) <= (*b as f64) * NOISE);
    let same_pages = own.sizes.iter().zip(&other.sizes).filter(|(a, b)| near(**a, **b)).count();
    let same_acts = own.acts == other.acts;
    let same = same_pages == PAGES.len() && same_acts;
    let mut rows = vec![format!("browser bench: {} vs {} on {} pages", own.name, other.name, PAGES.len())];
    rows.push(format!(
        "{} memory: {own_mb} MB (whole Wisply browser) vs {other_mb} MB (what the same {} tabs add in {}); goal: at most half",
        verdict(ram),
        PAGES.len(),
        other.name
    ));
    for (cmd, a, b) in speeds {
        rows.push(format!("{} speed {cmd}: {a} ms vs {b} ms (median)", verdict((a as f64) <= (b as f64) * NOISE)));
    }
    rows.push(format!(
        "{} same results: text of {same_pages}/{} pages within {}%, type/check/click answers {}",
        verdict(same),
        PAGES.len(),
        (NEAR * 100.0) as u32,
        if same_acts { "identical".to_string() } else { format!("differ: {:?} vs {:?}", own.acts, other.acts) }
    ));
    for (i, page) in PAGES.iter().enumerate() {
        if let (Some(a), Some(b)) = (own.sizes.get(i), other.sizes.get(i))
            && !near(*a, *b)
        {
            rows.push(format!("  differs: {page} ({a} vs {b} chars of text)"));
        }
    }
    rows.push(format!("{} overall", verdict(ram && fast && same)));
    rows.join("\n")
}

pub fn browsers(d: &Daemon, ctx: &mut Ctx) -> Result<String, Fail> {
    let Some(other) = d.hosts.alive().into_iter().find(|h| h.brand != OWN) else {
        return Err(Fail::hint(
            "the browser bench needs your other browser open to compare with",
            "open Brave, then wisply bench browsers",
        ));
    };
    let before = config::text(&config::load(&d.home), "browser");
    let rounds = round(d, ctx, OWN).and_then(|own| Ok((own, round(d, ctx, &other.brand)?)));
    config::command(&d.home, &["browser".to_string(), before])?;
    let (own, other) = rounds?;
    Ok(report(&own, &other))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str, ms: u128, base: u64, full: u64) -> Round {
        Round {
            name: name.into(),
            open: vec![ms; 3],
            text: vec![ms; 3],
            snap: vec![ms; 3],
            sizes: vec![1000; PAGES.len()],
            acts: vec!["ok".into()],
            base_mb: base,
            full_mb: full,
        }
    }

    #[test]
    fn report_passes_only_when_all_three_goals_hold() {
        let good = report(&sample("wisply", 100, 0, 400), &sample("brave", 120, 2000, 3000));
        assert!(good.ends_with("PASS overall"), "{good}");
        let heavy = report(&sample("wisply", 100, 0, 600), &sample("brave", 120, 2000, 3000));
        assert!(heavy.contains("FAIL memory") && heavy.ends_with("FAIL overall"), "{heavy}");
        let slow = report(&sample("wisply", 200, 0, 400), &sample("brave", 120, 2000, 3000));
        assert!(slow.contains("FAIL speed open") && slow.ends_with("FAIL overall"), "{slow}");
    }

    #[test]
    fn text_sizes_count_as_same_within_a_quarter() {
        assert!(near(1000, 800) && near(0, 0));
        assert!(!near(1000, 500));
    }
}
