use super::*;
use crate::config::Config;

fn talk(count: usize) -> Vec<Segment> {
    (0..count)
        .map(|index| Segment::new(index as f64 * 10.0, index as f64 * 10.0 + 9.0, format!("line {index}")))
        .collect()
}

fn span(start: f64, end: f64) -> Span {
    Span { start, end: Some(end), whole: false }
}

#[test]
fn the_excerpt_is_spread_over_the_part() {
    let config = Config::standard();
    let found = excerpt(&talk(100), &span(0.0, 1000.0), Mode::Steps, &config.watch, &config.analysis).expect("excerpt");
    assert_eq!(found.points.len(), config.analysis.max_points);
    assert_eq!(found.points[0].text, "line 0");
    assert_eq!(found.points[0].at, Some(0.0));
    let last = found.points.last().and_then(|point| point.at).expect("time");
    assert!(last >= 900.0 - 100.0, "{last}");
    assert!(found.steps.is_empty() && found.sounds.is_empty());
}

#[test]
fn only_lines_inside_the_part_count() {
    let config = Config::standard();
    let found =
        excerpt(&talk(100), &span(500.0, 530.0), Mode::Summary, &config.watch, &config.analysis).expect("excerpt");
    let times: Vec<Option<f64>> = found.points.iter().map(|point| point.at).collect();
    assert_eq!(times, [Some(500.0), Some(510.0), Some(520.0)]);
    assert_eq!(found.mode, Mode::Summary);
}

#[test]
fn no_text_in_the_part_gives_no_excerpt() {
    let config = Config::standard();
    assert!(excerpt(&talk(5), &span(900.0, 1000.0), Mode::Steps, &config.watch, &config.analysis).is_none());
    assert!(excerpt(&[], &span(0.0, 10.0), Mode::Steps, &config.watch, &config.analysis).is_none());
}

#[test]
fn a_long_line_is_cut_and_marked() {
    let mut config = Config::standard();
    config.watch.fallback_point_chars = 20;
    let long = vec![Segment::new(0.0, 5.0, "word ".repeat(40))];
    let found = excerpt(&long, &span(0.0, 10.0), Mode::Steps, &config.watch, &config.analysis).expect("excerpt");
    assert!(found.points[0].text.ends_with("..."), "{}", found.points[0].text);
    assert!(found.points[0].text.chars().count() <= 20);
}
