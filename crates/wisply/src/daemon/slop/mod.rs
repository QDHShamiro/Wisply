//! `wisply slop`: finds what makes a site, app, document, text, image or video look made by AI and
//! left unchecked, plus the security and speed holes that usually come with it.

mod deps;
mod docs;
mod facts;
mod files;
mod live;
mod probe;
mod report;
mod rules;
mod scan;
mod text;
mod visual;

use std::path::PathBuf;
use std::time::Duration;

use wisply_core::{Call, Fail};

use super::ctx::Ctx;
use super::secure::{allow, closed_game};
use super::{Daemon, Out, config, game, media, web};
use report::{AREAS, Meta, Report, Sev};

const WAIT: Duration = Duration::from_secs(600);
const CHARS: usize = 8000;
const USAGE: &str = "wisply slop [folder|file|domain] [--text \"draft\" --as mail] [--skip id,id] [--json]";
const AS_WORDS: &str = "web, social, mail, readme, doc, slide, prose";
const LEVELS: &str = "--fail-on high|medium|low";

fn checks() -> impl Iterator<Item = &'static Meta> {
    [scan::CHECKS, text::CHECKS, docs::CHECKS, facts::CHECKS, visual::CHECKS, deps::CHECKS, live::CHECKS, probe::CHECKS]
        .into_iter()
        .flatten()
}

struct Common {
    json: bool,
    skip: Vec<String>,
    fail_on: Option<Sev>,
}

impl Common {
    fn of(c: &Call) -> Result<Common, Fail> {
        let skip = c
            .val("skip")
            .map(|s| s.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect())
            .unwrap_or_default();
        let fail_on = match c.val("fail-on") {
            Some(v) => Some(
                Sev::parse(&v.to_lowercase())
                    .ok_or_else(|| Fail::hint(format!("--fail-on {v} is not a level"), LEVELS))?,
            ),
            None if c.on("fail-on") => return Err(Fail::hint("--fail-on needs a level", LEVELS)),
            None => None,
        };
        Ok(Common { json: c.on("json"), skip, fail_on })
    }

    fn render(&self, report: &Report) -> (String, bool) {
        let text = if self.json { report.json() } else { report.text() };
        let failed = self.fail_on.is_some_and(|level| report.worst().is_some_and(|w| w <= level));
        (text, failed)
    }
}

fn deliver(d: &Daemon, ctx: &mut Ctx, (text, failed): (String, bool), json: bool) -> Result<String, Fail> {
    let text = if json { text } else { web::capped(d, ctx, &text, "slop", None, CHARS) };
    if failed { Err(Fail::said(text)) } else { Ok(text) }
}

fn later(
    name: &'static str,
    hint: &'static str,
    json: bool,
    work: impl FnOnce() -> Result<(String, bool), Fail> + Send + 'static,
) -> Out {
    Out::Wait(media::background(name, WAIT, hint, work, move |d, ctx, done| deliver(d, ctx, done, json)))
}

fn list_rules(word: &str) -> String {
    let word = word.to_lowercase();
    let fits = |m: &Meta| {
        word.is_empty()
            || m.id.contains(&word)
            || m.why.to_lowercase().contains(&word)
            || m.fix.to_lowercase().contains(&word)
    };
    let mut rows: Vec<(&str, Sev, &str, &str, &str)> =
        rules::TABLE.find(&word).into_iter().map(|r| (r.id, r.sev, r.why, r.fix, r.example)).collect();
    rows.extend(checks().filter(|m| fits(m)).map(|m| (m.id, m.sev, m.why, m.fix, "")));
    rows.sort_by(|a, b| a.0.cmp(b.0));
    if word.is_empty() {
        let mut out = vec![format!(
            "{} checks; wisply slop rules <area|word> lists them, --skip <id> or a .slopignore line turns one off",
            rows.len()
        )];
        for area in AREAS {
            let n = rows.iter().filter(|r| r.0.split('.').next() == Some(area)).count();
            out.push(format!("{area:<7}{n}"));
        }
        return out.join("\n");
    }
    if rows.is_empty() {
        return format!("no check matches '{word}' (wisply slop rules lists the areas)");
    }
    let one = rows.len() == 1;
    rows.iter()
        .map(|(id, sev, why, fix, example)| match (one, example.is_empty()) {
            (true, false) => format!("{id} [{}] {why} -> {fix}\n  flags for example: {example}", sev.word()),
            _ => format!("{id} [{}] {why} -> {fix}", sev.word()),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn run_text(c: &Call, common: &Common) -> Result<Out, Fail> {
    let words: Vec<&str> = c.val("text").into_iter().chain(c.pos.iter().map(String::as_str)).collect();
    let body = words.join(" ");
    if body.trim().is_empty() {
        return Err(Fail::hint("no text to check", "wisply slop --text \"your draft\" [--as mail]"));
    }
    let mask = match c.val("as") {
        Some(word) => files::mask_for(&word.to_lowercase())
            .ok_or_else(|| Fail::hint(format!("--as {word} is not known"), format!("--as one of {AS_WORDS}")))?,
        None if c.on("as") => return Err(Fail::hint("--as needs a kind", format!("--as one of {AS_WORDS}"))),
        None => rules::PROSE,
    };
    let (text, failed) = common.render(&scan::draft(&body, mask, &common.skip));
    if failed { Err(Fail::said(text)) } else { Ok(Out::Text(text)) }
}

fn run_site(d: &Daemon, c: &Call, arg: &str, common: Common) -> Result<Out, Fail> {
    let Some(site) = allow::parse(arg) else {
        return Err(Fail::hint(format!("'{arg}' is not a domain"), "wisply slop example.com"));
    };
    let (attack, perf) = (c.on("attack"), c.on("perf"));
    if attack {
        if !config::on(&config::load(&d.home), "secure") {
            return Err(Fail::hint("attack tests need secure switched on", "wisply config secure on"));
        }
        if !allow::permitted(&d.home, &site.host) {
            return Err(Fail::hint(
                format!("{} is not in your allowed sites, attack tests only run on your own", site.host),
                format!("wisply secure allow {} (only for sites that are yours)", site.host),
            ));
        }
    }
    if attack || perf {
        closed_game()?;
    }
    let home = d.home.clone();
    let json = common.json;
    let opts = live::Opts { attack, perf, skip: common.skip.clone() };
    let hint = "wisply slop <domain> (1 request per second; --attack and --perf add more)";
    Ok(later("slop-site", hint, json, move || {
        live::check(&home, &site, &opts).map(|r| common.render(&r)).map_err(Fail::new)
    }))
}

fn named_file(arg: &str) -> bool {
    !arg.contains("://") && files::classify(arg, "", 0).is_some()
}

fn is_site(ctx: &Ctx, arg: &str) -> bool {
    allow::looks_like_site(arg) && !named_file(arg) && !web::local_file(ctx, arg).exists()
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let common = Common::of(c)?;
    if c.on("text") {
        return run_text(c, &common);
    }
    let first = c.pos.first().map(String::as_str);
    if first == Some("rules") {
        let word = c.pos[1..].join(" ");
        return Ok(Out::Text(web::capped(d, ctx, &list_rules(&word), "slop-rules", None, CHARS)));
    }
    if let Some(arg) = first.filter(|a| is_site(ctx, a)) {
        return run_site(d, c, arg, common);
    }
    if c.on("attack") || c.on("perf") {
        return Err(Fail::hint("--attack and --perf work on a domain", "wisply slop example.com --perf"));
    }
    let (named, start) = match first {
        Some(p) => (true, web::local_file(ctx, p)),
        None => (false, PathBuf::from(if ctx.cwd.is_empty() { "." } else { ctx.cwd.as_str() })),
    };
    let json = common.json;
    if start.is_file() {
        let opts = scan::Opts { skip: common.skip.clone(), deps: false };
        return Ok(later("slop-file", "wisply slop <file>", json, move || {
            Ok(common.render(&scan::single(&start, &opts)))
        }));
    }
    if !start.is_dir() {
        return Err(Fail::hint(format!("no file or folder {}", start.display()), USAGE));
    }
    let root = if named { start } else { wisply_memory::root_of(&start).unwrap_or(start) };
    let opts = scan::Opts { skip: common.skip.clone(), deps: !c.on("no-deps") };
    let hint = "wisply slop --no-deps (skips the online package check)";
    Ok(later("slop", hint, json, move || {
        game::yield_to_game();
        Ok(common.render(&scan::folder(&root, &opts)))
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_check_has_one_id_a_known_area_and_short_texts() {
        let mut seen: HashSet<&str> = rules::TABLE.rules.iter().map(|r| r.id).collect();
        for m in checks() {
            assert!(seen.insert(m.id), "{} is used twice", m.id);
            assert!(m.id.split('.').next().is_some_and(|a| AREAS.contains(&a)), "{} has no known area", m.id);
            assert!(m.why.len() <= 120 && m.fix.len() <= 160, "{} texts are too long", m.id);
        }
        let listed = list_rules("");
        assert!(listed.lines().count() == AREAS.len() + 1 && listed.contains("look"), "{listed}");
        assert!(list_rules("em-dash").contains("words.em-dash"), "{}", list_rules("em-dash"));
        assert!(list_rules("zzzz-none").starts_with("no check matches"));
    }

    #[test]
    fn every_check_the_skill_names_exists() {
        let known: HashSet<&str> = rules::TABLE.rules.iter().map(|r| r.id).chain(checks().map(|m| m.id)).collect();
        let named = regex::Regex::new(&format!(r"`((?:{})\.[a-z0-9.-]+)`", AREAS.join("|"))).unwrap();
        let tells = include_str!("../../../../../skills/anti-ai-slop/references/tells.md");
        // `launch.md` is the file beside it and no check.
        let ids: Vec<&str> =
            named.captures_iter(tells).map(|c| c.get(1).unwrap().as_str()).filter(|id| !id.ends_with(".md")).collect();
        assert!(ids.len() >= 20, "{ids:?}");
        for id in ids {
            assert!(known.contains(id), "the skill names {id}, which is no check");
        }
    }

    #[test]
    fn domains_and_file_names_are_told_apart() {
        let site = |arg: &str| allow::looks_like_site(arg) && !named_file(arg);
        assert!(site("example.com") && site("https://shop.example.io") && site("https://x.com/report.pdf"));
        assert!(!site("report.pdf") && !site("deck.pptx") && !site("README.md") && !site("src/app"));
    }
}
