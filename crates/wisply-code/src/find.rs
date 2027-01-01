//! Which names fit a question in plain words.
//!
//! Every name is scored by its own words, the comment above it and the words of its body, and by how well the rest of
//! its file fits, because a question often says what the file is about and not what the function is called. The commits
//! that changed it say what it is for in the words of people, and the model finds what shares no word at all.
//!
//! The files are put in order first. Then the places of the answer go to the names that fit best, so a file that is
//! surely right shows many of them and one that may be right shows one.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use super::ask::{SECTION, Sym, is_test_path};
use super::history::{Past, Tally};
use super::model::{self, DIMS, Sum};
use super::read::spoken;
use super::words::{Term, joined, near, query_terms, split_ident, stem, synonyms, words_of};

const W_NAME: f32 = 3.0;
const W_PATH: f32 = 2.0;
const W_DOC: f32 = 2.0;
const W_SIG: f32 = 1.0;
const W_BAG: f32 = 0.5;
/// The path of a file and the comment at its top weigh this much against one name in it.
const W_TOP: f32 = 3.0;
const K: f32 = 1.2;
/// What a word is worth that the name, its comment or its path holds; one of the body alone stays below it.
pub(super) const SAID: f32 = W_DOC / (W_DOC + K);
/// How much a long file has to say more often what a short one says once.
const LONG_FILE: f32 = 0.6;
/// The best file lifts its names by this much.
const AROUND: f32 = 3.0;
/// A question of this many words wants a name to hold most of them; longer ones ask for less, shorter ones for more.
const EASY_WORDS: f32 = 6.0;
const STRICTEST: f32 = 2.0;
/// A word with a typo against the word itself, and one that means the same.
const TYPO: f32 = 0.7;
const SAME: f32 = 0.5;
/// An English word for a German one of the question.
const TOLD: f32 = 0.7;
/// What the commits say against what stands in the code, and how far such a word counts as met.
const PAST: f32 = 0.5;
const PAST_MET: f32 = 0.7;
/// The part of the model in the score; the words have the rest.
const MEANS: f32 = 0.3;
/// The part a name alone has in the order inside its file: a long body says much that its name does not mean.
const CALLED: f32 = 0.2;
/// What tests and built files lose with the model, as a power of what they lose with the words.
const MEANS_SCALE: f32 = 0.25;
const MODULE_SCALE: f32 = 0.3;
const TEST_SCALE: f32 = 0.05;
const BUILT_SCALE: f32 = 0.2;
/// A question asks for what is done, seldom for a number or a list.
const CONST_SCALE: f32 = 0.5;
const SIG_WORDS: usize = 16;
/// Two files of an answer have this many places for names together, and one file takes no more than `MOST_NAMES`.
const NAMES_OF_TWO: usize = 7;
const MOST_NAMES: usize = 16;
/// What a name in the last file of an answer loses against one in the first.
const LAST_FILE: f32 = 0.5;
/// Only the first name of a file may fit worse than this part of the best one.
const FLOOR: f32 = 0.1;
/// So many of the best names are looked at for each file of an answer.
const LOOK: usize = 50;
/// So many names are held in memory, about 2 KB each. The biggest projects seen have 60,000; what is over it is still
/// found by its exact name.
const MOST_HELD: usize = 120_000;
const MODULES: &[&str] = &["mod", "module", "namespace"];
const CONSTS: &[&str] = &["const", "static", "constant", "variable", "key", "field"];
const TEST_MODULES: &[&str] = &["test", "tests"];

/// Per word the entries that hold it, each with how much the word says about it (0 to 1).
type Postings = HashMap<String, Vec<(u32, f32)>>;
type Terms = HashMap<String, f32>;

pub(super) struct Doc {
    pub(super) sym: Sym,
    file: u32,
    scale: f32,
}

/// What the model says about every name, `DIMS` numbers each.
#[derive(Default)]
struct Ways {
    numbers: Vec<i8>,
    /// What makes the numbers of a name comparable with others; 0 without any.
    reach: Vec<f32>,
}

impl Ways {
    fn push(&mut self, way: &[u8]) {
        let long = way.iter().map(|b| f32::from(*b as i8).powi(2)).sum::<f32>().sqrt();
        self.reach.push(if way.len() == DIMS && long > 0.0 { 1.0 / long } else { 0.0 });
        self.numbers.extend(way.iter().map(|b| *b as i8).chain(std::iter::repeat(0)).take(DIMS));
    }

    /// How close every name is to a question, the closest one 1; nothing when none is.
    fn close(&self, asked: &Sum) -> Option<Vec<f32>> {
        let ways = self.numbers.as_chunks::<DIMS>().0.iter().zip(&self.reach);
        let mut close: Vec<f32> = ways.map(|(way, reach)| (model::along(way, asked) * reach).max(0.0)).collect();
        let closest = close.iter().copied().fold(0.0, f32::max);
        close.iter_mut().for_each(|c| *c /= closest);
        (closest > 0.0).then_some(close)
    }
}

pub struct Lex {
    pub(super) docs: Vec<Doc>,
    pub(super) names: Postings,
    files: Postings,
    file_count: usize,
    vocab: Vec<String>,
    past: Past,
    /// What the model says about all a name stands for, and about the name alone.
    ways: Ways,
    called: Ways,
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

    /// Adds to what the words themselves gave.
    fn lift(&mut self, at: u32, more: f32, met: f32) {
        let i = at as usize;
        if self.met[i] == 0.0 {
            self.touched.push(at);
        }
        self.value[i] += more;
        self.met[i] = self.met[i].max(met);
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

pub(super) fn is_test(sym: &Sym) -> bool {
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

/// The best names in order, no more than an answer of this many files looks at.
fn best(mut all: Vec<(f32, &Doc)>, files: usize) -> Vec<(f32, &Doc)> {
    let order = |a: &(f32, &Doc), b: &(f32, &Doc)| {
        let (x, y) = (&a.1.sym, &b.1.sym);
        let same = || (x.name.len(), &x.path, x.line).cmp(&(y.name.len(), &y.path, y.line));
        b.0.total_cmp(&a.0).then_with(same)
    };
    let look = LOOK * files;
    if all.len() > look {
        all.select_nth_unstable_by(look, order);
        all.truncate(look);
    }
    all.sort_by(order);
    all
}

/// The names of an answer, file by file, in the order they come. Every file has one, the other places go to the names
/// that fit best, a constant only when it fits much better than a function.
fn by_file<'a>(ranked: &[(f32, &'a Doc)], files: usize) -> Vec<Vec<&'a Sym>> {
    let mut found: Vec<Vec<(f32, &'a Sym)>> = Vec::new();
    for (score, sym) in ranked.iter().map(|(score, d)| (*score, &d.sym)) {
        match found.iter().position(|f| f[0].1.path == sym.path) {
            Some(i) if found[i].len() < MOST_NAMES && found[i].iter().all(|(_, s)| s.name != sym.name) => {
                found[i].push((score, sym));
            }
            None if found.len() < files => found.push(vec![(score, sym)]),
            _ => {}
        }
    }
    let floor = found.first().map_or(0.0, |f| f[0].0 * FLOOR);
    let worth = |i: usize, score: f32, sym: &Sym| {
        let kind = if CONSTS.contains(&sym.kind.as_str()) { CONST_SCALE } else { 1.0 };
        score * kind * (1.0 - LAST_FILE * i as f32 / found.len() as f32)
    };
    let mut others: Vec<(f32, usize, usize)> = Vec::new();
    for (i, file) in found.iter().enumerate() {
        let fits = file.iter().enumerate().skip(1).filter(|(_, (score, _))| *score >= floor);
        others.extend(fits.map(|(n, (score, sym))| (worth(i, *score, sym), i, n)));
    }
    others.sort_by(|a, b| b.0.total_cmp(&a.0));
    others.truncate((files * NAMES_OF_TWO).div_ceil(2).saturating_sub(found.len()));
    let shown = |i: usize, n: usize| n == 0 || others.iter().any(|(_, file, name)| (*file, *name) == (i, n));
    let names = |(i, file): (usize, Vec<(f32, &'a Sym)>)| {
        file.into_iter().enumerate().filter(|(n, _)| shown(i, *n)).map(|(_, (_, sym))| sym).collect()
    };
    found.into_iter().enumerate().map(names).collect()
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
        Lex::build_most(db, MOST_HELD)
    }

    /// Of a bigger map the first names of the code, then the headings.
    fn build_most(db: &Connection, most: usize) -> rusqlite::Result<Lex> {
        let all: i64 = db.query_row("select count(*) from symbols", [], |r| r.get(0))?;
        let mut q = db.prepare("select path, coalesce(head, '') from files")?;
        let tops: HashMap<String, String> =
            q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        let some = if all > most as i64 {
            format!("where id in (select id from symbols order by kind = '{SECTION}', id limit {most})")
        } else {
            String::new()
        };
        let mut q = db.prepare(&format!(
            "select id, path, name, low, kind, line, end_line, parent, sig, bag, doc, vec from symbols {some} order by id",
        ))?;
        let mut rows = q.query([])?;
        let mut read: Vec<Read> = Vec::new();
        let (mut ways, mut called) = (Ways::default(), Ways::default());
        let mut used: HashMap<String, u32> = HashMap::new();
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
            let (bag, doc, way) = (opt(9)?, opt(10)?, r.get::<_, Option<Vec<u8>>>(11)?.unwrap_or_default());
            ways.push(&way);
            let mut alone = [0.0; DIMS];
            model::add(&spoken(&sym.name), &mut alone);
            called.push(&model::packed(&alone));
            let (named, folders) = (split(&sym.name), split(without_ending(&sym.path)));
            let own = named.iter().chain(&folders).map(String::as_str).chain(doc.split_whitespace());
            for word in own.collect::<HashSet<&str>>() {
                if let Some(n) = used.get_mut(word) {
                    *n += 1;
                } else {
                    used.insert(word.to_string(), 1);
                }
            }
            read.push(Read { sym, bag, doc, named, folders });
        }
        let joined = joined(&used);
        let apart = |mut words: Vec<String>| {
            let parts: Vec<String> = words.iter().filter_map(|w| joined.get(w)).flatten().cloned().collect();
            words.extend(parts);
            words
        };
        let (mut docs, mut names): (Vec<Doc>, Postings) = (Vec::with_capacity(read.len()), HashMap::new());
        let (mut at, mut inside): (HashMap<String, u32>, Vec<Terms>) = (HashMap::new(), Vec::new());
        for Read { sym, bag, doc, named, folders } in read {
            let (named, folders, test) = (apart(named), apart(folders), is_test(&sym));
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
                * if MODULES.contains(&sym.kind.as_str()) { MODULE_SCALE } else { 1.0 }
                * if CONSTS.contains(&sym.kind.as_str()) { CONST_SCALE } else { 1.0 };
            if scale < 1.0 {
                ways.reach[docs.len()] *= scale.powf(MEANS_SCALE);
                called.reach[docs.len()] *= scale.powf(MEANS_SCALE);
            }
            docs.push(Doc { sym, file, scale });
        }
        let vocab = names.keys().cloned().collect();
        let file_count = inside.len();
        let mut known: Vec<HashMap<&str, Vec<u32>>> = vec![HashMap::new(); file_count];
        for (i, d) in docs.iter().enumerate() {
            known[d.file as usize].entry(d.sym.name.as_str()).or_default().push(i as u32);
        }
        let named = |file: u32, name: &str| known[file as usize].get(name).map_or(&[][..], Vec::as_slice);
        let past = Past::load(db, |path| at.get(path).copied(), named)?;
        drop(known);
        Ok(Lex { docs, names, files: weighed(inside), file_count, vocab, past, ways, called })
    }

    /// Whether the map has more names than fit in here.
    pub fn cut(&self) -> bool {
        self.docs.len() >= MOST_HELD
    }

    /// The names that fit best, one list for each of at most `files` files, the best file first.
    pub fn search(&self, text: &str, files_most: usize) -> Vec<Vec<&Sym>> {
        let terms = query_terms(text);
        let (mut score, mut cover) = (vec![0.0f32; self.docs.len()], vec![0.0f32; self.docs.len()]);
        let mut around = vec![0.0f32; self.file_count];
        let (mut names, mut files) = (Best::new(self.docs.len()), Best::new(self.file_count));
        let (mut past_names, mut past_files) = (Tally::new(self.docs.len()), Tally::new(self.file_count));
        let mut asked = 0.0f32;
        for Term { word: term, weight, english } in &terms {
            let known = self.names.get(term.as_str());
            let mut words: Vec<(&str, f32)> = vec![(term.as_str(), 1.0)];
            words.extend(english.iter().map(|e| (e.as_str(), TOLD)));
            if english.is_empty() {
                words.extend(synonyms(term).into_iter().map(|s| (s, SAME)));
            }
            if known.is_none() && english.is_empty() {
                words.extend(self.vocab.iter().filter(|v| near(term, v)).map(|v| (v.as_str(), TYPO)));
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
                let commits = self.past.saying(word);
                past_names.count(commits, &self.past.names);
                let rare = rarity(self.docs.len(), past_names.met()).min(most);
                if known.is_none() && word == term && past_names.met() > 0 {
                    rarest = rarest.max(rare);
                }
                past_names.take(|at, sure| names.lift(at, PAST * alike * rare * sure, PAST_MET * alike));
                past_files.count(commits, &self.past.files);
                let rare = rarity(self.file_count, past_files.met());
                past_files.take(|at, sure| files.lift(at, PAST * alike * rare * sure, PAST_MET * alike));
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
        for ((score, cover), d) in score.iter_mut().zip(&cover).zip(&self.docs) {
            if *score > 0.0 {
                let lift = 1.0 + AROUND * around[d.file as usize] / best_file;
                *score *= (cover / asked).powf(strict) * lift * d.scale;
            }
        }
        self.mean(text, &mut score);
        let ranked = score.iter().zip(&self.docs).filter(|(s, _)| **s > 0.0).map(|(s, d)| (*s, d));
        let (headings, code): (Vec<_>, Vec<_>) = ranked.partition(|(_, d)| d.sym.kind == SECTION);
        let (headings, code) = (best(headings, files_most), best(code, files_most));
        let mut out = by_file(&code, files_most);
        // Next to code only the headings that fit better than all of it, as one more line.
        let (floor, lines) = code.first().map_or((0.0, files_most), |(best, _)| (*best, 1));
        let better = headings.partition_point(|(s, _)| *s > floor);
        out.extend(by_file(&headings[..better], lines));
        out
    }

    /// Mixes what the model says into the score of the words. Alone it always finds something, so a question none of
    /// whose words is known stays without an answer.
    fn mean(&self, text: &str, score: &mut [f32]) {
        let most = score.iter().copied().fold(0.0, f32::max);
        let Some(asked) = model::asked(text).filter(|_| most > 0.0) else { return };
        score.iter_mut().for_each(|s| *s *= (1.0 - MEANS) / most);
        if let Some(close) = self.ways.close(&asked) {
            score.iter_mut().zip(close).for_each(|(s, close)| *s += MEANS * close);
        }
        if let Some(close) = self.called.close(&asked) {
            self.inside(score, &close);
        }
    }

    /// Puts the names of each file in a new order by how close they are themselves. The best one of a file gets the
    /// score the best one had, so the order of the files stays.
    fn inside(&self, score: &mut [f32], close: &[f32]) {
        let (mut before, mut after) = (vec![0.0f32; self.file_count], vec![0.0f32; self.file_count]);
        for ((s, close), d) in score.iter_mut().zip(close).zip(&self.docs).filter(|((s, _), _)| **s > 0.0) {
            let file = d.file as usize;
            before[file] = before[file].max(*s);
            *s = (1.0 - CALLED) * *s + CALLED * close;
            after[file] = after[file].max(*s);
        }
        for (s, d) in score.iter_mut().zip(&self.docs).filter(|(s, _)| **s > 0.0) {
            *s *= before[d.file as usize] / after[d.file as usize];
        }
    }
}

/// A name of the map with its words, before the joined ones are known.
struct Read {
    sym: Sym,
    bag: String,
    doc: String,
    named: Vec<String>,
    folders: Vec<String>,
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

    const FILES: usize = 8;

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
        lex.search(question, FILES).into_iter().flatten().map(|s| s.name.clone()).collect()
    }

    #[test]
    fn a_huge_map_gives_only_its_first_names_and_code_before_headings() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(crate::index::SCHEMA).unwrap();
        for (i, kind) in [SECTION, "function", SECTION, "function", "function"].iter().enumerate() {
            let sql = "insert into symbols(path, name, low, kind, line, end_line) values ('a.rs', ?1, ?1, ?2, 1, 2)";
            db.execute(sql, params![format!("name{i}"), kind]).unwrap();
        }
        let held = |most| -> Vec<String> {
            Lex::build_most(&db, most).unwrap().docs.into_iter().map(|d| d.sym.name).collect()
        };
        assert_eq!(held(5).len(), 5);
        assert_eq!(held(4), ["name0", "name1", "name3", "name4"]);
        assert_eq!(held(2), ["name1", "name3"]);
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
        assert!(lex.search("zzzz", FILES).is_empty() && lex.search("", FILES).is_empty());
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
        let found = lex.search("cut the scenes of a video into frames", FILES);
        assert_eq!(found[0][0].path, "src/video/scenes.rs");
        assert_eq!(found[0].iter().take(3).map(|s| s.name.as_str()).collect::<Vec<_>>(), ["cut", "scenes", "video"]);
        assert_eq!(found[0].iter().filter(|s| s.name == "cut").count(), 1, "the same name counts once");
        assert_eq!((found.len(), found[1][0].path.as_str()), (2, "src/text.rs"));
    }

    #[test]
    fn the_places_of_an_answer_go_to_the_names_that_fit_best() {
        let numbered = |path: &'static str, word: &str, n: usize| -> Vec<(&'static str, String)> {
            (0..n).map(|i| (path, format!("{word}{}", "abcdefghijklmnopqrstuvwxyz".split_at(i + 1).0))).collect()
        };
        let mut defs = numbered("src/scene.rs", "cut_scene_", 20);
        defs.extend(numbered("src/other.rs", "scene_", 20));
        let defs: Vec<_> = defs.iter().map(|(path, name)| (*path, name.as_str(), "function", "")).collect();
        let lex = lex_of(&defs);
        let shown = |files| lex.search("cut a scene", files).iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(shown(1), [4]);
        assert_eq!(shown(2).iter().sum::<usize>(), 7);
        let many = shown(8);
        assert!(many[0] == MOST_NAMES && many[1] >= 1 && many.iter().sum::<usize>() <= 28, "{many:?}");
    }

    #[test]
    fn the_places_go_to_functions_before_constants() {
        let names: Vec<String> = ('a'..='j').map(|c| format!("SCENE_{c}{c}")).collect();
        let mut defs: Vec<_> = names.iter().map(|n| ("src/scene.rs", n.as_str(), "const", "cut")).collect();
        defs.extend(["cut_scene", "scene_end"].map(|n| ("src/scene.rs", n, "function", "")));
        let found = lex_of(&defs).search("cut a scene", 1)[0].iter().map(|s| s.kind.clone()).collect::<Vec<_>>();
        assert_eq!(found.iter().filter(|k| *k == "function").count(), 2, "{found:?}");
    }

    #[test]
    fn a_constant_stands_behind_the_function_that_does_it() {
        let lex = lex_of(&[
            ("src/text.rs", "LINE_CHARS", "const", ""),
            ("src/text.rs", "cut_line", "function", "chars longer"),
        ]);
        assert_eq!(names(&lex, "where is a line cut to its chars")[0], "cut_line");
    }

    #[test]
    fn a_heading_comes_along_only_when_it_fits_better_than_the_code() {
        let code = ("src/lib.rs", "sign", "function", "release");
        let heading = |name| ("docs/release.md", name, SECTION, "");
        let paths = |lex: &Lex, q: &str| lex.search(q, FILES).iter().map(|f| f[0].path.clone()).collect::<Vec<_>>();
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
        for Term { word: t, .. } in query_terms(&query) {
            println!("  {t}: df={} syn={:?}", lex.names.get(&t).map_or(0, Vec::len), synonyms(&t));
        }
        for s in lex.search(&query, FILES).into_iter().flatten() {
            println!("{}:{} {} {}", s.path, s.line, s.kind, s.name);
        }
    }
}
