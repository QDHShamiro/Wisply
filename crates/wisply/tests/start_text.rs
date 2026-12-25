//! What the session start hook puts into the AI's context, built from a home like a user's after some months, and
//! held to a budget: every character of it is read again with each later request.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use wisply_memory::{NewNote, Record, Store};

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");

/// Characters of startup, resume, compact and clear for this home with release 5.9.0's code, and the most they may
/// have now: at least 40 % less, after a compaction at least 30 % less.
const BEFORE: [usize; 4] = [4167, 4167, 4194, 6581];
const BUDGET: [usize; 4] = [2500, 2050, 2935, 2750];

const GLOBAL_PINS: [&str; 10] = [
    "Answer in German when the user writes German",
    "Never push to main without a pull request and green checks",
    "Commit messages are conventional commits in English",
    "Ask before payments, deletions and account changes",
    "Never use Chrome, the user works in Brave only",
    "Secrets live in .env files and are never printed or committed",
    "Run heavy builds only when nobody is using the computer",
    "Use pnpm instead of npm in every Node project",
    "Dates are written as YYYY-MM-DD everywhere",
    "A goal gets a pass or fail check before the work starts",
];
const SHOP_PINS: [&str; 10] = [
    "Prices are kept as cents in a 64 bit integer, never as floating point",
    "The checkout must work without JavaScript enabled",
    "Every database change needs a migration with a tested way back",
    "Order numbers are never reused, also not after a cancelled order",
    "Mails go out through the queue worker, never from a request handler",
    "The tax rate comes from the country of the delivery address",
    "Product images are served as WebP with a width of at most 1600 px",
    "Admin pages need a second factor, also on the staging server",
    "Feature flags are removed within two weeks after the full rollout",
    "Stock is reserved for fifteen minutes when a checkout starts. The reservation is freed by the queue worker, \
     never by the request that reads the cart. A sold out product stays visible with a note, and nobody may order it \
     until the stock is back.",
];
const PROJECT_RULES: [&str; 5] = [
    "Rust modules stay under 500 lines, a longer one is split by what it does before new code is added",
    "Handlers return typed errors with the next step for the caller, no unwrap or expect outside tests",
    "Every endpoint has an integration test against a real database, mocks are only for the payment provider",
    "The changelog gets a line for each change a shop owner notices, written from the owner's point of view",
    "Release branches are cut on Mondays, a fix for a running release is cherry picked into its branch",
];
const TODOS: [&str; 8] = [
    "Repair the refund total when a voucher was used",
    "Add the delivery date to the order mail",
    "Move the export job to the new queue",
    "Cache the price list for five minutes",
    "Write the migration note for the new tax table",
    "Test the checkout on a small phone screen",
    "Remove the old coupon endpoint",
    "Show the stock level on the product page",
];

struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
        let path = base.join(format!("lts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("claude")).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        Home(path)
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> String {
        self.run_as("s1", cwd, args)
    }

    fn run_as(&self, sid: &str, cwd: &Path, args: &[&str]) -> String {
        let out = Command::new(EXE)
            .args(args)
            .current_dir(cwd)
            .env("WISPLY_HOME", &self.0)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CLAUDE_CODE_SESSION_ID", sid)
            .env_remove("MSYSTEM")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim_end().to_string()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = Command::new(EXE).arg("stop").env("WISPLY_HOME", &self.0).output();
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]; // allow-secret
    let ok = Command::new("git").arg("-C").arg(dir).args(who).args(args).output().unwrap().status.success();
    assert!(ok, "git {args:?}");
}

fn shop(home: &Home) -> PathBuf {
    let dir = home.0.join("work").join("Shop");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("Cargo.toml"), "[package]\nname = \"Shop\"\nversion = \"0.1.0\"\n").unwrap();
    let files = ["cart", "checkout", "lib", "main", "orders", "prices", "stock", "tax", "invoices", "vouchers"];
    for name in files {
        fs::write(dir.join("src").join(format!("{name}.rs")), "// shop").unwrap();
        fs::write(dir.join("tests").join(format!("{name}_flow.rs")), "// test").unwrap();
    }
    for name in ["0001_orders", "0002_stock", "0003_vouchers", "0004_tax", "0005_invoices"] {
        fs::create_dir_all(dir.join("migrations")).unwrap();
        fs::write(dir.join("migrations").join(format!("{name}.sql")), "-- shop").unwrap();
    }
    for name in ["README.md", "CHANGELOG.md", "docker-compose.yml", "rustfmt.toml", "deploy.sh"] {
        fs::write(dir.join(name), "shop").unwrap();
    }
    git(&dir, &["init", "-q"]);
    for said in [
        "feat: reserve the stock of every item when a checkout starts",
        "fix: round the tax once per order and no longer once per line",
        "refactor: move the mail templates into their own folder with tests",
        "test: cover a cancelled order with a voucher and a partial refund",
        "chore: update the database driver and the queue library together",
    ] {
        git(&dir, &["commit", "-q", "--allow-empty", "-m", said]);
    }
    dir
}

fn note(s: &mut Store, project: &str, kind: &str, title: &str, source: &str) -> i64 {
    let body = "";
    s.add_note(&NewNote { project, kind, title, body, source, session: "" }).unwrap().unwrap()
}

fn seed(home: &Home, cwd: &Path) {
    let mut s = Store::open(&home.0).unwrap();
    let areas = ["cart", "login", "mail", "invoice", "search", "stock", "refund", "voucher", "shipping", "report"];
    for i in 0..271 {
        let area = areas[i % areas.len()];
        let title = format!("Finding {i} on the {area} page: the query ran once per row and was batched into one call");
        note(&mut s, if i % 3 == 0 { "" } else { "Shop" }, "fact", &title, "session");
    }
    for title in [
        "The staging server restarts every night at three, a job that runs longer than that has to resume by itself",
        "The shop owner wants invoices as PDF attachments and a copy of each in the folder of the tax advisor",
        "Payment provider test keys are in the password manager under the name of the shop, never in the repository",
    ] {
        note(&mut s, "Shop", "fact", title, "user");
    }
    for (project, rules) in [("", GLOBAL_PINS), ("Shop", SHOP_PINS)] {
        for rule in rules {
            let id = note(&mut s, project, "rule", rule, "user");
            s.pin(id, true).unwrap().unwrap();
        }
    }
    for rule in PROJECT_RULES {
        note(&mut s, "Shop", "rule", rule, "vault");
    }
    note(
        &mut s,
        "Shop",
        "project",
        "Shop: the web shop of a bakery, written in Rust with server rendered pages and a PostgreSQL database. \
         Orders, stock, vouchers and invoices live in one service, mails go through a queue.",
        "user",
    );
    let at = cwd.display().to_string();
    for (sid, title, summary, next) in [
        (
            "old-1",
            "Voucher totals",
            "Fixed the total of an order with a voucher and a partial refund, both covered by new tests. The sum is now \
             taken from the stored lines, so an old order shows the same total as on the day it was paid.",
            "the refund mail still shows the old total and needs the same sum as the order page",
        ),
        (
            "old-2",
            "Stock reservation",
            "Stock is now reserved when a checkout starts and freed after fifteen minutes without payment. The queue \
             worker does it, and a test with two buyers for the last item passes on the staging database.",
            "",
        ),
    ] {
        s.session_seen(sid, "Shop", &at, "", false).unwrap();
        let record = Record {
            title: title.into(),
            summary: summary.into(),
            why: String::new(),
            rejected: String::new(),
            next: next.into(),
        };
        s.session_learned(sid, 0, 0.0, &record).unwrap();
    }
}

fn routines(home: &Home) {
    let dir = home.0.join("routines");
    fs::create_dir_all(&dir).unwrap();
    for name in ["open-the-shop-admin", "export-the-daily-orders", "check-the-staging-mails"] {
        let routine = json!({"name": name, "about": name.replace('-', " "), "steps": []});
        fs::write(dir.join(format!("{name}.json")), routine.to_string()).unwrap();
    }
}

fn transcript(home: &Home, cwd: &Path) -> PathBuf {
    let user = |t: &str| json!({"type": "user", "message": {"content": t}});
    let said = |t: &str| json!({"type": "assistant", "message": {"content": [{"type": "text", "text": t}]}});
    let edit = |f: &str| {
        let file = cwd.join(f).display().to_string();
        json!({"type": "assistant", "message": {"content":
            [{"type": "tool_use", "name": "Edit", "input": {"file_path": file}}]}})
    };
    let answered = |q: &str, a: &str| {
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": q, "content": "ok"}]},
            "toolUseResult": {"questions": [{"question": q}], "answers": {q: a}}})
    };
    let mut rows = vec![
        user(
            "Move the export of the daily order report into the queue worker so the admin page stops timing out. \
              The shop owner downloads it every morning and by now it takes longer than the proxy waits.",
        ),
        said(
            "Root cause: the export holds the database lock while it renders, so I chose a separate queue worker \
              instead of a longer timeout, which would have kept the checkout waiting behind the report.",
        ),
        user(
            "keep the old export endpoint working for one more release, some shop owners call it from a script that \
              they wrote years ago and that nobody can change before the next quarter",
        ),
        user(
            "the file should be a CSV with a semicolon as separator, the accountant opens it in a German Excel, so \
              write the decimals with a comma and keep the date in the first column as before",
        ),
        answered(
            "Which queue should the export job use, the mail queue or a new one for long jobs?",
            "A new queue for long jobs, the mail queue must never wait behind an export, and give it one worker of \
             its own so that two large shops cannot block each other",
        ),
        answered(
            "How long is a finished export file kept before the worker deletes it?",
            "Seven days, and the admin page shows the date until which the link works. After that the button makes a \
             new export instead of showing an error",
        ),
        answered(
            "Should the old endpoint answer with the file or with a link to the job?",
            "With the file as before, it waits for the job for at most sixty seconds and answers with a clear message \
             and the link to the job when it takes longer",
        ),
        user("also write a test that runs two exports at the same time and checks both files"),
        user("the progress bar on the admin page should show the number of rows, not a spinner"),
        user("run the whole test suite and open the pull request when it is green"),
    ];
    for file in ["src/export.rs", "src/queue.rs", "src/admin.rs", "src/lib.rs", "tests/export.rs", "src/orders.rs"] {
        rows.push(edit(file));
    }
    rows.push(said(
        "Decided to keep /v1/export as a thin wrapper because clients cannot update at once. It starts \
                   the same job as the new endpoint and waits for it, so both paths render one and the same file.",
    ));
    rows.push(said("All tests are green. Shipped it as https://github.com/o/shop/pull/41 and waiting for review."));
    let path = home.0.join("session.jsonl");
    let lines: Vec<String> = rows.iter().map(Value::to_string).collect();
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    path
}

/// The characters of each part of a start text, in the order the parts come.
fn parts(text: &str) -> Vec<(String, usize)> {
    const HEADS: [(&str, &str); 14] = [
        ("Wisply handoff", "handoff"),
        ("Wisply memory (", "header"),
        ("Wisply after the summary", "header"),
        ("About:", "about"),
        ("Open to-dos", "todos"),
        ("Last session", "sessions"),
        ("Last commits", "commits"),
        ("Pinned:", "pins"),
        ("Project rules", "project rules"),
        ("Remembered", "remembered"),
        ("Folder here", "folder"),
        ("Several steps", "rule: one call"),
        ("Where or how", "rule: scout"),
        ("Answers to the user", "rule: answers"),
    ];
    let mut out: Vec<(String, usize)> = Vec::new();
    for line in text.lines() {
        let head = HEADS.iter().find(|(start, _)| line.starts_with(start)).map(|(_, name)| *name);
        match (head, out.last_mut()) {
            (Some(name), _) => out.push((name.to_string(), line.chars().count() + 1)),
            (None, Some(last)) => last.1 += line.chars().count() + 1,
            (None, None) => out.push(("other".to_string(), line.chars().count() + 1)),
        }
    }
    out
}

#[test]
fn the_start_texts_of_a_used_home_stay_in_their_budget() {
    let home = Home::new();
    let cwd = shop(&home);
    seed(&home, &cwd);
    routines(&home);
    for (i, task) in TODOS.iter().enumerate() {
        home.run(&cwd, &["todo", "add", task]);
        if i < 2 {
            home.run(&cwd, &["todo", "doing", &(i + 1).to_string()]);
        }
    }
    let path = transcript(&home, &cwd);
    let data = |sid: &str, extra: Value| {
        let mut v = json!({"cwd": cwd.display().to_string(), "session_id": sid,
            "transcript_path": path.display().to_string()});
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v.to_string()
    };
    let start =
        |sid: &str, source: &str| home.run_as(sid, &cwd, &["hook", "start", &data(sid, json!({"source": source}))]);
    let startup = start("s1", "startup");
    let resume = start("s1", "resume");
    home.run(&cwd, &["hook", "compact", &data("s1", json!({"trigger": "auto"}))]);
    let compact = start("s1", "compact");
    home.run(&cwd, &["hook", "end", &data("s1", json!({"reason": "clear"}))]);
    let clear = start("s2", "clear");
    let texts = [("startup", &startup), ("resume", &resume), ("compact", &compact), ("clear", &clear)];
    for (i, (name, text)) in texts.into_iter().enumerate() {
        let (before, after) = (BEFORE[i], text.chars().count());
        println!("=== {name}: {before} characters before, {after} after, {} % less", 100 - after * 100 / before);
        for (part, chars) in parts(text) {
            println!("    {part}: {chars}");
        }
        println!("{text}");
    }
    for (i, (name, text)) in texts.into_iter().enumerate() {
        assert!(text.chars().count() <= BUDGET[i], "{name}: {} characters", text.chars().count());
        for rule in GLOBAL_PINS.iter().chain(&SHOP_PINS) {
            let first = rule.split(". ").next().unwrap_or(rule);
            assert!(text.contains(first), "{name} misses the pinned rule {first}: {text}");
        }
        // A resume names every to-do; a new start only counts them, they come with the first message.
        let named = match name {
            "compact" => 2,
            "resume" => TODOS.len(),
            _ => 0,
        };
        for task in TODOS.iter().take(named) {
            assert!(text.contains(task), "{name} misses the to-do {task}: {text}");
        }
    }
    for (name, text) in [("startup", &startup), ("clear", &clear)] {
        assert!(text.contains("\nOpen to-dos: 8 (wisply todo)\n"), "{name}: {text}");
        assert!(!text.contains(TODOS[0]) && !text.contains("Last session"), "{name}: {text}");
        assert!(text.contains("Rust crate Shop, test: cargo test"), "{name}: {text}");
    }
    assert!(compact.contains("\n  - src/export.rs"), "{compact}");
    assert!(clear.starts_with("Before /clear: ") && !clear.contains("src/export.rs"), "{clear}");
    let go_on = home.run_as("s2", &cwd, &["suggest", &data("s2", json!({"prompt": "mach da weiter"}))]);
    for told in ["\n  - src/export.rs", TODOS[0], "Open: the refund mail still shows"] {
        assert!(go_on.contains(told), "the first message misses {told}: {go_on}");
    }
    // A resumed session has the rules for how to work above; every other start says them.
    for (name, text) in [("startup", &startup), ("compact", &compact), ("clear", &clear)] {
        for rule in ["Several steps go in one call: ", "wisply scout \"<question", "Answers to the user: "] {
            assert!(text.contains(rule), "{name} misses {rule}: {text}");
        }
    }
}
