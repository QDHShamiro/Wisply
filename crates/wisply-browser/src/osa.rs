//! The one way into the user's Safari: Apple's scripting. An `osascript` stays open and takes a line of JSON for every
//! step (js/safari-host.js), because each start of it costs over half a second.

use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const HOST: &str = include_str!("../js/safari-host.js");

/// `osascript` keeps every text that went through it. After this many bytes a new one takes over.
const HEAVY: usize = 48 << 20;

const NOT_ALLOWED: &str = "macOS does not let Wisply use Safari yet -> try: System Settings > Privacy & Security > \
     Automation, switch on Safari below Wisply there, then the same command";
const NO_SCRIPTING: &str = "Safari does not let Wisply work in pages yet -> try: Safari > Settings > Advanced, switch on \
     \"Show features for web developers\", then under Developer \"Allow JavaScript from Apple Events\", then the same command";
pub const ASKING: &str = "macOS asks on the screen whether Wisply may control Safari -> try: allow it there, then the \
     same command";

pub enum Fault {
    /// No answer: a dialog holds the page, or its own script runs on and on.
    Stuck,
    /// The `osascript` itself is gone.
    Ended,
    /// What Safari said instead, with its number.
    Said(String, i64),
}

impl Fault {
    /// The tab or its window is not where it was.
    pub fn moved(&self) -> bool {
        matches!(self, Fault::Said(_, -1719 | -1728))
    }

    pub fn words(&self) -> String {
        match self {
            Fault::Stuck => "Safari did not answer in time -> try: the same command again".into(),
            Fault::Ended => "the way into Safari closed -> try: the same command again".into(),
            Fault::Said(_, -1743) => NOT_ALLOWED.into(),
            Fault::Said(text, _) if text.contains("JavaScript from Apple Events") => NO_SCRIPTING.into(),
            Fault::Said(_, -600 | -609) => "Safari was closed -> try: wisply open <url>".into(),
            Fault::Said(text, code) => format!("Safari: {text} ({code}) -> try: the same command again"),
        }
    }
}

/// One line of JSON in plain ASCII, so the other side may cut it anywhere.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.extend(c.encode_utf16(&mut [0; 2]).iter().map(|unit| format!("\\u{unit:04x}")));
        }
    }
    out.push('\n');
    out
}

pub struct Osa {
    child: Child,
    to: ChildStdin,
    from: Receiver<String>,
    n: u64,
    moved: usize,
}

impl Osa {
    pub fn start() -> io::Result<Osa> {
        let mut child = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", HOST])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(to), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("no way to talk to it"));
        };
        let (tx, from) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(out).split(b'\n').map_while(Result::ok) {
                if tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                    return;
                }
            }
        });
        Ok(Osa { child, to, from, n: 0, moved: 0 })
    }

    pub fn heavy(&self) -> bool {
        self.moved > HEAVY
    }

    pub fn ask(&mut self, mut step: Value, wait: Duration) -> Result<Value, Fault> {
        self.n += 1;
        step["n"] = json!(self.n);
        let line = plain(&step.to_string());
        self.moved += line.len();
        self.to.write_all(line.as_bytes()).map_err(|_| Fault::Ended)?;
        let end = Instant::now() + wait;
        loop {
            let line = match self.from.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => return Err(Fault::Stuck),
                Err(RecvTimeoutError::Disconnected) => return Err(Fault::Ended),
            };
            self.moved += line.len();
            let Ok(mut told) = serde_json::from_str::<Value>(&line) else { continue };
            if told["n"] != json!(self.n) {
                continue;
            }
            return match told["error"].as_str() {
                Some(e) => Err(Fault::Said(e.into(), told["code"].as_i64().unwrap_or(0))),
                None => Ok(told["ok"].take()),
            };
        }
    }
}

impl Drop for Osa {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_goes_out_as_one_plain_line() {
        assert_eq!(plain("{\"s\":\"ä €\"}"), "{\"s\":\"\\u00e4 \\u20ac\"}\n");
        assert_eq!(plain("😀"), "\\ud83d\\ude00\n");
    }

    #[test]
    fn what_is_missing_is_named_with_the_place_to_switch_it_on() {
        assert!(
            Fault::Said("Not authorized to send Apple events to Safari.".into(), -1743).words().contains("Automation")
        );
        let said = "You must enable 'Allow JavaScript from Apple Events' in the Developer section of Safari Settings";
        assert!(Fault::Said(said.into(), 8).words().contains("under Developer"));
        assert!(Fault::Said("weird".into(), 3).words().contains("-> try: "));
    }
}
