//! The AI programs whose sessions Wisply runs: which there are, where they lie and if they can work.

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wisply_core::{Call, Fail};

use super::board::safe_id;
use super::book::label;
use super::setup;
use crate::codemode::shell::kill_tree;
use crate::daemon::claude::{alone, claude_exe, clean};

const CLAUDE: &str = "claude";
/// Id, name, start, check, sign in, install, update, and where to get it when there is no line to install it.
///
/// `agent` is no name to look for: more than one vendor uses it. `kiro-cli chat --list-models` is no check: signed
/// out it opens a browser.
const TABLE: &[[&str; 8]] = &[
    [
        CLAUDE,
        "Claude",
        "claude",
        "auth status",
        "claude auth login",
        "npm i -g @anthropic-ai/claude-code",
        "claude update",
        "",
    ],
    [
        "codex",
        "Codex",
        "codex app-server -c thread_unload_delay_secs=0",
        "login status",
        "codex login",
        "npm i -g @openai/codex",
        "codex update",
        "",
    ],
    [
        "kiro",
        "Kiro",
        "kiro-cli acp --agent-engine=v3 --auth-method=cli",
        "whoami",
        "kiro-cli login",
        "",
        "kiro-cli update",
        "kiro.dev/cli",
    ],
    [
        "gemini",
        "Gemini CLI",
        "gemini --acp",
        "",
        "gemini",
        "npm i -g @google/gemini-cli",
        "npm i -g @google/gemini-cli",
        "",
    ],
    ["antigravity", "Antigravity", "agy acp", "login --status", "agy login", "", "", "antigravity.google"],
    ["cursor", "Cursor", "cursor-agent acp", "status", "cursor-agent login", "", "", "cursor.com/cli"],
    [
        "copilot",
        "GitHub Copilot",
        "copilot --acp",
        "",
        "copilot login",
        "npm i -g @github/copilot",
        "npm i -g @github/copilot",
        "",
    ],
    ["opencode", "OpenCode", "opencode acp", "", "opencode auth login", "", "", "opencode.ai"],
    [
        "qwen",
        "Qwen Code",
        "qwen --acp",
        "",
        "qwen",
        "npm i -g @qwen-code/qwen-code",
        "npm i -g @qwen-code/qwen-code",
        "",
    ],
];
const KIRO_ENV: (&str, &str) = ("KIRO_NO_AUTO_UPDATE", "1");
const CHECK_WAIT: Duration = Duration::from_secs(10);
const CHECK_LOOK: Duration = Duration::from_millis(25);
const CHECK_AGE: Duration = Duration::from_secs(60);
const WORD_MAX: usize = 100;
const ADD_LINE: &str = "wisply agents ai add <id> --name=\"My AI\" --exe=myai --args=\"acp\"";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaks {
    Claude,
    Codex,
    Acp,
}

#[derive(Clone, Debug)]
pub struct Ai {
    pub id: String,
    pub name: String,
    pub exe: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub speaks: Speaks,
    /// Tells by its exit code if someone is signed in.
    pub check: Vec<String>,
    pub login: String,
    pub install: String,
    pub update: String,
    /// Where to get it by hand.
    pub site: String,
    /// Added by the user.
    pub own: bool,
}

/// What a new session with this AI starts with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub model: String,
    pub effort: String,
    pub mode: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Own {
    id: String,
    name: String,
    exe: String,
    args: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    default: String,
    set: BTreeMap<String, Set>,
    own: Vec<Own>,
}

#[derive(Default)]
struct Seen {
    /// When the check began that gave this word.
    at: Option<Instant>,
    word: &'static str,
    asking: bool,
}

static WRITES: Mutex<()> = Mutex::new(());
static SEEN: LazyLock<Mutex<HashMap<String, Seen>>> = LazyLock::new(Mutex::default);

fn file() -> PathBuf {
    wisply_proto::home().join("agents").join("ais.json")
}

/// A broken file is set aside, and the defaults count.
fn load() -> Result<Settings, Fail> {
    let file = file();
    let raw = match fs::read(&file) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Settings::default()),
        read => read.map_err(|e| Fail::new(format!("ais.json cannot be read ({e})")))?,
    };
    Ok(serde_json::from_slice(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw)).unwrap_or_else(|_| {
        let _ = fs::rename(&file, file.with_extension("json.bad"));
        Settings::default()
    }))
}

fn change(edit: impl FnOnce(&mut Settings)) -> Result<(), Fail> {
    let _one = WRITES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut settings = load()?;
    edit(&mut settings);
    let text = serde_json::to_string_pretty(&settings).unwrap_or_default();
    wisply_core::save(file(), text).map_err(|e| Fail::new(format!("ais.json cannot be written ({e})")))
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

fn listed(row: &[&str; 8]) -> Ai {
    let [id, name, start, check, login, install, update, site] = row.map(String::from);
    let mut args = words(&start);
    let speaks = match id.as_str() {
        CLAUDE => Speaks::Claude,
        "codex" => Speaks::Codex,
        _ => Speaks::Acp,
    };
    let env = if id == "kiro" { vec![(KIRO_ENV.0.into(), KIRO_ENV.1.into())] } else { Vec::new() };
    let (exe, check) = (args.remove(0), words(&check));
    Ai { id, name, exe, args, env, speaks, check, login, install, update, site, own: false }
}

fn added(own: &Own) -> Ai {
    let own = own.clone();
    let none = String::new;
    Ai {
        name: if own.name.is_empty() { own.id.clone() } else { own.name },
        id: own.id,
        exe: own.exe,
        args: own.args,
        env: Vec::new(),
        speaks: Speaks::Acp,
        check: Vec::new(),
        login: none(),
        install: none(),
        update: none(),
        site: none(),
        own: true,
    }
}

fn in_table(id: &str) -> bool {
    TABLE.iter().any(|row| row[0] == id)
}

fn all_with(settings: &Settings) -> Vec<Ai> {
    let fits = |o: &&Own| safe_id(&o.id) && !o.exe.is_empty() && !in_table(&o.id);
    TABLE.iter().map(listed).chain(settings.own.iter().filter(fits).map(added)).collect()
}

pub fn all() -> Vec<Ai> {
    all_with(&load().unwrap_or_default())
}

/// How a session writes down whose it is: Claude is the one without a word.
pub fn id(ai: &str) -> &str {
    if ai.is_empty() { CLAUDE } else { ai }
}

pub fn get(ai: &str) -> Result<Ai, Fail> {
    let id = id(ai);
    let found = all().into_iter().find(|a| a.id == id);
    found.ok_or_else(|| Fail::hint(format!("no AI '{id}'"), "wisply agents ai"))
}

pub fn name(ai: &str) -> String {
    let id = id(ai);
    match TABLE.iter().find(|row| row[0] == id) {
        Some(row) => row[1].to_string(),
        None => get(id).map_or_else(|_| id.to_string(), |a| a.name),
    }
}

/// The AI for new sessions.
pub fn chosen() -> String {
    chosen_of(&load().unwrap_or_default())
}

fn chosen_of(settings: &Settings) -> String {
    let there = all_with(settings).into_iter().find(|a| a.id == settings.default);
    there.map_or_else(|| CLAUDE.to_string(), |a| a.id)
}

pub fn set_of(ai: &str) -> Set {
    load().unwrap_or_default().set.remove(id(ai)).unwrap_or_default()
}

/// The PATH as it stands in the registry now: the own one is as old as this process.
#[cfg(windows)]
fn written_path() -> Vec<PathBuf> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::{HSTRING, w};

    let read = |hive, key: &str| {
        let mut text = vec![0u16; 1 << 16];
        let mut bytes = u32::try_from(text.len() * 2).ok()?;
        let into = Some(text.as_mut_ptr().cast());
        let got = unsafe {
            RegGetValueW(hive, &HSTRING::from(key), w!("Path"), RRF_RT_REG_SZ, None, into, Some(&raw mut bytes))
        };
        got.is_ok().then(|| {
            let len = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            String::from_utf16_lossy(&text[..len])
        })
    };
    let machine = read(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
    let user = read(HKEY_CURRENT_USER, "Environment");
    [machine, user].into_iter().flatten().flat_map(|p| env::split_paths(&p).collect::<Vec<_>>()).collect()
}

#[cfg(not(windows))]
fn written_path() -> Vec<PathBuf> {
    Vec::new()
}

/// Where programs lie, also the ones installed since Wisply started.
fn dirs() -> Vec<PathBuf> {
    let mut dirs = written_path();
    dirs.extend(env::var_os("PATH").iter().flat_map(env::split_paths));
    dirs.extend(env::var_os("APPDATA").map(|d| Path::new(&d).join("npm")));
    dirs.extend(env::home_dir().map(|d| d.join(".local").join("bin")));
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| d.is_absolute() && seen.insert(d.clone()));
    dirs
}

/// The same as a PATH for a program, which may need others from there.
pub fn path() -> OsString {
    env::join_paths(dirs()).unwrap_or_else(|_| env::var_os("PATH").unwrap_or_default())
}

fn locate(exe: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let own = Path::new(exe);
    if own.is_absolute() {
        return own.is_file().then(|| own.to_path_buf());
    }
    let names = if cfg!(windows) && own.extension().is_none() {
        ["exe", "cmd", "bat"].map(|e| format!("{exe}.{e}")).to_vec()
    } else {
        vec![exe.to_string()]
    };
    names.iter().find_map(|name| dirs.iter().map(|d| d.join(name)).find(|p| p.is_file()))
}

fn find_in(ai: &Ai, dirs: &[PathBuf]) -> Option<PathBuf> {
    // The one its sessions start with.
    let claude = || Some(claude_exe()).filter(|p| p.is_file());
    if ai.speaks == Speaks::Claude { claude() } else { locate(&ai.exe, dirs) }
}

pub fn find(ai: &Ai) -> Option<PathBuf> {
    find_in(ai, &dirs())
}

/// The program with its environment, without a window and not stopped together with the daemon.
pub fn command(ai: &Ai, args: &[String]) -> Result<Command, Fail> {
    let exe = find(ai).ok_or_else(|| Fail::new(format!("{} is not installed.", ai.name)))?;
    let mut cmd = Command::new(exe);
    clean(&mut cmd).args(args).envs(ai.env.clone()).env("PATH", path());
    alone(&mut cmd);
    Ok(cmd)
}

/// What the built-in terminal runs for `login`, `install` or `update`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn line(ai: &Ai, what: &str) -> Result<String, Fail> {
    let line = match what {
        "login" => &ai.login,
        "install" => &ai.install,
        "update" => &ai.update,
        _ => "",
    };
    let (exe, args) = line.split_once(' ').unwrap_or((line, ""));
    if exe.is_empty() {
        return Err(Fail::new(format!("Wisply cannot do this for {}.", ai.name)));
    }
    let found = if exe == ai.exe { find(ai) } else { locate(exe, &dirs()) };
    let missing = || match exe {
        "npm" => Fail::hint("npm is not installed.", "nodejs.org"),
        _ => Fail::new(format!("{} is not installed.", ai.name)),
    };
    Ok(format!("\"{}\" {args}", found.ok_or_else(missing)?.display()).trim_end().to_string())
}

/// Only the exit code counts: what a program prints here can name an account.
fn signed_in(ai: &Ai, wait: Duration) -> &'static str {
    let Ok(mut cmd) = command(ai, &ai.check) else { return "unknown" };
    let Ok(mut child) = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
        return "unknown";
    };
    let until = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return if status.success() { "ready" } else { "signin" },
            Ok(None) if Instant::now() < until => thread::sleep(CHECK_LOOK),
            _ => {
                kill_tree(child.id());
                let _ = child.wait();
                return "unknown";
            }
        }
    }
}

fn check(ai: &Ai) {
    let began = Instant::now();
    let word = signed_in(ai, CHECK_WAIT);
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let seen = seen.entry(ai.id.clone()).or_default();
    // One that began later knows better.
    if seen.at.is_none_or(|at| at < began) {
        (seen.at, seen.word) = (Some(began), word);
    }
}

/// If it can work, and if that is being asked right now. A check is asked again behind the answer.
fn state_in(ai: &Ai, fresh: bool, dirs: &[PathBuf]) -> (&'static str, bool) {
    if find_in(ai, dirs).is_none() {
        // An update takes the old one away before the new one is there.
        #[cfg(windows)]
        if super::term::installs(&ai.id).is_some_and(|id| id.starts_with("ai-update-")) {
            return ("unknown", true);
        }
        return ("missing", false);
    }
    if ai.check.is_empty() {
        return ("unknown", false);
    }
    let mut all = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let seen = all.entry(ai.id.clone()).or_default();
    if !seen.asking && (fresh || seen.at.is_none_or(|at| at.elapsed() > CHECK_AGE)) {
        seen.asking = true;
        let ai = ai.clone();
        thread::spawn(move || {
            check(&ai);
            if let Some(seen) = SEEN.lock().unwrap_or_else(PoisonError::into_inner).get_mut(&ai.id) {
                seen.asking = false;
            }
        });
    }
    (if seen.word.is_empty() { "unknown" } else { seen.word }, seen.asking)
}

fn row(ai: &Ai, fresh: bool, dirs: &[PathBuf], set: &Set) -> Value {
    let (state, asking) = state_in(ai, fresh, dirs);
    json!({
        "id": ai.id, "name": ai.name, "state": state, "asking": asking, "own": ai.own, "set": set,
        "can": {"install": !ai.install.is_empty(), "login": !ai.login.is_empty(), "update": !ai.update.is_empty()},
        "where": ai.site,
    })
}

/// `state` is ready, signin, missing or unknown: installed, but nothing tells if someone is signed in.
pub fn state(ai: &Ai, fresh: bool) -> Value {
    row(ai, fresh, &dirs(), &set_of(&ai.id))
}

pub fn json(fresh: bool) -> Value {
    let (settings, dirs) = (load().unwrap_or_default(), dirs());
    let set = |ai: &Ai| settings.set.get(&ai.id).cloned().unwrap_or_default();
    let ais: Vec<Value> = all_with(&settings).iter().map(|ai| row(ai, fresh, &dirs, &set(ai))).collect();
    json!({"default": chosen_of(&settings), "asking": ais.iter().any(|a| a["asking"] == true), "ais": ais})
}

fn add(id: &str, c: &Call) -> Result<(), Fail> {
    let id = id.to_lowercase();
    if !safe_id(&id) || ["add", "remove"].contains(&id.as_str()) {
        return Err(Fail::hint("the id takes letters, numbers and -", ADD_LINE));
    }
    if in_table(&id) {
        return Err(Fail::new(format!("{} is in the list already.", name(&id))));
    }
    let exe = c.val("exe").unwrap_or("").trim().trim_matches('"').to_string();
    if exe.is_empty() {
        return Err(Fail::hint("which program?", ADD_LINE));
    }
    // `--args --acp` reads as two flags.
    if c.flags.contains_key("args") && c.val("args").is_none() {
        return Err(Fail::hint("write the arguments behind a =", ADD_LINE));
    }
    let args = wisply_proto::words(c.val("args").unwrap_or("")).map_err(Fail::new)?;
    let own = Own { name: label(c.val("name").unwrap_or(""), super::book::NAME_MAX), id, exe, args };
    change(|s| {
        s.own.retain(|o| o.id != own.id);
        s.own.push(own);
    })
}

fn remove(id: &str) -> Result<(), Fail> {
    if !get(id)?.own {
        return Err(Fail::new("Only a program you added can be removed."));
    }
    change(|s| {
        s.own.retain(|o| o.id != id);
        s.set.remove(id);
    })
}

fn set(id: &str, c: &Call) -> Result<(), Fail> {
    let wanted = ["model", "effort", "mode"].map(|key| c.val(key).map(|v| label(v, WORD_MAX)));
    let [model, effort, mode] = &wanted;
    let bad = |v: &Option<String>, known: fn(&str) -> bool| v.as_ref().is_some_and(|v| !v.is_empty() && !known(v));
    if id == CLAUDE && (bad(effort, setup::known_level) || bad(mode, setup::known_mode)) {
        return Err(Fail::hint(
            "Claude does not know this effort or mode",
            "--effort low, medium, high, xhigh or max; --mode default, acceptEdits, plan, auto or bypassPermissions",
        ));
    }
    if !c.on("default") && [model, effort, mode].iter().all(|v| v.is_none()) {
        return Ok(());
    }
    change(|s| {
        if c.on("default") {
            s.default = id.to_string();
        }
        let set = s.set.entry(id.to_string()).or_default();
        let [model, effort, mode] = wanted;
        set.model = model.unwrap_or_else(|| set.model.clone());
        set.effort = effort.unwrap_or_else(|| set.effort.clone());
        set.mode = mode.unwrap_or_else(|| set.mode.clone());
        s.set.retain(|_, set| *set != Set::default());
    })
}

/// `wisply agents ai`: every form answers with the whole list as it stands then.
pub fn run(c: &Call) -> Result<String, Fail> {
    let word = |at: usize| c.pos.get(at).map_or("", String::as_str);
    match word(1) {
        "" => {}
        "add" => add(word(2), c)?,
        "remove" => remove(word(2))?,
        id => {
            let ai = get(id)?;
            set(&ai.id, c)?;
            if c.flags.contains_key("check") && !ai.check.is_empty() && find(&ai).is_some() {
                check(&ai);
            }
        }
    }
    Ok(json(c.on("fresh")).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This test program: with a flag it does not know it fails, else it ends well.
    fn fake(args: &[&str]) -> Ai {
        let own = Own { exe: env::current_exe().unwrap().display().to_string(), ..Own::default() };
        Ai { check: args.iter().map(|a| (*a).to_string()).collect(), ..added(&own) }
    }

    #[test]
    fn only_the_exit_code_tells_who_is_signed_in() {
        let well = ["--exact", "no-such-test"];
        assert_eq!(signed_in(&fake(&well), CHECK_WAIT), "ready");
        assert_eq!(signed_in(&fake(&["--no-such-flag"]), CHECK_WAIT), "signin");
        assert_eq!(signed_in(&fake(&well), Duration::ZERO), "unknown");
        assert_eq!(signed_in(&Ai { exe: "no-such-program".into(), ..fake(&well) }, CHECK_WAIT), "unknown");
    }

    #[test]
    fn a_program_is_found_by_its_name() {
        let dir = env::temp_dir().join(format!("wisply-ais-find-{}", std::process::id()));
        let (one, two) = (dir.join("one"), dir.join("two"));
        for d in [&one, &two] {
            fs::create_dir_all(d).unwrap();
        }
        let dirs = [one.clone(), two.clone()];
        let end = if cfg!(windows) { ".cmd" } else { "" };
        let script = one.join(format!("tool{end}"));
        assert_eq!(locate("tool", &dirs), None);
        fs::write(&script, "").unwrap();
        assert_eq!(locate("tool", &dirs), Some(script.clone()));
        assert_eq!(locate(&script.display().to_string(), &[]), Some(script));
        #[cfg(windows)]
        {
            fs::write(two.join("tool.exe"), "").unwrap();
            assert_eq!(locate("tool", &dirs), Some(two.join("tool.exe")));
            assert!(locate("cmd", &written_path()).is_some());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_table_says_how_each_program_starts() {
        let kiro = listed(TABLE.iter().find(|r| r[0] == "kiro").unwrap());
        assert_eq!((kiro.exe.as_str(), kiro.args.len(), kiro.env.len()), ("kiro-cli", 3, 1));
        for ai in TABLE.iter().map(listed) {
            assert!(safe_id(&ai.id) && ai.install.is_empty() != ai.site.is_empty(), "{}", ai.id);
            assert!(!ai.login.is_empty() && ai.exe != "agent", "{}", ai.id);
        }
        assert!(line(&kiro, "install").is_err() && line(&kiro, "rm").is_err());
        let own = Ai { login: "x in".into(), exe: "x".into(), ..fake(&[]) };
        assert!(line(&own, "login").is_err());
        let exe = env::current_exe().unwrap().display().to_string();
        if !exe.contains(' ') {
            let own = Ai { login: format!("{exe} log in"), ..fake(&[]) };
            assert_eq!(line(&own, "login").unwrap(), format!("\"{exe}\" log in"));
        }
    }

    /// The home and the PATH hold for a whole process, so this one gets its own.
    #[test]
    fn programs_are_kept_chosen_and_removed() {
        let dir = env::temp_dir().join(format!("wisply-ais-{}", std::process::id()));
        fs::create_dir_all(dir.join("agents")).unwrap();
        fs::write(dir.join("agents/ais.json"), "{ broken").unwrap();
        let name = format!("{}::in_its_own_home", module_path!().split_once("::").unwrap().1);
        let mut cmd = Command::new(env::current_exe().unwrap());
        cmd.args([name.as_str(), "--exact", "--ignored", "--nocapture"]);
        cmd.env("WISPLY_HOME", &dir).env("WISPLY_AIS_TEST", "1");
        alone(&mut cmd);
        let out = cmd.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "started by the test above"]
    fn in_its_own_home() {
        use super::super::live;
        if env::var_os("WISPLY_AIS_TEST").is_none() {
            return;
        }
        let home = wisply_proto::home();
        let ask = |words: &[&str]| {
            let argv: Vec<String> = ["agents", "ai"].iter().chain(words).map(|w| (*w).to_string()).collect();
            live::run(&live::Ask { home: &home, argv: &argv, cwd: "", sid: "", body: None })
        };
        let well = |words: &[&str]| {
            let (code, out) = ask(words);
            assert_eq!(code, 0, "{words:?}: {out}");
            serde_json::from_str::<Value>(&out).unwrap()
        };
        let of = |v: &Value, id: &str| v["ais"].as_array().unwrap().iter().find(|a| a["id"] == id).cloned();

        let first = well(&[]);
        assert!(first["default"] == "claude" && first["ais"].as_array().unwrap().len() == TABLE.len(), "{first}");
        assert!(file().with_extension("json.bad").is_file() && !file().exists());

        let exe = env::current_exe().unwrap().display().to_string();
        let v = well(&["add", "Mine", "--name=My AI", &format!("--exe={exe}"), "--args=acp \"two words\""]);
        let mine = of(&v, "mine").unwrap();
        assert!(mine["own"] == true && mine["state"] == "unknown" && mine["name"] == "My AI", "{mine}");
        assert_eq!(mine["can"], json!({"install": false, "login": false, "update": false}));
        assert_eq!(
            (get("mine").unwrap().args, name("mine")),
            (words("acp two_words").iter().map(|w| w.replace('_', " ")).collect(), "My AI".into())
        );

        let v = well(&["mine", "--default", "--model=big", "--effort=high"]);
        assert_eq!(
            (&v["default"], &of(&v, "mine").unwrap()["set"]),
            (&json!("mine"), &json!({"model": "big", "effort": "high", "mode": ""}))
        );
        well(&["mine", "--model="]);
        assert_eq!((chosen(), set_of("mine")), ("mine".into(), Set { effort: "high".into(), ..Set::default() }));
        for bad in [
            &["add", "codex", "--exe=x"][..],
            &["add", "a b", "--exe=x"],
            &["add", "add", "--exe=x"],
            &["add", "x"],
            &["add", "x", "--exe=x", "--args", "--acp"],
            &["remove", "codex"],
            &["remove", "nobody"],
            &["nobody", "--default"],
            &["claude", "--effort=huge"],
            &["claude", "--mode=huge"],
        ] {
            assert_ne!(ask(bad).0, 0, "{bad:?}");
        }
        let v = well(&["remove", "mine"]);
        assert!(v["default"] == "claude" && of(&v, "mine").is_none() && set_of("mine") == Set::default(), "{v}");
        assert_eq!((name("mine"), name("")), ("mine".into(), "Claude".into()));
    }

    /// Run by hand: says what this computer has, one word for each program.
    #[test]
    #[ignore = "asks the programs of this computer"]
    fn this_computer() {
        let (t0, first) = (Instant::now(), json(false));
        println!("first answer after {} ms, asking {}", t0.elapsed().as_millis(), first["asking"]);
        while json(false)["asking"] == true {
            thread::sleep(CHECK_LOOK);
        }
        println!("all after {} ms", t0.elapsed().as_millis());
        for ai in json(false)["ais"].as_array().unwrap() {
            println!("{} {}", ai["id"], ai["state"]);
        }
    }
}
