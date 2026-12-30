use std::io::IsTerminal;
use std::path::Path;

use super::{backup, doubles};
use crate::client::ask;
use crate::daemon::memory::embed::{Search, search_mode};
use crate::daemon::{config, lean, local::fill};

/// Names in the backup of what setup did besides changing files.
pub const SEARCH: &str = "search";
pub const PHONE: &str = "phone";
const NAMES: usize = 6;

/// What a full setup does on top of installing: saves tokens, loads the search by meaning, pairs a phone.
#[derive(Default)]
pub struct Extras {
    lines: Vec<String>,
    pub did: Vec<&'static str>,
}

fn counted(n: usize, group: &str) -> String {
    if group == lean::MEMORY {
        return "the memory of Claude Code".to_string();
    }
    let one = group.trim_end_matches('s');
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

fn saved(groups: &[(&str, usize)]) -> String {
    let (tuned, unused): (Vec<_>, Vec<_>) = groups.iter().partition(|(group, _)| lean::TUNED.contains(group));
    let mut parts = Vec::new();
    if !unused.is_empty() {
        let list: Vec<String> = unused.iter().map(|(group, n)| counted(*n, group)).collect();
        parts.push(format!("{} nobody used for 14 days left out of every request", list.join(", ")));
    }
    if !tuned.is_empty() {
        let list: Vec<&str> = tuned.iter().map(|(group, _)| *group).collect();
        parts.push(format!("{} set to what your sessions need", list.join(", ")));
    }
    if parts.is_empty() {
        return "saving: nothing unused to take out (wisply lean shows what else saves tokens)".to_string();
    }
    format!("saving: {} (back: wisply lean undo; more: wisply lean)", parts.join("; "))
}

/// The value behind `key: ` in the answer of `wisply mobile pair`.
fn part<'a>(out: &'a str, key: &str) -> Option<&'a str> {
    out.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(": ")).map(str::trim)
}

impl Extras {
    pub fn save(&mut self, home: &Path, all: bool) {
        self.lines.push(match lean::save(home, all) {
            Ok(groups) => saved(&groups),
            Err(why) => format!("saving: skipped ({why}) -> wisply lean"),
        });
    }

    pub fn search(&mut self, home: &Path) {
        let line = match search_mode(home) {
            Search::Meaning(_) | Search::Paused(_) => "by meaning, on already".to_string(),
            Search::Words(_) if fill::wanted(home) => "by meaning, its model still loads".to_string(),
            Search::Words(_) => match fill::unfit(home) {
                Some(why) => format!("by words, the one by meaning {why}"),
                None => match fill::want(home) {
                    Ok(()) => {
                        self.did.push(SEARCH);
                        format!(
                            "by meaning, its model loads in the background now ({} MB, never during a game; wisply local status)",
                            fill::missing_mb(home)
                        )
                    }
                    Err(why) => format!("by words ({why})"),
                },
            },
        };
        self.lines.push(format!("search: {line}"));
    }

    pub fn phone(&mut self, home: &Path) {
        let reach = ask(home, &["mobile", "reach"]).map(|(code, out)| if code == 0 { out } else { String::new() });
        let reach = reach.unwrap_or_default();
        let line = match reach.trim().split_once(' ').unwrap_or((reach.trim(), "")) {
            ("paired", names) => format!("paired already ({names})"),
            ("refused", _) => "off, as you set it (on: wisply mobile pair)".to_string(),
            ("ready", was) => match self.pair(home) {
                Ok(line) => {
                    if was == "off" {
                        self.did.push(PHONE);
                    }
                    line
                }
                Err(why) => format!("not paired ({why}) -> wisply mobile pair"),
            },
            _ => "needs Tailscale (free) on this computer and the phone, then: wisply mobile pair".to_string(),
        };
        self.lines.push(format!("phone: {line}"));
    }

    /// The user said no: a phone that could reach this computer cannot any more.
    pub fn no_phone(&mut self, home: &Path) {
        if !config::on(&config::load(home), "phone_api") {
            return;
        }
        self.lines.push(match ask(home, &["mobile", "off"]) {
            Ok((0, _)) => "phone: off (on: wisply mobile pair)".to_string(),
            Ok((_, why)) | Err(why) => format!("phone: still on ({why}) -> wisply mobile off"),
        });
    }

    fn pair(&mut self, home: &Path) -> Result<String, String> {
        let (code, out) = ask(home, &["mobile", "pair", "--web"])?;
        let web = part(&out, "web").filter(|_| code == 0);
        let Some(web) = web else { return Err(out.lines().next().unwrap_or("no answer").to_string()) };
        if std::io::stdout().is_terminal() {
            let art = out.lines().filter(|l| l.contains(['█', '▀', '▄']));
            println!("{}", art.collect::<Vec<_>>().join("\n"));
        }
        let picture = part(&out, "picture").map(|p| format!("; QR code: {p}")).unwrap_or_default();
        Ok(format!("open {web} on it within 10 minutes, works once{picture}"))
    }

    pub fn doubles(&mut self) {
        let found = doubles::found();
        if found.is_empty() {
            return;
        }
        let names: Vec<String> = found.iter().take(NAMES).map(doubles::Double::shown).collect();
        self.lines.push(format!(
            "does the same as Wisply: {} -> only after a yes of the user: wisply setup --off {}",
            names.join(", "),
            found.iter().take(NAMES).map(doubles::Double::word).collect::<Vec<_>>().join(" ")
        ));
    }

    pub fn show(&self) {
        println!("set up besides:");
        for line in &self.lines {
            println!("  {line}");
        }
        println!("  all of it back: {}", backup::UNDO);
    }
}

/// Takes back what setup did besides changing files.
pub fn undo(home: &Path, did: &[String]) -> Vec<String> {
    let has = |what: &str| did.iter().any(|d| d == what);
    let mut lines = Vec::new();
    if has(SEARCH) && fill::drop_search(home) {
        lines.push("removed the model for the search by meaning".to_string());
    }
    if has(PHONE) {
        lines.push(match ask(home, &["mobile", "off"]) {
            Ok((0, _)) => "switched the access for phones off".to_string(),
            Ok((_, why)) | Err(why) => format!("phones can still reach this computer ({why}) -> wisply mobile off"),
        });
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saving_line_counts_each_group() {
        let line = saved(&[("skills", 14), ("connectors", 1)]);
        assert!(line.starts_with("saving: 14 skills, 1 connector nobody used"), "{line}");
        let line = saved(&[("helpers", 2), (lean::MEMORY, 1)]);
        assert!(line.starts_with("saving: 2 helpers, the memory of Claude Code nobody used"), "{line}");
        let line = saved(&[("skills", 2), ("effort", 1), ("cache", 1)]);
        assert!(line.contains("out of every request; effort, cache set to what"), "{line}");
        assert!(saved(&[]).starts_with("saving: nothing unused"));
    }

    #[test]
    fn the_web_link_and_the_picture_are_read_from_the_pairing() {
        let out = "pair \"phone\": scan this\n██▀▄\npicture: C:/x y/pair.png\nlink: wisply://pair?u=a&c=b\nweb: http://100.1.1.1:47841/#pair=b\nlistening on x";
        assert_eq!(part(out, "web"), Some("http://100.1.1.1:47841/#pair=b"));
        assert_eq!(part(out, "picture"), Some("C:/x y/pair.png"));
        assert_eq!(part("pair: no", "web"), None);
    }
}
