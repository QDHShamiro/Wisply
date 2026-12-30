use crate::pat;
use crate::text::{self, clip, head, is_space, rstrip, strip};
use std::cell::OnceCell;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

const HEAD: (usize, usize, usize) = (5, 10, 20);
const TAIL: (usize, usize, usize) = (10, 20, 10);
const AFTER: usize = 2;
const TRACE_LONG: usize = 12;
const TRACE_TIGHT: usize = 3;
const TRACE_SCAN: usize = 400;
const TRACE_FIRST: usize = 2;
const SAME: usize = 2;
const GAP_KEEP: usize = 2;
const SIMILAR_MIN: usize = 3;
const LINES: usize = 120;
const LINE_CHARS: usize = 300;
const KIND_CHARS: usize = 60;
const CUT_TAIL: usize = 20;
const DATA_SHARE: usize = 4;
const DATA_CHARS: usize = 6000;
/// What stays of a long text in one piece: its top and its end.
const TOP_CHARS: usize = 8000;
const END_CHARS: usize = 4000;
/// From this many lines on a log can show which of them are like no other.
const ODD_FROM: usize = 40;
/// More such lines than this are a text and not the exceptions of a log.
const ODD_MOST: usize = 8;
/// A longer line is a minified file or data: nobody reads it to its end.
const TEXT_LINE: usize = 2000;
/// Room for the errors from between the top and the end.
const ERROR_CHARS: usize = 3000;

pub(crate) fn lines(plain: &str) -> Vec<&str> {
    let mut out: Vec<&str> = plain
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let line =
                if line.contains('\r') { line.split('\r').rfind(|p| !strip(p).is_empty()).unwrap_or("") } else { line };
            rstrip(line)
        })
        .collect();
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out
}

#[cfg(test)]
pub(crate) fn clean(text: &str) -> Vec<String> {
    lines(&pat::strip_ansi(text)).into_iter().map(str::to_string).collect()
}

struct Line<'a> {
    raw: &'a str,
    body: &'a str,
    tmpl: OnceCell<String>,
    flow: bool,
    frame: bool,
    hot: bool,
    noise: bool,
    aside: bool,
    hint: bool,
    summary: bool,
}

fn template(s: &str) -> String {
    let nums = pat::numbers(s);
    let mut out = String::with_capacity(nums.len());
    for w in nums.split(is_space).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// The first three real words of a line. Sizes, dates and marks in front of a name do not make lines alike.
fn topic_into(body: &str, buf: &mut String) {
    buf.clear();
    let real = |w: &&str| w.chars().filter(|c| c.is_alphabetic()).nth(2).is_some();
    for word in body.split(is_space).filter(real).take(3) {
        pat::numbers_into(word, buf);
        buf.push(' ');
    }
}

fn space_byte(c: u8) -> bool {
    c.is_ascii_whitespace() || c == 0x0b || (0x1c..=0x1f).contains(&c)
}

fn kind_into(body: &str, buf: &mut String) {
    buf.clear();
    if body.is_ascii() {
        let b = body.as_bytes();
        let mut i = 0;
        for _ in 0..3 {
            while i < b.len() && space_byte(b[i]) {
                i += 1;
            }
            if i == b.len() {
                break;
            }
            let start = i;
            while i < b.len() && !space_byte(b[i]) {
                i += 1;
            }
            if !buf.is_empty() {
                buf.push(' ');
            }
            pat::numbers_ascii(&body[start..i], buf);
        }
    } else {
        for tok in body.split(is_space).filter(|w| !w.is_empty()).take(3) {
            if !buf.is_empty() {
                buf.push(' ');
            }
            pat::numbers_into(tok, buf);
        }
    }
    if buf.len() > KIND_CHARS {
        let cut = head(buf, KIND_CHARS).len();
        buf.truncate(cut);
    }
}

impl<'a> Line<'a> {
    fn new(raw: &'a str) -> Self {
        let body = pat::body(raw);
        let frame = pat::trace(body);
        let flow = frame || body.starts_with([' ', '\t']);
        let kind = pat::kind(raw);
        let hint = pat::hint(body);
        let aside = hint || pat::passed(body);
        let hot = !frame && !aside && kind.hot;
        let summary = !hot && pat::summary(body);
        let noise = (kind.noise || aside) && !summary;
        Line { raw, body, tmpl: OnceCell::new(), flow, frame, hot, noise, aside: aside && !summary, hint, summary }
    }

    fn tmpl(&self) -> &str {
        self.tmpl.get_or_init(|| template(self.body))
    }

    /// An error message, not a text or code that only has such a word in it.
    fn loud(&self) -> bool {
        let start = self.raw.split_inclusive(is_space).take(4).map(str::len).sum();
        self.hot && !self.flow && pat::kind(&self.raw[..start]).hot
    }

    fn runtime(&self) -> bool {
        self.frame && pat::runtime(self.raw)
    }
}

fn span(n: usize, (low, high, per): (usize, usize, usize)) -> usize {
    (n / per).clamp(low, high)
}

fn frames(lines: &[Line], keep: &mut [bool], hot: usize, from: usize, room: &mut usize) -> usize {
    let mut j = from;
    while j < lines.len() && j - hot <= TRACE_SCAN && lines[j].flow {
        if *room > 0 && (j - hot <= TRACE_FIRST || !lines[j].runtime()) {
            keep[j] = true;
            *room -= 1;
        }
        j += 1;
    }
    j
}

fn marked(lines: &[Line], after: usize, trace: usize) -> Vec<bool> {
    let n = lines.len();
    let mut keep = telling(lines, |l| l.hot, after, trace);
    let real = lines.iter().filter(|l| !l.noise).count();
    let edge = |i: &usize| !lines[*i].noise && !lines[*i].runtime();
    let top = (0..n).filter(edge).take(span(real, HEAD));
    for i in top.chain((0..n).rev().filter(edge).take(span(real, TAIL))) {
        keep[i] = true;
    }
    keep
}

/// Errors with their trace and what follows them, and the lines that sum a run up.
fn telling(lines: &[Line], error: fn(&Line) -> bool, after: usize, trace: usize) -> Vec<bool> {
    let n = lines.len();
    let mut keep = vec![false; n];
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (i, line) in lines.iter().enumerate() {
        if !error(line) && !line.summary {
            continue;
        }
        let count = seen.entry(line.tmpl()).or_insert(0);
        *count += 1;
        if *count > SAME {
            continue;
        }
        keep[i] = true;
        if line.summary {
            continue;
        }
        let mut room = trace;
        let (mut k, mut left) = (frames(lines, &mut keep, i, i + 1, &mut room), after);
        while k < n && left > 0 {
            if !lines[k].hint {
                keep[k] |= !lines[k].noise;
                left -= 1;
            }
            if lines.get(k + 1).is_some_and(|l| l.frame) {
                frames(lines, &mut keep, i, k + 1, &mut room);
                break;
            }
            k += 1;
        }
    }
    keep
}

/// The few lines like no other in a log that repeats itself: a warning that does not say so, a result in between.
/// `Compiling a`, `Compiling b` are alike, although each name stands there once.
fn odd(lines: &[Line], keep: &[bool]) -> Vec<usize> {
    let real: Vec<usize> =
        (0..lines.len()).filter(|&i| !lines[i].noise && !lines[i].frame && !strip(lines[i].raw).is_empty()).collect();
    if real.len() < ODD_FROM {
        return Vec::new();
    }
    let mut topics: HashMap<String, (usize, usize)> = HashMap::new();
    let mut buf = String::new();
    for (at, &i) in real.iter().enumerate() {
        topic_into(lines[i].body, &mut buf);
        match topics.get_mut(buf.as_str()) {
            Some((_, count)) => *count += 1,
            None => {
                topics.insert(buf.clone(), (at, 1));
            }
        }
    }
    let alike = |at: usize, other: Option<usize>| {
        other.and_then(|o| real.get(o)).is_some_and(|&o| similar(lines[real[at]].body, lines[o].body))
    };
    let alone: Vec<usize> = topics
        .into_values()
        .filter(|&(at, count)| count == 1 && !keep[real[at]])
        .filter(|&(at, _)| !alike(at, at.checked_sub(1)) && !alike(at, Some(at + 1)))
        .map(|(at, _)| real[at])
        .collect();
    if alone.len() > ODD_MOST { Vec::new() } else { alone }
}

fn gap(run: &[&Line]) -> String {
    if let Some(first) = run.iter().find(|l| l.frame).filter(|_| run.iter().all(|l| l.frame || l.noise)) {
        let indent = &first.raw[..first.raw.len() - first.raw.trim_start().len()];
        return format!("{indent}... {} frames", run.iter().filter(|l| l.frame).count());
    }
    let mut kinds: Vec<(String, usize, bool)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let (mut buf, mut last) = (String::new(), usize::MAX);
    for line in run.iter().filter(|l| !strip(l.raw).is_empty()) {
        kind_into(line.body, &mut buf);
        if kinds.get(last).is_some_and(|k| k.0 == buf) {
            kinds[last].1 += 1;
            continue;
        }
        match at.get(buf.as_str()) {
            Some(&i) => {
                kinds[i].1 += 1;
                last = i;
            }
            None => {
                last = kinds.len();
                at.insert(buf.clone(), last);
                kinds.push((buf.clone(), 1, line.hot));
            }
        }
    }
    kinds.sort_by_key(|k| (Reverse(k.2), Reverse(k.1)));
    let what: Vec<String> = kinds
        .iter()
        .filter(|(k, c, hot)| !k.is_empty() && (*c > 1 || *hot))
        .take(2)
        .map(|(k, c, _)| format!("{c} x {k}"))
        .collect();
    if what.is_empty() {
        format!("... {} lines", run.len())
    } else {
        format!("... {} lines ({})", run.len(), what.join(", "))
    }
}

fn similar(a: &str, b: &str) -> bool {
    let (mut x, mut y) = (a.split(' '), b.split(' '));
    let mut diff = 0;
    loop {
        match (x.next(), y.next()) {
            (None, None) => return diff == 1,
            (Some(p), Some(q)) if p == q => {}
            (Some(_), Some(_)) if diff == 0 => diff = 1,
            _ => return false,
        }
    }
}

enum Item<'l, 'a> {
    Line(&'l Line<'a>),
    Gap(String),
}

fn data<'l, 'a: 'l>(run: impl Iterator<Item = &'l Line<'a>>) -> bool {
    let mut kinds: HashSet<String> = HashSet::new();
    let (mut buf, mut real) = (String::new(), 0);
    for line in run.filter(|l| !l.noise && !strip(l.raw).is_empty()) {
        topic_into(line.body, &mut buf);
        kinds.insert(if buf.is_empty() { line.raw.to_string() } else { buf.clone() });
        real += 1;
    }
    real > 0 && kinds.len() * DATA_SHARE > real
}

fn pieces<'l, 'a>(lines: &'l [Line<'a>], keep: &[bool], whole: bool) -> Vec<Item<'l, 'a>> {
    let mut out = Vec::new();
    let mut run: Vec<&Line> = Vec::new();
    let flush = |run: &mut Vec<&'l Line<'a>>, out: &mut Vec<Item<'l, 'a>>| {
        let open = whole && data(run.iter().copied());
        let runtime = run.len() > 1 && run.iter().all(|l| l.runtime());
        let quiet = !run.is_empty() && run.iter().all(|l| l.noise) && !run.iter().all(|l| l.aside);
        if ((run.len() > GAP_KEEP || runtime) && !open) || quiet {
            out.push(Item::Gap(gap(run)));
        } else {
            out.extend(run.iter().filter(|l| !l.noise).map(|l| Item::Line(l)));
        }
        run.clear();
    };
    for (line, &kept) in lines.iter().zip(keep) {
        if kept {
            flush(&mut run, &mut out);
            out.push(Item::Line(line));
        } else {
            run.push(line);
        }
    }
    flush(&mut run, &mut out);
    out
}

fn same(a: &Line, b: &Line, fold: bool) -> bool {
    if fold { !b.tmpl().is_empty() && b.tmpl() == a.tmpl() } else { !strip(b.raw).is_empty() && b.raw == a.raw }
}

fn assemble(lines: &[Line], keep: &[bool], whole: bool, width: usize) -> Vec<(String, bool)> {
    let fold = !whole;
    let items = pieces(lines, keep, whole);
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut i = 0;
    while i < items.len() {
        let first = match &items[i] {
            Item::Gap(g) => {
                out.push((g.clone(), false));
                i += 1;
                continue;
            }
            Item::Line(l) => *l,
        };
        let mut j = i + 1;
        while let Some(Item::Line(l)) = items.get(j)
            && same(first, l, fold)
        {
            j += 1;
        }
        let mut line = clip(first.raw, width);
        if j - i > 1 {
            line.push_str(&format!(" (x{})", j - i));
        } else if fold && !first.hot && !first.frame && first.tmpl().contains(' ') {
            while let Some(Item::Line(l)) = items.get(j)
                && !l.hot
                && !l.summary
                && !l.frame
                && similar(first.tmpl(), l.tmpl())
            {
                j += 1;
            }
            if j - i >= SIMILAR_MIN {
                line.push_str(&format!(" (+{} similar)", j - i - 1));
            } else {
                j = i + 1;
            }
        }
        out.push((line, first.hot));
        i = j;
    }
    out
}

/// Progress and passed tests become one count and repeats a number, every other line stays.
fn unabridged(lines: &[Line], width: usize) -> Vec<String> {
    let keep: Vec<bool> = lines.iter().map(|l| !l.noise).collect();
    assemble(lines, &keep, true, width).into_iter().map(|(l, _)| l).collect()
}

/// How many of these lines fit into `most` characters.
fn reach<'l, 'a: 'l>(lines: impl Iterator<Item = &'l Line<'a>>, most: usize) -> usize {
    let mut used = 0;
    lines
        .take_while(|l| {
            used += if l.noise { 0 } else { text::len(l.raw).min(TEXT_LINE) + 1 };
            used <= most
        })
        .count()
}

/// What stands out in a part that is left out, each line with its number in the whole text.
fn telling_lines(lines: &[Line], number: impl Fn(usize) -> usize) -> Vec<String> {
    let keep = telling(lines, |l| l.loud(), AFTER, TRACE_TIGHT);
    let (mut out, mut used, mut shown) = (Vec::new(), 0, 0);
    for (i, line) in lines.iter().enumerate().filter(|(i, l)| keep[*i] && !strip(l.raw).is_empty()) {
        let text = format!("L{}: {}", number(i), clip(line.raw, LINE_CHARS));
        used += text::len(&text) + 1;
        if used > ERROR_CHARS {
            break;
        }
        shown += usize::from(line.loud());
        out.push(text);
    }
    let left = lines.iter().filter(|l| l.loud()).count() - shown;
    if left > 0 {
        out.push(format!("+{left} more errors"));
    }
    out
}

/// An output read line by line once, for every way to shorten it.
pub(crate) struct Log<'a> {
    lines: Vec<Line<'a>>,
    /// The number of each line in the whole output, when repeated rounds became one line.
    numbers: Option<Vec<usize>>,
}

impl<'a> Log<'a> {
    pub(crate) fn new<S: AsRef<str>>(raw: &'a [S]) -> Self {
        Log { lines: raw.iter().map(|r| Line::new(r.as_ref())).collect(), numbers: None }
    }

    pub(crate) fn folded(raw: &'a [(usize, std::borrow::Cow<'a, str>)]) -> Self {
        let lines = raw.iter().map(|(_, l)| Line::new(l)).collect();
        Log { lines, numbers: Some(raw.iter().map(|(n, _)| *n).collect()) }
    }

    pub(crate) fn is_folded(&self) -> bool {
        self.numbers.is_some()
    }

    /// The last line before `end` in the whole output.
    fn last(&self, end: usize) -> usize {
        self.numbers.as_ref().and_then(|n| n.get(end)).map_or(end, |n| n - 1)
    }

    fn number(&self, at: usize) -> usize {
        self.numbers.as_ref().map_or(at + 1, |n| n[at])
    }

    /// The lines say different things: a text, a list or a table, not a log that repeats itself.
    pub(crate) fn varied(&self) -> bool {
        data(self.lines.iter())
    }

    pub(crate) fn tidy(&self) -> Vec<String> {
        unabridged(&self.lines, usize::MAX)
    }

    /// The top and the end of a long text in one piece. The note between them names the lines left out,
    /// so that they can be read on, and shows the errors among them.
    pub(crate) fn ends(&self) -> Vec<String> {
        let lines = &self.lines;
        let top = reach(lines.iter(), TOP_CHARS);
        let end = lines.len() - reach(lines[top..].iter().rev(), END_CHARS);
        let mut out = unabridged(&lines[..top], TEXT_LINE);
        if top < end {
            let note = format!("... lines {}-{} left out (see the full file)", self.number(top), self.last(end));
            let among = telling_lines(&lines[top..end], |i| self.number(top + i));
            if among.is_empty() {
                out.push(note);
            } else {
                out.push(format!("{note}, among them:"));
                out.extend(among);
                out.push(format!("... from line {} on:", self.last(end) + 1));
            }
        }
        out.extend(unabridged(&lines[end..], TEXT_LINE));
        out
    }

    pub(crate) fn squeeze(&self, data: bool) -> Vec<String> {
        let lines = &self.lines;
        let odd = odd(lines, &marked(lines, AFTER, TRACE_LONG));
        let marked = |after, trace| {
            let mut keep = marked(lines, after, trace);
            odd.iter().for_each(|&i| keep[i] = true);
            keep
        };
        let mut out = Vec::new();
        if data {
            out = assemble(lines, &marked(AFTER, TRACE_LONG), true, LINE_CHARS);
            if out.len() <= LINES && out.iter().map(|(l, _)| text::len(l) + 1).sum::<usize>() <= DATA_CHARS {
                return out.into_iter().map(|(l, _)| l).collect();
            }
        }
        for (after, trace) in [(AFTER, TRACE_LONG), (0, TRACE_TIGHT), (0, 0)] {
            out = assemble(lines, &marked(after, trace), false, LINE_CHARS);
            if out.len() <= LINES {
                return out.into_iter().map(|(l, _)| l).collect();
            }
        }
        let top = LINES - CUT_TAIL;
        let end = out.len() - CUT_TAIL;
        let mut cut: Vec<String> = out[..top].iter().map(|(l, _)| l.clone()).collect();
        let dropped = out[top..end].iter().filter(|(_, hot)| !hot).count();
        if dropped > 0 {
            cut.push(format!("... {dropped} more squeezed lines (see the full file)"));
        }
        cut.extend(out[top..end].iter().filter(|(_, hot)| *hot).map(|(l, _)| l.clone()));
        cut.extend(out[end..].iter().map(|(l, _)| l.clone()));
        cut
    }
}

pub(crate) fn squeeze<S: AsRef<str>>(raw: &[S], data: bool) -> Vec<String> {
    Log::new(raw).squeeze(data)
}

#[cfg(test)]
mod tests;
