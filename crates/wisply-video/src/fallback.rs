use crate::analysis::{Analysis, Moment};
use crate::captions::Segment;
use crate::config;
use crate::planner::Span;
use crate::schema::Mode;

const TRIMMED: &str = "...";

fn trimmed(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    if line.chars().count() <= most {
        return line;
    }
    let keep = most.saturating_sub(TRIMMED.chars().count());
    format!("{}{TRIMMED}", line.chars().take(keep).collect::<String>().trim_end())
}

pub fn nothing(mode: Mode) -> Analysis {
    Analysis {
        mode,
        summary: String::new(),
        points: Vec::new(),
        steps: Vec::new(),
        sounds: Vec::new(),
        dropped: 0,
        cut: false,
    }
}

pub fn excerpt(
    segments: &[Segment],
    span: &Span,
    mode: Mode,
    watch: &config::Watch,
    analysis: &config::Analysis,
) -> Option<Analysis> {
    let end = span.end.unwrap_or(f64::INFINITY);
    let inside: Vec<&Segment> = segments
        .iter()
        .filter(|part| part.start >= span.start && part.start < end && !part.text.trim().is_empty())
        .collect();
    if inside.is_empty() {
        return None;
    }
    let count = analysis.max_points.min(inside.len());
    let points = (0..count)
        .map(|index| {
            let part = inside[index * inside.len() / count];
            Moment { at: Some(part.start), text: trimmed(&part.text, watch.fallback_point_chars) }
        })
        .collect();
    Some(Analysis { points, ..nothing(mode) })
}

#[cfg(test)]
#[path = "fallback_tests.rs"]
mod tests;
