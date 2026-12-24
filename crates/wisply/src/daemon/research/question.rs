use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;
use wisply_core::{local_now, local_parts, stamp_secs};
use wisply_memory::{scrub, stop_word};

use super::super::docs::Kind as Lang;

const LONGEST: usize = 300;
const PHRASE_WORDS: usize = 10;
const WEB_WORDS: usize = 14;
const KEYS: usize = 4;
const NAMES: usize = 3;
const ENDING: usize = 2;
const LIGHT: f64 = 0.5;
const HEAVY: f64 = 1.4;
const FILLER: &str = "how use uses used using guide tutorial best good better latest newest current example examples \
    documentation docs doc support supported fix fixed fixes solve solution problem problems issue issues work works \
    working does do did make makes set get per between vs versus difference compare comparison way ways can could \
    should would into without does not no yes about after before over under than they there their its our your out up \
    down new error errors exception failed fails fail cannot could't can't don't doesn't library libraries package packages module crate crates bibliothek \
    paket aktuell aktuelle aktueller aktuellen neueste neuester neuesten beste besten besser unterschied zwischen \
    funktioniert funktionieren benutzen benutzt nutzen verwenden geht gehen fehler problem lösung anleitung beispiel \
    beispiele ohne beim zum zur sind waren wird werden wurde seit gegen als ab viel viele hoch lange";
const GERMAN: &str = "der die das den dem ein eine einen wie was wann warum wieso welche welcher welches ist sind für \
    mit und oder nicht auf im von zu zum zur bei gibt geht kann hoch viel";
const LANGS: &[(&str, Lang)] = &[
    ("rust cargo crate crates tokio serde clippy rustc", Lang::Cargo),
    ("npm node nodejs node.js typescript javascript deno bun pnpm yarn", Lang::Npm),
    ("python pip pypi python3 pytest", Lang::Pip),
];
const LANG_WORDS: &str = "rust java python javascript typescript js ts css html node nodejs kotlin golang c++ c# php ruby \
    windows linux macos android ios minecraft library github";
const SUBJECTS: &str = "rust java python javascript typescript css html node kotlin c++ c# php ruby windows linux macos \
    android ios minecraft git docker sqlite postgres postgresql mysql redis";
const VERSION: &str = "version versions release releases released lts eol";
const PACKAGE: &str = "library libraries lib package packages crate crates module bibliothek paket npm pypi cargo pip";
const WEB: &str = "css html javascript js dom svg webgl webgpu flexbox fetch websocket browser wasm aria mdn selector";
const TROUBLE: &str = "error errors exception crash crashes crashed fails failed failing bug bugs broken panic panicked \
    fehler absturz stürzt kaputt freezes hangs leak timed";
const FRESH: &str = "latest newest current today news price prices cost release released version changelog roadmap \
    aktuell aktuelle aktueller aktuellen neueste neuester neuesten heute nachrichten preis preise kostet kosten";
const AMOUNT: &str = "many much when version price cost size long limit maximum minimum date release number wieviel \
    viel viele wann hoch höhe preis kostet größe lange grenze datum";

const COMPARE: &str =
    "vs versus difference compare comparison between unterschied zwischen vergleich vergleichen besser better";
const NEGATED: &str = "not no without never none cannot can't don't doesn't nicht ohne kein keine nie";

static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[\p{L}\p{N}][\p{L}\p{N}._+#:$-]*[\p{L}\p{N}+#]|[\p{L}\p{N}]"));
static YEAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:19|20)\d{2}$"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(r"^v?\d+(?:[.,]\d+)*$"));
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b(?:E\d{4}|TS\d{4,5}|CS\d{4}|LNK\d{4}|CVE-\d{4}-\d+|0x[0-9A-Fa-f]{8}|ERR_[A-Z_]+|SQLITE_[A-Z_]+|E[A-Z]{4,14}|STATUS_[A-Z_]+)\b",
    )
});
static DEFINE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^(?:what (?:is|are)|was (?:ist|sind)|who is|wer ist|what does .+ mean)\b"));
static RUST_CODE: LazyLock<Regex> = LazyLock::new(|| re(r"\bE0\d{3}\b"));
static THROWN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:\w+[.:]+)*[A-Z]\w*(?:Exception|Error)\b"));
static SAYS_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\berror(?:\[\w+\])?:|\bpanicked at\b|\bexception in\b|\bcaused by:|\bfatal:|\bcannot (?:borrow|find|read|resolve|assign|open|move|be)\b|\bis not (?:defined|a function|recognized|assignable)\b|\bno such (?:file|module|table)\b|\b(?:permission|access) (?:is )?denied\b|\bundefined (?:reference|symbol)\b|\bfailed to \w+",
    )
});
static PRIVATE: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r#"(?i)\b[a-z]:[\\/][^\s"'`<>|]*"#,
        r#"(?:/home|/Users|/root|/mnt)/[^\s"'`<>|]*"#,
        r#"[^\s"'`(]*[\\/][^\s"'`(]*\.\w{1,5}:\d+(?::\d+)?"#,
        r"\b[\w-]+\.(?:rs|java|kt|py|ts|tsx|js|jsx|go|c|cpp|cs):\d+(?::\d+)?",
        r"(?i)[\w.+-]+@[\w-]+\.[\w.-]+",
        r"(?i)\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b",
        r"\b0x[0-9A-Fa-f]{9,}\b",
        r"\b\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}\S*",
        r"\[\d{2}:\d{2}:\d{2}[^\]]*\]:?",
        r"\b(?:\d{1,3}\.){3}\d{1,3}(?::\d+)?\b",
        r"\[secret\]",
    ]
    .iter()
    .map(|p| re(p))
    .collect()
});
static SINCE: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d{4})(?:-(\d{1,2}))?(?:-(\d{1,2}))?$"));
static SPAN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(\d{1,4})\s?(d|w|m|y|t|j)$"));

pub fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("research pattern")
}

fn listed(list: &str, word: &str) -> bool {
    list.split_whitespace().any(|w| w == word)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub weight: f64,
    pub subject: bool,
    needle: Needle,
}

#[derive(Clone, Debug, PartialEq)]
enum Needle {
    Whole(String),
    Start(String),
}

impl Word {
    pub fn new(text: &str, weight: f64) -> Word {
        let flat = joined(text);
        let whole = flat.contains(' ') || flat.chars().any(|c| !c.is_alphabetic());
        let n = flat.chars().count();
        let needle = if whole || n <= 4 {
            Needle::Whole(format!(" {flat}"))
        } else {
            let ending = if flat.ends_with("ing") { 3 } else { 2 };
            let keep = if n <= 7 { n - 1 } else { (n - ending).min(8) };
            Needle::Start(format!(" {}", flat.chars().take(keep).collect::<String>()))
        };
        let text = text.to_lowercase();
        Word { subject: listed(SUBJECTS, &text), text, weight, needle }
    }

    pub fn count(&self, hay: &str) -> usize {
        match &self.needle {
            Needle::Start(n) => hay.matches(n.as_str()).count(),
            Needle::Whole(n) => hay
                .match_indices(n.as_str())
                .filter(|(i, _)| {
                    let rest = &hay[i + n.len()..];
                    let rest = rest.strip_prefix("es").or_else(|| rest.strip_prefix('s')).unwrap_or(rest);
                    rest.is_empty() || rest.starts_with(' ')
                })
                .count(),
        }
    }

    pub fn is_in(&self, hay: &str) -> bool {
        self.count(hay) > 0
    }

    pub fn has_form(&self, word: &str) -> bool {
        word.chars().count() <= self.text.chars().count() + ENDING && self.is_in(&format!(" {word} "))
    }

    fn key(&self) -> &str {
        match &self.needle {
            Needle::Whole(n) | Needle::Start(n) => n.trim_start(),
        }
    }
}

fn joined(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_alphanumeric() || matches!(c, '+' | '#') {
            out.extend(c.to_lowercase());
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim().to_string()
}

pub fn flat(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8 + 2);
    out.push(' ');
    for token in text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '+' | '#'))).filter(|t| !t.is_empty()) {
        let mut split = false;
        let mut before = ' ';
        for c in token.chars() {
            if c.is_uppercase() && before.is_lowercase() {
                out.push(' ');
                split = true;
            }
            out.extend(c.to_lowercase());
            before = c;
        }
        out.push(' ');
        if split {
            out.push_str(&token.to_lowercase());
            out.push(' ');
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Wording {
    pub text: String,
    pub words: Vec<Word>,
    pub years: Vec<Word>,
    pub german: bool,
}

impl Wording {
    fn new(text: String) -> Wording {
        let all: Vec<String> = WORD.find_iter(&text).map(|m| m.as_str().to_string()).collect();
        let lower: Vec<String> = all.iter().map(|w| w.to_lowercase()).collect();
        let german = lower.iter().any(|w| listed(GERMAN, w)) || text.contains(['ä', 'ö', 'ü', 'ß', 'Ä', 'Ö', 'Ü']);
        let mut words: Vec<Word> = Vec::new();
        for (word, low) in all.iter().zip(&lower) {
            if stop_word(low) || listed(FILLER, low) || YEAR.is_match(low) {
                continue;
            }
            let weight =
                if CODE.is_match(word) || (word.len() > 3 && word.contains(['_', '.', ':']) && !NUMBER.is_match(low)) {
                    HEAVY
                } else if NUMBER.is_match(low) || listed(LANG_WORDS, low) {
                    LIGHT
                } else {
                    1.0
                };
            let new = Word::new(word, weight);
            if !words.iter().any(|w| w.key() == new.key()) {
                words.push(new);
            }
        }
        if words.is_empty() {
            words = all.iter().map(|w| Word::new(w, 1.0)).collect();
        }
        let years = lower.iter().filter(|w| YEAR.is_match(w)).map(|w| Word::new(w, LIGHT)).collect();
        Wording { text, words, years, german }
    }

    pub fn cover(&self, hay: &str) -> f64 {
        let all: f64 = self.words.iter().map(|w| w.weight).sum();
        let held: f64 = self.words.iter().filter(|w| w.is_in(hay)).map(|w| w.weight).sum();
        if all > 0.0 { held / all } else { 0.0 }
    }

    pub fn search_text(&self, phrase: Option<&str>) -> String {
        if self.text.split_whitespace().count() <= WEB_WORDS {
            return self.text.clone();
        }
        let Some(phrase) = phrase else { return self.keys(WEB_WORDS / 2) };
        let code = self.words.iter().find(|w| w.weight >= HEAVY && !flat(phrase).contains(w.key()));
        code.map_or_else(|| phrase.to_string(), |c| format!("{} {phrase}", c.text))
    }

    pub fn keys(&self, n: usize) -> String {
        let mut order: Vec<usize> = (0..self.words.len()).collect();
        order.sort_by(|a, b| {
            let size = |i: usize| (self.words[i].weight, self.words[i].text.chars().count().min(9));
            let ((wa, la), (wb, lb)) = (size(*a), size(*b));
            wb.total_cmp(&wa).then(lb.cmp(&la)).then(a.cmp(b))
        });
        if n >= KEYS
            && let Some(at) = order.iter().position(|i| self.words[*i].subject)
            && at >= n
        {
            order.swap(at, n - 1);
        }
        order.truncate(n);
        order.sort_unstable();
        order.into_iter().map(|i| self.words[i].text.as_str()).collect::<Vec<_>>().join(" ")
    }

    pub fn names(&self) -> Vec<String> {
        self.words.iter().filter(|w| w.weight > LIGHT).map(|w| w.text.clone()).take(NAMES).collect()
    }

    pub fn products(&self) -> Vec<String> {
        let mut out: Vec<&Word> =
            self.words.iter().filter(|w| !NUMBER.is_match(&w.text) && !listed(VERSION, &w.text)).collect();
        out.sort_by_key(|w| !w.subject);
        out.into_iter().take(NAMES).map(|w| w.text.clone()).collect()
    }

    pub fn package_words(&self) -> Vec<String> {
        let names = self.names();
        (1..=names.len()).rev().map(|n| names[..n].join(" ")).collect()
    }

    pub fn ladder(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for n in (2..=KEYS).rev() {
            let q = self.keys(n);
            if !q.is_empty() && !out.contains(&q) {
                out.push(q);
            }
        }
        out
    }
}

pub struct Question {
    pub wordings: Vec<Wording>,
    pub phrase: Option<String>,
    pub lang: Option<Lang>,
    pub web: bool,
    pub trouble: bool,
    pub technical: bool,
    pub fresh: bool,
    pub amount: bool,
    pub package: bool,
    pub define: bool,
    pub version: bool,
    pub rust_code: Option<String>,
    pub since: Option<String>,
    pub site: Option<String>,
    pub mood: String,
}

impl Question {
    pub fn new(texts: &[String], site: Option<&str>, since: Option<String>, project: Option<Lang>) -> Question {
        let raw: Vec<String> = texts.iter().map(|t| private(t)).filter(|t| !t.is_empty()).collect();
        let lower: BTreeSet<String> =
            raw.iter().flat_map(|t| WORD.find_iter(t).map(|m| m.as_str().to_lowercase()).collect::<Vec<_>>()).collect();
        let has = |list: &str| lower.iter().any(|w| listed(list, w));
        let phrase = raw.iter().find_map(|t| phrase(t));
        let package = has(PACKAGE);
        let named = LANGS.iter().find(|(words, _)| has(words)).map(|(_, l)| *l);
        let web = has(WEB);
        let dated = lower.iter().any(|w| YEAR.is_match(w));
        let technical = phrase.is_some()
            || package
            || web
            || named.is_some()
            || has(LANG_WORDS)
            || raw.iter().any(|t| CODE.is_match(t) || t.contains("::") || t.contains('_') || t.contains("()"));
        let trouble = phrase.is_some() || has(TROUBLE);
        let amount = has(AMOUNT);
        let moods = [("compare", has(COMPARE)), ("not", has(NEGATED)), ("amount", amount), ("trouble", trouble)];
        Question {
            mood: moods.iter().filter(|(_, on)| *on).map(|(m, _)| *m).collect::<Vec<_>>().join(" "),
            trouble,
            lang: named.or(if package { project } else { None }),
            web,
            technical,
            fresh: dated || has(FRESH),
            amount,
            package,
            define: raw.iter().any(|t| DEFINE.is_match(t)),
            version: has(VERSION) && !trouble,
            rust_code: raw.iter().find_map(|t| RUST_CODE.find(t).map(|m| m.as_str().to_string())),
            phrase,
            since,
            site: site.map(|s| s.trim_end_matches('/').to_string()),
            wordings: raw.into_iter().map(Wording::new).collect(),
        }
    }

    pub fn cover(&self, hay: &str) -> f64 {
        self.wordings.iter().map(|w| w.cover(hay)).fold(0.0, f64::max)
    }

    pub fn english(&self) -> &Wording {
        self.wordings.iter().find(|w| !w.german).unwrap_or(&self.wordings[0])
    }

    pub fn german(&self) -> Option<&Wording> {
        self.wordings.iter().find(|w| w.german)
    }

    pub fn keys(&self) -> Vec<BTreeSet<String>> {
        self.wordings
            .iter()
            .map(|w| w.words.iter().chain(&w.years).map(|w| w.key().replace(' ', "_")).collect())
            .collect()
    }
}

pub fn private(text: &str) -> String {
    let mut out = scrub(text);
    for rx in PRIVATE.iter() {
        out = rx.replace_all(&out, " ").into_owned();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect::<String>().trim().to_string()
}

fn phrase(text: &str) -> Option<String> {
    if !(SAYS_ERROR.is_match(text) || CODE.is_match(text) || THROWN.is_match(text)) {
        return None;
    }
    let from = SAYS_ERROR.find(text).filter(|m| m.as_str().ends_with(':')).map_or(0, |m| m.end());
    let core = if text[from..].split_whitespace().count() >= 3 { &text[from..] } else { text };
    let core = core.replace(['"', '`', '\''], " ");
    let core: Vec<&str> = core.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).collect();
    Some(core.into_iter().take(PHRASE_WORDS).collect::<Vec<_>>().join(" "))
}

pub fn since(text: &str) -> Option<String> {
    if let Some(c) = SINCE.captures(text.trim()) {
        let part = |i: usize| c.get(i).map_or(Ok(1), |m| m.as_str().parse::<u32>()).ok();
        let (y, m, d) = (part(1)?, part(2)?, part(3)?);
        return ((1990..=2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d))
            .then(|| format!("{y:04}-{m:02}-{d:02}"));
    }
    let c = SPAN.captures(text.trim())?;
    let n: i64 = c[1].parse().ok()?;
    let days = match c[2].to_lowercase().as_str() {
        "w" => n * 7,
        "m" => n * 30,
        "y" | "j" => n * 365,
        _ => n,
    };
    Some(day(epoch(&local_now()[..10])? - days * 86_400))
}

pub fn epoch(date: &str) -> Option<i64> {
    stamp_secs(&format!("{date} 00:00:00"))
}

pub fn day(secs: i64) -> String {
    let [y, m, d, ..] = local_parts(secs as f64 + 43_200.0);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str) -> Question {
        Question::new(&[text.to_string()], None, None, None)
    }

    #[test]
    fn filler_goes_and_the_telling_words_stay() {
        let q = ask("how to set the timeout per request in ureq 3 rust");
        assert_eq!(q.wordings[0].keys(4), "timeout request ureq rust");
        assert_eq!(q.wordings[0].keys(2), "timeout request");
        assert!(q.lang == Some(Lang::Cargo) && q.technical);
        let q = ask("Wie hoch ist der Mindestlohn 2027?");
        assert_eq!(q.wordings[0].keys(4), "mindestlohn");
        assert!(q.wordings[0].german && q.fresh && q.amount && !q.technical);
        assert_eq!(ask("what is the best").wordings[0].words.len(), 4);
    }

    #[test]
    fn words_find_their_other_forms_but_not_other_words() {
        let hay =
            flat("RegionScheduler tasks: extraction, set_timeout(), FoliaLib and Queries for a text configuration");
        let has = |w: &str| Word::new(w, 1.0).is_in(&hay);
        for yes in
            ["scheduler", "scheduling", "region", "extract", "timeouts", "folialib", "query", "task", "text", "config"]
        {
            assert!(has(yes), "{yes}");
        }
        for no in ["lib2", "tex", "time", "schema", "fol"] {
            assert!(!has(no), "{no}");
        }
        assert!(Word::new("getScheduler", 1.0).is_in(&flat("call Bukkit.getScheduler()")));
        let folia = Word::new("folia", 1.0);
        assert!(folia.has_form("folias") && !folia.has_form("folialib") && !folia.has_form("paper"));
        assert!(Word::new("wal_checkpoint", 1.0).is_in(&flat("PRAGMA wal_checkpoint(TRUNCATE)")));
    }

    #[test]
    fn errors_lose_what_is_private() {
        let q = ask(
            "thread 'main' panicked at C:\\Users\\Someone\\app\\src\\main.rs:12:5: called `Option::unwrap()` on a `None` value",
        );
        let said = &q.wordings[0].text;
        assert!(!said.contains("Someone") && !said.contains("main.rs"), "{said}");
        assert!(q.phrase.is_some() && q.trouble && q.technical);
        assert!(!Question::new(&["ureq request timeout rust".into()], None, None, None).trouble);
        let q = ask("error[E0502]: cannot borrow `v` as mutable because it is also borrowed as immutable");
        assert_eq!(q.phrase.as_deref(), Some("cannot borrow v as mutable because it is also borrowed"));
        assert!(q.wordings[0].keys(3).contains("e0502"));
        assert_eq!(private("mail me@example.com at /home/me/x token=abcdef123456"), "mail at token=");
        assert_eq!(ask("folia region scheduler").phrase, None);
    }

    #[test]
    fn what_a_question_is_about_is_kept() {
        let q = ask("git undo last commit keep changes");
        assert!(q.wordings[0].keys(4).starts_with("git "), "{}", q.wordings[0].keys(4));
        let q = ask("latest stable rust version");
        assert!(q.version && q.wordings[0].products()[0] == "rust", "{:?}", q.wordings[0].products());
        assert!(ask("rust http client crate").package && !ask("rust panic in release build").version);
        let q = ask("error[E0502]: cannot borrow `v` as mutable");
        assert_eq!(q.rust_code.as_deref(), Some("E0502"));
    }

    #[test]
    fn since_takes_a_year_a_month_a_day_or_a_span() {
        assert_eq!(since("2026").as_deref(), Some("2026-01-01"));
        assert_eq!(since("2026-06").as_deref(), Some("2026-06-01"));
        assert_eq!(since("2026-06-15").as_deref(), Some("2026-06-15"));
        assert_eq!(since("2026-13"), None);
        assert_eq!(since("yesterday"), None);
        let week = since("1w").unwrap();
        assert_eq!(since("7d").as_deref(), Some(week.as_str()));
        assert!(week.as_str() < &local_now()[..10]);
        assert_eq!(day(epoch("2024-02-29").unwrap()), "2024-02-29");
    }
}
