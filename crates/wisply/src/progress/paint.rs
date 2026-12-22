pub use super::turn::Clock;

const STEP_SHOWN: usize = 36;
const LAST_SHOWN: usize = 28;
const LABEL: &str = "task ";
const MIDWAY_AT: i64 = 34;
const LATE_AT: i64 = 67;
const ESC: char = '\u{1b}';
const EARLY: u8 = 136;
const MIDWAY: u8 = 33;
const LATE: u8 = 70;
const BRIGHT: u8 = 252;
const GREY: u8 = 245;
const DIM: u8 = 238;
const BAR_CELLS: usize = 10;

fn short(text: &str, max: usize, ascii: bool) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let dots = if ascii { "..." } else { "\u{2026}" };
    let head: String = text.chars().take(max).collect();
    format!("{}{dots}", head.trim_end())
}

fn paint(code: u8, text: &str) -> String {
    format!("{ESC}[38;5;{code}m{text}{ESC}[0m")
}

pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for c in text.chars() {
        match (skipping, c) {
            (true, 'm') => skipping = false,
            (true, _) => {}
            (false, ESC) => skipping = true,
            (false, _) => out.push(c),
        }
    }
    out
}

fn shade(percent: i64) -> u8 {
    if percent >= LATE_AT {
        LATE
    } else if percent >= MIDWAY_AT {
        MIDWAY
    } else {
        EARLY
    }
}

/// `filled` of ten cells as one thin line, the rest of it dark.
pub fn cells(filled: usize, color: u8, ascii: bool) -> String {
    let (full, empty) = if ascii { ("=", "-") } else { ("\u{2501}", "\u{2500}") };
    let filled = filled.min(BAR_CELLS);
    let mut out = String::new();
    for (cell, count, color) in [(full, filled, color), (empty, BAR_CELLS - filled, DIM)] {
        if count > 0 {
            out.push_str(&paint(color, &cell.repeat(count)));
        }
    }
    out
}

fn bar(percent: i64, ascii: bool) -> String {
    let filled = usize::try_from(percent.clamp(0, 100)).unwrap_or(0) / 10;
    format!("{}{}", paint(GREY, LABEL), cells(filled, shade(percent), ascii))
}

fn span(secs: u64, exact: bool) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 if exact && !secs.is_multiple_of(60) => format!("{}m{:02}s", secs / 60, secs % 60),
        60..3600 => format!("{}m", (secs + 30) / 60),
        _ => format!("{}h{:02}m", secs / 3600, secs % 3600 / 60),
    }
}

pub fn clock(clock: &Clock, ascii: bool, german: bool) -> String {
    let pick = |en: &'static str, de: &'static str| if german { de } else { en };
    let dot = if ascii { "-" } else { "\u{b7}" };
    match clock {
        Clock::Done { took } => {
            let tick = if ascii { "ok" } else { "\u{2713}" };
            let done = pick("done after", "fertig nach");
            let waiting = pick("waiting for you", "wartet auf dich");
            paint(LATE, &format!("{tick} {done} {} {dot} {waiting}", span(*took, true)))
        }
        Clock::Running { elapsed, left, late, helpers, helpers_left } => {
            let mut parts = vec![paint(GREY, &span(*elapsed, false))];
            parts.push(match left {
                Some((left, max)) => {
                    let (about, most) = (span(*left, false), span(*max, false));
                    let text = if german {
                        format!("noch ~{about} (max {most})")
                    } else {
                        format!("~{about} left (max {most})")
                    };
                    paint(BRIGHT, &text)
                }
                None => paint(GREY, pick("learning your pace", "lernt noch")),
            });
            if *late {
                parts.push(paint(EARLY, pick("taking longer", "dauert l\u{e4}nger")));
            }
            if *helpers > 0 {
                let word = if german || *helpers == 1 { pick("helper", "Helfer") } else { "helpers" };
                let rest = helpers_left.map(|left| format!(" ~{}", span(left, false))).unwrap_or_default();
                parts.push(paint(GREY, &format!("{helpers} {word}{rest}")));
            }
            parts.join(&format!(" {dot} "))
        }
    }
}

pub fn answer(clock: &Clock, plan: Option<(&str, &str)>, last: Option<(&str, u64)>, german: bool) -> Option<String> {
    let Clock::Running { elapsed, left, late, helpers, helpers_left } = clock else { return None };
    let pick = |en: &'static str, de: &'static str| if german { de } else { en };
    let mut facts = Vec::new();
    if let Some((count, text)) = plan {
        let step = [count, text].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
        facts.push(format!("{} {step}", pick("step", "Schritt")));
    }
    if let Some((tool, ago)) = last {
        let ago = span(ago, false);
        facts.push(if german { format!("zuletzt {tool} (vor {ago})") } else { format!("last {tool} ({ago} ago)") });
    }
    if *helpers > 0 {
        let word = if german || *helpers == 1 { pick("helper", "Helfer") } else { "helpers" };
        let rest = helpers_left.map(|left| format!(" ~{}", span(left, false))).unwrap_or_default();
        facts.push(format!("{helpers} {word}{rest}"));
    }
    if *late {
        facts.push(pick("takes longer than usual", "dauert l\u{e4}nger als sonst").into());
    }
    let ran = span(*elapsed, false);
    let time = match left {
        Some((left, max)) => {
            let (about, most) = (span(*left, false), span(*max, false));
            if german {
                format!("noch ~{about} (max {most}), l\u{e4}uft {ran}")
            } else {
                format!("~{about} left (max {most}), ran {ran}")
            }
        }
        None if german => format!("l\u{e4}uft {ran}, keine Sch\u{e4}tzung"),
        None => format!("ran {ran}, no guess yet"),
    };
    let lines = [
        pick("Wisply: the work goes on.", "Wisply: Die Arbeit l\u{e4}uft weiter.").to_string(),
        facts.join(" \u{b7} "),
        pick(
            "Ask again now and Claude answers. Off: wisply config quickstatus off",
            "Frag gleich nochmal, dann antwortet Claude. Aus: wisply config quickstatus off",
        )
        .to_string(),
        time,
    ];
    Some(lines.into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// The prompt pyramid step: amber while locked, blue while building, green once checked.
pub fn step(text: &str, phase: crate::pyramid::Phase) -> String {
    use crate::pyramid::Phase;
    let code = match phase {
        Phase::Research | Phase::Interview => EARLY,
        Phase::Build => MIDWAY,
        Phase::Checked => LATE,
    };
    paint(code, text)
}

pub fn draw(percent: Option<i64>, count: &str, text: &str, last: Option<&str>, ascii: bool) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(percent) = percent {
        parts.push(bar(percent, ascii));
        parts.push(paint(shade(percent), &format!("{percent}%")));
    }
    if !count.is_empty() {
        parts.push(paint(GREY, count));
    }
    if !text.is_empty() {
        parts.push(paint(BRIGHT, &short(text, STEP_SHOWN, ascii)));
    } else if percent.is_some_and(|p| p >= 100) {
        parts.push(paint(LATE, if ascii { "done" } else { "\u{2713}" }));
    }
    if let Some(last) = last {
        let arrow = if ascii { ">" } else { "\u{203a}" };
        parts.push(paint(GREY, &format!("{arrow} {}", short(last, LAST_SHOWN, ascii))));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}
