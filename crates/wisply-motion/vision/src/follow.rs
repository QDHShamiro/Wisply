//! Follows a small piece of a picture through a video: normalised
//! correlation, coarse search first, then fractions of a pixel. Knows when it
//! has lost the piece and finds it again.

/// A light-only picture.
#[derive(Debug, Clone)]
pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

/// Where the piece is in one frame, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    /// Size against the first frame.
    pub k: f32,
    /// How well it matches, up to 1.
    pub score: f32,
}

const N: usize = 24;
const GOOD: f32 = 0.55;

/// The piece as `N` x `N` samples with mean 0 and length 1.
#[derive(Clone)]
struct Piece(Vec<f32>);

impl Grey {
    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x.clamp(0.0, self.w as f32 - 1.0), y.clamp(0.0, self.h as f32 - 1.0));
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| f32::from(self.px[y * self.w + x]);
        (p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx) * (1.0 - fy) + (p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx) * fy
    }

    /// `side` pixels around a point; `None` where there is nothing to hold
    /// on to.
    fn piece(&self, x: f32, y: f32, side: f32) -> Option<Piece> {
        let step = side / N as f32;
        let from = -side / 2.0 + step / 2.0;
        let mut v = Vec::with_capacity(N * N);
        for j in 0..N {
            for i in 0..N {
                v.push(self.at(x + from + i as f32 * step, y + from + j as f32 * step));
            }
        }
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        v.iter_mut().for_each(|p| *p -= mean);
        let len = v.iter().map(|p| p * p).sum::<f32>().sqrt();
        if len < 1.5 * N as f32 {
            return None;
        }
        v.iter_mut().for_each(|p| *p /= len);
        Some(Piece(v))
    }
}

impl Piece {
    fn like(&self, o: &Piece) -> f32 {
        self.0.iter().zip(&o.0).map(|(a, b)| a * b).sum()
    }
}

struct Tracker {
    first: Piece,
    now: Piece,
    side: f32,
    spot: Spot,
    speed: (f32, f32),
    lost: u32,
}

impl Tracker {
    fn score(&self, g: &Grey, x: f32, y: f32, k: f32) -> f32 {
        g.piece(x, y, self.side * k).map_or(-1.0, |p| p.like(&self.now).max(p.like(&self.first)))
    }

    fn search(&self, g: &Grey, around: (f32, f32), reach: f32, step: f32, k: f32) -> Spot {
        let n = (reach / step).ceil() as i32;
        let mut best = Spot { x: around.0, y: around.1, k, score: -1.0 };
        for j in -n..=n {
            for i in -n..=n {
                let (x, y) = (around.0 + i as f32 * step, around.1 + j as f32 * step);
                if x < 0.0 || y < 0.0 || x >= g.w as f32 || y >= g.h as f32 {
                    continue;
                }
                let score = self.score(g, x, y, k);
                if score > best.score {
                    best = Spot { x, y, k, score };
                }
            }
        }
        best
    }

    fn step(&mut self, g: &Grey) -> Spot {
        let old = self.spot;
        let guess = if self.lost == 0 { (old.x + self.speed.0, old.y + self.speed.1) } else { (old.x, old.y) };
        let reach = self.side * (0.7 + 0.4 * self.lost.min(6) as f32);
        let coarse = (self.side * old.k / 8.0).max(1.5);
        let mut best = self.search(g, guess, reach, coarse, old.k);
        for part in [3.0, 9.0, 27.0] {
            best = self.search(g, (best.x, best.y), coarse / part, coarse / part, old.k);
        }
        if best.score < GOOD {
            self.lost += 1;
            self.speed = (0.0, 0.0);
            self.spot.score = best.score.max(0.0);
            return self.spot;
        }
        for k in [old.k * 0.98, old.k * 1.02] {
            let score = self.score(g, best.x, best.y, k);
            if score > best.score + 0.002 && (0.2..5.0).contains(&k) {
                best = Spot { k, score, ..best };
            }
        }
        self.speed = if self.lost == 0 { (best.x - old.x, best.y - old.y) } else { (0.0, 0.0) };
        self.lost = 0;
        self.spot = best;
        if best.score > 0.8
            && let Some(p) = g.piece(best.x, best.y, self.side * best.k)
        {
            self.now = p;
        }
        best
    }
}

/// Follows what is at `(x, y)` in `frames[seed]`, a square of `side` pixels,
/// to both ends. `None` when there is only an even surface there.
pub fn follow(frames: &[Grey], seed: usize, (x, y): (f32, f32), side: f32) -> Option<Vec<Spot>> {
    let side = side.max(8.0);
    let first = frames.get(seed)?.piece(x, y, side)?;
    let start = Spot { x, y, k: 1.0, score: 1.0 };
    let tracker =
        || Tracker { first: first.clone(), now: first.clone(), side, spot: start, speed: (0.0, 0.0), lost: 0 };
    let mut t = tracker();
    let mut out: Vec<Spot> = frames[..seed].iter().rev().map(|g| t.step(g)).collect();
    out.reverse();
    out.push(start);
    t = tracker();
    out.extend(frames[seed + 1..].iter().map(|g| t.step(g)));
    Some(out)
}

/// The fewest points that keep the line `(t, v)` within `slack`; gives
/// their places in the list.
pub fn thin(line: &[(f64, f64)], slack: f64) -> Vec<usize> {
    if line.is_empty() {
        return Vec::new();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut todo = vec![(0, line.len() - 1)];
    while let Some((a, b)) = todo.pop() {
        let ((t0, v0), (t1, v1)) = (line[a], line[b]);
        let off = |i: usize| {
            let f = (line[i].0 - t0) / (t1 - t0).max(1e-9);
            (line[i].1 - (v0 + (v1 - v0) * f)).abs()
        };
        let worst = (a + 1..b).max_by(|&i, &j| off(i).total_cmp(&off(j)));
        if let Some(i) = worst.filter(|&i| off(i) > slack) {
            keep[i] = true;
            todo.extend([(a, i), (i, b)]);
        }
    }
    (0..line.len()).filter(|&i| keep[i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(cx: f32, cy: f32, hidden: bool) -> Grey {
        let (w, h) = (320, 180);
        let px = (0..w * h)
            .map(|i| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let ground = 90.0 + 25.0 * (x / 23.0).sin() + 20.0 * (y / 17.0).cos();
                let (dx, dy) = (x - cx, y - cy);
                let d = dx.hypot(dy);
                if hidden || d > 13.0 {
                    ground as u8
                } else if dx * dy > 0.0 {
                    235
                } else {
                    20
                }
            })
            .collect();
        Grey { w, h, px }
    }

    #[test]
    fn follows_both_ways_and_through_a_gap() {
        let path = |i: usize| (60.0 + 3.3 * i as f32, 90.0 + 30.0 * (i as f32 / 9.0).sin());
        let frames: Vec<Grey> = (0..60).map(|i| scene(path(i).0, path(i).1, (40..43).contains(&i))).collect();
        let spots = follow(&frames, 20, path(20), 32.0).unwrap();
        assert_eq!(spots.len(), 60);
        for (i, s) in spots.iter().enumerate().filter(|(i, _)| !(40..46).contains(i)) {
            let (x, y) = path(i);
            assert!((s.x - x).hypot(s.y - y) < 1.5, "frame {i}: {s:?}, not {x} {y}");
        }
        assert!(spots[41].score < GOOD);
    }

    #[test]
    fn an_even_surface_cannot_be_followed() {
        let g = Grey { w: 64, h: 64, px: vec![100; 64 * 64] };
        assert!(follow(&[g], 0, (32.0, 32.0), 16.0).is_none());
    }

    #[test]
    fn keeps_only_the_corners() {
        let line: Vec<(f64, f64)> = (0..=20i32).map(|i| (f64::from(i), f64::from((i - 10).abs()))).collect();
        assert_eq!(thin(&line, 0.1), [0, 10, 20]);
        assert!(thin(&[], 1.0).is_empty());
    }
}
