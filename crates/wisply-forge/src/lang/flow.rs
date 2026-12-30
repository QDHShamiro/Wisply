//! `for` and `if`/`else`: lines that run several times or only sometimes, as a block or with the `for`
//! behind a line (`fret n for n=1..19`).

use super::{Interp, Line, MOD_KEYS, Res, ScopeView, Tok, is_keyword, split_top, synonym};
use crate::diag::Diag;
use crate::expr;
use crate::scene::{PRIM_NAMES, Part};
use std::collections::{HashMap, HashSet};

/// Block runs of one model: more is a runaway loop or recursion.
const MAX_RUNS: u32 = 100_000;
/// Body copies made inside blocks, so a short text cannot ask for gigabytes of mesh.
const MAX_COPIES: usize = 20_000;

#[derive(Default)]
pub(super) struct Flow {
    runs: u32,
    copies: usize,
    inside: u32,
    /// loop variables that are running
    pub(super) vars: Vec<String>,
    /// first part of the def that runs
    pub(super) from: usize,
    /// last number given to a part name, so thousands of equal names stay quick
    suffix: HashMap<String, u32>,
    /// names of the parts indexed so far (only looked up, never walked)
    taken: HashSet<String>,
    indexed: usize,
}

impl Flow {
    /// `step{i}`, `step_$i`, `leg_i` in a loop over i: the name is `step` and `leg`, copies are numbered anyway.
    pub(super) fn meant(&self, name: &str) -> String {
        let mut out = String::new();
        let (mut depth, mut var) = (0u32, false);
        for c in name.chars() {
            match c {
                '{' | '[' => depth += 1,
                '}' | ']' => depth = depth.saturating_sub(1),
                '$' => var = true,
                _ if depth > 0 => {}
                _ if var && c.is_ascii_alphanumeric() => {}
                _ => {
                    var = false;
                    out.push(c);
                }
            }
        }
        let plain = |s: &str| s.trim_matches(['_', '-', '+', '"']).to_string();
        let mut out = plain(&out);
        for v in &self.vars {
            if let Some(cut) = out.strip_suffix(v.as_str()).filter(|c| c.ends_with('_')) {
                out = plain(cut);
            }
        }
        if out.is_empty() { name.to_string() } else { out }
    }
}

fn head(toks: &[Tok]) -> String {
    toks.first().map(|t| t.s.trim_end_matches(':').to_ascii_lowercase()).unwrap_or_default()
}

pub(super) fn is_line(toks: &[Tok]) -> bool {
    matches!(head(toks).as_str(), "for" | "if" | "else" | "elif")
}

fn opens(l: &Line) -> bool {
    matches!(head(&l.toks).as_str(), "for" | "if")
}

fn is_else(l: &Line) -> bool {
    matches!(head(&l.toks).as_str(), "else" | "elif")
}

fn is_end(l: &Line) -> bool {
    l.toks.len() == 1 && l.toks[0].s == "end"
}

fn has_body(lines: &[Line], i: usize) -> bool {
    lines.get(i + 1).is_some_and(|n| n.indent > lines[i].indent)
}

/// Does this `end` close a `for`/`if` inside the body of a `def`, not the def itself?
pub(super) fn inner_end(body: &[Line], end: &Line, indented: bool) -> bool {
    // (indent of the opener, has its own indented lines)
    let mut open: Vec<(usize, bool)> = Vec::new();
    for (k, l) in body.iter().enumerate() {
        if opens(l) {
            open.push((l.indent, body.get(k + 1).unwrap_or(end).indent > l.indent));
        } else if is_end(l)
            && let Some(p) = open.iter().rposition(|o| o.0 == l.indent)
        {
            open.truncate(p);
        }
    }
    open.iter().any(|&(indent, deep)| if indented { indent == end.indent } else { !deep })
}

/// The block under the header at `i`: end of its lines (exclusive) and the line after it.
fn block(lines: &[Line], i: usize) -> Option<(usize, usize)> {
    let l = &lines[i];
    if has_body(lines, i) {
        let mut j = i + 1;
        while j < lines.len() && lines[j].indent > l.indent {
            j += 1;
        }
        let next = j + usize::from(lines.get(j).is_some_and(|n| is_end(n) && n.indent == l.indent));
        return Some((j, next));
    }
    let mut depth = 0;
    for (j, n) in lines.iter().enumerate().skip(i + 1) {
        if opens(n) && !has_body(lines, j) {
            depth += 1;
        } else if is_end(n) {
            if depth == 0 {
                return Some((j, j + 1));
            }
            depth -= 1;
        } else if depth == 0 && is_else(n) && n.indent == l.indent {
            return Some((j, j));
        }
    }
    None
}

/// Where the `for` behind a line stands. The last one is the outer loop.
pub(super) fn tail(l: &Line) -> Option<usize> {
    if matches!(head(&l.toks).as_str(), "let" | "set" | "def" | "model") {
        return None;
    }
    (1..l.toks.len()).rev().find(|&k| {
        let next = |n: usize| l.toks.get(k + n).map_or("", |t| t.s.as_str());
        l.toks[k].s == "for" && (next(1).contains('=') || next(2) == "in" || next(2).starts_with('='))
    })
}

/// Settings written behind the values of a `for` (`box .. for n=0..2 round 0.01`): they belong to the body.
fn behind(toks: &[Tok]) -> Option<usize> {
    (2..toks.len()).find(|&k| {
        let word = toks[k].s.split('=').next().unwrap_or_default().to_ascii_lowercase();
        let open = |s: &str| s == "in" || s.ends_with(|c: char| "=,.+-*/^(".contains(c));
        let word = synonym(&word).unwrap_or(&word);
        !open(&toks[k - 1].s) && (is_keyword(word) || MOD_KEYS.contains(&word))
    })
}

/// The header as one text, without the first `skip` words and a trailing `:`.
fn text(l: &Line, skip: usize) -> String {
    let s: Vec<&str> = l.toks.iter().skip(skip).map(|t| t.s.as_str()).collect();
    s.join(" ").trim_end_matches(':').trim().to_string()
}

/// Split at `a`/`b` (a word and its sign: `or`, `||`) outside brackets.
fn split_bool<'a>(s: &'a str, word: &str, sign: &str) -> Vec<&'a str> {
    let b = s.as_bytes();
    let (mut depth, mut start, mut i) = (0i32, 0, 0);
    let mut out = Vec::new();
    let alone = |i: usize| i >= b.len() || matches!(b[i], b' ' | b'(' | b')');
    while i < b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ if depth == 0 => {
                let n = if b[i..].starts_with(sign.as_bytes()) {
                    sign.len()
                } else if b[i..].starts_with(word.as_bytes()) && (i == 0 || alone(i - 1)) && alone(i + word.len()) {
                    word.len()
                } else {
                    0
                };
                if n > 0 {
                    out.push(&s[start..i]);
                    i += n;
                    start = i;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// `(a > 1)` -> `a > 1`, but `(a) > (b)` stays.
fn unwrapped(s: &str) -> Option<&str> {
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0i32;
    for c in inner.chars() {
        depth += i32::from(c == '(') - i32::from(c == ')');
        if depth < 0 {
            return None;
        }
    }
    Some(inner)
}

/// The first comparison outside brackets: (left, operator, right).
fn comparison(s: &str) -> Option<(&str, &str, &str)> {
    let b = s.as_bytes();
    let mut depth = 0i32;
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'<' | b'>' | b'=' | b'!' if depth == 0 => {
                let two = b.get(i + 1) == Some(&b'=');
                let op = match (b[i], two) {
                    (b'<', true) => "<=",
                    (b'>', true) => ">=",
                    (b'<', false) => "<",
                    (b'>', false) => ">",
                    (b'!', true) => "!=",
                    (b'!', false) => continue,
                    _ => "==",
                };
                let len = 1 + usize::from(two);
                return Some((s[..i].trim(), op, s[i + len..].trim()));
            }
            _ => {}
        }
    }
    None
}

impl Interp<'_> {
    fn value(&mut self, l: &Line, col: u32, src: &str) -> Res<f64> {
        match expr::eval(src, &ScopeView(&self.scopes)) {
            Ok((v, warns)) => {
                for w in warns {
                    self.warn(l, w);
                }
                Ok(v)
            }
            Err(e) => Err(Box::new(Diag::error(&l.file, l.no, col, e.msg, e.hint))),
        }
    }

    fn cond(&mut self, l: &Line, src: &str, depth: u32) -> Res<bool> {
        let t = &l.toks[0];
        let s = src.trim();
        if s.is_empty() || depth > 32 {
            return Err(self.err(l, t, "if needs a condition", "if n > 2 and m == oak"));
        }
        let or = split_bool(s, "or", "||");
        if or.len() > 1 {
            let mut any = false;
            for p in or {
                any |= self.cond(l, p, depth + 1)?;
            }
            return Ok(any);
        }
        let and = split_bool(s, "and", "&&");
        if and.len() > 1 {
            let mut all = true;
            for p in and {
                all &= self.cond(l, p, depth + 1)?;
            }
            return Ok(all);
        }
        if let Some(rest) = s.strip_prefix("not ").or_else(|| s.strip_prefix("not(").and(s.get(3..))) {
            return Ok(!self.cond(l, rest, depth + 1)?);
        }
        if let Some(rest) = s.strip_prefix('!').filter(|r| !r.starts_with('=')) {
            return Ok(!self.cond(l, rest, depth + 1)?);
        }
        if let Some(inner) = unwrapped(s) {
            return self.cond(l, inner, depth + 1);
        }
        let Some((a, op, b)) = comparison(s) else {
            return Ok(self.value(l, t.col, s)? != 0.0);
        };
        // words compare as text, when one side is clearly a word
        let word = |me: &Self, x: &str| -> Option<String> {
            if let Some(w) = me.words.get(x) {
                return Some(w.clone());
            }
            x.strip_prefix('"').and_then(|x| x.strip_suffix('"')).map(String::from)
        };
        let (wa, wb) = (word(self, a), word(self, b));
        if (wa.is_some() || wb.is_some()) && matches!(op, "==" | "!=") {
            let same = wa.as_deref().unwrap_or(a) == wb.as_deref().unwrap_or(b);
            return Ok(same == (op == "=="));
        }
        let (x, y) = (self.value(l, t.col, a)?, self.value(l, t.col, b)?);
        // values pass through f32, so `0.1*3 == 0.3` needs a little room
        let eq = (x - y).abs() <= 1e-6 * x.abs().max(y.abs()).max(1.0);
        Ok(match op {
            "==" => eq,
            "!=" => !eq,
            "<" => x < y && !eq,
            ">" => x > y && !eq,
            "<=" => x < y || eq,
            _ => x > y || eq,
        })
    }

    /// Run the lines of one block once. False: stop the loop (limit reached or an error).
    fn run_block(&mut self, l: &Line, body: &[Line], from: usize) -> bool {
        if self.flow.runs >= MAX_RUNS {
            if self.flow.runs == MAX_RUNS {
                self.flow.runs += 1;
                let d = self.err(
                    l,
                    &l.toks[0],
                    format!("more than {MAX_RUNS} loop and if runs"),
                    "use smaller ranges, rep/ring for plain copies, or end the recursion of the def",
                );
                self.diags.push(*d);
            }
            return false;
        }
        self.flow.runs += 1;
        let before = self.diags.len();
        // as in a def: `parent=` means the part of this run
        self.flow.inside += 1;
        self.depth += 1;
        if self.depth > 40 {
            let d = self.err(l, &l.toks[0], "blocks nest too deep", "a def probably calls itself");
            self.diags.push(*d);
        } else {
            self.run(body);
        }
        self.depth -= 1;
        self.flow.inside -= 1;
        // the same warning from every run is said once
        let mut k = before;
        while k < self.diags.len() {
            let d = &self.diags[k];
            if self.diags[from..k].iter().any(|o| o.line == d.line && o.msg == d.msg && o.file == d.file) {
                self.diags.remove(k);
            } else {
                k += 1;
            }
        }
        !self.diags[before..].iter().any(|d| d.is_error())
    }

    /// `for`/`if` at line `i`; returns the line after the whole statement.
    pub(super) fn flow_stmt(&mut self, lines: &[Line], i: usize) -> usize {
        let l = &lines[i];
        let kind = head(&l.toks);
        if kind == "else" || kind == "elif" {
            let d = self.err(l, &l.toks[0], "else without if", "put it right after the if block, same indent");
            self.diags.push(*d);
            return block(lines, i).map_or(i + 1, |b| b.1);
        }
        // (header line, end of its block)
        let mut branches = Vec::new();
        let mut at = i;
        let next = loop {
            let Some((end, next)) = block(lines, at).filter(|b| b.0 > at + 1) else {
                let h = &lines[at];
                let d = self.err(
                    h,
                    &h.toks[0],
                    format!("{} without lines under it", head(&h.toks)),
                    "indent the lines of the block, or end it with 'end'",
                );
                self.diags.push(*d);
                return at + 1;
            };
            branches.push((at, end));
            let plain_else = head(&lines[at].toks) == "else" && lines[at].toks.len() == 1;
            let more =
                kind == "if" && !plain_else && lines.get(next).is_some_and(|n| is_else(n) && n.indent == l.indent);
            if !more {
                break next;
            }
            at = next;
        };
        let r =
            if kind == "for" { self.for_stmt(l, &lines[i + 1..branches[0].1]) } else { self.if_stmt(lines, &branches) };
        if let Err(d) = r {
            self.diags.push(*d);
        }
        next
    }

    fn if_stmt(&mut self, lines: &[Line], branches: &[(usize, usize)]) -> Res<()> {
        for &(at, end) in branches {
            let h = &lines[at];
            let second = h.toks.get(1).is_some_and(|t| t.s.eq_ignore_ascii_case("if"));
            let taken = match head(&h.toks).as_str() {
                "else" if h.toks.len() == 1 => true,
                "else" if !second => {
                    return Err(self.err(h, &h.toks[0], "else takes no condition", "else if a > 2"));
                }
                "else" => self.cond(h, &text(h, 2), 0)?,
                _ => self.cond(h, &text(h, 1), 0)?,
            };
            if taken {
                let from = self.diags.len();
                self.run_block(h, &lines[at + 1..end], from);
                break;
            }
        }
        Ok(())
    }

    /// The line at `i` up to its `for` at `k` runs with the lines below it, once per value; returns the line after them.
    pub(super) fn flow_tail(&mut self, lines: &[Line], i: usize, k: usize) -> usize {
        let l = &lines[i];
        let end = i + 1 + lines[i + 1..].iter().take_while(|n| n.indent > l.indent).count();
        let (mut body, mut header) = (vec![l.clone()], l.clone());
        body[0].toks.truncate(k);
        body.extend_from_slice(&lines[i + 1..end]);
        header.toks.drain(..k);
        if let Some(rest) = behind(&header.toks) {
            body[0].toks.extend(header.toks.drain(rest..));
        }
        if let Err(d) = self.for_stmt(&header, &body) {
            self.diags.push(*d);
        }
        end
    }

    fn for_stmt(&mut self, l: &Line, body: &[Line]) -> Res<()> {
        let usage = "for n=1..8 (with 8), for i in 0..8 (without 8), for x=0..1 step 0.25, for m in oak pine";
        let all = text(l, 1);
        let (var, rest) = all.split_at(all.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(all.len()));
        // `n=1..8` counts both ends as in maths, `i in 0..8` stops before the end as in code
        let (both, spec) = match (rest.trim_start().strip_prefix('='), rest.trim_start().strip_prefix("in")) {
            (Some(r), _) => (true, r.trim()),
            (_, Some(r)) if r.is_empty() || r.starts_with(' ') => (false, r.trim()),
            _ => return Err(self.err(l, &l.toks[0], "for needs a name and its values", usage)),
        };
        // `for 0=0`: a number counts nothing and no line can read it, so the lines are built once
        let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if both && number(var) && number(spec) {
            self.warn(l, format!("for {var}={spec} counts nothing, built once | leave the for out"));
            let from = self.diags.len();
            self.run_block(l, body, from);
            return Ok(());
        }
        let v = &l.toks[1];
        let var = var.to_string();
        let named = var.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !named || is_keyword(&var) || PRIM_NAMES.contains(&var.as_str()) || var == "pi" || synonym(&var).is_some() {
            let msg = format!("'{var}' cannot be a loop variable");
            return Err(self.err(l, v, msg, "use a plain new name, e.g. i, k or item"));
        }
        if spec.is_empty() {
            return Err(self.err(l, v, "for has nothing to run over", usage));
        }
        let items = self.items(l, l.toks.get(3).unwrap_or(v).col, spec, both)?;
        let kept_num = self.scopes.last().and_then(|s| s.get(&var).copied());
        let kept_word = self.words.get(&var).cloned();
        let from = self.diags.len();
        self.flow.vars.push(var.clone());
        for k in 0..items.len() {
            let top = self.scopes.len() - 1;
            match items.get(k) {
                Item::Num(x) => {
                    self.words.remove(&var);
                    self.scopes[top].insert(var.clone(), x);
                }
                Item::Word(w) => {
                    self.scopes[top].remove(&var);
                    self.words.insert(var.clone(), w);
                }
            }
            if !self.run_block(l, body, from) {
                break;
            }
        }
        self.flow.vars.pop();
        if let Some(s) = self.scopes.last_mut() {
            s.remove(&var);
            if let Some(x) = kept_num {
                s.insert(var.clone(), x);
            }
        }
        self.words.remove(&var);
        if let Some(w) = kept_word {
            self.words.insert(var, w);
        }
        Ok(())
    }

    /// What a `for` runs over: a range (`0..n`, `range(n)`) or a list of numbers and words.
    fn items(&mut self, l: &Line, col: u32, spec: &str, both: bool) -> Res<Items> {
        let t = Tok { s: spec.to_string(), col };
        let left = MAX_RUNS.saturating_sub(self.flow.runs) as f64;
        let (a, b, step, closed) = if let Some(inner) = spec.strip_prefix("range(").and_then(|s| s.strip_suffix(')')) {
            let v = split_top(inner);
            match v.as_slice() {
                [n] => ("0", n.trim(), None, false),
                [a, b] => (a.trim(), b.trim(), None, false),
                [a, b, s] => (a.trim(), b.trim(), Some(s.trim()), false),
                _ => return Err(self.err(l, &t, "range takes 1 to 3 values", "for i in 0..8")),
            }
        } else if let Some((a, rest)) = spec.split_once("..") {
            let (closed, rest) = match rest.strip_prefix('=') {
                Some(r) => (true, r),
                None => (both, rest),
            };
            let (b, step) = match rest.split_once(" step ") {
                Some((b, s)) => (b, Some(s.trim())),
                None => (rest, None),
            };
            (a.trim(), b.trim(), step, closed)
        } else {
            let mut out = Vec::new();
            for piece in split_top(spec.trim_start_matches('[').trim_end_matches(']')) {
                let mut depth = 0i32;
                for w in piece.split(|c: char| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    c == ' ' && depth <= 0
                }) {
                    if w.is_empty() {
                        continue;
                    }
                    out.push(match expr::eval(w, &ScopeView(&self.scopes)) {
                        Ok((x, _)) => Item::Num(x),
                        Err(_) => Item::Word(self.words.get(w).cloned().unwrap_or_else(|| w.to_string())),
                    });
                }
            }
            return Ok(Items::List(out));
        };
        if a.is_empty() || b.is_empty() {
            return Err(self.err(l, &t, "a range needs both ends", "for i in 0..8"));
        }
        let (a, b) = (self.value(l, col, a)?, self.value(l, col, b)?);
        let step = match step {
            Some(s) => self.value(l, col, s)?,
            None => 1.0,
        };
        if step == 0.0 {
            return Err(self.err(l, &t, "step must not be 0", "for x in 0..10 step 2"));
        }
        let q = (b - a) / step;
        let n = if closed { (q + 1e-6).floor() + 1.0 } else { (q - 1e-6).ceil() };
        if n <= 0.0 {
            self.warn(l, format!("empty range {a}..{b}, nothing is run (count down with step -1)"));
            return Ok(Items::List(Vec::new()));
        }
        if n > left {
            let msg = format!("loop runs {n:.0} times, at most {MAX_RUNS} runs per model");
            return Err(self.err(l, &t, msg, "use a smaller range or a bigger step"));
        }
        Ok(Items::Range { start: a, step, n: n as usize })
    }

    /// Cap of the copies made inside blocks (outside, `rep` and `ring` have their own cap).
    pub(super) fn flow_cost(&mut self, l: &Line, copies: usize) -> Res<()> {
        if self.flow.inside == 0 {
            return Ok(());
        }
        self.flow.copies = self.flow.copies.saturating_add(copies);
        if self.flow.copies > MAX_COPIES {
            let msg = format!("more than {MAX_COPIES} shapes made by loops");
            return Err(self.err(l, &l.toks[0], msg, "use fewer runs or copies"));
        }
        Ok(())
    }

    /// The name of a new part: `leg`, `leg_2`, `leg_3` ..
    pub(super) fn part_name(&mut self, l: &Line, name: String) -> Res<String> {
        if self.flow.inside > 0 && self.scene.parts.len() >= super::place::MAX_PARTS {
            let msg = format!("more than {} parts", super::place::MAX_PARTS);
            return Err(self.err(l, &l.toks[0], msg, "put the part before the loop and its shapes inside"));
        }
        // parts only get added while lines run, so only the new ones need indexing
        let new: &[Part] = &self.scene.parts[self.flow.indexed.min(self.scene.parts.len())..];
        let new: Vec<String> = new.iter().map(|p| p.name.clone()).collect();
        self.flow.indexed += new.len();
        self.flow.taken.extend(new);
        let taken = &self.flow.taken;
        if !taken.contains(&name) {
            return Ok(name);
        }
        let mut k = self.flow.suffix.get(&name).map_or(2, |k| k + 1);
        while taken.contains(&format!("{name}_{k}")) {
            k += 1;
        }
        self.flow.suffix.insert(name.clone(), k);
        Ok(format!("{name}_{k}"))
    }
}

enum Item {
    Num(f64),
    Word(String),
}

enum Items {
    Range { start: f64, step: f64, n: usize },
    List(Vec<Item>),
}

impl Items {
    fn len(&self) -> usize {
        match self {
            Items::Range { n, .. } => *n,
            Items::List(v) => v.len(),
        }
    }
    fn get(&self, k: usize) -> Item {
        match self {
            // from the start each time, so steps like 0.1 do not drift
            Items::Range { start, step, .. } => Item::Num(((start + *step * k as f64) * 1e6).round() / 1e6),
            Items::List(v) => match &v[k] {
                Item::Num(x) => Item::Num(*x),
                Item::Word(w) => Item::Word(w.clone()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Parsed, parse};
    use crate::scene::Prim;

    fn run(src: &str) -> Parsed {
        parse("t.forge", src, &|_| Err(std::io::Error::other("none")), false)
    }
    fn errs(p: &Parsed) -> Vec<String> {
        p.diags.iter().filter(|d| d.is_error()).map(|d| d.to_string()).collect()
    }
    /// x of the first copy of every body, in order
    fn xs(p: &Parsed) -> Vec<f32> {
        p.scene.parts.iter().flat_map(|p| p.bodies.iter()).map(|b| b.copies[0].t.x).collect()
    }
    fn ok(src: &str) -> Vec<f32> {
        let p = run(src);
        assert!(errs(&p).is_empty(), "{src}: {:?}", errs(&p));
        xs(&p)
    }
    const CUBE: &str = "box 0.1 0.1 0.1 at";

    #[test]
    fn settings_may_stand_behind_the_values() {
        let round = |src: &str| {
            let p = run(src);
            assert!(errs(&p).is_empty(), "{src}: {:?}", errs(&p));
            p.scene.parts[0].bodies.iter().map(|b| b.round).collect::<Vec<_>>()
        };
        assert_eq!(round(&format!("{CUBE} n 0 0 for n=0..2 round 0.01")), vec![0.01; 3]);
        assert_eq!(round(&format!("let c = 3\n{CUBE} n 0 0 for n=1 .. c round=0.01 mat=oak")), vec![0.01; 3]);
        assert_eq!(round(&format!("{CUBE} n 0 0 for n=0,1,4 round 0.01")), vec![0.01; 3]);
        assert_eq!(round(&format!("{CUBE} n k 0 for n=0..1 round 0.01 for k=0..1")), vec![0.01; 4]);
        assert_eq!(ok(&format!("{CUBE} 0 0 0 mat m for m in oak pine round 0.01")).len(), 2);
    }

    #[test]
    fn ranges_count_like_a_formula() {
        assert_eq!(ok(&format!("for i in 0..5\n  {CUBE} i 0 0")), vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(ok(&format!("for x in 0..10 step 2\n  {CUBE} x 0 0")), vec![0.0, 2.0, 4.0, 6.0, 8.0]);
        assert_eq!(ok(&format!("for x in 5..0 step -2\n  {CUBE} x 0 0")), vec![5.0, 3.0, 1.0]);
        assert_eq!(ok(&format!("for i in 1..=3\n  {CUBE} i 0 0")), vec![1.0, 2.0, 3.0]);
        assert_eq!(ok(&format!("let n = 3\nfor i in 0..n*2:\n  {CUBE} i 0 0")).len(), 6);
        assert_eq!(ok(&format!("for i in range(2, 8, 3)\n  {CUBE} i 0 0")), vec![2.0, 5.0]);
        // 0.1 steps do not drift and do not add an eleventh run
        let v = ok(&format!("for x in 0..1 step 0.1\n  {CUBE} x 0 0"));
        assert_eq!(v.len(), 10);
        assert!((v[9] - 0.9).abs() < 1e-6);
        assert_eq!(ok(&format!("{CUBE} 7 0 0\nfor i in 3..3\n  {CUBE} i 0 0")), vec![7.0]);
    }

    #[test]
    fn a_loop_over_a_number_builds_its_lines_once() {
        for src in [format!("{CUBE} 4 0 0 for 0=0"), format!("for 1=1\n  {CUBE} 4 0 0")] {
            let p = run(&src);
            assert!(errs(&p).is_empty(), "{src}: {:?}", errs(&p));
            assert_eq!(xs(&p), vec![4.0], "{src}");
            assert!(p.diags.iter().any(|d| d.to_string().contains("counts nothing")), "{src}: {:?}", p.diags);
        }
        // several values are no slip of the pen: somebody wanted copies
        assert_eq!(errs(&run(&format!("{CUBE} 4 0 0 for 3=1..4"))).len(), 1);
    }

    #[test]
    fn a_loop_stands_behind_a_line() {
        let one = format!("part a\n  {CUBE}");
        assert_eq!(ok(&format!("{one} n 0 0 for n=1..4")), vec![1.0, 2.0, 3.0, 4.0]);
        assert_eq!(ok(&format!("{one} n 0 0 for n in 1..4")), vec![1.0, 2.0, 3.0]);
        assert_eq!(ok(&format!("{one} n 0 0 for n = 3,5,7")), vec![3.0, 5.0, 7.0]);
        assert_eq!(ok(&format!("{one} n 0 0 for n=0.5,-0.5")), vec![0.5, -0.5]);
        assert_eq!(ok(&format!("{one} x 0 0 for x=0..0.5 step 0.25")), vec![0.0, 0.25, 0.5]);
        // the last one is the outer loop
        assert_eq!(ok(&format!("{one} a+10*b 0 0 for a=1..2 for b=1..2")), vec![11.0, 12.0, 21.0, 22.0]);
        // a part line takes its bodies along, a def sees the value
        let src =
            format!("def two()\n  {CUBE} i 0 0\n  {CUBE} -i 0 0\npart leg for i=1..2\n  two\npart end\n  {CUBE} 9 0 0");
        let p = run(&src);
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert_eq!(xs(&p), vec![1.0, -1.0, 2.0, -2.0, 9.0]);
        assert_eq!(p.scene.parts.len(), 3);
        // a line of modifiers belongs to the line above, not to its loop
        assert_eq!(ok("part a\n  box 0.1 0.1 0.1 for n=1..3\n    at n 0 0"), vec![1.0, 2.0, 3.0]);
        // a mistake is said once, for the line it is in
        let e = errs(&run("part a\n  box 1 1 1\n  box 1 1 1 at 0 q 0 for i=1..5"));
        assert!(e.len() == 1 && e[0].contains("t.forge:3:") && e[0].contains("'q'"), "{e:?}");
    }

    #[test]
    fn words_become_materials_and_sizes() {
        let p = run("for m in oak, pine, #ff0000\n  part p mat=m\n    box 0.1 0.1 0.1\n");
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        let names: Vec<&str> = p.scene.parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["p", "p_2", "p_3"]);
        let keys: std::collections::BTreeSet<String> = p.scene.parts.iter().map(|p| p.mat.key()).collect();
        assert_eq!(keys.len(), 3);
        assert_eq!(ok(&format!("for x in 1 4 9\n  {CUBE} x 0 0")), vec![1.0, 4.0, 9.0]);
        // the variable is gone after the loop
        let p = run(&format!("for i in 0..2\n  {CUBE} i 0 0\n{CUBE} i 0 0"));
        assert!(errs(&p)[0].contains("unknown name 'i'"));
    }

    #[test]
    fn if_else_and_comparisons() {
        let src = format!(
            "for i in 0..6\n  if i < 2\n    {CUBE} 10 0 0\n  else if i == 3 or i == 4\n    {CUBE} 20 0 0\n  else\n    {CUBE} 30 0 0"
        );
        assert_eq!(ok(&src), vec![10.0, 10.0, 30.0, 20.0, 20.0, 30.0]);
        for (c, yes) in [
            ("2 > 1", true),
            ("2 >= 2", true),
            ("2 < 2", false),
            ("2 <= 1", false),
            ("0.1*3 == 0.3", true),
            ("1 != 1", false),
            ("not 1 > 2", true),
            ("not (1 > 0 and 2 > 1)", false),
            ("(1 > 2 or 2 > 1) and 1", true),
            ("round(2.6) == 3", true),
            ("max(1, 5) % 2 == 1", true),
            ("1 > 2 || !(3 < 1)", true),
        ] {
            let v = ok(&format!("if {c}\n  {CUBE} 1 0 0\nelse\n  {CUBE} 2 0 0"));
            assert_eq!(v, vec![if yes { 1.0 } else { 2.0 }], "{c}");
        }
        let src = format!("for m in oak pine\n  if m == pine\n    {CUBE} 1 0 0\n  if m != pine\n    {CUBE} 2 0 0");
        assert_eq!(ok(&src), vec![2.0, 1.0]);
    }

    #[test]
    fn nested_in_def_part_and_end_style() {
        let src = format!(
            "def row(n)\n  for i in 0..n\n    for k in 0..n\n      if i == k\n        {CUBE} i 0 0\nrow 3\npart q\n  for i in 0..2\n    {CUBE} i+10 0 0"
        );
        assert_eq!(ok(&src), vec![0.0, 1.0, 2.0, 10.0, 11.0]);
        // without indentation, closed by `end`
        let src = format!("def r(n)\nfor i in 0..n\nif i > 0\n{CUBE} i 0 0\nelse\n{CUBE} 9 0 0\nend\nend\nend\nr 3");
        assert_eq!(ok(&src), vec![9.0, 1.0, 2.0]);
        // indented blocks closed by `end` as well
        let src = format!("def r()\n  for i in 0..2\n    {CUBE} i 0 0\n  end\n  {CUBE} 5 0 0\nr()");
        assert_eq!(ok(&src), vec![0.0, 1.0, 5.0]);
        // a modifier line under a header belongs to the block, not the header
        let p = run("for i in 0..2\n  box 0.1 0.1 0.1\n    at i 0 0");
        assert_eq!(xs(&p), vec![0.0, 1.0]);
        assert!(matches!(p.scene.parts[0].bodies[0].prim, Prim::Box { .. }));
    }

    #[test]
    fn parts_in_loops_keep_their_own_parent() {
        let p = run(
            "for i in 0..3\n  part wheel\n    box 1 1 1 at i*2 0 0\n  part hub parent=wheel\n    box 0.2 0.2 0.2 at i*2 1 0\n",
        );
        assert!(errs(&p).is_empty(), "{:?}", errs(&p));
        assert_eq!(p.scene.parts.len(), 6);
        assert_eq!(p.scene.parts[5].name, "hub_3");
    }

    #[test]
    fn runaway_loops_stop_with_one_error() {
        for src in [
            "for i in 0..1000000000\n  box 1 1 1",
            "for i in 0..1000\n  for k in 0..1000\n    let a = i",
            "for i in 0..30000\n  box 1 1 1 at i 0 0",
            "for i in 0..30000\n  part a\n    box 1 1 1",
            "def t(n)\n  if n > 0\n    t n-1\n    t n-1\nt 30",
            "for i in 0..10 step 0\n  box 1 1 1",
            "for i in 0..1e300\n  box 1 1 1",
            "for i in 0..sqrt(-1)/0\n  box 1 1 1",
            "for size in 0..2\n  box 1 1 1",
            "for i in 0..2\nbox 1 1 1",
            "else\n  box 1 1 1",
            "if nothing > 1\n  box 1 1 1",
        ] {
            let p = run(src);
            let e = errs(&p);
            assert!(!e.is_empty() && e.len() <= 2, "{src}: {e:?}");
            assert!(e[0].contains("hint:"), "{src}: {e:?}");
        }
        // one warning, not one per run
        let p = run("for i in 0..50\n  box 1 1 1 wobble=2");
        assert!(p.diags.len() <= 2, "{}", p.diags.len());
    }
}
