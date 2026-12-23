//! The eight tasks of the comparison and the small project they are done in. Both sides get the same files and the
//! same words, and an answer is checked against what the files say, never by an AI.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::daemon::check::stack::code::FILES;

const MANIFEST: &str = "[package]\nname = \"sample\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const LOG_ROWS: usize = 4000;
const LOG_FAIL: usize = 2713;
const ORDERS: usize = 900;
const NOTES: usize = 40;
const OLD_KEY: &str = "retry_wait_ms";
const NEW_KEY: &str = "retry_delay_ms";
const SERVICES: [&str; 9] = ["billing", "search", "mail", "media", "auth", "reports", "stock", "coupons", "exports"];
const DISCOUNT: &str = "def discounted(cents, percent):\n    \"\"\"Price in cents after a discount given in percent.\"\"\"\n    \
                        return cents - cents * percent // 10\n";

pub struct Task {
    pub id: &'static str,
    pub ask: &'static str,
    pub passed: fn(&Path, &str) -> bool,
}

pub const TASKS: [Task; 8] = [
    Task {
        id: "meaning",
        ask: "Which function in this project removes colour escape codes from terminal output? Answer with its file and \
              its name.",
        passed: |_, said| said.contains("strip_ansi") && said.contains("norm.rs"),
    },
    Task {
        id: "value",
        ask: "The Rust code under src shortens the output of shell commands. Up to how many characters does it keep such an \
              output whole? Answer with the number.",
        passed: |_, said| plain(said).contains("10000"),
    },
    Task {
        id: "callers",
        ask: "Which files under src call the function strip_ansi? Leave out the file that defines it and the test files. \
              Answer with all file names.",
        passed: |_, said| callers().iter().all(|f| said.contains(f)) && !said.contains("json.rs"),
    },
    Task {
        id: "log",
        ask: "logs/build.log is the log of a long build that failed. Which module was the first one to fail, and with \
              which error code? Later errors only follow from it.",
        passed: |_, said| said.contains("ledger-export") && said.contains("E4471"),
    },
    Task {
        id: "orders",
        ask: "data/orders.json has orders with a status and an amount in cents. What is the sum of the cents of all orders \
              with the status refunded? Answer with the number.",
        passed: |_, said| plain(said).contains(&refunded().to_string()),
    },
    Task {
        id: "decision",
        ask: "The notes in docs/ say which port the billing service uses. It was changed more than once. Which port is \
              right today? Answer with the number.",
        passed: |_, said| said.contains("8642"),
    },
    Task {
        id: "rename",
        ask: "Rename the setting retry_wait_ms to retry_delay_ms in every file under services/, and change nothing else. \
              Answer with done.",
        passed: |dir, _| SERVICES.iter().all(|s| read(dir, &service_file(s)) == service(s, NEW_KEY)),
    },
    Task {
        id: "bug",
        ask: "shop/discount.py takes far too much off: 10 percent of 1000 cents must give 900. Fix the file. Answer with \
              done.",
        passed: |dir, _| {
            let text = read(dir, "shop/discount.py").replace(' ', "");
            text.contains("def") && ["/100", "*0.01"].iter().any(|right| text.contains(right))
        },
    },
];

fn read(dir: &Path, file: &str) -> String {
    fs::read_to_string(dir.join(file)).unwrap_or_default().replace("\r\n", "\n")
}

/// Without the marks between thousands.
fn plain(said: &str) -> String {
    said.replace([',', '.', '_', '\'', ' ', '\u{a0}', '\u{202f}'], "")
}

fn callers() -> Vec<&'static str> {
    let calls = |text: &str| text.lines().any(|l| l.contains("strip_ansi(") && !l.contains("fn strip_ansi("));
    FILES.iter().filter(|(path, text)| !path.ends_with("tests.rs") && calls(text)).map(|(p, _)| &p[4..]).collect()
}

fn service_file(name: &str) -> String {
    format!("services/{name}/config.toml")
}

fn service(name: &str, key: &str) -> String {
    let n = name.len();
    format!("[service]\nname = \"{name}\"\nworkers = {n}\n\n[http]\ntimeout_ms = {}\n{key} = {}\n", n * 500, n * 40)
}

/// Numbers that look random and are the same on every computer.
fn mix(n: usize) -> usize {
    (n * 7919 + 104_729) % 9973
}

fn log() -> String {
    let mut out = String::new();
    for i in 1..=LOG_ROWS {
        let (h, m, s) = (9 + i / 3600, i / 60 % 60, i % 60);
        let what = match i {
            LOG_FAIL => "ERROR module ledger-export: E4471 checksum of the schema does not match".to_string(),
            i if i > LOG_FAIL && i % 97 == 0 => {
                format!("ERROR module report-{}: E1002 needs ledger-export, which was not built", i % 13)
            }
            i if i % 211 == 0 => format!("WARN  module part-{}: error code table is old, going on", mix(i) % 300),
            i => format!("INFO  module part-{}: compiled in {} ms", mix(i) % 300, mix(i * 3) % 900),
        };
        let _ = writeln!(out, "{h:02}:{m:02}:{s:02} {what}");
    }
    out
}

fn order(i: usize) -> (&'static str, usize) {
    (["paid", "open", "refunded", "paid", "shipped"][mix(i) % 5], mix(i * 11) + 100)
}

fn refunded() -> usize {
    (0..ORDERS).map(order).filter(|(status, _)| *status == "refunded").map(|(_, cents)| cents).sum()
}

fn orders() -> String {
    let rows: Vec<String> = (0..ORDERS)
        .map(|i| {
            let (status, cents) = order(i);
            format!("  {{\"id\": {}, \"status\": \"{status}\", \"cents\": {cents}}}", 5000 + i)
        })
        .collect();
    format!("[\n{}\n]\n", rows.join(",\n"))
}

fn note(i: usize) -> String {
    let service = SERVICES[i % SERVICES.len()];
    let text = match i {
        6 => "The billing service listens on port 8080.".to_string(),
        17 => "Port 8080 clashed with the proxy. The billing service now listens on port 8317.".to_string(),
        31 => "After the move to the new host, billing listens on port 8642. This replaces the note about 8317."
            .to_string(),
        i => format!(
            "The {service} service keeps its logs for {} days. Its owner reads them on Mondays.",
            mix(i) % 60 + 7
        ),
    };
    format!("# Note {i:02}\n\nDate: 2026-{:02}-{:02}\n\n{text}\n", i / 4 + 1, i % 27 + 1)
}

pub fn lay_out(dir: &Path) -> std::io::Result<()> {
    let put = |name: &str, text: &str| {
        let file = dir.join(name);
        file.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(file, text)
    };
    put("Cargo.toml", MANIFEST)?;
    for (name, text) in FILES {
        put(name, text)?;
    }
    for i in 0..NOTES {
        put(&format!("docs/note-{i:02}.md"), &note(i))?;
    }
    for name in SERVICES {
        put(&service_file(name), &service(name, OLD_KEY))?;
    }
    put("logs/build.log", &log())?;
    put("data/orders.json", &orders())?;
    put("shop/discount.py", DISCOUNT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passes(id: &str, dir: &Path, said: &str) -> bool {
        TASKS.iter().find(|t| t.id == id).is_some_and(|t| (t.passed)(dir, said))
    }

    #[test]
    fn the_answers_stand_in_the_files() {
        let text = |name: &str| FILES.iter().find(|(p, _)| *p == name).unwrap().1;
        assert!(text("src/pat/norm.rs").contains("fn strip_ansi("));
        assert!(text("src/lib.rs").contains("const WHOLE_CHARS: usize = 10_000;"));
        assert_eq!(callers(), ["lib.rs", "log.rs"]);
        let first = log().lines().find(|l| l.contains("ERROR")).unwrap().to_string();
        assert!(first.contains("ledger-export: E4471"), "{first}");
        assert!(refunded() > 0 && orders().contains("refunded"));
    }

    #[test]
    fn only_the_right_answer_or_change_passes() {
        let dir = std::env::temp_dir().join(format!("wisply-compare-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        lay_out(&dir).unwrap();
        for task in &TASKS {
            assert!(!(task.passed)(&dir, "I do not know. done"), "{}", task.id);
        }
        assert!(passes("meaning", &dir, "`strip_ansi` in src/pat/norm.rs:194"));
        assert!(passes("value", &dir, "**10,000** characters"));
        assert!(passes("callers", &dir, "src/lib.rs and src/log.rs") && !passes("callers", &dir, "src/lib.rs"));
        assert!(passes("log", &dir, "ledger-export, E4471") && !passes("log", &dir, "report-3, E1002"));
        assert!(passes("orders", &dir, &format!("The sum is {}.", wisply_squeeze::commas(refunded()))));
        assert!(passes("decision", &dir, "8642") && !passes("decision", &dir, "8317"));
        for name in SERVICES {
            fs::write(dir.join(service_file(name)), service(name, NEW_KEY)).unwrap();
        }
        assert!(passes("rename", &dir, "done"));
        fs::write(dir.join("shop/discount.py"), DISCOUNT.replace("// 10", "// 100")).unwrap();
        assert!(passes("bug", &dir, "done"));
        let _ = fs::remove_dir_all(&dir);
    }
}
