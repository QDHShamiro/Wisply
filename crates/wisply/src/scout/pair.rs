//! Two cheap helpers answer the same question side by side. A place both name is right nearly always, and what only one
//! of them found is added. Where they differ the question can be read in two ways or its place is hard to see, and where
//! an answer speaks of a file nobody opened it is a guess. Then a stronger helper decides, with both answers and their
//! code before it: that costs ten times as much, and few questions need it.

use std::thread;

use super::ask::{self, Quest, Talked};
use super::check::{self, PLACES_MAX, Said};
use super::search::Search;
use crate::job::helper::Seen;

const CHEAP: &str = "haiku";
const STRONG: &str = "sonnet";
/// Of so many places, the most important ones first, one has to be the same.
const FIRST: usize = 2;
/// Of each answer the stronger helper gets the code of so many places.
const JUDGED: usize = 4;

pub struct Pair {
    pub said: Said,
    pub seen: Seen,
    pub search: Search,
    /// The helpers that answered, as the last line of the reply names them.
    pub model: String,
}

fn same(one: &check::Place, two: &check::Place) -> bool {
    one.path == two.path && one.start <= two.end && two.start <= one.end
}

/// Both name the same place among their first ones, and neither misses a part of the answer.
fn agree(one: &Said, two: &Said) -> bool {
    let first = |said: &Said| said.places.iter().take(FIRST).cloned().collect::<Vec<_>>();
    let known = first(two);
    one.missing.is_empty() && two.missing.is_empty() && first(one).iter().any(|p| known.iter().any(|o| same(p, o)))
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

fn sum(mut all: Seen, one: &Seen) -> Seen {
    all.steps += one.steps;
    all.turns += one.turns;
    all.cost += one.cost;
    all.input += one.input;
    all.written += one.written;
    all.read += one.read;
    all.output += one.output;
    all
}

/// The code of the first places of both answers, as far as the search has not shown it.
fn code_of(answers: [&Said; 2], search: &mut Search) -> String {
    let mut asked: Vec<&check::Place> = Vec::new();
    for place in answers.iter().flat_map(|said| said.places.iter().take(JUDGED)) {
        if !asked.iter().any(|o| same(o, place)) && !search.showed(&place.path, place.start, place.end) {
            asked.push(place);
        }
    }
    if asked.is_empty() {
        return String::new();
    }
    let asked: Vec<String> = asked.iter().map(|p| format!("{}:{}-{}", p.path, p.start, p.end)).collect();
    search.turn();
    search.look(&asked.iter().map(String::as_str).collect::<Vec<_>>())
}

/// What the stronger helper starts with: all the first one had at the beginning, and both answers.
fn to_judge(opening: &str, answers: [&str; 2], code: &str) -> String {
    let code = if code.is_empty() { String::new() } else { format!("\n\nCode of their places:\n{code}") };
    let [one, two] = answers.map(str::trim);
    format!("{opening}\n\nThe first helper said:\n{one}\n\nThe second helper said:\n{two}{code}")
}

/// Asks both helpers and, where they differ or guess, the stronger one; `Ok(None)` when none of them gave an answer
/// this way.
pub(super) fn run(quest: &Quest) -> Result<Option<Pair>, String> {
    let checked = |answer: &str, search: &Search| check::verify(answer, &quest.place.root, Some(search));
    let one = || {
        let talked = ask::converse(quest, CHEAP)?;
        Ok(talked.map(|talked| (checked(&talked.seen.answer, &talked.search), talked)))
    };
    let (first, second) = thread::scope(|s| {
        let second = s.spawn(one);
        let first = one();
        (first, second.join().unwrap_or_else(|_| Err("a helper thread stopped".into())))
    });
    let ((one, first), (two, second)) = match (first, second) {
        (Ok(Some(first)), Ok(Some(second))) => (first, second),
        (Ok(Some((said, Talked { seen, search, .. }))), _) | (_, Ok(Some((said, Talked { seen, search, .. })))) => {
            return Ok(Some(Pair { said, seen, search, model: CHEAP.into() }));
        }
        (Err(why), _) | (_, Err(why)) => return Err(why),
        _ => return Ok(None),
    };
    let seen = sum(first.seen.clone(), &second.seen);
    let guessed = first.search.unread(&one.answer) || second.search.unread(&two.answer);
    if guessed || !agree(&one, &two) {
        let mut search = first.start;
        let code = code_of([&one, &two], &mut search);
        let told = to_judge(&first.opening, [&first.seen.answer, &second.seen.answer], &code);
        if let Ok(Some((judged, search))) = ask::judge(quest, STRONG, &told, search) {
            let said = checked(&judged.answer, &search);
            if !said.places.is_empty() {
                let model = format!("2x {CHEAP} + {STRONG}");
                return Ok(Some(Pair { said, seen: sum(seen, &judged), search, model }));
            }
        }
    }
    Ok(Some(Pair { said: merged(one, two), seen, search: first.search, model: format!("2x {CHEAP}") }))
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
        assert!(!agree(&one, &said(&[], "")));
    }

    #[test]
    fn the_stronger_helper_gets_both_answers_and_the_code_not_shown_yet() {
        let root = std::env::temp_dir().join(format!("wisply-judge-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.rs"), "pub fn put_script() -> usize {\n    let mode = 755;\n    mode\n}\n")
            .unwrap();
        std::fs::write(root.join("b.rs"), "pub fn other() -> usize {\n    let old = 7;\n    old\n}\n").unwrap();
        let mut search = Search::new(&root, "").unwrap();
        assert!(search.unread("The `put_script` function in a.rs writes it."));
        assert!(!search.unread("It is set in c.rs, see README.md; put_script does it."), "they are no code files here");
        let (one, two) = (said(&[("a.rs", 1, 4)], ""), said(&[("a.rs", 2, 3), ("b.rs", 1, 4)], ""));
        let code = code_of([&one, &two], &mut search);
        assert_eq!((code.matches("let mode = 755;").count(), code.matches("let old = 7;").count()), (1, 1), "{code}");
        assert!(!search.unread("a.rs"), "it was shown now");
        assert_eq!(code_of([&one, &two], &mut search), "", "nothing comes twice");
        let told = to_judge("Question: q", ["ANSWER: x\n", "ANSWER: y"], &code);
        assert!(
            told.starts_with("Question: q\n\nThe first helper said:\nANSWER: x\n\nThe second helper said:\nANSWER: y")
        );
        assert!(told.contains("\n\nCode of their places:\n== a.rs:1-4\n"), "{told}");
        std::fs::remove_dir_all(&root).unwrap();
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
