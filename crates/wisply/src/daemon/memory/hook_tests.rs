use super::*;

#[test]
fn prompts_are_read_like_2x() {
    assert_eq!(words("Fix the Login-Page in @web #42"), ["fix", "login-page", "@", "web", "#"]);
    assert_eq!(without_paths("open C:/x/y.txt and a/b or ~/c"), "open   and a/b or  ");
    assert_eq!(stem("deployment"), "deplo");
    assert!(NOT_TYPED.is_match("  <system-reminder>y") && !NOT_TYPED.is_match("fix the bug"));
    assert!(NOT_TYPED.is_match("<cross-session-message from=\"uds:x\" from-name=\"b0\">hi"));
    assert!(NOT_TYPED.is_match("<local-command-stdout>ok") && NOT_TYPED.is_match("<command-name>/x"));
    assert!(!NOT_TYPED.is_match("<div> fix the header") && !NOT_TYPED.is_match("use <my-tag> in the page"));
    let m = SAY.captures("Bitte merk dir, dass Brave der einzige Browser ist.").unwrap();
    assert_eq!(wisply_memory::fact(&m[1]), "Brave der einzige Browser ist");
    assert!(SAY.captures("remembering things").is_none());
}

#[test]
fn remember_sentences_become_clean_facts() {
    let cases = [
        ("merk dir, dass Brave der einzige Browser ist", "Brave der einzige Browser ist"),
        ("Merk dir Brave ist der einzige Browser.", "Brave ist der einzige Browser"),
        ("bitte merk dir dass der Server auf Port 25565 läuft", "Der Server auf Port 25565 läuft"),
        ("Merke dir bitte: Java 21 ist Pflicht", "Java 21 ist Pflicht"),
        ("merk dir daß Folia Pflicht ist!", "Folia Pflicht ist!"),
        ("notier dir, dass PRs nie ohne grünes CI gemerged werden", "PRs nie ohne grünes CI gemerged werden"),
        ("denk dran: nie Chrome benutzen", "Nie Chrome benutzen"),
        ("vergiss nicht, dass der Vault in E:/Wisply/vault liegt", "Der Vault in E:/Wisply/vault liegt"),
        ("remember that the API runs on port 8080", "The API runs on port 8080"),
        ("Remember: always use Maven", "Always use Maven"),
        ("please remember that Brave is the only browser.", "Brave is the only browser"),
        ("remember to run clippy before every PR", "Run clippy before every PR"),
        ("don't forget that main needs green CI", "Main needs green CI"),
        ("keep in mind the staging server is read-only", "The staging server is read-only"),
        ("note that   tabs   are   banned", "Tabs are banned"),
    ];
    for (said, want) in cases {
        let m = SAY.captures(said).unwrap_or_else(|| panic!("no match: {said}"));
        assert_eq!(wisply_memory::fact(&m[1]), want, "{said}");
    }
    assert!(SAY.captures("remembering things").is_none() && SAY.captures("wie war das?").is_none());
    for task in [
        "speicher die Datei in config.yml",
        "speichere das unter docs/",
        "behalte die alte Version",
        "behalt den Branch",
    ] {
        assert!(SAY.captures(task).is_none(), "{task}");
    }
    assert_eq!(wisply_memory::fact(&SAY.captures("speicher dir, dass E: eine HDD ist").unwrap()[1]), "E: eine HDD ist");
}

#[test]
fn wiki_drafts_are_named_once_a_day() {
    let home = std::env::temp_dir().join(format!("lt-drafts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut s = Store::open(&home).unwrap();
    let draft = wisply_memory::NewNote {
        project: "",
        kind: "draft",
        title: "Draft",
        body: "a draft",
        source: "vault",
        session: "",
    };
    s.add_note(&draft).unwrap();
    let line = "1 wiki drafts wait for a yes or no: wisply wiki";
    assert!(start_text(&mut s, "", "").unwrap().ends_with(line));
    assert!(!start_text(&mut s, "", "").unwrap().contains("wiki drafts"));
    s.set_meta(DRAFTS_SHOWN, "2000-01-01").unwrap();
    assert!(start_text(&mut s, "", "").unwrap().ends_with(line));
    for _ in 1..DRAFTS_MAX {
        s.add_note(&draft).unwrap();
    }
    s.set_meta(DRAFTS_SHOWN, "2000-01-01").unwrap();
    assert!(s.drafts_full().unwrap());
    let full = format!(
        "{DRAFTS_MAX} wiki drafts wait for a yes or no: wisply wiki, no new ones until fewer than {DRAFTS_MAX} are open"
    );
    assert!(start_text(&mut s, "", "").unwrap().ends_with(&full));
    drop(s);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_start_lines_stay_short_and_the_help_has_the_details() {
    assert!(startrules::CODEMODE.starts_with("Several steps go in one call: "), "{}", startrules::CODEMODE);
    assert!(
        startrules::CODEMODE.contains("wisply routines -f <word>")
            && startrules::CODEMODE.contains("wisply help codemode")
    );
    assert!(
        startrules::SCOUT.contains("else wisply scout \"<question in English>\". Grep or read first only exact names"),
        "{}",
        startrules::SCOUT
    );
    assert!(startrules::CODEMODE.len() < 280 && startrules::SCOUT.len() < 220 && ANSWER_START.len() < 130);
    for detail in ["--file", "--name", "--arg", "heredoc", "/tmp", "wisply run <name>"] {
        assert!(crate::codemode::HELP.contains(detail), "{detail}");
    }
}

#[test]
fn the_words_of_a_prompt_decide_if_the_model_is_asked() {
    let home = std::env::temp_dir().join(format!("lt-hint-words-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut s = Store::open(&home).unwrap();
    for (project, title) in [("Shop", "Login page: sessions end after 20 minutes"), ("Wiki", "Login page of the wiki")]
    {
        let note =
            wisply_memory::NewNote { project, kind: "decision", title, body: title, source: "user", session: "" };
        s.add_note(&note).unwrap().unwrap();
    }
    let mut fits = |prompt: &str| worded(&mut s, prompt, "Shop", None, HINT_FITS).unwrap().len();
    assert_eq!(fits("When do login sessions end?"), 1, "the note of another project is no answer here");
    assert_eq!(fits("Make the scoreboard of the arena load faster"), 0);
    assert_eq!(fits("login"), 0, "one word says too little");
    assert!(hints(&mut s, "When do login sessions end?", "Shop", None).unwrap().is_empty());
    drop(s);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_start_names_every_pin_and_rule_and_counts_the_todos() {
    let home = std::env::temp_dir().join(format!("lt-start-notes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut s = Store::open(&home).unwrap();
    let mut add = |kind: &str, title: &str, source: &str| {
        let note = wisply_memory::NewNote { project: "Shop", kind, title, body: title, source, session: "" };
        s.add_note(&note).unwrap().unwrap()
    };
    let words = ["tax", "cart", "login", "mail", "invoice", "search", "stock", "refund"];
    for word in words {
        add("fact", &format!("Fact on the {word} page"), "user");
    }
    let pins: Vec<i64> = ["prices", "colors", "fonts", "logos"]
        .iter()
        .map(|word| add("fact", &format!("Pinned on {word}"), "user"))
        .collect();
    for word in ["naming", "commits", "tests", "release"] {
        add("rule", &format!("Rule for {word}"), "vault");
    }
    for id in pins {
        s.pin(id, true).unwrap().unwrap();
    }
    for word in words {
        s.todo_add("Shop", &format!("Repair the {word} page"), "", "todo").unwrap();
    }
    let start = start_text(&mut s, "Shop", "").unwrap();
    let count = |text: &str, what: &str| text.matches(what).count();
    assert_eq!((count(&start, "Pinned on"), count(&start, "Rule for")), (4, 4), "{start}");
    assert_eq!((count(&start, "Fact on the"), count(&start, "Repair the")), (0, 0), "they come when they fit: {start}");
    assert!(start.contains("\nOpen to-dos: 8 (wisply todo)"), "{start}");
    assert_eq!(count(&todo_lines(&s, "Shop", false).unwrap().join("\n"), "Repair the"), 8);
    let compact = compact_text(&mut s, "Shop", "", "").unwrap();
    assert_eq!((count(&compact, "Fact on the"), count(&compact, "Pinned on")), (3, 4), "{compact}");
    drop(s);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn many_pinned_rules_push_history_out_of_the_start_and_never_a_rule() {
    let home = std::env::temp_dir().join(format!("lt-start-short-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let mut s = Store::open(&home).unwrap();
    let mut add = |project: &str, kind: &str, title: &str, source: &str| {
        let note = wisply_memory::NewNote { project, kind, title, body: title, source, session: "" };
        s.add_note(&note).unwrap().unwrap()
    };
    let areas = ["tax", "cart", "login", "mail", "invoice", "search", "stock", "refund", "voucher", "report"];
    let pins: Vec<i64> = areas
        .iter()
        .flat_map(|area| {
            [
                ("", format!("The {area} page is never changed without a test that opens it on a small phone screen")),
                (
                    "Shop",
                    format!("Numbers on the {area} page come from the database and are never computed in the browser"),
                ),
            ]
        })
        .map(|(project, rule)| add(project, "fact", &rule, "user"))
        .collect();
    add("Shop", "rule", "Release branches are cut on Mondays", "vault");
    add("Shop", "fact", "The staging server restarts at three", "user");
    for id in pins {
        s.pin(id, true).unwrap().unwrap();
    }
    for i in 1..=5 {
        s.todo_add("Shop", &format!("Task number {i}"), "", if i == 5 { "doing" } else { "todo" }).unwrap();
    }
    let start = start_text(&mut s, "Shop", "").unwrap();
    assert!(start.contains("searches 22 notes and project rules,"), "{start}");
    assert!(start.contains("\nOpen to-dos: 5 (wisply todo)") && !start.contains("Task number"), "{start}");
    let todos = todo_lines(&s, "Shop", true).unwrap().join("\n");
    assert!(todos.contains("[doing] Task number 5\n") && todos.contains("\n  +2 more: wisply todo"), "{todos}");
    assert!(!start.contains("Project rules:") && !start.contains("Remembered:"), "{start}");
    assert_eq!(start.matches(" page ").count(), 20, "{start}");
    let compact = compact_text(&mut s, "Shop", "the staging server", "").unwrap();
    assert_eq!(compact.matches(" page ").count(), 20, "{compact}");
    assert!(compact.contains("\nNotes for this task (wisply recall <id>): #"), "{compact}");
    assert!(!compact.contains("restarts") && !compact.contains("Release branches"), "{compact}");
    drop(s);
    let _ = std::fs::remove_dir_all(&home);
}
