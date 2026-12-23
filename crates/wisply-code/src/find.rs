//! Which names fit a question in plain words.
//!
//! Every name is scored by its own words, the comment above it and the words of its body, and by how well the rest of
//! its file fits, because a question often says what the file is about and not what the function is called.

use std::collections::HashMap;

use rusqlite::Connection;

use super::ask::{SECTION, Sym, is_test_path};
use super::words::{near, query_terms, split_ident, stem, synonyms, words_of};

const W_NAME: f32 = 3.0;
const W_PATH: f32 = 2.0;
const W_DOC: f32 = 2.0;
const W_SIG: f32 = 1.0;
const W_BAG: f32 = 0.5;
/// The path of a file and the comment at its top weigh this much against one name in it.
const W_TOP: f32 = 3.0;
const K: f32 = 1.2;
/// How much a long file has to say more often what a short one says once.
const LONG_FILE: f32 = 0.6;
/// The best file lifts its names by this much.
const AROUND: f32 = 3.0;
/// A question of this many words wants a name to hold most of them; longer ones ask for less, shorter ones for more.
const EASY_WORDS: f32 = 6.0;
const STRICTEST: f32 = 2.0;
/// A synonym or a word with a typo against the word itself.
const ALIKE: f32 = 0.7;
const MODULE_SCALE: f32 = 0.3;
const TEST_SCALE: f32 = 0.05;
const BUILT_SCALE: f32 = 0.2;
const SIG_WORDS: usize = 16;
const FILES: usize = 8;
const NAMES: usize = 4;
/// So many of the best names are looked at to fill the files of an answer.
const LOOK: usize = 400;
const MODULES: &[&str] = &["mod", "module", "namespace"];
const TEST_MODULES: &[&str] = &["test", "tests"];

/// Per word the entries that hold it, each with how much the word says about it (0 to 1).
type Postings = HashMap<String, Vec<(u32, f32)>>;
type Terms = HashMap<String, f32>;

struct Doc {
    sym: Sym,
    file: u32,
    scale: f32,
}

pub struct Lex {
    docs: Vec<Doc>,
    names: Postings,
    files: Postings,
    file_count: usize,
    vocab: Vec<String>,
}

/// The best value every entry got for one word of the question.
struct Best {
    value: Vec<f32>,
    met: Vec<f32>,
    touched: Vec<u32>,
}

impl Best {
    fn new(entries: usize) -> Best {
        Best { value: vec![0.0; entries], met: vec![0.0; entries], touched: Vec::new() }
    }

    fn raise(&mut self, list: &[(u32, f32)], rare: f32, alike: f32) {
        for (at, much) in list {
            let i = *at as usize;
            if self.met[i] == 0.0 {
                self.touched.push(*at);
            }
            self.value[i] = self.value[i].max(much * rare * alike);
            self.met[i] = self.met[i].max(alike);
        }
    }

    /// Hands over what this word gave and is empty for the next one.
    fn take(&mut self, mut each: impl FnMut(usize, f32, f32)) {
        for at in self.touched.drain(..) {
            let i = at as usize;
            each(i, self.value[i], self.met[i]);
            (self.value[i], self.met[i]) = (0.0, 0.0);
        }
    }
}

fn is_test_module(sym: &Sym) -> bool {
    let low = sym.name.to_lowercase();
    MODULES.contains(&sym.kind.as_str())
        && (TEST_MODULES.contains(&low.as_str()) || low.ends_with("_test") || low.ends_with("_tests"))
}

fn is_test(sym: &Sym) -> bool {
    is_test_path(&sym.path)
        || sym.parent.to_lowercase().contains("test")
        || sym.name.starts_with("test_")
        || is_test_module(sym)
}

fn is_built(path: &str) -> bool {
    let low = path.to_lowercase();
    low.contains("/dist/") || low.contains(".min.") || low.contains("/vendor/") || low.contains("/generated/")
}

fn add<W: AsRef<str>>(terms: &mut Terms, words: impl IntoIterator<Item = W>, weight: f32) {
    for w in words {
        *terms.entry(stem(w.as_ref())).or_default() += weight;
    }
}

/// How rare a word is that `holding` of `all` entries hold.
fn rarity(all: usize, holding: usize) -> f32 {
    let (all, holding) = (all as f32, holding as f32);
    (1.0 + (all - holding + 0.5) / (holding + 0.5)).ln()
}

fn without_ending(path: &str) -> &str {
    path.rsplit_once('.').map_or(path, |(stem, _)| stem)
}

/// The names of an answer, file by file, in the order they come.
fn by_file<'a>(ranked: &[(f32, &'a Doc)], files: usize) -> Vec<Vec<&'a Sym>> {
    let mut out: Vec<Vec<&Sym>> = Vec::new();
    for sym in ranked.iter().take(LOOK).map(|(_, d)| &d.sym) {
        match out.iter_mut().find(|f| f[0].path == sym.path) {
            Some(names) if names.len() < NAMES && names.iter().all(|s| s.name != sym.name) => names.push(sym),
            None if out.len() < files => out.push(vec![sym]),
            _ => {}
        }
    }
    out
}

fn split(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for run in text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|r| !r.is_empty()) {
        split_ident(run, &mut out);
    }
    out.retain(|w| w.chars().count() >= 2);
    out
}

impl Lex {
    pub fn build(db: &Connection) -> rusqlite::Result<Lex> {
        let mut q = db.prepare("select path, coalesce(head, '') from files")?;
        let tops: HashMap<String, String> =
            q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let mut q = db.prepare(
            "select id, path, name, low, kind, line, end_line, parent, sig, bag, doc from symbols order by id",
        )?;
        let mut rows = q.query([])?;
        let (mut docs, mut names): (Vec<Doc>, Postings) = (Vec::new(), HashMap::new());
        let (mut at, mut inside): (HashMap<String, u32>, Vec<Terms>) = (HashMap::new(), Vec::new());
        while let Some(r) = rows.next()? {
            let opt = |i: usize| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
            let sym = Sym {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                low: r.get(3)?,
                kind: r.get(4)?,
                line: r.get(5)?,
                end: r.get(6)?,
                parent: opt(7)?,
                sig: opt(8)?,
            };
            let (bag, doc) = (opt(9)?, opt(10)?);
            let (named, folders, test) = (split(&sym.name), split(without_ending(&sym.path)), is_test(&sym));
            let file = *at.entry(sym.path.clone()).or_insert_with(|| {
                let mut terms = Terms::new();
                add(&mut terms, &folders, W_TOP);
                add(&mut terms, tops.get(&sym.path).map_or("", String::as_str).split_whitespace(), W_TOP);
                inside.push(terms);
                inside.len() as u32 - 1
            });
            if !test {
                add(&mut inside[file as usize], &named, 1.0);
                add(&mut inside[file as usize], doc.split_whitespace(), 1.0);
            }
            let mut terms = Terms::new();
            add(&mut terms, &named, W_NAME);
            add(&mut terms, &folders, W_PATH);
            add(&mut terms, doc.split_whitespace(), W_DOC);
            add(&mut terms, words_of(&sym.sig, SIG_WORDS), W_SIG);
            add(&mut terms, bag.split_whitespace(), W_BAG);
            for (t, w) in terms {
                names.entry(t).or_default().push((docs.len() as u32, w / (w + K)));
            }
            let scale = if test { TEST_SCALE } else { 1.0 }
                * if is_built(&sym.path) { BUILT_SCALE } else { 1.0 }
                * if MODULES.contains(&sym.kind.as_str()) { MODULE_SCALE } else { 1.0 };
            docs.push(Doc { sym, file, scale });
        }
        let vocab = names.keys().cloned().collect();
        let file_count = inside.len();
        Ok(Lex { docs, names, files: weighed(inside), file_count, vocab })
    }

    /// The names that fit best, one list per file, the best file first.
    pub fn search(&self, text: &str) -> Vec<Vec<&Sym>> {
        let terms = query_terms(text);
        let (mut score, mut cover) = (vec![0.0f32; self.docs.len()], vec![0.0f32; self.docs.len()]);
        let mut around = vec![0.0f32; self.file_count];
        let (mut names, mut files) = (Best::new(self.docs.len()), Best::new(self.file_count));
        let mut asked = 0.0f32;
        for (term, weight) in &terms {
            let known = self.names.get(term.as_str());
            let mut words: Vec<(&str, f32)> = vec![(term.as_str(), 1.0)];
            words.extend(synonyms(term).into_iter().map(|s| (s, ALIKE)));
            if known.is_none() {
                words.extend(self.vocab.iter().filter(|v| near(term, v)).map(|v| (v.as_str(), ALIKE)));
            }
            // A rare synonym says no more than the word that was asked.
            let most = known.map_or(f32::MAX, |list| rarity(self.docs.len(), list.len()));
            let mut rarest = 0.0f32;
            for (word, alike) in words {
                if let Some(list) = self.names.get(word) {
                    let rare = rarity(self.docs.len(), list.len()).min(most);
                    rarest = rarest.max(rare);
                    names.raise(list, rare, alike);
                }
                if let Some(list) = self.files.get(word) {
                    files.raise(list, rarity(self.file_count, list.len()), alike);
                }
            }
            asked += rarest * weight;
            names.take(|i, value, met| {
                score[i] += value * weight;
                cover[i] += met * rarest * weight;
            });
            files.take(|i, value, _| around[i] += value * weight);
        }
        let strict = (EASY_WORDS / terms.len().max(1) as f32).min(STRICTEST);
        let best_file = around.iter().copied().fold(f32::MIN_POSITIVE, f32::max);
        let hits = self.docs.iter().enumerate().filter(|(i, _)| score[*i] > 0.0);
        let mut ranked: Vec<(f32, &Doc)> = hits
            .map(|(i, d)| {
                let lift = 1.0 + AROUND * around[d.file as usize] / best_file;
                (score[i] * (cover[i] / asked).powf(strict) * lift * d.scale, d)
            })
            .collect();
        ranked.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.sym.name.len().cmp(&b.1.sym.name.len()))
                .then_with(|| a.1.sym.path.cmp(&b.1.sym.path))
                .then_with(|| a.1.sym.line.cmp(&b.1.sym.line))
        });
        let (headings, code): (Vec<_>, Vec<_>) = ranked.into_iter().partition(|(_, d)| d.sym.kind == SECTION);
        let mut out = by_file(&code, FILES);
        // Next to code only the headings that fit better than all of it, as one more line.
        let (floor, lines) = code.first().map_or((0.0, FILES), |(best, _)| (*best, 1));
        let better = headings.partition_point(|(s, _)| *s > floor);
        out.extend(by_file(&headings[..better], lines));
        out
    }
}

/// The words of every file as postings; in a long one a single mention says less.
fn weighed(inside: Vec<Terms>) -> Postings {
    let long: Vec<f32> = inside.iter().map(|terms| terms.values().sum()).collect();
    let usual = (long.iter().sum::<f32>() / long.len().max(1) as f32).max(1.0);
    let mut post = Postings::new();
    for (i, (terms, long)) in inside.into_iter().zip(long).enumerate() {
        let k = K * (1.0 - LONG_FILE + LONG_FILE * long / usual);
        for (t, w) in terms {
            post.entry(t).or_default().push((i as u32, w / (w + k)));
        }
    }
    post
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn lex_of(defs: &[(&str, &str, &str, &str)]) -> Lex {
        let with: Vec<_> = defs.iter().map(|(path, name, kind, bag)| (*path, *name, *kind, *bag, "")).collect();
        commented(&with)
    }

    /// A map of `(path, name, kind, words of the body, words of the comment)`.
    fn commented(defs: &[(&str, &str, &str, &str, &str)]) -> Lex {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(crate::index::SCHEMA).unwrap();
        for (path, name, kind, bag, doc) in defs {
            db.execute(
                "insert into symbols(path, name, low, kind, line, end_line, parent, sig, bag, doc)
                 values (?1, ?2, ?3, ?4, 1, 2, '', '', ?5, ?6)",
                params![path, name, name.to_lowercase(), kind, bag, doc],
            )
            .unwrap();
        }
        Lex::build(&db).unwrap()
    }

    fn names(lex: &Lex, question: &str) -> Vec<String> {
        lex.search(question).into_iter().flatten().map(|s| s.name.clone()).collect()
    }

    #[test]
    fn meaning_questions_reach_names_bodies_and_skip_tests() {
        let lex = lex_of(&[
            ("src/text.rs", "scrub", "function", "secrets replace format"),
            ("src/args.rs", "parse_args", "function", "flags values"),
            ("src/store.rs", "add_note", "function", "insert notes title"),
            ("src/store.rs", "note_count", "function", "count notes"),
            ("tests/a.rs", "scrub_secrets_before_saving_notes", "function", "secrets"),
        ]);
        let first = |q: &str| names(&lex, q).first().cloned();
        assert_eq!(first("strip secrets before saving").as_deref(), Some("scrub"));
        assert_eq!(first("where do we save notes").as_deref(), Some("add_note"));
        assert_eq!(first("scrubb secrets").as_deref(), Some("scrub"));
        assert!(lex.search("zzzz").is_empty() && lex.search("").is_empty());
    }

    #[test]
    fn a_comment_answers_for_a_name_that_says_nothing() {
        let question = "where are two answers to the same event put together into one reply";
        let lex = commented(&[
            ("src/hook.rs", "joined", "function", "out push", "puts two answers to one event into one reply"),
            ("src/write.rs", "one_run", "function", "event same", ""),
            ("src/flags.rs", "together", "struct", "answers", ""),
        ]);
        assert_eq!(names(&lex, question)[0], "joined");
    }

    #[test]
    fn an_answer_is_grouped_by_file_and_a_file_lends_its_names_weight() {
        let mut defs = vec![("src/video/scenes.rs", "cut", "function", "frames")];
        defs.extend(["find", "split", "join", "video", "scenes"].map(|n| ("src/video/scenes.rs", n, "function", "")));
        defs.extend([("src/text.rs", "cut", "function", "frames"), ("src/video/scenes.rs", "cut", "method", "frames")]);
        let lex = lex_of(&defs);
        let found = lex.search("cut the scenes of a video into frames");
        assert_eq!((found[0][0].path.as_str(), found[0].len()), ("src/video/scenes.rs", NAMES));
        assert_eq!(found[0].iter().filter(|s| s.name == "cut").count(), 1, "the same name counts once");
        assert_eq!((found.len(), found[1][0].path.as_str()), (2, "src/text.rs"));
    }

    #[test]
    fn a_heading_comes_along_only_when_it_fits_better_than_the_code() {
        let code = ("src/lib.rs", "sign", "function", "release");
        let heading = |name| ("docs/release.md", name, SECTION, "");
        let paths = |lex: &Lex, q: &str| lex.search(q).iter().map(|f| f[0].path.clone()).collect::<Vec<_>>();
        let both = lex_of(&[code, heading("How to sign a release"), heading("Release notes")]);
        assert_eq!(paths(&both, "how to sign release notes"), ["src/lib.rs", "docs/release.md"]);
        assert_eq!(paths(&both, "sign"), ["src/lib.rs"]);
        assert_eq!(paths(&lex_of(&[heading("Release notes")]), "release notes"), ["docs/release.md"]);
    }

    #[test]
    fn test_files_rank_below_the_code_they_test() {
        let code = ("src/field.rs", "set_value", "function", "typed value lands field");
        for path in ["src/field_tests.rs", "web/field.spec.ts"] {
            let test = (path, "a_typed_value_lands_in_the_field", "function", "typed value lands field");
            let lex = lex_of(&[code, test]);
            let first = names(&lex, "where a typed value lands in a field").first().cloned();
            assert_eq!(first.as_deref(), Some("set_value"), "{path}");
        }
    }

    #[test]
    fn a_module_is_test_code_by_its_whole_name() {
        let named = |name: &str, kind: &str| Sym {
            id: 1,
            path: "src/field.rs".into(),
            name: name.into(),
            low: name.to_lowercase(),
            kind: kind.into(),
            line: 1,
            end: 2,
            parent: String::new(),
            sig: String::new(),
        };
        for name in ["tests", "test", "Tests", "field_tests", "unit_test"] {
            assert!(is_test(&named(name, "mod")), "{name}");
        }
        for name in ["latest", "contest", "attests", "tested"] {
            assert!(!is_test(&named(name, "mod")), "{name}");
        }
        assert!(!is_test(&named("tests", "function")));
    }

    #[test]
    #[ignore = "debug helper: WISPLY_BENCH_HOME and WISPLY_PEEK_CODE"]
    fn explain() {
        let (Some(home), Ok(query)) = (std::env::var_os("WISPLY_BENCH_HOME"), std::env::var("WISPLY_PEEK_CODE")) else {
            return;
        };
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").canonicalize().unwrap();
        let ix = crate::index::Index::open(std::path::Path::new(&home), &root).unwrap();
        let lex = Lex::build(&ix.db).unwrap();
        println!("terms {:?}", query_terms(&query));
        for (t, _) in query_terms(&query) {
            println!("  {t}: df={} syn={:?}", lex.names.get(&t).map_or(0, Vec::len), synonyms(&t));
        }
        for s in lex.search(&query).into_iter().flatten() {
            println!("{}:{} {} {}", s.path, s.line, s.kind, s.name);
        }
    }
}
