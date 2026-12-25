//! What a terminal shows after its output: as much of one as the frames of Claude Code need.

use std::ops::Range;

const ESC: char = '\x1b';

pub struct Screen {
    cells: Vec<Vec<char>>,
    width: usize,
    x: usize,
    y: usize,
    /// The start of a code or letter whose end was not printed yet.
    rest: Vec<u8>,
}

/// The second half of a letter that is two columns wide.
const HALF: char = '\0';

fn columns(c: char) -> usize {
    match u32::from(c) {
        0x300..=0x36f | 0x200b..=0x200f | 0xfe00..=0xfe0f => 0,
        0x1100..=0x115f
        | 0x2e80..=0xa4cf
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// How many letters a code at the start of `t` takes, or nothing while its end is missing.
fn code_len(t: &[char]) -> Option<usize> {
    let ends = |from: usize, end: &dyn Fn(char) -> bool| t[from..].iter().position(|c| end(*c)).map(|i| from + i + 1);
    match t.get(1)? {
        '[' => ends(2, &|c| ('@'..='~').contains(&c)),
        ']' | 'P' | '_' | '^' => {
            let end = ends(2, &|c| c == '\x07' || c == ESC)?;
            if t[end - 1] == ESC { t.get(end).map(|_| end + 1) } else { Some(end) }
        }
        '(' | ')' | '#' => t.get(2).map(|_| 3),
        _ => Some(2),
    }
}

impl Screen {
    pub fn new((width, height): (i16, i16)) -> Screen {
        let size = |n: i16| usize::try_from(n).unwrap_or(1).max(1);
        Screen { cells: vec![vec![' '; size(width)]; size(height)], width: size(width), x: 0, y: 0, rest: Vec::new() }
    }

    pub fn is(&self, (width, height): (i16, i16)) -> bool {
        usize::try_from(width).is_ok_and(|w| w == self.width)
            && usize::try_from(height).is_ok_and(|h| h == self.cells.len())
    }

    pub fn feed(&mut self, out: &[u8]) {
        self.rest.extend_from_slice(out);
        let bytes = std::mem::take(&mut self.rest);
        let whole = match std::str::from_utf8(&bytes) {
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            _ => bytes.len(),
        };
        let text: Vec<char> = String::from_utf8_lossy(&bytes[..whole]).chars().collect();
        let mut at = 0;
        while at < text.len() {
            if text[at] != ESC {
                self.put(text[at]);
                at += 1;
                continue;
            }
            let Some(len) = code_len(&text[at..]) else { break };
            self.code(&text[at + 1..at + len]);
            at += len;
        }
        self.rest = text[at..].iter().collect::<String>().into_bytes();
        self.rest.extend_from_slice(&bytes[whole..]);
    }

    fn down(&mut self) {
        if self.y + 1 < self.cells.len() {
            self.y += 1;
        } else {
            self.cells.remove(0);
            self.cells.push(vec![' '; self.width]);
        }
    }

    fn put(&mut self, c: char) {
        match c {
            '\r' => self.x = 0,
            '\n' => self.down(),
            '\x08' => self.x = self.x.saturating_sub(1),
            '\t' => self.x = (self.x / 8 * 8 + 8).min(self.width - 1),
            c if c.is_control() => {}
            c => {
                let wide = columns(c);
                if wide == 0 {
                    return;
                }
                // A full line only ends when something comes after it.
                if self.x + wide > self.width {
                    self.x = 0;
                    self.down();
                }
                self.cells[self.y][self.x] = c;
                if wide == 2 && self.x + 1 < self.width {
                    self.cells[self.y][self.x + 1] = HALF;
                }
                self.x += wide;
            }
        }
    }

    fn wipe(&mut self, row: usize, columns: Range<usize>) {
        let to = columns.end.min(self.width);
        self.cells[row][columns.start.min(to)..to].fill(' ');
    }

    fn code(&mut self, code: &[char]) {
        let (Some('['), Some(end)) = (code.first(), code.last()) else { return };
        // A colour leaves the cursor behind the end of a full line, so the next letter still goes to a new one.
        if *end == 'm' {
            return;
        }
        let args: String = code[1..code.len() - 1].iter().collect();
        if args.starts_with(['?', '>', '<', '=']) {
            return;
        }
        let mut args = args.split(';').map(|a| a.parse::<usize>().unwrap_or(0));
        let (first, second) = (args.next().unwrap_or(0), args.next().unwrap_or(0));
        let (n, height) = (first.max(1), self.cells.len());
        self.x = self.x.min(self.width - 1);
        match end {
            'H' | 'f' => (self.y, self.x) = (n.min(height) - 1, second.max(1).min(self.width) - 1),
            'A' => self.y = self.y.saturating_sub(n),
            'B' => self.y = (self.y + n).min(height - 1),
            'C' => self.x = (self.x + n).min(self.width - 1),
            'D' => self.x = self.x.saturating_sub(n),
            'G' => self.x = n.min(self.width) - 1,
            'd' => self.y = n.min(height) - 1,
            'X' => self.wipe(self.y, self.x..self.x + n),
            'K' => match first {
                0 => self.wipe(self.y, self.x..self.width),
                1 => self.wipe(self.y, 0..self.x + 1),
                _ => self.wipe(self.y, 0..self.width),
            },
            'J' => {
                let rows = match first {
                    0 => {
                        self.wipe(self.y, self.x..self.width);
                        self.y + 1..height
                    }
                    1 => {
                        self.wipe(self.y, 0..self.x + 1);
                        0..self.y
                    }
                    _ => 0..height,
                };
                rows.for_each(|row| self.wipe(row, 0..self.width));
            }
            _ => {}
        }
    }

    pub fn text(&self) -> String {
        let line = |row: &Vec<char>| row.iter().filter(|c| **c != HALF).collect::<String>().trim_end().to_string();
        self.cells.iter().map(line).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(size: (i16, i16), parts: &[&str]) -> String {
        let mut s = Screen::new(size);
        parts.iter().for_each(|p| s.feed(p.as_bytes()));
        s.text()
    }

    #[test]
    fn a_full_line_goes_on_in_the_next_one() {
        assert_eq!(shown((5, 3), &["abcdefg\r\nh"]), "abcde\nfg\nh");
        assert_eq!(shown((5, 3), &["abcde\r\nf"]), "abcde\nf\n");
        assert_eq!(shown((5, 3), &["abcde\x1b[mf"]), "abcde\nf\n");
        assert_eq!(shown((3, 2), &["a\r\nb\r\nc"]), "b\nc");
    }

    #[test]
    fn a_new_frame_replaces_the_old_one() {
        let first = "\x1b[2J\x1b[Hone  two\r\nthree";
        assert_eq!(shown((9, 2), &[first, "\x1b[Hsix\x1b[K\r\n\x1b[4Cx\x1b[1Dy"]), "six\nthrey");
        assert_eq!(shown((9, 2), &[first, "\x1b[1;6H\x1b[3X\x1b[2;1H\x1b[J"]), "one\n");
    }

    #[test]
    fn cut_codes_and_letters_wait_for_their_end() {
        let mut s = Screen::new((20, 1));
        for part in ["a\x1b[3".as_bytes(), b"1mb\x1b]0;title", b"\x07c\xc3", b"\xbcd\x1b", b"(Be"] {
            s.feed(part);
        }
        assert_eq!(s.text(), "abcüde");
        assert_eq!(shown((6, 1), &["日本\x1b[1Cx"]), "日本 x");
    }
}
