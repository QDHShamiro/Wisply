use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::json;

use super::answer::{self, Answer};
use super::helper::{Flags, Run, Seen, read_event};
use super::store::{self, Job, Try};
use super::{Ask, duration, guard, learn, parse, runner, span, view};

fn s(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_string()).collect()
}

#[test]
fn parse_reads_flags_values_and_the_task() {
    let ask = parse(&s(&["build", "it", "--check", "cargo test", "--now", "--bg"])).unwrap();
    let want = Ask {
        task: "build it".into(),
        check: Some("cargo test".into()),
        when: Some("now".into()),
        bg: true,
        steps: 12,
        timeout_s: 900,
        ..Ask::default()
    };
    assert_eq!(ask, want);
    let ask = parse(&s(&[
        "x",
        "--done",
        "a | b",
        "--edit=src,docs",
        "--model",
        "Sonnet",
        "--steps",
        "5",
        "--timeout",
        "15m",
    ]))
    .unwrap();
    assert_eq!((ask.done, ask.edit), (s(&["a", "b"]), s(&["src", "docs"])));
    assert_eq!((ask.model.as_deref(), ask.steps, ask.timeout_s), (Some("sonnet"), 5, 900));
    assert_eq!(parse(&s(&["--check", "c", "--", "--odd task"])).unwrap().task, "--odd task");
}

#[test]
fn parse_refuses_what_a_job_cannot_be() {
    let err = |args: &[&str]| parse(&s(args)).unwrap_err();
    assert!(err(&["x"]).contains("pass check"));
    assert!(err(&["--check", "c"]).contains("say what the job is"));
    assert!(err(&["x", "--check", "c", "--model", "opus"]).contains("haiku, sonnet or ember"));
    assert!(err(&["x", "--check", "c", "--steps", "31"]).contains("1 to 30"));
    assert!(err(&["x", "--check", "c", "--timeout", "5s"]).contains("30s to 4h"));
    assert!(err(&["x", "--check", "c", "--now=1"]).contains("takes no value"));
    assert!(err(&["x", "--check"]).contains("needs a value"));
    assert!(err(&["x", "--wat", "1", "--check", "c"]).contains("unknown option"));
}

#[test]
fn durations_and_spans_read_and_print_short() {
    assert_eq!(duration("90"), Some(90));
    assert_eq!(duration("2m"), Some(120));
    assert_eq!(duration("15M"), Some(900));
    assert_eq!(duration("1.5h"), Some(5400));
    assert_eq!(duration("0"), None);
    assert_eq!(duration("abc"), None);
    assert_eq!((span(45), span(130), span(3900)), ("45s".into(), "2m10s".into(), "1h05m".into()));
}

#[test]
fn the_guard_lets_reads_builds_and_tests_through() {
    for line in [
        "git status",
        "git -C sub log --oneline -5",
        "git -C sub branch --show-current 2>/dev/null",
        "gh run list --branch \"$(git -C E:/x branch --show-current 2>/dev/null)\" --limit 5 2>&1 | head -20",
        "git branch --list 'feat/*' 2>&1",
        "cargo test -p wisply 2>&1 | tail -20",
        "FOO=1 cargo build --release",
        "sed -e s/a/b/ file.txt",
        "grep -e foo -r src",
        "gh pr checks 5",
        "gh run view 123 --log-failed",
        "gh api repos/o/r/pulls",
        "curl -s https://example.com",
        "curl -X GET https://example.com",
        "npm run build",
        "npm test",
        "wisply recall build",
        "pip install --dry-run x",
        "ls -la && echo done",
    ] {
        assert_eq!(guard::bash(line), None, "{line}");
    }
}

#[test]
fn the_guard_stops_what_needs_a_go() {
    for line in [
        "rm -rf target",
        "git push origin main",
        "git branch -D old 2>/dev/null",
        "git branch new-name 2> err.txt",
        "git commit -m x",
        "git reset --hard HEAD~1",
        "gh pr merge 5",
        "gh api -X POST repos/o/r/issues",
        "gh api repos/o/r/issues -f title=x",
        "curl -d a=b https://x",
        "curl -X POST https://x",
        "curl --data-binary @f https://x",
        "npm publish",
        "npm run deploy",
        "npm i -g x",
        "cargo publish",
        "pip install requests",
        "docker push img",
        "sudo ls",
        "bash -c 'rm -rf /tmp/x'",
        "cmd /c del x",
        "powershell -NoProfile -Command \"Remove-Item x\"",
        "powershell -enc ZQBjAGgAbwA=",
        "find . -name '*.tmp' -delete",
        "find . -exec rm {} ;",
        "wisply job x --check y",
        "shutdown /s",
        "ssh host ls",
        "vercel --prod",
        "taskkill /im x.exe /f",
    ] {
        let why = guard::bash(line);
        assert!(why.as_deref().is_some_and(|w| w.starts_with("NEEDS-GO: ")), "{line}: {why:?}");
    }
}

#[test]
fn paths_compare_in_one_spelling() {
    if cfg!(windows) {
        assert_eq!(guard::norm(r"E:\Wisply-Job\src\..\Cargo.toml"), "e:/wisply-job/cargo.toml");
        assert_eq!(guard::norm("/e/x/./y"), "e:/x/y");
    } else {
        assert_eq!(guard::norm("/home/u/Proj/src/../a.rs"), "/home/u/Proj/a.rs");
    }
    assert!(guard::inside("e:/a/b", "e:/a"));
    assert!(guard::inside("e:/a", "e:/a"));
    assert!(!guard::inside("e:/ab", "e:/a"));
}

#[test]
fn answers_parse_with_markdown_and_continuation_lines() {
    let text = "Here it is.\n**RESULT:** built ok\n- PROOF: `cargo test` 42 passed\n  and clippy clean\nFILES: none\n\
                NEEDS-GO: none\nREPEAT: cargo test -p x\nDONE: tests=yes | docs=no (missing)";
    let want = Answer {
        result: "built ok".into(),
        proof: "cargo test 42 passed and clippy clean".into(),
        files: "none".into(),
        repeat: "cargo test -p x".into(),
        needs_go: "none".into(),
        done: "tests=yes | docs=no (missing)".into(),
    };
    assert_eq!(answer::parse(text), want);
    assert!(answer::none("None.") && answer::none("Keine") && !answer::none("src/a.rs"));
}

#[test]
fn done_items_match_by_name_then_by_place() {
    let got = answer::done(&s(&["tests pass", "docs updated"]), "tests=yes | docs=no (missing)");
    assert_eq!(got, [("tests pass".into(), true, String::new()), ("docs updated".into(), false, "missing".into())]);
    let got = answer::done(&s(&["build is green", "no warnings"]), "1=yes | 2=ja");
    assert!(got.iter().all(|(_, yes, _)| *yes));
    assert_eq!(answer::done(&s(&["x"]), ""), [("x".into(), false, "not answered".into())]);
}

#[test]
fn heavy_commands_are_builds_and_test_runs() {
    for line in
        ["cargo test -p x", "rtk cargo build", "npm run build", "FOO=1 make", "python -m pytest", "./gradlew build"]
    {
        assert!(answer::looks_heavy(line), "{line}");
    }
    for line in ["npm run lint", "git status", "cargo fmt", "echo hi"] {
        assert!(!answer::looks_heavy(line), "{line}");
    }
    assert!(answer::looks_heavy("echo hi && cargo clippy"));
}

#[test]
fn savings_count_warm_turns_and_kept_out_tokens_minus_the_helper() {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(close(answer::saved(10, 100_000, "sonnet", 0, 0.0), 0.3));
    assert!(close(answer::saved(10, 100_000, "sonnet", 10_000, 0.05), 0.2875));
    assert!(close(answer::saved(10, 100_000, "claude-opus-5-5", 0, 0.0), 0.5));
    assert_eq!((answer::kept_out(1000, 2000, 3000), answer::kept_out(1, 1, 1)), (2000, 0));
}

#[test]
fn the_task_text_carries_the_check_and_the_retry() {
    let job = Job { task: "t".into(), dir: "e:/p".into(), check: Some("cargo test".into()), ..Job::default() };
    let text = answer::task(&job, Some("boom"));
    assert!(text.contains("Pass check Wisply runs afterwards: cargo test"), "{text}");
    assert!(text.contains("A first try did not pass: boom"), "{text}");
    assert!(answer::rules(&job).contains("NEEDS-GO"));
}

#[test]
fn learned_tools_need_similar_words_and_a_plain_line() {
    assert_eq!(
        learn::words("Run the cargo tests for wisply and fix it"),
        s(&["run", "cargo", "tests", "wisply", "fix"])
    );
    let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(close(learn::jaccard(&learn::words("cargo test wisply"), &learn::words("run cargo test wisply")), 0.75));
    assert!(close(learn::jaccard(&[], &[]), 0.0));
    assert_eq!(learn::slug("Prüfe die Größe der Builds"), "job-pruefe-die-groesse-der");
    assert_eq!(learn::slug("!!! ???"), "job-task");
    assert_eq!(learn::slug("abcdefghijklmnopqrstuvwxyz abcdefghijklmnop"), "job-abcdefghijklmnopqrstuvwxyz");
    assert_eq!(learn::plain(" `cargo test -p wisply` "), Ok("cargo test -p wisply".into()));
    for bad in ["none", "", "git push", "rm -rf target", "for x in a; do echo {x}; done"] {
        assert!(learn::plain(bad).is_err(), "{bad}");
    }
}

#[test]
fn claude_events_count_tools_and_read_the_result() {
    let mut seen = Seen::default();
    read_event(
        &mut seen,
        &json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "input": {"command": "cargo test"}}, {"type": "text", "text": "x"}]}}),
    );
    read_event(
        &mut seen,
        &json!({"type": "result", "result": "RESULT: ok", "total_cost_usd": 0.012, "num_turns": 3,
            "usage": {"input_tokens": 10, "cache_creation_input_tokens": 2000,
                "cache_read_input_tokens": 9000, "output_tokens": 300}}),
    );
    assert_eq!((seen.steps, seen.bash.clone(), seen.answer.as_str()), (1, s(&["cargo test"]), "RESULT: ok"));
    assert_eq!((seen.turns, seen.input, seen.written, seen.read, seen.output), (3, 10, 2000, 9000, 300));
    assert!(seen.error.is_empty() && (seen.cost - 0.012).abs() < 1e-12);
    read_event(&mut seen, &json!({"type": "result", "is_error": true, "subtype": "error_max_turns"}));
    assert_eq!(seen.error, "error_max_turns");
}

#[test]
fn codex_events_count_each_item_once() {
    let mut seen = Seen::default();
    for event in [
        json!({"type": "item.started", "item": {"id": "i1", "type": "command_execution", "command": "cargo test"}}),
        json!({"type": "item.completed", "item": {"id": "i1", "type": "command_execution", "command": "cargo test"}}),
        json!({"type": "item.completed", "item": {"id": "i2", "type": "file_change",
            "changes": [{"path": "src/a.rs", "kind": "update"}]}}),
        json!({"type": "item.completed", "item": {"id": "i3", "type": "reasoning", "text": "hm"}}),
        json!({"type": "item.completed", "item": {"id": "i4", "type": "agent_message", "text": "RESULT: done"}}),
        json!({"type": "turn.completed", "usage": {"input_tokens": 5000, "cached_input_tokens": 4000, "output_tokens": 200}}),
    ] {
        read_event(&mut seen, &event);
    }
    assert_eq!((seen.steps, seen.bash.clone()), (2, s(&["cargo test", "src/a.rs"])));
    assert_eq!(
        (seen.answer.as_str(), seen.input, seen.read, seen.output, seen.turns),
        ("RESULT: done", 1000, 4000, 200, 1)
    );
    read_event(&mut seen, &json!({"type": "turn.failed", "error": {"message": "boom"}}));
    assert_eq!(seen.error, "boom");
}

#[test]
fn changes_are_new_moved_and_gone_files() {
    let snap = |files: &[(&str, u128)]| {
        ("root".to_string(), files.iter().map(|(p, t)| ((*p).to_string(), (1, *t))).collect::<BTreeMap<_, _>>())
    };
    let before = snap(&[("a", 1), ("b", 2), ("d", 4)]);
    let after = snap(&[("a", 1), ("b", 3), ("c", 1)]);
    assert_eq!(runner::changed(&before, &after), s(&["b", "c", "d"]));
}

#[test]
fn the_summary_keeps_only_lines_worth_showing() {
    let said = Answer {
        result: "built".into(),
        proof: "42 passed".into(),
        files: "none".into(),
        needs_go: "none".into(),
        repeat: "cargo test".into(),
        ..Answer::default()
    };
    assert_eq!(runner::summary(&said), "RESULT: built\nPROOF: 42 passed");
}

#[test]
fn job_ids_count_up_and_nothing_else_is_an_id() {
    assert!(store::is_id("j7") && store::is_id("j12"));
    assert!(!store::is_id("j") && !store::is_id("jx") && !store::is_id("7") && !store::is_id("j1/.."));
    let home = std::env::temp_dir().join(format!("wisply-job-ids-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let (one, dir) = store::new_id(&home).unwrap();
    let (two, _) = store::new_id(&home).unwrap();
    assert_eq!((one.as_str(), two.as_str(), dir.is_dir()), ("j1", "j2", true));
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn edit_jobs_are_never_learned_and_a_kit_proof_is_the_output_end() {
    let mut job = Job { check: Some("python -m unittest -q".into()), ..Job::default() };
    assert!(runner::learnable(&job));
    job.edit = vec![".".into()];
    assert!(!runner::learnable(&job), "a replayed edit would claim a fix that was never made");
    job.edit.clear();
    job.check = None;
    assert!(!runner::learnable(&job));
    let out = "..\n----------\nRan 2 tests in 0.000s\n\nOK\n";
    assert_eq!(runner::tail_line(out, 2), "Ran 2 tests in 0.000s | OK");
    assert_eq!(runner::tail_line("", 3), "");
}

#[test]
fn a_needs_go_report_names_the_go_once() {
    let job = Job {
        id: "j9".into(),
        state: "needs-go".into(),
        answer: "RESULT: did not push\nNEEDS-GO: push to orig".into(),
        why: "push to origin main".into(),
        ..Job::default()
    };
    let text = view::report(Path::new("."), &job);
    assert_eq!(text.matches("NEEDS-GO").count(), 1, "{text}");
    assert!(text.contains("NEEDS-GO: push to origin main") && text.contains("RESULT: did not push"), "{text}");
    assert_eq!([view::usd(0.002), view::usd(0.0), view::usd(0.25)], ["<$0.01", "$0.00", "$0.25"]);
}

#[test]
fn a_go_holds_the_job_only_while_its_own_check_fails() {
    let home = std::env::temp_dir().join(format!("wisply-job-go-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("config.json"), r#"{"job_notify": false}"#).unwrap();
    let try_once = |end: &str, done: &str| {
        let (id, _) = store::new_id(&home).unwrap();
        let mut job = Job { id, done: s(&["failing job named"]), ..Job::default() };
        let text = format!("RESULT: the build job never started\nDONE: failing job named={done}\nNEEDS-GO: re-run it");
        let tried = Try { end: end.into(), why: "re-run it".into(), ..Try::default() };
        let run = Run { tried, said: answer::parse(&text), bash: Vec::new() };
        let next = runner::after_try(&home, &mut job, &run, None, &Flags::default());
        (job, next)
    };
    let (job, next) = try_once("needs-go", "yes (build)");
    assert!(matches!(next, Ok(runner::Outcome::Final)));
    assert_eq!(job.state, "passed", "advice for later must not hold a job whose items are all done");
    let text = view::report(&home, &job);
    assert!(text.contains("NEEDS-GO: re-run it") && !text.contains("back to you"), "{text}");
    let (job, next) = try_once("needs-go", "no (no access)");
    assert!(matches!(next, Ok(runner::Outcome::Final)));
    assert_eq!((job.state.as_str(), job.why.as_str()), ("needs-go", "re-run it"));
    let (job, next) = try_once("answered", "no (no access)");
    assert!(matches!(next, Err(why) if why.starts_with("not done: failing job named")));
    assert_eq!(job.state, "", "a failed try goes back to the runner for its retry");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_helper_model_follows_the_flag_then_the_setting_then_the_check() {
    assert_eq!(super::model_for(Some("haiku".into()), "sonnet", false), "haiku");
    assert_eq!(super::model_for(None, "sonnet", true), "sonnet");
    assert_eq!(super::model_for(None, "haiku", false), "haiku");
    assert_eq!(super::model_for(None, "auto", true), "haiku", "a check command proves the work");
    assert_eq!(super::model_for(None, "auto", false), "sonnet", "facts without a check need the stronger helper");
    assert_eq!(super::model_for(None, "ember", false), "ember", "job_model ember keeps every job on this PC");
}

#[test]
fn ember_jobs_run_through_claude_code_and_need_ember_on() {
    assert_eq!(super::ember_with("ember", "auto".into(), true).unwrap(), "claude");
    assert_eq!(super::ember_with("ember", "claude".into(), true).unwrap(), "claude");
    assert!(super::ember_with("ember", "codex".into(), true).unwrap_err().contains("not Codex"));
    assert!(super::ember_with("ember", "auto".into(), false).unwrap_err().contains("wisply ember setup"));
    assert_eq!(super::ember_with("haiku", "codex".into(), false).unwrap(), "codex", "other models keep their app");
    let ask = parse(&s(&["sum it up", "--check", "c", "--model", "Ember"])).unwrap();
    assert_eq!(ask.model.as_deref(), Some("ember"));
    assert!(parse(&s(&["x", "--model", "gpt"])).unwrap_err().contains("ember"));
}

#[test]
fn a_none_go_with_a_remark_stays_none_and_a_sentence_is_no_check() {
    let said = answer::parse("RESULT: ran the tests\nNEEDS-GO: none\nNotes for you: recall failed, so I ran them");
    assert_eq!(said.needs_go, "none");
    assert!(answer::none(&said.needs_go));
    for text in ["none. If you meant another run, send its ID", "None (read-only job)", "nothing", "n/a - read only"] {
        assert!(answer::none(text), "{text}");
    }
    for text in ["push to origin main", "no remote; pushing needs your go"] {
        assert!(!answer::none(text), "{text}");
    }
    let known = |w: &str| ["cargo", "npm", "python"].contains(&w);
    assert!(answer::prose("the unit test run finishes with exit code 0 and reports the pass count", known));
    assert!(answer::prose("All tests pass and the docs are updated.", known));
    for check in [
        "cargo test -p wisply",
        "python -m unittest -q",
        "all tests pass",
        "npm run test lint",
        "make test lint all",
        "grep OK out.txt",
        "test results are green",
    ] {
        assert!(!answer::prose(check, known), "{check}");
    }
}

#[test]
fn long_answer_lines_end_at_a_word() {
    let said = Answer { result: "word ".repeat(400), proof: "short proof".into(), ..Answer::default() };
    let text = runner::summary(&said);
    let first = text.lines().next().unwrap_or_default();
    assert!(first.starts_with("RESULT: word") && first.ends_with("word\u{2026}"), "{first}");
    assert!(first.chars().count() <= "RESULT: ".len() + 1501, "{}", first.chars().count());
    assert!(text.contains("PROOF: short proof"));
    assert_eq!(runner::cut("abc def", 100), "abc def");
}

#[test]
fn a_list_answer_stays_a_list_and_long_lists_are_counted() {
    let said = answer::parse(
        "RESULT: 3 annotations:\n- failure a.rs:1 boom\n- **notice** b.rs:2 hint\n- warning c.rs:3 slow\n\
         PROOF: gh api returned 3 entries",
    );
    assert_eq!(said.result, "3 annotations:\n  - failure a.rs:1 boom\n  - notice b.rs:2 hint\n  - warning c.rs:3 slow");
    assert_eq!(said.proof, "gh api returned 3 entries");
    // A list of LIST_MAX items with a few lines around it still comes back whole.
    let some: Vec<String> = (1..=14).map(|n| format!("- item {n}")).collect();
    let text = runner::summary(&answer::parse(&format!("RESULT: assets\n- release ok\n{}", some.join("\n"))));
    assert!(text.contains("  - item 14") && !text.contains("more"), "{text}");
    let items: Vec<String> = (1..=30).map(|n| format!("- item {n}")).collect();
    let text = runner::summary(&answer::parse(&format!("RESULT: many\n{}", items.join("\n"))));
    assert!(text.contains("  - item 23\n  \u{2026} 7 more"), "{text}");
    assert!(!text.contains("item 24"), "{text}");
}
