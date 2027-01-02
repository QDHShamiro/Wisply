//! Words, numbers, times and animated values of the script language.

use std::collections::BTreeMap;

use anyhow::{Result, anyhow, bail};
use motion_core::{Anim, Ease, Key};

/// Splits a line at spaces, leaving quotes and brackets whole. `//` at the
/// start of a word begins a comment.
pub fn words(line: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let (mut word, mut open, mut depth, mut begun) = (String::new(), false, 0, false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if open => match chars.next() {
                Some('n') => word.push('\n'),
                Some(o) => word.push(o),
                None => bail!("a \\ at the end of the line"),
            },
            '"' => {
                open = !open;
                begun = true;
            }
            '/' if !open && !begun && word.is_empty() && chars.peek() == Some(&'/') => break,
            c if c.is_whitespace() && !open && depth == 0 => {
                if begun || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                begun = false;
            }
            c => {
                if !open {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                }
                word.push(c);
            }
        }
    }
    if open {
        bail!("a \" is not closed");
    }
    if depth != 0 {
        bail!("brackets do not match");
    }
    if begun || !word.is_empty() {
        out.push(word);
    }
    Ok(out)
}

/// Puts in `$name` and works out `{i*40}`.
pub fn fill(line: &str, vars: &BTreeMap<String, String>) -> Result<String> {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(['$', '{']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        if rest[at..].starts_with('$') {
            let len = tail.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(tail.len());
            match vars.get(&tail[..len]) {
                Some(v) => out.push_str(v),
                None if len == 0 || tail.starts_with(|c: char| c.is_ascii_digit()) => {
                    out.push('$');
                    out.push_str(&tail[..len]);
                }
                None => bail!("${} is not set | let {} = ...", &tail[..len], &tail[..len]),
            }
            rest = &tail[len..];
        } else {
            let end = tail.find('}').ok_or_else(|| anyhow!("a {{ is not closed"))?;
            match tail[..end].trim() {
                "" => out.push_str("{}"),
                sum => out.push_str(&number(calc(sum, vars)?)),
            }
            rest = &tail[end + 1..];
        }
    }
    out.push_str(rest);
    Ok(out)
}

fn number(v: f64) -> String {
    let v = (v * 1e4).round() / 1e4;
    format!("{}", v + 0.0)
}

/// Works out `+ - * / %`, brackets, `sin cos abs round min max rnd`.
pub fn calc(text: &str, vars: &BTreeMap<String, String>) -> Result<f64> {
    let mut c = Calc { s: text.as_bytes(), at: 0, text, vars, deep: 0 };
    let v = c.sum()?;
    c.skip();
    if c.at < c.s.len() {
        bail!("cannot read '{}' in {{{text}}}", &text[c.at..]);
    }
    if !v.is_finite() {
        bail!("{{{text}}} is not a number");
    }
    Ok(v)
}

struct Calc<'a> {
    s: &'a [u8],
    at: usize,
    text: &'a str,
    vars: &'a BTreeMap<String, String>,
    deep: u32,
}

impl Calc<'_> {
    fn skip(&mut self) {
        while self.s.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.skip();
        let hit = self.s.get(self.at) == Some(&c);
        self.at += usize::from(hit);
        hit
    }

    fn sum(&mut self) -> Result<f64> {
        let mut v = self.product()?;
        loop {
            if self.eat(b'+') {
                v += self.product()?;
            } else if self.eat(b'-') {
                v -= self.product()?;
            } else {
                return Ok(v);
            }
        }
    }

    fn product(&mut self) -> Result<f64> {
        let mut v = self.one()?;
        loop {
            if self.eat(b'*') {
                v *= self.one()?;
            } else if self.eat(b'/') {
                v /= self.one()?;
            } else if self.eat(b'%') {
                v = v.rem_euclid(self.one()?);
            } else {
                return Ok(v);
            }
        }
    }

    fn one(&mut self) -> Result<f64> {
        self.deep += 1;
        if self.deep > 200 {
            bail!("{{{}}} is too deep", self.text);
        }
        let v = self.atom();
        self.deep -= 1;
        v
    }

    fn atom(&mut self) -> Result<f64> {
        if self.eat(b'-') {
            return Ok(-self.one()?);
        }
        if self.eat(b'(') {
            let v = self.sum()?;
            if !self.eat(b')') {
                bail!("a bracket is not closed in {{{}}}", self.text);
            }
            return Ok(v);
        }
        let from = self.at;
        while self.s.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_')) {
            self.at += 1;
        }
        let word = &self.text[from..self.at];
        if let Ok(v) = word.parse() {
            return Ok(v);
        }
        if self.eat(b'(') {
            let a = self.sum()?;
            let b = if self.eat(b',') { Some(self.sum()?) } else { None };
            if !self.eat(b')') {
                bail!("a bracket is not closed in {{{}}}", self.text);
            }
            return Ok(match (word, b) {
                ("sin", None) => a.to_radians().sin(),
                ("cos", None) => a.to_radians().cos(),
                ("abs", None) => a.abs(),
                ("round", None) => a.round(),
                ("rnd", None) => ((a * 12.9898).sin() * 43758.5453).rem_euclid(1.0),
                ("min", Some(b)) => a.min(b),
                ("max", Some(b)) => a.max(b),
                _ => bail!("unknown function '{word}' in {{{}}}", self.text),
            });
        }
        let v = self.vars.get(word).and_then(|v| v.parse().ok());
        v.ok_or_else(|| anyhow!("'{word}' in {{{}}} is not a number", self.text))
    }
}

pub fn num(s: &str) -> Result<f64> {
    let v: Option<f64> = s.trim().parse().ok();
    v.filter(|v| v.is_finite()).ok_or_else(|| anyhow!("'{s}' is not a number"))
}

/// Seconds, or beats with a `b` behind (`4b`) at `beat` seconds each.
pub fn secs(s: &str, beat: Option<f64>) -> Result<f64> {
    if let Some(n) = s.strip_suffix('b') {
        let beat = beat.ok_or_else(|| anyhow!("'{s}' counts beats | put `bpm=128` on the video line"))?;
        return Ok(num(n)? * beat);
    }
    num(s.strip_suffix('s').unwrap_or(s))
}

/// A value that may move: `5`, `0>200` over the whole length, `0>200@0.2-1:out`
/// from 0.2 to 1 s, or keys `0@0,200@1:back,0@2`.
pub fn anim(s: &str, length: f64, beat: Option<f64>) -> Result<Anim> {
    let (body, tail) = match s.split_once(':') {
        Some((b, e)) if s.contains('>') => (b, Some(ease(e)?)),
        _ => (s, None),
    };
    if body.contains('>') {
        let (vals, span) = body.split_once('@').unwrap_or((body, ""));
        let (from, to) = match span.split_once('-') {
            Some((a, b)) => (secs(a, beat)?, secs(b, beat)?),
            None if span.is_empty() => (0.0, length),
            None => (secs(span, beat)?, length),
        };
        if to <= from {
            bail!("'{s}' ends before it starts");
        }
        let vals: Vec<f64> = vals.split('>').map(num).collect::<Result<_>>()?;
        let step = (to - from) / (vals.len() - 1) as f64;
        let ease = tail.unwrap_or(Ease::EasyEase);
        let key = |(i, v): (usize, &f64)| Key { t: from + step * i as f64, v: *v, ease };
        return Ok(Anim::Keys(vals.iter().enumerate().map(key).collect()));
    }
    if !s.contains('@') {
        return Ok(Anim::Const(num(s)?));
    }
    let mut keys: Vec<Key> = Vec::new();
    for part in s.split(',') {
        let (v, t) = part.split_once('@').ok_or_else(|| anyhow!("'{part}' needs a time | 200@1.5"))?;
        let (t, e) = match t.split_once(':') {
            Some((t, e)) => (t, ease(e)?),
            None => (t, Ease::EasyEase),
        };
        let t = secs(t, beat)?;
        if let Some(last) = keys.last_mut() {
            if t <= last.t {
                bail!("the times in '{s}' must go up");
            }
            last.ease = e;
        }
        keys.push(Key { t, v: num(v)?, ease: Ease::Linear });
    }
    Ok(Anim::Keys(keys))
}

fn ease(s: &str) -> Result<Ease> {
    Ease::parse(s).ok_or_else(|| {
        let names: Vec<&str> = Ease::NAMED.iter().map(|(n, _)| *n).collect();
        anyhow!("unknown curve '{s}' | {}", names.join(" "))
    })
}

/// `glow`, `glow:0.8` or `glow:0.8(radius=30)`; lists go by comma.
pub struct Part {
    pub name: String,
    pub main: Option<String>,
    pub params: Vec<(String, String)>,
}

pub fn parts(s: &str) -> Result<Vec<Part>> {
    let mut out = Vec::new();
    for p in split(s) {
        let (head, inner) = match p.split_once('(') {
            Some((h, t)) => (h, t.strip_suffix(')').ok_or_else(|| anyhow!("'{p}' has no closing bracket"))?),
            None => (p, ""),
        };
        let (name, main) = match head.split_once(':') {
            Some((n, m)) => (n, Some(m.to_string())),
            None => (head, None),
        };
        let mut params: Vec<(String, String)> = Vec::new();
        for kv in split(inner) {
            match (kv.split_once('='), params.last_mut()) {
                (Some((k, v)), _) => params.push((k.trim().into(), v.trim().into())),
                (None, Some(last)) => {
                    last.1.push(',');
                    last.1.push_str(kv.trim());
                }
                _ => bail!("'{kv}' in '{p}' should be name=value"),
            }
        }
        out.push(Part { name: name.trim().into(), main, params });
    }
    Ok(out)
}

/// Splits at commas outside brackets.
pub fn split(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (Vec::new(), 0, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[from..]);
    out.retain(|p| !p.trim().is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_into_words() {
        let w = words(r#"text "Hi \"you\"\nnow" fill=linear(#fff, #000) x=1 // note"#).unwrap();
        assert_eq!(w, ["text", "Hi \"you\"\nnow", "fill=linear(#fff, #000)", "x=1"]);
        assert_eq!(words("media https://a.b/c.mp4").unwrap().len(), 2);
        assert!(words("text \"Hi").is_err() && words("a (b").is_err());
    }

    #[test]
    fn sums_and_names_are_filled_in() {
        let vars = BTreeMap::from([("i".into(), "3".into()), ("c".into(), "#fff".into())]);
        assert_eq!(fill("x={(i-1)*40+2} fill=$c $5", &vars).unwrap(), "x=82 fill=#fff $5");
        assert_eq!(calc("max(2, -1) * sin(90) % 2", &vars).unwrap(), 0.0);
        assert!(fill("$nope", &vars).is_err() && calc("1/0", &vars).is_err());
        assert!(calc(&"(".repeat(5000), &vars).is_err());
    }

    #[test]
    fn values_move() {
        let a = anim("0>100", 2.0, None).unwrap();
        assert_eq!((a.at(0.0), a.at(1.0).round(), a.at(2.0)), (0.0, 50.0, 100.0));
        let a = anim("-10>10@0.5-1:linear", 4.0, None).unwrap();
        assert_eq!((a.at(0.5), a.at(0.75), a.at(3.0)), (-10.0, 0.0, 10.0));
        let a = anim("0@0,8@2b:hold,4@3", 4.0, Some(0.5)).unwrap();
        assert_eq!((a.at(0.9), a.at(1.0), a.at(3.0)), (0.0, 8.0, 4.0));
        assert!(anim("1>2@3-1", 4.0, None).is_err() && anim("x", 1.0, None).is_err());
    }
}
