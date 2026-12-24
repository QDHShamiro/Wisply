//! 3D text: `text "PEPE'S PIZZA" h=0.2 depth=0.02 [font="x.ttf"]`. The built-in font is a
//! stroke font drawn for this engine (own work, no licence needed); a TrueType/OpenType file
//! given by the user is read with ttf-parser. Every glyph becomes one extruded 2D shape.

use crate::scene::{Item2, Op, Shape2, Shape2Item};

/// Strokes on a 4 x 6 grid (y up, baseline 0, cap height 6); `;` starts a new stroke.
pub(crate) fn strokes(c: char) -> Option<&'static str> {
    Some(match c {
        'A' => "0,0 0,4 1,6 3,6 4,4 4,0;0,3 4,3",
        'B' => "0,0 0,6 3,6 4,5 4,4 3,3 0,3;3,3 4,2 4,1 3,0 0,0",
        'C' => "4,5 3,6 1,6 0,5 0,1 1,0 3,0 4,1",
        'D' => "0,0 0,6 2.5,6 4,4.5 4,1.5 2.5,0 0,0",
        'E' => "4,6 0,6 0,0 4,0;0,3 3,3",
        'F' => "4,6 0,6 0,0;0,3 3,3",
        'G' => "4,5 3,6 1,6 0,5 0,1 1,0 3,0 4,1 4,3 2,3",
        'H' => "0,0 0,6;4,0 4,6;0,3 4,3",
        'I' => "1,6 3,6;2,6 2,0;1,0 3,0",
        'J' => "1,6 4,6;3,6 3,1 2,0 1,0 0,1",
        'K' => "0,0 0,6;4,6 0,2;1.3,3.3 4,0",
        'L' => "0,6 0,0 4,0",
        'M' => "0,0 0,6 2,3 4,6 4,0",
        'N' => "0,0 0,6 4,0 4,6",
        'O' => "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0",
        'P' => "0,0 0,6 3,6 4,5 4,4 3,3 0,3",
        'Q' => "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0;2.5,1.5 4,0",
        'R' => "0,0 0,6 3,6 4,5 4,4 3,3 0,3;2,3 4,0",
        'S' => "4,5 3,6 1,6 0,5 0,4 1,3 3,3 4,2 4,1 3,0 1,0 0,1",
        'T' => "0,6 4,6;2,6 2,0",
        'U' => "0,6 0,1 1,0 3,0 4,1 4,6",
        'V' => "0,6 2,0 4,6",
        'W' => "0,6 1,0 2,3 3,0 4,6",
        'X' => "0,0 4,6;0,6 4,0",
        'Y' => "0,6 2,3 4,6;2,3 2,0",
        'Z' => "0,6 4,6 0,0 4,0",
        '0' => "1,0 3,0 4,1 4,5 3,6 1,6 0,5 0,1 1,0;0.5,1 3.5,5",
        '1' => "1,5 2,6 2,0;1,0 3,0",
        '2' => "0,5 1,6 3,6 4,5 4,4 0,0 4,0",
        '3' => "0,5 1,6 3,6 4,5 4,4 3,3 1.5,3;3,3 4,2 4,1 3,0 1,0 0,1",
        '4' => "3,0 3,6 0,2 4,2",
        '5' => "4,6 0,6 0,3 3,3 4,2 4,1 3,0 1,0 0,1",
        '6' => "4,5 3,6 1,6 0,5 0,1 1,0 3,0 4,1 4,2 3,3 0,3",
        '7' => "0,6 4,6 1.5,0",
        '8' => "1,3 0,4 0,5 1,6 3,6 4,5 4,4 3,3 1,3 0,2 0,1 1,0 3,0 4,1 4,2 3,3",
        '9' => "4,3 1,3 0,4 0,5 1,6 3,6 4,5 4,1 3,0 1,0 0,1",
        '.' => "2,0 2,0.01",
        ',' => "2,0.4 1.5,-0.8",
        '\'' => "2,6 2,4.6",
        '"' => "1.3,6 1.3,4.6;2.7,6 2.7,4.6",
        '!' => "2,6 2,2;2,0 2,0.01",
        '?' => "0,5 1,6 3,6 4,5 4,4 2,2.5 2,2;2,0 2,0.01",
        '-' => "0.8,3 3.2,3",
        '+' => "0.5,3 3.5,3;2,1.5 2,4.5",
        ':' => "2,4 2,4.01;2,1 2,1.01",
        '/' => "0,0 4,6",
        '&' => "4,0 1,4.5 1,5.5 1.5,6 2.5,6 3,5.5 3,4.5 0,2 0,1 1,0 2.5,0 4,2.5",
        '#' => "1,0 1.5,6;2.5,0 3,6;0,2 4,2;0,4 4,4",
        '%' => "0,0 4,6;0.7,5.3 0.71,5.3;3.3,0.7 3.31,0.7",
        '(' => "2.5,6 1.5,4.5 1.5,1.5 2.5,0",
        ')' => "1.5,6 2.5,4.5 2.5,1.5 1.5,0",
        '*' => "2,4.5 2,1.5;0.7,3.75 3.3,2.25;0.7,2.25 3.3,3.75",
        '$' => "4,5 3,5.5 1,5.5 0,4.6 1,3 3,3 4,1.4 3,0.5 1,0.5 0,1;2,6.3 2,-0.3",
        _ => return None,
    })
}

/// 2D shapes of all glyphs (one per visible character), centred on the origin, cap height `h`.
pub fn glyphs(text: &str, h: f32, font: Option<&[u8]>) -> Result<Vec<Shape2>, String> {
    let mut shapes = match font {
        Some(data) => ttf_glyphs(text, data)?,
        None => stroke_glyphs(text),
    };
    // scale to the cap height and centre the whole line
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for s in &shapes {
        let (a, b) = s.bounds();
        for k in 0..2 {
            lo[k] = lo[k].min(a[k]);
            hi[k] = hi[k].max(b[k]);
        }
    }
    if shapes.is_empty() {
        return Err(format!("no drawable letters in \"{text}\""));
    }
    // stroke letters are a stroke width taller than their centre lines: h is the outer height
    let k = if font.is_some() { h / 6.0 } else { h / 6.75 };
    let cx = (lo[0] + hi[0]) / 2.0;
    for s in shapes.iter_mut() {
        for it in s.items.iter_mut() {
            it.at = [(it.at[0] - cx) * k, (it.at[1] - 3.0) * k];
            scale_item(&mut it.item, k);
        }
    }
    Ok(shapes)
}

fn scale_item(it: &mut Item2, k: f32) {
    match it {
        Item2::Poly(p) => p.iter_mut().for_each(|q| *q = [q[0] * k, q[1] * k]),
        Item2::Circle { r } => *r *= k,
        _ => {}
    }
}

fn stroke_glyphs(text: &str) -> Vec<Shape2> {
    let w = 0.75f32; // stroke width in grid units (cap height 6)
    let mut x0 = 0.0f32;
    let mut out = Vec::new();
    for c in text.chars() {
        let c = c.to_ascii_uppercase();
        if c == ' ' {
            x0 += 3.5;
            continue;
        }
        let Some(def) = strokes(c).or_else(|| strokes('?')) else { continue };
        let mut items = Vec::new();
        for stroke in def.split(';') {
            let pts: Vec<[f32; 2]> = stroke
                .split_whitespace()
                .filter_map(|p| {
                    let (a, b) = p.split_once(',')?;
                    Some([a.parse::<f32>().ok()? + x0, b.parse().ok()?])
                })
                .collect();
            for q in &pts {
                items.push(Shape2Item { op: Op::Add, item: Item2::Circle { r: w / 2.0 }, at: *q, rot: 0.0 });
            }
            for s in pts.windows(2) {
                let (a, b) = (s[0], s[1]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy);
                if l < 0.05 {
                    continue;
                }
                let (nx, ny) = (-dy / l * w / 2.0, dx / l * w / 2.0);
                let poly = vec![
                    [a[0] + nx, a[1] + ny],
                    [a[0] - nx, a[1] - ny],
                    [b[0] - nx, b[1] - ny],
                    [b[0] + nx, b[1] + ny],
                ];
                items.push(Shape2Item { op: Op::Add, item: Item2::Poly(poly), at: [0.0, 0.0], rot: 0.0 });
            }
        }
        out.push(Shape2 { items });
        x0 += 5.2;
    }
    out
}

/// Glyph outlines of a TrueType/OpenType font, in units where the cap height is 6.
fn ttf_glyphs(text: &str, data: &[u8]) -> Result<Vec<Shape2>, String> {
    let face = ttf_parser::Face::parse(data, 0).map_err(|e| format!("font: {e}"))?;
    let cap = face.capital_height().filter(|c| *c > 0).map(f32::from).unwrap_or(face.ascender() as f32 * 0.7);
    let k = 6.0 / cap.max(1.0);
    let mut x0 = 0.0f32;
    let mut out = Vec::new();
    for c in text.chars() {
        let Some(g) = face.glyph_index(c) else { continue };
        let mut b = Outline { loops: Vec::new(), cur: Vec::new(), k, x0 };
        if face.outline_glyph(g, &mut b).is_some() {
            b.close();
            let loops = b.loops;
            let mut items = Vec::new();
            // a loop inside an odd number of others is a hole
            for (i, l) in loops.iter().enumerate() {
                let inside =
                    loops.iter().enumerate().filter(|(j, o)| *j != i && crate::exact::point_in_poly(l[0], o)).count();
                let op = if inside % 2 == 1 { Op::Sub } else { Op::Add };
                items.push(Shape2Item { op, item: Item2::Poly(l.clone()), at: [0.0, 0.0], rot: 0.0 });
            }
            items.sort_by_key(|i| i.op == Op::Sub);
            if !items.is_empty() {
                out.push(Shape2 { items });
            }
        }
        x0 += face.glyph_hor_advance(g).map(f32::from).unwrap_or(cap * 0.6) * k;
    }
    Ok(out)
}

struct Outline {
    loops: Vec<Vec<[f32; 2]>>,
    cur: Vec<[f32; 2]>,
    k: f32,
    x0: f32,
}

impl Outline {
    fn p(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.k + self.x0, y * self.k]
    }
    fn last(&self) -> [f32; 2] {
        self.cur.last().copied().unwrap_or([self.x0, 0.0])
    }
    fn close(&mut self) {
        let mut l = std::mem::take(&mut self.cur);
        if l.len() > 1 && l[0] == l[l.len() - 1] {
            l.pop();
        }
        if l.len() >= 3 && crate::scene::signed_area(&l).abs() > 1e-6 {
            self.loops.push(l);
        }
    }
}

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close();
        let p = self.p(x, y);
        self.cur.push(p);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.p(x, y);
        self.cur.push(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.last(), self.p(x1, y1), self.p(x, y));
        for i in 1..=6 {
            let t = i as f32 / 6.0;
            let u = 1.0 - t;
            self.cur.push([
                u * u * a[0] + 2.0 * u * t * b[0] + t * t * c[0],
                u * u * a[1] + 2.0 * u * t * b[1] + t * t * c[1],
            ]);
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.last(), self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        for i in 1..=8 {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            self.cur.push([
                w[0] * a[0] + w[1] * b[0] + w[2] * c[0] + w[3] * d[0],
                w[0] * a[1] + w[1] * b[1] + w[2] * c[1] + w[3] * d[1],
            ]);
        }
    }
    fn close(&mut self) {
        Outline::close(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_has_strokes_and_text_is_centred() {
        for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789.,'!?-:&/".chars() {
            assert!(strokes(c).is_some(), "{c}");
        }
        let g = glyphs("Pepe's Pizza", 0.2, None).unwrap();
        assert_eq!(g.len(), 11);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        let (mut ylo, mut yhi) = (f32::MAX, f32::MIN);
        for s in &g {
            let (a, b) = s.bounds();
            lo = lo.min(a[0]);
            hi = hi.max(b[0]);
            ylo = ylo.min(a[1]);
            yhi = yhi.max(b[1]);
        }
        assert!((lo + hi).abs() < 1e-3, "centred: {lo} {hi}");
        assert!((yhi - ylo - 0.2).abs() < 0.04, "cap height {}", yhi - ylo);
        assert!(glyphs("   ", 0.2, None).is_err());
    }
}
