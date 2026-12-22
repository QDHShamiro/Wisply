use super::*;

fn owned(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|l| (*l).to_string()).collect()
}

#[test]
fn clean_drops_colors_carriage_returns_and_trailing_blanks() {
    let got = clean("\x1b[32mok\x1b[0m\r\n10%\r50%\r100%\r\n  \r \r\nend  \n\n \n");
    assert_eq!(got, ["ok", "100%", "", "end"]);
    assert!(clean("").is_empty());
}

#[test]
fn kind_is_the_first_three_template_words() {
    let line = Line::new("[12:00:01 INFO]: Player 42 joined from 10.0.0.1 port 5");
    assert_eq!(line.tmpl(), "Player # joined from #.#.#.# port #");
    let mut kind = String::new();
    kind_into(line.body, &mut kind);
    assert_eq!(kind, "Player # joined");
    assert!(Line::new("\tat a.B(B.java:1)").flow);
    assert!(!Line::new("\tat a.B(B.java:1) error").hot);
    assert!(Line::new("  ● Test suite failed to run").hot);
}

#[test]
fn repeated_kept_lines_collapse() {
    let raw: Vec<String> = (0..100).map(|i| format!("tick {i}")).collect();
    let out = squeeze(&raw, false);
    assert_eq!(out, ["tick 0 (x5)", "... 85 lines (85 x tick #)", "tick 90 (x10)"]);
}

#[test]
fn data_rows_stay_whole_but_logs_still_get_gaps() {
    let word = |i: usize| ((b'a' + (i % 26) as u8) as char).to_string().repeat(3 + i / 26);
    let rows: Vec<String> = (0..70).map(|i| format!("{} weight {}", word(i), i * 7)).collect();
    assert_eq!(squeeze(&rows, true), rows);
    assert!(squeeze(&rows, false).iter().any(|l| l.starts_with("... ")));
    let log: Vec<String> = (0..100).map(|i| format!("tick {i}")).collect();
    assert!(squeeze(&log, true).contains(&"... 85 lines (85 x tick #)".to_string()));
    let wide: Vec<String> = (0..70).map(|i| format!("{} {}", word(i), "x".repeat(120))).collect();
    assert!(squeeze(&wide, true).iter().any(|l| l.starts_with("... ")));
}

#[test]
fn head_and_tail_grow_with_the_output() {
    assert_eq!((span(40, HEAD), span(40, TAIL)), (5, 10));
    assert_eq!((span(150, HEAD), span(150, TAIL)), (7, 15));
    assert_eq!((span(5000, HEAD), span(5000, TAIL)), (10, 20));
}

#[test]
fn similar_lines_fold_but_errors_never() {
    let mut raw: Vec<String> = ["alpha", "beta", "gamma", "delta", "eps", "zeta", "eta"]
        .iter()
        .map(|c| format!("   Compiling {c} v1.0.0"))
        .collect();
    raw.extend((0..80).map(|i| format!("row {i} fine")));
    raw.push("error: could not find `alpha` in `x`".into());
    raw.push("error: could not find `beta` in `x`".into());
    raw.extend((0..20).map(|i| format!("row {i} fine")));
    let out = squeeze(&raw, false);
    assert_eq!(out[0], "   Compiling alpha v1.0.0 (+4 similar)");
    assert!(out.contains(&"error: could not find `alpha` in `x`".to_string()), "{out:#?}");
    assert!(out.contains(&"error: could not find `beta` in `x`".to_string()), "{out:#?}");
    assert!(similar("a b c", "a x c") && !similar("a b c", "a b c") && !similar("a b c", "x y c"));
}

#[test]
fn progress_lines_never_take_head_or_tail_room() {
    let mut raw: Vec<String> = (0..50).map(|i| format!("Progress (1): {i}.0 kB")).collect();
    raw.push("[INFO] BUILD FAILURE".into());
    raw.extend((0..60).map(|i| format!("Downloaded from central: https://repo/x{i}.pom (2 kB at 9 kB/s)")));
    raw.extend(owned(&["[ERROR] Failed to execute goal compile on project shop", "[INFO] Total time: 6 s"]));
    let out = squeeze(&raw, false);
    assert_eq!(
        out,
        [
            "... 50 lines (50 x Progress (#): #.#)",
            "[INFO] BUILD FAILURE",
            "... 60 lines (60 x Downloaded from central:)",
            "[ERROR] Failed to execute goal compile on project shop",
            "[INFO] Total time: 6 s"
        ]
    );
}

#[test]
fn framework_frames_fold_and_app_frames_stay() {
    let mut raw = owned(&[
        "[21:07:05 ERROR]: Could not pass event InventoryClickEvent to HugoShop v2.3.1",
        "java.lang.NullPointerException: item is null",
        "\tat dev.qdhshamiro.hugoshop.gui.ShopListener.onClick(ShopListener.java:88)",
    ]);
    raw.extend((0..20).map(|i| format!("\tat java.base/java.lang.reflect.Method{i}.invoke(Method.java:{i})")));
    raw.push("\tat dev.qdhshamiro.hugoshop.Main.run(Main.java:12)".into());
    raw.extend((0..15).map(|i| format!("\tat org.bukkit.plugin.Loader{i}.call(Loader.java:{i})")));
    raw.push("\t... 14 more".into());
    let mut log: Vec<String> = (0..80).map(|i| format!("[21:00:{i:02} INFO]: tick {i}")).collect();
    log.extend(raw);
    log.extend((0..40).map(|i| format!("[21:09:{i:02} INFO]: tock {i}")));
    let out = squeeze(&log, false);
    let at = out.iter().position(|l| l.contains("ShopListener.onClick")).expect("app frame");
    assert_eq!(out[at - 1], "java.lang.NullPointerException: item is null");
    assert!(out[at + 1].contains("Method0.invoke"), "{out:#?}");
    assert_eq!(out[at + 2], "\t... 19 frames");
    assert_eq!(out[at + 3], "\tat dev.qdhshamiro.hugoshop.Main.run(Main.java:12)");
    assert_eq!(out[at + 4], "\t... 15 frames");
    assert_eq!(out[at + 5], "\t... 14 more");
}

#[test]
fn runtime_frames_never_take_head_or_tail_room() {
    let mut raw: Vec<String> = (0..80).map(|i| format!("step {i} of the import")).collect();
    raw.push("Exception in thread \"main\" java.lang.IllegalStateException: shop is closed".into());
    raw.push("\tat dev.shop.Main.open(Main.java:41)".into());
    raw.extend((0..30).map(|i| format!("\tat java.base/java.lang.Thread{i}.run(Thread.java:{i})")));
    let out = squeeze(&raw, false);
    assert_eq!(
        out[out.len() - 4..],
        [
            "Exception in thread \"main\" java.lang.IllegalStateException: shop is closed",
            "\tat dev.shop.Main.open(Main.java:41)",
            "\tat java.base/java.lang.Thread0.run(Thread.java:0)",
            "\t... 29 frames"
        ],
        "{out:#?}"
    );
}

#[test]
fn a_trace_under_its_own_heading_keeps_the_app_frames() {
    let mut raw: Vec<String> = (0..70).map(|i| format!("test case_{i} ... ok")).collect();
    raw.extend(owned(&[
        "thread 'main' panicked at src/cart.rs:12:5:",
        "index out of bounds: the len is 3 but the index is 7",
        "stack backtrace:",
        "   0: rust_begin_unwind",
        "             at /rustc/90b35a62/library/std/src/panicking.rs:665:5",
        "   1: core::panicking::panic_fmt",
        "             at /rustc/90b35a62/library/core/src/panicking.rs:74:14",
        "   2: shop::cart::total",
        "             at ./src/cart.rs:12:5",
        "   3: core::ops::function::FnOnce::call_once",
        "             at /rustc/90b35a62/library/core/src/ops/function.rs:250:5",
        "error: test failed, to rerun pass `--lib`",
    ]));
    raw.extend((0..40).map(|i| format!("test later_{i} ... ok")));
    let out = squeeze(&raw, false);
    let at = out.iter().position(|l| l.starts_with("thread 'main' panicked")).expect("the panic");
    assert_eq!(
        out[at + 1..at + 8],
        [
            "index out of bounds: the len is 3 but the index is 7",
            "stack backtrace:",
            "   ... 4 frames",
            "   2: shop::cart::total",
            "             at ./src/cart.rs:12:5",
            "   ... 2 frames",
            "error: test failed, to rerun pass `--lib`"
        ],
        "{out:#?}"
    );
}

#[test]
fn passed_tests_and_backtrace_hints_never_stay() {
    let mut raw: Vec<String> = (0..70).map(|i| format!("test area::tests::case_{i} ... ok")).collect();
    raw.extend(owned(&[
        "test error::tests::rejects_a_missing_brace ... ok",
        "test cart::tests::adds_up ... FAILED",
        "test cart::tests::rounds ... ok",
        "",
        "thread 'cart::tests::adds_up' (7) panicked at src/cart.rs:12:5:",
        "assertion `left == right` failed",
        "  left: 1",
        " right: 2",
        "stack backtrace:",
        "   0: shop::cart::tests::adds_up",
        "             at ./src/cart.rs:12",
        "   1: core::ops::function::FnOnce::call_once",
        "             at /rustc/90b35a62/library/core/src/ops/function.rs:250",
        "   2: core::ops::function::FnOnce::call_once",
        "             at /rustc/90b35a62/library/core/src/ops/function.rs:250",
        "note: Some details are omitted, run with `RUST_BACKTRACE=full` for a verbose backtrace.",
        "",
        "test result: FAILED. 72 passed; 1 failed; finished in 0.02s",
    ]));
    assert_eq!(
        squeeze(&raw, false),
        [
            "... 71 lines (70 x test area::tests::case_# ...)",
            "test cart::tests::adds_up ... FAILED",
            "",
            "thread 'cart::tests::adds_up' (7) panicked at src/cart.rs:12:5:",
            "assertion `left == right` failed",
            "  left: 1",
            " right: 2",
            "stack backtrace:",
            "   0: shop::cart::tests::adds_up",
            "             at ./src/cart.rs:12",
            "   ... 4 frames",
            "",
            "test result: FAILED. 72 passed; 1 failed; finished in 0.02s"
        ]
    );
    assert!(!Line::new("test bench_total ... bench: 1,204 ns/iter (+/- 56)").noise);
    assert!(Line::new("note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace").noise);
}

#[test]
fn a_backtrace_hint_does_not_use_up_the_lines_after_an_error() {
    let tick = |from: usize| (from..from + 30).map(|i| format!("[21:00:{i:02} INFO]: tick {i}")).collect::<Vec<_>>();
    let mut raw = tick(0);
    raw.extend(owned(&[
        "thread 'a' (1) panicked at src/a.rs:1:1:",
        "the clock is readable: Clock(\"system time before epoch\")",
        "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        "",
        "---- b stdout ----",
        "",
        "thread 'b' (2) panicked at src/b.rs:2:2:",
    ]));
    raw.extend(tick(30));
    let out = squeeze(&raw, false);
    let at = out.iter().position(|l| l.starts_with("thread 'a'")).expect("the first panic");
    assert_eq!(
        out[at + 1..at + 6],
        [
            "the clock is readable: Clock(\"system time before epoch\")",
            "",
            "---- b stdout ----",
            "",
            "thread 'b' (2) panicked at src/b.rs:2:2:"
        ],
        "{out:#?}"
    );
}

#[test]
fn summaries_survive_and_hot_repeats_lead_the_gap_note() {
    let mut raw: Vec<String> = (0..60).map(|i| format!("[21:01:{i:02} INFO]: tick {i}")).collect();
    for i in 0..6 {
        raw.push(format!("[21:02:{i:02} WARN]: Can't keep up! Running {i}000ms behind"));
        raw.extend((0..5).map(|k| format!("test more_{i}_{k} ... ok")));
    }
    raw.push("test result: ok. 96 passed; 0 failed; 0 ignored; finished in 0.31s".into());
    raw.extend((0..30).map(|i| format!("   Doc-tests crate_{i}")));
    let out = squeeze(&raw, false);
    assert!(out.iter().any(|l| l.starts_with("test result: ok. 96 passed")), "{out:#?}");
    assert_eq!(out.iter().filter(|l| l.contains("Can't keep up")).count(), 2 + 1, "{out:#?}");
    assert!(out.iter().any(|l| l.contains("(4 x Can't keep up!")), "{out:#?}");
}

#[test]
fn a_table_is_no_log_whatever_comes_in_its_first_columns() {
    let varied = |row: fn(usize) -> String| Log::new(&(0..90).map(row).collect::<Vec<_>>()).varied();
    assert!(varied(|i| format!("{i:>5}.4 GB  {}d [OLD]  E:/games/{}", i % 9, "x".repeat(i + 1))));
    assert!(varied(|i| format!("{i} {} {}", i * 3, i * 7)));
    assert!(!varied(|i| format!("{i:>5}.4 GB  {}d read by worker {i}", i % 9)));
    assert!(!varied(|i| format!("[12:00:{:02} INFO]: Player {i} joined from 10.0.0.{i}", i % 60)));
}

#[test]
fn a_long_text_keeps_both_ends_and_says_which_lines_are_missing() {
    let mut raw: Vec<String> = (0..900).map(|i| format!("{} is line {i} of a text", "w".repeat(1 + i % 40))).collect();
    let out = Log::new(&raw).ends();
    let note = out.iter().position(|l| l.starts_with("... ")).expect("a note");
    let rest = raw.len() - (out.len() - note - 1);
    assert_eq!(out[note], format!("... lines {}-{rest} left out (see the full file)", note + 1));
    assert_eq!((&out[..note], &out[note + 1..]), (&raw[..note], &raw[rest..]));

    raw[440] = "w is line 440, and a text about an error is no error".into();
    raw[449] = "ERROR: the shop is closed".into();
    let out = Log::new(&raw).ends();
    assert!(out[note].ends_with(" left out (see the full file), among them:"), "{}", out[note]);
    assert_eq!(out[note + 1], "L450: ERROR: the shop is closed");
    let on = out.iter().position(|l| *l == format!("... from line {} on:", rest + 1)).expect("where it goes on");
    assert_eq!(out[on + 1..], raw[rest..]);
}

#[test]
fn a_text_in_reach_of_both_ends_has_no_note() {
    let raw: Vec<String> = (0..200).map(|i| format!("{} is line {i}", "w".repeat(1 + i % 40))).collect();
    assert_eq!(Log::new(&raw).ends(), raw);
}

#[test]
fn a_line_like_no_other_stays_in_a_log() {
    let step = |i: usize| {
        let (part, name) = (["api", "core", "ui"][i % 3], ["modal", "table", "chart"][i / 3 % 3]);
        format!("  [{i}/300] transform src/{part}/{name}{i}.js ({} kB) in {} ms", i % 60, i % 40)
    };
    let mut log: Vec<String> = (1..=300).map(step).collect();
    log.insert(180, "  chunk vendor-maps is 318 kB after minify, limit is 250 kB".into());
    let got = squeeze(&log, true);
    assert!(got.iter().any(|l| l.contains("chunk vendor-maps is 318 kB after minify")), "{got:?}");
    assert!(got.len() < 50, "{} lines", got.len());
    for i in 0..20u8 {
        let word = char::from(b'a' + i).to_string().repeat(5);
        log.insert(60 + usize::from(i) * 7, format!("  {word} said something of its own"));
    }
    let got = squeeze(&log, false);
    assert!(!got.iter().any(|l| l.contains("chunk vendor-maps")), "many such lines are no exceptions: {got:?}");
}
