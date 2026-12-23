//! Two cheap helpers answer the same question side by side. A place both name is right nearly always, and what only one
//! of them found is added. Where they differ the question can be read in two ways or its place is hard to see, and a
//! stronger helper answers it: that costs ten times as much, and few questions need it.

use std::path::Path;
use std::sync::OnceLock;
use std::thread;
use std::time::Instant;

use super::ask;
use super::check::{self, PLACES_MAX, Said};
use super::place::Place;
use super::search::Search;
use crate::job::helper::Seen;

const CHEAP: &str = "haiku";
const STRONG: &str = "sonnet";
/// Of so many places, the most important ones first, one has to be the same.
const FIRST: usize = 2;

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

/// Asks both helpers and, where they differ, the stronger one; `Ok(None)` when none of them gave an answer this way.
pub fn run(
    home: &Path,
    place: &Place,
    exe: &Path,
    question: &str,
    hints: &(impl Fn() -> Vec<String> + Sync),
    until: Instant,
) -> Result<Option<Pair>, String> {
    let found = OnceLock::new();
    let hints = || found.get_or_init(hints).clone();
    let one = |model| {
        let got = ask::converse(home, place, exe, model, question, &hints, until)?;
        Ok(got.map(|(seen, search)| {
            let said = check::verify(&seen.answer, &place.root, Some(&search));
            Pair { said, seen, search, model: model.to_string() }
        }))
    };
    let (first, second) = thread::scope(|s| {
        let second = s.spawn(|| one(CHEAP));
        let first = one(CHEAP);
        (first, second.join().unwrap_or_else(|_| Err("a helper thread stopped".into())))
    });
    let (first, second) = match (first, second) {
        (Ok(Some(first)), Ok(Some(second))) => (first, second),
        (Ok(Some(only)), _) | (_, Ok(Some(only))) => return Ok(Some(only)),
        (Err(why), _) | (_, Err(why)) => return Err(why),
        _ => return Ok(None),
    };
    let seen = sum(first.seen, &second.seen);
    if !agree(&first.said, &second.said)
        && let Ok(Some(judge)) = one(STRONG)
        && !judge.said.places.is_empty()
    {
        return Ok(Some(Pair { seen: sum(seen, &judge.seen), model: format!("2x {CHEAP} + {STRONG}"), ..judge }));
    }
    Ok(Some(Pair { said: merged(first.said, second.said), seen, search: first.search, model: format!("2x {CHEAP}") }))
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
