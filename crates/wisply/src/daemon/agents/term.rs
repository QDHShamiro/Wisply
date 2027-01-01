//! The hidden terminals Wisply holds open on running Claude sessions: one per session, closed soon after the last use.
//! Claude Code shows a session in one terminal at a time, so opening one here takes it from any other window.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use wisply_core::Fail;

use super::ais;
use super::board::{claude_list, safe_id};
use super::chat;
use super::pty::{Pty, spawn};
use super::screen::Screen;
use super::transcript::path_of;
use crate::daemon::claude::{claude_exe, session_env};

const KEEP: usize = 2 << 20;
const IDLE: Duration = Duration::from_secs(12);
/// The same while someone writes to the session: opening a new one takes a second, or 20 when Claude has ended it.
const AHEAD: Duration = Duration::from_secs(90);
/// A program that gets installed or updated: cut off in the middle, it would be gone.
const INSTALLS: Duration = Duration::from_secs(20 * 60);
const QUIET: Duration = Duration::from_millis(350);
/// A working session redraws its clock all the time: then this long after the first screen is enough.
const SETTLED: Duration = Duration::from_millis(1500);
/// The same two once the input line stands there: it is the last thing Claude draws.
const DRAWN: (Duration, Duration) = (Duration::from_millis(100), Duration::from_millis(400));
const READY: Duration = Duration::from_secs(60);
const PASTE_ON: &[u8] = b"\x1b[?2004h";
/// End of the line, then one line back at a time: a draft left there would go out with the text. Ctrl+Y brings it back.
const EMPTY_INPUT: &str = "\x05\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15\x15";
const PASTE_REST: Duration = Duration::from_millis(60);
const PASTE_LOOKS: usize = 20;
const PASTE_MAX: usize = 400;
const TAKEN: Duration = Duration::from_secs(6);
/// How long the text may stand in the input line after Enter, before Enter is pressed again.
const GOES: Duration = Duration::from_millis(1500);
const OPENS: Duration = Duration::from_millis(2500);
const CLOSES: Duration = Duration::from_millis(1200);
const ESCAPES: usize = 4;
const LOOK: Duration = Duration::from_millis(150);
const TURN: Duration = Duration::from_millis(25);
const FRAME: Duration = Duration::from_millis(80);
const TEXT_MAX: usize = 20_000;
pub const SIZE: (i16, i16) = (120, 32);

struct Buf {
    data: Vec<u8>,
    base: u64,
    ready: Option<Instant>,
    ended: bool,
    screen: Screen,
    grown: Instant,
    used: Instant,
    keep: Duration,
}

pub struct Term {
    pty: Mutex<Option<Pty>>,
    buf: Mutex<Buf>,
    grew: Condvar,
    turn: Mutex<()>,
}

static TERMS: LazyLock<Mutex<HashMap<String, Arc<Term>>>> = LazyLock::new(Mutex::default);

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How much of the bytes is whole letters: the rest of a cut one comes with the next read.
fn whole(bytes: &[u8]) -> usize {
    match std::str::from_utf8(bytes) {
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        _ => bytes.len(),
    }
}

impl Term {
    fn new(pty: Pty, size: (i16, i16)) -> Term {
        let now = Instant::now();
        let screen = Screen::new(size);
        let buf =
            Buf { data: Vec::new(), base: 0, ready: None, ended: false, screen, grown: now, used: now, keep: IDLE };
        Term { pty: Mutex::new(Some(pty)), buf: Mutex::new(buf), grew: Condvar::new(), turn: Mutex::new(()) }
    }

    fn pump(&self, mut out: impl Read) {
        let mut chunk = [0u8; 16384];
        while let Ok(n @ 1..) = out.read(&mut chunk) {
            let mut b = held(&self.buf);
            b.data.extend_from_slice(&chunk[..n]);
            b.screen.feed(&chunk[..n]);
            b.grown = Instant::now();
            if b.ready.is_none() {
                let from = b.data.len().saturating_sub(n + PASTE_ON.len());
                let on = b.data[from..].windows(PASTE_ON.len()).any(|w| w == PASTE_ON);
                b.ready = on.then(Instant::now);
            }
            if b.data.len() > KEEP {
                let cut = b.data.len() - KEEP / 2;
                b.data.drain(..cut);
                b.base += cut as u64;
            }
            drop(b);
            self.grew.notify_all();
        }
        held(&self.buf).ended = true;
        self.grew.notify_all();
    }

    /// What was printed since `from`, waiting for something new for up to `wait`: text, where it ends, and if it is over.
    pub fn read(&self, from: u64, wait: Duration) -> (String, u64, bool) {
        let until = Instant::now() + wait;
        let mut b = held(&self.buf);
        loop {
            b.used = Instant::now();
            let at = usize::try_from(from.saturating_sub(b.base)).unwrap_or(0).min(b.data.len());
            let new = &b.data[at..];
            let len = whole(new);
            let left = until.saturating_duration_since(Instant::now());
            if len > 0 || b.ended || left.is_zero() {
                return (String::from_utf8_lossy(&new[..len]).to_string(), b.base + (at + len) as u64, b.ended);
            }
            b = self.grew.wait_timeout(b, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    pub fn write(&self, bytes: &[u8]) -> Result<(), Fail> {
        held(&self.buf).used = Instant::now();
        let mut pty = held(&self.pty);
        let gone = || Fail::new("this terminal is closed");
        let pty = pty.as_mut().ok_or_else(gone)?;
        pty.input.write_all(bytes).and_then(|()| pty.input.flush()).map_err(|_| gone())
    }

    pub fn resize(&self, size: (i16, i16)) {
        if let Some(pty) = held(&self.pty).as_ref() {
            // The same size again draws nothing new.
            if !held(&self.buf).screen.is(size) {
                held(&self.buf).screen = Screen::new(size);
                pty.resize(size);
            }
        }
    }

    pub fn screen(&self) -> String {
        held(&self.buf).screen.text()
    }

    pub fn press(&self, key: &str) -> Result<(), Fail> {
        self.write(key.as_bytes())
    }

    /// One key, and time for Claude to take it: two at once would read as text.
    pub fn tap(&self, key: &str) -> Result<(), Fail> {
        self.press(key)?;
        self.rest(PASTE_REST);
        thread::sleep(PASTE_REST);
        Ok(())
    }

    pub fn paste(&self, text: &str) -> Result<(), Fail> {
        self.write(keyed(&typed(text)?).as_bytes())
    }

    /// Looks at the screen until `find` has something.
    pub fn see<T>(&self, wait: Duration, find: impl Fn(&str) -> Option<T>) -> Option<T> {
        let until = Instant::now() + wait;
        loop {
            held(&self.buf).used = Instant::now();
            let found = find(&self.screen());
            if found.is_some() || Instant::now() > until {
                return found;
            }
            self.rest(FRAME);
        }
    }

    /// Waits until Claude draws something, for `most` at the longest.
    fn rest(&self, most: Duration) {
        thread::sleep(TURN);
        let b = held(&self.buf);
        if !b.ended && b.grown.elapsed() > TURN {
            drop(self.grew.wait_timeout(b, most.saturating_sub(TURN)));
        }
    }

    /// Claude draws its whole screen first and only then takes text.
    fn wait_ready(&self) -> Result<(), Fail> {
        let until = Instant::now() + READY;
        loop {
            {
                let mut b = held(&self.buf);
                b.used = Instant::now();
                if b.ended {
                    let said = String::from_utf8_lossy(&b.data).to_string();
                    let said = crate::daemon::claude::log_tail(&said, "Claude");
                    let last = said.lines().last().unwrap_or("").trim().to_string();
                    return Err(Fail::hint(format!("this session could not be opened: {last}"), "wisply agents"));
                }
                let (quiet, settled) = if boxed(&b.screen.text()).is_some() { DRAWN } else { (QUIET, SETTLED) };
                if b.ready.is_some_and(|at| b.grown.elapsed() >= quiet || at.elapsed() >= settled) {
                    return Ok(());
                }
            }
            if Instant::now() > until {
                return Err(Fail::new(format!("Claude did not get ready within {} s", READY.as_secs())));
            }
            thread::sleep(TURN);
        }
    }
}

fn close_term(term: &Term) {
    let pty = held(&term.pty).take();
    if let Some(pty) = pty {
        thread::spawn(move || drop(pty));
    }
}

/// The terminal of a session if one is open right now.
pub fn shown(id: &str) -> Option<Arc<Term>> {
    held(&TERMS).get(id).cloned()
}

/// Opens the terminal of a session before it is needed and holds it open while someone writes there.
pub fn warm(id: &str, dir: &str) -> Result<(), Fail> {
    let term = open(id, dir, SIZE, false)?;
    let mut b = held(&term.buf);
    (b.used, b.keep) = (Instant::now(), AHEAD);
    Ok(())
}

/// Nobody writes there any more: it closes soon after its last use, as usual.
pub fn cool(id: &str) {
    if let Some(term) = shown(id) {
        held(&term.buf).keep = IDLE;
    }
}

/// Leaves a screen that a command opened, with nothing chosen on it. One with a search field takes a second Escape.
pub fn leave(id: &str, dir: &str) -> Result<(), Fail> {
    drive(id, dir, |term| {
        for _ in 0..ESCAPES {
            if !panel(&term.screen()) {
                break;
            }
            term.press("\x1b")?;
            term.see(CLOSES, |s| (!panel(s)).then_some(()));
        }
        Ok(())
    })
}

pub fn close(id: &str) {
    let term = held(&TERMS).remove(id);
    if let Some(term) = term {
        close_term(&term);
    }
}

fn reap(id: &str, term: &Arc<Term>) {
    loop {
        thread::sleep(Duration::from_secs(1));
        let over = {
            let b = held(&term.buf);
            b.ended || b.used.elapsed() > b.keep
        };
        if !over {
            // With its console closed, the rest of the output comes through and the terminal ends.
            let done = held(&term.pty).take_if(|p| p.over());
            drop(done);
            continue;
        }
        let mut all = held(&TERMS);
        if all.get(id).is_some_and(|t| Arc::ptr_eq(t, term)) {
            all.remove(id);
        }
        drop(all);
        close_term(term);
        return;
    }
}

/// The open terminal of a session, or a new one. `fresh` always takes a new one: only that draws the whole screen.
pub fn open(id: &str, dir: &str, size: (i16, i16), fresh: bool) -> Result<Arc<Term>, Fail> {
    if !safe_id(id) {
        return Err(Fail::new("bad session id"));
    }
    if fresh {
        close(id);
    }
    let mut all = held(&TERMS);
    if let Some(term) = all.get(id).filter(|t| !held(&t.buf).ended) {
        return Ok(Arc::clone(term));
    }
    let line = format!("\"{}\" attach {id}", claude_exe().display());
    let term = begin(id, &line, dir, size, session_env())?;
    all.insert(id.to_string(), Arc::clone(&term));
    Ok(term)
}

/// A new terminal for another program, to sign in, install or update it. The one before with this id closes.
pub fn open_line(id: &str, line: &str, size: (i16, i16), more: &[(String, String)]) -> Result<Arc<Term>, Fail> {
    close(id);
    let own = more.iter().map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let own: Vec<_> = own.chain([("PATH".into(), ais::path())]).collect();
    let set = |name: &OsString| own.iter().any(|(k, _)| k.eq_ignore_ascii_case(name));
    let env: Vec<_> = session_env().filter(|(k, _)| !set(k)).collect();
    let term = begin(id, line, "", size, env.into_iter().chain(own))?;
    if !id.starts_with("ai-login-") {
        held(&term.buf).keep = INSTALLS;
    }
    held(&TERMS).insert(id.to_string(), Arc::clone(&term));
    Ok(term)
}

/// A new terminal with a Claude of its own, for a session with another account.
pub fn open_own(
    id: &str,
    flags: &[String],
    dir: &str,
    size: (i16, i16),
    more: &[(String, String)],
) -> Result<Arc<Term>, Fail> {
    close(id);
    let line = flags.iter().fold(format!("\"{}\"", claude_exe().display()), |line, f| line + " " + &quoted(f));
    let env = session_env().filter(|(k, _)| !more.iter().any(|(own, _)| k.eq_ignore_ascii_case(own)));
    let own = more.iter().map(|(k, v)| (OsString::from(k), OsString::from(v)));
    let term = begin(id, &line, dir, size, env.chain(own))?;
    held(&TERMS).insert(id.to_string(), Arc::clone(&term));
    Ok(term)
}

/// One word of a command line, as programs on Windows take it apart again.
fn quoted(word: &str) -> String {
    let (mut out, mut slashes) = (String::from("\""), 0);
    for c in word.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out + &"\\".repeat(slashes) + "\""
}

/// The line that installs or updates this program right now. It goes on without anybody who looks.
pub fn installs(ai: &str) -> Option<String> {
    let ids = ["install", "update"].map(|what| format!("ai-{what}-{ai}"));
    ids.into_iter().find(|id| shown(id).is_some_and(|t| !held(&t.buf).ended))
}

fn begin(
    id: &str,
    line: &str,
    dir: &str,
    size: (i16, i16),
    env: impl Iterator<Item = (OsString, OsString)>,
) -> Result<Arc<Term>, Fail> {
    let home = std::env::home_dir().unwrap_or_default();
    let dir = Some(Path::new(dir)).filter(|d| d.is_dir()).unwrap_or(&home);
    let (pty, out) = spawn(line, dir, size, env).map_err(|e| Fail::new(format!("no hidden terminal: {e}")))?;
    let term = Arc::new(Term::new(pty, size));
    let (reader, watcher, key) = (Arc::clone(&term), Arc::clone(&term), id.to_string());
    thread::spawn(move || reader.pump(out));
    thread::spawn(move || reap(&key, &watcher));
    Ok(term)
}

pub fn typed(text: &str) -> Result<String, Fail> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
    match text.trim() {
        "" => Err(Fail::new("empty text")),
        t if t.chars().count() > TEXT_MAX => {
            Err(Fail::new(format!("too long: {TEXT_MAX} letters at most, put the rest in a file")))
        }
        t => Ok(t.to_string()),
    }
}

/// The text as keys: every line for itself, long ones in parts. Claude marks several lines or a long text pasted at
/// once as the words of someone else.
pub fn keyed(text: &str) -> String {
    let part = |p: &[char]| format!("\x1b[200~{}\x1b[201~", p.iter().collect::<String>());
    let line = |l: &str| l.chars().collect::<Vec<_>>().chunks(PASTE_MAX).map(part).collect::<String>();
    text.split('\n').map(line).collect::<Vec<_>>().join("\n")
}

/// Claude is at work before the text is in the transcript: the hooks of the user run in between, for seconds or longer.
fn at_work(list: &Value, id: &str) -> bool {
    let row = list.as_array().into_iter().flatten().find(|r| r["id"] == id);
    row.and_then(|r| r["status"].as_str()).is_some_and(|s| s != "idle")
}

/// Writes to a session like a person: paste, Enter. Then the text has to be gone from the input line, or in the
/// transcript, or a session that was `idle` has to be at work.
///
/// A command may open a screen of its own instead, then the answer is `true`.
pub fn say(id: &str, sid: &str, dir: &str, text: &str, idle: bool) -> Result<bool, Fail> {
    let text = typed(text)?;
    let term = open(id, dir, SIZE, false)?;
    let _turn = held(&term.turn);
    term.wait_ready()?;
    if panel(&term.screen()) {
        return Err(Fail::new("a screen of Claude is open in this session: close it first"));
    }
    let file = path_of(sid);
    let from = file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
    empty(&term)?;
    let shown = |s: &str| (boxed(s), input(s).map(String::from));
    let before = shown(&term.screen());
    term.write(keyed(&text).as_bytes())?;
    // A busy computer hands the text and Enter to Claude at the same time, and that reads as a line break.
    term.see(TAKEN, |s| (shown(s) != before).then_some(()));
    let mut now = boxed(&term.screen());
    for _ in 0..PASTE_LOOKS {
        thread::sleep(PASTE_REST);
        let last = std::mem::replace(&mut now, boxed(&term.screen()));
        if now == last {
            break;
        }
    }
    // A text higher than the screen pushes the start of the box out of sight.
    let tall = now.is_none() && before.0.is_some();
    if now.is_none() && !tall {
        return Err(Fail::new("Claude takes no text right now: try again in a moment"));
    }
    let stood = now.filter(|b| !b.is_empty() && Some(b) != before.0.as_ref());
    term.write(b"\r")?;
    let took = || file.as_ref().is_some_and(|f| chat::took(f, from, &text));
    if text.starts_with('/') {
        let what = |s: &str| if panel(s) { Some(true) } else { took().then_some(false) };
        return Ok(term.see(OPENS, what).unwrap_or(false));
    }
    // The transcript has the text only after the hooks of the user, which can take seconds. The input line is faster.
    let gone = |s: &str| {
        let empty = tall && boxed(s).is_some_and(|b| b.is_empty());
        (empty || stood.as_ref().is_some_and(|b| left(s, b)) || took()).then_some(())
    };
    for (wait, again) in [(if stood.is_some() { GOES } else { TAKEN }, true), (TAKEN, false)] {
        if term.see(wait, gone).is_some() {
            // Half a picture can show an empty line too.
            thread::sleep(FRAME);
            if gone(&term.screen()).is_some() {
                return Ok(false);
            }
        }
        if idle && claude_list().is_ok_and(|l| at_work(&l, id)) {
            return Ok(false);
        }
        if again && stood.is_some() && boxed(&term.screen()) == stood {
            term.write(b"\r")?;
        }
    }
    Err(Fail::new("Claude did not take the text: try again in a moment"))
}

/// What stands in the input line.
pub fn input(screen: &str) -> Option<&str> {
    screen.lines().rev().find_map(|l| l.strip_prefix('❯')).map(str::trim)
}

/// What stands in the box Claude takes text in, if that box is on the screen: a question or a list stands in its place.
fn boxed(screen: &str) -> Option<String> {
    let lines: Vec<&str> = screen.lines().collect();
    let edge = |l: &&str| l.starts_with("─────");
    let at = lines.iter().rposition(|l| l.starts_with(['❯', '!']))?;
    let end = at + lines[at..].iter().position(edge)?;
    lines.get(at.checked_sub(1)?).filter(|l| edge(l))?;
    let text = lines[at..end].join("\n");
    Some(text.trim_start_matches(['❯', '!']).trim().to_string())
}

/// If the text that stood in the box went to Claude.
fn left(screen: &str, stood: &str) -> bool {
    let first = |t: &str| t.lines().next().unwrap_or("").trim_end().to_string();
    let (now, stood) = (boxed(screen).map(|b| first(&b)), first(stood));
    now.is_some_and(|now| now.is_empty() || !(stood.starts_with(&now) || now.starts_with(&stood)))
}

/// Takes a draft out of the input line, if one can be there.
fn empty(term: &Term) -> Result<(), Fail> {
    if boxed(&term.screen()).is_none_or(|b| !b.is_empty()) {
        term.write(EMPTY_INPUT.as_bytes())?;
        thread::sleep(LOOK);
    }
    Ok(())
}

/// If one of Claude's own screens, like the one behind /usage, stands where the input line was.
pub fn panel(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let edge = lines.iter().rposition(|l| l.trim_start().starts_with("▔▔▔▔▔"));
    edge.is_some_and(|at| !lines[at..].iter().any(|l| l.starts_with('❯')))
}

/// Several keys in a row that depend on what the screen shows, with nobody else typing in between.
pub fn drive<T>(id: &str, dir: &str, run: impl FnOnce(&Term) -> Result<T, Fail>) -> Result<T, Fail> {
    let term = open(id, dir, SIZE, false)?;
    let _turn = held(&term.turn);
    term.wait_ready()?;
    run(&term)
}

/// Empties the input line and runs one command in it. Enter only once the command stands there: a busy computer
/// hands both to Claude at the same time, and that reads as a pasted line break.
pub fn command(term: &Term, text: &str) -> Result<(), Fail> {
    empty(term)?;
    term.press(text)?;
    term.see(TAKEN, |s| (input(s) == Some(text)).then_some(()))
        .ok_or_else(|| Fail::new("Claude takes no commands right now"))?;
    thread::sleep(PASTE_REST);
    term.press("\r")?;
    // Claude can miss the Enter while it starts.
    if term.see(GOES, |s| (boxed(s).as_deref() != Some(text)).then_some(())).is_none() {
        term.press("\r")?;
    }
    Ok(())
}

/// Single keys: numbers for a question on the screen, Escape to stop the running turn. Two at once would read as text.
pub fn press(id: &str, dir: &str, keys: &[&str]) -> Result<(), Fail> {
    let term = open(id, dir, SIZE, false)?;
    let _turn = held(&term.turn);
    term.wait_ready()?;
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            thread::sleep(PASTE_REST);
        }
        term.write(key.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_of_a_line_stays_one_word() {
        assert_eq!(quoted("a b"), r#""a b""#);
        assert_eq!(quoted(r#"{"a":true}"#), r#""{\"a\":true}""#);
        assert_eq!(quoted(r#"C:\x\"#), r#""C:\x\\""#);
    }

    #[test]
    fn a_cut_letter_waits_for_its_rest() {
        let text = "für".as_bytes();
        assert_eq!(whole(&text[..2]), 1);
        assert_eq!(whole(text), 4);
        assert_eq!(whole(b"a\xff\xfeb"), 4);
    }

    #[test]
    fn a_session_at_work_has_taken_the_text() {
        let list = serde_json::json!([{"id": "a", "status": "busy"}, {"id": "b", "status": "idle"}, {"id": "c"}]);
        assert!(at_work(&list, "a") && !at_work(&list, "b") && !at_work(&list, "c") && !at_work(&list, "d"));
    }

    #[cfg(windows)]
    #[test]
    fn another_program_gets_a_terminal_with_its_own_settings() {
        let more = [("WISPLY_TERM_TEST".to_string(), "it works".to_string())];
        let term = open_line("ai-test-term", "cmd.exe /d /c echo %WISPLY_TERM_TEST%", (80, 20), &more).unwrap();
        let (mut all, mut at) = (String::new(), 0);
        for _ in 0..20 {
            let (new, to, ended) = term.read(at, Duration::from_secs(1));
            all.push_str(&new);
            at = to;
            if ended {
                break;
            }
        }
        assert!(all.contains("it works"), "{all}");
        close("ai-test-term");
    }

    #[cfg(windows)]
    #[test]
    fn an_install_is_known_as_long_as_it_runs() {
        let term = open_line("ai-update-test", "cmd.exe /d /c ping -n 3 127.0.0.1", (80, 20), &[]).unwrap();
        assert_eq!(installs("test").as_deref(), Some("ai-update-test"));
        assert!(held(&term.buf).keep == INSTALLS && installs("other").is_none());
        let t0 = Instant::now();
        while installs("test").is_some() && t0.elapsed() < Duration::from_secs(90) {
            thread::sleep(Duration::from_millis(100));
        }
        assert!(installs("test").is_none(), "it is over");
    }

    #[test]
    fn a_text_goes_in_line_by_line() {
        assert_eq!(keyed("a\n\nb"), "\x1b[200~a\x1b[201~\n\n\x1b[200~b\x1b[201~");
        let long = keyed(&"ä".repeat(PASTE_MAX + 1));
        assert_eq!(long.matches("\x1b[200~").count(), 2);
        assert!(long.ends_with("\x1b[200~ä\x1b[201~"));
    }

    #[test]
    fn the_input_box_shows_if_the_text_went_to_claude() {
        let with = |text: &str| format!("❯ old\n● Hi\n\n────────\n{text}\n────────\n  main | 27%\n  ⏵⏵ auto mode on");
        assert_eq!(boxed(&with("❯ one\n  two")).as_deref(), Some("one\n  two"));
        assert_eq!(boxed(&with("❯\u{a0}")).as_deref(), Some(""));
        assert_eq!(boxed("❯ old\n● Hi\n▔▔▔▔▔▔▔▔\n  Select model\n  ❯ 1. Opus"), None);
        assert!(left(&with("❯ "), "one\n  two") && left(&with("❯ Try \"fix it\""), "one"));
        // Still there, half drawn, with a line break instead of sent, and with a question in its place.
        for still in ["❯ one", "❯ on", "❯ one\n  "] {
            assert!(!left(&with(still), "one"), "{still}");
        }
        assert!(!left("❯ one\n● Bash\n  Do you want to proceed?\n  ❯ 1. Yes", "one"));
    }

    #[test]
    fn only_text_is_typed_never_keys() {
        assert_eq!(typed(" a\r\nb\x1b[201~\x03 ").unwrap(), "a\nb[201~");
        assert!(typed(" \x1b ").is_err() && typed(&"x".repeat(TEXT_MAX + 1)).is_err());
        assert!(open("a b", "", SIZE, false).is_err());
    }
}
