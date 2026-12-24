mod cargo;
pub(in crate::daemon) mod code;
mod live;
mod log;
mod memory;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, fs};

use wisply_core::Call;
use wisply_squeeze::commas;

use super::super::ctx::Ctx;
use super::super::media::tools;
use super::super::{Daemon, VERSION};
use super::bench::tokens;
use super::{argv, once};

const TOOL_WAIT: Duration = Duration::from_secs(90);
const TIE: f64 = 0.05;
const HOW: usize = 44;
const LOST_SHOWN: usize = 2;
const EXTS: &[&str] = if cfg!(windows) { &["exe", "cmd", "bat"] } else { &[""] };
const FOOT: &str = "ms: wisply answers from its running daemon, the other tools start a process for each call. \
                    Tools that are not installed on this computer are left out.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Hand,
    Wisply,
    Tool,
}

pub struct Fact {
    any: Vec<String>,
}

impl Fact {
    pub fn text(text: &str) -> Fact {
        Fact { any: vec![text.to_string()] }
    }

    pub fn place(file: &str, line: usize) -> Fact {
        Fact {
            any: vec![
                format!("{file}:{line}"),
                format!("{file} L{line}"),
                format!("{file}#L{line}"),
                format!("{file}, line {line}"),
            ],
        }
    }
}

pub fn said(d: &Daemon, ctx: &mut Ctx, words: &[&str]) -> Result<(String, u128), String> {
    let t = Instant::now();
    let (out, failed) = once(d, ctx, &argv(words));
    if failed { Err(out.trim_start_matches("err: ").to_string()) } else { Ok((out, t.elapsed().as_millis())) }
}

fn has(text: &str, needle: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit();
    let whole = needle.ends_with(digit);
    text.match_indices(needle).any(|(at, m)| !whole || !text[at + m.len()..].starts_with(digit))
}

pub fn lost(facts: &[Fact], text: &str) -> Vec<String> {
    facts.iter().filter(|f| !f.any.iter().any(|a| has(text, a))).map(|f| f.any[0].clone()).collect()
}

pub struct Row {
    pub side: Side,
    pub who: String,
    pub how: String,
    pub tokens: usize,
    pub ms: Option<u128>,
    pub kept: Option<usize>,
    pub lost: Vec<String>,
}

impl Row {
    fn read(side: Side, who: &str, how: &str, text: &str, ms: Option<u128>, facts: &[Fact]) -> Row {
        let lost = lost(facts, text);
        let kept = Some(facts.len() - lost.len());
        Row { side, who: who.into(), how: how.into(), tokens: tokens(text), ms, kept, lost }
    }

    pub fn hand(how: &str, text: &str, facts: &[Fact]) -> Row {
        Row::read(Side::Hand, "by hand", how, text, None, facts)
    }

    pub fn wisply(how: &str, text: &str, ms: u128, facts: &[Fact]) -> Row {
        Row::read(Side::Wisply, "wisply", how, text, Some(ms), facts)
    }

    pub fn fixed(how: &str, tokens: usize) -> Row {
        Row { side: Side::Hand, who: "by hand".into(), how: how.into(), tokens, ms: None, kept: None, lost: Vec::new() }
    }
}

pub struct Tool {
    pub name: &'static str,
    pub version: String,
    exe: PathBuf,
}

impl Tool {
    pub fn find(name: &'static str, alone: bool) -> Option<Tool> {
        if alone {
            return None;
        }
        let path = env::var_os("PATH")?;
        let exe = env::split_paths(&path)
            .flat_map(|dir| EXTS.iter().map(move |ext| dir.join(name).with_extension(ext)))
            .find(|p| p.is_file())?;
        let mut tool = Tool { name, version: String::new(), exe };
        let (said, _) = tool.run(&["--version"], None)?;
        let digit = |c: char| c.is_ascii_digit();
        tool.version = said.split_whitespace().find(|w| w.starts_with(digit)).unwrap_or_default().to_string();
        Some(tool)
    }

    pub fn command(&self, args: &[&str], cwd: Option<&Path>) -> Command {
        let mut cmd = Command::new(&self.exe);
        cmd.args(args);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        cmd
    }

    pub fn run(&self, args: &[&str], cwd: Option<&Path>) -> Option<(String, u128)> {
        ran(self.command(args, cwd))
    }

    pub fn row(&self, how: &str, args: &[&str], cwd: Option<&Path>, facts: &[Fact]) -> Option<Row> {
        self.row_of(how, self.command(args, cwd), facts)
    }

    pub fn row_of(&self, how: &str, cmd: Command, facts: &[Fact]) -> Option<Row> {
        let (out, ms) = ran(cmd)?;
        self.told(how, &out, ms, facts)
    }

    pub fn told(&self, how: &str, out: &str, ms: u128, facts: &[Fact]) -> Option<Row> {
        let out = out.trim();
        (!out.is_empty()).then(|| Row::read(Side::Tool, self.name, how, out, Some(ms), facts))
    }

    pub fn untimed(&self, how: &str, cmd: Command, facts: &[Fact]) -> Option<Row> {
        self.row_of(how, cmd, facts).map(|row| Row { ms: None, ..row })
    }
}

fn ran(cmd: Command) -> Option<(String, u128)> {
    let t = Instant::now();
    let ran = tools::run_cmd(cmd, TOOL_WAIT).ok()?;
    let ms = t.elapsed().as_millis();
    (ran.ok || !ran.out.trim().is_empty()).then(|| (format!("{}{}", ran.out, ran.err), ms))
}

pub struct Job {
    pub name: &'static str,
    pub input: String,
    pub facts: usize,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
    pub skipped: Option<String>,
}

impl Job {
    pub fn new(name: &'static str, input: impl Into<String>, facts: usize) -> Job {
        Job { name, input: input.into(), facts, rows: Vec::new(), notes: Vec::new(), skipped: None }
    }

    pub fn skip(name: &'static str, why: impl Into<String>) -> Job {
        Job { skipped: Some(why.into()), ..Job::new(name, "", 0) }
    }
}

fn change(new: usize, old: usize) -> String {
    let percent = ((new as f64 / old.max(1) as f64 - 1.0) * 100.0).round() as i64;
    format!("{:+}%", if new > 0 { percent.max(-99) } else { percent })
}

fn facts_of(n: usize) -> String {
    format!("{n} fact{}", if n == 1 { "" } else { "s" })
}

fn against(w: &Row, have: usize, others: &[&Row], facts: usize) -> Option<String> {
    let most = others.iter().filter_map(|r| r.kept).max()?;
    let best = others.iter().filter(|r| r.kept == Some(most)).min_by_key(|r| r.tokens)?;
    if most > have {
        return Some(format!("{} keeps more facts ({most}/{facts} against {have}/{facts})", best.how));
    }
    if most < have && best.tokens < w.tokens {
        return Some(format!(
            "keeps more facts than {} ({have}/{facts} against {most}/{facts}), {} is shorter ({} against {} tokens)",
            best.how, best.how, best.tokens, w.tokens
        ));
    }
    if most < have {
        return Some(format!(
            "better than {}: {} tokens and {have}/{facts} facts against {most}/{facts}",
            best.how,
            change(w.tokens, best.tokens)
        ));
    }
    let lossy: Vec<&str> =
        others.iter().filter(|r| r.kept.unwrap_or(0) < have && r.tokens < w.tokens).map(|r| r.how.as_str()).collect();
    let tail =
        if lossy.is_empty() { String::new() } else { format!(" (shorter, but facts are lost: {})", lossy.join(", ")) };
    let gap = (w.tokens as f64 - best.tokens as f64) / best.tokens.max(1) as f64;
    let said = if gap.abs() <= TIE {
        format!("equally good as {} ({} against {} tokens, same facts)", best.how, w.tokens, best.tokens)
    } else if gap < 0.0 {
        format!("better than {}: {} tokens with the same facts", best.how, change(w.tokens, best.tokens))
    } else {
        format!("{} is shorter: {} against {} tokens with the same facts", best.how, best.tokens, w.tokens)
    };
    Some(said + &tail)
}

fn by_hand(job: &Job) -> Option<&Row> {
    let full = |r: &&Row| r.kept.unwrap_or(job.facts);
    let hands = || job.rows.iter().filter(|r| r.side == Side::Hand);
    let most = hands().map(|r| full(&r)).max()?;
    hands().filter(|r| full(r) == most).min_by_key(|r| r.tokens)
}

pub fn verdict(job: &Job) -> Option<String> {
    let w = job.rows.iter().find(|r| r.side == Side::Wisply)?;
    let hand = by_hand(job)?;
    let mut parts = vec![format!("{} tokens against by hand", change(w.tokens, hand.tokens))];
    let have = w.kept.unwrap_or(job.facts);
    if have < job.facts {
        parts.push(format!("wisply keeps {have} of {} facts", job.facts));
    }
    let others: Vec<&Row> = job.rows.iter().filter(|r| r.side == Side::Tool).collect();
    parts.extend(against(w, have, &others, job.facts));
    Some(parts.join(", "))
}

fn share(row: &Row, facts: usize) -> String {
    match row.kept {
        _ if facts == 0 => String::new(),
        Some(k) => format!("{k}/{facts} facts"),
        None => "-".into(),
    }
}

fn line(row: &Row, facts: usize) -> String {
    let ms = match row.ms {
        None => "-".to_string(),
        Some(0) => "<1 ms".to_string(),
        Some(ms) => format!("{ms} ms"),
    };
    let lost = if row.lost.is_empty() || row.lost.len() > LOST_SHOWN {
        String::new()
    } else {
        format!(", lost: {}", row.lost.join(", "))
    };
    let kept = share(row, facts);
    let text = format!("  {:<8} {:<HOW$} {:>7} tok {ms:>9}  {kept}{lost}", row.who, row.how, commas(row.tokens));
    text.trim_end().to_string()
}

fn text(jobs: &[Job]) -> String {
    let mut out = vec![format!(
        "wisply bench stack: one tool against a stack of single-purpose tools (wisply {VERSION}, 4 characters count as one token)"
    )];
    for job in jobs {
        out.push(String::new());
        if let Some(why) = &job.skipped {
            out.push(format!("{}: skipped ({why})", job.name));
            continue;
        }
        let facts =
            if job.facts == 0 { String::new() } else { format!(", {} the answer must keep", facts_of(job.facts)) };
        out.push(format!("{}: {}{facts}", job.name, job.input));
        out.extend(job.rows.iter().map(|r| line(r, job.facts)));
        out.extend(verdict(job).map(|v| format!("  result: {v}")));
        out.extend(job.notes.iter().map(|n| format!("  note: {n}")));
    }
    out.push(String::new());
    out.push(FOOT.into());
    out.join("\n")
}

fn cell(row: &Row, facts: usize) -> String {
    let kept = row.kept.filter(|_| facts > 0).map_or(String::new(), |k| format!(" ({k}/{facts})"));
    format!("{}{kept}", commas(row.tokens))
}

fn markdown(jobs: &[Job]) -> String {
    let mut out = vec![
        "| Job | By hand | Wisply | Single-purpose tool | Result |".to_string(),
        "|---|---:|---:|---|---|".to_string(),
    ];
    for job in jobs.iter().filter(|j| j.skipped.is_none()) {
        let of = |side: Side| job.rows.iter().filter(move |r| r.side == side);
        let hand = by_hand(job).map_or("-".to_string(), |r| cell(r, job.facts));
        let own = of(Side::Wisply).next().map_or("-".to_string(), |r| format!("**{}**", cell(r, job.facts)));
        let others: Vec<String> = of(Side::Tool).map(|r| format!("`{}`: {}", r.how, cell(r, job.facts))).collect();
        let others = if others.is_empty() { "-".to_string() } else { others.join("<br>") };
        let result = verdict(job).unwrap_or_default().replace('<', "&lt;").replace('>', "&gt;");
        out.push(format!("| {} | {hand} | {own} | {others} | {result} |", job.name));
    }
    out.join("\n")
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> String {
    let alone = c.on("alone");
    let base = d.home.join("bench").join("stack");
    let _ = fs::remove_dir_all(&base);
    let _ = fs::create_dir_all(&base);
    let mut jobs = vec![log::job(d, ctx, &base, alone), cargo::job(d, ctx, &base, alone)];
    jobs.extend(code::jobs(d, &base, alone));
    jobs.push(memory::job(&base));
    jobs.extend(live::browser(d, ctx));
    jobs.push(live::research(d, ctx, c.on("net")));
    if c.on("md") { markdown(&jobs) } else { text(&jobs) }
}
