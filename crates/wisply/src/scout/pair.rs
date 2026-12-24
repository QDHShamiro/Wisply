//! Two cheap helpers answer the same question side by side. A place both name is right nearly always, and what only one
//! of them found is added. Where they differ the question can be read in two ways or its place is hard to see, and where
//! an answer speaks of a file nobody opened it is a guess. Both can also take the same place that is only near, so a
//! third one looks whether the code does what the question asks. In doubt a stronger helper decides, with both answers
//! and their code before it: that costs ten times as much, and not many questions need it.

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::ask::{self, Check, Quest, Talked};
use super::check::{self, PLACES_MAX, Said};
use super::search::Search;
use crate::job::helper::Seen;

const CHEAP: &str = "haiku";
const STRONG: &str = "sonnet";
/// Of so many places, the most important ones first, one has to be the same.
const FIRST: usize = 2;
/// Of each answer the stronger helper gets the code of so many places.
const JUDGED: usize = 4;
const JUDGED_LINES: usize = 80;
/// How a helper names code it did not read as missing, against its rules.
const UNREAD: [&str; 4] = ["not read", "not shown", "not seen", "unread"];
/// The helper for the second look starts when the others have started, so they do not fight for the processor. No answer
/// comes before that.
const CHECK_AFTER: Duration = Duration::from_millis(2_200);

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

/// The code of the first places of both answers.
fn code_of(answers: [&Said; 2], search: &mut Search) -> String {
    let mut asked: Vec<&check::Place> = Vec::new();
    for place in answers.iter().flat_map(|said| said.places.iter().take(JUDGED)) {
        if !asked.iter().any(|o| same(o, place)) {
            asked.push(place);
        }
    }
    if asked.is_empty() {
        return String::new();
    }
    let range = |p: &&check::Place| format!("{}:{}-{}", p.path, p.start, p.end.min(p.start + JUDGED_LINES - 1));
    let asked: Vec<String> = asked.iter().map(range).collect();
    search.turn();
    search.look(&asked.iter().map(String::as_str).collect::<Vec<_>>())
}

/// What the stronger helper starts with: what the first one had at the beginning, by name, both answers with their code,
/// and why they are doubted.
fn to_judge(brief: &str, answers: [&str; 2], doubt: &str, code: &str) -> String {
    let part = |head: &str, text: &str| if text.is_empty() { String::new() } else { format!("\n\n{head}\n{text}") };
    let (doubt, code) = (part("A check doubts the first answer:", doubt), part("Code of their places:", code));
    let [one, two] = answers.map(str::trim);
    format!("{brief}\n\nThe first helper said:\n{one}\n\nThe second helper said:\n{two}{doubt}{code}")
}

type Answer = Result<Option<(Said, Talked)>, String>;

/// Starts the second look at an answer that could be taken.
fn look_at(check: &Check, quest: &Quest, said: &Said, talked: &mut Talked) {
    let places = said.places.iter().take(JUDGED);
    let code: Vec<String> = places.filter_map(|p| talked.search.excerpt(&p.path, p.start, p.end)).collect();
    check.ask(quest.question, &talked.seen.answer, &code.join("\n\n"));
}

/// Asks both helpers and, where they differ, guess or are doubted, the stronger one; `Ok(None)` when none of them gave
/// an answer this way.
pub(super) fn run(quest: &Quest) -> Result<Option<Pair>, String> {
    let checked = |answer: &str, search: &Search| check::verify(answer, &quest.place.root, Some(search));
    let one = || -> Answer {
        let talked = ask::converse(quest, CHEAP)?;
        Ok(talked.map(|talked| (checked(&talked.seen.answer, &talked.search), talked)))
    };
    // The answer that comes first is looked at while the other helper still works.
    let (first, second, check) = thread::scope(|s| {
        let (tell, told) = mpsc::channel::<Answer>();
        for _ in 0..2 {
            let tell = tell.clone();
            s.spawn(move || tell.send(one()).is_ok());
        }
        drop(tell);
        let none = || Err("a helper thread stopped".to_string());
        let early = told.recv_timeout(CHECK_AFTER);
        let check = Check::start(quest, CHEAP);
        let mut first = early.or_else(|_| told.recv()).unwrap_or_else(|_| none());
        if let (Ok(Some((said, talked))), Some(check)) = (&mut first, &check) {
            look_at(check, quest, said, talked);
        }
        (first, told.recv().unwrap_or_else(|_| none()), check)
    });
    let ((one, first), (two, second)) = match (first, second) {
        (Ok(Some(first)), Ok(Some(second))) => (first, second),
        (first, second) => {
            if let Some(check) = check {
                check.drop_it();
            }
            return match (first, second) {
                (Ok(Some((said, Talked { seen, search, .. }))), _)
                | (_, Ok(Some((said, Talked { seen, search, .. })))) => {
                    Ok(Some(Pair { said, seen, search, model: CHEAP.into() }))
                }
                (Err(why), _) | (_, Err(why)) => Err(why),
                _ => Ok(None),
            };
        }
    };
    let guessed = first.search.unread(&one.answer) || second.search.unread(&two.answer);
    let open = guessed || !agree(&one, &two);
    let (doubt, cost) = match check {
        Some(check) if open => (None, check.drop_it()),
        Some(check) => check.doubt(quest.until),
        None => (None, Seen::default()),
    };
    let seen = sum(sum(first.seen.clone(), &second.seen), &cost);
    if (open || doubt.is_some())
        && let Some(mut search) = quest.search()
    {
        let code = code_of([&one, &two], &mut search);
        let answers = [first.seen.answer.as_str(), &second.seen.answer];
        let told = to_judge(&first.brief, answers, &doubt.unwrap_or_default(), &code);
        if let Ok(Some((judged, search))) = ask::judge(quest, STRONG, &told, search) {
            let said = checked(&judged.answer, &search);
            if !said.places.is_empty() {
                let model = format!("{CHEAP} + {STRONG}");
                return Ok(Some(Pair { said, seen: sum(seen, &judged), search, model }));
            }
        }
    }
    Ok(Some(Pair { said: merged(one, two), seen, search: first.search, model: CHEAP.into() }))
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
    fn the_stronger_helper_gets_both_answers_and_their_code_once() {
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
        let told = to_judge("Question: q", ["ANSWER: x\n", "ANSWER: y"], "", &code);
        assert!(
            told.starts_with("Question: q\n\nThe first helper said:\nANSWER: x\n\nThe second helper said:\nANSWER: y")
        );
        assert!(told.contains("ANSWER: y\n\nCode of their places:\n== a.rs:1-4\n"), "{told}");
        let told = to_judge("Question: q", ["ANSWER: x", "ANSWER: y"], "it reads", "");
        assert!(told.ends_with("ANSWER: y\n\nA check doubts the first answer:\nit reads"), "{told}");
        let excerpt = search.excerpt("b.rs", 2, 2).unwrap();
        assert!(excerpt.starts_with("== b.rs:1-4\n") && excerpt.contains("let old = 7;"), "{excerpt}");
        assert_eq!(search.excerpt("c.rs", 1, 2), None);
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
