mod about;
pub(crate) mod agents;
mod answers;
pub(crate) mod backup;
mod claude;
pub(crate) mod claude_env;
pub(crate) mod compact;
pub(crate) mod doubles;
mod extras;
pub(crate) mod firefox;
pub(crate) mod hooks;
pub(crate) mod legacy_lock;
mod merge;
mod migrate;
pub(crate) mod models;
pub(crate) mod offer;
pub(crate) mod place;
mod questions;
#[cfg(windows)]
mod reg;
#[cfg(windows)]
mod start_menu;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use self::answers::Answers;
use crate::client::ask;
use crate::daemon::{MARKER, SELFTEST_LOG};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The daemon ends its self-test after four minutes; more than this and it hangs in one single step.
const SELFTEST_LIMIT: Duration = Duration::from_secs(360);
const PURGE_DIRS: &[&str] = &["out", "extension", place::GECKO_EXTENSION, "bin", "routines"];
/// Setup for someone who double-clicked `Wisply-Setup.exe`: no self-test that moves the mouse, the window at the end.
const APP: &str = "--app";
const ANSWERS: &str = "--answers";
const ASK: &str = "wisply setup --questions (an AI asks them, setup does the rest)";
const TIDY: &str = "next, for the AI: tidy the CLAUDE.md. Run `wisply lean apply texts` (saves the originals), then \
rewrite only the user's CLAUDE.md: every rule and fact stays, in fewer words, sorted by topic, nothing new, the parts of \
Wisply and `## About me` untouched. Check with `wisply lean check`. Back: wisply lean undo texts";
const NO_BROWSER: &str = "browser none ";
const UNLINKED: &str = "browser none connected";
const OWN_BROWSER: &str = "browser wisply ";
const PURGE_FILES: &[&str] = &[
    "key",
    "log.jsonl",
    "config.json",
    "daemon.pid",
    "episodes.jsonl",
    "apps.json",
    "bench-real.json",
    firefox::XPI,
    SELFTEST_LOG,
    MARKER,
    "setup/answers.json",
    "setup/ask",
    "setup/offered",
];

/// `Wisply-Setup.exe` (also as `Wisply-Setup (1).exe`), opened without a command, is the setup itself.
pub fn double_clicked(exe: &Path, args: &[String]) -> bool {
    let name = exe.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    args.is_empty() && name.starts_with("wisply-setup")
}

/// The setup in its own console window, which stays open on a problem, so the reason can be read.
pub fn from_double_click(home: &Path) -> ExitCode {
    println!("Setting up Wisply. This takes a few minutes, the window opens when it is done.\n");
    let done = run(home, &["setup".to_string(), APP.to_string()]);
    let window = home.join("bin").join(place::exe_name("wisply-ui"));
    let problem = if done != ExitCode::SUCCESS {
        "Setup did not finish, the reason is above. Start it again, or see https://github.com/QDHShamiro/Wisply/issues"
    } else if !window.is_file() || !crate::spawn::detached(&window, &[], home, &home.join("ui.log")) {
        "Wisply is set up, but its window is missing. Start this setup again when you are online."
    } else {
        return done;
    };
    println!("\n{problem}\nPress Enter to close.");
    let _ = std::io::stdin().read_line(&mut String::new());
    ExitCode::from(1)
}

#[cfg(windows)]
fn start_menu(home: &Path) {
    let app = home.join("bin").join(place::exe_name("wisply-ui"));
    if !app.is_file() {
        return;
    }
    match start_menu::add(&app) {
        Ok(true) => println!("Wisply is in the Start menu now: press the Windows key and type Wisply"),
        Ok(false) => {}
        Err(e) => println!("could not add Wisply to the Start menu: {e}"),
    }
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let first = args.first().map(String::as_str).unwrap_or("");
    let flag = |f: &str| args.iter().any(|a| a == f);
    if let Some(at) = args.iter().position(|a| a == "--compact") {
        return compact_only(&args[at + 1..]);
    }
    if let Some(code) = firefox::command(args) {
        return code;
    }
    if let Some(at) = args.iter().position(|a| a == "--models") {
        return models_only(&args[at + 1..]);
    }
    if first == "setup" && flag("--undo") {
        return answer("--undo", undo(home));
    }
    if let Some(at) = args.iter().position(|a| a == "--off") {
        return answer("--off", doubles::command(home, &args[at + 1..]));
    }
    if let Some(at) = args.iter().position(|a| a == "--questions") {
        println!("{}", questions::command(home, &args[at + 1..]));
        return ExitCode::SUCCESS;
    }
    let (rest, answered) = match split_answers(args) {
        Ok(both) => both,
        Err(e) => {
            eprintln!("wisply setup {ANSWERS}: {e}");
            return ExitCode::from(2);
        }
    };
    let global = flag("--register") || wisply_proto::home_var().is_none();
    if first == "setup"
        && global
        && !flag("--manual")
        && let Some(code) = from_release(home, args)
    {
        return code;
    }
    let done = match first {
        "uninstall" => uninstall(home, flag("--purge"), global),
        "install" => install(home, args.get(1).map(String::as_str).unwrap_or(""), global),
        _ => setup(
            home,
            Wants {
                manual: flag("--manual"),
                app: flag(APP),
                search: !flag("--no-search"),
                phone: !flag("--no-phone"),
                answers: answered,
            },
            global,
            rest.iter().skip(1).find(|a| !a.starts_with("--")).map(String::as_str),
        ),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wisply {first}: {e}");
            ExitCode::from(1)
        }
    }
}

/// Takes the `id=value` words after `--answers` out of the line; they end at the next flag.
fn split_answers(args: &[String]) -> Result<(Vec<String>, Option<Answers>), String> {
    let Some(at) = args.iter().position(|a| a == ANSWERS) else { return Ok((args.to_vec(), None)) };
    let after = &args[at + 1..];
    let end = after.iter().position(|a| a.starts_with("--")).unwrap_or(after.len());
    Ok(([&args[..at], &after[end..]].concat(), Some(Answers::read(&after[..end])?)))
}

/// One downloaded program is Wisply without its small client, window and background browser. The release archive has
/// them all, so setup goes on from there. None: this is no single download, or the archive cannot be had.
fn from_release(home: &Path, args: &[String]) -> Option<ExitCode> {
    let me = std::env::current_exe().ok()?;
    if me.with_file_name(place::exe_name(place::FULL)).is_file() || me.starts_with(home) {
        return None;
    }
    println!("fetching the rest of Wisply (small client, window, background browser) ...");
    let root = match crate::update::fetch(home) {
        Ok(root) => root,
        Err(why) => {
            println!("could not fetch it ({why}), going on with this one program; `wisply update` brings it later");
            return None;
        }
    };
    let ran = Command::new(root.join(place::exe_name(place::MAIN))).args(args).status();
    let _ = fs::remove_dir_all(root.parent().unwrap_or(&root));
    match ran {
        Ok(status) => {
            println!("{} is no longer needed, you can delete it", me.display());
            Some(if status.success() { ExitCode::SUCCESS } else { ExitCode::from(1) })
        }
        Err(e) => {
            println!("the fetched setup did not start ({e}), going on with this one program");
            None
        }
    }
}

fn answer(what: &str, done: Result<String, String>) -> ExitCode {
    match done {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("wisply setup {what}: {e}");
            ExitCode::from(1)
        }
    }
}

fn undo(home: &Path) -> Result<String, String> {
    let Some(done) = backup::undo(home)? else { return Ok("nothing to undo, there is no setup backup".to_string()) };
    let mut lines = done.lines.clone();
    lines.extend(extras::undo(home, &done.did));
    done.finish();
    if lines.is_empty() {
        lines.push("everything was back already".to_string());
    }
    if done.left > 0 {
        lines.push(format!("{} earlier setup(s) can be undone too: run it again", done.left));
    }
    Ok(lines.join("\n"))
}

fn compact_only(rest: &[String]) -> ExitCode {
    let size: Vec<String> = rest.iter().take(1).cloned().collect();
    answer("--compact", compact::command(&claude_env::settings_file(), &size))
}

fn models_only(rest: &[String]) -> ExitCode {
    if rest.first().is_some_and(|a| a == "hook") {
        return legacy_lock::hook();
    }
    answer("--models", models::command(&claude_env::settings_file(), rest))
}

fn refresh(home: &Path, global: bool) -> Result<(Option<String>, std::path::PathBuf, bool), String> {
    let text = |e: std::io::Error| e.to_string();
    fs::create_dir_all(home.join("out")).map_err(text)?;
    fs::write(home.join(MARKER), "").map_err(text)?;
    place::blocklist(home).map_err(text)?;
    let root = place::source_root();
    let ext_id = place::copy_extension(home, root.as_deref()).map_err(text)?;
    let (exe, daemon_new) = place::copy_exes(home).map_err(text)?;
    place::write_host(home, &exe, ext_id.as_deref()).map_err(text)?;
    if global {
        agents::refresh_skills(root.as_deref());
    }
    Ok((ext_id, exe, daemon_new))
}

fn installed(home: &Path, exe: &Path, argv: &[&str]) -> Result<String, String> {
    let out = Command::new(exe)
        .args(argv)
        .env("WISPLY_HOME", home)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot start {} ({e})", exe.display()))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

#[cfg(windows)]
pub use reg::{browser_path, run_entry};

pub fn refresh_extension(home: &Path) -> std::io::Result<Option<String>> {
    place::copy_extension(home, place::source_root().as_deref())
}

/// What `wisply status` says about browsers: one line per connected one, else one line that says why there is none.
struct Browsers(Vec<String>);

impl Browsers {
    fn now(home: &Path, exe: &Path) -> Browsers {
        let out = installed(home, exe, &["status"]).unwrap_or_default();
        Browsers(out.lines().filter(|l| l.starts_with("browser ")).map(String::from).collect())
    }

    fn connected(&self) -> impl Iterator<Item = &String> {
        self.0.iter().filter(|l| !l.starts_with(NO_BROWSER))
    }

    /// The user's own browser with its logins, not only the one Wisply brings along.
    fn users(&self) -> bool {
        self.connected().any(|l| !l.starts_with(OWN_BROWSER))
    }

    fn opens_pages(&self) -> bool {
        self.0.iter().any(|l| !l.starts_with(UNLINKED))
    }

    fn why_none(&self) -> &str {
        self.0
            .first()
            .map_or("`wisply status` gave no answer -> wisply doctor", |l| l.trim_start_matches(UNLINKED).trim_start())
    }
}

/// The files setup may change outside its own folder, and what lean remembers about them; they are copied before a
/// change (`setup --undo`).
fn watched(home: &Path, apps: &[&str]) -> Vec<PathBuf> {
    let mut files = vec![claude_env::settings_file(), claude::memory_file(), claude::agents_file()];
    files.push(crate::daemon::lean::state_file(home));
    files.extend(crate::update::plugin_files());
    files.extend(apps.iter().flat_map(|name| agents::files(name)));
    files
}

fn claude_plugin(home: &Path) {
    match crate::update::add_plugin(home) {
        Some(Ok(key)) => println!("added the plugin {key} to Claude Code: restart Claude Code once to load it"),
        Some(Err(why)) => println!(
            "warn the Claude Code plugin is missing ({why}) -> try: claude plugin marketplace add {}, then claude plugin install wisply@wisply",
            crate::update::REPO
        ),
        None => {}
    }
}

fn claude_code(settings: &Path, home: &Path) {
    if !settings.parent().is_some_and(Path::is_dir) {
        return;
    }
    match claude::allow(settings) {
        Ok(added) if !added.is_empty() => {
            println!("allowed {} in {} (Claude Code runs Wisply without asking)", added.join(", "), settings.display())
        }
        Ok(_) => {}
        Err(e) => println!("{e}"),
    }
    let codex = claude::agents_file();
    let mine = (claude::memory_file(), claude::start_says_it(settings, home));
    for (md, short) in std::iter::once(mine).chain(codex.is_file().then_some((codex, false))) {
        match claude::add_block(&md, short) {
            Ok(true) => {
                println!("wrote the Wisply rules to {} (browser and desktop work goes to Wisply)", md.display())
            }
            Ok(false) => {}
            Err(e) => println!("{e}"),
        }
    }
}

fn ai_apps(apps: &[&'static str], exe: &Path) {
    if apps.is_empty() {
        return;
    }
    let root = place::source_root();
    let mut added = Vec::new();
    for name in apps {
        let before = backup::Snapshot::take(agents::files(name));
        match agents::install(name, exe, root.as_deref()) {
            Ok(()) if !before.changed().is_empty() => added.push(*name),
            Ok(()) => {}
            Err(e) => println!("could not add Wisply to {name}: {e}"),
        }
    }
    let done = if added.is_empty() {
        "Wisply already in all of them".to_string()
    } else {
        format!("added Wisply to {} (restart them to load it)", added.join(", "))
    };
    println!("AI apps found: {} | {done}", apps.join(", "));
}

/// Lines of doctor output worth showing in setup: what it changed and what is still wrong.
fn worth(out: &str) -> Vec<&str> {
    out.lines()
        .filter(|l| ["fixed", "FAIL", "warn"].iter().any(|p| l.starts_with(p)) || l.contains("repaired "))
        .collect()
}

fn repair(home: &Path, exe: &Path) {
    println!("checking tools and AI files (doctor --fix, doctor ai --fix) ...");
    for argv in [&["doctor", "--fix"][..], &["doctor", "ai", "--fix"]] {
        match installed(home, exe, argv) {
            Ok(out) => {
                let lines = worth(&out);
                if !lines.is_empty() {
                    println!("{}", lines.join("\n"));
                }
            }
            Err(e) => println!("{} failed: {e}", argv.join(" ")),
        }
    }
    println!("checking the whole setup (doctor score --fix) ...");
    match installed(home, exe, &["doctor", "score", "--fix"]) {
        Ok(out) => println!("{}", out.trim_end()),
        Err(e) => println!("doctor score failed: {e}"),
    }
}

fn selftest(home: &Path, exe: &Path) {
    println!("self-test (about a minute; it opens its own test page and window and moves the mouse) ...");
    let mut cmd = Command::new(exe);
    cmd.arg("selftest").env("WISPLY_HOME", home);
    if let Some(done) = crate::statusline::proc::capture(&mut cmd, SELFTEST_LIMIT) {
        let failed: Vec<&str> = done.out.lines().filter(|l| l.starts_with("FAIL")).collect();
        if !failed.is_empty() {
            println!("{}", failed.join("\n"));
        }
        println!("self-test: {}", done.out.lines().last().unwrap_or("no result"));
        return;
    }
    let rows = fs::read_to_string(home.join(SELFTEST_LOG)).unwrap_or_default();
    println!("self-test: no end, given up after: {}", rows.lines().last().unwrap_or("the start"));
    let _ = installed(home, exe, &["stop"]);
}

/// What the user left on; `--manual` only copies and registers.
struct Wants {
    manual: bool,
    app: bool,
    search: bool,
    phone: bool,
    /// What the user said to the questions of `--questions`.
    answers: Option<Answers>,
}

fn setup(home: &Path, wants: Wants, global: bool, browser: Option<&str>) -> Result<(), String> {
    let manual = wants.manual;
    let full = global && !manual;
    let apps = if full { agents::found() } else { Vec::new() };
    let mut files = if full { watched(home, &apps) } else { Vec::new() };
    let given = wants.answers.unwrap_or_default();
    if !given.is_empty() {
        files.extend(answers::files(home));
    }
    let mut snap = backup::Snapshot::take(files);
    let mut extras = extras::Extras::default();
    let said = given.over(&Answers::kept(home));
    let old = wisply_proto::old_home();
    let known = home.join(MARKER).is_file();
    let moved = migrate::from_old(home, &old).map_err(|e| format!("could not copy {}: {e}", old.display()))?;
    let (ext_id, exe, daemon_new) = refresh(home, global)?;
    let browsers = crate::daemon::installed_browsers();
    println!("wisply {VERSION} set up in {}", home.display());
    if global && legacy_lock::clean(&claude_env::settings_file()).unwrap_or(false) {
        println!("the Sonnet lock is gone: /model and /effort are free again");
    }
    if let Some(line) = &moved {
        println!("{line}");
    }
    if migrate::forward_old(home, &old, &exe).unwrap_or(false) || (moved.is_some() && old.join("bin").is_dir()) {
        println!("{} now runs Wisply, so older hooks and sessions keep working", old.join("bin").display());
    }
    if migrate::link_extension(home, &old).unwrap_or(false) {
        println!(
            "{} now points to {}: a browser that loaded the old folder gets the new extension",
            old.join("extension").display(),
            home.join("extension").display()
        );
    }
    if daemon_new && installed(home, &exe, &["stop"]).is_ok_and(|out| out.contains("stopped")) {
        println!("stopped the daemon that ran the old build, the next command starts the new one");
    }
    if global {
        println!("native host registered for: {}", place::register(home, &browsers).join(", "));
        #[cfg(windows)]
        if let Err(e) = reg::register_messages(home) {
            println!("messages come without the name of Wisply: {e}");
        }
        match place::add_to_path(&exe) {
            Ok(Some(at)) => {
                println!("added {} to your PATH (new terminals and other AIs find `wisply`)", at.display())
            }
            Ok(None) => {}
            Err(e) => println!("could not add {} to PATH: {e}", exe.display()),
        }
        #[cfg(windows)]
        start_menu(home);
        let file = claude_env::settings_file();
        match claude_env::point(&file, &exe) {
            Ok(true) => println!(
                "wrote Wisply's env values to {}: new Claude sessions start the MCP server from this drive",
                file.display()
            ),
            Ok(false) => {}
            Err(e) => println!("{e}"),
        }
        if full {
            claude_plugin(home);
        }
        if hooks::direct(&exe) {
            println!("the Wisply hooks of Claude Code start without a shell from the next session on");
        }
        let _ = installed(home, &exe, &["status"]);
        if let Some(line) = crate::daemon::parting::clean(home) {
            println!("{line}");
        }
        if !given.has("statusline")
            && let Some(line) = crate::statusline::install::auto(home, &file, &exe)
        {
            println!("{line}");
        }
        if full {
            claude_code(&file, home);
            ai_apps(&apps, &exe);
            match said.one("saving") {
                Some("off") => {}
                how => extras.save(home, how == Some("all")),
            }
        }
    } else {
        println!("browser link and PATH left alone (WISPLY_HOME is set; --register writes them for this folder)");
    }
    if full && given.is_empty() && !known && moved.is_none() {
        offer::plan(home);
    }
    if !given.is_empty() {
        offer::settle(home);
        println!("as you answered:");
        answers::apply(home, &exe, &given).iter().for_each(|line| println!("  {line}"));
    }
    println!("browsers found: {}", if browsers.is_empty() { "none".into() } else { browsers.join(", ") });
    if let Some(line) = browser.and_then(|name| missing(name, &browsers)) {
        println!("{line}");
    }
    if !cfg!(windows)
        && let Ok(access) = installed(home, &exe, &["access-prompt"])
    {
        println!("{access}");
    }
    match snap.keep(home, &[]) {
        Ok(Some((dir, n))) => {
            println!("copied the {n} changed files to {} first ({} puts them back)", dir.display(), backup::UNDO)
        }
        Ok(None) => {}
        Err(e) => println!("{e}"),
    }
    if full {
        repair(home, &exe);
    }
    let mut now = Browsers::now(home, &exe);
    let firefox = browser.is_some_and(crate::browsers::is_gecko);
    let chromium = browsers.iter().any(|b| !crate::browsers::is_gecko(b));
    if cfg!(windows) && !now.users() && !manual && global && !firefox && chromium {
        println!("loading the extension by itself (takes ~10 s) ...");
        let mut argv = vec!["autoload"];
        argv.extend(browser);
        match installed(home, &exe, &argv) {
            Ok(out) => println!("{out}"),
            Err(e) => println!("automatic load failed: {e}"),
        }
        now = Browsers::now(home, &exe);
    }
    for line in now.connected() {
        println!("{line}");
    }
    if full {
        if !wants.app {
            selftest(home, &exe);
        }
        println!("new terminals and AI sessions find `wisply`, this one calls {}", exe.display());
        now = Browsers::now(home, &exe);
        if wants.search && !said.is("search", "off") {
            extras.search(home);
        }
        if given.is("phone", "off") {
            extras.no_phone(home);
        } else if wants.phone && !said.is("phone", "off") {
            extras.phone(home);
        }
        if !said.has("doubles") {
            extras.doubles();
        }
        if let Err(e) = snap.keep(home, &extras.did) {
            println!("{e}");
        }
        extras.show();
    }
    if given.is("tidy", "yes") {
        println!("{TIDY}");
    } else if full && given.is_empty() && !wants.app && !home.join("setup").join("answers.json").is_file() {
        println!("not asked yet how the user likes to work: {ASK}");
    }
    let (ready, dark) = (now.opens_pages(), crate::daemon::no_screen());
    if ready {
        let what = match (now.users(), dark) {
            (_, true) => " (in a browser without a window)",
            (true, false) => "",
            (false, false) => " (in Wisply's own browser)",
        };
        println!("ready: try `wisply open https://example.com`{what}");
    } else if dark {
        println!("for web pages: {}", now.why_none());
    }
    let fox = browser.map(str::to_lowercase).filter(|n| crate::browsers::is_gecko(n) && browsers.contains(&n.as_str()));
    if let Some(name) = fox
        && full
        && !dark
        && firefox::offer(home, &name)
    {
        return Ok(());
    }
    if dark || now.users() {
        return Ok(());
    }
    let wanted = browser.map(str::to_lowercase).filter(|name| browsers.contains(&name.as_str()));
    let mut steps = manual_steps(wanted.as_deref(), &browsers, &home.join("extension").display().to_string());
    if ready {
        steps[0] = steps[0].replacen("one manual step left", "optional, for your own browser with its logins", 1);
    }
    println!("{}", steps.join("\n"));
    println!("{}", id_line(ext_id.as_deref()));
    Ok(())
}

fn manual_steps(wanted: Option<&str>, found: &[&str], folder: &str) -> Vec<String> {
    let page = |name: &str| crate::browsers::page(name).trim_end_matches('/').to_string();
    let gecko = |name: &&str| crate::browsers::is_gecko(name);
    let fox = std::path::Path::new(folder).with_file_name(place::GECKO_EXTENSION).join("manifest.json");
    let fox_steps = |name: &str| {
        vec![
            format!("  1. open {} in {name}", page(name)),
            "  2. Load Temporary Add-on".to_string(),
            format!("  3. pick {} (Firefox drops it when it closes: then do this again)", fox.display()),
        ]
    };
    if let Some(name) = wanted.filter(gecko) {
        let mut out = vec![format!("one manual step left in {name}:")];
        out.extend(fox_steps(name));
        return out;
    }
    let firefox = found.iter().copied().find(gecko).filter(|_| wanted.is_none());
    let found: Vec<&str> = found.iter().copied().filter(|n| !gecko(n)).collect();
    let mut steps = chromium_steps(wanted, &found, folder, &page);
    if let Some(name) = firefox {
        steps.push(format!("in {name}:"));
        steps.extend(fox_steps(name));
    }
    steps
}

fn chromium_steps(wanted: Option<&str>, found: &[&str], folder: &str, page: &dyn Fn(&str) -> String) -> Vec<String> {
    let (head, open) = match wanted {
        Some(name) => (format!("one manual step left in {name}:"), format!("open {} in {name}", page(name))),
        None if found.is_empty() => (
            "one manual step left, once per browser:".into(),
            "open chrome://extensions (every Chromium browser has this page, e.g. opera://extensions)".into(),
        ),
        None => {
            let pages: Vec<String> = found.iter().map(|name| format!("{} in {name}", page(name))).collect();
            ("one manual step left, once per browser:".into(), format!("open {}", pages.join(" or ")))
        }
    };
    vec![
        head,
        format!("  1. {open}"),
        "  2. switch on Developer mode".into(),
        format!("  3. Load unpacked -> {folder}"),
    ]
}

fn id_line(ext_id: Option<&str>) -> String {
    match ext_id {
        Some(id) => format!("extension id {id} | then run: wisply status"),
        None => "extension id not fixed (the manifest has no key): the browser shows it on the extensions page after \
                 loading | then run: wisply status"
            .into(),
    }
}

fn missing(name: &str, found: &[&str]) -> Option<String> {
    let name = name.to_lowercase();
    if found.contains(&name.as_str()) {
        return None;
    }
    let page = crate::browsers::page(&name);
    Some(if name == "safari" {
        if cfg!(target_os = "macos") {
            format!("safari needs no extension: wisply browser use safari ({})", crate::browsers::SAFARI_ONCE)
        } else {
            "safari runs on a Mac only".into()
        }
    } else if crate::browsers::get(&name).is_some() {
        format!("{name} was not found on this computer: install it, or if it is there, load the extension at {page}")
    } else {
        format!("{name} is not a browser Wisply starts by itself: load the extension at {page} and it works too")
    })
}

fn install(home: &Path, name: &str, global: bool) -> Result<(), String> {
    if !agents::NAMES.contains(&name) {
        let what = if name.is_empty() { "install needs the AI app".into() } else { format!("unknown AI app '{name}'") };
        return Err(format!("{what} -> try: wisply install <{}>", agents::NAMES.join("|")));
    }
    if !global {
        return Err(format!(
            "{name} keeps one Wisply for every folder; WISPLY_HOME is set, add --register to point it here"
        ));
    }
    let (_, exe, _) = refresh(home, global)?;
    agents::install(name, &exe, place::source_root().as_deref()).map_err(|e| e.to_string())?;
    println!("wisply MCP server added to {name}, restart it to load the tool");
    Ok(())
}

fn uninstall(home: &Path, purge: bool, global: bool) -> Result<(), String> {
    if home.join("key").is_file() {
        let _ = ask(home, &["stop"]);
    }
    let _ = crate::headless::stop(home);
    if global {
        place::unregister();
        if let Some(line) = crate::update::drop_plugin(home) {
            println!("{line}");
        }
        if hooks::restore() {
            println!("the Wisply hooks of Claude Code are back to the shipped file");
        }
        let file = claude_env::settings_file();
        match claude_env::unpoint(&file) {
            Ok(true) => println!("removed WISPLY_BIN from {}", file.display()),
            Ok(false) => {}
            Err(e) => println!("{e}"),
        }
        if let Some(line) = crate::daemon::parting::clean(home) {
            println!("{line}");
        }
        #[cfg(windows)]
        let _ = reg::run_entry("Wisply Remote Control", None);
        #[cfg(windows)]
        if start_menu::remove() {
            println!("removed Wisply from the Start menu");
        }
        match claude::disallow(&file) {
            Ok(true) => println!("removed the Wisply allow rules from {}", file.display()),
            Ok(false) => {}
            Err(e) => println!("{e}"),
        }
        for md in [claude::memory_file(), claude::agents_file()] {
            match claude::remove_block(&md) {
                Ok(true) => println!("removed the Wisply rules from {}", md.display()),
                Ok(false) => {}
                Err(e) => println!("{e}"),
            }
            if let Err(e) = about::release(&md) {
                println!("{e}");
            }
        }
        match crate::statusline::install::turn_off(&file, home) {
            Ok(crate::statusline::install::Off::Removed | crate::statusline::install::Off::Restored) => {
                println!("removed the Wisply status line from {}", file.display())
            }
            Ok(_) => {}
            Err(e) => println!("{e}"),
        }
    }
    if !purge {
        println!(
            "removed the browser link, stopped the daemon (data kept in {}, add --purge to remove)",
            home.display()
        );
        return Ok(());
    }
    for dir in PURGE_DIRS {
        let _ = fs::remove_dir_all(home.join(dir));
    }
    let hosts = [place::host_json(home), place::gecko_host_json(home)];
    for file in PURGE_FILES.iter().map(|f| home.join(f)).chain(hosts) {
        let _ = fs::remove_file(file);
    }
    println!("removed the browser link and the Wisply files in {} (memory and notes stay)", home.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Browsers, double_clicked, id_line, manual_steps, missing};

    #[test]
    fn only_a_browser_of_the_user_makes_the_manual_steps_needless() {
        let of = |lines: &[&str]| Browsers(lines.iter().map(|l| (*l).to_string()).collect());
        let state = |b: &Browsers| (b.users(), b.opens_pages());
        assert_eq!(
            state(&of(&["browser edge 150 | ext 5.8.0 | in use", "browser wisply 150 | ext 5.8.0"])),
            (true, true)
        );
        assert_eq!(state(&of(&["browser wisply 150 | ext 5.8.0 | in use"])), (false, true));
        assert_eq!(state(&of(&["browser none open (Wisply's own starts by itself when it is needed)"])), (false, true));
        let none = of(&["browser none connected (no screen here, so no window can open) -> wisply headless install"]);
        assert_eq!(state(&none), (false, false));
        assert_eq!(none.why_none(), "(no screen here, so no window can open) -> wisply headless install");
        assert_eq!(state(&of(&[])), (false, false));
    }

    #[test]
    fn the_manual_step_names_the_browser_that_was_asked_for() {
        let found = ["brave", "opera-gx"];
        let one = manual_steps(Some("opera-gx"), &found, "C:/x/extension");
        assert_eq!(one[0], "one manual step left in opera-gx:");
        assert_eq!(one[1], "  1. open opera://extensions in opera-gx");
        assert_eq!(one[3], "  3. Load unpacked -> C:/x/extension");
        let all = manual_steps(None, &found, "C:/x/extension");
        assert_eq!(all[1], "  1. open brave://extensions in brave or opera://extensions in opera-gx");
        assert!(manual_steps(None, &[], "x")[1].contains("chrome://extensions (every Chromium browser"));
        let fox = manual_steps(Some("firefox"), &["brave", "firefox"], "C:/x/extension");
        assert_eq!(fox[1], "  1. open about:debugging#/runtime/this-firefox in firefox");
        assert!(fox[3].contains("extension-firefox") && fox[3].contains("manifest.json"), "{}", fox[3]);
        let both = manual_steps(None, &["brave", "firefox"], "C:/x/extension");
        assert_eq!(both[1], "  1. open brave://extensions in brave");
        assert_eq!(both[4], "in firefox:");
    }

    #[test]
    fn only_the_setup_file_without_a_command_is_a_double_click() {
        let click = |name: &str, args: &[&str]| {
            double_clicked(std::path::Path::new(name), &args.iter().map(|a| (*a).to_string()).collect::<Vec<_>>())
        };
        assert!(click("Wisply-Setup.exe", &[]) && click("wisply-setup (1).exe", &[]));
        assert!(!click("Wisply-Setup.exe", &["status"]) && !click("wisply.exe", &[]) && !click("wisply-full.exe", &[]));
    }

    #[test]
    fn a_missing_extension_id_is_explained() {
        assert_eq!(id_line(Some("abc")), "extension id abc | then run: wisply status");
        assert!(id_line(None).starts_with("extension id not fixed (the manifest has no key)"));
    }

    #[test]
    fn a_named_browser_that_is_not_there_gets_a_line() {
        let found = ["brave", "edge"];
        assert_eq!(missing("brave", &found), None);
        assert_eq!(missing("Edge", &found), None);
        assert!(missing("opera-gx", &found).unwrap().contains("opera://extensions/"));
        let safari = if cfg!(target_os = "macos") { "wisply browser use safari" } else { "on a Mac only" };
        assert!(missing("safari", &found).unwrap().contains(safari));
        assert!(missing("firefox", &found).unwrap().contains("about:debugging"));
        assert!(missing("thorium", &found).unwrap().contains("chrome://extensions/"));
    }
}
