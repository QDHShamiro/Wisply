use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::json;

use super::eta::{self, Ask, Book, Past, Sample};
use super::paint::{self, plain};
use super::seed;
use super::turn::{self, Clock};

fn temp(name: &str) -> PathBuf {
    let home = env::temp_dir().join(format!("wisply-eta-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    home
}

fn past(kind: &str, word: &str, size: u8, secs: u64) -> Past {
    Past { kind: kind.into(), word: word.into(), size, secs }
}

fn ask(elapsed: u64, steps: Option<(usize, usize)>) -> Ask<'static> {
    Ask { kind: eta::TURN, word: "fix", size: 1, elapsed, steps }
}

fn book(secs: impl Iterator<Item = u64>) -> Book {
    Book { past: secs.map(|s| past(eta::TURN, "fix", 1, s)).collect(), samples: Vec::new() }
}

#[test]
fn history_counts_only_tasks_that_ran_longer_than_this_one() {
    let learned = book((1..=100).map(|n| n * 10));
    assert_eq!(eta::from_history(&learned, &ask(0, None)), Some((510, 910)));
    assert_eq!(eta::from_history(&learned, &ask(500, None)), Some((260, 460)));
    assert_eq!(eta::from_history(&learned, &ask(990, None)), None);
    assert_eq!(eta::from_history(&Book::default(), &ask(0, None)), None);
}

#[test]
fn finished_steps_pull_the_guess_toward_the_pace() {
    let learned = book(std::iter::repeat_n(1000, 30));
    let plain_guess = eta::guess(&learned, &ask(100, None)).unwrap();
    assert_eq!((plain_guess.left, plain_guess.by_steps), (900, 0));
    let paced = eta::guess(&learned, &ask(100, Some((1, 1)))).unwrap();
    assert_eq!(paced.by_steps, 100);
    assert!(paced.left > 100 && paced.left < 400, "{paced:?}");
    assert!(paced.max >= paced.left);
    let only_steps = eta::guess(&Book::default(), &ask(60, Some((2, 4)))).unwrap();
    assert_eq!((only_steps.left, only_steps.max), (120, 240));
}

#[test]
fn checked_guesses_correct_the_next_one_and_set_the_max() {
    let mut learned = book(std::iter::repeat_n(1000, 30));
    let sample = |source| Sample { source, predicted: 100, max: 150, actual: 200 };
    learned.samples = std::iter::repeat_n(sample(eta::BY_HISTORY), 8).collect();
    learned.samples.extend(std::iter::repeat_n(sample(eta::SHOWN), 12));
    let got = eta::guess(&learned, &ask(0, None)).unwrap();
    assert_eq!((got.left, got.max, got.by_history), (2000, 4000, 1000));
    assert_eq!(eta::quality(&learned), Some((12, 100, 0)));
}

#[test]
fn a_turn_is_timed_scored_and_remembered() {
    let home = temp("turn");
    for _ in 0..30 {
        eta::remember(&home, &past(eta::TURN, "fix", 1, 600));
    }
    let prompt = format!("fix {}", "the login page ".repeat(8));
    let begin = json!({"hook_event_name": "UserPromptSubmit", "prompt": prompt});
    let hint = turn::event(&home, "s-a", &begin, 1000, None).unwrap();
    assert!(hint.contains("task list"), "{hint}");
    assert_eq!(turn::event(&home, "s-a", &begin, 1000, None), None);
    let running = turn::clock(&home, "s-a", 1060, None).unwrap();
    assert_eq!(
        running,
        Clock::Running { elapsed: 60, left: Some((540, 648)), late: false, helpers: 0, helpers_left: None }
    );
    turn::tool(&home, "s-a", 1130, Some((1, 4)));
    assert!(matches!(turn::clock(&home, "s-a", 1900, None), Some(Clock::Running { late: true, .. })));
    let stop = json!({"hook_event_name": "Stop"});
    turn::event(&home, "s-a", &stop, 1400, None);
    turn::event(&home, "s-a", &stop, 1500, None);
    assert_eq!(turn::clock(&home, "s-a", 1500, None), Some(Clock::Done { took: 400 }));
    let learned = Book::load(&home);
    assert_eq!(learned.past.len(), 31);
    assert_eq!(learned.past[30], past(eta::TURN, "fix", 1, 400));
    let shown: Vec<u64> = learned.samples.iter().filter(|s| s.source == eta::SHOWN).map(|s| s.actual).collect();
    assert_eq!(shown, vec![400, 270]);
    assert!(learned.samples.iter().any(|s| s.source == eta::BY_STEPS && s.predicted == 390));
    assert_eq!(turn::clock(&home, "s-other", 1500, None), None);
    let note = json!({"hook_event_name": "UserPromptSubmit", "prompt": "<task-notification>done"});
    turn::event(&home, "s-a", &note, 1600, None);
    assert_eq!(turn::clock(&home, "s-a", 1600, None), Some(Clock::Done { took: 400 }));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn helpers_are_counted_and_learned() {
    let home = temp("helper");
    let helper = |name: &str, id: &str| json!({"hook_event_name": name, "agent_id": id, "agent_type": "Explore"});
    turn::event(&home, "s-a", &json!({"hook_event_name": "UserPromptSubmit", "prompt": "hi"}), 100, None);
    for n in 0..6 {
        let id = format!("a{n}");
        turn::event(&home, "s-a", &helper("SubagentStart", &id), 100, None);
        turn::event(&home, "s-a", &helper("SubagentStop", &id), 200, None);
    }
    turn::event(&home, "s-a", &helper("SubagentStart", "live"), 300, None);
    let Some(Clock::Running { helpers, helpers_left, left, .. }) = turn::clock(&home, "s-a", 340, None) else {
        panic!("no clock")
    };
    assert_eq!((helpers, helpers_left, left), (1, Some(60), None));
    assert_eq!(Book::load(&home).past[0], past("agent:explore", "-", 0, 100));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn old_transcripts_teach_the_first_guesses() {
    let home = temp("seed");
    let project = home.join("claude").join("projects").join("p");
    fs::create_dir_all(&project).unwrap();
    let at = |time: &str| format!("2026-12-01T{time}.123Z");
    let user = |time: &str, text: &str| json!({"type": "user", "timestamp": at(time), "message": {"content": text}});
    let said = |time: &str| json!({"type": "assistant", "timestamp": at(time), "message": {"content": []}});
    let rows = [
        user("10:00:00", "Fix the bug"),
        said("10:00:20"),
        json!({"type": "user", "timestamp": at("10:00:30"), "message": {"content": [{"type": "tool_result"}]}}),
        json!({"type": "user", "isCompactSummary": true, "timestamp": at("10:00:40"), "message": {"content": "This"}}),
        said("10:01:30"),
        user("11:00:00", "<command-message>x</command-message><command-name>/ship</command-name>"),
        said("11:00:40"),
        user("12:00:00", "<task-notification>x"),
        user("13:00:00", "never answered"),
    ];
    let text: Vec<String> = rows.iter().map(ToString::to_string).collect();
    fs::write(project.join("a.jsonl"), text.join("\n")).unwrap();
    fs::write(project.join("b.jsonl"), text.join("\n")).unwrap();
    eta::remember(&home, &past("agent:explore", "-", 0, 7));
    assert_eq!(seed::run(&home, &home.join("claude")), 2);
    let learned = Book::load(&home).past;
    assert_eq!(
        learned,
        vec![past(eta::TURN, "fix", 0, 90), past(eta::TURN, "/ship", 0, 40), past("agent:explore", "-", 0, 7)]
    );
    assert_eq!(seed::run(&home, &home.join("nothing")), 0);
    assert_eq!(Book::load(&home).past.len(), 3);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_clock_reads_in_english_and_german() {
    let running =
        Clock::Running { elapsed: 185, left: Some((240, 720)), late: false, helpers: 2, helpers_left: Some(180) };
    assert_eq!(plain(&paint::clock(&running, true, false)), "3m - ~4m left (max 12m) - 2 helpers ~3m");
    assert_eq!(plain(&paint::clock(&running, true, true)), "3m - noch ~4m (max 12m) - 2 Helfer ~3m");
    let late = Clock::Running { elapsed: 45, left: None, late: true, helpers: 0, helpers_left: None };
    assert_eq!(plain(&paint::clock(&late, true, false)), "45s - learning your pace - taking longer");
    assert_eq!(plain(&paint::clock(&Clock::Done { took: 400 }, true, true)), "ok fertig nach 6m40s - wartet auf dich");
    assert_eq!(plain(&paint::clock(&Clock::Done { took: 3725 }, true, false)), "ok done after 1h02m - waiting for you");
}
