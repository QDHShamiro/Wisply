//! The same few lines again and again: a server that writes one long error per request, a loop that prints its steps.
//! The first round stays, all others become one line. When a few lines of the round have other numbers each time, that
//! line names them, so nothing is lost.

use std::borrow::Cow;
use std::hash::{BuildHasher, RandomState};

/// The longest round that is looked for.
const LONGEST: usize = 80;
const ROUNDS: usize = 3;
/// Fewer lines than this are not worth a note.
const SAVED: usize = 8;
/// At most this many lines of a round may change, and only one in `STEADY`: more are results, not repeats.
const CHANGING: usize = 3;
const STEADY: usize = 3;

/// The line with every number as one `#`, and its numbers.
fn split(line: &str) -> (String, Vec<&str>) {
    let (mut form, mut numbers, mut at) = (String::with_capacity(line.len()), Vec::new(), 0);
    while let Some(from) = line[at..].find(|c: char| c.is_ascii_digit()).map(|i| at + i) {
        let end = line[from..].find(|c: char| !c.is_ascii_digit()).map_or(line.len(), |i| from + i);
        form.push_str(&line[at..from]);
        form.push('#');
        numbers.push(&line[from..end]);
        at = end;
    }
    form.push_str(&line[at..]);
    (form, numbers)
}

/// How often the `long` lines from `at` on follow each other, and the lines of the round whose numbers change.
fn rounds(lines: &[&str], forms: &[u64], at: usize, long: usize) -> (usize, Vec<usize>) {
    let most = (long / STEADY).clamp(1, CHANGING);
    let (mut count, mut changes) = (1, Vec::new());
    while forms.get(at + count * long..at + (count + 1) * long).is_some_and(|next| *next == forms[at..at + long]) {
        let new = |i: &usize| !changes.contains(i) && lines[at + i] != lines[at + count * long + i];
        let new: Vec<usize> = (0..long).filter(new).take(most + 1).collect();
        if changes.len() + new.len() > most {
            break;
        }
        changes.extend(new);
        count += 1;
    }
    changes.sort_unstable();
    (count, changes)
}

fn note(lines: &[&str], at: usize, long: usize, count: usize, changes: &[usize]) -> String {
    let mut text = format!("... these {long} lines {} more times", count - 1);
    for line in changes {
        let first = split(lines[at + line]).1;
        text.push_str(&format!(", in line {} the numbers", line + 1));
        for round in 1..count {
            let now = split(lines[at + round * long + line]).1;
            let new: Vec<&str> = now.iter().zip(&first).filter(|(a, b)| a != b).map(|(a, _)| *a).collect();
            text.push_str(if round > 1 { ", " } else { " " });
            text.push_str(&if new.is_empty() { "the same".to_string() } else { new.join(" ") });
        }
    }
    text
}

/// The lines, each with its number, and every repeated round as one note. JSON stays as it is.
pub(crate) fn fold<'a>(lines: &[&'a str]) -> Option<Vec<(usize, Cow<'a, str>)>> {
    if lines.len() < SAVED + 2 || lines.iter().find(|l| !l.trim().is_empty())?.trim_start().starts_with(['{', '[']) {
        return None;
    }
    let hasher = RandomState::new();
    let forms: Vec<u64> = lines.iter().map(|l| hasher.hash_one(split(l).0)).collect();
    let (mut out, mut at, mut found) = (Vec::new(), 0, false);
    while at < lines.len() {
        let best = (2..=LONGEST.min((lines.len() - at) / ROUNDS))
            .filter(|&long| forms[at] == forms[at + long] && forms[at..at + long].iter().any(|f| *f != forms[at]))
            .map(|long| (long, rounds(lines, &forms, at, long)))
            .find(|(long, (count, _))| *count >= ROUNDS && (count - 1) * long >= SAVED);
        let Some((long, (count, changes))) = best else {
            out.push((at + 1, Cow::Borrowed(lines[at])));
            at += 1;
            continue;
        };
        out.extend((at..at + long).map(|i| (i + 1, Cow::Borrowed(lines[i]))));
        out.push((at + long + 1, Cow::Owned(note(lines, at, long, count, &changes))));
        at += count * long;
        found = true;
    }
    found.then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folded(text: &str) -> Option<Vec<String>> {
        let lines: Vec<&str> = text.lines().collect();
        fold(&lines).map(|out| out.into_iter().map(|(_, l)| l.into_owned()).collect())
    }

    #[test]
    fn an_error_per_request_is_shown_once_with_all_its_numbers() {
        let one = |port: u32| {
            format!(
                "----\nException from ('127.0.0.1', {port})\nTraceback:\n  File \"server.py\", line 697, in go\n    self.handle()\nConnectionResetError: [WinError 10054] closed\n----\n"
            )
        };
        let all: String = [59201, 59206, 59217, 59221].map(one).concat();
        let out = folded(&format!("ready\n{all}none 1683 ms\nall 4266 ms")).unwrap();
        assert_eq!(out.len(), 1 + 7 + 1 + 2, "{out:#?}");
        assert_eq!(out[8], "... these 7 lines 3 more times, in line 2 the numbers 59206, 59217, 59221");
        assert_eq!((out[0].as_str(), out[10].as_str()), ("ready", "all 4266 ms"));
    }

    #[test]
    fn the_whole_output_stays_on_disk_and_line_numbers_mean_it() {
        let trace = "Traceback (most recent call last):\n  File \"a.py\", line 6, in go\n    self.handle()\nValueError: closed again\n\n";
        let word =
            |n: usize| [n / 676, n / 26, n].map(|k| char::from(b'a' + (k % 26) as u8)).iter().collect::<String>();
        let text: String = (0..700)
            .map(|i| {
                format!(
                    "{} {} {} stays in this list of many different names\n",
                    word(i),
                    word(i * 7 + 3),
                    word(i * 11 + 5)
                )
            })
            .collect();
        let all = format!("{}{text}", trace.repeat(200));
        let s = crate::squeeze_command(&all, false).unwrap();
        assert_eq!(s.lines_in, all.lines().count());
        assert!(
            s.plain.matches("ValueError").count() == 200 && s.body.matches("ValueError").count() == 1,
            "{}",
            s.body
        );
        assert!(s.body.contains("these 5 lines 199 more times"), "{}", s.body);
        let left = s.body.lines().find_map(|l| l.strip_prefix("... lines ")).expect("rows are left out");
        let (from, to) = left.split_once(' ').unwrap().0.split_once('-').unwrap();
        let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
        assert!(from > 1000 && to < 1700 && from < to, "{left}");
        let lines: Vec<&str> = s.plain.lines().collect();
        assert!(!s.body.contains(lines[from - 1]) && s.body.contains(lines[from - 2]), "{left}");
        assert!(!s.body.contains(lines[to - 1]) && s.body.contains(lines[to]), "{left}");
    }

    #[test]
    fn rounds_that_say_different_things_all_stay() {
        let steps: String = (0..9).map(|i| format!("epoch {i}\nloss 0.{}\n\n", 9 - i)).collect();
        assert_eq!(folded(&steps), None, "two lines with other numbers are results");
        let names: String = ["ann", "bob", "cid", "dee", "eve"].map(|n| format!("user\n{n}\nok\ndone\n")).concat();
        assert_eq!(folded(&names), None);
        assert_eq!(folded(&"a\nb\n".repeat(3)), None, "too short to be worth it");
        let json = format!("[\n{}]", "{\n\"a\": 1\n},\n".repeat(9));
        assert_eq!(folded(&json), None);
        assert_eq!(folded(&"same\n".repeat(40)), None, "one line again and again is counted elsewhere");
    }

    #[test]
    fn a_few_changing_lines_name_their_numbers_each() {
        let one = |i: u32| format!("12:00:{i} request\nfrom port {}\nTraceback\n  in go\n  in handle\nclosed\n", i * 7);
        let out = folded(&(10..15).map(one).collect::<String>()).unwrap();
        assert_eq!(out.len(), 7, "{out:#?}");
        let says = "... these 6 lines 4 more times, in line 1 the numbers 11, 12, 13, 14, in line 2 the numbers 77, 84, 91, 98";
        assert_eq!(out[6], says);
        let many = |i: u32| format!("a {i}\nb {i}\nc {i}\nd {i}\nsame\nsame too\n");
        assert_eq!(folded(&(0..9).map(many).collect::<String>()), None, "four of six lines are results");
    }

    #[test]
    fn every_number_stays_and_a_changed_round_ends_the_run() {
        let rounds: String = (1000..1200).map(|i| format!("GET /{i}\nslow\nretry\ngave up\n")).collect();
        let out = folded(&rounds).unwrap();
        assert_eq!(out.len(), 5);
        assert!(out[4].starts_with("... these 4 lines 199 more times, in line 1 the numbers 1001, 1002"), "{}", out[4]);
        assert!(out[4].ends_with(", 1198, 1199"), "{}", out[4]);
        let mixed = format!("{}x\ny\nother\n{}", "x\ny\nz\n".repeat(5), "x\ny\nz\n".repeat(5));
        let out = folded(&mixed).unwrap();
        assert_eq!(out.iter().filter(|l| l.starts_with("... these 3 lines 4 more times")).count(), 2, "{out:#?}");
        assert!(out.iter().any(|l| l == "other"));
    }
}
