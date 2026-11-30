use std::fs;

use super::{Fact, Job, Row, Side, cargo, code, line, log, lost, markdown, memory, text, verdict};

fn kept(facts: &[Fact], text: &str) -> usize {
    facts.len() - lost(facts, text).len()
}

fn row(side: Side, how: &str, tokens: usize, kept: usize) -> Row {
    let who = match side {
        Side::Hand => "by hand",
        Side::Wisply => "wisply",
        Side::Tool => "tool",
    };
    Row { side, who: who.into(), how: how.into(), tokens, ms: None, kept: Some(kept), lost: Vec::new() }
}

fn job(rows: Vec<Row>) -> Job {
    Job { rows, ..Job::new("job", "an input", 9) }
}

fn said(rows: Vec<Row>) -> String {
    verdict(&job(rows)).unwrap_or_default()
}

#[test]
fn the_log_is_the_same_every_time_and_holds_every_fact() {
    let (a, b) = (log::fixture(), log::fixture());
    assert_eq!(a, b);
    assert_eq!(a.lines().count(), 530);
    assert_eq!(kept(&log::facts(), &a), 9);
}

#[test]
fn squeezing_the_log_keeps_every_fact() {
    let text = log::fixture();
    let small = wisply_squeeze::squeeze(&text).expect("the log is worth squeezing");
    assert_eq!(kept(&log::facts(), &small.body), 9, "{}", small.body);
    assert!(small.chars_out * 4 < small.chars_in, "{} of {}", small.chars_out, small.chars_in);
}

#[test]
fn a_place_is_only_kept_with_its_whole_line_number() {
    let fact = [Fact::place("lib.rs", 32)];
    assert_eq!(kept(&fact, "  src/lib.rs:32 in clean"), 1);
    assert_eq!(kept(&fact, "Source: src/lib.rs L32"), 1);
    assert_eq!(kept(&fact, "  src/lib.rs:321 in clean"), 0);
    assert_eq!(kept(&[Fact::text("left: 1049")], "  left: 1049"), 1);
}

#[test]
fn the_result_only_says_better_when_the_numbers_do() {
    let hand = || row(Side::Hand, "read it all", 4000, 9);
    let alone = said(vec![hand(), row(Side::Wisply, "wisply", 600, 9)]);
    assert_eq!(alone, "-85% tokens against by hand");
    let tie = said(vec![hand(), row(Side::Wisply, "wisply", 610, 9), row(Side::Tool, "tool err", 600, 9)]);
    assert!(tie.contains("equally good as tool err (610 against 600 tokens, same facts)"), "{tie}");
    let ahead = said(vec![hand(), row(Side::Wisply, "wisply", 300, 9), row(Side::Tool, "tool err", 600, 9)]);
    assert!(ahead.contains("better than tool err: -50% tokens with the same facts"), "{ahead}");
    let behind = said(vec![hand(), row(Side::Wisply, "wisply", 900, 9), row(Side::Tool, "tool err", 600, 9)]);
    assert!(behind.contains("tool err is shorter: 600 against 900 tokens with the same facts"), "{behind}");
    assert!(!behind.contains("better"), "{behind}");
    let lossy = said(vec![
        hand(),
        row(Side::Wisply, "wisply", 600, 9),
        row(Side::Tool, "tool err", 610, 9),
        row(Side::Tool, "tool log", 200, 6),
    ]);
    assert!(lossy.contains("equally good as tool err") && lossy.contains("facts are lost: tool log"), "{lossy}");
    let fuller = said(vec![hand(), row(Side::Wisply, "wisply", 60, 5), row(Side::Tool, "tool explain", 50, 1)]);
    assert!(fuller.contains("wisply keeps 5 of 9 facts"), "{fuller}");
    let shorter =
        "keeps more facts than tool explain (5/9 against 1/9), tool explain is shorter (50 against 60 tokens)";
    assert!(fuller.contains(shorter) && !fuller.contains("better"), "{fuller}");
    let both = said(vec![hand(), row(Side::Wisply, "wisply", 40, 9), row(Side::Tool, "tool explain", 50, 1)]);
    assert!(both.contains("better than tool explain: -20% tokens and 9/9 facts against 1/9"), "{both}");
    let thinner = said(vec![hand(), row(Side::Wisply, "wisply", 60, 3), row(Side::Tool, "tool explain", 500, 9)]);
    assert!(thinner.contains("tool explain keeps more facts (9/9 against 3/9)"), "{thinner}");
}

#[test]
fn by_hand_is_the_cheapest_way_that_still_answers() {
    let rows = vec![
        row(Side::Hand, "grep", 100, 0),
        row(Side::Hand, "read every file", 20_000, 9),
        row(Side::Wisply, "wisply", 200, 9),
    ];
    assert_eq!(said(rows), "-99% tokens against by hand");
}

#[test]
fn the_code_facts_come_from_the_files_themselves() {
    let facts = code::name_facts();
    assert!(facts.len() >= 2, "one definition and at least one call, got {}", facts.len());
    let defined = code::grep(|l| l.contains(&format!("fn {}(", code::NAME)));
    assert_eq!(defined.lines().count(), 1, "{defined}");
    let all = code::grep(|l| l.contains(code::NAME));
    assert_eq!(kept(&facts, &all), facts.len());
    assert_eq!(kept(&facts, &defined), 1);
}

#[test]
fn memory_finds_the_note_and_reads_far_less() {
    let dir = std::env::temp_dir().join(format!("wisply-stack-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let job = memory::job(&dir);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(memory::notes().len(), 201);
    let hand = job.rows.iter().find(|r| r.side == Side::Hand).expect("by hand");
    let own = job.rows.iter().find(|r| r.side == Side::Wisply).expect("wisply");
    assert_eq!((hand.kept, own.kept), (Some(4), Some(4)), "{:?}", job.notes);
    assert!(own.tokens * 10 < hand.tokens, "{} against {}", own.tokens, hand.tokens);
}

#[test]
fn both_outputs_show_the_rows_and_the_skipped_jobs() {
    let mut log = job(vec![
        row(Side::Hand, "read it all", 4000, 9),
        row(Side::Wisply, "wisply squeeze", 1600, 9),
        row(Side::Tool, "tool err", 600, 7),
    ]);
    log.notes.push("a note".into());
    let jobs = [log, Job::skip("video", "needs the browser")];
    let plain = text(&jobs);
    assert!(plain.contains("job: an input, 9 facts the answer must keep"), "{plain}");
    assert!(plain.contains("1,600 tok") && plain.contains("9/9 facts") && plain.contains("7/9 facts"), "{plain}");
    let result = "  result: -60% tokens against by hand, keeps more facts than tool err (9/9 against 7/9), tool err";
    assert!(plain.contains(result), "{plain}");
    assert!(plain.contains("  note: a note") && plain.contains("video: skipped (needs the browser)"), "{plain}");
    let table = markdown(&jobs);
    assert_eq!(table.lines().count(), 3, "{table}");
    assert!(table.contains("| job | 4,000 (9/9) | **1,600 (9/9)** | `tool err`: 600 (7/9) |"), "{table}");
    let asked =
        job(vec![row(Side::Hand, "read", 900, 9), row(Side::Wisply, "w", 300, 9), row(Side::Tool, "t <x>", 600, 9)]);
    assert!(markdown(&[asked]).contains("better than t &lt;x&gt;: -50% tokens"), "html must not swallow the name");
}

#[test]
fn a_row_names_the_facts_it_lost_when_they_are_few() {
    let facts = [Fact::text("left: 1049"), Fact::place("lib.rs", 32), Fact::text("unused variable")];
    assert_eq!(lost(&facts, "left: 1049 in src/lib.rs:32"), ["unused variable"]);
    let one = Row::hand("a tool", "left: 1049 in src/lib.rs:32", &facts);
    assert!(line(&one, 3).ends_with("2/3 facts, lost: unused variable"), "{}", line(&one, 3));
    let none = Row::hand("a tool", "nothing", &facts);
    assert!(line(&none, 3).ends_with("0/3 facts"), "{}", line(&none, 3));
}

#[test]
fn the_test_project_fails_where_the_facts_say() {
    let facts = cargo::facts();
    let files = cargo::sources();
    let all: String = files.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(all.matches("#[test]").count(), cargo::tests());
    assert_eq!(facts.len(), 9);
    let run = "test pricing::tests::rounds_half_up ... FAILED
test coupon::tests::expired_coupon_is_rejected ... FAILED
               panicked at src/pricing.rs:16:9:
  left: 1049
 right: 1050
panicked at src/coupon.rs:26:29:
               the clock is readable: Clock(\"system time before epoch\")
warning: unused variable: `discount`
               test result: FAILED. 303 passed; 2 failed; 0 ignored";
    assert_eq!(lost(&facts, run), Vec::<String>::new());
}
