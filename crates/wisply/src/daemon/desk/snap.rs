use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Value, json};
use wisply_core::{Call, Fail, OUT_CHARS};

use super::super::brain;
use super::super::ctx::now;
use super::super::web::{SNAP_LINES, keys, ref_kind};
use super::super::words::{best_only, loose, terms, tiers};
use super::uia::{self, El};
use super::view::{changes, fold, short};
use super::win::{self, Rect};
use super::{Desk, Res};

const DIFF_LINES: usize = 5;
/// The first looks after an action come sooner: most windows have changed by then.
const LOOKS_MS: [u64; 3] = [40, 60, 80];
const FRESH_S: f64 = 1.5;
/// A window that took this long ran into the time limit; asking again only doubles it.
const STUCK: Duration = Duration::from_secs(2);
const SLOW: Duration = Duration::from_millis(500);
const NAMELESS: &[&str] = &["listitem", "dataitem", "treeitem", "tab", "button", "link", "menuitem"];
const ROLE_RANK: &[(&str, u8)] = &[
    ("button", 0),
    ("link", 1),
    ("menuitem", 2),
    ("splitbutton", 2),
    ("checkbox", 3),
    ("radio", 3),
    ("tab", 3),
    ("edit", 4),
    ("combobox", 4),
    ("treeitem", 5),
    ("listitem", 6),
    ("dataitem", 6),
];

static BIDI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("[\u{200e}\u{200f}\u{202a}-\u{202e}\u{2066}-\u{2069}]").expect("bidi"));
static HINT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*\(((?:ctrl|strg|alt|shift|umschalt|win|cmd)[ +-][^)]{1,20}|[a-z0-9] then [a-z0-9])\)\s*$")
        .expect("hint")
});
static VALUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"="([^"]*)""#).expect("value"));

#[derive(Default)]
pub struct Look {
    pub text: bool,
    pub all: bool,
    pub web: bool,
    pub f: Option<String>,
}

impl Look {
    pub fn of(c: &Call) -> Look {
        Look {
            text: c.on("text"),
            all: c.on("all"),
            web: c.on("web"),
            f: c.val("f").filter(|f| !f.is_empty()).map(String::from),
        }
    }
}

/// The lines of a window without their refs, and how often each is there. Some apps give a control a new id at every
/// look; the same control with another ref is no news.
type Bodies = HashMap<String, usize>;

fn body(line: &str) -> &str {
    line.split_once(' ').filter(|(r, _)| ref_kind(r).is_some()).map_or(line, |(_, rest)| rest)
}

fn bodies<'a>(lines: impl IntoIterator<Item = &'a String>) -> Bodies {
    let mut out = Bodies::new();
    for l in lines {
        *out.entry(body(l).to_string()).or_default() += 1;
    }
    out
}

fn from_name(name: &str) -> Option<(String, String)> {
    let m = HINT.captures(name)?;
    Some((m[1].to_string(), HINT.replace(name, "").into_owned()))
}

fn has_area(r: Rect) -> bool {
    r.2 - r.0 >= 1
}

fn inside(a: Rect, b: Rect) -> bool {
    a.1 >= b.1 - 2 && a.3 <= b.3 + 2 && a.0 >= b.0 - 2
}

fn rank(role: &str) -> u8 {
    ROLE_RANK.iter().find(|(r, _)| *r == role).map_or(9, |(_, n)| *n)
}

impl Desk<'_> {
    pub fn snapshot(&mut self, hwnd: isize, look: &Look) -> Res<String> {
        if win::blocked(win::pid_of(hwnd)) {
            return Err(Fail::hint(
                "this window runs as administrator; Windows blocks control from normal apps",
                "start the terminal as administrator, or use wisply read / shot",
            )
            .into());
        }
        let skip = if Desk::is_browser(hwnd) && !look.web {
            win::page_area(hwnd).or_else(|| uia::page_rect(hwnd))
        } else {
            None
        };
        let t0 = Instant::now();
        let mut items = uia::collect(hwnd, look.text, skip);
        if items.len() < 3 && Desk::is_chromium(hwnd) && t0.elapsed() < STUCK {
            thread::sleep(Duration::from_millis(400));
            items = uia::collect(hwnd, look.text, skip);
        }
        let filt = look.f.as_deref().map(terms);
        let mut lines: Vec<String> = Vec::new();
        let mut refs: Vec<(String, El)> = Vec::new();
        let mut row: Option<(usize, Rect, String)> = None;
        let mut ft: HashMap<usize, Vec<u8>> = HashMap::new();
        let mut pairs: Vec<Value> = Vec::new();
        for el in items {
            let (role, name, extra) = el.describe();
            let (mut name, extra) =
                (BIDI.replace_all(&name, "").into_owned(), BIDI.replace_all(&extra, "").into_owned());
            if let Some((combo, rest)) = from_name(&name) {
                pairs.push(json!([combo, rest]));
                name = rest;
            } else if let Some(ak) = el.shortcut().filter(|_| !name.is_empty()) {
                pairs.push(json!([ak, name]));
            }
            if role == "text" && (name.is_empty() || name.chars().count() > 120) {
                continue;
            }
            if name.is_empty() && NAMELESS.contains(&role) && extra.is_empty() {
                continue;
            }
            let rect = el.rect();
            let key = match el.runtime_id() {
                Some(id) if !id.is_empty() => format!("r:{id:?}"),
                _ => format!("k:{role}|{name}|{rect:?}"),
            };
            let r = self.st.next_ref(key);
            refs.push((r.clone(), el));
            if let Some((at, area, row_name)) = &row
                && (role == "edit" || role == "text")
                && inside(rect, *area)
            {
                let val = VALUE
                    .captures(&extra)
                    .map(|m| m[1].to_string())
                    .unwrap_or_else(|| if role == "text" { name.clone() } else { String::new() });
                if !val.is_empty() && val != *row_name && lines[*at].chars().count() < 160 {
                    lines[*at] += &format!(" | {val}");
                }
                continue;
            }
            row = None;
            if let Some(filt) = &filt {
                let t = tiers(filt, &[name.as_str(), role, extra.as_str()]);
                if !t.iter().any(|x| *x > 0) {
                    continue;
                }
                ft.insert(lines.len(), t);
            }
            if role == "text" {
                lines.push(format!("  {name}"));
                continue;
            }
            let label = short(&name, 60);
            let quoted = if label.is_empty() { String::new() } else { format!(" \"{}\"", label.replace('"', "'")) };
            lines.push(format!("{r} {role}{quoted}{extra}"));
            if role == "listitem" || role == "dataitem" {
                row = Some((lines.len() - 1, rect, name));
            }
        }
        let count = refs.len();
        self.st.refs = refs;
        self.st.snap_t = now();
        self.st.snap_hwnd = hwnd;
        if !pairs.is_empty() {
            keys::harvest(&self.d.home, &win::exe_of_window(hwnd).to_lowercase(), &pairs);
        }
        let mut folded = 0;
        if filt.is_some() {
            let rows: Vec<(Vec<u8>, &str)> =
                lines.iter().enumerate().map(|(i, l)| (ft.get(&i).cloned().unwrap_or_default(), l.as_str())).collect();
            lines = best_only(&rows).into_iter().map(String::from).collect();
        } else {
            if !look.text {
                self.st.full = Some((hwnd, now(), lines.clone()));
            }
            if !look.all {
                (lines, folded) = fold(&lines);
            }
        }
        let hidden = if skip.is_some() { ", browser page hidden: use wisply snap for the page" } else { "" };
        let head = self.header(hwnd, &format!(" ({count} controls{hidden})"));
        let wref = self.wref(hwnd);
        if lines.is_empty() {
            lines.push(format!("(no controls found: try wisply read {wref} for screen text)"));
        }
        if folded > 0 {
            lines.push(format!("({folded} repeated lines folded: wisply snap {wref} --all)"));
        }
        Ok(format!("{head}\n{}", lines.join("\n")))
    }

    fn full_lines(&self, hwnd: isize) -> Option<&Vec<String>> {
        self.st.full.as_ref().filter(|f| f.0 == hwnd).map(|f| &f.2)
    }

    pub fn before_action(&mut self, hwnd: isize) -> Option<HashSet<String>> {
        if self.st.slow.contains(&hwnd) || !win::alive(hwnd) {
            return None;
        }
        if let Some((h, at, lines)) = &self.st.full
            && *h == hwnd
            && now() - at < FRESH_S
        {
            return Some(lines.iter().cloned().collect());
        }
        let t0 = Instant::now();
        self.snapshot(hwnd, &Look::default()).ok()?;
        if t0.elapsed() > SLOW {
            self.st.slow.insert(hwnd);
            return None;
        }
        self.full_lines(hwnd).map(|l| l.iter().cloned().collect())
    }

    pub fn after_action(
        &mut self,
        hwnd: isize,
        before: Option<HashSet<String>>,
        wait: f64,
        quiet: Option<f64>,
    ) -> String {
        let Some(before) = before else { return String::new() };
        let before = bodies(&before);
        let t0 = Instant::now();
        let (mut last, mut seen, mut lines): (Option<Bodies>, Bodies, Vec<String>) = (None, before.clone(), Vec::new());
        for step in LOOKS_MS.into_iter().chain(std::iter::repeat(100)) {
            if t0.elapsed().as_secs_f64() >= wait {
                break;
            }
            thread::sleep(Duration::from_millis(step));
            if !win::alive(hwnd) {
                return " (window closed)".into();
            }
            if self.snapshot(hwnd, &Look::default()).is_err() {
                return String::new();
            }
            let Some(now_lines) = self.full_lines(hwnd) else { return String::new() };
            lines.clone_from(now_lines);
            seen = bodies(&lines);
            if seen != before {
                if last.as_ref() == Some(&seen) {
                    break;
                }
                last = Some(seen.clone());
            } else if last.is_none() && quiet.is_some_and(|q| t0.elapsed().as_secs_f64() >= q) {
                break;
            }
        }
        if seen == before {
            return String::new();
        }
        let mut left = before.clone();
        let added: Vec<&String> = lines
            .iter()
            .filter(|l| match left.get_mut(body(l)) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    false
                }
                _ => true,
            })
            .collect();
        let gone: usize = left.values().sum();
        if added.is_empty() {
            return format!(" (-{gone} gone)");
        }
        let gone_text = if gone > 0 { format!(", -{gone} gone") } else { String::new() };
        let shown: Vec<&str> = added.iter().take(DIFF_LINES).map(|s| s.as_str()).collect();
        let mut s = format!(" (+{} new{gone_text})\n{}", added.len(), shown.join("\n"));
        if added.len() > shown.len() {
            s += &format!("\n... +{} more (wisply snap {})", added.len() - shown.len(), self.wref(hwnd));
        }
        s
    }

    pub fn element(&self, r: &str) -> Res<El> {
        self.st
            .refs
            .iter()
            .find(|(k, _)| k == r)
            .map(|(_, el)| el.clone())
            .ok_or_else(|| Fail::hint(format!("{r} is unknown or from an older snapshot"), "wisply snap").into())
    }

    pub fn center(el: &El) -> Res<(i32, i32)> {
        let mut rect = el.live_rect();
        if !has_area(rect) && el.scroll_into_view() {
            rect = el.live_rect();
        }
        let (l, t, r, b) = rect;
        if !has_area(rect) {
            return Err(Fail::hint("element has no position on screen", "wisply snap").into());
        }
        Ok(((l + r) / 2, (t + b) / 2))
    }

    pub fn by_text(&mut self, hwnd: isize, text: &str, roles: Option<&[&str]>) -> Res<Option<(String, El)>> {
        let tl = text.to_lowercase();
        let tl_loose = loose(text);
        for attempt in 0..2 {
            if attempt > 0 || self.st.refs.is_empty() || now() - self.st.snap_t > FRESH_S || self.st.snap_hwnd != hwnd {
                self.snapshot(hwnd, &Look::default())?;
            }
            let found = self
                .best_ref(&tl, roles, str::to_lowercase)
                .or_else(|| if tl_loose.is_empty() { None } else { self.best_ref(&tl_loose, roles, loose) });
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    fn best_ref(&self, want: &str, roles: Option<&[&str]>, shape: fn(&str) -> String) -> Option<(String, El)> {
        let words = [want.to_string()];
        let mut best: Option<(u8, u8, String, El)> = None;
        for (r, el) in &self.st.refs {
            let role = el.role();
            if roles.is_some_and(|list| !list.contains(&role)) {
                continue;
            }
            let name = shape(&el.name());
            let hit = if name == want { 4 } else { tiers(&words, &[name.as_str()])[0] };
            if hit == 0 {
                continue;
            }
            let better = best.as_ref().is_none_or(|(h, k, ..)| hit > *h || (hit == *h && rank(role) < *k));
            if better {
                best = Some((hit, rank(role), r.clone(), el.clone()));
            }
        }
        best.map(|(_, _, r, el)| (r, el))
    }
}

pub fn snap(x: &mut Desk, c: &Call) -> Res<String> {
    let hwnd = x.target(c.pos.first().map(String::as_str))?;
    let look = Look::of(c);
    let text = x.snapshot(hwnd, &look)?;
    if ["f", "text", "force", "all"].iter().any(|k| c.flags.contains_key(*k)) {
        return Ok(x.cap(&text, "app-snap", Some(SNAP_LINES), OUT_CHARS));
    }
    let (head, rest) = text.split_once('\n').unwrap_or((text.as_str(), ""));
    if x.st.last_snap.get(&hwnd) == Some(&text) {
        return Ok(format!("{head}\nunchanged since last snap (refs still valid)"));
    }
    x.st.last_snap.insert(hwnd, text.clone());
    let exe = win::exe_of_window(hwnd).to_lowercase();
    let lines = x.full_lines(hwnd).cloned();
    let old = match &lines {
        Some(l) => x.st.last_lines.insert(hwnd, (now(), l.clone())),
        None => x.st.last_lines.remove(&hwnd),
    };
    let wref = x.wref(hwnd);
    let delta = match (&lines, c.on("full") || c.on("web")) {
        (Some(l), false) => changes(old.as_ref(), l, &wref, now()),
        _ => None,
    };
    if let Some(delta) = delta {
        let shown: String = rest.split('\n').take(SNAP_LINES).collect::<Vec<_>>().join("\n");
        x.ctx.cut += shown.chars().count().min(OUT_CHARS).saturating_sub(delta.chars().count());
        return Ok(x.cap(&format!("{head}\n{delta}"), "app-snap", Some(SNAP_LINES), OUT_CHARS));
    }
    let hint = keys::hint(&x.d.home, &exe);
    let text = format!("{head}{hint}\n{rest}");
    let text = if c.on("full") || c.on("web") { text } else { brain::prune(x.d, x.ctx, &text, &format!("app:{exe}")) };
    Ok(x.cap(&text, "app-snap", Some(SNAP_LINES), OUT_CHARS))
}

#[cfg(test)]
mod tests {
    use super::{bodies, body, has_area};

    #[test]
    fn an_element_scrolled_out_of_view_has_no_area() {
        assert!(!has_area((0, 0, 0, 0)));
        assert!(!has_area((40, 10, 40, 30)));
        assert!(has_area((40, 10, 41, 30)));
    }

    #[test]
    fn a_control_that_only_got_another_ref_is_no_news() {
        let of = |l: &[&str]| bodies(&l.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
        assert_eq!(
            of(&["d8 menuitem \"System\"", "d2 button \"Go\""]),
            of(&["d2 button \"Go\"", "d12 menuitem \"System\""])
        );
        assert_ne!(of(&["d3 checkbox \"A\" [ ]"]), of(&["d3 checkbox \"A\" [x]"]));
        assert_ne!(
            of(&["d3 button \"X\""]),
            of(&["d3 button \"X\"", "d4 button \"X\""]),
            "one more of the same is news"
        );
        assert_eq!(body("  d text"), "  d text");
    }
}
