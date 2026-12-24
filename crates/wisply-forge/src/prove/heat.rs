//! The stress colour picture: the model seen at three quarters, coloured by von Mises stress,
//! movement drawn larger, with the undeformed edges behind it and a legend.

use crate::render::Img;

use super::solid::{P3, Solid, add, cross, dot, len, mul, sub, unit};
use super::stress::Stress;

const W: usize = 1000;
const H: usize = 760;
/// draw at twice the size and average down
const SS: usize = 2;
const LEGEND: usize = 170;
const PAPER: [u8; 3] = [255, 255, 255];
const INK: [u8; 3] = [40, 44, 52];
const GHOST: [u8; 3] = [176, 180, 188];
const UNSTRESSED: [u8; 3] = [200, 200, 200];

/// Blue (none) over cyan, green and yellow to red (the peak).
fn colour(t: f64) -> [f64; 3] {
    const STOPS: [[f64; 3]; 5] =
        [[52.0, 84.0, 170.0], [40.0, 165.0, 200.0], [90.0, 180.0, 90.0], [240.0, 200.0, 50.0], [200.0, 40.0, 40.0]];
    let x = if t.is_finite() { t.clamp(0.0, 1.0) * 4.0 } else { 0.0 };
    let i = (x as usize).min(3);
    let f = x - i as f64;
    std::array::from_fn(|c| STOPS[i][c] * (1.0 - f) + STOPS[i + 1][c] * f)
}

struct Canvas {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
    depth: Vec<f32>,
}

/// A point on the canvas: x, y in pixels and depth (larger is nearer).
type Px = [f64; 3];

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, rgb: PAPER.repeat(w * h), depth: vec![f32::NEG_INFINITY; w * h] }
    }

    fn put(&mut self, x: isize, y: isize, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            let i = (y as usize * self.w + x as usize) * 3;
            self.rgb[i..i + 3].copy_from_slice(&c);
        }
    }

    fn triangle(&mut self, p: [Px; 3], c: [[f64; 3]; 3]) {
        let edge = |a: Px, b: Px, x: f64, y: f64| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let area = edge(p[0], p[1], p[2][0], p[2][1]);
        if area.abs() < 1e-9 {
            return;
        }
        let lo = |a: usize| p.iter().map(|q| q[a]).fold(f64::INFINITY, f64::min).max(0.0) as usize;
        let hi = |a: usize, m: usize| (p.iter().map(|q| q[a]).fold(0.0, f64::max).ceil() as usize).min(m - 1);
        for y in lo(1)..=hi(1, self.h) {
            for x in lo(0)..=hi(0, self.w) {
                let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
                let w0 = edge(p[1], p[2], px, py) / area;
                let w1 = edge(p[2], p[0], px, py) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                    continue;
                }
                let z = (w0 * p[0][2] + w1 * p[1][2] + w2 * p[2][2]) as f32;
                let i = y * self.w + x;
                if z > self.depth[i] {
                    self.depth[i] = z;
                    for k in 0..3 {
                        self.rgb[i * 3 + k] = (w0 * c[0][k] + w1 * c[1][k] + w2 * c[2][k]).clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }

    /// A line of the given width; with `bias` it is hidden where the surface is nearer.
    fn line(&mut self, a: Px, b: Px, width: usize, c: [u8; 3], bias: Option<f64>) {
        let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).ceil().clamp(1.0, 8192.0) as usize;
        for s in 0..=steps {
            let t = s as f64 / steps as f64;
            let p: Px = std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t);
            let (x, y) = (p[0].floor() as isize, p[1].floor() as isize);
            if let Some(bias) = bias {
                let inside = x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h;
                if !inside || self.depth[y as usize * self.w + x as usize] as f64 > p[2] + bias {
                    continue;
                }
            }
            for dy in 0..width {
                for dx in 0..width {
                    let half = (width / 2) as isize;
                    self.put(x + dx as isize - half, y + dy as isize - half, c);
                }
            }
        }
    }

    fn down(&self, f: usize) -> Img {
        let (w, h) = (self.w / f, self.h / f);
        let mut rgb = vec![0u8; w * h * 3];
        for y in 0..h {
            for x in 0..w {
                for k in 0..3 {
                    let mut s = 0usize;
                    for dy in 0..f {
                        for dx in 0..f {
                            s += self.rgb[((y * f + dy) * self.w + x * f + dx) * 3 + k] as usize;
                        }
                    }
                    rgb[(y * w + x) * 3 + k] = (s / (f * f)) as u8;
                }
            }
        }
        Img { w, h, rgb }
    }
}

/// The small letters the legend needs, on the grid of the engine's stroke font (x-height 4):
/// writing units in capitals would turn mm into Mm.
fn small(c: char) -> Option<&'static str> {
    Some(match c {
        'a' => "0.5,4 3,4 4,3 4,0;4,2 1,2 0,1 1,0 3,0 4,1",
        'd' => "4,6 4,0;4,3 3,4 1,4 0,3 0,1 1,0 3,0 4,1",
        'e' => "0,2 4,2 4,3 3,4 1,4 0,3 0,1 1,0 3.5,0",
        'm' => "0,0 0,4;0,3 1,4 2,3 2,0;2,3 3,4 4,3 4,0",
        'n' => "0,0 0,4;0,3 1,4 3,4 4,3 4,0",
        'o' => "1,0 3,0 4,1 4,3 3,4 1,4 0,3 0,1 1,0",
        'r' => "0,0 0,4;0,3 1,4 3,4 4,3",
        's' => "4,4 1,4 0,3 1,2 3,2 4,1 3,0 0,0",
        'v' => "0,4 2,0 4,4",
        'w' => "0,4 1,0 2,3 3,0 4,4",
        'x' => "0,0 4,4;0,4 4,0",
        _ => return None,
    })
}

/// `s` with its capital height 6 `unit` pixels and its top left corner at (x, y).
fn text(c: &mut Canvas, x: f64, y: f64, unit: f64, s: &str) {
    let mut strokes = Vec::new();
    for (n, ch) in s.chars().enumerate() {
        let Some(def) = small(ch).or_else(|| crate::text::strokes(ch.to_ascii_uppercase())) else { continue };
        for stroke in def.split(';') {
            let points: Vec<Px> = stroke
                .split_whitespace()
                .filter_map(|p| {
                    let (u, v) = p.split_once(',')?;
                    let (u, v): (f64, f64) = (u.parse().ok()?, v.parse().ok()?);
                    Some([x + (n as f64 * 5.6 + u) * unit, y + (6.0 - v) * unit, 0.0])
                })
                .collect();
            strokes.push(points);
        }
    }
    // a white rim first, so a label that lands on the coloured model stays readable
    let ink = (unit * 0.8).round() as usize;
    for (width, colour) in [(ink + 3 * SS, [255; 3]), (ink, INK)] {
        for w in strokes.iter().flat_map(|s| s.windows(2)) {
            c.line(w[0], w[1], width, colour, None);
        }
    }
}

/// Three significant digits without trailing zeros.
pub fn short(v: f64) -> String {
    if !v.is_finite() {
        return "inf".into();
    }
    if v == 0.0 {
        return "0".into();
    }
    let digits = (2 - v.abs().log10().floor() as i32).clamp(0, 4) as usize;
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// A round factor (1, 2, 5, 10 ...) that makes the movement visible.
fn magnify(deflection: f64, size: f64) -> f64 {
    let want = size * 0.06 / deflection.max(1e-12);
    if want < 2.0 {
        return 1.0;
    }
    let ten = 10f64.powf(want.log10().floor()).min(1e6);
    let lead = want / ten;
    ten * if lead >= 5.0 {
        5.0
    } else if lead >= 2.0 {
        2.0
    } else {
        1.0
    }
}

/// Edges where the surface folds (or ends), for the outlines.
fn folds(solid: &Solid) -> Vec<[P3; 2]> {
    let key = |p: P3| p.map(|v| (v / (solid.tol * 20.0)).round() as i64);
    let mut edges: Vec<([[i64; 3]; 2], usize, [P3; 2])> = Vec::with_capacity(solid.tri.len() * 3);
    for (i, t) in solid.tri.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            edges.push((if ka < kb { [ka, kb] } else { [kb, ka] }, i, [a, b]));
        }
    }
    edges.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    edges
        .chunk_by(|a, b| a.0 == b.0)
        .filter(|g| g.len() < 2 || g.iter().any(|e| dot(solid.normal[e.1], solid.normal[g[0].1]) < 0.85))
        .map(|g| g[0].2)
        .collect()
}

/// `arrows`: where a force acts, its direction and size.
pub fn render(solid: &Solid, stress: &Stress, arrows: &[(P3, P3, f64)]) -> Img {
    let size = solid.size;
    let view = unit([0.52, 0.48, 0.72]);
    let right = unit(cross([0.0, 1.0, 0.0], view));
    let up = cross(view, right);
    let flat = |p: P3| [dot(p, right), dot(p, up), dot(p, view)];
    let scale = magnify(stress.deflection, size);
    let step = size / 90.0;
    // the shown (moved, coloured) surface
    let lit = unit([0.3, 0.8, 0.5]);
    let shown = |p: P3, shade: f64| -> (P3, [f64; 3]) {
        match stress.sample(p) {
            Some((vm, u)) => (add(p, mul(u, scale)), colour(vm / stress.max_vm.max(1e-9)).map(|c| c * shade)),
            None => (p, UNSTRESSED.map(|c| c as f64 * shade)),
        }
    };
    let mut tris = Vec::new();
    for (i, t) in solid.tri.iter().enumerate() {
        let longest = (0..3).map(|k| len(sub(t[(k + 1) % 3], t[k]))).fold(0.0, f64::max);
        let n = ((longest / step).ceil() as usize).clamp(1, if solid.tri.len() > 20_000 { 4 } else { 64 });
        let (e1, e2) = (mul(sub(t[1], t[0]), 1.0 / n as f64), mul(sub(t[2], t[0]), 1.0 / n as f64));
        let shade = 0.62 + 0.38 * dot(solid.normal[i], lit).max(0.0);
        let at = |c: usize, r: usize| shown(add(t[0], add(mul(e1, c as f64), mul(e2, r as f64))), shade);
        for r in 0..n {
            for c in 0..n - r {
                tris.push([at(c, r), at(c + 1, r), at(c, r + 1)]);
                if c + r + 1 < n {
                    tris.push([at(c + 1, r), at(c + 1, r + 1), at(c, r + 1)]);
                }
            }
        }
    }
    let edges = folds(solid);
    let moved_edges: Vec<[P3; 2]> = edges
        .iter()
        .flat_map(|[a, b]| {
            let n = ((len(sub(*b, *a)) / step).ceil() as usize).clamp(1, 64);
            let at = move |i: usize| add(*a, mul(sub(*b, *a), i as f64 / n as f64));
            (0..n).map(move |i| [at(i), at(i + 1)])
        })
        .map(|[a, b]| [shown(a, 1.0).0, shown(b, 1.0).0])
        .collect();

    // fit both shapes and the arrows into the picture
    let arrow_len = size * 0.14;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let ghost = edges.iter().flatten().copied();
    let tips = arrows.iter().flat_map(|&(p, d, _)| [p, sub(p, mul(unit(d), arrow_len * 1.3))]);
    for p in tris.iter().flatten().map(|v| v.0).chain(ghost).chain(tips) {
        let q = flat(p);
        for a in 0..2 {
            (lo[a], hi[a]) = (lo[a].min(q[a]), hi[a].max(q[a]));
        }
    }
    let mut canvas = Canvas::new(W * SS, H * SS);
    let (area_w, area_h) = (((W - LEGEND) * SS) as f64, (H * SS) as f64);
    let margin = 40.0 * SS as f64;
    let zoom =
        ((area_w - 2.0 * margin) / (hi[0] - lo[0]).max(1e-9)).min((area_h - 2.0 * margin) / (hi[1] - lo[1]).max(1e-9));
    let px = |p: P3| -> Px {
        let q = flat(p);
        [
            area_w / 2.0 + (q[0] - (lo[0] + hi[0]) / 2.0) * zoom,
            area_h / 2.0 - (q[1] - (lo[1] + hi[1]) / 2.0) * zoom,
            q[2],
        ]
    };
    for [a, b] in &edges {
        canvas.line(px(*a), px(*b), SS, GHOST, None);
    }
    for t in &tris {
        canvas.triangle(t.map(|v| px(v.0)), t.map(|v| v.1));
    }
    for [a, b] in &moved_edges {
        canvas.line(px(*a), px(*b), SS, INK, Some(size * 0.004));
    }
    for &(p, d, newtons) in arrows {
        let d = unit(d);
        let head = shown(p, 1.0).0;
        let tail = sub(head, mul(d, arrow_len));
        let side = unit(cross(d, view));
        canvas.line(px(tail), px(head), 3 * SS, INK, None);
        for s in [-1.0, 1.0] {
            let wing = add(sub(head, mul(d, arrow_len * 0.28)), mul(side, s * arrow_len * 0.15));
            canvas.line(px(wing), px(head), 3 * SS, INK, None);
        }
        // beside the tail, clear of the shaft
        let at = px(tail);
        let (x, y) = ((at[0] + 14.0 * SS as f64).max(0.0), at[1].max(0.0));
        text(&mut canvas, x, y, 2.0 * SS as f64, &format!("{} N", short(newtons)));
    }
    // ring around the worst place
    let worst = px(shown(stress.at, 1.0).0);
    let ring = |a: usize| {
        let t = a as f64 / 40.0 * std::f64::consts::TAU;
        [worst[0] + 11.0 * SS as f64 * t.cos(), worst[1] + 11.0 * SS as f64 * t.sin(), worst[2]]
    };
    for a in 0..40 {
        canvas.line(ring(a), ring(a + 1), 2 * SS, INK, None);
    }

    let x0 = (W - LEGEND) * SS + 10 * SS;
    let (top, bar) = (90 * SS, 420 * SS);
    text(&mut canvas, x0 as f64, (50 * SS) as f64, 2.6 * SS as f64, "MPa");
    for y in 0..bar {
        let c = colour(1.0 - y as f64 / (bar - 1) as f64).map(|v| v as u8);
        for x in 0..28 * SS {
            canvas.put((x0 + x) as isize, (top + y) as isize, c);
        }
    }
    for i in 0..=4 {
        let y = top + (bar - 1) * (4 - i) / 4;
        for x in 28 * SS..36 * SS {
            for t in 0..SS {
                canvas.put((x0 + x) as isize, (y + t) as isize, INK);
            }
        }
        let v = stress.max_vm / 1e6 * i as f64 / 4.0;
        text(&mut canvas, (x0 + 44 * SS) as f64, y.saturating_sub(6 * SS) as f64, 2.0 * SS as f64, &short(v));
    }
    let mut y = top + bar + 30 * SS;
    for line in [format!("moves {} mm", short(stress.deflection * 1000.0)), format!("drawn x {}", short(scale))] {
        text(&mut canvas, x0 as f64, y as f64, 1.9 * SS as f64, &line);
        y += 26 * SS;
    }
    canvas.down(SS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_factors_are_short() {
        assert_eq!(short(0.012345), "0.0123");
        assert_eq!(short(4.0), "4");
        assert_eq!(short(1234.6), "1235");
        assert_eq!(magnify(1.0, 1.0), 1.0);
        assert_eq!(magnify(1e-4, 1.0), 500.0);
    }
}
