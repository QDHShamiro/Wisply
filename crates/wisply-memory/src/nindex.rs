use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};

use rusqlite::Connection;

use super::expand::{near, parts, stem_word, variants, wide};
use super::text::stop_word;

const BODY_TERMS: usize = 220;
const MAX_WORD: usize = 32;
const MIN_WORD: usize = 2;
const TITLE_W: f32 = 3.0;
const BODY_W: f32 = 0.5;
const BODY_CAP: u8 = 4;
const K1: f32 = 1.2;
const B: f32 = 0.85;
const WIDE_W: f32 = 0.85;
/// So many notes at most have a word that is also looked up in the wide list.
const RARE: usize = 3;
const VARIANT_W: f32 = 0.85;
const PART_W: f32 = 0.7;
const PREFIX_W: f32 = 0.6;
const FUZZY_W: f32 = 0.7;
const PREFIX_FROM: usize = 5;
const PREFIX_MAX: usize = 6;
const FUZZY_MAX: usize = 3;
const REBUILD_DEAD: f32 = 0.25;
const BODY_COVER: f32 = 0.75;

/// One note a word is in: the note's place, whether its title has the word and how often its text does (up to
/// `BODY_CAP`), in 28, 1 and 3 bits. There are millions of these.
#[derive(Clone, Copy)]
struct Post(u32);

impl Post {
    fn new(doc: u32, title: u8, body: u8) -> Post {
        Post(doc << 4 | u32::from(title.min(1)) << 3 | u32::from(body.min(BODY_CAP)))
    }

    fn doc(self) -> u32 {
        self.0 >> 4
    }

    fn title(self) -> bool {
        self.0 & 8 != 0
    }

    fn body(self) -> u8 {
        (self.0 & 7) as u8
    }
}

struct Meta {
    id: i64,
    project: Box<str>,
    user: bool,
    updated: f64,
    len: f32,
    alive: bool,
}

#[derive(Default)]
pub(crate) struct NoteIndex {
    meta: Vec<Meta>,
    slot: HashMap<i64, u32>,
    post: HashMap<Arc<str>, Vec<Post>>,
    /// All words in order, the new ones still in `fresh`.
    sorted: Vec<Arc<str>>,
    fresh: Vec<Arc<str>>,
    alive: usize,
    total_len: f64,
    synced: f64,
    fuzzy: Mutex<HashMap<String, Vec<String>>>,
}

pub(crate) struct Lexical {
    pub id: i64,
    pub score: f32,
    pub cover: f64,
    pub project: String,
    pub user: bool,
    pub updated: f64,
}

static SHARED: LazyLock<Mutex<HashMap<PathBuf, Arc<RwLock<NoteIndex>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn shared(key: &Path) -> Arc<RwLock<NoteIndex>> {
    let mut all = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    all.entry(key.to_path_buf()).or_default().clone()
}

fn words(text: &str, mut each: impl FnMut(String)) {
    let mut word = String::new();
    let flush = |word: &mut String, each: &mut dyn FnMut(String)| {
        if word.chars().count() >= MIN_WORD && word.len() <= MAX_WORD {
            let low = word.to_lowercase();
            if !stop_word(&low) {
                let mut parts = Vec::new();
                let mut start = 0;
                let chars: Vec<(usize, char)> = word.char_indices().collect();
                for w in chars.windows(2) {
                    if w[0].1.is_lowercase() && w[1].1.is_uppercase() {
                        parts.push(&word[start..w[1].0]);
                        start = w[1].0;
                    }
                }
                if !parts.is_empty() {
                    parts.push(&word[start..]);
                    for p in parts.iter().filter(|p| p.chars().count() >= 3) {
                        each(stem_word(&p.to_lowercase()));
                    }
                }
                each(stem_word(&low));
            }
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else {
            flush(&mut word, &mut each);
        }
    }
    flush(&mut word, &mut each);
    for v in super::rank::versions(text) {
        each(stem_word(&v));
    }
}

impl NoteIndex {
    pub(crate) fn ready(&self) -> bool {
        self.alive > 0
    }

    fn put(&mut self, id: i64, project: &str, user: bool, updated: f64, title: &str, body: &str) {
        if let Some(old) = self.slot.remove(&id)
            && let Some(m) = self.meta.get_mut(old as usize)
            && m.alive
        {
            m.alive = false;
            self.alive -= 1;
            self.total_len -= f64::from(m.len);
        }
        let mut counts: HashMap<String, (u8, u8)> = HashMap::new();
        words(title, |w| counts.entry(w).or_default().0 = 1);
        words(project, |w| counts.entry(w).or_default().0 = 1);
        let mut seen_body = 0;
        words(body, |w| {
            if let Some(c) = counts.get_mut(&w) {
                c.1 = c.1.saturating_add(1).min(BODY_CAP);
            } else if seen_body < BODY_TERMS {
                seen_body += 1;
                counts.insert(w, (0, 1));
            }
        });
        let doc = self.meta.len() as u32;
        let len = counts.len().max(1) as f32;
        for (w, (title, body)) in counts {
            let post = Post::new(doc, title, body);
            if let Some(list) = self.post.get_mut(w.as_str()) {
                list.push(post);
            } else {
                let word: Arc<str> = w.into();
                self.fresh.push(word.clone());
                self.post.insert(word, vec![post]);
            }
        }
        self.meta.push(Meta { id, project: project.into(), user, updated, len, alive: true });
        self.slot.insert(id, doc);
        self.alive += 1;
        self.total_len += f64::from(len);
        if updated > self.synced {
            self.synced = updated;
        }
    }

    pub(crate) fn sync(&mut self, db: &Connection) -> rusqlite::Result<()> {
        let rebuild = self.meta.len() as f32 > 64.0
            && (self.meta.len() - self.alive) as f32 > REBUILD_DEAD * self.meta.len() as f32;
        if rebuild {
            *self = NoteIndex::default();
        }
        let first = self.meta.is_empty();
        {
            let mut stmt = db.prepare_cached(
                "select id, project, source, title, body, updated from notes where updated >= ?1 order by updated",
            )?;
            let mut rows = stmt.query([self.synced])?;
            while let Some(r) = rows.next()? {
                let id: i64 = r.get(0)?;
                let updated: f64 = r.get::<_, Option<f64>>(5)?.unwrap_or(0.0);
                if self.slot.get(&id).is_some_and(|s| self.meta[*s as usize].updated == updated) {
                    continue;
                }
                let text = |i: usize| r.get::<_, Option<String>>(i).map(Option::unwrap_or_default);
                let source = text(2)?;
                self.put(id, &text(1)?, source == "user", updated, &text(3)?, &text(4)?);
            }
        }
        let have: i64 = db.query_row("select count(*) from notes", [], |r| r.get(0))?;
        if have as usize != self.alive {
            let mut stmt = db.prepare_cached("select id from notes")?;
            let live: HashSet<i64> = stmt.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
            let gone: Vec<i64> = self.slot.keys().filter(|id| !live.contains(id)).copied().collect();
            for id in gone {
                if let Some(s) = self.slot.remove(&id)
                    && let Some(m) = self.meta.get_mut(s as usize)
                {
                    m.alive = false;
                    self.alive -= 1;
                    self.total_len -= f64::from(m.len);
                }
            }
            let missing: Vec<i64> = live.into_iter().filter(|id| !self.slot.contains_key(id)).collect();
            for id in missing {
                let row =
                    db.query_row("select project, source, title, body, updated from notes where id = ?1", [id], |r| {
                        Ok((
                            r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                            r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                            r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                            r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                            r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                        ))
                    });
                if let Ok((project, source, title, body, updated)) = row {
                    self.put(id, &project, source == "user", updated, &title, &body);
                }
            }
        }
        if first {
            self.post.values_mut().for_each(Vec::shrink_to_fit);
            self.meta.shrink_to_fit();
        }
        Ok(())
    }

    /// Puts the new words in their place. The old ones are in order already, which this sort uses.
    pub(crate) fn prepare(&mut self) {
        if !self.fresh.is_empty() {
            self.sorted.reserve_exact(self.fresh.len());
            self.sorted.append(&mut self.fresh);
            self.fresh = Vec::new();
            self.sorted.sort();
            self.fuzzy = Mutex::default();
        }
    }

    pub(crate) fn members(&self, terms: &[String]) -> Vec<Vec<(String, f32)>> {
        terms
            .iter()
            .map(|t| {
                let key = stem_word(t);
                let mut group: Vec<(String, f32)> = vec![(key.clone(), 1.0)];
                let mut add = |word: &str, weight: f32| {
                    let s = stem_word(word);
                    if !group.iter().any(|(g, _)| *g == s) {
                        group.push((s, weight));
                    }
                };
                for v in variants(t) {
                    add(v, VARIANT_W);
                }
                // Everyday words from the wide list only where the notes hardly have the word itself.
                let rare = |word: &str| self.post.get(word).map_or(0, |list| list.len()) <= RARE;
                if rare(&key) {
                    wide(t).into_iter().for_each(|v| add(v, WIDE_W));
                }
                for p in parts(t) {
                    if rare(&stem_word(&p)) {
                        wide(&p).into_iter().for_each(|v| add(v, PART_W * WIDE_W));
                    }
                    add(&p, PART_W);
                    for v in variants(&p) {
                        add(v, PART_W * VARIANT_W);
                    }
                }
                if key.chars().count() >= PREFIX_FROM {
                    let at = self.sorted.partition_point(|v| &**v < key.as_str());
                    group.extend(
                        self.sorted[at..]
                            .iter()
                            .take_while(|v| v.starts_with(&key))
                            .filter(|v| v.as_ref() != key.as_str())
                            .take(PREFIX_MAX)
                            .map(|v| (v.to_string(), PREFIX_W)),
                    );
                }
                if !self.post.contains_key(key.as_str()) {
                    group.extend(self.neighbours(&key).into_iter().map(|v| (v, FUZZY_W)));
                }
                group
            })
            .collect()
    }

    fn neighbours(&self, key: &str) -> Vec<String> {
        let mut cache = self.fuzzy.lock().unwrap_or_else(PoisonError::into_inner);
        cache
            .entry(key.to_string())
            .or_insert_with(|| {
                self.sorted.iter().filter(|v| near(key, v)).take(FUZZY_MAX).map(|v| v.to_string()).collect()
            })
            .clone()
    }

    fn mask(&self, set: &HashSet<i64>) -> Vec<bool> {
        let mut keep = vec![false; self.meta.len()];
        for d in set.iter().filter_map(|id| self.slot.get(id)) {
            keep[*d as usize] = true;
        }
        keep
    }

    pub(crate) fn search(
        &self,
        groups: &[Vec<(String, f32)>],
        limit: usize,
        only: Option<&HashSet<i64>>,
    ) -> Vec<Lexical> {
        let n = self.meta.len();
        if n == 0 || groups.is_empty() {
            return Vec::new();
        }
        let mask = only.map(|set| self.mask(set));
        let avg = (self.total_len / self.alive.max(1) as f64) as f32;
        let alive = self.alive as f32;
        let (mut total, mut cover) = (vec![0.0f32; n], vec![0.0f32; n]);
        let (mut best, mut cov) = (vec![0.0f32; n], vec![0.0f32; n]);
        let mut touched: Vec<u32> = Vec::new();
        let mut any: Vec<u32> = Vec::new();
        for g in groups {
            for (term, mult) in g {
                let Some(list) = self.post.get(term.as_str()) else { continue };
                let idf = (1.0 + (alive - list.len() as f32 + 0.5) / (list.len() as f32 + 0.5)).ln();
                for p in list {
                    let d = p.doc() as usize;
                    let m = &self.meta[d];
                    if !m.alive || mask.as_ref().is_some_and(|keep| !keep[d]) {
                        continue;
                    }
                    let w = f32::from(u8::from(p.title())) * TITLE_W + f32::from(p.body()) * BODY_W;
                    let tf = w * (K1 + 1.0) / (w + K1 * (1.0 - B + B * m.len / avg));
                    let val = idf * tf * mult;
                    let c = mult * if p.title() { 1.0 } else { BODY_COVER };
                    if best[d] == 0.0 && cov[d] == 0.0 {
                        touched.push(p.doc());
                    }
                    if val > best[d] {
                        best[d] = val;
                    }
                    if c > cov[d] {
                        cov[d] = c;
                    }
                }
            }
            for d in touched.drain(..) {
                let d = d as usize;
                if total[d] == 0.0 && cover[d] == 0.0 {
                    any.push(d as u32);
                }
                total[d] += best[d];
                cover[d] += cov[d];
                best[d] = 0.0;
                cov[d] = 0.0;
            }
        }
        let count = groups.len() as f32;
        let mut ranked: Vec<(f32, u32)> = any.iter().map(|d| (total[*d as usize], *d)).collect();
        ranked.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        ranked.truncate(limit);
        let top = ranked.first().map_or(1.0, |r| r.0).max(f32::MIN_POSITIVE);
        ranked
            .into_iter()
            .map(|(s, d)| {
                let m = &self.meta[d as usize];
                Lexical {
                    id: m.id,
                    score: s / top,
                    cover: f64::from((cover[d as usize] / count).min(1.0)),
                    project: m.project.to_string(),
                    user: m.user,
                    updated: m.updated,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::store::{NewNote, Store};
    use super::NoteIndex;

    fn put(s: &mut Store, project: &str, title: &str, body: &str) -> i64 {
        let new = NewNote { project, kind: "fact", title, body, source: "user", session: "s" };
        s.add_note(&new).unwrap().unwrap()
    }

    #[test]
    fn words_synonyms_typos_and_changes_are_found_in_memory() {
        let dir = std::env::temp_dir().join(format!("nidx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(&dir).unwrap();
        let a = put(&mut s, "Echora", "Voice prewarming on startup", "The model warms up before the first request");
        let b = put(&mut s, "Architect", "Slime farm water fix", "");
        put(&mut s, "Other", "Deploy with ship.sh", "unrelated body about hoppers");
        let top = |s: &mut Store, q: &str| s.search(q, "", 3, None, 0.0).unwrap().first().map(|h| h.note.id);
        assert_eq!(top(&mut s, "echora voise prewarm"), Some(a));
        assert_eq!(top(&mut s, "slime farm wasser"), Some(b));
        assert_eq!(top(&mut s, "architect"), Some(b));
        let c = put(&mut s, "Echora", "Fresh note about hoppers", "");
        assert_eq!(top(&mut s, "fresh hoppers"), Some(c));
        assert_eq!(s.forget(c).unwrap(), Ok(1));
        assert_ne!(top(&mut s, "fresh hoppers"), Some(c));
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn new_words_join_the_ordered_list_once() {
        let mut index = NoteIndex::default();
        index.put(1, "p", true, 1.0, "zebra apple", "mango");
        index.prepare();
        index.put(2, "p", true, 2.0, "apple berry", "zebra zebra zebra zebra zebra zebra");
        index.prepare();
        let words: Vec<&str> = index.sorted.iter().map(|w| &**w).collect();
        let mut keys: Vec<&str> = index.post.keys().map(|w| &**w).collect();
        keys.sort_unstable();
        assert_eq!(words, keys);
        assert!(index.fresh.is_empty() && words.len() >= 4);
        let post = index.post[super::stem_word("zebra").as_str()][1];
        assert_eq!((post.doc(), post.title(), post.body()), (1, false, super::BODY_CAP));
    }

    #[test]
    fn german_questions_reach_english_notes() {
        let dir = std::env::temp_dir().join(format!("nidx-cross-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Store::open(&dir).unwrap();
        let backup = put(&mut s, "Shopkeep", "Database backup runs weekly", "The dump lands on the second disk");
        let keys = put(&mut s, "Shopkeep", "Keyboard shortcut opens the search window", "");
        let refund = put(&mut s, "Shopkeep", "Refund rules", "Payments are refunded within 14 days");
        put(&mut s, "Shopkeep", "Fenster putzen am Samstag", "");
        put(&mut s, "Other", "Deploy with ship.sh", "unrelated body about hoppers");
        let top = |s: &mut Store, q: &str| s.search(q, "", 3, None, 0.0).unwrap().first().map(|h| h.note.id);
        assert_eq!(top(&mut s, "Datenbanksicherung wöchentlich"), Some(backup));
        assert_eq!(top(&mut s, "Tastenkürzel Suchfenster"), Some(keys));
        assert_eq!(top(&mut s, "Zahlungen erstattet"), Some(refund));
        assert_eq!(top(&mut s, "wann wird die Zahlung erstattet"), Some(refund));
        drop(s);
        let _ = fs::remove_dir_all(&dir);
    }
}
