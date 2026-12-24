//! The pictures of the built-in decals, drawn from a seed: RGBA, top row first.

use super::Pattern;
use crate::math::{clamp01, hash3};

pub(super) const N: usize = 512;

/// A picture `aspect` wide and 1 high (x right, y up, both centred), whatever its pixel shape.
struct Canvas {
    px: Vec<u8>,
    aspect: f32,
}

impl Canvas {
    fn xy(&self, i: usize, j: usize) -> (f32, f32) {
        (((i as f32 + 0.5) / N as f32 - 0.5) * self.aspect, 0.5 - (j as f32 + 0.5) / N as f32)
    }

    /// Paint `rgb` over the pixel with coverage `a`.
    fn put(&mut self, i: usize, j: usize, rgb: [f32; 3], a: f32) {
        let a = clamp01(a);
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[(j * N + i) * 4..(j * N + i) * 4 + 4];
        let under = p[3] as f32 / 255.0;
        let out = a + under * (1.0 - a);
        for k in 0..3 {
            let c = (rgb[k] * a + p[k] as f32 / 255.0 * under * (1.0 - a)) / out;
            p[k] = (clamp01(c) * 255.0 + 0.5) as u8;
        }
        p[3] = (out * 255.0 + 0.5) as u8;
    }

    /// Everything within the box x0..x1, y0..y1 gets `f(x, y)` as (colour, coverage).
    fn fill(&mut self, area: [f32; 4], f: impl Fn(f32, f32) -> ([f32; 3], f32)) {
        let col = |x: f32| ((x / self.aspect + 0.5) * N as f32).clamp(0.0, N as f32) as usize;
        let row = |y: f32| ((0.5 - y) * N as f32).clamp(0.0, N as f32) as usize;
        let (i0, i1, j0, j1) = (col(area[0]), (col(area[1]) + 1).min(N), row(area[3]), (row(area[2]) + 1).min(N));
        for j in j0..j1 {
            for i in i0..i1 {
                let (x, y) = self.xy(i, j);
                let (rgb, a) = f(x, y);
                self.put(i, j, rgb, a);
            }
        }
    }

    fn soft(&self) -> f32 {
        1.0 / N as f32
    }

    /// A round-ended line whose width goes from `w0` to `w1`.
    fn line(&mut self, a: [f32; 2], b: [f32; 2], w0: f32, w1: f32, rgb: [f32; 3]) {
        let (soft, w) = (self.soft(), w0.max(w1));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = (dx * dx + dy * dy).max(1e-12);
        let area = [a[0].min(b[0]) - w, a[0].max(b[0]) + w, a[1].min(b[1]) - w, a[1].max(b[1]) + w];
        self.fill(area, |x, y| {
            let t = clamp01(((x - a[0]) * dx + (y - a[1]) * dy) / len2);
            let d = (x - a[0] - dx * t).hypot(y - a[1] - dy * t);
            (rgb, ((w0 + (w1 - w0) * t) / 2.0 - d) / soft + 0.5)
        });
    }

    fn disc(&mut self, c: [f32; 2], r: f32, rgb: [f32; 3]) {
        self.line(c, c, 2.0 * r, 2.0 * r, rgb);
    }

    fn rect(&mut self, area: [f32; 4], rgb: [f32; 3]) {
        self.fill(area, |x, y| {
            let inside = x >= area[0] && x <= area[1] && y >= area[2] && y <= area[3];
            (rgb, if inside { 1.0 } else { 0.0 })
        });
    }
}

struct Rng {
    seed: u32,
    n: u32,
}

impl Rng {
    fn next(&mut self) -> f32 {
        self.n += 1;
        (hash3(self.n, self.seed, 0x5eed) & 0xffff) as f32 / 65535.0
    }
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (tx, ty) = (x - ix, y - iy);
    let (sx, sy) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let at =
        |dx: i32, dy: i32| (hash3((ix as i32 + dx) as u32, (iy as i32 + dy) as u32, seed) & 0xffff) as f32 / 65535.0;
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * sx;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * sx;
    low + (high - low) * sy
}

fn crack(c: &mut Canvas, rng: &mut Rng, rgb: [f32; 3]) {
    let half = [c.aspect * 0.48, 0.48];
    let arms = 3 + (rng.next() * 3.0) as usize;
    let turn = rng.next() * std::f32::consts::TAU;
    // (start, heading, width, side branches still allowed)
    let mut todo: Vec<([f32; 2], f32, f32, u32)> =
        (0..arms).map(|k| ([0.0, 0.0], turn + k as f32 * std::f32::consts::TAU / arms as f32, 0.016, 2)).collect();
    while let Some((mut p, mut heading, mut width, mut branches)) = todo.pop() {
        for _ in 0..40 {
            heading += (rng.next() - 0.5) * 1.1;
            let step = 0.02 + rng.next() * 0.035;
            let q = [p[0] + heading.cos() * step * c.aspect.max(1.0), p[1] + heading.sin() * step];
            if q[0].abs() > half[0] || q[1].abs() > half[1] || width < 0.002 {
                break;
            }
            c.line(p, q, width, width * 0.87, rgb);
            width *= 0.87;
            if branches > 0 && rng.next() < 0.18 {
                branches -= 1;
                let aside = if rng.next() < 0.5 { -0.9 } else { 0.9 };
                todo.push((q, heading + aside, width * 0.7, 0));
            }
            p = q;
        }
    }
}

fn blood(c: &mut Canvas, rng: &mut Rng, rgb: [f32; 3]) {
    let seed = rng.seed;
    let soft = c.soft();
    let reach = 0.3;
    c.fill([-reach, reach, -reach, reach], |x, y| {
        let (r, a) = (x.hypot(y), y.atan2(x));
        let edge = 0.16
            + 0.09 * noise(a.cos() * 3.0 + 7.0, a.sin() * 3.0 + 7.0, seed)
            + 0.03 * noise(a.cos() * 11.0 + 30.0, a.sin() * 11.0 + 30.0, seed);
        let shade = 0.75 + 0.35 * noise(x * 18.0 + 40.0, y * 18.0 + 40.0, seed);
        ([rgb[0] * shade, rgb[1] * shade, rgb[2] * shade], (edge - r) / soft + 0.5)
    });
    for _ in 0..34 {
        let a = rng.next() * std::f32::consts::TAU;
        let far = 0.24 + rng.next() * rng.next() * 0.22;
        let size = 0.005 + rng.next() * rng.next() * 0.03;
        let at = [a.cos() * far * c.aspect.max(1.0), a.sin() * far];
        if at[0].abs() + size < c.aspect / 2.0 && at[1].abs() + size < 0.5 {
            // drops fly outwards and leave a tail
            let tail = [at[0] * 0.9, at[1] * 0.9];
            c.line(tail, at, size * 0.4, size * 1.6, rgb);
        }
    }
}

fn dirt(c: &mut Canvas, rng: &mut Rng, rgb: [f32; 3]) {
    let (seed, aspect) = (rng.seed, c.aspect);
    c.fill([-aspect / 2.0, aspect / 2.0, -0.5, 0.5], |x, y| {
        let f = |s: f32, o: u32| noise(x * s + 50.0, y * s + 50.0, seed.wrapping_add(o));
        let n = 0.55 * f(6.0, 0) + 0.3 * f(14.0, 1) + 0.15 * f(40.0, 2);
        let fade = clamp01(1.3 - 2.6 * (x / aspect).hypot(y));
        let shade = 0.8 + 0.4 * f(25.0, 3);
        ([rgb[0] * shade, rgb[1] * shade, rgb[2] * shade], clamp01((n - 0.3) * 3.2) * fade * 0.95)
    });
}

/// Capital letters of the built-in stroke font, centred in the box.
fn words(c: &mut Canvas, text: &str, area: [f32; 4], rgb: [f32; 3]) {
    let chars: Vec<char> = text.to_uppercase().chars().collect();
    if chars.is_empty() {
        return;
    }
    // glyphs are 4 wide and 6 high on a 5.4 raster
    let wide = chars.len() as f32 * 5.4 - 1.4;
    let s = ((area[1] - area[0]) / wide).min((area[3] - area[2]) / 6.0);
    let (x0, y0) = ((area[0] + area[1] - wide * s) / 2.0, (area[2] + area[3] - 6.0 * s) / 2.0);
    for (k, ch) in chars.iter().enumerate() {
        let Some(strokes) = crate::text::strokes(*ch) else { continue };
        let ox = x0 + k as f32 * 5.4 * s;
        for stroke in strokes.split(';') {
            let pts: Vec<[f32; 2]> = stroke
                .split_whitespace()
                .filter_map(|p| p.split_once(','))
                .filter_map(|(x, y)| Some([ox + x.parse::<f32>().ok()? * s, y0 + y.parse::<f32>().ok()? * s]))
                .collect();
            for w in pts.windows(2) {
                c.line(w[0], w[1], 0.9 * s, 0.9 * s, rgb);
            }
        }
    }
}

fn sign(c: &mut Canvas, text: &str, rgb: [f32; 3]) {
    let (a, white) = (c.aspect / 2.0, [0.95, 0.95, 0.92]);
    c.rect([-a, a, -0.5, 0.5], rgb);
    c.rect([-a + 0.06, a - 0.06, -0.44, 0.44], white);
    c.rect([-a + 0.09, a - 0.09, -0.41, 0.41], rgb);
    words(c, text, [-a + 0.16, a - 0.16, -0.3, 0.3], white);
}

fn poster(c: &mut Canvas, rng: &mut Rng, text: &str, rgb: [f32; 3]) {
    let a = c.aspect / 2.0;
    let (paper, ink) = ([0.91, 0.87, 0.78], [0.16, 0.15, 0.14]);
    let inset = 0.07 * c.aspect.min(1.0);
    c.rect([-a, a, -0.5, 0.5], paper);
    c.rect([-a + inset, a - inset, 0.24, 0.5 - inset], rgb);
    if !text.is_empty() {
        words(c, text, [-a + 1.6 * inset, a - 1.6 * inset, 0.29, 0.5 - 1.6 * inset], paper);
    }
    let r = (a - inset).min(0.19);
    c.disc([0.0, 0.01], r, [rgb[0] * 0.6 + 0.35, rgb[1] * 0.6 + 0.25, rgb[2] * 0.4]);
    c.disc([r * 0.3, 0.05], r * 0.45, paper);
    for k in 0..4 {
        let y = -0.25 - k as f32 * 0.055;
        let end = (a - inset) * (0.55 + 0.45 * rng.next());
        c.rect([-a + inset, -a + inset + (end + a - inset), y, y + 0.022], ink);
    }
}

/// The RGBA pixels of a built-in pattern for a decal `aspect` times as wide as high.
pub(super) fn draw(pattern: Pattern, text: &str, aspect: f32, seed: u32, color: Option<[f32; 3]>) -> Vec<u8> {
    let mut c = Canvas { px: vec![0; N * N * 4], aspect: aspect.clamp(0.05, 20.0) };
    let mut rng = Rng { seed, n: 0 };
    let rgb = color.unwrap_or(match pattern {
        Pattern::Crack => [0.09, 0.08, 0.07],
        Pattern::Blood => [0.42, 0.02, 0.02],
        Pattern::Dirt => [0.28, 0.22, 0.14],
        Pattern::Poster => [0.72, 0.18, 0.12],
        Pattern::Sign | Pattern::File => [0.11, 0.30, 0.48],
    });
    // see-through pixels keep the colour, so filtering does not pull in black
    for p in c.px.chunks_exact_mut(4) {
        for k in 0..3 {
            p[k] = (clamp01(rgb[k]) * 255.0) as u8;
        }
    }
    match pattern {
        Pattern::Crack => crack(&mut c, &mut rng, rgb),
        Pattern::Blood => blood(&mut c, &mut rng, rgb),
        Pattern::Dirt => dirt(&mut c, &mut rng, rgb),
        Pattern::Poster => poster(&mut c, &mut rng, text, rgb),
        Pattern::Sign => sign(&mut c, text, rgb),
        Pattern::File => {}
    }
    c.px
}

#[cfg(test)]
mod tests {
    use super::*;

    fn covered(px: &[u8]) -> f32 {
        px.chunks_exact(4).filter(|p| p[3] > 128).count() as f32 / (N * N) as f32
    }

    #[test]
    fn patterns_cover_what_they_should_and_repeat() {
        let share = |p, aspect| covered(&draw(p, "OPEN", aspect, 1, None));
        assert!((0.01..0.25).contains(&share(Pattern::Crack, 1.0)), "{}", share(Pattern::Crack, 1.0));
        assert!((0.07..0.5).contains(&share(Pattern::Blood, 1.0)), "{}", share(Pattern::Blood, 1.0));
        assert!((0.03..0.6).contains(&share(Pattern::Dirt, 1.0)), "{}", share(Pattern::Dirt, 1.0));
        assert!(share(Pattern::Poster, 0.7) > 0.999 && share(Pattern::Sign, 3.0) > 0.999);
        assert!(draw(Pattern::Blood, "", 1.0, 7, None) == draw(Pattern::Blood, "", 1.0, 7, None));
        assert!(draw(Pattern::Blood, "", 1.0, 7, None) != draw(Pattern::Blood, "", 1.0, 8, None));
    }
}
