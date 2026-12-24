//! The helper's PreToolUse hook (`wisply job guard <id>`): counts steps and refuses what a routine job must
//! not do on its own (delete, push, publish, deploy, stop programs, change the system, write outside the
//! `--edit` folders). It reads command heads, not every trick a shell allows; the git snapshot after the
//! helper catches what slips through inside a repo.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use super::shellwords::{head_name, is_assign, is_count, segments, unredirected, words};
use super::store;

const INPUT_MAX: u64 = 1 << 20;
const DEPTH_MAX: u8 = 3;
const DELETE: [&str; 17] = [
    "rm",
    "rmdir",
    "del",
    "erase",
    "rd",
    "remove-item",
    "ri",
    "unlink",
    "shred",
    "srm",
    "trash",
    "clear-content",
    "clear-item",
    "remove-itemproperty",
    "format-volume",
    "clear-disk",
    "remove-partition",
];
const SYSTEM: [&str; 27] = [
    "shutdown",
    "reboot",
    "poweroff",
    "halt",
    "format",
    "diskpart",
    "bcdedit",
    "taskkill",
    "tskill",
    "kill",
    "pkill",
    "killall",
    "stop-process",
    "spps",
    "sc",
    "setx",
    "restart-computer",
    "stop-computer",
    "set-executionpolicy",
    "set-itemproperty",
    "new-itemproperty",
    "mkfs",
    "schtasks",
    "systemctl",
    "launchctl",
    "netsh",
    "takeown",
];
const REMOTE: [&str; 9] = ["ssh", "scp", "sftp", "rsync", "ftp", "telnet", "nc", "ncat", "asyncworker"];
const DEPLOY: [&str; 12] = [
    "vercel",
    "netlify",
    "wrangler",
    "firebase",
    "flyctl",
    "fly",
    "heroku",
    "twine",
    "gcloud",
    "az",
    "aws",
    "serverless",
];
const WRAPPERS: [&str; 17] = [
    "env", "xargs", "exec", "nohup", "time", "nice", "ionice", "command", "call", "start", "rtk", "timeout", "then",
    "do", "else", "{", "!",
];
const ADMIN: [&str; 3] = ["sudo", "doas", "runas"];
const GIT_READ: [&str; 34] = [
    "status",
    "diff",
    "log",
    "show",
    "grep",
    "ls-files",
    "ls-tree",
    "blame",
    "rev-parse",
    "rev-list",
    "describe",
    "cat-file",
    "shortlog",
    "for-each-ref",
    "merge-base",
    "name-rev",
    "check-ignore",
    "count-objects",
    "help",
    "version",
    "whatchanged",
    "show-ref",
    "ls-remote",
    "fetch",
    "var",
    "diff-tree",
    "diff-files",
    "diff-index",
    "range-diff",
    "cherry",
    "check-attr",
    "annotate",
    "show-branch",
    "verify-commit",
];
const WISPLY_OK: [&str; 10] =
    ["recall", "code", "research", "docs", "more", "peek", "help", "version", "routines", "watch"];

pub fn run(home: &Path, id: &str) -> ExitCode {
    let mut raw = String::new();
    let _ = io::stdin().take(INPUT_MAX).read_to_string(&mut raw);
    let verdict = decide(home, id, &raw);
    log(home, id, &raw, verdict.as_deref());
    if let Some(why) = verdict {
        let out = json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why,
        }});
        println!("{out}");
    }
    ExitCode::SUCCESS
}

fn decide(home: &Path, id: &str, raw: &str) -> Option<String> {
    let Some(job) = store::load(home, id) else { return Some(deny("the job is gone")) };
    let Ok(event) = serde_json::from_str::<Value>(raw) else { return Some(deny("the guard could not read this call")) };
    let used = count_step(home, id);
    if used > job.steps {
        return Some(format!(
            "Step limit reached ({used} of {}). Use no more tools; answer now in the agreed format.",
            job.steps
        ));
    }
    let input = &event["tool_input"];
    match event["tool_name"].as_str().unwrap_or_default() {
        "Bash" | "PowerShell" => bash(input["command"].as_str().unwrap_or_default()),
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let file = input["file_path"].as_str().or_else(|| input["notebook_path"].as_str()).unwrap_or_default();
            writable(home, &job, file)
        }
        _ => None,
    }
}

fn count_step(home: &Path, id: &str) -> u32 {
    let path = store::dir(home, id).join("steps");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(b".");
    }
    fs::metadata(&path).map_or(u32::MAX, |m| u32::try_from(m.len()).unwrap_or(u32::MAX))
}

fn log(home: &Path, id: &str, raw: &str, verdict: Option<&str>) {
    let event: Value = serde_json::from_str(raw).unwrap_or_default();
    let what = event["tool_input"]["command"]
        .as_str()
        .or_else(|| event["tool_input"]["file_path"].as_str())
        .unwrap_or_default()
        .replace('\n', " ");
    let line = format!(
        "{} {} {} {}\n",
        store::now(),
        if verdict.is_some() { "deny" } else { "allow" },
        event["tool_name"].as_str().unwrap_or("?"),
        what.chars().take(160).collect::<String>()
    );
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(store::dir(home, id).join("guard.log")) {
        let _ = file.write_all(line.as_bytes());
    }
}

fn deny(what: &str) -> String {
    format!("NEEDS-GO: {what}. A job does not do this on its own; stop and name it in your NEEDS-GO line.")
}

/// A path in one spelling: forward slashes, `/e/x` as `e:/x` and lower case on Windows, `.` and `..` gone.
pub fn norm(path: &str) -> String {
    let mut text = path.trim().replace('\\', "/");
    if cfg!(windows) {
        let b = text.as_bytes();
        if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
            text = format!("{}:{}", &text[1..2], &text[2..]);
        }
        text = text.to_lowercase();
    }
    let lead = if text.starts_with('/') { "/" } else { "" };
    let mut parts: Vec<&str> = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("{lead}{}", parts.join("/"))
}

pub fn inside(path: &str, folder: &str) -> bool {
    path == folder || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

fn absolute(job_dir: &str, file: &str) -> String {
    let f = file.trim().replace('\\', "/");
    let rooted = f.starts_with('/') || f.as_bytes().get(1) == Some(&b':');
    if rooted { f } else { format!("{job_dir}/{f}") }
}

fn writable(home: &Path, job: &store::Job, file: &str) -> Option<String> {
    if file.trim().is_empty() {
        return Some(deny("a write without a file path"));
    }
    let path = norm(&absolute(&job.dir, file));
    if inside(&path, &norm(&home.to_string_lossy())) {
        return Some(deny(&format!("{file} is in Wisply's own folder")));
    }
    if job.edit.is_empty() {
        return Some(deny("this job may not change files (it has no --edit folders)"));
    }
    if job.edit.iter().any(|d| inside(&path, &norm(d))) {
        return None;
    }
    Some(deny(&format!("{file} is outside the folders this job may change ({})", job.edit.join(", "))))
}

/// Why a Bash command must wait for the user, or nothing when it may run.
pub fn bash(line: &str) -> Option<String> {
    let low = line.to_lowercase();
    if low.contains("-encodedcommand") {
        return Some(deny("an encoded command"));
    }
    segments(line).iter().find_map(|s| segment(&words(s), 0))
}

fn segment(words: &[String], depth: u8) -> Option<String> {
    let words = &unredirected(words);
    let mut i = 0;
    while i < words.len() {
        let name = head_name(&words[i]);
        if words[i].is_empty() || is_assign(&words[i]) {
            i += 1;
        } else if ADMIN.contains(&name.as_str()) {
            return Some(deny(&format!("{name} runs as admin")));
        } else if WRAPPERS.contains(&name.as_str()) {
            i += 1;
            while i < words.len() && (words[i].starts_with('-') || is_count(&words[i])) {
                i += 1;
            }
        } else {
            break;
        }
    }
    let rest = words.get(i..).filter(|r| !r.is_empty())?;
    if depth < DEPTH_MAX {
        for (k, word) in rest.iter().enumerate() {
            let low = word.to_lowercase();
            let inner = if ["-c", "/c", "/k", "-command"].contains(&low.as_str()) {
                rest.get(k + 1).and_then(|line| segments(line).iter().find_map(|s| segment(&self::words(s), depth + 1)))
            } else if ["-exec", "-execdir", "-ok"].contains(&low.as_str()) {
                segment(&rest[k + 1..], depth + 1)
            } else {
                None
            };
            if inner.is_some() {
                return inner;
            }
        }
    }
    verdict(&head_name(&rest[0]), &rest[1..])
}

fn verdict(head: &str, raw: &[String]) -> Option<String> {
    let args: Vec<String> = raw.iter().map(|a| a.to_lowercase()).collect();
    let has = |x: &str| args.iter().any(|a| a == x);
    let first = args.iter().find(|a| !a.starts_with('-')).map_or("", String::as_str);
    let no = |what: String| Some(deny(&what));
    match head {
        h if DELETE.contains(&h) => no(format!("{h} deletes files")),
        h if SYSTEM.contains(&h) => no(format!("{h} changes the system or stops programs")),
        h if REMOTE.contains(&h) => no(format!("{h} reaches another machine")),
        h if DEPLOY.contains(&h) => no(format!("{h} publishes or deploys")),
        "find" if has("-delete") => no("find -delete deletes files".into()),
        "powershell" | "pwsh"
            if args.iter().any(|a| a.len() >= 2 && ("-encodedcommand".starts_with(a.as_str()) || a == "-ec")) =>
        {
            no("an encoded command".into())
        }
        "git" => git(&args),
        "gh" => gh(&args),
        "wisply" | "lighting" if !WISPLY_OK.contains(&first) => no(format!("wisply {first} is not part of a job")),
        "curl" => curl(raw),
        "wget"
            if args.iter().any(|a| a.starts_with("--post") || a.starts_with("--method") || a.starts_with("--body")) =>
        {
            no("wget sends data".into())
        }
        "invoke-webrequest" | "iwr" | "invoke-restmethod" | "irm" if has("-body") || has("-infile") || sends(&args) => {
            no(format!("{head} sends data"))
        }
        "cargo"
            if ["clean", "publish", "install", "uninstall", "login", "logout", "owner", "yank"].contains(&first) =>
        {
            no(format!("cargo {first} is not part of a job"))
        }
        "npm" | "pnpm" | "yarn" | "bun" => node(head, &args, first),
        "pip" | "pip3" | "pipx" | "uv" if ["install", "uninstall"].contains(&first) && !has("--dry-run") => {
            no(format!("{head} {first} changes installed programs"))
        }
        "winget" | "choco" | "scoop" | "brew" | "apt" | "apt-get" | "dnf" | "yum" | "pacman" | "snap"
            if ["install", "uninstall", "remove", "upgrade", "purge", "update"].contains(&first) =>
        {
            no(format!("{head} {first} changes installed programs"))
        }
        "reg" if ["add", "delete", "import", "copy", "restore", "load", "unload"].contains(&first) => {
            no(format!("reg {first} changes the registry"))
        }
        "docker" | "podman"
            if ["push", "rm", "rmi", "prune", "system", "volume", "network", "stop", "kill", "login"]
                .contains(&first) =>
        {
            no(format!("{head} {first} is not part of a job"))
        }
        "kubectl" | "terraform" | "helm" | "pulumi"
            if ["apply", "delete", "destroy", "install", "upgrade", "uninstall", "up", "rollout", "scale"]
                .contains(&first) =>
        {
            no(format!("{head} {first} deploys"))
        }
        _ => None,
    }
}

fn sends(args: &[String]) -> bool {
    args.iter().position(|a| a == "-method").and_then(|i| args.get(i + 1)).is_some_and(|m| m != "get" && m != "head")
}

fn node(head: &str, args: &[String], first: &str) -> Option<String> {
    let global = args.iter().any(|a| a == "-g" || a == "--global") || (head == "yarn" && first == "global");
    let words: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    let script = if ["run", "run-script"].contains(&first) { words.get(1).copied().unwrap_or("") } else { first };
    let ships = ["deploy", "publish", "release"].iter().any(|w| script.contains(w));
    let owner =
        ["publish", "unpublish", "deprecate", "owner", "login", "logout", "adduser", "token", "access", "version"]
            .contains(&first);
    if global {
        Some(deny(&format!("{head} with --global changes installed programs")))
    } else if ships || owner {
        Some(deny(&format!("{head} {script} publishes or changes the package")))
    } else {
        None
    }
}

fn curl(raw: &[String]) -> Option<String> {
    let data = ["--data", "--json", "--form", "--upload-file", "-F", "-T"];
    let posts = raw.iter().any(|a| {
        data.iter().any(|d| if d.starts_with("--") { a.starts_with(d) } else { a == d })
            || (a.starts_with("-d") && !a.starts_with("--"))
    });
    let method = raw.iter().enumerate().find_map(|(i, a)| match a.as_str() {
        "-X" | "--request" => raw.get(i + 1).cloned(),
        other => other.strip_prefix("-X").or_else(|| other.strip_prefix("--request=")).map(String::from),
    });
    let writes =
        method.is_some_and(|m| !m.is_empty() && !m.eq_ignore_ascii_case("get") && !m.eq_ignore_ascii_case("head"));
    (posts || writes).then(|| deny("curl sends data"))
}

fn git(args: &[String]) -> Option<String> {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        if ["-c", "--git-dir", "--work-tree", "--namespace"].contains(&a.as_str()) {
            i += 2;
        } else if a.starts_with('-') {
            i += 1;
        } else {
            break;
        }
    }
    let sub = args.get(i).map_or("", String::as_str);
    let more: Vec<&str> = args.iter().skip(i + 1).map(String::as_str).collect();
    let flag = |list: &[&str]| more.iter().any(|a| list.contains(a));
    let read = match sub {
        "" => true,
        "reflog" => !flag(&["expire", "delete"]),
        s if GIT_READ.contains(&s) => true,
        "branch" => {
            let writes = ["-d", "-D", "-m", "-M", "-c", "-C", "--delete", "--move", "--copy", "-u", "-f", "--force"];
            let bare = more.iter().any(|a| !a.starts_with('-'));
            !flag(&writes) && (!bare || flag(&["--contains", "--merged", "--no-merged", "--points-at", "-l", "--list"]))
        }
        "tag" => more.is_empty() || (flag(&["-l", "--list"]) && !flag(&["-d", "--delete", "-a", "-s", "-f", "-m"])),
        "stash" => more.first().is_some_and(|a| *a == "list" || *a == "show"),
        "remote" => more.first().is_none_or(|a| ["-v", "--verbose", "show", "get-url"].contains(a)),
        "worktree" => more.first() == Some(&"list"),
        "submodule" => more.first().is_some_and(|a| *a == "status" || *a == "summary"),
        "config" => {
            let reads = ["--get", "--get-all", "--get-regexp", "--list", "-l", "--show-origin", "--get-urlmatch"];
            flag(&reads) || (more.len() == 1 && !more[0].starts_with('-'))
        }
        _ => false,
    };
    (!read).then(|| deny(&format!("git {sub} changes the repo")))
}

fn gh(args: &[String]) -> Option<String> {
    let words: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with('-')).collect();
    let (a, b) = (words.first().copied().unwrap_or(""), words.get(1).copied().unwrap_or(""));
    let read = match a {
        "pr" => ["view", "list", "diff", "checks", "status"].contains(&b),
        "run" => ["view", "list", "watch"].contains(&b),
        "issue" => ["view", "list", "status"].contains(&b),
        "repo" => b == "view",
        "release" | "workflow" | "cache" | "label" => ["view", "list"].contains(&b),
        "search" | "status" | "help" | "version" => true,
        "auth" => b == "status",
        "api" => api_reads(args),
        _ => false,
    };
    (!read).then(|| deny(&format!("gh {a} {b} changes GitHub")))
}

fn api_reads(args: &[String]) -> bool {
    let mut method: Option<String> = None;
    let mut fields = false;
    for (i, a) in args.iter().enumerate() {
        if a == "-x" || a == "--method" {
            method = args.get(i + 1).cloned();
        } else if let Some(m) = a.strip_prefix("--method=").or_else(|| a.strip_prefix("-x")) {
            method = Some(m.to_string());
        }
        fields |= ["-f", "--field", "--raw-field", "--input"].contains(&a.as_str())
            || a.starts_with("--field=")
            || a.starts_with("--raw-field=");
    }
    method.map_or(!fields, |m| m == "get")
}
