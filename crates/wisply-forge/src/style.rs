//! `style realistic|cartoon|horror|lowpoly`: one line sets model-wide defaults.
//! Only values the source did not set are touched, so a style never fights an explicit `wear=`.

use crate::material::{Kind, preset};
use crate::scene::{MatBase, MatSpec, Prim, Scene};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Plain,
    Realistic,
    Cartoon,
    Horror,
    Lowpoly,
}

pub const NAMES: &[&str] = &["realistic", "cartoon", "horror", "lowpoly"];

impl Style {
    pub fn parse(s: &str) -> Option<Style> {
        Some(match s.trim_matches('"').to_ascii_lowercase().as_str() {
            "realistic" | "real" | "realism" | "photo" | "pbr" => Style::Realistic,
            "cartoon" | "toon" | "stylized" | "stylised" | "cute" => Style::Cartoon,
            "horror" | "creepy" | "spooky" | "grim" => Style::Horror,
            "lowpoly" | "low_poly" | "low-poly" | "flat" | "polygon" => Style::Lowpoly,
            "plain" | "none" | "default" | "clean" => Style::Plain,
            _ => return None,
        })
    }
    /// Multiplier on circle segments and arc steps.
    pub fn detail(self) -> f32 {
        if self == Style::Lowpoly { 0.4 } else { 1.0 }
    }
    /// Flat shading (every face its own normal).
    pub fn flat(self) -> bool {
        self == Style::Lowpoly
    }
    /// Automatic micro-bevel on sharp boxes.
    pub fn micro_bevel(self) -> bool {
        self != Style::Lowpoly
    }
}

/// Apply the scene's style to materials and rounds (in place).
pub fn apply(scene: &mut Scene) {
    let st = scene.style;
    if st == Style::Plain {
        return;
    }
    for part in &mut scene.parts {
        grade(&mut part.mat, st);
        for b in &mut part.bodies {
            if let Some(m) = &mut b.mat {
                grade(m, st);
            }
            match st {
                Style::Lowpoly => {
                    b.round = 0.0;
                    b.bevel = 0.0;
                }
                Style::Cartoon if b.round == 0.0 && b.bevel == 0.0 => {
                    // soft, chunky edges: a round of 15 % of the thinnest side
                    let s = match b.prim {
                        Prim::Box { w, h, d } => w.min(h).min(d),
                        Prim::Cyl { r, h } => (2.0 * r).min(h),
                        Prim::Tube { t, h, .. } => (2.0 * t).min(h),
                        Prim::Cone { r1, r2, h } => (2.0 * r1.max(r2)).min(h),
                        _ => 0.0,
                    };
                    b.round = s * 0.15;
                }
                _ => {}
            }
        }
    }
}

/// Style defaults for one material: wear, dirt and age, plus a colour grade.
fn grade(m: &mut MatSpec, st: Style) {
    let kind = match &m.base {
        MatBase::Preset { name, .. } => preset(name).map(|p| p.kind),
        _ => None,
    };
    // glass, lights and liquids stay clean
    let clean =
        matches!(kind, Some(Kind::Glass | Kind::Neon | Kind::Screen | Kind::ScreenOn | Kind::Glow | Kind::Liquid));
    let (sat, val, wear, dirt, age) = match st {
        Style::Realistic => (1.0, 1.0, 0.25, 0.2, 0.0),
        Style::Cartoon => (1.3, 1.08, 0.0, 0.0, 0.0),
        Style::Horror => (0.5, 0.68, 0.5, 0.6, 0.7),
        _ => (1.0, 1.0, 0.0, 0.0, 0.0),
    };
    if !clean {
        if st == Style::Cartoon {
            // flat toy colours: no grime unless asked for
            m.wear.get_or_insert(0.0);
            m.dirt.get_or_insert(0.0);
            m.age.get_or_insert(0.0);
        } else {
            if wear > 0.0 {
                m.wear.get_or_insert(wear);
            }
            if dirt > 0.0 {
                m.dirt.get_or_insert(dirt);
            }
            if age > 0.0 {
                m.age.get_or_insert(age);
            }
        }
    }
    if sat == 1.0 && val == 1.0 {
        return;
    }
    let g = |c: [f32; 3]| regrade(c, sat, val);
    m.fade.iter_mut().for_each(|c| *c = g(*c));
    match &mut m.base {
        MatBase::Color(c) => {
            *c = g(*c);
            if let Some(t) = &mut m.tint {
                *t = g(*t);
            }
        }
        MatBase::Preset { name, color } => {
            if let Some(c) = color {
                *c = g(*c);
            } else {
                let main = m.tint.or_else(|| preset(name).map(|p| p.c1)).unwrap_or([0.6; 3]);
                m.tint = Some(g(main));
            }
        }
        MatBase::Custom { .. } => {}
    }
}

/// `--variants` without `rnd`: shift hue, saturation and value of every material a little
/// (the same material gets the same shift in all parts).
pub fn jitter(scene: &mut Scene, seed: u32) {
    let shift = |m: &mut MatSpec| {
        let key = m.key();
        let h = key.bytes().fold(seed.wrapping_mul(0x9e37_79b9), |a, b| crate::math::hash32(a ^ b as u32));
        let f = |k: u32| crate::math::hash32(h ^ k) as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let (dh, sat, val) = (f(1) * 0.03, 1.0 + f(2) * 0.22, 1.0 + f(3) * 0.16);
        let g = |c: [f32; 3]| regrade(hue(c, dh), sat, val);
        m.fade.iter_mut().for_each(|c| *c = g(*c));
        match &mut m.base {
            MatBase::Color(c) => *c = g(*c),
            MatBase::Preset { name, color } => match color {
                Some(c) => *c = g(*c),
                None => {
                    let main = m.tint.or_else(|| preset(name).map(|p| p.c1)).unwrap_or([0.6; 3]);
                    m.tint = Some(g(main));
                }
            },
            MatBase::Custom { .. } => {}
        }
    };
    for part in &mut scene.parts {
        shift(&mut part.mat);
        for b in &mut part.bodies {
            if let Some(m) = &mut b.mat {
                shift(m);
            }
        }
    }
}

/// Rotate the hue of an sRGB colour by `d` turns.
fn hue(c: [f32; 3], d: f32) -> [f32; 3] {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let ch = mx - mn;
    if ch < 1e-5 {
        return c;
    }
    let h = if mx == c[0] {
        ((c[1] - c[2]) / ch).rem_euclid(6.0)
    } else if mx == c[1] {
        (c[2] - c[0]) / ch + 2.0
    } else {
        (c[0] - c[1]) / ch + 4.0
    };
    let h = (h / 6.0 + d).rem_euclid(1.0) * 6.0;
    let x = ch * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (ch, x, 0.0),
        1 => (x, ch, 0.0),
        2 => (0.0, ch, x),
        3 => (0.0, x, ch),
        4 => (x, 0.0, ch),
        _ => (ch, 0.0, x),
    };
    [r + mn, g + mn, b + mn]
}

/// Scale saturation and value of an sRGB colour.
pub fn regrade(c: [f32; 3], sat: f32, val: f32) -> [f32; 3] {
    let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    c.map(|x| ((l + (x - l) * sat) * val).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(src: &str) -> crate::pipeline::Model {
        let (m, d) = crate::pipeline::build_model("s.forge", src);
        assert!(d.iter().all(|d| !d.is_error()), "{d:?}");
        m.unwrap()
    }

    #[test]
    fn style_line_changes_the_whole_model() {
        let body =
            "part a mat=oak\n  box 0.4 0.4 0.4 at 0 0.2 0\npart b mat=paint(#c03020)\n  cyl 0.1 0.3 at 0.5 0.15 0\n";
        let plain = build(body);
        let low = build(&format!("style lowpoly\n{body}"));
        let toon = build(&format!("style cartoon\n{body}"));
        let horror = build(&format!("style horror\n{body}"));
        let real = build(&format!("style realistic\n{body}"));
        // lowpoly: fewer triangles, no micro-bevel; cartoon: rounder, so more
        assert!(low.tri_count() < plain.tri_count(), "{} vs {}", low.tri_count(), plain.tri_count());
        assert!(toon.tri_count() > plain.tri_count());
        // horror: darker, greyer colours and grime; realistic: wear and dirt by default
        let red = |m: &crate::pipeline::Model| match &m.mats[1].spec.base {
            MatBase::Preset { color: Some(c), .. } => *c,
            _ => panic!(),
        };
        assert!(red(&horror)[0] < red(&plain)[0] * 0.8);
        assert_eq!(horror.mats[0].spec.age, Some(0.7));
        assert_eq!(real.mats[0].spec.wear, Some(0.25));
        assert_eq!(plain.mats[0].spec.wear, None);
        for m in [&plain, &low, &toon, &horror, &real] {
            assert!(m.nodes.iter().all(|n| n.closed));
        }
    }

    #[test]
    fn explicit_values_win_and_unknown_style_warns() {
        let m = build("style horror\npart a mat=oak wear=0.1\n  box 0.4 0.4 0.4\n");
        assert_eq!(m.mats[0].spec.wear, Some(0.1));
        let (_, d) = crate::pipeline::build_model("s.forge", "style comic\npart a\n  box 1 1 1\n");
        assert!(d.iter().any(|d| d.msg.contains("style")), "{d:?}");
    }
}
