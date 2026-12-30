use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");

fn run(home: &Path, base: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(EXE)
        .args(args)
        .env("WISPLY_HOME", home)
        .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, home)
        .env("WISPLY_RESEARCH_BASE", base)
        .env("CLAUDE_CODE_SESSION_ID", "it-research")
        .env_remove("MSYSTEM")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

fn page(title: &str, body: &str) -> String {
    format!("<html><head><title>{title}</title></head><body><main><h1>{title}</h1>{body}</main></body></html>")
}

fn link(url: &str, title: &str) -> String {
    format!(r#"<a class="result__a" href="{url}">{title}</a>"#)
}

fn answer(path: &str, port: u16) -> (u16, &'static str, String) {
    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let a = format!("http://127.0.0.1:{port}");
    let b = format!("http://localhost:{port}");
    let html = |body: String| (200, "text/html", body);
    let json = |body: &str| (200, "application/json", body.to_string());
    match route {
        "/duckduckgo" if query.contains("sqlite") => (403, "text/html", "no".into()),
        "/duckduckgo" if query.contains("folialib") => html(link(&format!("{b}/folialib"), "FoliaLib project page")),
        "/duckduckgo" if query.contains("folia") => html(
            link(&format!("{a}/guide"), "Folia scheduling guide for plugins")
                + &link(&format!("{b}/forum"), "Forum thread about Folia schedulers"),
        ),
        "/brave" => html(link(&format!("{a}/wal"), "SQLite and its WAL file")),
        "/guide" => html(page(
            "Folia scheduling guide",
            &format!(
                "<h2>Region scheduler</h2><p>Folia replaces the Bukkit scheduler with a region scheduler. Use FoliaLib \
                 0.4.3 to wrap the global, region and entity schedulers in one API.</p><h2>Other</h2><p>{}</p>",
                "Cooking recipes and garden tips that have nothing to do with the question at all. ".repeat(4)
            ),
        )),
        "/forum" => html(page(
            "Forum: Folia schedulers",
            "<p>I moved my plugin to FoliaLib and the Folia region scheduler last week. It keeps one code path for \
             Paper servers too, and nobody has reported a crash since that day, not even with two hundred players.</p>",
        )),
        "/folialib" => html(page(
            "FoliaLib",
            "<p>FoliaLib is a wrapper for the Folia region scheduler. It also covers async tasks, teleports and delayed \
             entity work, and picks the right thread for each call when the server starts up for the first time.</p>",
        )),
        "/wal" => html(page(
            "Write-ahead log",
            "<p>The SQLite WAL file grows while a reader stays open, because a checkpoint cannot pass that reader. Close \
             long reads or call wal_checkpoint(TRUNCATE) from time to time, then the file becomes small again.</p>",
        )),
        "/stackoverflow" if query.contains("e0502") => json(
            r#"{"items":[{"link":"https://stackoverflow.com/questions/7/x","title":"Cannot borrow as mutable","body":"<p>Why?</p>","answer_count":1}]}"#,
        ),
        "/answers" => json(
            r#"{"items":[{"question_id":7,"is_accepted":true,"score":31,"body":"<p>E0502 says you cannot borrow a value as mutable while a shared borrow lives. End the shared borrow first.</p>"}]}"#,
        ),
        "/crates.io" => json(
            r#"{"crates":[{"name":"ureq","description":"Simple HTTP client with a timeout for every request","max_stable_version":"3.1.2","recent_downloads":12000000,"updated_at":"2026-01-02T03:04:05Z"}]}"#,
        ),
        _ => json("{}"),
    }
}

fn web(asked: Arc<Mutex<Vec<String>>>) -> u16 {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    thread::spawn(move || {
        for link in server.incoming().flatten() {
            let asked = asked.clone();
            thread::spawn(move || {
                let mut reader = BufReader::new(link.try_clone().unwrap());
                let mut first = String::new();
                let _ = reader.read_line(&mut first);
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 && line != "\r\n" {
                    line.clear();
                }
                let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                asked.lock().unwrap().push(path.clone());
                let (status, ctype, body) = answer(&path, port);
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: {ctype}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let mut link = link;
                let _ = link.write_all(head.as_bytes());
                let _ = link.write_all(body.as_bytes());
            });
        }
    });
    port
}

struct Home {
    path: PathBuf,
    base: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Home {
    fn new(name: &str) -> Home {
        let path = std::env::temp_dir().join(format!("wisply-it-research-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        Home { path, base: format!("http://127.0.0.1:{}", web(asked.clone())), asked }
    }

    fn says(&self, args: &[&str]) -> String {
        // The search has a fixed time budget. On a busy PC it can run out before the local pages answer.
        let ask = || run(&self.path, &self.base, &[&["research"], args].concat());
        let (code, out) = (0..3).map(|_| ask()).find(|(code, _)| *code == 0).unwrap_or_else(ask);
        assert_eq!(code, 0, "{out}");
        out
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = run(&self.path, "", &["stop"]);
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn research_searches_reads_ranks_and_saves() {
    let home = Home::new("flow");
    let out = home.says(&["folia region scheduler", "folia scheduler plugin"]);
    assert!(out.starts_with("3 of 3 pages fit, "), "{out}");
    assert!(out.contains("[1] ") && out.contains("Folia scheduling guide · http://127.0.0.1:"), "{out}");
    assert!(out.contains("Folia replaces the Bukkit scheduler with a region scheduler."), "{out}");
    assert!(out.contains("FoliaLib is a wrapper for the Folia region scheduler."), "{out}");
    assert!(!out.contains("Cooking recipes") && out.chars().count() <= 1500, "{out}");
    let paths = home.asked();
    assert!(paths.iter().any(|p| p.starts_with("/duckduckgo") && p.contains("folialib")), "{paths:?}");
    assert!(!paths.iter().any(|p| p.starts_with("/brave")), "{paths:?}");
    let texts = out.rsplit_once("all texts: ").unwrap().1.trim();
    assert!(fs::read_to_string(texts).unwrap().contains("Cooking recipes"));
    let saved: Vec<_> = fs::read_dir(home.path.join("vault/Research")).unwrap().flatten().collect();
    assert_eq!(saved.len(), 1);
    let note = fs::read_to_string(saved[0].path()).unwrap();
    assert!(note.contains("type: research") && note.contains("Folia scheduling guide · "), "{note}");

    let again = home.says(&["scheduler of the folia region"]);
    assert!(again.ends_with("(saved today; --fresh searches again)"), "{again}");
    assert_eq!(home.asked().len(), paths.len());

    let quick = home.says(&["folia region scheduler", "--quick", "--fresh"]);
    assert!(quick.chars().count() <= 900 && !quick.contains("saved today"), "{quick}");
    let asked: Vec<String> = home.asked().split_off(paths.len());
    assert_eq!(asked.iter().filter(|p| p.starts_with("/duckduckgo")).count(), 1, "{asked:?}");
}

#[test]
fn errors_packages_and_blocked_engines_find_their_source() {
    let home = Home::new("kinds");
    let out = home.says(&["error[E0502]: cannot borrow `v` as mutable because it is also borrowed as immutable"]);
    assert!(out.contains("Cannot borrow as mutable · https://stackoverflow.com/questions/7/x"), "{out}");
    assert!(out.contains("End the shared borrow first."), "{out}");
    assert!(home.asked().iter().any(|p| p.starts_with("/github-issues?q=%22cannot+borrow")), "{:?}", home.asked());

    let out = home.says(&["ureq request timeout rust"]);
    assert!(out.contains("(Rust crate 3.1.2, 12.0M downloads in 90 days)"), "{out}");
    assert!(out.contains("how to use it: wisply docs ureq \"request timeout\""), "{out}");

    let out = home.says(&["sqlite wal file grows"]);
    assert!(
        out.contains("duckduckgo blocked (http 403)") && out.contains("a checkpoint cannot pass that reader"),
        "{out}"
    );
    let blocked = fs::read_to_string(home.path.join("research/engines.json")).unwrap();
    assert!(blocked.contains("duckduckgo") && !blocked.contains("brave"), "{blocked}");

    let (code, out) = run(&home.path, &home.base, &["research", "kafka consumer lag", "--since", "yesterday"]);
    assert!(code != 0 && out.contains("--since cannot read \"yesterday\""), "{out}");
    let (code, out) = run(&home.path, &home.base, &["research", "kafka consumer lag", "--since", "30d"]);
    assert!(code != 0 && out.contains("research found nothing that fits"), "{out}");
}
