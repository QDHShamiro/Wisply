use std::sync::LazyLock;

use regex::Regex;

use super::report::{Hit, Meta, Sev};
use super::rules::{DOC, MAIL, PROSE, README, SLIDE, SOCIAL, words};
use super::scan::Source;

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "words.em-dash",
        sev: Sev::Medium,
        why: "many em dashes, a well-known AI tell",
        fix: "use a comma, colon, period or brackets; keep at most one dash per paragraph",
    },
    Meta {
        id: "words.em-dash.de",
        sev: Sev::Medium,
        why: "English em dashes in German text",
        fix: "use the German dash with spaces ( – ) or rewrite with a comma or period",
    },
    Meta {
        id: "words.flat-rhythm",
        sev: Sev::Low,
        why: "every sentence has about the same length",
        fix: "mix very short sentences with longer ones",
    },
    Meta {
        id: "words.title-case.en",
        sev: Sev::Low,
        why: "headings in Title Case",
        fix: "use sentence case: capitalize only the first word and names",
    },
    Meta {
        id: "words.du-sie-mix.de",
        sev: Sev::Medium,
        why: "mixes du and Sie",
        fix: "pick du or Sie and use it everywhere",
    },
    Meta {
        id: "words.quotes.de", sev: Sev::Low, why: "straight quotes in German text", fix: "use German quotes „…“"
    },
    Meta { id: "words.exclaim", sev: Sev::Low, why: "many exclamation marks", fix: "keep at most one per section" },
    Meta {
        id: "words.emoji-density",
        sev: Sev::Low,
        why: "many emoji in running text",
        fix: "cut emoji from body text; keep one only where it carries meaning",
    },
    Meta {
        id: "words.no-contractions.en",
        sev: Sev::Low,
        why: "casual English with no contractions at all",
        fix: "write like you talk: it's, don't, you're, we'll",
    },
    Meta {
        id: "words.same-start",
        sev: Sev::Low,
        why: "three or more lines in a row start with the same word",
        fix: "vary how sentences and bullets begin",
    },
    Meta {
        id: "words.triplets",
        sev: Sev::Low,
        why: "many lists of exactly three things",
        fix: "use two or four items, or name the one that matters",
    },
];

static INFORMAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(du|dich|dir|dein|deine|deinen|deinem|deiner|deines)\b").expect("du"));
static FORMAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[a-zäöüß,;]\s+(Sie|Ihnen|Ihr|Ihre|Ihren|Ihrem|Ihrer|Ihres)\b").expect("Sie"));
static STRAIGHT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"\n]{2,80}""#).expect("quotes"));
static CONTRACTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b\w+['’](s|t|re|ll|ve|m|d)\b").expect("contractions"));
static TRIPLET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b[\w-]+(?: [\w-]+)?, [\w-]+(?: [\w-]+)?,? (?:and|or|und|oder) [\w-]+").expect("triplet")
});
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.!?…]+(?:\s+|$)").expect("sentence"));
static BULLET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:[-*+•▪►–]|\d{1,2}[.)])\s+(?:\*\*)?").expect("bullet"));
const SAME_START_OK: &[&str] = &[
    "the", "a", "an", "i", "we", "you", "it", "this", "der", "die", "das", "ich", "wir", "du", "sie", "es", "und",
    "ein", "eine", "in", "im", "to", "for", "and",
];
const SMALL_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "for", "nor", "of", "on", "in", "to", "at", "by", "with", "vs", "from", "as",
];

pub fn emoji(c: char) -> bool {
    matches!(u32::from(c), 0x1F300..=0x1FAFF | 0x2600..=0x27BF | 0x1F000..=0x1F2FF | 0x2B50 | 0x2B55)
}

pub fn headings_md(text: &str) -> Vec<(usize, String)> {
    let mut fence = false;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let level = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&level) && t[level..].starts_with(' ') {
            out.push((n + 1, t[level..].trim().trim_end_matches('#').trim().to_string()));
        }
    }
    out
}

fn prose(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let (mut fence, mut front, mut comment) = (false, false, false);
    for (n, line) in text.lines().enumerate() {
        let t = line.trim();
        if n == 0 && t == "---" {
            front = true;
            continue;
        }
        if front {
            front = t != "---";
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if t.starts_with("<!--") {
            comment = !t.contains("-->");
            continue;
        }
        if comment {
            comment = !t.contains("-->");
            continue;
        }
        if fence || t.is_empty() || t.starts_with('|') || line.starts_with("    ") || line.starts_with('\t') {
            continue;
        }
        out.push((n + 1, t));
    }
    out
}

fn paragraph(line: &str) -> bool {
    !line.starts_with('#') && !line.starts_with('>') && !BULLET.is_match(line) && words(line) >= 3
}

struct Ctx<'a> {
    src: &'a Source<'a>,
    out: Vec<Hit>,
}

impl Ctx<'_> {
    fn hit(&mut self, id: &str, line: usize, detail: String, sev: Option<Sev>) {
        let Some(meta) = CHECKS.iter().find(|m| m.id == id) else { return };
        let mut h = meta.hit(self.src.name, self.src.at(line)).unit(self.src.unit).more(detail);
        if let Some(s) = sev {
            h = h.sev(s);
        }
        self.out.push(h);
    }
}

fn rhythm(c: &mut Ctx, lines: &[(usize, &str)]) {
    let mut lens: Vec<f64> = Vec::new();
    let mut first = 0;
    for (n, line) in lines.iter().filter(|(_, l)| paragraph(l)) {
        for s in SENTENCE.split(line).filter(|s| !s.trim().is_empty()) {
            if first == 0 {
                first = *n;
            }
            lens.push(words(s) as f64);
        }
    }
    if lens.len() < 12 {
        return;
    }
    let mean = lens.iter().sum::<f64>() / lens.len() as f64;
    let var = lens.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / lens.len() as f64;
    let cv = var.sqrt() / mean.max(1.0);
    if cv < 0.30 {
        c.hit("words.flat-rhythm", first, format!("{} sentences, {:.0} words each on average", lens.len(), mean), None);
    }
}

fn dashes(c: &mut Ctx, lines: &[(usize, &str)], total: usize, lang: Option<&str>) {
    let found: Vec<usize> = lines.iter().filter(|(_, l)| l.contains('—')).map(|(n, _)| *n).collect();
    let count: usize = lines.iter().map(|(_, l)| l.matches('—').count()).sum();
    if found.is_empty() {
        return;
    }
    let per = count * 1000 / total.max(1);
    if lang == Some("de") {
        if count >= 2 {
            c.hit("words.em-dash.de", found[0], format!("{count} of them"), None);
        }
        return;
    }
    if count >= 3 && per >= 4 {
        let sev = if per >= 8 { Sev::Medium } else { Sev::Low };
        c.hit("words.em-dash", found[0], format!("{count}, {per} per 1000 words"), Some(sev));
    }
}

fn title_case(c: &mut Ctx, heads: &[(usize, String)]) {
    let titled: Vec<usize> = heads
        .iter()
        .filter(|(_, h)| {
            let big: Vec<&str> = h
                .split_whitespace()
                .filter(|w| w.chars().count() >= 4 && !SMALL_WORDS.contains(&w.to_lowercase().as_str()))
                .filter(|w| w.chars().next().is_some_and(char::is_alphabetic))
                .collect();
            big.len() >= 3
                && big.iter().skip(1).all(|w| w.chars().next().is_some_and(char::is_uppercase))
                && h.chars().any(char::is_lowercase)
        })
        .map(|(n, _)| *n)
        .collect();
    if titled.len() >= 3 && titled.len() * 2 >= heads.len() {
        c.hit("words.title-case.en", titled[0], format!("{} of {} headings", titled.len(), heads.len()), None);
    }
}

fn address(c: &mut Ctx, lines: &[(usize, &str)]) {
    let count = |re: &Regex| -> (usize, usize) {
        let first = lines.iter().find(|(_, l)| re.is_match(l)).map_or(0, |(n, _)| *n);
        (lines.iter().map(|(_, l)| re.find_iter(l).count()).sum(), first)
    };
    let ((du, du_at), (sie, sie_at)) = (count(&INFORMAL), count(&FORMAL));
    if du >= 2 && sie >= 2 {
        let at = if du < sie { du_at } else { sie_at };
        c.hit("words.du-sie-mix.de", at, format!("{du} times du, {sie} times Sie"), None);
    }
}

fn marks(c: &mut Ctx, lines: &[(usize, &str)], total: usize, social: bool) {
    let bangs: Vec<(usize, usize)> = lines
        .iter()
        .map(|(n, l)| {
            (*n, l.match_indices('!').filter(|(i, _)| !matches!(l.as_bytes().get(i + 1), Some(b'=' | b'['))).count())
        })
        .filter(|(_, k)| *k > 0)
        .collect();
    let count: usize = bangs.iter().map(|(_, k)| k).sum();
    let per = count * 1000 / total.max(1);
    let (need, rate) = if social { (6, 30) } else { (5, 10) };
    if count >= need && per >= rate {
        c.hit("words.exclaim", bangs[0].0, format!("{count}, {per} per 1000 words"), None);
    }
    let faces: Vec<(usize, usize)> =
        lines.iter().map(|(n, l)| (*n, l.chars().filter(|ch| emoji(*ch)).count())).filter(|(_, k)| *k > 0).collect();
    let count: usize = faces.iter().map(|(_, k)| k).sum();
    let per = count * 1000 / total.max(1);
    let (need, rate) = if social { (8, 60) } else { (4, 8) };
    if count >= need && per >= rate {
        c.hit("words.emoji-density", faces[0].0, format!("{count} emoji"), None);
    }
}

/// The first word of a sentence, or the first two when the first is a common one ("it is", "the team").
fn opener(sentence: &str) -> String {
    let words: Vec<String> = sentence
        .split_whitespace()
        .take(2)
        .map(|w| w.trim_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase())
        .collect();
    match words.as_slice() {
        [first, ..] if first.chars().count() >= 2 && !SAME_START_OK.contains(&first.as_str()) => first.clone(),
        [first, second] if !first.is_empty() && !second.is_empty() => format!("{first} {second}"),
        _ => String::new(),
    }
}

fn starts(c: &mut Ctx, lines: &[(usize, &str)]) {
    let (mut key, mut at, mut count) = (String::new(), 0, 0);
    for (n, line) in lines {
        if line.starts_with('#') {
            (key, count) = (String::new(), 0);
            continue;
        }
        let body = BULLET.replace(line, "");
        for sentence in SENTENCE.split(&body).filter(|s| !s.trim().is_empty()) {
            let next = opener(sentence);
            if !next.is_empty() && next == key {
                count += 1;
            } else {
                (key, at, count) = (next, *n, 1);
            }
            if count == 3 {
                c.hit("words.same-start", at, format!("'{key}' three times in a row"), None);
                return;
            }
        }
    }
}

fn contractions(c: &mut Ctx, lines: &[(usize, &str)], total: usize) {
    if total >= 250 && !lines.iter().any(|(_, l)| CONTRACTION.is_match(l)) {
        c.hit("words.no-contractions.en", lines.first().map_or(1, |(n, _)| *n), format!("{total} words"), None);
    }
}

fn triplets(c: &mut Ctx, lines: &[(usize, &str)], total: usize) {
    let found: Vec<usize> = lines.iter().filter(|(_, l)| TRIPLET.is_match(l)).map(|(n, _)| *n).collect();
    let count: usize = lines.iter().map(|(_, l)| TRIPLET.find_iter(l).count()).sum();
    let per = count * 1000 / total.max(1);
    if total >= 80 && count >= 3 && per >= 6 {
        c.hit("words.triplets", found[0], format!("{count}, {per} per 1000 words"), None);
    }
}

pub fn check(src: &Source, heads: &[(usize, String)]) -> Vec<Hit> {
    let lines = prose(src.text);
    let total: usize = lines.iter().map(|(_, l)| words(l)).sum();
    let mut c = Ctx { src, out: Vec::new() };
    if total < 40 {
        return c.out;
    }
    let social = src.mask & SOCIAL != 0;
    dashes(&mut c, &lines, total, src.lang);
    marks(&mut c, &lines, total, social);
    if src.mask & README == 0 {
        starts(&mut c, &lines);
        triplets(&mut c, &lines, total);
    }
    if src.mask & (PROSE | DOC | MAIL) != 0 && src.mask & README == 0 {
        rhythm(&mut c, &lines);
    }
    match src.lang {
        Some("en") => {
            title_case(&mut c, heads);
            if src.mask & (PROSE | MAIL | SOCIAL) != 0 && src.mask & (README | DOC | SLIDE) == 0 {
                contractions(&mut c, &lines, total);
            }
        }
        Some("de") => {
            address(&mut c, &lines);
            let quoted: usize = lines.iter().map(|(_, l)| STRAIGHT.find_iter(l).count()).sum();
            if quoted >= 3 && !src.text.contains('„') && src.mask & README == 0 {
                let at = lines.iter().find(|(_, l)| STRAIGHT.is_match(l)).map_or(1, |(n, _)| *n);
                c.hit("words.quotes.de", at, format!("{quoted} quotes"), None);
            }
        }
        _ => {}
    }
    c.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(text: &str, mask: u32, lang: &'static str) -> Vec<String> {
        let mut src = Source::new("t.md", text, mask);
        src.lang = Some(lang);
        check(&src, &headings_md(text)).into_iter().map(|h| h.rule).collect()
    }

    #[test]
    fn ai_prose_is_caught_and_plain_prose_is_not() {
        let ai = "# Why This Matters For Everyone\n\nOur platform is fast — and it is simple — and it is secure. \
                  The tool is clean, fast, and safe. The team is small, sharp, and kind. The plan is bold, clear, and real.\n\
                  ## The Future Of Modern Work\n\nThe goal is speed — always speed. The team works hard every single day. \
                  The users love the product every day. The process takes three simple steps today.\n\
                  ## Getting Started With Ease\n\nIt is easy to start. It is easy to learn. It is easy to love.\n";
        let got = ids(ai, PROSE, "en");
        for want in ["words.em-dash", "words.title-case.en", "words.triplets", "words.same-start"] {
            assert!(got.iter().any(|g| g == want), "missing {want} in {got:?}");
        }
        let human = "I tried three tools last week. Two broke on day one, which was annoying but not surprising.\n\n\
                     The third one? It worked. We shipped on Friday and nobody had to stay late, so that's a win. \
                     I'd still change the onboarding though, it's slow and the copy is confusing for new people.\n";
        assert!(ids(human, PROSE, "en").is_empty(), "{:?}", ids(human, PROSE, "en"));
    }

    #[test]
    fn german_checks_find_du_sie_quotes_and_dashes() {
        let de = "Hier kannst du dein Konto anlegen und dann kannst du loslegen. Danach bekommen Sie Ihre Rechnung per Mail \
                  und wir schicken Ihnen alles zu. Das ist \"einfach\" und \"schnell\" und \"sicher\" — wirklich — für alle. \
                  Wir freuen uns auf dich und auf deine Fragen, die du uns jederzeit schicken kannst.";
        let got = ids(de, PROSE, "de");
        for want in ["words.du-sie-mix.de", "words.quotes.de", "words.em-dash.de"] {
            assert!(got.iter().any(|g| g == want), "missing {want} in {got:?}");
        }
        assert_eq!(headings_md("```\n# not\n```\n## Yes\n").len(), 1);
    }
}
