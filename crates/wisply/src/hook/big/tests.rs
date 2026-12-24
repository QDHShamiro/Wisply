use super::super::tests::{SLOW_CI, big_log, logged, scratch, session};
use super::super::{Paths, run, slashed};
use super::*;
use std::time::Instant;

/// What Claude Code hands over: the start of the output, and where the whole of it lies.
fn event(paths: &Paths, sid: &str, cmd: &str, text: &str) -> Vec<u8> {
    let file = paths.state.join("tool results").join("b1.txt");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, text).unwrap();
    let start: String = text.chars().take(30_000).collect();
    json!({
        "session_id": sid, "tool_name": "Bash", "tool_use_id": "toolu_1", "tool_input": {"command": cmd}, "cwd": "/w",
        "tool_response": {"stdout": start, "stderr": "warn: x", "interrupted": false, "isImage": false,
                          "persistedOutputPath": file, "persistedOutputSize": text.len()}
    })
    .to_string()
    .into_bytes()
}

fn shown(paths: &Paths, sid: &str, cmd: &str, text: &str) -> Option<String> {
    let reply = run(&event(paths, sid, cmd, text), paths, Instant::now(), SLOW_CI).0?;
    let reply: Value = serde_json::from_str(&reply).unwrap();
    let updated = &reply["hookSpecificOutput"]["updatedToolOutput"];
    let keys: Vec<&String> = updated.as_object().unwrap().keys().collect();
    assert!(!keys.iter().any(|k| k.starts_with("persisted")), "{keys:?}");
    assert_eq!(updated["stderr"], "warn: x");
    Some(updated["stdout"].as_str().unwrap().to_owned())
}

fn source(lines: usize) -> String {
    (1..=lines).map(|i| format!("    let row_{i} = table.get({i}).expect(\"row {i} of the table\");\n")).collect()
}

#[test]
fn a_long_file_comes_as_a_page_that_says_how_to_go_on() {
    let paths = scratch("page");
    let text = source(2000);
    let view = shown(&paths, &session(false), "sed -n '1,2000p' src/table.rs", &text).expect("a page");
    assert!(view.chars().count() < 29_000 && view.chars().count() > 27_000, "{}", view.chars().count());
    let (body, note) = view.rsplit_once('\n').unwrap();
    let n = body.lines().count();
    assert_eq!(body, text.lines().take(n).collect::<Vec<_>>().join("\n"), "whole lines, untouched");
    let file = slashed(&paths.state.join("tool results").join("b1.txt"));
    assert!(note.starts_with(&format!("[wisply] lines {}-2,000 left out (~", n + 1)), "{note}");
    assert!(note.contains(&format!("Go on with Read, offset {}, limit ", n + 1)) && note.ends_with(&file), "{note}");
    let limit: usize = note.split("limit ").nth(1).unwrap().split(':').next().unwrap().parse().unwrap();
    assert!(limit.abs_diff(n) < n / 10, "the next page is about as long: {limit} after {n}");
    let entry = &logged(&paths)[0];
    assert_eq!((&entry["act"], &entry["why"], &entry["cmd"]), (&json!("big"), &json!("page"), &json!("sed")));
    assert_eq!(entry["in"], json!(text.chars().count()));
    assert_eq!(entry["shown"], json!(view.chars().count()));
    assert!(entry.get("out").is_none(), "a page is no saving: {entry}");
}

#[test]
fn what_the_last_steps_print_stands_at_the_end_of_the_page() {
    let paths = scratch("steps");
    let text = source(2000) + "RUN\nall rows fine\nEXIT=0\n";
    let view = |cmd: &str| shown(&paths, &session(false), cmd, &text).expect("a page");
    let steps = view("cat src/table.rs; echo RUN; node check.js; echo EXIT=$?");
    assert!(steps.chars().count() < 29_000 && steps.ends_with("\nRUN\nall rows fine\nEXIT=0"), "{steps}");
    let lines: Vec<&str> = steps.lines().collect();
    let note = lines.iter().position(|l| l.starts_with("[wisply] lines ")).unwrap();
    let last: usize = lines[note].split(['-', ' ']).nth(3).unwrap().replace(',', "").parse().unwrap();
    assert_eq!(Some(lines[note - 1]), text.lines().nth(note - 1), "the start is whole");
    assert_eq!(Some(lines[note + 1]), text.lines().nth(last), "and so is the end: {}", lines[note]);
    let alone = view("cd app && cat src/table.rs");
    assert!(alone.lines().last().unwrap().starts_with("[wisply] lines "), "a file is read on from its start");
}

#[test]
fn a_long_log_or_search_comes_in_short_with_the_saved_file_named() {
    let paths = scratch("short");
    let log = big_log().repeat(4);
    let view = shown(&paths, &session(false), "npm test 2>&1", &log).expect("a short form");
    assert!(view.starts_with("wisply squeezed 2,401 lines"), "{view}");
    assert!(view.contains("ERROR upload failed: connection refused") && view.len() < 12_000, "{view}");
    assert!(view.lines().next().unwrap().ends_with("tool results/b1.txt"), "{view}");
    assert!(!paths.out.exists(), "the saved file is enough");
    let hits: String =
        (0..900).map(|i| format!("src/part{}.rs:{}:    call_{i}(alpha, beta);\n", i / 9, i + 1)).collect();
    let view = shown(&paths, &session(false), "grep -rn call_ src", &hits).expect("a short form");
    assert!(view.starts_with("wisply squeezed 900 lines") && view.chars().count() < 5_000, "{view}");
    let rows = logged(&paths);
    assert_eq!(rows.iter().map(|e| e["why"].clone()).collect::<Vec<_>>(), ["short", "short"]);
    let name = rows[1]["ref"].as_str().expect("a capped output has a ref");
    assert!(view.lines().last().unwrap().contains(&format!("wisply more {name} --grep")), "{view}");
    assert!(view.lines().next().unwrap().ends_with(&format!("{name}.txt")), "{view}");
    assert_eq!(fs::read_to_string(paths.out.join(format!("{name}.txt"))).unwrap().trim_end(), hits.trim_end());
    assert_eq!((&rows[1]["act"], &rows[1]["what"]), (&json!("big"), &json!("grep -rn call_ src")));
    assert!(rows[0].get("ref").is_none() && rows[1]["shown"] == json!(view.chars().count()), "{rows:?}");
    assert_eq!(crate::kept::session_refs(&paths.state, &session(false), 5).len(), 1);
}

#[test]
fn json_is_folded_and_a_list_of_files_gets_a_shorter_page() {
    let paths = scratch("json");
    let row = |i: usize| json!({"id": i, "status": if i == 700 { "failed" } else { "paid" }, "note": "a".repeat(20)});
    let rows = Value::Array((0..1500).map(row).collect());
    let indented = serde_json::to_string_pretty(&json!({"total": 1500, "orders": &rows})).unwrap();
    for (cmd, text) in [("head -c 900000 orders.json", rows.to_string()), ("cat orders.json", indented)] {
        let view = shown(&paths, &session(false), cmd, &text).expect("json");
        assert!(view.contains("1500 items") && view.contains("\"failed\"") && view.len() < 5000, "{cmd}: {view}");
    }
    let words: Map<String, Value> = (0..1500).map(|i| (format!("key{i}"), json!("a text of the app"))).collect();
    let words = serde_json::to_string_pretty(&words).unwrap();
    let view = shown(&paths, &session(false), "cat en.json", &words).expect("a page");
    assert!(view.starts_with("{\n  \"key") && view.contains("Go on with Read"), "no list, so nothing to fold");
    let files: String = (0..1500).map(|i| format!("./src/some/folder/of/the/project/File{i}.java\n")).collect();
    let view = shown(&paths, &session(false), "find . -name '*.java'", &files).expect("a page");
    assert!(view.starts_with("./src/some") && view.chars().count() < 12_400, "{}", view.chars().count());
    assert!(view.contains("-1,500 left out"), "{view}");
}

#[test]
fn a_repeated_cat_shows_the_page_again_and_never_unchanged() {
    let paths = scratch("again");
    let text = source(700);
    let file = paths.state.join("table.rs");
    fs::create_dir_all(&paths.state).unwrap();
    fs::write(&file, &text).unwrap();
    let cmd = format!("cat '{}'", slashed(&file));
    for _ in 0..2 {
        let view = shown(&paths, &session(false), &cmd, &text).expect("a page");
        assert!(view.starts_with("    let row_1 =") && view.contains("-700 left out"), "{view}");
    }
}

#[test]
fn the_control_sample_and_a_lost_file_keep_the_preview_of_claude_code() {
    let paths = scratch("kept");
    assert_eq!(shown(&paths, &session(true), "cat a.rs", &source(900)), None);
    let input = event(&paths, &session(false), "cat a.rs", &source(900));
    fs::remove_file(paths.state.join("tool results").join("b1.txt")).unwrap();
    assert!(run(&input, &paths, Instant::now(), SLOW_CI).0.is_none());
    assert_eq!(logged(&paths).iter().map(|e| e["act"].clone()).collect::<Vec<_>>(), ["big", "big"]);
}

#[test]
fn lines_are_cleaned_clipped_and_counted_as_in_the_file() {
    let long = "x".repeat(2500);
    let text = format!("a\r\n\n\x1b[31mred\x1b[0m\n10 %\r20 %\n{long}\nend\n");
    assert_eq!(
        page(&text, None, 28_000, 0, "C:/f.txt"),
        format!(
            "a\n\nred\n20 %\n{}... (+500 chars)\nend\n[wisply] lines cut at 2,000 characters, all of it: C:/f.txt",
            &long[..2000]
        )
    );
    let small = page(&text, None, 12, 0, "f");
    assert_eq!(
        small,
        "a\n\nred\n20 %\n[wisply] lines 5-6 left out (~626 tokens). Go on with Read, offset 5, limit 1: f"
    );
    assert_eq!(page("a\nb\n", None, 28_000, 0, "f"), "a\nb");
    let start = page("a\nb\nc", Some(52_000_000), 4, 0, "f");
    assert_eq!(
        start,
        "a\nb\n[wisply] line 3 and all after it left out (52 MB in all). Go on with Read, offset 3, limit 1: f"
    );
}

#[test]
fn the_page_follows_a_lower_limit_of_claude_code() {
    let paths = scratch("limit");
    let mut input: Value = serde_json::from_slice(&event(&paths, &session(false), "cat a.rs", &source(2000))).unwrap();
    input["tool_response"]["stdout"] = json!(source(2000)[..10_000]);
    let reply = run(input.to_string().as_bytes(), &paths, Instant::now(), SLOW_CI).0.expect("a page");
    let reply: Value = serde_json::from_str(&reply).unwrap();
    let view = reply["hookSpecificOutput"]["updatedToolOutput"]["stdout"].as_str().unwrap();
    assert!((9_000..10_400).contains(&view.chars().count()), "{}", view.chars().count());
}
