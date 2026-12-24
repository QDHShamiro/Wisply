//! Fits the status line into the window. Claude Code cuts a longer line off at the right, where the plan limits stand.
//! What matters least goes first, and the rest stays whole.

use super::render::paint;

/// Columns that Claude Code needs beside the line for its own spacing.
const MARGIN: usize = 4;
/// A window that says it is narrower than this says nothing useful.
const NARROWEST: usize = 24;
/// A task cut shorter than this tells nothing.
const TASK_LEAST: usize = 12;
const ESC: char = '\u{1b}';
const DIM: u8 = 238;
const GREY: u8 = 245;

#[derive(Clone, Copy)]
enum Give {
    /// Takes the shorter form of a part.
    Short,
    /// Leaves the part out.
    Out,
}

/// What a line that is too long gives up, one after the other.
const GIVES: [(&str, Give); 16] = [
    ("limit5h", Give::Short),
    ("limitweek", Give::Short),
    ("saved", Give::Out),
    ("pc", Give::Short),
    ("branch", Give::Short),
    ("price", Give::Out),
    ("credits", Give::Out),
    ("repo", Give::Out),
    ("jobs", Give::Out),
    ("pc", Give::Out),
    ("context", Give::Short),
    ("github", Give::Out),
    ("agents", Give::Out),
    ("branch", Give::Out),
    ("model", Give::Out),
    ("limitweek", Give::Out),
];

/// One part of the line, with a shorter form when it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: &'static str,
    pub text: String,
    pub short: Option<String>,
}

impl Piece {
    pub fn new(name: &'static str, text: String) -> Piece {
        Piece { name, text, short: None }
    }

    pub fn or(mut self, short: String) -> Piece {
        self.short = Some(short);
        self
    }
}

/// The columns a line may take in a window that is `columns` wide, as Claude Code writes it into `COLUMNS`.
pub fn room(columns: &str) -> Option<usize> {
    columns.trim().parse::<usize>().ok().filter(|c| *c >= NARROWEST).map(|c| c - MARGIN)
}

fn columns_of(c: char) -> usize {
    match u32::from(c) {
        0x200d | 0xfe00..=0xfe0f | 0x0300..=0x036f => 0,
        0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 => 2,
        0x1f300..=0x1faff | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// The columns `text` takes on the screen: colors take none, an emoji takes two.
pub fn width(text: &str) -> usize {
    let mut color = false;
    let mut sum = 0;
    for c in text.chars() {
        match (color, c) {
            (true, 'm') => color = false,
            (true, _) => {}
            (false, ESC) => color = true,
            (false, _) => sum += columns_of(c),
        }
    }
    sum
}

/// `text` in at most `room` columns; a cut one ends with dots. The colors stay whole.
fn cut(text: &str, room: usize, ascii: bool) -> String {
    if width(text) <= room {
        return text.to_string();
    }
    let dots = if ascii { "..." } else { "\u{2026}" };
    let room = room.saturating_sub(width(dots));
    let (mut out, mut color, mut used) = (String::new(), false, 0);
    for c in text.chars() {
        if !color && c != ESC {
            used += columns_of(c);
            if used > room {
                break;
            }
        }
        color = if color { c != 'm' } else { c == ESC };
        out.push(c);
    }
    format!("{}{ESC}[0m{}", out.trim_end(), paint(GREY, dots))
}

pub fn row(mut pieces: Vec<Piece>, room: Option<usize>, ascii: bool) -> String {
    let gap = format!(" {} ", paint(GREY, if ascii { "|" } else { "\u{b7}" }));
    let wide = |pieces: &[Piece]| {
        let gaps = pieces.len().saturating_sub(1) * width(&gap);
        pieces.iter().map(|p| width(&p.text)).sum::<usize>() + gaps
    };
    for (name, give) in GIVES {
        if room.is_none_or(|room| wide(&pieces) <= room) {
            break;
        }
        match give {
            Give::Short => {
                for piece in pieces.iter_mut().filter(|p| p.name == name) {
                    if let Some(short) = piece.short.take() {
                        piece.text = short;
                    }
                }
            }
            Give::Out => pieces.retain(|p| p.name != name),
        }
    }
    pieces.into_iter().map(|p| p.text).collect::<Vec<_>>().join(&gap)
}

/// The second row: the task and its clock. The clock stays whole, the task gives way.
pub fn under(task: Option<String>, clock: Option<String>, room: Option<usize>, ascii: bool) -> String {
    let gap = format!(" {} ", paint(DIM, if ascii { "-" } else { "\u{b7}" }));
    let Some(room) = room else { return task.into_iter().chain(clock).collect::<Vec<_>>().join(&gap) };
    let clock = clock.map(|c| cut(&c, room, ascii));
    let left = room.saturating_sub(clock.as_deref().map_or(0, |c| width(c) + width(&gap)));
    let task = task.filter(|t| width(t) <= left || left >= TASK_LEAST).map(|t| cut(&t, left, ascii));
    task.into_iter().chain(clock).collect::<Vec<_>>().join(&gap)
}

#[cfg(test)]
mod tests {
    use super::super::render::plain;
    use super::*;

    fn pieces() -> Vec<Piece> {
        vec![
            Piece::new("branch", paint(33, "feat/a-rather-long-name")).or(paint(33, "feat/a-rather\u{2026}")),
            Piece::new("model", "Opus high".into()),
            Piece::new("context", "---------- 42% 34k".into()).or("42% 34k".into()),
            Piece::new("price", "$0.02/step".into()),
            Piece::new("limit5h", "5h 12% resets 3h10m".into()).or("5h 12% 3h10m".into()),
            Piece::new("limitweek", "week 40% resets 2d4h".into()).or("week 40% 2d4h".into()),
            Piece::new("saved", "saved 42k tokens".into()),
        ]
    }

    #[test]
    fn a_wide_window_shows_everything_and_a_narrow_one_what_matters() {
        let full = row(pieces(), None, true);
        assert_eq!(row(pieces(), Some(width(&full)), true), full);
        let at = |room: usize| plain(&row(pieces(), Some(room), true));
        assert_eq!(
            at(width(&full) - 1),
            "feat/a-rather-long-name | Opus high | ---------- 42% 34k | $0.02/step | 5h 12% 3h10m | \
             week 40% resets 2d4h | saved 42k tokens"
        );
        assert_eq!(at(76), "feat/a-rather\u{2026} | Opus high | 42% 34k | 5h 12% 3h10m | week 40% 2d4h");
        assert_eq!(at(40), "42% 34k | 5h 12% 3h10m | week 40% 2d4h");
        assert_eq!(at(10), "42% 34k | 5h 12% 3h10m");
        for room in 24..=width(&full) {
            assert!(width(&row(pieces(), Some(room), true)) <= room, "{room}: {}", at(room));
        }
    }

    #[test]
    fn the_clock_stays_whole_and_the_task_gives_way() {
        let task = || Some(format!("{} {}", paint(33, "task 40%"), paint(252, "Running the tests")));
        let clock = || Some(paint(252, "3m left"));
        assert_eq!(plain(&under(task(), clock(), None, true)), "task 40% Running the tests - 3m left");
        assert_eq!(plain(&under(task(), clock(), Some(36), true)), "task 40% Running the tests - 3m left");
        assert_eq!(plain(&under(task(), clock(), Some(30), false)), "task 40% Running th\u{2026} \u{b7} 3m left");
        assert_eq!(plain(&under(task(), clock(), Some(20), false)), "3m left");
        assert_eq!(plain(&under(task(), None, Some(20), true)), "task 40% Running...");
        assert_eq!(under(None, None, Some(20), true), "");
    }

    #[test]
    fn a_cut_text_ends_its_color_and_counts_wide_signs() {
        let out = cut(&paint(33, "one two three"), 8, false);
        assert_eq!(plain(&out), "one two\u{2026}");
        assert!(out.contains("two\u{1b}[0m"), "{out:?}");
        assert_eq!(width("\u{1f4c1} ok"), 5);
        assert_eq!(width(&paint(33, "caf\u{e9}")), 4);
        assert_eq!(plain(&cut("\u{1f4c1}\u{1f4c1}\u{1f4c1}", 4, false)), "\u{1f4c1}\u{2026}");
    }

    #[test]
    fn the_room_comes_from_the_columns_of_the_window() {
        assert_eq!(room("120"), Some(116));
        assert_eq!(room(" 80 "), Some(76));
        assert_eq!((room(""), room("0"), room("10"), room("wide")), (None, None, None, None));
    }
}
