use super::words::*;
use super::*;

const BOT: &str = "Bau mir einen Discord Bot der Nachrichten zählt";
const SHOP: &str = "Create a landing page for my coffee shop";

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn root(tag: &str) -> Root {
    let dir = env::temp_dir().join(format!("wisply-pyramid-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("test root");
    Root(dir)
}

fn tool(sid: &str, name: &str, input: Value) -> Value {
    json!({"session_id": sid, "hook_event_name": "PostToolUse", "tool_name": name, "tool_input": input})
}

fn pre(name: &str, input: Value) -> Value {
    json!({"hook_event_name": "PreToolUse", "tool_name": name, "tool_input": input})
}

fn bash(command: &str) -> Value {
    pre("Bash", json!({ "command": command }))
}

#[test]
fn new_build_tasks_are_told_apart_from_fixes_questions_and_chores() {
    let builds = [
        BOT,
        SHOP,
        "Kannst du mir eine Website für mein Café bauen",
        "Füg einen Dark Mode zum Dashboard hinzu",
        "build this perfectly in Wisply in https://www.tiktok.com/@smart.easy/video/7718877954658323713?_r=1 /grill-me /feature-god",
        "Ich will einen Shop für meine Plugins",
        "Add a dark mode to the settings page",
        "/feature-god scoreboard mit Kills und Deaths",
        "bau mir einen Pomodoro-Timer",
        "bau mir einen Geburtstags-Erinnerer",
        "mach mir eine Rechnung als HTML",
        "build me a habit tracker",
        "erstell einen Umrechner für Backrezepte",
    ];
    for prompt in builds {
        assert!(build_task(prompt), "should arm: {prompt}");
    }
    let others = [
        "Fix den Login Bug",
        "Erstelle einen Ordner für die Bilder",
        "Create a new branch for the feature",
        "Wie baue ich eine App?",
        "bau das jetzt so",
        "Es gibt einen Fehler, bau bitte einen Fix für die Seite",
        "Write a commit message",
        "Update the README with the new commands",
        "Deploy das Plugin und erstelle ein Release",
        "Erklär mir wie der Login funktioniert",
        "Bau den Bot",
        "<task-notification>build a website for the shop</task-notification>",
        "mach mir eine Liste der offenen Tabs",
        "make me a summary of the meeting",
        "erstell mir einen Plan für morgen",
        "mach mir einen Kaffee bitte",
        "sende mir einen Link, damit ich bei der Farm einen Sorter bauen kann",
        "Zeig mir Beispiele, wie andere so einen Shop bauen",
    ];
    for prompt in others {
        assert!(!build_task(prompt), "should not arm: {prompt}");
    }
}

#[test]
fn skip_words_and_notifications_keep_the_gate_away() {
    for prompt in [
        "Bau mir einen Discord Bot, einfach machen",
        "Build a landing page, no questions",
        "wie besprochen, bau die Seite mit dem Shop",
        "schnell: bau mir einen Timer für die Arena",
        "Bau mir einen Discord Bot ohne Rückfragen",
    ] {
        assert!(skipped(prompt), "should skip: {prompt}");
    }
    assert!(!skipped(BOT) && !skipped("Ich will schnelle Ladezeiten für die Seite"));
    assert!(typed(BOT) && typed("ja, so"));
    for prompt in [
        "",
        "   ",
        "<task-notification>done</task-notification>",
        "[SYSTEM NOTIFICATION] the agent finished",
        "This session is being continued from a previous conversation that ran out of context.",
        "<command-name>/goal</command-name>",
    ] {
        assert!(!typed(prompt), "not typed: {prompt}");
    }
}

#[test]
fn bash_commands_that_write_project_files_are_found() {
    let writes = [
        "cat > src/main.rs <<'EOF'\nfn main() {}\nEOF",
        "echo hi >> notes.md",
        "sed -i 's/a/b/' src/x.rs",
        "git commit -m \"feat: x\"",
        "echo x | tee src/a.txt",
        "printf x > \"C:/proj/a.txt\"",
        "cd proj && cargo add serde",
        "rm -rf old && ls",
        "python -c \"open('src/a.rs','w').write('x')\"",
        "node -e \"require('fs').writeFileSync('index.html', '<p>')\"",
        "python - <<'EOF'\nfrom pathlib import Path\nPath('src/a.rs').write_text('x')\nEOF",
        "python3 - <<'EOF'\nwith open(\"C:/shop/index.html\", \"w\", encoding=\"utf-8\") as f:\n    f.write('<h1>')\nEOF",
        "pwsh -c \"Set-Content -Path src/a.ts -Value 1\"",
        "python -c \"import shutil; shutil.copy('a.txt', 'src/b.txt')\"",
    ];
    for command in writes {
        assert!(bash_writes(command), "writes: {command}");
    }
    let reads = [
        "grep -rn \"a > b\" src",
        "cargo test 2>&1 | tail -5",
        "ls > /tmp/list.txt",
        "cargo build >/dev/null 2>&1",
        "echo x > $TMP/a.txt",
        "cat <<'EOF' > /tmp/x.md\n# a > b\nEOF",
        "mkdir -p /tmp/claude/x",
        "mkdir -p src/new && ls src",
        "python -c \"import os; os.makedirs('src/new')\"",
        "wisply remember \"x > y\" --kind decision",
        "echo \"<b>bold</b>\"",
        "git status && git diff --stat",
        "python -c \"import json; print(json.load(open('package.json')))\"",
        "python -c \"import os; open('/tmp/x.txt','w').write('1')\"",
        "node -e \"console.log(require('fs').readFileSync('package.json', 'utf8'))\"",
    ];
    for command in reads {
        assert!(!bash_writes(command), "reads: {command}");
    }
}

#[test]
fn a_scratch_folder_counts_as_one_in_a_variable_and_after_a_cd() {
    let scratch = "C:/Users/x/AppData/Local/Temp/claude/s/1/scratchpad";
    let aside = [
        format!(
            "SP=\"{scratch}\"; mkdir -p \"$SP\"; cat > \"$SP/peek.py\" <<'PY'\nprint(1)\nPY\npython \"$SP/peek.py\""
        ),
        format!("S=\"{scratch}\"; mkdir -p \"$S/look\"; cd \"$S/look\"; ls -la"),
        format!("S=\"{scratch}\"; sed -i 's/a/b/' \"$S/run.py\" && python \"$S/run.py\""),
        "S=/tmp/a; T=${S}/b; touch $T/c.txt; echo x > \"$T\"/d.txt".into(),
        "T=$(mktemp -d); echo x > \"$T/a.sh\"".into(),
        "cd \"$(mktemp -d)\" && touch a.txt".into(),
        "cd /tmp/x && cat > a.py <<'EOF'\nprint(1)\nEOF".into(),
        "cd /tmp/x && cat > gen.py <<'EOF'\nopen('a.txt', 'w').write('1')\nEOF\npython gen.py".into(),
        "cd /tmp/x && git init -q && git add . && git commit -qm \"feat: x\"".into(),
        "cd /tmp && mkdir y && cd y && sed -i '/foo/d' a.txt 2>/dev/null".into(),
        "git -C /tmp/x commit -m a; tar -xf a.tar -C /tmp/x; mkdir -p /tmp/y 2>/dev/null".into(),
        "cp src/a.rs /tmp/a.rs 2>/dev/null; cp \"C:/my proj/a.rs\" \"$TEMP/a.rs\"".into(),
        "F=$(find ~/.claude/projects -name 'a.jsonl' | head -1); python -I /tmp/look.py \"$F\" 'rm -rf|Remove-Item'"
            .into(),
    ];
    for command in aside {
        assert!(!bash_writes(&command), "no project write: {command}");
    }
    for command in [
        "S=src; cat > \"$S/a.rs\" <<'EOF'\nfn a() {}\nEOF",
        "S=/tmp/x; S=src; echo a > $S/a.rs",
        "cd /tmp/x && echo a > E:/proj/src/a.rs",
        "cd /tmp/x && cp a.rs ../../src/a.rs",
        "cd /tmp/x; cd /e/proj; echo x > a.rs",
        "(cd /tmp/x && touch a); sed -i 's/a/b/' src/a.rs",
        "cd /tmp/x && git -C E:/proj commit -m a",
        "cd /tmp/x && python -c \"open('E:/proj/a.txt', 'w')\"",
        "cp /tmp/a.rs src/a.rs 2>/dev/null",
        "mv src/a.rs /tmp/a.rs",
        "cd /tmp/x; cd; touch a.txt",
        "cd src && touch a.rs",
        "sed -i 's/a/b/' \"$FILE\"",
        "sed -i 's/a/b/' src/a.rs; git -C /tmp/x status",
        "cd /tmp/x && cat > e.py <<'EOF'\nfrom edlib import edit\nedit('E:/proj/src/a.rs', 'a', 'b')\nEOF\npython e.py",
    ] {
        assert!(bash_writes(command), "project write: {command}");
    }
}

#[test]
fn checks_research_and_agreement_are_read_from_bash() {
    for command in [
        "cargo test -p wisply",
        "npm test",
        "npx vitest run",
        "pytest -q",
        "bash check.sh E:/x",
        "./gradlew build",
        "cd x && cargo clippy",
        "RUST_LOG=1 cargo test",
        "timeout 900 cargo check -q",
    ] {
        assert!(checks(command, &[]), "check: {command}");
    }
    assert!(checks("curl -s localhost:8080/health", &["`curl -s localhost:8080/health`"]));
    assert!(!checks("git status", &[""]) && !checks("ls", &["ls"]) && !checks("echo test", &[""]));
    let task = "Create a landing page for my coffee shop. Check: grep -c preorder index.html prints at least 1.";
    assert_eq!(check_in(task), " grep -c preorder index.html prints at least 1.");
    assert!(checks("cd \"E:/shop\" && grep -c preorder index.html", &["", check_in(task)]));
    assert!(checks("grep -c Preorder  index.html", &["grep -c preorder index.html prints 1 or more", ""]));
    assert!(!checks("cat index.html", &["", check_in(task)]) && !checks("cd shop", &["", check_in(task)]));
    assert_eq!(check_in("Baue eine Seite für den Shop, Prüfung: npm run e2e"), " npm run e2e");
    assert_eq!(check_in("Create a landing page and run npm install"), "");
    for command in
        ["grep -rn x src", "rg foo", "git log --oneline", "wisply recall \"x\"", "wisply pyramid \"x\"", "gh pr view 1"]
    {
        assert!(looks(command), "looks: {command}");
    }
    assert!(!looks("cargo test") && !looks("echo hi"));
    let ok = agreed_in;
    let pair = |g: &str, c: &str| Some((g.to_string(), c.to_string()));
    assert_eq!(
        ok("wisply pyramid ok \"More preorders | 3 test orders go through\""),
        pair("More preorders", "3 test orders go through")
    );
    assert_eq!(ok("rtk wisply pyramid ok 'Goal only'"), pair("Goal only", ""));
    assert_eq!(ok("cd x && wisply pyramid ok \"a | b | c\""), pair("a", "b"));
    assert_eq!(ok("C:/bin/wisply.exe pyramid ok \"x | y\""), pair("x", "y"));
    assert_eq!(ok("wisply pyramid ok more preorders; ls"), pair("more preorders", ""));
    assert_eq!(ok("wisply pyramid ok \"--goal\""), None);
    assert_eq!(ok("wisply pyramid \"x\""), None);
    assert_eq!(ok("echo \"wisply pyramid ok x\""), None);
}

#[test]
fn answers_paths_and_temp_places_are_read_from_tool_calls() {
    assert!(answered(&json!({"answers": {"Which?": "A"}})));
    assert!(answered(&json!({"answers": [{"q": 1}]})));
    assert!(answered(&json!("User has answered your questions: Which? = A")));
    assert!(!answered(&json!({"answers": {}})) && !answered(&json!({"answers": {"Which?": " "}})));
    assert!(!answered(&Value::Null) && !answered(&json!({"answers": []})));
    assert_eq!(edited_path(&json!({"file_path": "a.rs"})), Some("a.rs"));
    assert_eq!(edited_path(&json!({"notebook_path": "n.ipynb"})), Some("n.ipynb"));
    assert_eq!(edited_path(&json!({"file_path": ""})), None);
    for path in [
        "C:\\Users\\x\\AppData\\Local\\Temp\\claude\\s\\1\\scratchpad\\plan.md",
        "/tmp/a.txt",
        "~/.wisply/notes.md",
        "C:/Users/x/.claude/plans/p.md",
        "nul",
        "$TMP/x",
    ] {
        assert!(aside(path), "aside: {path}");
    }
    assert!(!aside("E:/proj/src/a.rs") && !aside("src/temporal.rs"));
}

#[test]
fn a_build_task_locks_edits_until_research_and_answers() {
    let r = root("lock");
    let (root, sid, t) = (r.0.as_path(), "s1", now());
    let edit = pre("Edit", json!({"file_path": "E:/proj/src/main.rs"}));
    assert_eq!(gate(root, sid, &edit, t, || true), None);
    assert_eq!(prompt(root, sid, BOT, t, || false), None);
    assert!(open(root, sid).is_none());
    let Some(Out::Context(armed)) = prompt(root, sid, BOT, t, || true) else { panic!("not armed") };
    assert!(armed.starts_with("Wisply prompt pyramid") && armed.contains("wisply pyramid"));
    let st = open(root, sid).expect("state");
    assert_eq!((st.phase(), st.armed, st.task.as_str()), (Phase::Research, t, BOT));

    let denied = gate(root, sid, &edit, t, || true).expect("deny").render();
    let parsed: Value = serde_json::from_str(&denied).expect("json");
    assert_eq!(parsed["hookSpecificOutput"]["permissionDecision"], "deny");
    assert!(denied.contains("step 2") && denied.contains("step 3"));
    let plan = pre("Write", json!({"file_path": "C:/Users/x/AppData/Local/Temp/claude/scratchpad/plan.md"}));
    assert_eq!(gate(root, sid, &plan, t, || true), None);
    assert!(gate(root, sid, &bash("cat > src/bot.rs <<'EOF'\nfn main() {}\nEOF"), t, || true).is_some());
    assert_eq!(gate(root, sid, &bash("grep -rn bot src"), t, || true), None);
    assert_eq!(gate(root, sid, &pre("Read", json!({"file_path": "src/main.rs"})), t, || true), None);
    assert_eq!(gate(root, sid, &edit, t, || false), None);
    let mut helper = edit.clone();
    helper["agent_id"] = json!("a7");
    assert_eq!(gate(root, sid, &helper, t, || true), None, "a helper has nobody to ask");

    note(root, &tool(sid, "Read", json!({"file_path": "src/main.rs"})));
    assert_eq!(open(root, sid).expect("state").phase(), Phase::Interview);
    let denied = gate(root, sid, &edit, t, || true).expect("deny").render();
    assert!(denied.contains("step 3") && !denied.contains("step 2"));

    let asked = |answers: Value| json!({"session_id": sid, "tool_name": "AskUserQuestion", "tool_response": {"answers": answers}});
    note(root, &asked(json!({})));
    assert_eq!(open(root, sid).expect("state").phase(), Phase::Interview);
    note(root, &asked(json!({"Welcher Server?": "Mein Discord"})));
    assert_eq!(open(root, sid).expect("state").phase(), Phase::Build);
    assert_eq!(gate(root, sid, &edit, t, || true), None);
}

#[test]
fn edits_pass_with_the_agreement_whether_or_not_anything_was_read() {
    let root = root("with");
    let sid = "s-with";
    prompt(&root.0, sid, SHOP, 100, || true).expect("armed");
    let ok = bash("wisply pyramid ok \"More preorders | npm test passes\"; sed -i 's/a/b/' src/x.rs");
    let locked = |event: &Value| gate(&root.0, sid, event, 101, || true).is_some();
    assert!(!locked(&ok), "the agreement comes with the edit");
    let edit = pre("Edit", json!({"file_path": "src/x.rs"}));
    let new = pre("Write", json!({"file_path": "src/y.rs"}));
    assert!(locked(&edit), "nobody agreed yet");
    let mut st = open(&root.0, sid).expect("state");
    st.agreed = true;
    st.save(&state_file(&root.0, sid));
    assert!(!locked(&edit) && !locked(&new));
    (st.agreed, st.researched) = (false, true);
    st.save(&state_file(&root.0, sid));
    assert!(!locked(&ok) && locked(&bash("sed -i 's/a/b/' src/x.rs")));
}

#[test]
fn the_next_typed_prompt_is_the_answer_and_does_not_arm_again() {
    let r = root("answer");
    let (root, sid, t) = (r.0.as_path(), "s2", now());
    assert!(prompt(root, sid, BOT, t, || true).is_some());
    assert_eq!(prompt(root, sid, "<task-notification>done</task-notification>", t, || true), None);
    assert!(!open(root, sid).expect("state").agreed);
    assert_eq!(prompt(root, sid, "Bau ihn mit Slash Commands und einem Dashboard", t + 1, || true), None);
    let st = open(root, sid).expect("state");
    assert!(st.agreed && st.armed == t);

    let later = t + TASK_FOR + 1;
    assert!(!st.running(later));
    assert!(prompt(root, sid, SHOP, later, || true).is_some());
    assert_eq!(open(root, sid).expect("state").armed, later);

    assert_eq!(prompt(root, "s2b", "Bau mir einen Discord Bot, einfach machen", t, || true), None);
    assert_eq!(prompt(root, "s2b", "Fix den Login Bug", t, || true), None);
    assert!(open(root, "s2b").is_none());
}

#[test]
fn the_end_waits_once_for_a_check_after_the_last_edit() {
    let r = root("stop");
    let (root, sid, t) = (r.0.as_path(), "s3", now());
    prompt(root, sid, SHOP, t, || true).expect("armed");
    let end = json!({"session_id": sid, "hook_event_name": "Stop", "stop_hook_active": false});
    assert_eq!(stop(root, sid, &end, t, || true), None);

    note(root, &tool(sid, "Bash", json!({"command": "wisply pyramid ok \"More preorders | npm test passes\""})));
    let st = open(root, sid).expect("state");
    assert_eq!(
        (st.agreed, st.researched, st.goal.as_str(), st.check.as_str()),
        (true, false, "More preorders", "npm test passes")
    );
    note(root, &tool(sid, "Grep", json!({"pattern": "order"})));
    note(root, &tool(sid, "Write", json!({"file_path": "E:\\shop\\index.html", "content": "x"})));
    let st = open(root, sid).expect("state");
    assert_eq!((st.edits, st.files.clone(), st.phase()), (1, vec!["E:/shop/index.html".to_string()], Phase::Build));

    let asking = json!({"stop_hook_active": false, "last_assistant_message": "Soll der Button grün sein?"});
    assert_eq!(stop(root, sid, &asking, t, || true), None);
    assert_eq!(stop(root, sid, &json!({"stop_hook_active": true}), t, || true), None);
    assert_eq!(stop(root, sid, &end, t, || false), None);
    let Some(Out::Block(reason)) = stop(root, sid, &end, t, || true) else { panic!("no block") };
    assert!(reason.contains("the agreed check (npm test passes)"));
    let parsed: Value = serde_json::from_str(&Out::Block(reason).render()).expect("json");
    assert_eq!(parsed["decision"], "block");

    assert_eq!(stop(root, sid, &end, t + 5, || true), None);
    let st = open(root, sid).expect("state");
    assert_eq!(st.done, t + 5);
    assert!(!st.running(t + 6));
    assert_eq!(step(root, Some(sid), t + 6, false, false), None);
}

#[test]
fn a_check_after_the_last_edit_ends_the_task_quietly() {
    let r = root("checked");
    let (root, sid, t) = (r.0.as_path(), "s4", now());
    prompt(root, sid, "Add a dark mode to the settings page", t, || true).expect("armed");
    assert_eq!(step(root, Some(sid), t, true, false).map(|s| s.0), Some("\u{25b2} Recherche".to_string()));
    for (name, input) in [
        ("Read", json!({"file_path": "src/settings.tsx"})),
        ("ExitPlanMode", json!({})),
        ("Edit", json!({"file_path": "src\\settings.tsx"})),
        ("Edit", json!({"file_path": "/tmp/scratch.md"})),
        ("Bash", json!({"command": "npx vitest run"})),
    ] {
        note(root, &tool(sid, name, input));
    }
    let st = open(root, sid).expect("state");
    assert_eq!((st.phase(), st.edits, st.files.clone()), (Phase::Checked, 1, vec!["src/settings.tsx".to_string()]));
    assert_eq!(step(root, Some(sid), t, false, false).map(|s| s.0), Some("\u{25b2} checked \u{2713}".to_string()));
    assert_eq!(stop(root, sid, &json!({"stop_hook_active": false}), t, || true), None);
    assert_eq!(open(root, sid).expect("state").done, t);
    assert_eq!(step(root, Some(sid), t + 60, true, true), Some(("^ geprueft ok".to_string(), Phase::Checked)));
    assert_eq!(step(root, Some(sid), t + SHOW_DONE + 1, true, false), None);
    assert_eq!(step(root, None, t, true, false), None);
    assert_eq!(step(root, Some(""), t, true, false), None);
}

#[test]
fn an_edit_after_the_check_needs_a_new_check() {
    let r = root("again");
    let (root, sid, t) = (r.0.as_path(), "s5", now());
    prompt(root, sid, BOT, t, || true).expect("armed");
    assert!(agree(root, sid, "Bot counts messages", "cargo test"));
    for (name, input) in [
        ("mcp__plugin_wisply_wisply__wisply", json!({"command": "recall bot"})),
        ("Edit", json!({"file_path": "src/bot.rs"})),
        ("Bash", json!({"command": "cargo test -q"})),
        ("Edit", json!({"file_path": "src/bot.rs"})),
    ] {
        note(root, &tool(sid, name, input));
    }
    let st = open(root, sid).expect("state");
    assert_eq!((st.phase(), st.edits, st.files.len()), (Phase::Build, 2, 1));
    let end = json!({"stop_hook_active": false});
    let Some(Out::Block(reason)) = stop(root, sid, &end, t, || true) else { panic!("no block") };
    assert!(reason.contains("cargo test"));
    note(root, &tool(sid, "Bash", json!({"command": "cargo test -q"})));
    assert_eq!(open(root, sid).expect("state").phase(), Phase::Checked);
    assert_eq!(stop(root, sid, &end, t, || true), None);
    assert!(!agree(root, sid, "late", "x"));
    assert!(!agree(root, "nobody", "goal", "check"));
}

#[test]
fn labels_events_and_the_off_switch() {
    assert_eq!(label(Phase::Research, true, false), "Recherche");
    assert_eq!(label(Phase::Interview, false, false), "interview");
    assert_eq!(label(Phase::Build, true, true), "Bauen");
    assert_eq!(label(Phase::Checked, true, false), "geprüft \u{2713}");
    assert_eq!(label(Phase::Checked, false, true), "checked ok");
    let r = root("events");
    let root = r.0.as_path();
    assert_eq!(event(root, &json!({"hook_event_name": "UserPromptSubmit", "prompt": BOT})), None);
    assert_eq!(event(root, &json!({"session_id": "s6", "hook_event_name": "SessionStart"})), None);
    assert_eq!(event(root, &json!({"session_id": "s6", "hook_event_name": "Stop"})), None);
    note(root, &tool("s6", "Edit", json!({"file_path": "src/a.rs"})));
    assert!(open(root, "s6").is_none());
    for off in [json!({"pyramid": false}), json!({"pyramid": "off"}), json!({"pyramid": 0})] {
        fs::write(root.join("config.json"), off.to_string()).expect("config");
        assert!(!enabled(root), "off: {off}");
    }
    if env::var("WISPLY_PYRAMID").is_err() {
        fs::write(root.join("config.json"), json!({"pyramid": true}).to_string()).expect("config");
        assert!(enabled(root));
    }
    assert!(Out::Deny("x".into()).wins() && Out::Block("x".into()).wins() && !Out::Context("x".into()).wins());
    assert_eq!(Out::Context("hello".into()).render(), "hello");
}
