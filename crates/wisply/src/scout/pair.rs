//! Two cheap helpers answer the same question side by side. As soon as the first one is done, a third one looks whether
//! the code of its answer does what the question asks; when it fits, nobody waits long for the other one. When both
//! name the same place, what only one of them found is added. That alone proves nothing: on a hard question both take
//! the same place that is only near, and the look finds most of these. In doubt a second answer that differs gets the
//! same look. When that settles nothing, the places of both go out together. A stronger helper decided such a question
//! before: on 44 hard ones it found 51 instead of 49 of 62 places, at four times the price.
//!
//! A question that asks for several things is another case: both helpers are right and still name different places first,
//! which looks like a quarrel. There each looks for one of the things, the places of both go together, the check looks
//! whether each thing has one, and the first helper mends what is missing.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use super::ask::{self, Check, Quest, Talked, Verdict};
use super::check::{self, PLACES_MAX, Said};
use super::search::Search;

/// Of so many places, the most important ones first, one has to be the same.
const FIRST: usize = 2;
/// The check gets the code of so many places of an answer.
const LOOKED_AT: usize = 4;
/// How a helper names code it did not read as missing, against its rules.
const UNREAD: [&str; 4] = ["not read", "not shown", "not seen", "unread"];
/// Every helper stops at the end of the question by itself; this long after it none will say anything more.
const GRACE: Duration = Duration::from_secs(2);
/// So long the first answer to a question with several things waits for the second one, which has the other half.
const PARTNER_WAIT: Duration = Duration::from_secs(12);
/// So long an answer that fits waits for the other one: of a hundred pairs eight differ, and half of these hold a wrong
/// answer that looks right.
const OTHER_WAIT: Duration = Duration::from_secs(1);

pub struct Pair {
    pub said: Said,
    pub search: Search,
    /// How it was settled, for the log.
    pub how: &'static str,
}

/// What one helper found, checked against the files.
struct Found {
    said: Said,
    talked: Talked,
    /// It speaks of a file nobody opened.
    guessed: bool,
}

impl Found {
    /// Worth a second look; anything else needs the other answer first.
    fn good(&self) -> bool {
        self.said.whole() && !self.guessed
    }

    fn alone(self, how: &'static str) -> Pair {
        Pair { said: self.said, search: self.talked.search, how }
    }

    fn with(self, other: Self, how: &'static str) -> Pair {
        Pair { said: merged(self.said, other.said), search: self.talked.search, how }
    }
}

type Reply = Result<Option<Box<Found>>, String>;

fn same(one: &check::Place, two: &check::Place) -> bool {
    one.path == two.path && one.start <= two.end && two.start <= one.end
}

/// Both name the same place among their first ones, and neither misses a part of the answer. When one only did not read
/// some code, their very first place has to be the same.
fn agree(one: &Said, two: &Said) -> bool {
    let misses = |said: &Said| !said.missing.is_empty() && !UNREAD.iter().any(|word| said.missing.contains(word));
    if misses(one) || misses(two) {
        return false;
    }
    let count = if one.missing.is_empty() && two.missing.is_empty() { FIRST } else { 1 };
    one.places.iter().take(count).any(|p| two.places.iter().take(count).any(|o| same(p, o)))
}

/// The answer that misses nothing, with the places only the other one has below its own.
fn merged(one: Said, two: Said) -> Said {
    let weak = one.places.is_empty() || (!one.missing.is_empty() && two.missing.is_empty());
    let (mut said, other) = if weak && !two.places.is_empty() { (two, one) } else { (one, two) };
    for place in other.places {
        if said.places.len() < PLACES_MAX && !said.places.iter().any(|o| same(o, &place)) {
            said.places.push(place);
        }
    }
    said.dropped += other.dropped;
    said
}

/// Both answers to a question that asks for several things. The sentence of the second one stands behind that of the
/// first when it has a place of its own, or its places would come without a word.
fn both_parts(one: &Said, two: &Said) -> Said {
    let new = two.places.iter().any(|place| !one.places.iter().any(|o| same(o, place)));
    let mut all = merged(one.clone(), two.clone());
    if new && !one.answer.is_empty() && !two.answer.is_empty() {
        all.answer = format!("{} {}", one.answer.trim_end(), two.answer);
    }
    all
}

fn find(quest: &Quest, end: &str) -> Reply {
    let Some(talked) = ask::converse(quest, end)? else { return Ok(None) };
    let said = check::verify(&talked.answer, &quest.place.root, Some(&talked.search));
    let guessed = talked.search.unread(&said.answer);
    Ok(Some(Box::new(Found { said, talked, guessed })))
}

/// What the threads of a question tell the one that waits.
enum News {
    Answer(Reply),
    Looked(Verdict, Option<Check>),
}

/// Starts both helpers. Nobody waits for the one that is not needed, so their threads stand on their own.
fn both(quest: &Arc<Quest>, tell: &mpsc::Sender<News>) {
    for end in ask::ENDS {
        let (quest, tell) = (Arc::clone(quest), tell.clone());
        thread::spawn(move || tell.send(News::Answer(find(&quest, end))).is_ok());
    }
}

/// Lets the third helper look whether the code of an answer does what the question asks.
fn look_at(quest: &Arc<Quest>, check: Option<Check>, found: &mut Found, tell: &mpsc::Sender<News>) {
    let search = &mut found.talked.search;
    let places = found.said.places.iter().take(LOOKED_AT);
    let code: Vec<String> = places.filter_map(|p| search.excerpt(&p.path, p.start, p.end)).collect();
    let (quest, answer, tell) = (Arc::clone(quest), found.talked.answer.clone(), tell.clone());
    thread::spawn(move || {
        let mut check = check.or_else(|| Check::start(&quest));
        let ask = |check: &mut Check| check.ask(&quest.question, &answer, &code.join("\n\n"), false, quest.until);
        let verdict = check.as_mut().map_or(Verdict::Open, ask);
        tell.send(News::Looked(verdict, check)).is_ok()
    });
}

/// Puts the answers to a question with several things together and lets the first helper mend what the check misses.
fn parts(quest: &Quest, mut one: Found, two: Option<Found>) -> Pair {
    let mut said = two.as_ref().map_or_else(|| one.said.clone(), |two| both_parts(&one.said, &two.said));
    let guessed = one.guessed || two.as_ref().is_some_and(|two| two.guessed);
    let doubt = if !said.whole() {
        Some(format!("no place yet for: {}", if said.missing.is_empty() { "the question" } else { &said.missing }))
    } else if guessed {
        Some("an answer speaks of a file nobody opened".to_string())
    } else {
        let search = &mut one.talked.search;
        let code: Vec<String> = said.places.iter().filter_map(|p| search.excerpt(&p.path, p.start, p.end)).collect();
        let answer = format!("ANSWER: {}\nPLACES:\n{}", said.answer, check::places_text(&said, PLACES_MAX));
        let ask = |mut check: Check| check.ask(&quest.question, &answer, &code.join("\n\n"), true, quest.until);
        Check::start(quest).map_or(Verdict::Open, ask).why()
    };
    let Some(doubt) = doubt else {
        return Pair { said, search: one.talked.search, how: "parts" };
    };
    let other = two.as_ref().map_or("", |two| two.talked.answer.as_str());
    if let Some(answer) = one.talked.again(quest, other, &doubt) {
        let mended = check::verify(&answer, &quest.place.root, Some(&one.talked.search));
        if !mended.places.is_empty() {
            said = merged(mended, said);
        }
    }
    Pair { said, search: one.talked.search, how: "mended" }
}

/// Asks the helpers until one answer holds; `Ok(None)` when none of them gave an answer this way. Who still works then
/// is stopped by `Quest::end`.
pub(super) fn run(quest: &Arc<Quest>) -> Result<Option<Pair>, String> {
    let (tell, told) = mpsc::channel();
    both(quest, &tell);
    let left = || quest.until.saturating_duration_since(Instant::now()) + GRACE;
    let next = |wait: Duration| told.recv_timeout(wait).map_err(|_| "a helper thread stopped".to_string());
    let answer = || match next(left())? {
        News::Answer(reply) => reply,
        News::Looked(..) => Ok(None),
    };
    let mut one = match answer() {
        Ok(Some(one)) => one,
        nothing => {
            return match answer() {
                Ok(Some(two)) => Ok(Some(two.alone("one answer"))),
                other => nothing.and(other).map(|_| None),
            };
        }
    };
    if one.talked.several {
        let two = match told.recv_timeout(PARTNER_WAIT.min(left())) {
            Ok(News::Answer(Ok(two))) => two,
            _ => None,
        };
        return Ok(Some(parts(quest, *one, two.map(|two| *two))));
    }
    let (mut second, mut check, mut doubted) = (None, None, false);
    let mut looked = !one.good();
    if !looked {
        look_at(quest, None, &mut one, &tell);
    }
    while second.is_none() || !looked {
        match next(left()) {
            Ok(News::Answer(Ok(Some(two)))) => second = Some(two),
            Ok(News::Looked(Verdict::Fits, _)) => {
                let late = || match told.recv_timeout(OTHER_WAIT) {
                    Ok(News::Answer(Ok(two))) => two,
                    _ => None,
                };
                match second.or_else(late) {
                    Some(two) if !two.guessed && agree(&one.said, &two.said) => {
                        return Ok(Some(one.with(*two, "fits")));
                    }
                    Some(two) if two.good() => second = Some(two),
                    _ => return Ok(Some(one.alone("fits"))),
                }
                looked = true;
            }
            Ok(News::Looked(verdict, by)) => {
                (check, looked) = (by, true);
                doubted = verdict.why().is_some();
            }
            Ok(News::Answer(_)) | Err(_) => return Ok(Some(one.alone("one answer"))),
        }
    }
    let Some(mut two) = second else { return Ok(Some(one.alone("one answer"))) };
    let agreed = agree(&one.said, &two.said);
    if two.good() && (!one.good() || (doubted && !agreed)) {
        look_at(quest, check, &mut two, &tell);
        if let Ok(News::Looked(Verdict::Fits, _)) = next(left()) {
            return Ok(Some(two.alone("second fits")));
        }
    }
    Ok(Some(one.with(*two, if agreed { "agreed" } else { "both" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(places: &[(&str, usize, usize)], missing: &str) -> Said {
        let place = |(path, start, end): &(&str, usize, usize)| check::Place {
            path: (*path).to_string(),
            start: *start,
            end: *end,
            what: String::new(),
        };
        Said { places: places.iter().map(place).collect(), missing: missing.to_string(), ..Said::default() }
    }

    #[test]
    fn helpers_agree_on_one_of_the_first_places() {
        let one = said(&[("a.rs", 1, 9), ("b.rs", 5, 5), ("c.rs", 1, 2)], "");
        assert!(agree(&one, &said(&[("d.rs", 1, 2), ("b.rs", 1, 8)], "")));
        assert!(!agree(&one, &said(&[("d.rs", 1, 2), ("b.rs", 6, 8)], "")), "beside it is another place");
        assert!(!agree(&one, &said(&[("c.rs", 1, 2)], "")), "the third place is a side note");
        assert!(!agree(&one, &said(&[("a.rs", 1, 9)], "the limit")));
        assert!(agree(&one, &said(&[("a.rs", 1, 9)], "the body of `score` was not read")));
        assert!(!agree(&one, &said(&[("b.rs", 5, 5)], "`score` was not read")), "their first places differ");
        assert!(!agree(&one, &said(&[], "")));
    }

    #[test]
    fn an_answer_about_a_file_nobody_opened_is_a_guess() {
        let root = std::env::temp_dir().join(format!("wisply-guess-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.rs"), "pub fn put_script() -> usize {\n    let mode = 755;\n    mode\n}\n")
            .unwrap();
        std::fs::write(root.join("b.rs"), "pub fn other() -> usize {\n    let old = 7;\n    old\n}\n").unwrap();
        let mut search = Search::new(&root, "").unwrap();
        assert!(search.unread("The `put_script` function in a.rs writes it."));
        assert!(!search.unread("It is set in c.rs, see README.md; put_script does it."), "they are no code files here");
        search.turn();
        search.look(&["a.rs:1-4"]);
        assert!(!search.unread("a.rs"), "it was shown now");
        let excerpt = search.excerpt("b.rs", 2, 2).unwrap();
        assert!(excerpt.starts_with("== b.rs:1-4\n") && excerpt.contains("let old = 7;"), "{excerpt}");
        assert_eq!(search.excerpt("c.rs", 1, 2), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn several_things_keep_the_places_and_words_of_both() {
        let says = |answer: &str, mut it: Said| {
            it.answer = answer.into();
            it
        };
        let one = says("Tokens are in a.", said(&[("a.rs", 1, 9)], ""));
        let two = says("Scores are in b.", said(&[("b.rs", 5, 5), ("a.rs", 2, 3)], ""));
        let all = both_parts(&one, &two);
        assert_eq!((all.places.len(), all.answer.as_str()), (2, "Tokens are in a. Scores are in b."));
        let near = says("Also a.", said(&[("a.rs", 4, 5)], ""));
        assert_eq!(both_parts(&one, &near).answer, "Tokens are in a.", "it adds no place");
        assert!(!both_parts(&said(&[("a.rs", 1, 2)], "b"), &said(&[("c.rs", 1, 2)], "d")).whole(), "both miss a part");
        assert!(both_parts(&said(&[("a.rs", 1, 2)], "b"), &said(&[("b.rs", 1, 2)], "")).whole());
    }

    #[test]
    fn the_places_of_both_helpers_go_together() {
        let whole = said(&[("a.rs", 1, 9)], "");
        let part = said(&[("a.rs", 3, 4), ("b.rs", 5, 5)], "the limit");
        let all = merged(part.clone(), whole.clone());
        assert_eq!(all, said(&[("a.rs", 1, 9), ("b.rs", 5, 5)], ""));
        assert_eq!(merged(said(&[], ""), part.clone()), part);
        assert_eq!(merged(whole.clone(), said(&[], "all of it")), whole);
        let many: Vec<_> = (0..9).map(|i| ("c.rs", i * 10 + 1, i * 10 + 2)).collect();
        assert_eq!(merged(whole, said(&many, "")).places.len(), PLACES_MAX);
    }
}
