mod blocks;
mod focus;
mod grep;
mod html;
mod json;
mod log;
#[cfg(test)]
mod oracle;
mod pat;
mod short;
mod text;
mod tool;
mod web;

use log::Log;
use short::Hits;

pub use focus::{FOCUS_CAP, FOCUS_FROM, Focused, fitting, focus, terms};
pub use text::commas;
pub use tool::{apply, extract, squeeze_tool};

const MIN_LINES: usize = 60;
const MIN_CHARS: usize = 4000;
pub const SHORT_CHARS: usize = 1200;
const WEB_CHARS: usize = 1500;
const MID_CHARS: usize = 2000;
const MID_GAIN: usize = 25;
const MIN_GAIN: usize = 20;
/// A command's output up to this size stays whole: one more look at it costs more than any cut saves.
const WHOLE_CHARS: usize = 10_000;
/// A text, a table or the hits of a search stay whole up to here: the agent reads them, a log it only scans.
const TEXT_CHARS: usize = 20_000;
/// A bigger output loses lines only for this much.
const PAYS_CHARS: usize = 4000;
/// What stays of a longer list of hits.
const HITS_CHARS: usize = 12_000;
/// A page read as text keeps this much; the rest is in the full file.
const PAGE_CHARS: usize = 8000;

pub struct Squeezed {
    pub plain: String,
    pub body: String,
    pub lines_in: usize,
    pub lines_out: usize,
    pub chars_in: usize,
    pub chars_out: usize,
    pub json: bool,
}

pub fn clean(text: &str) -> String {
    log::lines(&pat::strip_ansi(text)).join("\n")
}

pub fn decode(raw: &[u8]) -> String {
    if raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff") {
        let le = raw.starts_with(b"\xff\xfe");
        let units: Vec<u16> = raw[2..]
            .chunks(2)
            .map(|c| match c {
                [a, b] if le => u16::from_le_bytes([*a, *b]),
                [a, b] => u16::from_be_bytes([*a, *b]),
                _ => 0xFFFD,
            })
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw)).into_owned()
}

pub fn read_limited(mut from: impl std::io::Read, max: usize) -> Vec<u8> {
    let keep = max / 2;
    let (mut head, mut data, mut dropped) = (None::<Vec<u8>>, Vec::new(), 0usize);
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let n = match from.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        data.extend_from_slice(&chunk[..n]);
        if head.is_none() && data.len() > keep {
            head = Some(data[..keep].to_vec());
            data.drain(..keep);
        } else if head.is_some() && data.len() > keep {
            let extra = data.len() - keep;
            dropped += extra;
            data.drain(..extra);
        }
    }
    let Some(mut out) = head else { return data };
    if dropped > 0 {
        out.extend(format!("\n... {} MB in the middle not read\n", dropped / 1_000_000).bytes());
    }
    out.extend(data);
    out
}

fn measure(lines: &[&str], out: Vec<String>, json: bool) -> Squeezed {
    let (plain, body) = (lines.join("\n"), out.join("\n"));
    let (chars_in, chars_out) = (text::len(&plain), text::len(&body));
    Squeezed { lines_in: lines.len(), lines_out: out.len(), chars_in, chars_out, json, body, plain }
}

fn worth(s: &Squeezed) -> bool {
    s.chars_out * 100 <= s.chars_in * (100 - MIN_GAIN)
}

/// Leaving out less than this is no gain: one more look at the full text costs more.
fn pays(s: &Squeezed) -> bool {
    s.chars_out + PAYS_CHARS <= s.chars_in
}

fn finish(lines: &[&str], out: Vec<String>, json: bool) -> Option<Squeezed> {
    Some(measure(lines, out, json)).filter(worth)
}

fn size<S: AsRef<str>>(lines: &[S]) -> usize {
    lines.iter().map(|l| text::len(l.as_ref())).sum::<usize>() + lines.len().saturating_sub(1)
}

/// A web page as its text, None for every other output.
fn page(stripped: &str, chars: usize) -> Option<Vec<String>> {
    (chars >= SHORT_CHARS && html::page(stripped))
        .then(|| text::fit(html::text(stripped), PAGE_CHARS, "lines of the page"))
}

/// The output of a shell command. Colours, progress and repeats always go. More is left out only from
/// `WHOLE_CHARS` on, of a text or the hits of a search only from `TEXT_CHARS` on, and of a download never.
/// The error says why an output stays whole.
pub fn squeeze_command(text: &str, download: bool) -> Result<Squeezed, &'static str> {
    let stripped = pat::strip_ansi(text);
    let all = log::lines(&stripped);
    if let Some(s) = page(&stripped, size(&all)).and_then(|out| finish(&all, out, false)).filter(pays) {
        return Ok(s);
    }
    let hits = Hits::of(&all);
    let folded = if download || hits.is_some() { None } else { blocks::fold(&all) };
    let log = folded.as_ref().map_or_else(|| Log::new(&all), |f| Log::folded(f));
    let whole = hits.as_ref().map_or_else(|| log.tidy(), Hits::whole);
    let chars = size(&whole);
    let why = if chars < WHOLE_CHARS {
        "small gain"
    } else {
        match shorter(&all, chars, download, &log, hits.as_ref()) {
            Ok(s) if s.chars_out + PAYS_CHARS <= chars => return Ok(s),
            Ok(_) => "small gain",
            Err(why) => why,
        }
    };
    let s = Squeezed { chars_in: text::len(text), ..measure(&all, whole, false) };
    if worth(&s) { Ok(s) } else { Err(why) }
}

/// The telling part of a long output, or the reason why all of it counts. `chars`: its size without repeats.
fn shorter(
    lines: &[&str],
    chars: usize,
    download: bool,
    log: &Log,
    hits: Option<&Hits>,
) -> Result<Squeezed, &'static str> {
    if let Some((obj, rows)) = json::parse(&lines.join("\n")) {
        return Ok(measure(lines, json::squeeze(&obj, rows), true));
    }
    if download {
        return Err("download");
    }
    let around = if hits.is_none() && !log.is_folded() { grep::context(lines) } else { None };
    let read = hits.is_some() || around.is_some() || log.varied();
    if read && chars < TEXT_CHARS {
        return Err("text");
    }
    let out = match (hits, around) {
        (Some(hits), _) => hits.fit(HITS_CHARS),
        (None, Some(around)) => text::fit(around, HITS_CHARS, "lines"),
        (None, None) if read => log.ends(),
        (None, None) => log.squeeze(true),
    };
    Ok(measure(lines, out, false))
}

pub fn squeeze(text: &str) -> Option<Squeezed> {
    let stripped = pat::strip_ansi(text);
    let lines = log::lines(&stripped);
    let chars = size(&lines);
    if let Some(out) = page(&stripped, chars) {
        return finish(&lines, out, false);
    }
    if chars >= SHORT_CHARS
        && let Some(kept) = grep::context(&lines)
    {
        return finish(&lines, kept, false);
    }
    if chars >= SHORT_CHARS
        && let Some(folded) = blocks::fold(&lines)
    {
        let log = Log::folded(&folded);
        let out = if folded.len() <= MIN_LINES { log.tidy() } else { log.squeeze(false) };
        if let Some(s) = finish(&lines, out, false) {
            return Some(s);
        }
    }
    if lines.len() <= MIN_LINES && chars <= MIN_CHARS {
        if chars < SHORT_CHARS && lines.iter().all(|l| text::len(l) <= short::WIDE_CHARS) {
            return None;
        }
        let (tight, grouped) = short::tighten(&lines);
        if chars > MID_CHARS && !grouped {
            let folded = log::squeeze(&tight, false);
            if size(&folded) * 100 <= chars * (100 - MID_GAIN) {
                return finish(&lines, folded, false);
            }
        }
        return finish(&lines, tight, false);
    }
    let (mut out, json) = match json::parse(&lines.join("\n")) {
        Some((obj, rows)) => (json::squeeze(&obj, rows), true),
        None => (log::squeeze(&lines, false), false),
    };
    if !json && let Some(mut grouped) = short::grep(&lines) {
        if grouped.len() > MIN_LINES {
            grouped = log::squeeze(&grouped, false);
        }
        if size(&grouped) < size(&out) {
            out = grouped;
        }
    }
    finish(&lines, out, json)
}

pub fn squeeze_web(text: &str) -> Option<Squeezed> {
    let stripped = pat::strip_ansi(text);
    let lines = log::lines(&stripped);
    if size(&lines) < WEB_CHARS {
        return None;
    }
    finish(&lines, web::web(&lines), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_input_keeps_head_and_tail() {
        let raw: Vec<u8> = (0..30u8).flat_map(|i| [b'a' + i % 26; 10]).collect();
        let got = read_limited(&raw[..], 100);
        assert_eq!(&got[..50], &raw[..50]);
        assert!(got.ends_with(&raw[250..]));
        assert_eq!(read_limited(&raw[..40], 100), &raw[..40]);
        assert_eq!(decode(b"\xef\xbb\xbfhi"), "hi");
        assert_eq!(decode(b"\xff\xfeh\0i\0"), "hi");
    }

    #[test]
    fn small_outputs_stay_as_they_are() {
        assert!(squeeze("one\ntwo").is_none());
        assert!(squeeze(&"x".repeat(300)).is_none());
        assert!(squeeze(&format!("{}\n", "word ".repeat(40)).repeat(5)).is_none());
        assert!(squeeze("git status\non branch main\nnothing to commit").is_none());
        assert!(squeeze(&"ok\n".repeat(61)).is_some());
    }

    #[test]
    fn an_error_that_repeats_is_shown_once_by_squeeze_too() {
        let one = |port: u32| {
            format!(
                "----\nException from ('127.0.0.1', {port})\nTraceback:\n  File \"server.py\", line 697, in go\n    self.handle()\nConnectionResetError: [WinError 10054] closed\n"
            )
        };
        let s = squeeze(&(59200..59240).map(one).collect::<String>()).unwrap();
        assert_eq!(s.body.matches("ConnectionResetError").count(), 1, "{}", s.body);
        assert!(s.body.contains("39 more times") && s.body.contains("59239"), "{}", s.body);
    }

    #[test]
    fn command_tables_stay_whole_and_grep_still_squeezes() {
        let text = (0..70).map(|i| format!("{} weight {}", word(i), i * 7)).collect::<Vec<_>>().join("\n");
        assert!(squeeze_command(&text, false).is_err());
        assert!(squeeze(&text).is_some());
        assert!(squeeze_command(&"ok fine\n".repeat(500), false).is_ok());
    }

    /// Another word for every number.
    fn word(i: usize) -> String {
        ((b'a' + (i % 26) as u8) as char).to_string().repeat(1 + i / 26)
    }

    /// Lines that all begin differently, about 60 characters each.
    fn prose(n: usize) -> String {
        (0..n).map(|i| format!("{} says {}", word(i), "so and so,".repeat(5))).collect::<Vec<_>>().join("\n")
    }

    fn steps(n: usize) -> String {
        (0..n).map(|i| format!("step {i} done in {} ms", i % 17)).collect::<Vec<_>>().join("\n")
    }

    fn why(text: &str, download: bool) -> &'static str {
        squeeze_command(text, download).err().expect("stays whole")
    }

    #[test]
    fn a_command_loses_lines_only_when_that_pays() {
        assert!(squeeze(&steps(150)).is_some_and(|s| s.body.contains("\n... ")));
        assert_eq!((why(&steps(150), false), why("one\ntwo", false)), ("small gain", "small gain"));
        let long = squeeze_command(&steps(600), false).expect("worth a cut");
        assert!(long.body.contains("\n... "), "{}", long.body);
    }

    #[test]
    fn a_text_stays_whole_until_it_is_really_long() {
        assert_eq!(why(&prose(250), false), "text");
        let long = squeeze_command(&prose(700), false).expect("too long");
        assert!(long.body.contains("left out (see the full file)\n"), "{}", long.body);
        assert!((10_000..13_000).contains(&long.chars_out), "{}", long.chars_out);
        let minified = format!("var a=[{}];", "x(1),".repeat(9000));
        let line = squeeze_command(&minified, false).expect("nobody reads such a line").body;
        assert!(line.starts_with("var a=[x(1),") && (1900..2100).contains(&line.len()), "{}", line.len());
    }

    #[test]
    fn every_hit_of_a_search_stays_until_the_list_is_really_long() {
        let hits =
            |n: usize| (0..n).map(|i| format!("crates/app/src/f{}.rs:{i}:    let value_{i} = compute({i});", i / 10));
        let all = squeeze_command(&hits(350).collect::<Vec<_>>().join("\n"), false).expect("grouped by file").body;
        assert!(hits(350).all(|h| all.contains(h.rsplit(':').next().expect("the text"))), "{all}");
        assert!(!all.contains(" more"), "{all}");
        let long = squeeze_command(&hits(1000).collect::<Vec<_>>().join("\n"), false).expect("too long");
        assert!(long.body.contains(" more hits in ") && long.chars_out < HITS_CHARS + 100, "{}", long.body);
    }

    #[test]
    fn a_search_with_context_loses_it_only_when_the_output_is_really_long() {
        let around = |n: usize| {
            let line =
                |i| if i % 10 == 5 { format!("{i}:the hit {i}") } else { format!("{i}-the lines around it {i}") };
            (1..=n).map(line).collect::<Vec<_>>().join("\n")
        };
        assert_eq!((why(&around(300), false), why(&around(600), false)), ("small gain", "text"));
        let long = squeeze_command(&around(1200), false).expect("too long").body;
        assert!(long.contains("\n1195:the hit 1195\n1196-the lines") && !long.contains("\n1194-"), "{long}");
    }

    #[test]
    fn a_small_output_is_still_shortened_without_loss() {
        let odd: Vec<String> = (0..30).map(|i| format!("{} {}", "word".repeat(1 + i % 7), "x".repeat(i + 1))).collect();
        let red = odd.iter().map(|l| format!("\u{1b}[38;5;196m{l}\u{1b}[0m")).collect::<Vec<_>>().join("\n");
        assert_eq!(squeeze_command(&red, false).expect("colours go").body, odd.join("\n"));
        let same = format!("start\n{}end", "ok fine, nothing to do\n".repeat(80));
        let s = squeeze_command(&same, false).expect("repeats go");
        assert_eq!(s.body, "start\nok fine, nothing to do (x80)\nend");
        let hits: Vec<String> =
            (1..=30).map(|i| format!("crates/app/src/long/path/main.rs:{i}:let v{i} = 1;")).collect();
        let s = squeeze_command(&hits.join("\n"), false).expect("grep hits are grouped");
        assert!(s.body.starts_with("crates/app/src/long/path/main.rs (30)\n  1:let v1 = 1;"), "{}", s.body);
        assert_eq!(s.lines_out, 31);
    }

    #[test]
    fn a_download_keeps_its_text_but_json_and_pages_are_cut() {
        assert_eq!(why(&steps(600), true), "download");
        let rows: Vec<String> =
            (0..300).map(|i| format!("{{\"id\": {i}, \"name\": \"row {i}\", \"ok\": true}}")).collect();
        let json = squeeze_command(&format!("[{}]", rows.join(",\n")), true).expect("json is cut");
        assert!(json.json && json.body.contains("300 items"), "{}", json.body);
    }

    #[test]
    fn a_cut_that_saves_under_a_fifth_is_not_worth_its_header() {
        let lines: Vec<String> = (0..10).map(|i| format!("line {i} of the output")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        assert!(finish(&refs, lines[..9].to_vec(), false).is_none());
        assert!(finish(&refs, lines[..8].to_vec(), false).is_some());
    }

    #[test]
    fn reports_sizes_of_both_sides() {
        let text = (0..500).map(|i| format!("row {i} fine")).collect::<Vec<_>>().join("\n") + "\n";
        let s = squeeze(&text).expect("squeezed");
        assert_eq!((s.lines_in, s.chars_in, s.json), (500, text.chars().count() - 1, false));
        assert_eq!((s.lines_out, s.chars_out), (s.body.lines().count(), s.body.chars().count()));
        assert!(s.chars_out < s.chars_in);
    }
}
