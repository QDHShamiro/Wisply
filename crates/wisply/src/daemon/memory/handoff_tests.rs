use std::fs::File;

use super::super::ledger::TAIL_BYTES;
use super::*;

const TRIES: usize = 5;
const SHARE_OF_DEADLINE: u32 = 4;

fn timed(path: &Path) -> (String, Duration) {
    (0..TRIES)
        .map(|_| {
            let t = std::time::Instant::now();
            (from_transcript(path, &[]), t.elapsed())
        })
        .min_by_key(|(_, took)| *took)
        .unwrap()
}

fn in_time(took: Duration) -> bool {
    wisply_proto::hook_limit(&["hook", "compact"]).is_some_and(|limit| took < limit / SHARE_OF_DEADLINE)
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lt-handoff-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_transcript(dir: &Path, rows: &[String]) -> PathBuf {
    let path = dir.join("t.jsonl");
    fs::write(&path, rows.join("\n") + "\n").unwrap();
    path
}

fn user(text: &str) -> String {
    serde_json::json!({"type": "user", "message": {"content": text}}).to_string()
}

fn said(text: &str) -> String {
    serde_json::json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}}).to_string()
}

fn edit(path: &str) -> String {
    serde_json::json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Edit", "input": {"file_path": path}}]}})
        .to_string()
}

#[test]
fn a_made_up_transcript_gives_goal_decisions_files_and_open_points() {
    let dir = folder("made");
    let rows = vec![
        user("Build a cache for the shop prices so the page loads faster"),
        said("Let me look at the code first."),
        said("Root cause: the price query runs once per item, so I chose one batched query instead."),
        edit("/work/shop/src/prices.rs"),
        edit("/work/shop/src/prices.rs"),
        edit("/work/shop/src/cache.rs"),
        user("also keep the cache for five minutes only"),
        said("Decided to expire entries after 300 s because stale prices cost orders."),
    ];
    let path = write_transcript(&dir, &rows);
    let text = from_transcript(&path, &["#4 add a test for the expiry".to_string()]);
    assert!(text.contains("Goal: Build a cache for the shop prices"), "{text}");
    assert!(text.contains("Latest request: also keep the cache for five minutes only"), "{text}");
    assert!(text.contains("one batched query instead") && text.contains("expire entries after 300 s"), "{text}");
    assert!(!text.contains("Let me look at the code") && !text.contains("Where it stands:"), "{text}");
    assert!(text.contains("  - /work/shop/src/prices.rs\n  - /work/shop/src/cache.rs"), "{text}");
    assert_eq!(text.matches("prices.rs").count(), 1, "{text}");
    assert!(text.contains("Open to-dos:\n  - #4 add a test for the expiry"), "{text}");
    assert!(text.chars().count() <= HARD_CAP);
    save(&dir, "sess-1", &text);
    assert_eq!(take(&dir, "sess-1").as_deref(), Some(text.as_str()));
    assert_eq!(take(&dir, "sess-1"), None);
    assert_eq!(take(&dir, "../x"), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn answers_later_requests_the_state_and_pull_requests_are_handed_over() {
    let dir = folder("answers");
    let asked = "Which queue should the export job use?";
    let rows = vec![
        user("/feature-god move the export job to a new queue"),
        serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]},
            "toolUseResult": {"questions": [{"question": asked}], "answers": {asked: "The new worker queue"}}})
        .to_string(),
        user("keep the old endpoint working for one release"),
        user("write the migration note"),
        said("The wrapper is in place and the checks are green: https://github.com/o/r/pull/12"),
    ];
    let path = write_transcript(&dir, &rows);
    let text = from_transcript(&path, &[]);
    let top = "Goal: move the export job to a new queue\nRequests since then:\n  - keep the old endpoint working for one release\nLatest request: write the migration note\nYour answers to questions:\n  - Which queue should the export job use? -> The new worker queue\n";
    assert!(text.contains(top), "{text}");
    assert!(text.contains("Where it stands:\n  - The wrapper is in place"), "{text}");
    assert!(text.contains("Pull requests:\n  - https://github.com/o/r/pull/12"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_followed_session_keeps_what_the_end_of_the_file_no_longer_shows() {
    let dir = folder("followed");
    let asked = "What happens to the old parser?";
    let rows = vec![
        user("Port the importer to the new parser"),
        serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]},
            "toolUseResult": {"questions": [{"question": asked}], "answers": {asked: "keep it behind a flag"}}})
        .to_string(),
        said("Decided to drop the cache because two customers depend on fresh rows."),
    ];
    let path = write_transcript(&dir, &rows);
    assert!(!for_compact(&dir, "sess-2", &path, "web", |_| Vec::new()).is_empty());
    let mut grown = fs::read_to_string(&path).unwrap();
    for n in 0..9_000 {
        grown.push_str(&edit(&format!("/work/imp/src/f{}.rs", n % 50)));
        grown.push('\n');
        let result = serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "x".repeat(120)}]}});
        grown.push_str(&format!("{result}\n"));
    }
    fs::write(&path, grown).unwrap();
    assert!(fs::metadata(&path).unwrap().len() > 2 * TAIL_BYTES);
    assert!(!from_transcript(&path, &[]).contains("behind a flag"));
    let kept = for_compact(&dir, "sess-2", &path, "web", |_| Vec::new());
    assert!(kept.contains("behind a flag") && kept.contains("Goal: Port the importer"), "{kept}");
    assert_eq!(kept.matches("/work/imp/src/").count(), FILES_SHORT, "{kept}");
    assert!(!kept.contains(DECIDED) && !kept.contains("drop the cache"), "{kept}");
    save_cleared(&dir, "C:/work/imp", "sess-2", &path);
    let cleared = take_cleared(&dir, "C:/work/imp").unwrap();
    assert!(cleared.contains(DECIDED) && cleared.contains("drop the cache"), "{cleared}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_second_summary_names_only_what_came_after_the_first() {
    let dir = folder("second");
    let opened = |n: u32| {
        serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1",
            "content": format!("https://github.com/o/r/pull/{n}\n")}]}})
        .to_string()
    };
    let mut rows =
        vec![user("Port the importer to the new parser"), edit("/work/imp/a.rs"), edit("/work/imp/b.rs"), opened(7)];
    let path = write_transcript(&dir, &rows);
    let first = for_compact(&dir, "sess-9", &path, "web", |_| Vec::new());
    assert!(first.contains("a.rs") && first.contains("b.rs") && first.contains("/pull/7"), "{first}");
    assert_eq!(for_compact(&dir, "sess-9", &path, "web", |_| Vec::new()), first, "a summary that failed took nothing");
    ledger::handed_over(&dir, "sess-9");
    rows.extend([edit("/work/imp/b.rs"), edit("/work/imp/c.rs"), opened(8)]);
    fs::write(&path, rows.join("\n") + "\n").unwrap();
    let second = for_compact(&dir, "sess-9", &path, "web", |_| Vec::new());
    assert!(second.contains("Changed files:\n  - /work/imp/b.rs\n  - /work/imp/c.rs"), "{second}");
    assert!(second.contains("/pull/8") && !second.contains("a.rs") && !second.contains("/pull/7"), "{second}");
    save_cleared(&dir, "C:/work/imp", "sess-9", &path);
    let cleared = take_cleared(&dir, "C:/work/imp").unwrap();
    assert!(cleared.contains("a.rs") && cleared.contains("/pull/7") && cleared.contains("/pull/8"), "{cleared}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn outside_a_project_the_touched_files_name_it_and_the_goal_comes_from_the_words() {
    let dir = folder("proj");
    let shop = dir.join("shop");
    fs::create_dir_all(shop.join("src")).unwrap();
    fs::write(shop.join("Cargo.toml"), "[package]\nname = \"shop\"\n").unwrap();
    let file = shop.join("src").join("prices.rs").display().to_string();
    let rows = vec![
        user("Make the price page faster"),
        said("Decided to batch the price query because it ran once per item."),
        edit(&file),
    ];
    let path = write_transcript(&dir, &rows);
    let mut asked = String::new();
    let text = for_compact(&dir, "sess-3", &path, "", |p| {
        asked = p.to_string();
        vec!["#7 cache the prices".to_string()]
    });
    assert_eq!(asked, "shop");
    assert_eq!(project_in(&text).as_deref(), Some("shop"), "{text}");
    assert!(text.contains("Open to-dos:\n  - #7 cache the prices"), "{text}");
    let goal = goal_in(&text);
    assert_eq!(goal, "Make the price page faster", "{text}");
    assert!(!goal.contains("prices.rs") && !goal.contains("#7"), "{goal}");
    let inside = for_compact(&dir, "sess-3", &path, "web", |p| {
        assert_eq!(p, "web");
        Vec::new()
    });
    assert_eq!(project_in(&inside), None, "{inside}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_long_transcript_is_read_from_the_end_and_stays_fast() {
    let dir = folder("big");
    let mut rows = vec![user("Port the importer to the new parser")];
    for n in 0..40_000 {
        rows.push(edit(&format!("/work/imp/src/f{}.rs", n % 50)));
        rows.push(serde_json::json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "x".repeat(120)}]}}).to_string());
    }
    rows.push(said("Found the bug: the old parser dropped empty rows, so the totals differed."));
    rows.push(user("now run the tests"));
    let path = write_transcript(&dir, &rows);
    assert!(fs::metadata(&path).unwrap().len() > TAIL_BYTES);
    let (text, best) = timed(&path);
    assert!(in_time(best), "{best:?}");
    assert!(text.contains("Goal: Port the importer") && text.contains("Latest request: now run the tests"), "{text}");
    assert!(text.contains("old parser dropped empty rows"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_latest_request_is_found_before_the_tail_and_machine_rows_are_no_requests() {
    use serde_json::json;
    let dir = folder("mid");
    let work = |rows: &mut Vec<String>| {
        for n in 0..6_000 {
            rows.push(edit(&format!("/work/inv/src/f{}.rs", n % 50)));
            rows.push(
                json!({"type": "user", "message": {"content": [{"type": "tool_result",
                    "tool_use_id": format!("t{n}"), "content": "x".repeat(120)}]}})
                .to_string(),
            );
        }
    };
    let mut rows = vec![user("Move the invoices to the new layout")];
    work(&mut rows);
    rows.push(user("print the tax as its own line"));
    work(&mut rows);
    rows.push(said("Found the cause: the tax line was summed twice, so the total was wrong."));
    rows.push(
        json!({"type": "user", "turnOrigin": "task_notification",
            "message": {"content": "<task-notification><status>completed</status></task-notification>"}})
        .to_string(),
    );
    rows.push(
        json!({"type": "user", "isCompactSummary": true,
            "message": {"content": "This session is being continued from a previous conversation."}})
        .to_string(),
    );
    rows.push(json!({"type": "ai-title", "aiTitle": "Invoice layout"}).to_string());
    let path = write_transcript(&dir, &rows);
    assert!(fs::metadata(&path).unwrap().len() > 3 * TAIL_BYTES);
    let (text, best) = timed(&path);
    assert!(in_time(best), "{best:?}");
    let top = "Session title: Invoice layout\nGoal: Move the invoices to the new layout\nLatest request: print the tax as its own line\n";
    assert!(text.contains(top), "{text}");
    assert!(text.contains("the tax line was summed twice"), "{text}");
    assert!(!text.contains("completed") && !text.contains("being continued"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_clear_hands_the_last_session_to_the_next_one_in_the_same_folder() {
    let dir = folder("clear");
    let rows = vec![
        user("Build a cache for the shop prices so the page loads faster"),
        said("Root cause: the price query runs once per item, so I chose one batched query instead."),
        edit("/work/shop/src/prices.rs"),
        user("also keep the cache for five minutes only"),
    ];
    let path = write_transcript(&dir, &rows);
    assert_eq!(slot("C:\\Work\\Shop\\"), slot("c:/work/shop"));
    assert_ne!(slot("C:/work/shop"), slot("C:/work/bakery"));
    save_cleared(&dir, "C:\\Work\\Shop", "sess-4", &path);
    assert_eq!(take_cleared(&dir, "C:/work/bakery"), None);
    let text = take_cleared(&dir, "c:/work/shop/").unwrap();
    assert!(text.starts_with(CLEAR_HEAD), "{text}");
    assert!(text.contains("Latest request: also keep the cache for five minutes only"), "{text}");
    assert_eq!(take_cleared(&dir, "c:/work/shop"), None);
    save_cleared(&dir, "C:/work/shop", "sess-4", &path);
    let file = file_of(&dir, &slot("C:/work/shop")).unwrap();
    let old = SystemTime::now() - FRESH - Duration::from_secs(5);
    File::options().write(true).open(&file).unwrap().set_modified(old).unwrap();
    assert_eq!(take_cleared(&dir, "C:/work/shop"), None);
    assert!(!file.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn without_a_request_that_says_something_the_title_is_the_goal() {
    let dir = folder("titled");
    let title = serde_json::json!({"type": "ai-title", "aiTitle": "Invoice layout"}).to_string();
    let rows = vec![user("/one-time-model"), title, user("go on")];
    let text = from_transcript(&write_transcript(&dir, &rows), &[]);
    assert!(text.contains("Goal: Invoice layout\n") && !text.contains("Session title:"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nothing_to_say_gives_nothing() {
    assert_eq!(compose(&Ledger::default(), &[], Next::Nothing), "");
    assert_eq!(compose(&Ledger::default(), &[], Next::Summary), "");
}

#[test]
fn an_early_note_leads_with_the_latest_request_and_skips_small_talk() {
    let dir = folder("early");
    let rows = vec![
        user("Build a cache for the shop prices so the page loads faster"),
        said("Root cause: the price query runs once per item, so I chose one batched query instead."),
        edit("/work/shop/src/prices.rs"),
        user("also keep the cache for five minutes only"),
        said("Decided to expire entries after 300 s because stale prices cost orders."),
        serde_json::json!({"type": "ai-title", "aiTitle": "Price cache"}).to_string(),
    ];
    let path = write_transcript(&dir, &rows);
    let got = early(&path, 100, 2).unwrap();
    assert_eq!(got.title, "Price cache");
    let lead = "Latest request: also keep the cache for five minutes only\nSession title: Price cache\nGoal: Build a cache for the shop prices so the page loads faster\n";
    assert!(got.body.starts_with(lead), "{}", got.body);
    assert!(!got.body.contains("Wisply handoff") && got.body.contains("expire entries after 300 s"), "{}", got.body);
    assert!(!got.paths.is_empty() && got.paths.iter().all(|p| p == "/work/shop/src/prices.rs"), "{:?}", got.paths);
    assert!(early(&path, 100_000, 2).is_none());
    let small = write_transcript(&dir, &[user("hi there, are you awake"), said("Yes, I am here.")]);
    assert!(early(&small, 1, 2).is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn files_of_the_session_folder_are_named_from_there() {
    let text = "Changed files:\n  - /work/shop/src/a.rs\n  - /work/shopping/b.rs\n  - C:\\shop\\c.rs";
    assert_eq!(
        from_folder(text, "/work/shop/"),
        "Changed files:\n  - src/a.rs\n  - /work/shopping/b.rs\n  - C:\\shop\\c.rs"
    );
    assert!(from_folder(text, "C:\\shop").ends_with("\n  - c.rs"));
    assert_eq!(from_folder(text, ""), text);
}
