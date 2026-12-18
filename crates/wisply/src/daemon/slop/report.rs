use std::collections::HashMap;

use serde_json::{Value, json};

const PER_RULE_COST: usize = 3;
const PER_RULE_SHOWN: usize = 4;
pub const AREAS: &[&str] = &["look", "words", "docs", "launch", "code", "sec", "speed", "media"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum Sev {
    High,
    Medium,
    Low,
    Info,
}

impl Sev {
    pub fn word(self) -> &'static str {
        match self {
            Sev::High => "high",
            Sev::Medium => "medium",
            Sev::Low => "low",
            Sev::Info => "info",
        }
    }

    pub fn parse(text: &str) -> Option<Sev> {
        match text {
            "high" => Some(Sev::High),
            "medium" => Some(Sev::Medium),
            "low" => Some(Sev::Low),
            "info" => Some(Sev::Info),
            _ => None,
        }
    }

    fn cost(self) -> u32 {
        match self {
            Sev::High => 12,
            Sev::Medium => 5,
            Sev::Low => 2,
            Sev::Info => 0,
        }
    }
}

pub struct Meta {
    pub id: &'static str,
    pub sev: Sev,
    pub why: &'static str,
    pub fix: &'static str,
}

impl Meta {
    pub fn hit(&self, file: impl Into<String>, line: usize) -> Hit {
        Hit::new(self.sev, self.id, file, line, self.why, self.fix)
    }
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub sev: Sev,
    pub rule: String,
    pub file: String,
    pub line: usize,
    pub unit: &'static str,
    pub why: String,
    pub fix: String,
}

impl Hit {
    pub fn new(
        sev: Sev,
        rule: impl Into<String>,
        file: impl Into<String>,
        line: usize,
        why: impl Into<String>,
        fix: impl Into<String>,
    ) -> Hit {
        Hit { sev, rule: rule.into(), file: file.into(), line, unit: "", why: why.into(), fix: fix.into() }
    }

    pub fn unit(mut self, unit: &'static str) -> Hit {
        self.unit = unit;
        self
    }

    pub fn more(mut self, detail: impl AsRef<str>) -> Hit {
        let detail = detail.as_ref();
        if !detail.is_empty() {
            self.why = format!("{} ({detail})", self.why);
        }
        self
    }

    pub fn sev(mut self, sev: Sev) -> Hit {
        self.sev = sev;
        self
    }

    pub fn at(&self) -> String {
        match (self.line, self.unit) {
            (0, _) => self.file.clone(),
            (n, "") => format!("{}:{n}", self.file),
            (n, u) => format!("{}:{u}{n}", self.file),
        }
    }

    fn area(&self) -> &str {
        self.rule.split('.').next().unwrap_or("")
    }
}

pub struct Report {
    pub target: String,
    pub checked: Vec<String>,
    pub hits: Vec<Hit>,
    pub notes: Vec<String>,
}

pub fn grade(score: u32) -> &'static str {
    match score {
        90.. => "clean",
        75..=89 => "small tells",
        50..=74 => "looks AI-made",
        _ => "AI slop",
    }
}

impl Report {
    pub fn new(target: impl Into<String>) -> Report {
        Report { target: target.into(), checked: Vec::new(), hits: Vec::new(), notes: Vec::new() }
    }

    pub fn count(&self, sev: Sev) -> usize {
        self.hits.iter().filter(|h| h.sev == sev).count()
    }

    fn cost(&self, area: Option<&str>) -> u32 {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut cost = 0u32;
        for h in self.hits.iter().filter(|h| area.is_none_or(|a| h.area() == a)) {
            let n = seen.entry(h.rule.as_str()).or_default();
            *n += 1;
            if *n <= PER_RULE_COST {
                cost += h.sev.cost();
            }
        }
        cost
    }

    pub fn score(&self) -> u32 {
        100u32.saturating_sub(self.cost(None))
    }

    pub fn areas(&self) -> Vec<(&'static str, u32)> {
        AREAS
            .iter()
            .filter(|a| self.hits.iter().any(|h| h.area() == **a && h.sev != Sev::Info))
            .map(|a| (*a, 100u32.saturating_sub(self.cost(Some(a)))))
            .collect()
    }

    pub fn worst(&self) -> Option<Sev> {
        self.hits.iter().map(|h| h.sev).filter(|s| *s != Sev::Info).min()
    }

    pub fn sorted(&mut self) {
        self.hits.sort_by(|a, b| (a.sev, &a.rule, &a.file, a.line).cmp(&(b.sev, &b.rule, &b.file, b.line)));
        self.hits.dedup_by(|a, b| a.rule == b.rule && a.file == b.file && a.line == b.line);
    }

    fn summary(&self) -> String {
        let parts: Vec<String> = [Sev::High, Sev::Medium, Sev::Low, Sev::Info]
            .into_iter()
            .filter(|s| self.count(*s) > 0)
            .map(|s| format!("{} {}", self.count(s), s.word()))
            .collect();
        if parts.is_empty() { "no findings".into() } else { parts.join(", ") }
    }

    pub fn text(&self) -> String {
        let score = self.score();
        let checked =
            if self.checked.is_empty() { String::new() } else { format!(" (checked: {})", self.checked.join(", ")) };
        let mut lines =
            vec![format!("[slop] {}: {score}/100 {} | {}{checked}", self.target, grade(score), self.summary())];
        let areas = self.areas();
        if !areas.is_empty() {
            let parts: Vec<String> = areas.iter().map(|(a, s)| format!("{a} {s}")).collect();
            lines.push(format!("areas: {} (others clean)", parts.join(", ")));
        }
        let mut shown: HashMap<&str, usize> = HashMap::new();
        let mut hidden: Vec<(&str, usize)> = Vec::new();
        for h in &self.hits {
            let n = shown.entry(h.rule.as_str()).or_default();
            *n += 1;
            if *n > PER_RULE_SHOWN {
                match hidden.iter_mut().find(|(r, _)| *r == h.rule) {
                    Some((_, c)) => *c += 1,
                    None => hidden.push((h.rule.as_str(), 1)),
                }
                continue;
            }
            lines.push(format!("{:<6} {} {} {} -> {}", h.sev.word(), h.at(), h.rule, h.why, h.fix));
        }
        for (rule, n) in hidden {
            lines.push(format!("       ... {n} more {rule} (all of them: --json)"));
        }
        lines.extend(self.notes.iter().map(|n| format!("! {n}")));
        if self.count(Sev::High) + self.count(Sev::Medium) > 0 {
            lines.push("next: fix high and medium first, then run the same wisply slop again".into());
        }
        lines.join("\n")
    }

    pub fn json(&self) -> String {
        let hits: Vec<Value> = self
            .hits
            .iter()
            .map(|h| {
                json!({"severity": h.sev.word(), "rule": h.rule, "area": h.area(), "file": h.file,
                       "line": h.line, "unit": h.unit, "why": h.why, "fix": h.fix})
            })
            .collect();
        let score = self.score();
        let counts = json!({"high": self.count(Sev::High), "medium": self.count(Sev::Medium),
                            "low": self.count(Sev::Low), "info": self.count(Sev::Info)});
        let areas: serde_json::Map<String, Value> =
            self.areas().into_iter().map(|(a, s)| (a.to_string(), json!(s))).collect();
        serde_json::to_string_pretty(&json!({
            "target": self.target, "score": score, "grade": grade(score), "areas": areas, "checked": self.checked,
            "counts": counts, "findings": hits, "notes": self.notes
        }))
        .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_caps_each_rule_and_text_lists_the_worst_first() {
        let mut r = Report::new("site");
        r.checked.push("2 files".into());
        for line in 1..=6 {
            r.hits.push(Hit::new(Sev::Low, "design.glow", "a.tsx", line, "glow", "drop it"));
        }
        r.hits.push(Hit::new(Sev::High, "sec.key", "b.ts", 3, "key", "rotate"));
        r.hits.push(Hit::new(Sev::Info, "image.ai-label", "c.png", 0, "label", "keep it"));
        r.sorted();
        assert_eq!(r.score(), 100 - 12 - 3 * 2);
        let text = r.text();
        let first: Vec<&str> = text.lines().take(3).collect();
        assert_eq!(first[0], "[slop] site: 82/100 small tells | 1 high, 6 low, 1 info (checked: 2 files)");
        assert_eq!(first[1], "areas: sec 88 (others clean)");
        assert_eq!(first[2], "high   b.ts:3 sec.key key -> rotate");
        assert!(text.contains("... 2 more design.glow"));
        let v: Value = serde_json::from_str(&r.json()).unwrap();
        assert_eq!(v["score"], 82);
        assert_eq!(v["findings"].as_array().unwrap().len(), 8);
        assert_eq!(v["findings"][0]["area"], "sec");
        assert_eq!(Hit::new(Sev::Low, "x.y", "d.pptx", 3, "", "").unit("slide").at(), "d.pptx:slide3");
        assert_eq!(grade(49), "AI slop");
        assert_eq!(r.worst(), Some(Sev::High));
        assert_eq!(v["areas"]["sec"], 88);
        let h = Hit::new(Sev::Low, "words.x", "a.md", 2, "dashes", "cut").more("7 per 1000 words").sev(Sev::Medium);
        assert_eq!((h.why.as_str(), h.sev), ("dashes (7 per 1000 words)", Sev::Medium));
    }
}
