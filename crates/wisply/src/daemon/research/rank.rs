use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use wisply_core::local_now;
use wisply_memory::stop_word;

use super::engines::host_of;
use super::pages::{PACKAGES, Page};
use super::question::{Question, Word, flat, re};

pub const FITS: f64 = 0.6;
const NEAR: f64 = 0.35;
const TEXT_SHARE: f64 = 0.3;
const IN_HEAD: f64 = 0.6;
const IN_TITLE: f64 = 0.35;
const KNOWN_HEAD: f64 = 0.9;
const KNOWN_TITLE: f64 = 0.85;
const WIDE: usize = 420;
const CODE_CHARS: usize = 420;
const CODE_LINES: usize = 10;
const CODE_HITS: u32 = 2;
const SAME: f64 = 0.7;
const PER_DOMAIN: usize = 2;
const SECOND: f64 = 0.72;
const MASK: usize = 64;
const OFF_TOPIC: f64 = 0.65;
const UNNAMED: f64 = 0.88;
const SETUP_COST: f64 = 0.45;
const SETUP_WORDS: &[&str] = &["import", "imports", "include", "require", "use", "module"];
const OTHER_YEAR: f64 = 0.75;
const JUNK_COST: f64 = 0.35;
const ASKING_COST: f64 = 0.2;
const SHORT: usize = 140;
const FIX_GAIN: f64 = 0.15;
const FIX_HEAD: f64 = 0.1;
const ACT_FAR: f64 = 0.2;
const ECHO_COST: f64 = 0.3;
const ECHO: f64 = 0.7;
const ACT_GAIN: f64 = 0.3;
const OUTPUT_COST: f64 = 0.2;
const LABELS: f64 = 0.7;
const LEAD_GAIN: f64 = 0.3;
const BARE_COST: f64 = 0.3;
const BARE: usize = 24;

static JUNK: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\bcookies?\b|privacy policy|datenschutz|impressum|newsletter|subscribe|sign (?:in|up)|log ?in|anmelden|share this|all rights reserved|skip to|table of contents|on this page|edit this page|was this (?:page )?helpful|enable javascript|advertisement|anzeige|leave a (?:comment|reply)|min read|copy link|report abuse|you must be|reload to refresh|from wikipedia, the free|aus wikipedia, der freien|\bedit links\b|\bretrieved (?:on )?(?:\d|[a-z]+ \d)|\babgerufen am\b|\barchived from\b|\bopened on [a-z]+ \d|\bnew issue\b|companion repo",
    )
});
static ASKING: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\bi want to\b|\bi(?:'|’| a)m trying\b|\bi have (?:an?|the|this)\b|\bmy (?:question|problem|issue)\b|\bhow (?:do|can|should) i\b|\bany (?:help|ideas?)\b|\bthanks in advance\b|\bi was wondering\b|\bi don(?:'|’)t (?:know|understand)\b|\bich (?:möchte|versuche|habe ein)\b",
    )
});
static DEFINES: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(?:is|are|ist|sind|means|bezeichnet)\s+(?:an?|the|eine?|einer|der|die|das|ein)\b"));
static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"!\[[^\]]*\]\([^)\s]*(?:\s[^)]*)?\)|\[img:[^\]]*\]|\[\d{1,3}\]|\[edit\]|\[(?:Bearbeiten)[^\]]*\]|\[\s*[§↑¶#]?\s*\]|[§¶]\s?",
    )
});
static SETUP: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:\s*(?:(?:pub )?use\s[^;]*(?:;|$)|(?:import|from|using|package|#include)\b[^\n]*|(?:const|let|var)\s[^=\n]*=\s*require\([^\n]*))+\s*$",
    )
});
static FIXES: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(?:fix(?:e[sd]|ing)?|solution|solve[sd]?|resolve[sd]?|because|caused by|reason|happens (?:when|if)|you (?:need|have) to|you (?:should|must|can)|instead|make sure|try|add|change|replace|initiali[sz]e|upgrade|reinstall|lösung|behoben|ursache|weil|stattdessen)\b",
    )
});
static MACHINE: LazyLock<Regex> = LazyLock::new(|| re(r#""@(?:context|type|id)"|\[?\]\]\(/"#));
static OUTPUT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?m)^\s*(?:error(?:\[\w+\])?: |fatal: |npm (?:ERR!|error) |Traceback \(|(?:Uncaught )?[A-Z]\w*(?:Error|Exception)\b(?: \[\w+\])?: |\s+at \S+ ?\()",
    )
});
static COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?m)^\s*(?:[$>%] ?)?(?:sudo )?(?:npm|npx|yarn|pnpm|bun|node|pip3?|pipx?|uv|conda|python3?|py|git|cargo|rustup|go|mvn|gradle|java|apt(?:-get)?|dnf|brew|choco|winget|docker|kubectl|kill|pkill|lsof|netstat|taskkill|systemctl|chmod|chown|export|set|setx) [\w./$<-]",
    )
});
static PROMISE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(?:this|the following|our) (?:article|tutorial|guide|post|page|section)\b|\bin this (?:article|tutorial|guide|post|section)\b|\b(?:we|you)(?:'ll|’ll| will) (?:look|cover|explore|learn|see|discuss|walk)\b|\bdieser (?:artikel|beitrag)\b",
    )
});
static DO: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(?:^|[.:,;] |\b(?:to|you can|you should|must|and|or|then|by|is to|either) )(?:re)?(?:install|run|add|use|set|change|replace|remove|delete|pass|upgrade|update|open|switch|move|call|wrap|declare|specify|start|stop|kill|enable|disable|return|convert|installing|running|adding|using|setting|changing|passing|calling|installiere|nutze|setze|füge)\b",
    )
});
static HEALS: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\b(?:fix(?:e[sd]|ing)?|solutions?|solv(?:e|ing)|resolv(?:e|ing)|workarounds?|lösung(?:en)?|beheben)\b")
});
static LINK: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"!?\[([^\[\]]*)\]\((?:https?://|mailto:|#|\.{0,2}/|[\w./-]+\.(?:md|html?)\b)[^()\s]*(?:\([^()\s]*\)[^()\s]*)*(?:\s+"[^"]*")?\)"#,
    )
});
static BOLD: LazyLock<Regex> = LazyLock::new(|| re(r"\*\*([^*\s](?:[^*]*[^*\s])?)\*\*"));
static SHORT_FORM: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(?:^|[\s(])(?:e\.g|i\.e|etc|vs|no|nr|dr|mr|mrs|st|fig|approx|ca|bzw|z\.\s?b|d\.\s?h|u\.\s?a|abs|art|inc|ltd|\d{1,3}|[a-z])\.$",
    )
});
static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"\d"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Text,
    Item,
    Row,
    Code,
}

struct Unit {
    section: usize,
    kind: Kind,
    text: String,
    size: usize,
    weak: f64,
    mask: u64,
    years: bool,
    fix: bool,
    act: bool,
}

struct Terms<'a> {
    words: Vec<&'a Word>,
    wordings: Vec<Range<usize>>,
    years: Vec<&'a Word>,
    setup: bool,
    trouble: bool,
}

struct Doc {
    title: u64,
    heads: Vec<u64>,
    fixes: Vec<bool>,
    units: Vec<Unit>,
    topic: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Window {
    from: usize,
    to: usize,
    score: f64,
    cover: f64,
}

pub struct Judged {
    pub page: usize,
    pub score: f64,
    pub cover: f64,
}

pub struct Ranking<'a> {
    q: &'a Question,
    terms: Terms<'a>,
    docs: Vec<Doc>,
    weights: Vec<f64>,
    pub order: Vec<Judged>,
}

impl<'a> Terms<'a> {
    fn new(q: &'a Question) -> Terms<'a> {
        let mut out =
            Terms { words: Vec::new(), wordings: Vec::new(), years: Vec::new(), setup: false, trouble: q.trouble };
        for w in &q.wordings {
            let from = out.words.len();
            out.words.extend(w.words.iter().take(MASK - from));
            out.wordings.push(from..out.words.len());
            out.years.extend(&w.years);
        }
        out.wordings.retain(|r| !r.is_empty());
        out.setup = q.wordings.iter().any(|w| flat(&w.text).split(' ').any(|w| SETUP_WORDS.contains(&w)));
        out
    }

    fn mask(&self, hay: &str) -> u64 {
        self.words.iter().enumerate().filter(|(_, w)| w.is_in(hay)).fold(0, |m, (i, _)| m | 1 << i)
    }

    fn says(&self, what: &Regex, text: &str) -> bool {
        what.find_iter(text).any(|m| self.mask(&flat(m.as_str())) == 0)
    }

    fn share(&self, weights: &[f64], topic: &[f64], worth: impl Fn(usize) -> f64) -> f64 {
        let one = |(n, r): (usize, &Range<usize>)| {
            let all: f64 = weights[r.clone()].iter().sum();
            let held: f64 = r.clone().map(|i| weights[i] * worth(i)).sum();
            if all > 0.0 { topic.get(n).unwrap_or(&1.0) * held / all } else { 0.0 }
        };
        self.wordings.iter().enumerate().map(one).fold(0.0, f64::max)
    }

    fn topic(&self, seen: u64, dated: bool, package: bool) -> Vec<f64> {
        let year = if self.years.is_empty() || dated { 1.0 } else { OTHER_YEAR };
        let count = |w: &Word| w.text.bytes().all(|b| b.is_ascii_digit());
        let known = |r: &Range<usize>| {
            let gone = || r.clone().filter(|i| seen & (1 << i) == 0).map(|i| &self.words[i]);
            match () {
                _ if package || !gone().any(|w| w.subject) => 1.0,
                _ if gone().all(|w| w.subject || count(w)) => UNNAMED,
                _ => OFF_TOPIC,
            }
        };
        self.wordings.iter().map(|r| year * known(r)).collect()
    }

    fn plain(&self) -> Vec<f64> {
        self.words.iter().map(|w| w.weight).collect()
    }
}

fn labels(text: &str) -> bool {
    if text.ends_with(['.', '!', ':', ';', ')', '…', '`']) && !text.ends_with("(%)") {
        return false;
    }
    let words = || text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric));
    let big = words().filter(|w| w.trim_start_matches('(').starts_with(|c: char| c.is_uppercase() || c.is_numeric()));
    big.count() as f64 >= LABELS * words().count() as f64
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0;
    let marks: Vec<(usize, char)> = text.char_indices().collect();
    for (n, (i, c)) in marks.iter().enumerate() {
        if !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let end = i + c.len_utf8();
        let mut rest = marks[n + 1..].iter().map(|(_, c)| *c);
        let closes = rest.next().is_none_or(char::is_whitespace)
            && rest.next().is_none_or(|c| c.is_uppercase() || c.is_ascii_digit() || matches!(c, '"' | '`' | '„' | '('));
        if closes && !(*c == '.' && SHORT_FORM.is_match(&text[from..end])) {
            out.push(text[from..end].trim().to_string());
            from = end;
        }
    }
    out.push(text[from..].trim().to_string());
    out.retain(|s| !s.is_empty());
    out
}

fn code_parts(lines: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let whole: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
    let mut size = 0;
    for line in lines {
        let n = line.chars().count() + 1;
        let full = size + n > CODE_CHARS || cur.len() >= CODE_LINES;
        if !cur.is_empty() && (full || (whole > CODE_CHARS && line.trim().is_empty())) {
            out.push(cur.join("\n"));
            cur.clear();
            size = 0;
        }
        if !(cur.is_empty() && line.trim().is_empty()) {
            cur.push(line);
            size += n;
        }
    }
    out.push(cur.join("\n"));
    out.retain(|c| !c.trim().is_empty());
    out
}

impl Doc {
    fn new(page: &Page, terms: &Terms) -> Doc {
        let title = terms.mask(&flat(&page.title));
        let mut doc = Doc { title, heads: vec![0], fixes: vec![false], units: Vec::new(), topic: Vec::new() };
        let mut para = String::new();
        let mut code: Option<Vec<&str>> = None;
        for line in page.text.lines() {
            if line.trim_start().starts_with("```") {
                doc.close(&mut para, terms);
                match code.take() {
                    Some(lines) => code_parts(&lines).into_iter().for_each(|c| doc.push(Kind::Code, c, terms)),
                    None => code = Some(Vec::new()),
                }
                continue;
            }
            if let Some(lines) = code.as_mut() {
                lines.push(line.trim_end());
                continue;
            }
            let t = PICTURE.replace_all(line.trim(), "");
            let t = LINK.replace_all(&t, "$1");
            let t = BOLD.replace_all(&t, "$1");
            let t = t.trim();
            if t.starts_with(['{', '[']) && t.contains("\"@") {
                continue;
            }
            let rest = t.trim_start_matches('#');
            if (1..=6).contains(&(t.len() - rest.len())) && rest.starts_with(' ') {
                doc.close(&mut para, terms);
                doc.heads.push(terms.mask(&flat(rest)));
                doc.fixes.push(t.starts_with("##") && terms.says(&HEALS, rest));
                continue;
            }
            let item = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "));
            if t.is_empty() || item.is_some() {
                doc.close(&mut para, terms);
            }
            if let Some(item) = item {
                doc.push(Kind::Item, item.to_string(), terms);
            } else if t.contains(" | ") {
                doc.close(&mut para, terms);
                doc.push(Kind::Row, t.to_string(), terms);
            } else if !t.is_empty() {
                para.push(' ');
                para.push_str(t);
            }
        }
        if let Some(lines) = code {
            code_parts(&lines).into_iter().for_each(|c| doc.push(Kind::Code, c, terms));
        }
        doc.close(&mut para, terms);
        let place = flat(&format!("{} {} {}", page.title, page.url, page.date.as_deref().unwrap_or("")));
        let seen =
            doc.units.iter().map(|u| u.mask).chain(doc.heads.iter().copied()).fold(terms.mask(&place), |a, b| a | b);
        let dated = doc.units.iter().any(|u| u.years) || terms.years.iter().any(|y| y.is_in(&place));
        doc.topic = terms.topic(seen, dated, page.package.is_some());
        doc
    }

    fn close(&mut self, para: &mut String, terms: &Terms) {
        for s in sentences(para) {
            self.push(Kind::Text, s, terms);
        }
        para.clear();
    }

    fn push(&mut self, kind: Kind, text: String, terms: &Terms) {
        let text = if kind == Kind::Code {
            text
        } else {
            let text = text.replace("\\_", "_");
            let mut words: Vec<&str> = text.split_whitespace().collect();
            words.dedup_by(|a, b| a == b && a.len() > 3);
            words.join(" ")
        };
        let words = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
        let size = text.chars().count();
        let hay = flat(&text);
        let mask = terms.mask(&hay);
        if words == 0
            || (MACHINE.is_match(&text) && terms.mask(" schema json ld jsonld ") == 0)
            || (kind != Kind::Code && size < 200 && mask == 0 && (words < 3 || JUNK.is_match(&text)))
        {
            return;
        }
        let echo =
            terms.trouble && terms.share(&terms.plain(), &[], |i| f64::from(u8::from(mask & (1 << i) != 0))) >= ECHO;
        let weak = match kind {
            Kind::Code if !terms.setup && SETUP.is_match(&text) => SETUP_COST,
            Kind::Code if echo || (terms.trouble && OUTPUT.is_match(&text)) => OUTPUT_COST,
            Kind::Code => 0.0,
            _ if words < 5 || (size < 240 && JUNK.is_match(&text)) => JUNK_COST,
            Kind::Text if labels(&text) => JUNK_COST,
            _ if ASKING.is_match(&text) || (terms.trouble && PROMISE.is_match(&text)) => ASKING_COST,
            _ => 0.0,
        };
        let years = terms.years.iter().any(|y| y.is_in(&hay));
        let fix = kind != Kind::Code && terms.says(&FIXES, &text);
        let healing = self.fixes.last() == Some(&true);
        let act = weak == 0.0
            && !echo
            && match kind {
                Kind::Code => healing || COMMAND.is_match(&text),
                _ => text.contains('`') && (healing || terms.says(&DO, &text)),
            };
        self.units.push(Unit { section: self.heads.len() - 1, kind, text, size, weak, mask, years, fix, act });
    }

    fn best(&self, q: &Question, terms: &Terms, weights: &[f64], limit: usize, n: usize) -> Vec<Window> {
        let plain = terms.plain();
        let (in_head, in_title) = if q.phrase.is_some() { (KNOWN_HEAD, KNOWN_TITLE) } else { (IN_HEAD, IN_TITLE) };
        let count = self.units.len().max(1) as f64;
        let defines = |u: &Unit| q.define && u.mask != 0 && DEFINES.is_match(&u.text);
        let lead = self.units.iter().position(defines);
        let mut all: Vec<Window> = Vec::new();
        for from in 0..self.units.len() {
            let (mut mask, mut size, mut weak) = (0, 0, 0.0);
            let (mut code, mut digits, mut years, mut fix, mut act) = (false, false, false, false, false);
            let first = &self.units[from];
            let head = self.heads[first.section];
            let mut top: Option<Window> = None;
            for (to, u) in self.units.iter().enumerate().skip(from) {
                if u.section != first.section || (to > from && size + u.size > limit) {
                    break;
                }
                mask |= u.mask;
                size += u.size + 1;
                weak += u.weak;
                code |= match u.kind {
                    Kind::Code => u.weak == 0.0 && (q.technical || u.mask.count_ones() >= CODE_HITS),
                    _ => q.technical && u.mask != 0 && u.text.contains('`'),
                };
                digits |= u.mask != 0 && NUMBER.is_match(&u.text);
                years |= u.years;
                fix |= u.fix;
                act |= u.act;
                let has = |m: u64, i: usize| m & (1 << i) != 0;
                let text = terms.share(&plain, &[], |i| f64::from(u8::from(has(mask, i))));
                if mask == 0 && head == 0 && !(q.trouble && act) {
                    continue;
                }
                let cover = terms.share(&plain, &self.topic, |i| f64::from(u8::from(has(mask | head | self.title, i))));
                let mut score = terms.share(weights, &self.topic, |i| {
                    if has(mask, i) {
                        1.0
                    } else if has(head, i) {
                        in_head
                    } else if has(self.title, i) {
                        in_title
                    } else {
                        0.0
                    }
                });
                let units = (to - from + 1) as f64;
                score -= weak / units + 0.05 * size as f64 / WIDE as f64;
                score += match lead {
                    Some(n) if n == from => LEAD_GAIN,
                    Some(_) if defines(first) => 0.12,
                    _ => 0.0,
                };
                score += 0.05 * (1.0 - from as f64 / count);
                score += if years { 0.15 } else { 0.0 };
                score += if code { 0.1 } else { 0.0 };
                score -= if q.phrase.is_some() && !act && text >= ECHO { ECHO_COST } else { 0.0 };
                score += if q.trouble && act { ACT_GAIN } else { 0.0 };
                score += if q.trouble && fix { FIX_GAIN } else { 0.0 };
                score += if q.trouble && self.fixes[first.section] { FIX_HEAD } else { 0.0 };
                score -=
                    if q.phrase.as_ref().is_some_and(|p| size <= p.chars().count() + BARE) { BARE_COST } else { 0.0 };
                score += if q.amount && digits { 0.12 } else { 0.0 };
                score += if from == 0 || self.units[from - 1].section != first.section { 0.04 } else { 0.0 };
                score -= if first.text.ends_with('?') || u.text.ends_with(['?', ':']) { 0.1 } else { 0.0 };
                score -= if text >= TEXT_SHARE {
                    0.0
                } else if q.trouble && act {
                    ACT_FAR
                } else {
                    0.25
                };
                if top.is_none_or(|t| score > t.score) {
                    top = Some(Window { from, to, score, cover });
                }
            }
            all.extend(top);
        }
        all.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.from.cmp(&b.from)));
        let mut out: Vec<Window> = Vec::new();
        for w in all {
            let fresh = out.iter().all(|o| w.to < o.from || w.from > o.to);
            if fresh && out.first().is_none_or(|b| w.score >= b.score * SECOND) {
                out.push(w);
            }
            if out.len() >= n {
                break;
            }
        }
        for i in 0..out.len() {
            let next = out.iter().map(|o| o.from).filter(|from| *from > out[i].from).min().unwrap_or(self.units.len());
            out[i].to = self.longer(out[i], next, limit, !q.define);
        }
        out
    }

    fn longer(&self, w: Window, next: usize, limit: usize, shown: bool) -> usize {
        let mut size: usize = self.units[w.from..=w.to].iter().map(|u| u.size + 1).sum();
        let mut to = w.to;
        while size < SHORT && to + 1 < next {
            let (last, u) = (&self.units[to], &self.units[to + 1]);
            if u.section != last.section || u.kind != last.kind || u.weak > 0.0 || size + u.size > limit {
                break;
            }
            size += u.size + 1;
            to += 1;
        }
        let bare = shown && self.units[w.from..=to].iter().all(|u| u.kind != Kind::Code);
        let shows = to + 1 < next && (bare || self.units[to].text.ends_with([':', ',']));
        let code = shows.then(|| &self.units[to + 1]).filter(|u| u.kind == Kind::Code && u.weak == 0.0);
        to + usize::from(code.is_some_and(|u| u.section == self.units[to].section && size + u.size <= limit))
    }

    fn text(&self, w: Window, terms: &Terms, limit: usize) -> String {
        let mut out = String::new();
        let mut before = Kind::Text;
        for u in &self.units[w.from..=w.to] {
            if !out.is_empty() {
                out.push(if u.kind == Kind::Text && before == Kind::Text { ' ' } else { '\n' });
            }
            match u.kind {
                Kind::Item => out.push_str(&format!("- {}", focus(&u.text, terms, limit))),
                Kind::Code => out.push_str(&dedent(&u.text)),
                _ => out.push_str(&focus(&u.text, terms, limit)),
            }
            before = u.kind;
        }
        out
    }
}

fn dedent(code: &str) -> String {
    let indent = |l: &&str| l.len() - l.trim_start().len();
    let least = code.lines().filter(|l| !l.trim().is_empty()).map(|l| indent(&l)).min().unwrap_or(0);
    code.lines().map(|l| l.get(least..).unwrap_or("")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

fn focus(text: &str, terms: &Terms, n: usize) -> String {
    if text.chars().count() <= n {
        return text.to_string();
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let hits: Vec<u32> = tokens.iter().map(|t| terms.mask(&flat(t)).count_ones()).collect();
    let size: Vec<usize> = tokens.iter().map(|t| t.chars().count() + 1).collect();
    let room = n.saturating_sub(4);
    let (mut from, mut to, mut best, mut start, mut width, mut score) = (0, 0, 0, 0, 0, 0);
    for end in 0..tokens.len() {
        width += size[end];
        score += hits[end];
        while width > room + 1 && start < end {
            width -= size[start];
            score -= hits[start];
            start += 1;
        }
        if score > best || (score == best && start == from) {
            (best, from, to) = (score, start, end);
        }
    }
    let cut = tokens[from..=to].join(" ");
    let cut: String = cut.chars().take(room).collect();
    format!("{}{cut}{}", if from > 0 { "… " } else { "" }, if to + 1 < tokens.len() { " …" } else { "" })
}

pub fn fits(page: &Page, q: &Question) -> bool {
    let terms = Terms::new(q);
    let doc = Doc::new(page, &terms);
    doc.best(q, &terms, &terms.plain(), WIDE, 1).first().is_some_and(|w| w.cover >= FITS)
}

fn freshness(date: Option<&str>, year: i32) -> f64 {
    match date.and_then(|d| d.get(..4)).and_then(|y| y.parse::<i32>().ok()).map(|y| year - y) {
        Some(..=0) => 1.0,
        Some(1) => 0.92,
        Some(2) => 0.82,
        Some(_) => 0.65,
        None => 0.88,
    }
}

fn alike(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    let both = a.intersection(b).count() as f64;
    both / a.len().min(b.len()).max(1) as f64 >= SAME
}

impl<'a> Ranking<'a> {
    pub fn new(q: &'a Question, pages: &[Page], prior: impl Fn(&str) -> f64) -> Ranking<'a> {
        let terms = Terms::new(q);
        let docs: Vec<Doc> = pages.iter().map(|p| Doc::new(p, &terms)).collect();
        let total = docs.iter().map(|d| d.units.len()).sum::<usize>() as f64;
        let rare: Vec<f64> = (0..terms.words.len())
            .map(|i| {
                let n = docs.iter().flat_map(|d| &d.units).filter(|u| u.mask & (1 << i) != 0).count() as f64;
                (1.0 + (total - n + 0.5) / (n + 0.5)).ln()
            })
            .collect();
        let most = rare.iter().copied().fold(0.001, f64::max);
        let weights: Vec<f64> =
            terms.words.iter().zip(&rare).map(|(w, r)| w.weight * (0.45 + 0.55 * r / most)).collect();
        let top = pages.iter().map(|p| p.score).fold(0.001, f64::max);
        let year = local_now()[..4].parse().unwrap_or(2026);
        let mut found: Vec<(Judged, HashSet<String>)> = Vec::new();
        for (page, doc) in docs.iter().enumerate() {
            let Some(w) = doc.best(q, &terms, &weights, WIDE, 1).first().copied() else { continue };
            let p = &pages[page];
            let age = if q.fresh { freshness(p.date.as_deref(), year) } else { 1.0 };
            let seen = if p.snippet { 0.85 } else { 1.0 };
            let wanted = if q.package && p.package.is_some() { 0.3 } else { 0.0 };
            let trust = 0.75 + 0.25 * p.score / top + 0.15 * prior(&host_of(&p.url)) + wanted;
            let words = flat(&doc.text(w, &terms, WIDE)).split_whitespace().map(str::to_string).collect();
            found.push((Judged { page, score: w.score.max(0.0) * trust * age * seen, cover: w.cover }, words));
        }
        found.retain(|(j, _)| j.cover >= NEAR && j.score > 0.0);
        found.sort_by(|a, b| {
            let good = |j: &Judged| j.cover >= FITS;
            good(&b.0).cmp(&good(&a.0)).then(b.0.score.total_cmp(&a.0.score)).then(a.0.page.cmp(&b.0.page))
        });
        let mut order: Vec<Judged> = Vec::new();
        let mut kept: Vec<HashSet<String>> = Vec::new();
        let mut per: HashMap<String, usize> = HashMap::new();
        for (j, words) in found {
            let package = pages[j.page].package.is_some();
            let n = per.entry(host_of(&pages[j.page].url)).or_default();
            let most = if package && q.package { PACKAGES } else { PER_DOMAIN };
            if *n >= most || (!package && kept.iter().any(|k| alike(k, &words))) {
                continue;
            }
            *n += 1;
            order.push(j);
            kept.push(words);
        }
        Ranking { q, terms, docs, weights, order }
    }

    pub fn good(&self) -> usize {
        self.order.iter().filter(|j| j.cover >= FITS).count()
    }

    pub fn quotes(&self, page: usize, limit: usize, n: usize) -> Vec<String> {
        let doc = &self.docs[page];
        let mut best = doc.best(self.q, &self.terms, &self.weights, limit, n);
        best.sort_by_key(|w| w.from);
        best.into_iter().map(|w| doc.text(w, &self.terms, limit)).collect()
    }

    pub fn expand(&self, n: usize) -> Vec<String> {
        let mut pages: HashMap<String, usize> = HashMap::new();
        for j in self.order.iter().take(5) {
            let text = self.quotes(j.page, WIDE, 2).join(" ");
            for w in flat(&text).split_whitespace().map(str::to_string).collect::<HashSet<_>>() {
                *pages.entry(w).or_default() += 1;
            }
        }
        let units: Vec<String> = self.docs.iter().flat_map(|d| &d.units).map(|u| flat(&u.text)).collect();
        let mut out: Vec<(f64, String)> = pages
            .into_iter()
            .filter(|(w, by)| {
                *by >= 2
                    && w.chars().count() >= 4
                    && !stop_word(w)
                    && !w.chars().all(|c| c.is_ascii_digit())
                    && !self.terms.words.iter().any(|t| t.has_form(w))
            })
            .map(|(w, by)| {
                let held = units.iter().filter(|u| u.contains(&format!(" {w} "))).count().max(1);
                (by as f64 * (units.len() as f64 / held as f64).ln(), w)
            })
            .collect();
        out.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        out.into_iter().take(n).map(|(_, w)| w).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn question(text: &str) -> Question {
        Question::new(&[text.to_string()], None, None, None)
    }

    fn page(url: &str, title: &str, text: &str) -> Page {
        Page { url: url.into(), title: title.into(), text: text.into(), score: 0.02, ..Page::default() }
    }

    #[test]
    fn sentences_end_where_they_end() {
        assert_eq!(
            sentences("Use e.g. ureq 3.1. It is small! Is it? Yes, v1.2 works."),
            ["Use e.g. ureq 3.1.", "It is small!", "Is it?", "Yes, v1.2 works."]
        );
        assert_eq!(sentences("Ab 1. Januar 2027 gilt z. B. der Lohn."), ["Ab 1. Januar 2027 gilt z. B. der Lohn."]);
    }

    #[test]
    fn a_definition_opens_and_code_follows_its_sentence() {
        let text = "[![Build](https://img.dev/b.svg)](https://ci.dev/b) In computing, a Bloom filter is a space-efficient \
            probabilistic data structure.\n\n## Use\n\nBloom filters are a way of representing a set. A Bloom filter \
            is a set of bits.";
        let q = question("what is a bloom filter");
        let pages = [page("https://a.dev/bloom", "Bloom filter", text)];
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 400, 1);
        assert_eq!(quotes, ["In computing, a Bloom filter is a space-efficient probabilistic data structure."]);

        let text = "To cut a video without reencoding, copy both streams of the file with ffmpeg and set the times,\n\n\
            ```\nffmpeg -ss 5 -to 15 -i in.mp4 -c copy out.mp4\n```\n";
        let q = question("ffmpeg cut video without reencoding");
        let pages = [page("https://a.dev/cut", "Cut a video", text)];
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 400, 1);
        assert!(quotes[0].contains("-c copy out.mp4"), "{quotes:?}");
    }

    #[test]
    fn code_that_only_imports_loses_to_code_that_does_it() {
        assert!(SETUP.is_match("use axum::{\n    extract::{Json, Path},\n    Router,\n};\nuse serde_json::Value;"));
        assert!(SETUP.is_match("use axum::{\n    extract::{Json, Path},"));
        assert!(SETUP.is_match("import os\nfrom pathlib import Path"));
        assert!(!SETUP.is_match("import os\nprint(os.name)"));
        assert!(!SETUP.is_match("use axum::Json;\nasync fn add(Json(user): Json<User>) {}"));
        let text = "```\nuse axum::{\n    extract::{Json, Path},\n    body::Body,\n};\n```\n\n## Handler\n\n\
            ```\nasync fn add(Json(user): Json<User>) {\n    save(user, body).await;\n}\n```\n";
        let q = question("rust axum extract json body");
        let pages = [page("https://docs.rs/axum", "axum - Rust", text)];
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 200, 1);
        assert!(quotes[0].contains("Json(user)"), "{quotes:?}");
        let q = question("which axum import has the json body");
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 200, 1);
        assert!(quotes[0].contains("extract::{Json, Path}"), "{quotes:?}");
    }

    #[test]
    fn a_page_of_another_language_comes_after_one_that_names_it() {
        let q = question("ureq timeout per request rust");
        let text = "Set a timeout per request with ureq.";
        let other = page("https://a.dev/1", "Scraper", text);
        let named = page("https://b.dev/2", "ureq - Rust", "In ureq a timeout per request is set on the agent.");
        assert_eq!(Ranking::new(&q, &[other, named], |_| 0.0).order[0].page, 1);
    }

    #[test]
    fn a_fix_wins_over_the_bare_error() {
        let text = "## The error\n\nTypeError: Cannot read properties of undefined (reading 'map')\n\n## Why\n\n\
            Cannot read properties of undefined (reading 'map') happens when the list is still undefined on the first \
            render. Start the state with an empty array.";
        let q = question("TypeError: Cannot read properties of undefined (reading 'map')");
        let pages = [page("https://a.dev/map", "Cannot read properties of undefined", text)];
        let ranking = Ranking::new(&q, &pages, |_| 0.0);
        let quotes = ranking.quotes(0, 400, 1);
        assert!(quotes[0].contains("Start the state with an empty array."), "{quotes:?}");
    }

    #[test]
    fn names_with_stars_and_underscores_stay_whole() {
        let text =
            "**Python init:** the `__init__` method takes `**kwargs` and **every keyword** you pass to the class.";
        let q = question("python __init__ kwargs");
        let pages = [page("https://a.dev/init", "Python init kwargs", text)];
        let ranking = Ranking::new(&q, &pages, |_| 0.0);
        assert_eq!(
            ranking.quotes(0, 400, 2),
            ["Python init: the `__init__` method takes `**kwargs` and every keyword you pass to the class."]
        );
    }

    #[test]
    fn links_and_data_for_machines_stay_out_of_a_quote() {
        let text = "{\"@context\":\"https://schema.org\",\"name\":\"toml crate for reading toml files. The toml crate.\"}\n\n\
            The [toml](https://docs.rs/toml \"Docs. Here\") crate reads toml files, see [the guide](docs/guide.md#read) \
            and call `[x](y)` for the rest of the reading rules.";
        let q = question("rust crate for reading toml files");
        let pages = [page("https://a.dev/toml", "Reading toml files in rust", text)];
        let ranking = Ranking::new(&q, &pages, |_| 0.0);
        assert_eq!(
            ranking.quotes(0, 400, 2),
            ["The toml crate reads toml files, see the guide and call `[x](y)` for the rest of the reading rules."]
        );
    }

    #[test]
    fn the_passage_that_answers_wins_over_menus_and_talk() {
        let text = "- Home\n- Scheduler\n- Folia\n\nWe use cookies on this folia page.\n\n# Intro\n\nFolia is a fork of Paper. \
            It is fun.\n\n## Region scheduler\n\nUse the region scheduler to run a task at a location. \
            It ticks with the region.\n\n```\nBukkit.getRegionScheduler().run(plugin, location, task -> {});\n```\n\n\
            ## Other\n\nCooking recipes and garden tips.";
        let pages = [page("https://a.com", "Folia docs", text)];
        let q = question("folia region scheduler run task at location");
        let r = Ranking::new(&q, &pages, |_| 0.0);
        let said = r.quotes(0, 300, 1).join("");
        assert!(said.starts_with("Use the region scheduler to run a task at a location."), "{said}");
        assert!(said.contains("getRegionScheduler().run("), "{said}");
        assert!(!said.contains("cookies") && !said.contains("Home") && !said.contains("Cooking"), "{said}");
        assert_eq!(r.good(), 1);
    }

    #[test]
    fn poor_pages_and_copies_are_left_out() {
        let good = "The per request timeout of ureq is set with config().timeout_global(Some(d)) on the request.";
        let pages = [
            page("https://a.com/1", "ureq", good),
            page("https://b.com/2", "ureq mirror", good),
            page("https://c.com/3", "Bread", "Bake it for an hour. The timeout of the oven is short and sweet."),
        ];
        let q = question("ureq 3 timeout per request rust");
        let r = Ranking::new(&q, &pages, |_| 0.0);
        assert_eq!(r.good(), 1);
        assert_eq!(r.order[0].page, 0);
        assert!(!r.order.iter().any(|j| j.page == 1));
        assert!(fits(&pages[0], &q) && !fits(&pages[2], &q));
    }

    #[test]
    fn a_page_about_something_else_does_not_fit() {
        let q = question("minecraft paper custom model data component 1.21.4");
        let other = "A custom model for paper images: the data component loads the custom data for the model.";
        let right = "In Minecraft 1.21.4 Paper sets the custom model data component of an item.";
        let pages = [page("https://a.com", "Images", other), page("https://b.com", "Items", right)];
        let r = Ranking::new(&q, &pages, |_| 0.0);
        assert_eq!((r.good(), r.order[0].page), (1, 1));
        let q = question("Herbstferien Hessen 2026");
        let old = page("https://a.com", "Ferien", "Die Herbstferien in Hessen beginnen 2019 am 30. September.");
        let new = page("https://b.com", "Ferien", "Die Herbstferien in Hessen beginnen 2026 am 5. Oktober.");
        let r = Ranking::new(&q, &[old, new], |_| 0.0);
        assert_eq!(r.order[0].page, 1);
    }

    #[test]
    fn a_short_answer_takes_the_next_sentence_along() {
        let text = "E0502 says you cannot borrow a value as mutable while it is borrowed. End the first use before. \
            Then nothing overlaps any more and the compiler is happy with the whole function again. Bread is baked.";
        let q = question("error E0502 cannot borrow as mutable");
        let r = Ranking::new(&q, std::slice::from_ref(&page("https://a.com", "Borrow", text)), |_| 0.0);
        let said = r.quotes(0, 400, 1).join("");
        assert!(said.contains("End the first use before.") && !said.contains("Bread"), "{said}");
        assert!(!r.quotes(0, 80, 1).join("").contains("End the first"), "{:?}", r.quotes(0, 80, 1));
    }

    #[test]
    fn answers_win_over_questions_and_a_definition_opens() {
        let text = "I want to know how tokio select cancel safety works in my loop.\n\n## Answer\n\n\
            A branch of tokio select has cancel safety when dropping its future loses no data.";
        let q = question("tokio select cancel safety");
        let r = Ranking::new(&q, std::slice::from_ref(&page("https://a.com", "Forum", text)), |_| 0.0);
        assert!(r.quotes(0, 200, 1)[0].starts_with("A branch of tokio"), "{:?}", r.quotes(0, 200, 1));
        let text = "Edit links From Wikipedia, the free encyclopedia Model Context Protocol\n\n\
            The Model Context Protocol (MCP) is an open standard.\n\nThe Model Context Protocol has servers.";
        let q = question("what is the model context protocol");
        let r = Ranking::new(&q, std::slice::from_ref(&page("https://a.com", "MCP", text)), |_| 0.0);
        assert!(r.quotes(0, 90, 1)[0].starts_with("The Model Context Protocol (MCP) is"), "{:?}", r.quotes(0, 90, 1));
    }

    #[test]
    fn numbers_and_the_year_asked_for_come_first() {
        let text = "Der Mindestlohn ist ein Lohn, den alle zahlen.\n\nDer Mindestlohn lag 2025 bei 12,82 Euro.\n\n\
            Zum 1. Januar 2027 steigt der Mindestlohn auf 14,60 Euro.";
        let pages = [page("https://a.com", "Mindestlohn", text)];
        let q = question("Wie hoch ist der Mindestlohn 2027");
        let r = Ranking::new(&q, &pages, |_| 0.0);
        assert!(r.quotes(0, 70, 1)[0].contains("14,60"), "{:?}", r.quotes(0, 70, 1));
    }

    #[test]
    fn long_code_is_shown_in_parts_and_long_lines_are_cut() {
        let lines: Vec<String> = (0..40).map(|i| format!("    let value_{i} = {i};")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert!(code_parts(&refs).iter().all(|c| c.lines().count() <= CODE_LINES));
        assert_eq!(dedent("    a\n      b\n\n    c"), "a\n  b\nc");
        let q = question("folia scheduler");
        let terms = Terms::new(&q);
        let text = format!("{} the folia scheduler runs {}", "intro ".repeat(30), "tail ".repeat(30));
        let cut = focus(&text, &terms, 80);
        assert!(cut.starts_with("… ") && cut.ends_with(" …") && cut.contains("folia scheduler"), "{cut}");
        assert!(cut.chars().count() <= 80, "{cut}");
    }

    #[test]
    fn words_of_several_good_pages_widen_the_search() {
        let pages = [
            page(
                "https://a.com",
                "A",
                "Folia scheduler tasks run through FoliaLib in my plugin.\n\nNothing else here.",
            ),
            page("https://b.com", "B", "With FoliaLib the folia scheduler is simple to call.\n\nOther words again."),
        ];
        let q = question("folia scheduler");
        assert_eq!(Ranking::new(&q, &pages, |_| 0.0).expand(1), ["folialib"]);
    }

    #[test]
    fn a_line_of_labels_is_no_answer() {
        assert!(labels("Germany Population (1950 - 2026) Yearly Population Growth Rate (%)"));
        assert!(labels("Herbstferien 2026 Weihnachtsferien 2026 ← Alle Ferientermine Thüringen 2026"));
        assert!(!labels("Germany has 83.6 million people"));
        assert!(!labels("Die Herbstferien 2026 in Thüringen sind vom 12.10.2026 bis 24.10.2026."));
        let text = "Germany Population (1950 - 2026) Yearly Population Growth Rate (%)\n\n## Now\n\nAbout 83.6 million \
            people live in Germany, the population shrinks slowly.\n\n{\"a\": 1, \"@type\": \"Germany population 2026\"}";
        let pages = [page("https://people.dev/germany", "Germany Population 2026", text)];
        let q = question("population of Germany 2026");
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 260, 1);
        assert!(quotes[0].starts_with("About 83.6 million"), "{quotes:?}");
    }

    #[test]
    fn the_way_out_wins_over_the_printed_error() {
        let text = "## What you see\n\n```\nerror[E0502]: cannot borrow `v` as mutable because it is also borrowed as \
            immutable\n --> src/main.rs:4:5\n```\n\n## How to fix it\n\nFinish using the reference before you change \
            the vector:\n\n```rust\nprintln!(\"{first}\");\nv.push(4);\n```";
        let title = "E0502: cannot borrow `v` as mutable because it is also borrowed as immutable";
        let pages = [page("https://rust.dev/e0502", title, text)];
        let q = question("error[E0502]: cannot borrow `v` as mutable because it is also borrowed as immutable");
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 420, 1);
        assert!(quotes[0].starts_with("Finish using the reference") && quotes[0].contains("v.push(4)"), "{quotes:?}");
    }

    #[test]
    fn words_of_the_error_itself_are_no_fix() {
        let text = "You run `npm install` and npm stops with `ERESOLVE unable to resolve dependency tree`.\n\n\
            In this guide we will look at the code ERESOLVE and fix the dependency tree npm is unable to resolve.\n\n\
            ## Install an older project\n\nTo keep the old versions, set the flag for that install:\n\n\
            ```\nnpm install --legacy-peer-deps\n```";
        let q = question("npm ERR! code ERESOLVE unable to resolve dependency tree");
        let pages = [page("https://a.dev/eresolve", "npm ERESOLVE unable to resolve dependency tree", text)];
        let quotes = Ranking::new(&q, &pages, |_| 0.0).quotes(0, 260, 1);
        assert!(quotes[0].contains("npm install --legacy-peer-deps"), "{quotes:?}");
    }
}
