//! Helpers that stand ready in the daemon. Claude Code takes four seconds to start and answers at once when it runs, so
//! while somebody works on code three of them wait for the next question: from the first question about code until ten
//! minutes after the last one, and only while the PC has memory to spare. Each one works for one question and ends. They
//! start without a role, the first message brings their rules.

use std::collections::{HashMap, VecDeque};
use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::ask;
use crate::daemon::config;
use crate::daemon::local::sys;
use crate::job::helper;

const SWITCH: &str = "scout_ready";
/// So many wait while no question is answered.
const READY: usize = 3;
const KEEP: Duration = Duration::from_secs(600);
/// A helper nobody gave back, because the one who asked was stopped.
const LONGEST: Duration = Duration::from_secs(330);
const TIDY: Duration = Duration::from_secs(10);
/// Between two starts, so they do not take the processor from the work at hand.
const APART: Duration = Duration::from_millis(1500);
/// Free memory it takes to start one, and below which those that wait are ended.
const FREE_MB: (u64, u64) = (2_000, 1_000);
/// Only somebody who asked scout in the last days gets helpers for other questions about code.
const ASKED_LATELY: Duration = Duration::from_secs(7 * 86_400);
/// So many that ended while they waited mean that something is wrong, like a missing sign-in.
const LOST: usize = 3;
const ERR_BYTES: u64 = 16 * 1024;

/// The variables that decide where a helper sends its questions and who pays for them.
const SIGN_IN: [&str; 6] = ["ANTHROPIC_", "AWS_", "GOOGLE_", "CLOUD_ML_", "CLAUDE_CODE_USE_", "CLAUDE_CODE_SKIP_"];
const SIGN_IN_ONE: [&str; 7] = [
    "CLAUDE_CONFIG_DIR",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "NODE_EXTRA_CA_CERTS",
];

/// What a helper is taken for. While the first ones answer, the next ones start: the check, and the stronger helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Talk,
    Check,
    Judge,
}

impl Role {
    const ALL: [(Self, &'static str); 3] = [(Self::Talk, "talk"), (Self::Check, "check"), (Self::Judge, "judge")];

    fn name(self) -> &'static str {
        Self::ALL.iter().find(|(role, _)| *role == self).map_or("", |(_, name)| name)
    }

    fn of(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(role, _)| *role)
    }

    /// How many should wait after one was taken for this.
    fn after(self) -> usize {
        match self {
            Self::Talk | Self::Check => 1,
            Self::Judge => 0,
        }
    }
}

fn counts(name: &str) -> bool {
    let name = name.to_uppercase();
    // Claude Code sets `CLAUDE_CODE_USE_POWERSHELL_TOOL` for the shells it starts; that is no service like Bedrock.
    let service = !name.ends_with("_TOOL") && SIGN_IN.iter().any(|start| name.starts_with(start));
    service || SIGN_IN_ONE.contains(&name.as_str())
}

/// The program and the sign-in as one number. The daemon was started by somebody else at some other time, and a helper
/// of another account must never answer.
fn key_of(exe: &Path, vars: impl Iterator<Item = (String, String)>) -> Option<String> {
    let meta = fs::metadata(exe).ok()?;
    let mut hash = DefaultHasher::new();
    (exe, meta.len(), meta.modified().ok()).hash(&mut hash);
    let mut vars: Vec<(String, String)> = vars.filter(|(name, value)| counts(name) && !value.is_empty()).collect();
    vars.sort();
    vars.hash(&mut hash);
    Some(format!("{:016x}", hash.finish()))
}

fn key() -> Option<(PathBuf, String)> {
    let exe = helper::find_exe("claude")?;
    let text = |(name, value): (std::ffi::OsString, std::ffi::OsString)| {
        (name.to_string_lossy().into_owned(), value.to_string_lossy().into_owned())
    };
    let key = key_of(&exe, env::vars_os().map(text))?;
    Some((exe, key))
}

/// A helper of the daemon for this role; `None` when the caller has to start its own.
pub(super) fn take(home: &Path, role: Role) -> Option<u64> {
    static KEY: OnceLock<Option<String>> = OnceLock::new();
    let key = KEY.get_or_init(|| key().map(|(_, key)| key)).as_deref()?;
    match crate::client::ask(home, &["helper", "take", key, role.name()]) {
        Ok((0, id)) => id.trim().parse().ok(),
        _ => None,
    }
}

/// Sends one line to that helper and waits for the event with its reply.
pub(super) fn say(home: &Path, id: u64, line: &str) -> Result<Value, String> {
    let (code, out) = crate::client::ask(home, &["helper", "say", &id.to_string(), line])?;
    if code == 0 { serde_json::from_str(&out).map_err(|e| e.to_string()) } else { Err(out) }
}

pub(super) fn give_back(home: &Path, ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    let ids: Vec<String> = ids.iter().map(u64::to_string).collect();
    let words = ["helper", "drop"].into_iter().chain(ids.iter().map(String::as_str));
    let _ = crate::client::ask(home, &words.collect::<Vec<_>>());
}

struct Helper {
    child: Mutex<Child>,
    input: mpsc::Sender<String>,
    /// The events with its replies, as they came.
    told: Mutex<mpsc::Receiver<String>>,
    err: Arc<Mutex<String>>,
}

fn locked<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One that starts for later leaves the processor to the others.
fn calm(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL: u32 = 0x0000_4000;
        cmd.creation_flags(NO_WINDOW | BELOW_NORMAL);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

impl Helper {
    fn start(mut cmd: Command, later: bool) -> Result<Arc<Self>, String> {
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if later {
            calm(&mut cmd)
        } else {
            crate::v2::hide(&mut cmd)
        }
        let mut child = cmd.spawn().map_err(|e| format!("could not start the helper ({e})"))?;
        let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            let _ = child.kill();
            return Err("the helper has no pipes".into());
        };
        let (tell, told) = mpsc::channel::<String>();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(event) = serde_json::from_str::<Value>(&line) else { continue };
                // It would go on with the wrong model.
                if event["type"] == "control_response" && event["response"]["subtype"] == "error" {
                    return;
                }
                if event["type"] == "result" && tell.send(line).is_err() {
                    return;
                }
            }
        });
        let err = Arc::new(Mutex::new(String::new()));
        let to = Arc::clone(&err);
        thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.take(ERR_BYTES).read_to_string(&mut text);
            *locked(&to) = text;
        });
        let input = ask::feed(stdin, String::new());
        Ok(Arc::new(Self { child: Mutex::new(child), input, told: Mutex::new(told), err }))
    }

    fn say(&self, line: &str) -> Result<String, String> {
        let told = locked(&self.told);
        let _ = self.input.send(format!("{}\n", line.trim_end()));
        told.recv().map_err(|_| locked(&self.err).clone())
    }

    fn use_model(&self, model: &str) {
        let ask = json!({"type": "control_request", "request_id": "model",
            "request": {"subtype": "set_model", "model": model}});
        let _ = self.input.send(format!("{ask}\n"));
    }

    fn ended(&self) -> bool {
        !matches!(locked(&self.child).try_wait(), Ok(None))
    }

    fn end(&self) {
        let mut child = locked(&self.child);
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[derive(Default)]
struct Pool {
    waiting: VecDeque<Arc<Helper>>,
    taken: HashMap<u64, (Arc<Helper>, Instant)>,
    /// What the waiting ones were started with.
    key: String,
    asked: Option<Instant>,
    /// Somebody with another sign-in asked: helpers of this one would wait for nobody.
    refused: Option<Instant>,
    /// How many should wait while a question is answered.
    next: usize,
    last_id: u64,
    lost: usize,
    filling: bool,
    watched: bool,
}

static POOL: LazyLock<Mutex<Pool>> = LazyLock::new(Mutex::default);

fn within(at: Option<Instant>, limit: Duration) -> bool {
    at.is_some_and(|t| t.elapsed() < limit)
}

impl Pool {
    fn wanted(&self) -> usize {
        if !within(self.asked, KEEP) || within(self.refused, KEEP) || self.lost >= LOST {
            0
        } else if self.taken.is_empty() {
            READY
        } else {
            self.next
        }
    }

    /// Those that wait and may be used no more: ended by themselves, or started with another program or sign-in.
    fn sort_out(&mut self, key: Option<&str>) -> Vec<Arc<Helper>> {
        let mut out = Vec::new();
        if key.is_some_and(|key| key != self.key) {
            out.extend(self.waiting.drain(..));
            self.key = key.unwrap_or_default().to_string();
            self.lost = 0;
        }
        let before = self.waiting.len();
        self.waiting.retain(|helper| !helper.ended());
        self.lost += before - self.waiting.len();
        out
    }
}

fn end_all(helpers: Vec<Arc<Helper>>) {
    if !helpers.is_empty() {
        thread::spawn(move || helpers.iter().for_each(|helper| helper.end()));
    }
}

fn memory_for_one() -> bool {
    sys::free_mb().is_none_or(|free| free >= FREE_MB.0)
}

fn command(home: &Path, exe: &Path) -> Command {
    ask::talker(home, exe, "haiku")
}

/// Starts what is missing, one after the other.
fn fill(home: &Path) {
    {
        let mut pool = locked(&POOL);
        if pool.filling || pool.waiting.len() >= pool.wanted() {
            return;
        }
        pool.filling = true;
    }
    let home = home.to_path_buf();
    thread::spawn(move || {
        loop {
            let found = key().filter(|_| memory_for_one());
            {
                let mut pool = locked(&POOL);
                let old = pool.sort_out(found.as_ref().map(|(_, key)| key.as_str()));
                end_all(old);
                if found.is_none() || pool.waiting.len() >= pool.wanted() {
                    pool.filling = false;
                    return;
                }
            }
            let started = found.and_then(|(exe, _)| Helper::start(command(&home, &exe), true).ok());
            {
                let mut pool = locked(&POOL);
                match started {
                    Some(helper) => pool.waiting.push_back(helper),
                    None => pool.lost += 1,
                }
            }
            watch(&home);
            thread::sleep(APART);
        }
    });
}

/// Ends what nobody needs any more; it runs only while there are helpers.
fn watch(home: &Path) {
    {
        let mut pool = locked(&POOL);
        if pool.watched {
            return;
        }
        pool.watched = true;
    }
    let home = home.to_path_buf();
    thread::spawn(move || {
        loop {
            thread::sleep(TIDY);
            let tight = sys::free_mb().is_some_and(|free| free < FREE_MB.1);
            let mut pool = locked(&POOL);
            let mut old = pool.sort_out(None);
            if tight || !within(pool.asked, KEEP) {
                old.extend(pool.waiting.drain(..));
            }
            pool.taken.retain(|_, (helper, until)| {
                let keep = Instant::now() < *until;
                if !keep {
                    old.push(Arc::clone(helper));
                }
                keep
            });
            end_all(old);
            if pool.waiting.is_empty() && pool.taken.is_empty() && !pool.filling {
                pool.watched = false;
                return;
            }
            drop(pool);
            if !tight {
                fill(&home);
            }
        }
    });
}

fn allowed(home: &Path) -> bool {
    config::on(&config::load(home), SWITCH)
}

/// Somebody asked about code: the next question may be one for the helpers.
pub fn warm(home: &Path) {
    {
        let mut pool = locked(&POOL);
        let fresh = within(pool.asked, KEEP);
        if fresh {
            pool.asked = Some(Instant::now());
        }
        if fresh && (pool.filling || !pool.taken.is_empty() || pool.waiting.len() >= READY) {
            return;
        }
    }
    let log = fs::metadata(home.join("scout").join("log.jsonl")).and_then(|m| m.modified()).ok();
    if log.and_then(|at| at.elapsed().ok()).is_some_and(|age| age < ASKED_LATELY) && allowed(home) {
        locked(&POOL).asked = Some(Instant::now());
        fill(home);
    }
}

fn hand_out(home: &Path, asked_with: &str, role: Role) -> Result<String, String> {
    if !allowed(home) {
        return Err(format!("{SWITCH} is off"));
    }
    let (exe, key) = key().ok_or("claude was not found")?;
    let (waiting, id) = {
        let mut pool = locked(&POOL);
        if key != asked_with {
            pool.refused = Some(Instant::now());
            end_all(pool.waiting.drain(..).collect());
            return Err("the daemon has another claude or another sign-in".into());
        }
        let old = pool.sort_out(Some(&key));
        end_all(old);
        (pool.asked, pool.refused) = (Some(Instant::now()), None);
        pool.last_id += 1;
        let waiting = pool.waiting.pop_front();
        // When none was ready the processor is busy enough with this one.
        pool.next = if waiting.is_some() { role.after() } else { 0 };
        (waiting, pool.last_id)
    };
    let helper = match waiting {
        Some(helper) => helper,
        None => Helper::start(command(home, &exe), false)?,
    };
    if role == Role::Judge {
        helper.use_model(ask::STRONG);
    }
    locked(&POOL).taken.insert(id, (helper, Instant::now() + LONGEST));
    watch(home);
    fill(home);
    Ok(id.to_string())
}

fn answer(id: &str, line: &str) -> Result<String, String> {
    let id = id.parse::<u64>().map_err(|e| e.to_string())?;
    let helper = locked(&POOL).taken.get(&id).map(|(helper, _)| Arc::clone(helper)).ok_or("no such helper")?;
    helper.say(line)
}

fn take_back(home: &Path, ids: &[&str]) -> String {
    let given: Vec<Arc<Helper>> = {
        let mut pool = locked(&POOL);
        ids.iter().filter_map(|id| pool.taken.remove(&id.parse::<u64>().ok()?)).map(|(helper, _)| helper).collect()
    };
    end_all(given);
    fill(home);
    String::new()
}

/// `helper take <key> <role>`, `helper say <id> <line>` and `helper drop <ids>`, asked by scout only.
pub fn serve(home: &Path, args: &[String]) -> (i32, String) {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["take", key, role] => Role::of(role).ok_or("no such role".into()).and_then(|role| hand_out(home, key, role)),
        ["say", id, line] => answer(id, line),
        ["drop", ids @ ..] => Ok(take_back(home, ids)),
        _ => Err("helper take, say or drop".into()),
    };
    match done {
        Ok(out) => (0, out),
        Err(why) => (1, why),
    }
}

/// The daemon stops: nobody would end them later.
pub fn end() {
    let mut pool = locked(&POOL);
    pool.asked = None;
    let taken = std::mem::take(&mut pool.taken).into_values().map(|(helper, _)| helper);
    let all: Vec<Arc<Helper>> = pool.waiting.drain(..).chain(taken).collect();
    all.iter().for_each(|helper| helper.end());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Repeats every line it reads as the result of a helper.
    fn echo() -> Command {
        let mut cmd;
        if cfg!(windows) {
            cmd = Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-Command"]).arg(
                "while (($l = [Console]::In.ReadLine()) -ne $null) { if ($l) { [Console]::Out.WriteLine('{\"type\":\"result\",\
                 \"result\":' + $l + '}') } }",
            );
        } else {
            cmd = Command::new("sh");
            cmd.args([
                "-c",
                "while read -r l; do [ -n \"$l\" ] && echo \"{\\\"type\\\":\\\"result\\\",\\\"result\\\":$l}\"; done",
            ]);
        }
        cmd
    }

    #[test]
    fn a_waiting_helper_answers_line_by_line_and_ends() {
        let helper = Helper::start(echo(), false).unwrap();
        assert!(!helper.ended());
        for n in ["1", "2"] {
            let event: Value = serde_json::from_str(&helper.say(n).unwrap()).unwrap();
            assert_eq!(event["result"].to_string(), n);
        }
        helper.end();
        assert!(helper.ended());
        assert!(helper.say("3").is_err(), "it is gone");
    }

    #[test]
    fn another_sign_in_or_program_is_another_key() {
        let exe = env::current_exe().unwrap();
        let key = |vars: &[(&str, &str)]| {
            key_of(&exe, vars.iter().map(|(n, v)| ((*n).to_string(), (*v).to_string()))).unwrap()
        };
        let plain = key(&[]);
        assert_eq!(plain, key(&[("PATH", "/bin"), ("CLAUDECODE", "1"), ("ANTHROPIC_API_KEY", "")]));
        assert_eq!(plain, key(&[("CLAUDE_CODE_USE_POWERSHELL_TOOL", "1")]), "every session has it");
        assert_ne!(plain, key(&[("ANTHROPIC_API_KEY", "a")]));
        assert_ne!(key(&[("ANTHROPIC_API_KEY", "a")]), key(&[("ANTHROPIC_API_KEY", "b")]));
        assert_ne!(plain, key(&[("https_proxy", "http://localhost:1")]));
        let (one, two) = (("AWS_PROFILE", "a"), ("CLAUDE_CODE_USE_BEDROCK", "1"));
        assert_eq!(key(&[one, two]), key(&[two, one]), "in any order");
        assert_eq!(key_of(Path::new("no/such/claude"), std::iter::empty()), None);
    }

    #[test]
    fn helpers_wait_only_while_somebody_works_on_code() {
        let mut pool = Pool::default();
        assert_eq!(pool.wanted(), 0, "nobody asked");
        pool.asked = Some(Instant::now());
        assert_eq!(pool.wanted(), READY);
        pool.lost = LOST;
        assert_eq!(pool.wanted(), 0, "they end by themselves");
        pool.lost = 0;
        pool.refused = pool.asked;
        assert_eq!(pool.wanted(), 0, "they would be of the wrong account");
        pool.refused = None;
        let helper = Helper::start(echo(), false).unwrap();
        pool.taken.insert(1, (Arc::clone(&helper), Instant::now()));
        assert_eq!(pool.wanted(), 0, "none was ready, so the taken one starts alone");
        pool.next = Role::Talk.after();
        assert_eq!(pool.wanted(), 1, "the others start after the answer");
        pool.waiting.push_back(Arc::clone(&helper));
        assert!(pool.sort_out(None).is_empty() && pool.waiting.len() == 1);
        assert_eq!(pool.sort_out(Some("new")).len(), 1, "started with another program");
        pool.waiting.push_back(Arc::clone(&helper));
        helper.end();
        assert!(pool.sort_out(Some("new")).is_empty());
        assert_eq!((pool.waiting.len(), pool.lost), (0, 1));
    }

    #[test]
    fn only_known_requests_are_served() {
        let home = env::temp_dir();
        let ask = |words: &[&str]| serve(&home, &words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>());
        assert_eq!(ask(&["say", "0", "{}"]), (1, "no such helper".into()));
        assert_eq!(ask(&["take", "k", "boss"]), (1, "no such role".into()));
        assert_eq!(ask(&["drop", "0", "x"]).0, 0);
        assert_eq!(ask(&["take"]).0, 1);
        assert_eq!(Role::of(Role::Judge.name()), Some(Role::Judge));
    }
}
