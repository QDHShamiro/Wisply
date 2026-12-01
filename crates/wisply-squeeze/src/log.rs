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
    let real = lines.iter().filter(|l| !l.noise).count();
    let mut keep = vec![false; n];
    let edge = |i: &usize| !lines[*i].noise && !lines[*i].runtime();
    let top = (0..n).filter(edge).take(span(real, HEAD));
    for i in top.chain((0..n).rev().filter(edge).take(span(real, TAIL))) {
        keep[i] = true;
    }
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (i, line) in lines.iter().enumerate() {
        if !line.hot && !line.summary {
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

fn data(run: &[&Line]) -> bool {
    let mut kinds: HashSet<String> = HashSet::new();
    let (mut buf, mut real) = (String::new(), 0);
    for line in run.iter().filter(|l| !l.noise && !strip(l.raw).is_empty()) {
        kind_into(line.body, &mut buf);
        kinds.insert(buf.clone());
        real += 1;
    }
    real > 0 && kinds.len() * DATA_SHARE > real
}

fn pieces<'l, 'a>(lines: &'l [Line<'a>], keep: &[bool], whole: bool) -> Vec<Item<'l, 'a>> {
    let mut out = Vec::new();
    let mut run: Vec<&Line> = Vec::new();
    let flush = |run: &mut Vec<&'l Line<'a>>, out: &mut Vec<Item<'l, 'a>>| {
        let open = whole && data(run);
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

fn assemble(lines: &[Line], keep: &[bool], whole: bool) -> Vec<(String, bool)> {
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
        let mut line = clip(first.raw, LINE_CHARS);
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

pub(crate) fn squeeze<S: AsRef<str>>(raw: &[S], data: bool) -> Vec<String> {
    let lines: Vec<Line> = raw.iter().map(|r| Line::new(r.as_ref())).collect();
    let mut out = Vec::new();
    if data {
        out = assemble(&lines, &marked(&lines, AFTER, TRACE_LONG), true);
        if out.len() <= LINES && out.iter().map(|(l, _)| text::len(l) + 1).sum::<usize>() <= DATA_CHARS {
            return out.into_iter().map(|(l, _)| l).collect();
        }
    }
    for (after, trace) in [(AFTER, TRACE_LONG), (0, TRACE_TIGHT), (0, 0)] {
        out = assemble(&lines, &marked(&lines, after, trace), false);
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

#[cfg(test)]
mod tests;
