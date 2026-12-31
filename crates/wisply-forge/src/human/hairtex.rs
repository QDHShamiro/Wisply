//! The hair texture. Its upper half (v 0.5..1) is opaque hair for the cap and wraps in u. The lower
//! half holds four columns of cards, root at v = 0.5 and tips towards v = 0: a sheet without side
//! edges, two cards of strands and a thin one for the hairline.

use super::bake::noise;
use super::hair::smooth;
use super::locks::rnd;
use crate::math::{clamp01, v3};
use crate::tex::{Px, Tex};
use std::f32::consts::TAU;

/// The card columns of the texture.
pub(super) const SHEET: usize = 0;
pub(super) const STRANDS: usize = 1;
pub(super) const WISP: usize = 3;

/// u of a point across a card column (0..1), with a margin against its neighbours.
pub(super) fn column(col: usize, across: f32) -> f32 {
    (col as f32 + 0.03 + 0.94 * across) * 0.25
}

/// Side of the hair texture.
pub(super) const SIZE: usize = 512;

/// Value 0..1 for a strand number.
fn pick(k: i32, salt: u32) -> f32 {
    rnd(k.rem_euclid(4096) as usize, salt)
}

/// Where a column of texels lies on the ring that makes straight hair repeat in x after `wrap`.
struct Strand {
    fine: (f32, f32),
    wide: (f32, f32),
}

impl Strand {
    /// A row of texels, each `step` wide.
    fn row(wrap: f32, step: f32) -> Vec<Strand> {
        let (fine, wide) = (wrap / (TAU * 2.4), wrap / (TAU * 10.0));
        let one = |x: usize| {
            let a = x as f32 * step / wrap * TAU;
            let (cos, sin) = (a.cos(), a.sin());
            Strand { fine: (cos * fine, sin * fine), wide: (cos * wide, sin * wide) }
        };
        (0..SIZE).map(one).collect()
    }

    /// Height of straight hair at a texel: fine streaks from root to tip.
    fn height(&self, y: f32, seed: u32) -> f32 {
        noise(v3(self.fine.0, y / 90.0, self.fine.1), 1.0, seed) * 0.6
            + noise(v3(self.wide.0, y / 170.0, self.wide.1), 1.0, seed + 1) * 0.55
    }
}

/// Curly hair at a texel: (height, is a hair there). Rings of strands round scattered middles.
fn curled(x: f32, y: f32) -> (f32, bool) {
    const CELL: f32 = 32.0;
    let cells = (SIZE as f32 / CELL) as i32;
    let (cx, cy) = ((x / CELL).floor() as i32, (y / CELL).floor() as i32);
    let (mut best, mut there) = (-0.55f32, false);
    for dx in -1..=1 {
        for dy in -1..=1 {
            let k = (cx + dx).rem_euclid(cells) + (cy + dy) * cells;
            let mx = ((cx + dx) as f32 + 0.15 + 0.7 * pick(k, 31)) * CELL;
            let my = ((cy + dy) as f32 + 0.15 + 0.7 * pick(k, 32)) * CELL;
            let r = 8.0 + 9.0 * pick(k, 33);
            let (ox, oy) = (x - mx, y - my);
            let off = ((ox * ox + oy * oy).sqrt() - r).abs();
            if off < 4.8 {
                let round = oy.atan2(ox) - TAU * pick(k, 34);
                let strand = (1.0 - off / 4.8) * (0.35 + 0.65 * (0.5 + 0.5 * round.cos()));
                let grain = 0.18 * (off * 4.0 + round * 3.0).sin();
                best = best.max(strand * 1.2 - 0.45 + grain);
                there |= off < 4.2;
            }
        }
    }
    (best, there)
}

/// Is a hair at this texel of a card column? `x` across 0..1, `s` from root to tip.
fn covered(col: usize, curly: bool, x: f32, s: f32, px: (f32, f32)) -> bool {
    let a = (x - 0.5).abs() * 2.0;
    if curly {
        let (_, there) = curled(px.0, px.1);
        let fade = a * a * 0.5 + smooth(0.6, 1.0, s);
        return (there && pick((px.0 / 5.0) as i32 + (px.1 / 5.0) as i32 * 97, 41) > fade - 0.35)
            || (a < 0.6 && s < 0.6 && col != WISP);
    }
    // card strands are about 2 mm: thinner ones look like wires at a distance
    let wide = match col {
        SHEET => 4.0,
        WISP => 5.0,
        _ => 7.0,
    };
    let at = (px.0 + 1.6 * noise(v3(px.0 / 9.0, px.1 / 40.0, 0.0), 1.0, 43)) / wide;
    let (k, part) = (at.floor() as i32, at - at.floor());
    let (r1, r2) = (pick(k, 44), pick(k, 45));
    let end = match col {
        SHEET => 0.6 + 0.4 * r1,
        WISP => (0.4 + 0.6 * r1) * (1.0 - 0.4 * a * a),
        _ => {
            if a < 0.6 && s < 0.84 {
                return true;
            }
            (0.9 + 0.1 * r1) * (1.0 - 0.12 * a * a)
        }
    };
    // a card of strands ends as one wide point: single ends read as wires from a distance
    if col == 1 || col == 2 {
        let end = (1.02 - s) / 0.34 * (0.8 + 0.2 * pick((px.0 / 7.0) as i32, 46));
        if a > end.min(1.0 - 0.1 * r2) {
            return false;
        }
        if s > 0.6 {
            return true;
        }
    }
    let gone = match col {
        SHEET => false,
        WISP => r2 < 0.12 + 0.7 * a * a,
        _ => a > 0.55 && r2 < (a - 0.55) / 0.42,
    };
    // every strand tapers to a point
    !gone && s < end && (part - 0.5).abs() * 2.0 <= ((end - s) / 0.09).min(1.0)
}

/// The hair texture in colour `col` with `grey` of grey strands.
pub(super) fn texture(col: [f32; 3], grey: f32, curly: bool) -> Tex {
    let n = SIZE;
    let half = n / 2;
    let lum = 0.3 * col[0] + 0.59 * col[1] + 0.11 * col[2];
    let (once, four) = (Strand::row(n as f32, 1.0), Strand::row(n as f32 * 4.0, 1.0));
    // the sheet lies more than twice as close as the cap it goes on from: strands as wide as there
    let broad = Strand::row(n as f32 * 4.0, 0.42);
    let wobble: Vec<f32> =
        (0..n).map(|x| 0.06 * noise(v3((x as f32 / n as f32 * TAU).cos() * 9.0, 0.0, 0.0), 1.0, 33)).collect();
    let mut height = vec![0.0f32; n * n];
    for r in 0..n {
        for x in 0..n {
            let strand = match r < half {
                true => &once[x],
                false if x / (n / 4) == SHEET => &broad[x],
                false => &four[x],
            };
            height[r * n + x] = if curly { curled(x as f32, r as f32).0 } else { strand.height(r as f32, 21) };
        }
    }
    let mut px = Px { base: Vec::with_capacity(n * n * 4), orm: Vec::new(), nrm: Vec::new(), emit: None };
    for r in 0..n {
        // from the root (0) to the tip (1) of the half this row is in
        let s = (r % half) as f32 / (half - 1) as f32;
        for x in 0..n {
            let h = height[r * n + x];
            let sx = height[r * n + (x + 1) % n] - h;
            let sy = if curly { height[(r + 1).min(n - 1) * n + x] - h } else { 0.0 };
            let wob = wobble[x];
            let band = |at: f32, w: f32| (-((s - at + wob) / w).powi(2)).exp();
            let shine = if curly { 0.3 } else { band(0.3, 0.09) + 0.5 * band(0.72, 0.13) } * clamp01(0.55 + h);
            let greyed = clamp01((once[x].height(r as f32, 25) * 0.5 + 0.5 - (1.0 - grey)) * 6.0);
            let mut c = [0.0; 3];
            for k in 0..3 {
                let base = col[k] + (0.74 - col[k]) * greyed;
                let mut v = base * (1.0 + 0.36 * h);
                v += shine * (0.015 + 0.09 * lum + 0.06 * base);
                c[k] = clamp01(v);
            }
            let there = r < half || {
                let cw = n / 4;
                let across = (x % cw) as f32 / (cw - 1) as f32;
                covered(x / cw, curly, across, s, (x as f32, r as f32))
            };
            px.base.extend_from_slice(&[to8(c[0]), to8(c[1]), to8(c[2]), if there { 255 } else { 0 }]);
            px.orm.extend_from_slice(&[to8(0.86 + 0.14 * clamp01(h + 0.5)), to8(0.64 - 0.08 * shine), 0]);
            let tn = v3((-sx * 1.2).clamp(-0.8, 0.8), (sy * 1.2).clamp(-0.8, 0.8), 1.0).norm();
            px.nrm.extend_from_slice(&[to8(tn.x * 0.5 + 0.5), to8(tn.y * 0.5 + 0.5), to8(tn.z * 0.5 + 0.5)]);
        }
    }
    Tex::new(n, true, px)
}

fn to8(x: f32) -> u8 {
    (clamp01(x) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_end_in_points_and_the_cap_is_opaque() {
        for curly in [false, true] {
            let t = texture([0.3, 0.2, 0.1], 0.0, curly);
            let px = t.px();
            let alpha = |x: usize, y: usize| px.base[(y * SIZE + x) * 4 + 3];
            assert!((0..SIZE).all(|x| (0..SIZE / 2).all(|y| alpha(x, y) == 255)), "a hole in the cap");
            for col in 0..4 {
                let row = |y: usize| (col * 128..(col + 1) * 128).filter(|&x| alpha(x, y) > 127).count();
                assert!(row(SIZE / 2 + 20) > row(SIZE - 12), "column {col} does not thin out");
                assert!(row(SIZE - 1) < 40, "column {col} ends in a straight edge");
            }
        }
    }
}
