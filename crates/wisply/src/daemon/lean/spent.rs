//! Where the tokens of the last days went, helpers included. Shares of the API price; only sums leave the transcripts.
use std::collections::BTreeMap;

use super::model::{self, OUT, Units, WRITE_1H, WRITE_5M, long_x, read_x};
use super::scan::{Compaction, DAY, EFFORTS, FAMILIES, NO_EFFORT, OTHER, Req, Session, WINDOW_DAYS};
use super::{block, pct, short};

const BIG: u64 = 100_000;
const LIFE_5M: u64 = 300;
const LIFE_1H: u64 = 3600;
const LOST: f64 = 0.5;
const CHARS: f64 = 4.0;
const MODELS_SHOWN: usize = 6;
const SKILLS_SHOWN: usize = 4;
const TINY: f64 = 0.05;
const HIGH_WORTH: f64 = 10.0;
const WHO: [&str; 3] = ["your chats", "scripts (claude -p)", "helpers"];
const CHATS: usize = 0;
const SCRIPTS: usize = 1;
const HELPERS: usize = 2;
const KINDS: [(&str, &str); 5] = [
    ("writing the cache", "new text once, old text again when the cache was gone"),
    ("reading the cache", "the whole context, again with every request"),
    ("thinking", ""),
    ("answers and tool calls", ""),
    ("text outside the cache", ""),
];

#[derive(Default)]
struct Pile {
    units: Units,
    n: u64,
    out: u64,
    ctx: u64,
}

impl Pile {
    fn add(&mut self, r: &Req, cost: f64) {
        self.units[r.family.min(OTHER)] += cost;
        self.n += 1;
        self.out += r.out;
        self.ctx += r.ctx;
    }

    fn each(&self, sum: u64) -> String {
        short(sum / self.n.max(1))
    }
}

#[derive(Default)]
struct Spent {
    all: Pile,
    who: [Pile; 3],
    kinds: [Units; KINDS.len()],
    models: BTreeMap<(usize, usize), Pile>,
    big: Pile,
    /// Written again because the cache had run out: chats and scripts, helpers.
    late: [Pile; 2],
    again: [u64; 2],
    summaries: Pile,
    summary_tokens: u64,
    after: u64,
    skills: Units,
    skill_chars: BTreeMap<String, u64>,
}

impl Spent {
    fn of(sessions: &[Session], since: u64) -> Self {
        let mut sum = Spent::default();
        for s in sessions {
            sum.chain(if s.headless { SCRIPTS } else { CHATS }, &s.reqs, &s.compactions, since);
            for h in &s.helpers {
                sum.chain(HELPERS, &h.reqs, &h.compactions, since);
            }
        }
        sum
    }

    fn chain(&mut self, who: usize, reqs: &[Req], compactions: &[Compaction], since: u64) {
        let (mut texts, mut held, mut prev) = (compactions.iter(), None, None::<&Req>);
        for r in reqs {
            if r.compacted {
                held = texts.next();
            }
            let before = prev.replace(r);
            if r.t < since {
                continue;
            }
            self.request(who, r);
            if let Some(p) = before {
                self.pause(who, p, r);
            }
            if let Some(c) = held {
                self.carried(r, c);
            }
        }
    }

    fn request(&mut self, who: usize, r: &Req) {
        let (cost, family) = (model::cost_of(r), r.family.min(OTHER));
        self.all.add(r, cost);
        self.who[who].add(r, cost);
        self.models.entry((family, r.effort)).or_default().add(r, cost);
        if r.ctx >= BIG {
            self.big.add(r, cost);
        }
        let think = r.think.min(r.out);
        let parts = [
            r.w5 as f64 * WRITE_5M + r.w1h as f64 * WRITE_1H,
            r.read as f64 * read_x(r.family),
            think as f64 * OUT,
            (r.out - think) as f64 * OUT,
            r.inp as f64,
        ];
        for (kind, part) in self.kinds.iter_mut().zip(parts) {
            kind[family] += part * long_x(r.family, r.ctx as f64);
        }
    }

    fn pause(&mut self, who: usize, before: &Req, r: &Req) {
        let (life, price) = if r.w1h > 0 { (LIFE_1H, WRITE_1H) } else { (LIFE_5M, WRITE_5M) };
        let again = before.ctx.min(r.w5 + r.w1h);
        if r.compacted || r.t <= before.t + life || (again as f64) < LOST * before.ctx as f64 {
            return;
        }
        let at = usize::from(who == HELPERS);
        self.late[at].add(r, again as f64 * (price - read_x(r.family)) * long_x(r.family, r.ctx as f64));
        self.again[at] += again;
    }

    fn carried(&mut self, r: &Req, c: &Compaction) {
        let family = r.family.min(OTHER);
        let price = match (r.compacted, r.w1h > 0) {
            (false, _) => read_x(r.family),
            (true, true) => WRITE_1H,
            (true, false) => WRITE_5M,
        };
        let skills: u64 = c.skills.iter().map(|(_, chars)| chars).sum();
        self.skills[family] += skills as f64 / CHARS * price;
        self.summaries.units[family] += c.summary as f64 * price;
        self.after += 1;
        if r.compacted {
            self.summaries.units[family] += c.summary as f64 * OUT;
            self.summaries.n += 1;
            self.summary_tokens += c.summary;
            for (name, chars) in &c.skills {
                *self.skill_chars.entry(name.clone()).or_default() += chars;
            }
        }
    }

    fn share(&self, units: &Units) -> f64 {
        model::percent(units, &self.all.units)
    }

    fn row(&self, name: &str, units: &Units, more: &str) -> Option<String> {
        let share = self.share(units);
        (share >= TINY).then(|| format!("{:>6}  {name}{}{more}", pct(share), if more.is_empty() { "" } else { ": " }))
    }

    fn who_rows(&self) -> Vec<String> {
        let more = |p: &Pile| format!("{} requests, {} context each", short(p.n), p.each(p.ctx));
        WHO.iter().zip(&self.who).filter_map(|(name, p)| self.row(name, &p.units, &more(p))).collect()
    }

    fn model_rows(&self) -> Vec<String> {
        let mut found: Vec<_> = self.models.iter().map(|(key, p)| (self.share(&p.units), key, p)).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let name = |(family, effort): &(usize, usize)| {
            let model = FAMILIES.get(*family).copied().unwrap_or("other models");
            if *effort == NO_EFFORT { model.to_string() } else { format!("{model} {}", EFFORTS[*effort]) }
        };
        let more = |p: &Pile| format!("{} requests, {} tokens written each", short(p.n), p.each(p.out));
        found
            .into_iter()
            .take(MODELS_SHOWN)
            .filter_map(|(_, key, p)| self.row(&name(key), &p.units, &more(p)))
            .collect()
    }

    /// Opus and Sonnet solved every task of our test at medium already (the ladder in `tune`). What they do above high is
    /// worth a word only when it takes a real part of the bill.
    fn effort_hint(&self) -> Option<String> {
        let mut high = Units::default();
        for ((family, effort), p) in &self.models {
            let tested = matches!(FAMILIES.get(*family), Some(&"opus" | &"sonnet"));
            if tested && matches!(EFFORTS.get(*effort), Some(&"xhigh" | &"max")) {
                high[*family] += p.units[*family];
            }
        }
        let share = self.share(&high);
        (share >= HIGH_WORTH).then(|| {
            let share = pct(share);
            format!(
                "opus and sonnet on xhigh or max take {share} of it: medium is enough for most tasks (/effort medium)"
            )
        })
    }

    fn sum_rows(&self) -> Vec<String> {
        let late = |at: usize| format!("{} times, {} tokens each", self.late[at].n, self.late[at].each(self.again[at]));
        let n = self.summaries.n.max(1);
        let summaries =
            format!("{n} of them, {} tokens and {} requests each", short(self.summary_tokens / n), self.after / n);
        let mut skills: Vec<_> = self.skill_chars.iter().collect();
        skills.sort_by(|a, b| b.1.cmp(a.1));
        let skills: Vec<&str> = skills.iter().take(SKILLS_SHOWN).map(|(name, _)| name.as_str()).collect();
        [
            self.row("requests with over 100k context", &self.big.units, &format!("{} of them", short(self.big.n))),
            self.row("summaries after a compact", &self.summaries.units, &summaries),
            self.row("helpers back after more than 5 minutes, context written again", &self.late[1].units, &late(1)),
            self.row("chats back after more than an hour, context written again", &self.late[0].units, &late(0)),
            self.row("skill texts sent again after a compact", &self.skills, &skills.join(", ")),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// The days to look back: a number up to the days the scan keeps.
pub fn days(word: Option<&String>) -> Option<u64> {
    word.map_or(Some(WINDOW_DAYS), |w| w.parse().ok().filter(|d| (1..=WINDOW_DAYS).contains(d)))
}

pub fn lines(sessions: &[Session], days: u64, now: u64, whole: &str) -> Vec<String> {
    let sum = Spent::of(sessions, now.saturating_sub(days * DAY));
    if sum.all.n == 0 {
        return vec![format!("lean spent: no Claude Code request in the last {days} days")];
    }
    let mut out = vec![format!(
        "Claude Code, last {days} days: {} requests, helpers included, about ${:.0} at API prices (on a plan the shares count)",
        short(sum.all.n),
        model::usd(&sum.all.units)
    )];
    let kinds: Vec<_> = KINDS.iter().zip(&sum.kinds).filter_map(|((k, why), units)| sum.row(k, units, why)).collect();
    block(&mut out, "who", &sum.who_rows(), None);
    block(&mut out, "what for", &kinds, None);
    block(&mut out, "model and effort", &sum.model_rows(), sum.effort_hint());
    block(&mut out, "where it adds up (parts of the above)", &sum.sum_rows(), None);
    out.extend(whole.trim_end().lines().map(String::from));
    out.push(String::new());
    out.push("what you can turn down: wisply lean".to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::super::scan::Helper;
    use super::*;

    const NOW: u64 = 100 * DAY;

    fn req(t: u64, ctx: u64, read: u64, w5: u64) -> Req {
        Req { t, ctx, read, w5, out: 100, think: 60, family: 0, effort: 4, ..Req::default() }
    }

    fn session() -> Session {
        let start = NOW - DAY;
        let chat = Req { w1h: 1_000, ..req(start, 11_000, 10_000, 0) };
        let helper = Helper {
            reqs: vec![
                req(start, 50_000, 0, 50_000),
                req(start + 200, 51_000, 50_000, 1_000),
                req(start + 900, 52_000, 0, 52_000),
                Req { compacted: true, ..req(start + 950, 20_000, 0, 20_000) },
                req(start + 990, 21_000, 20_000, 1_000),
            ],
            compactions: vec![Compaction {
                summary: 8_000,
                skills: vec![("git-flow".to_string(), 4_000)],
                ..Compaction::default()
            }],
        };
        Session { reqs: vec![chat], helpers: vec![helper], ..Session::default() }
    }

    #[test]
    fn helpers_pauses_and_summaries_are_counted() {
        let sum = Spent::of(&[session()], NOW - 2 * DAY);
        assert_eq!((sum.all.n, sum.who[CHATS].n, sum.who[HELPERS].n), (6, 1, 5));
        assert_eq!((sum.late[1].n, sum.again[1], sum.late[0].n), (1, 51_000, 0));
        assert!((sum.late[1].units[0] - 51_000.0 * (WRITE_5M - read_x(0))).abs() < 1e-6);
        let summary = 8_000.0 * (OUT + WRITE_5M + read_x(0));
        assert!((sum.summaries.units[0] - summary).abs() < 1e-6);
        assert_eq!((sum.summaries.n, sum.after), (1, 2));
        assert!((sum.skills[0] - 1_000.0 * (WRITE_5M + read_x(0))).abs() < 1e-6);
        let parts: f64 = sum.kinds.iter().map(|k| k[0]).sum();
        assert!((parts - sum.all.units[0]).abs() < 1e-6);
    }

    #[test]
    fn the_report_names_the_parts_and_leaves_out_older_days() {
        let text = lines(&[session()], 14, NOW, "\nnot cut by Wisply: 3k\n").join("\n");
        for want in ["6 requests", "helpers: 5 requests", "opus max", "1 of them, 8.0k tokens and 2 requests each"] {
            assert!(text.contains(want), "{want} is missing in {text}");
        }
        assert!(text.contains("git-flow") && text.contains("not cut by Wisply: 3k") && !text.contains("scripts"));
        assert_eq!(lines(&[session()], 14, NOW + 20 * DAY, "").len(), 1);
    }

    #[test]
    fn a_high_effort_is_named_only_for_models_that_do_not_need_it() {
        let hint = |family: usize, effort: usize| {
            let reqs = vec![Req { family, effort, ..req(NOW - DAY, 11_000, 10_000, 0) }];
            Spent::of(&[Session { reqs, ..Session::default() }], NOW - 2 * DAY).effort_hint()
        };
        for (family, effort) in [(0, 3), (0, 4), (1, 3)] {
            assert!(hint(family, effort).is_some_and(|h| h.contains("/effort medium")), "{family} {effort}");
        }
        for (family, effort) in [(0, 2), (1, 1), (2, 4), (3, 4), (0, NO_EFFORT)] {
            assert_eq!(hint(family, effort), None, "{family} {effort}");
        }
    }

    #[test]
    fn only_days_the_scan_keeps() {
        let ask = |w: &str| days(Some(&w.to_string()));
        assert_eq!((days(None), ask("3"), ask("14")), (Some(14), Some(3), Some(14)));
        assert_eq!((ask("0"), ask("15"), ask("week")), (None, None, None));
    }
}
