//! Openings as a grid (`rep`) and what fills them: frame, glass, leaf, knobs.

use super::Opening;
use super::house::solid_box;
use std::fmt::Write;

/// Parse `rep N [spacing]`, `fill`, `frame=` and `leaf=` of a `door`/`window`/`opening` line.
pub(super) struct Grid {
    pub rest: Vec<crate::lang::Tok>,
    pub count: u32,
    pub spacing: Option<crate::lang::Tok>,
    pub fill: bool,
}

pub(super) fn grid(pos: &[crate::lang::Tok]) -> Result<Grid, crate::lang::Tok> {
    let mut g = Grid { rest: Vec::new(), count: 1, spacing: None, fill: false };
    let mut i = 0;
    while i < pos.len() {
        match pos[i].s.to_ascii_lowercase().as_str() {
            "fill" => g.fill = true,
            "rep" => {
                let n = pos.get(i + 1).and_then(|t| t.s.parse::<u32>().ok()).filter(|n| (1..=100).contains(n));
                g.count = n.ok_or_else(|| pos[i].clone())?;
                i += 1;
                if let Some(t) = pos.get(i + 1).filter(|t| !t.s.eq_ignore_ascii_case("fill")) {
                    g.spacing = Some(t.clone());
                    i += 1;
                }
            }
            _ => g.rest.push(pos[i].clone()),
        }
        i += 1;
    }
    Ok(g)
}

/// Does the file build windows of its own? Then the `window` of a room is only the hole for them.
pub(in crate::lang) fn own_windows(lines: &[crate::lang::Line]) -> bool {
    let word = |s: &str, w: &str| s.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphabetic()).any(|x| x == w);
    let any = |s: &str, list: &[&str]| list.iter().any(|w| word(s, w));
    lines.iter().any(|l| {
        let head = l.toks[0].s.to_ascii_lowercase();
        let rest = l.toks[1..].iter().filter(|t| head == "use" || !t.s.starts_with('"'));
        match head.as_str() {
            "window" => false,
            "part" => {
                l.toks.get(1).is_some_and(|t| any(&t.s, &["window", "windows", "glass", "pane", "panes", "glazing"]))
            }
            _ => rest.chain([&l.toks[0]]).any(|t| any(&t.s, &["window", "windows", "pane", "panes", "glazing"])),
        }
    })
}

/// Frames, glass and leaves of the filled openings of one room, as part bodies.
#[derive(Default)]
pub(super) struct Fills {
    /// of doors, and of windows
    frames: [std::collections::BTreeMap<String, String>; 2],
    glass: String,
    leaves: std::collections::BTreeMap<String, String>,
    knobs: String,
}

impl Fills {
    /// `u0..u1`, `y0..y1`: the hole; `mid`: the middle of the wall on the other axis; `t`: its
    /// thickness; `out`: -1/1 towards outside.
    pub fn add(&mut self, o: &Opening, along_x: bool, mid: f32, t: f32, out: f32) {
        let Some(fill) = &o.fill else { return };
        let (u0, u1, y0, y1) = (o.at - o.w / 2.0, o.at + o.w / 2.0, o.sill, o.sill + o.h);
        // a box given along the wall (u), up (y) and across it (v, from the middle)
        let put = |src: &mut String, a: (f32, f32), y: (f32, f32), v: (f32, f32)| {
            if a.1 - a.0 > 1e-4 && y.1 - y.0 > 1e-4 {
                let (cu, lu, cv, lv) = ((a.0 + a.1) / 2.0, a.1 - a.0, mid + out * (v.0 + v.1) / 2.0, v.1 - v.0);
                let (c, s) = if along_x { ([cu, 0.0, cv], [lu, 0.0, lv]) } else { ([cv, 0.0, cu], [lv, 0.0, lu]) };
                solid_box(src, [c[0], (y.0 + y.1) / 2.0, c[2]], [s[0], y.1 - y.0, s[2]]);
            }
        };
        let fw = (o.w.min(o.h) * 0.12).min(0.06);
        let fd = (t * 0.6).min(0.08) / 2.0;
        let door = o.door;
        let frames = self.frames[usize::from(!door)].entry(fill.0.clone()).or_default();
        put(frames, (u0, u0 + fw), (y0, y1), (-fd, fd));
        put(frames, (u1 - fw, u1), (y0, y1), (-fd, fd));
        put(frames, (u0 + fw, u1 - fw), (y1 - fw, y1), (-fd, fd));
        if door {
            let leaf = self.leaves.entry(fill.1.clone()).or_default();
            put(leaf, (u0 + fw + 0.003, u1 - fw - 0.003), (y0 + 0.008, y1 - fw - 0.003), (-0.022, 0.022));
            if o.w > 0.5 && o.h > 1.4 {
                for v in [-0.06, 0.022] {
                    put(&mut self.knobs, (u1 - fw - 0.11, u1 - fw - 0.07), (y0 + 1.0, y0 + 1.04), (v, v + 0.038));
                }
            }
        } else {
            put(frames, (u0 + fw, u1 - fw), (y0, y0 + fw), (-fd, fd));
            put(&mut self.glass, (u0 + fw - 0.01, u1 - fw + 0.01), (y0 + fw - 0.01, y1 - fw + 0.01), (-0.004, 0.004));
            if o.w > 0.9 {
                put(frames, (o.at - 0.02, o.at + 0.02), (y0 + fw, y1 - fw), (-fd * 0.7, fd * 0.7));
            }
            // a sill board outside, sunk into the wall below so no two faces lie in one plane
            if y0 > 0.05 {
                put(frames, (u0 - 0.04, u1 + 0.04), (y0 - 0.035, y0 + 0.012), (fd * 0.5, t / 2.0 + 0.05));
            }
        }
    }

    pub fn source(&self, name: &str, src: &mut String) {
        let mut put = |part: String, mat: &str, bodies: &str| {
            if !bodies.is_empty() {
                let _ = write!(src, "part {name}_{part} mat={mat}\n{bodies}");
            }
        };
        for (frames, part) in self.frames.iter().zip(["frames", "windows"]) {
            for (i, (mat, bodies)) in frames.iter().enumerate() {
                put(if i == 0 { part.into() } else { format!("{part}{}", i + 1) }, mat, bodies);
            }
        }
        put("glass".into(), "glass", &self.glass);
        for (i, (mat, bodies)) in self.leaves.iter().enumerate() {
            put(if i == 0 { "doors".into() } else { format!("doors{}", i + 1) }, mat, bodies);
        }
        put("knobs".into(), "brass", &self.knobs);
    }
}
