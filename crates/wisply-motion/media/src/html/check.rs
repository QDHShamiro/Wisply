//! Checks the painter. HTML in Canvas is new, and a snapshot can come out
//! wrong. So while a page is painted, a plain tab of the same browser draws a
//! few of its pictures as well. A page that looks different there is not for
//! the painter.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use anyhow::Result;
use serde_json::json;

use super::painter::{Moment, Sheet};
use super::{HtmlFrame, Tab, decode, new_tab, open_socket};

/// Side of a block in pixels.
const BLOCK: usize = 16;

/// Pictures of a page that are compared at most.
const MOST: usize = 24;

/// Pictures that wait to be compared.
const WAITING: usize = 600;

/// Longest wait for one answer of the browser.
const LIMIT: Duration = Duration::from_secs(60);

/// The average colour of every block of a picture. Two ways to draw a page
/// never give the same edges of letters and lines, but the same blocks.
pub(super) struct Look {
    wide: usize,
    blocks: Vec<[u8; 4]>,
}

impl Look {
    pub fn of(frame: &HtmlFrame) -> Look {
        let (width, row) = (frame.width as usize, frame.row as usize);
        let wide = width.div_ceil(BLOCK);
        // A strip at the edge counts for as little as is seen of it.
        let full = (BLOCK.min(width) * BLOCK.min(frame.height as usize)).max(1) as u32;
        let mut blocks = Vec::new();
        for lines in frame.rgba[..row * frame.height as usize].chunks(row * BLOCK) {
            let mut sums = vec![[0u32; 4]; wide];
            for line in lines.chunks(row) {
                for (sum, block) in sums.iter_mut().zip(line[..width * 4].chunks(BLOCK * 4)) {
                    for px in block.as_chunks::<4>().0 {
                        for (s, c) in sum.iter_mut().zip(px) {
                            *s += *c as u32;
                        }
                    }
                }
            }
            blocks.extend(sums.iter().map(|s| [0, 1, 2, 3].map(|c| (s[c] / full) as u8)));
        }
        Look { wide, blocks }
    }

    /// Blocks that are more than `by` levels apart.
    fn apart(&self, other: &Look, by: u8) -> usize {
        let lines = self.blocks.chunks(self.wide);
        lines
            .zip(other.blocks.chunks(other.wide))
            .flat_map(|(a, b)| a.iter().zip(b))
            .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > by))
            .count()
    }

    /// Whether someone would see the difference.
    pub fn differs(&self, other: &Look) -> bool {
        self.apart(other, 24) > 0 || self.apart(other, 10) > self.blocks.len() / 50
    }
}

/// A picture the painter has drawn.
struct Seen {
    sheet: Sheet,
    at: Moment,
    look: Look,
    /// How many blocks set it apart from what is compared already.
    new: usize,
}

enum News {
    /// Through with this many pictures.
    Done(u64),
    Wrong(Sheet, String),
}

/// The check, in a thread of its own.
pub(super) struct Checker {
    pictures: Sender<Seen>,
    news: Receiver<News>,
    given: u64,
    done: u64,
    wrong: Vec<(Sheet, String)>,
}

impl Checker {
    /// `address` is where the browser listens for DevTools.
    pub fn start(port: u16, address: String) -> Checker {
        let (pictures, queue) = channel();
        let (report, news) = channel();
        std::thread::spawn(move || {
            let mut tab = None;
            // When its tab is lost, the painter goes on without a check.
            let _ = check(port, &address, &mut tab, &queue, &report);
            if let Some(mut tab) = tab {
                let _ = tab.call("Page.close", json!({}));
            }
        });
        Checker { pictures, news, given: 0, done: 0, wrong: Vec::new() }
    }

    /// Takes note of a picture the painter has drawn.
    pub fn see(&mut self, sheet: &Sheet, at: Moment, frame: &HtmlFrame) {
        let seen = Seen { sheet: sheet.clone(), at, look: Look::of(frame), new: usize::MAX };
        if self.pictures.send(seen).is_ok() {
            self.given += 1;
        }
    }

    /// True when all pictures so far are checked.
    pub fn done(&mut self) -> bool {
        loop {
            match self.news.try_recv() {
                Ok(News::Done(n)) => self.done = n,
                Ok(News::Wrong(sheet, why)) => self.wrong.push((sheet, why)),
                Err(TryRecvError::Empty) => return self.done == self.given,
                Err(TryRecvError::Disconnected) => return true,
            }
        }
    }

    /// Pages that look different in a tab, and where.
    pub fn wrong(&mut self) -> &[(Sheet, String)] {
        self.done();
        &self.wrong
    }
}

/// Compares the pictures in `queue`, always the one next that has the most
/// new in it, until none has anything new.
fn check(port: u16, address: &str, tab: &mut Option<Tab>, queue: &Receiver<Seen>, report: &Sender<News>) -> Result<()> {
    let mut compared: HashMap<Sheet, Vec<Look>> = HashMap::new();
    let mut waiting: Vec<Seen> = Vec::new();
    let mut taken = 0;
    loop {
        let mut more = Vec::new();
        loop {
            match queue.try_recv() {
                Ok(seen) => more.push(seen),
                Err(TryRecvError::Empty) => break,
                // Nobody asks about these pictures any more.
                Err(TryRecvError::Disconnected) => return Ok(()),
            }
        }
        if more.is_empty() && waiting.is_empty() {
            report.send(News::Done(taken))?;
            more.push(queue.recv()?);
        }
        taken += more.len() as u64;
        for mut seen in more {
            let looks = compared.get(&seen.sheet).into_iter().flatten();
            seen.new = looks.fold(seen.new, |n, l| n.min(seen.look.apart(l, 16)));
            waiting.push(seen);
        }
        waiting.sort_by_key(|s| Reverse(s.new));
        waiting.truncate(WAITING);
        // A handful of blocks is only something that moves.
        waiting.retain(|s| s.new > 8 && compared.get(&s.sheet).is_none_or(|l| l.len() < MOST));
        if waiting.is_empty() {
            continue;
        }
        let seen = waiting.remove(0);
        let tab = match tab {
            Some(tab) => tab,
            None => tab.insert(new_tab(port, &mut open_socket(port, address, LIMIT)?)?),
        };
        let mut same = !seen.look.differs(&in_tab(tab, &seen, seen.at.idx)?);
        if !same {
            // The way to this frame may matter, so go all of it.
            tab.page = None;
            same = !seen.look.differs(&in_tab(tab, &seen, seen.at.from)?);
        }
        if !same {
            waiting.retain(|s| s.sheet != seen.sheet);
            let time = seen.at.idx as f64 / seen.at.fps;
            let why = format!("its picture at {time:.2} s comes out wrong");
            report.send(News::Wrong(seen.sheet, why))?;
            continue;
        }
        for s in waiting.iter_mut().filter(|s| s.sheet == seen.sheet) {
            s.new = s.new.min(s.look.apart(&seen.look, 16));
        }
        compared.entry(seen.sheet).or_default().push(seen.look);
    }
}

/// The same picture in a tab that plays from frame `from`.
fn in_tab(tab: &mut Tab, seen: &Seen, from: u64) -> Result<Look> {
    let Sheet { page, canvas, zoom, .. } = &seen.sheet;
    if tab.open(page, *canvas, f64::from_bits(*zoom))? {
        tab.seek(from, seen.at.idx, seen.at.fps)?;
    }
    Ok(Look::of(&decode(&tab.screenshot()?, false)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];
    const WHITE: [u8; 4] = [255; 4];

    /// 330x165 pixels as `color` has them. The rows are longer than that.
    fn look(color: impl Fn(usize, usize) -> [u8; 4]) -> Look {
        let (width, height, row) = (330, 165, 1536);
        let mut rgba = vec![99; row * height];
        for (y, line) in rgba.chunks_mut(row).enumerate() {
            for (x, px) in line[..width * 4].chunks_mut(4).enumerate() {
                px.copy_from_slice(&color(x, y));
            }
        }
        Look::of(&HtmlFrame { width: width as u32, height: height as u32, row: row as u32, rgba, still: false })
    }

    /// A white card on black, `left` pixels from the side, with `edge` as
    /// the colour of its left and right edge.
    fn card(left: usize, edge: [u8; 4]) -> Look {
        look(move |x, y| match x.checked_sub(left) {
            Some(0 | 99) if (40..120).contains(&y) => edge,
            Some(0..100) if (40..120).contains(&y) => WHITE,
            _ => BLACK,
        })
    }

    #[test]
    fn a_look_has_the_colour_of_every_block() {
        let l = look(|x, _| if x < 16 { [10, 20, 30, 255] } else { WHITE });
        assert_eq!((l.wide, l.blocks.len()), (21, 21 * 11));
        assert_eq!(l.blocks[21], [10, 20, 30, 255]);
        // The last ones are cut off, by the side and by the bottom.
        assert!(l.blocks[21 * 11 - 1][0] < WHITE[0]);
    }

    #[test]
    fn only_a_difference_that_shows_counts() {
        let plain = card(100, WHITE);
        assert!(!plain.differs(&card(100, WHITE)));
        assert!(!plain.differs(&card(100, [128, 128, 128, 255])), "edges");
        assert!(plain.differs(&card(103, WHITE)), "it has moved");
        assert!(plain.differs(&look(|_, _| BLACK)), "it is gone");
        let dot = |x: usize, y: usize| (200..210).contains(&x) && y < 10;
        let small = look(move |x, y| if dot(x, y) { WHITE } else { BLACK });
        assert!(small.differs(&look(|_, _| BLACK)), "also a small thing");
        // See-through instead of black.
        assert!(look(|_, _| BLACK).differs(&look(|_, _| [0; 4])));
        // A little darker everywhere, like a missing shadow.
        let shade = |v| look(move |_, _| [v, v, v, 255]);
        assert!(!shade(100).differs(&shade(96)));
        assert!(shade(100).differs(&shade(86)));
    }
}
