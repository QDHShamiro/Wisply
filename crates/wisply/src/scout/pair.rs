//! Two cheap helpers answer the same question side by side. As soon as the first one is done, a third one looks whether
//! the code of its answer does what the question asks; when it fits, nobody waits long for the other one. When both
//! name the same place, what only one of them found is added. That alone proves nothing: on a hard question both take
//! the same place that is only near, and the look finds most of these. In doubt a second answer that differs gets the
//! same look. When that settles nothing, or the first answer fits and the second still names another place, a stronger
//! helper decides, with both answers and their code before it: that costs ten times as much, and not many questions
//! need it.

use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use super::ask::{self, CHEAP, Check, Quest, STRONG, Talked, Verdict};
use super::check::{self, PLACES_MAX, Said};
use super::search::Search;

/// Of so many places, the most important ones first, one has to be the same.
const FIRST: usize = 2;
/// Of each answer the others get the code of so many places.
const JUDGED: usize = 4;
const JUDGED_LINES: usize = 80;
/// How a helper names code it did not read as missing, against its rules.
const UNREAD: [&str; 4] = ["not read", "not shown", "not seen", "unread"];
/// Every helper stops at the end of the question by itself; this long after it none will say anything more.
const GRACE: Duration = Duration::from_secs(2);
/// So long an answer that fits waits for the other one: of a hundred pairs eight differ, and half of these hold a wrong
/// answer that looks right.
const OTHER_WAIT: Duration = Duration::from_secs(1);

pub struct Pair {
    pub said: Said,
    pub search: Search,
    /// The helpers that answered, as the last line of the reply names them.
    pub model: String,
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

    fn alone(self) -> Pair {
        Pair { said: self.said, search: self.talked.search, model: CHEAP.into() }
    }

    fn with(self, other: Self) -> Pair {
        Pair { said: merged(self.said, other.said), search: self.talked.search, model: CHEAP.into() }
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
fn to_judge(brief: &str, answers: [&str; 2], doubts: &[Option<String>; 2], code: &str) -> String {
    let part = |head: &str, text: &str| if text.is_empty() { String::new() } else { format!("\n\n{head}\n{text}") };
    let doubt = |which: &str, why: &Option<String>| {
        part(&format!("A check doubts the {which} answer:"), why.as_deref().unwrap_or_default())
    };
    let doubts = [doubt("first", &doubts[0]), doubt("second", &doubts[1])].concat();
    let [one, two] = answers.map(str::trim);
    let code = part("Code of their places:", code);
    format!("{brief}\n\nThe first helper said:\n{one}\n\nThe second helper said:\n{two}{doubts}{code}")
}

fn find(quest: &Quest) -> Reply {
    let Some(talked) = ask::converse(quest)? else { return Ok(None) };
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
    for _ in 0..2 {
        let (quest, tell) = (Arc::clone(quest), tell.clone());
        thread::spawn(move || tell.send(News::Answer(find(&quest))).is_ok());
    }
}

/// Lets the third helper look whether the code of an answer does what the question asks.
fn look_at(quest: &Arc<Quest>, check: Option<Check>, found: &mut Found, tell: &mpsc::Sender<News>) {
    let search = &mut found.talked.search;
    let places = found.said.places.iter().take(JUDGED);
    let code: Vec<String> = places.filter_map(|p| search.excerpt(&p.path, p.start, p.end)).collect();
    let (quest, answer, tell) = (Arc::clone(quest), found.talked.answer.clone(), tell.clone());
    thread::spawn(move || {
        let mut check = check.or_else(|| Check::start(&quest));
        let ask = |check: &mut Check| check.ask(&quest.question, &answer, &code.join("\n\n"), quest.until);
        let verdict = check.as_mut().map_or(Verdict::Open, ask);
        tell.send(News::Looked(verdict, check)).is_ok()
    });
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
                Ok(Some(two)) => Ok(Some(two.alone())),
                other => nothing.and(other).map(|_| None),
            };
        }
    };
    let (mut second, mut check, mut doubts) = (None, None, [None, None]);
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
                    Some(two) if !two.guessed && agree(&one.said, &two.said) => return Ok(Some(one.with(*two))),
                    Some(two) if two.good() => second = Some(two),
                    _ => return Ok(Some(one.alone())),
                }
                looked = true;
            }
            Ok(News::Looked(verdict, by)) => {
                (check, looked) = (by, true);
                doubts[0] = verdict.why();
            }
            Ok(News::Answer(_)) | Err(_) => return Ok(Some(one.alone())),
        }
    }
    let Some(mut two) = second else { return Ok(Some(one.alone())) };
    let agreed = agree(&one.said, &two.said);
    if two.good() && (!one.good() || (doubts[0].is_some() && !agreed)) {
        look_at(quest, check, &mut two, &tell);
        match next(left()) {
            Ok(News::Looked(Verdict::Fits, _)) => return Ok(Some(two.alone())),
            Ok(News::Looked(verdict, _)) => doubts[1] = verdict.why(),
            _ => {}
        }
    }
    let open = one.guessed || two.guessed || !agreed || doubts.iter().any(Option::is_some);
    if open && let Some(mut search) = quest.search() {
        let code = code_of([&one.said, &two.said], &mut search);
        let told = to_judge(&one.talked.brief, [&one.talked.answer, &two.talked.answer], &doubts, &code);
        if let Ok(Some((answer, search))) = ask::judge(quest, &told, search) {
            let said = check::verify(&answer, &quest.place.root, Some(&search));
            if !said.places.is_empty() {
                return Ok(Some(Pair { said, search, model: format!("{CHEAP} + {STRONG}") }));
            }
        }
    }
    Ok(Some(one.with(*two)))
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
        let told = to_judge("Question: q", ["ANSWER: x\n", "ANSWER: y"], &[None, None], &code);
        assert!(
            told.starts_with("Question: q\n\nThe first helper said:\nANSWER: x\n\nThe second helper said:\nANSWER: y")
        );
        assert!(told.contains("ANSWER: y\n\nCode of their places:\n== a.rs:1-4\n"), "{told}");
        let doubt = |why: &str| Some(why.to_string());
        let told = to_judge("Question: q", ["ANSWER: x", "ANSWER: y"], &[doubt("it reads"), None], "");
        assert!(told.ends_with("ANSWER: y\n\nA check doubts the first answer:\nit reads"), "{told}");
        let told = to_judge("Question: q", ["ANSWER: x", "ANSWER: y"], &[None, doubt("it writes")], "");
        assert!(told.ends_with("ANSWER: y\n\nA check doubts the second answer:\nit writes"), "{told}");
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
