//! Particles: each is a plain function of the time since it began.

use crate::math::*;
use crate::world::Vertex;

#[derive(Debug, Clone)]
pub struct Burst {
    pub kind: &'static str,
    pub at: V3,
    pub t: f32,
    pub size: f32,
    pub seed: i32,
    /// Texture of the pieces, for broken blocks.
    pub tex: Option<(u32, V3)>,
}

pub const KINDS: &[&str] = &[
    "crit", "damage", "sweep", "poof", "boom", "totem", "heart", "flame", "smoke", "pieces", "portal", "spark",
    "clash", "petals", "blood", "cloud",
];

struct Style {
    files: &'static [&'static str],
    count: usize,
    life: f32,
    speed: f32,
    up: f32,
    fall: f32,
    size: f32,
    spread: f32,
    colors: &'static [V3],
    /// Runs through its files while it lives.
    plays: bool,
    /// Seconds over which they begin.
    over: f32,
}

const WHITE: &[V3] = &[[1.0; 3]];

fn style(kind: &str) -> Style {
    let s = Style {
        files: &["particle/generic_7"],
        count: 10,
        life: 0.6,
        speed: 1.0,
        up: 0.0,
        fall: 0.0,
        size: 0.1,
        spread: 0.2,
        colors: WHITE,
        plays: false,
        over: 0.0,
    };
    match kind {
        "crit" => Style {
            files: &["particle/critical_hit"],
            count: 16,
            life: 0.5,
            speed: 4.2,
            up: 1.0,
            fall: 7.0,
            size: 0.11,
            colors: &[[0.95, 0.9, 0.8], [0.75, 0.68, 0.58]],
            ..s
        },
        "spark" => Style {
            files: &["particle/enchanted_hit"],
            count: 16,
            life: 0.5,
            speed: 4.2,
            up: 1.0,
            fall: 7.0,
            size: 0.11,
            colors: &[[0.3, 0.8, 0.8]],
            ..s
        },
        "clash" => Style {
            files: &["particle/critical_hit"],
            count: 60,
            life: 0.5,
            speed: 8.5,
            up: 1.2,
            fall: 9.0,
            size: 0.07,
            colors: &[[1.0, 0.95, 0.7], [1.0, 0.7, 0.3], [1.0; 3]],
            ..s
        },
        "cloud" => Style { count: 120, life: 0.85, speed: 4.2, up: 0.9, size: 0.15, spread: 0.5, ..s },
        "blood" => Style {
            count: 190,
            life: 1.5,
            speed: 7.5,
            up: 1.6,
            fall: 9.0,
            size: 0.13,
            spread: 0.25,
            colors: &[[0.85, 0.06, 0.04], [0.65, 0.03, 0.03], [0.95, 0.16, 0.1]],
            ..s
        },
        "petals" => Style {
            files: &["particle/cherry_0", "particle/cherry_3", "particle/cherry_6", "particle/cherry_9"],
            count: 300,
            life: 5.0,
            speed: 0.5,
            up: -0.75,
            size: 0.07,
            spread: 13.0,
            over: 9.0,
            ..s
        },
        "damage" => {
            Style { files: &["particle/damage"], count: 4, life: 0.8, speed: 1.2, up: 1.4, fall: 4.0, size: 0.12, ..s }
        }
        "sweep" => Style {
            files: &[
                "particle/sweep_0",
                "particle/sweep_1",
                "particle/sweep_2",
                "particle/sweep_3",
                "particle/sweep_4",
                "particle/sweep_5",
                "particle/sweep_6",
                "particle/sweep_7",
            ],
            count: 1,
            life: 0.25,
            speed: 0.0,
            size: 0.9,
            spread: 0.0,
            plays: true,
            ..s
        },
        "poof" => Style {
            files: &[
                "particle/generic_7",
                "particle/generic_6",
                "particle/generic_5",
                "particle/generic_4",
                "particle/generic_3",
                "particle/generic_2",
                "particle/generic_1",
                "particle/generic_0",
            ],
            count: 22,
            life: 0.9,
            speed: 0.7,
            up: 0.5,
            size: 0.16,
            spread: 0.6,
            plays: true,
            ..s
        },
        "smoke" => Style {
            files: &["particle/big_smoke_0", "particle/big_smoke_3", "particle/big_smoke_6", "particle/big_smoke_9"],
            count: 12,
            life: 3.0,
            speed: 0.25,
            up: 1.1,
            size: 0.45,
            spread: 0.4,
            colors: &[[0.75; 3], [0.6; 3]],
            plays: true,
            over: 2.0,
            ..s
        },
        "boom" => Style {
            files: &[
                "particle/explosion_0",
                "particle/explosion_2",
                "particle/explosion_4",
                "particle/explosion_6",
                "particle/explosion_8",
                "particle/explosion_10",
                "particle/explosion_12",
                "particle/explosion_14",
                "particle/explosion_15",
            ],
            count: 14,
            life: 0.45,
            speed: 0.8,
            size: 1.5,
            spread: 1.3,
            colors: &[[1.0; 3], [0.82; 3], [0.68; 3]],
            plays: true,
            over: 0.25,
            ..s
        },
        "totem" => Style {
            files: &["particle/glitter_7", "particle/glitter_5", "particle/glitter_3", "particle/glitter_0"],
            count: 110,
            life: 1.6,
            speed: 5.0,
            up: 2.5,
            fall: 5.5,
            size: 0.13,
            colors: &[[0.9, 0.95, 0.25], [0.35, 0.85, 0.2], [0.75, 0.9, 0.3]],
            plays: true,
            over: 0.5,
            ..s
        },
        "portal" => Style {
            count: 50,
            life: 0.9,
            speed: 1.2,
            size: 0.07,
            spread: 0.7,
            colors: &[[0.72, 0.25, 0.9], [0.5, 0.15, 0.7]],
            ..s
        },
        "heart" => Style {
            files: &["particle/heart"],
            count: 6,
            life: 1.2,
            speed: 0.3,
            up: 0.9,
            size: 0.17,
            spread: 0.6,
            over: 0.8,
            ..s
        },
        "flame" => Style {
            files: &["particle/flame"],
            count: 24,
            life: 0.9,
            speed: 0.4,
            up: 0.7,
            size: 0.1,
            spread: 0.4,
            over: 0.8,
            ..s
        },
        _ => Style { count: 34, life: 0.9, speed: 2.1, up: 1.8, fall: 13.0, size: 0.085, spread: 0.45, ..s },
    }
}

/// Pictures a burst needs.
pub fn files(kind: &str) -> &'static [&'static str] {
    style(kind).files
}

/// Writes the particles of `b` at time `t`; they look to the camera, whose
/// right and up are given.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    out: &mut Vec<Vertex>,
    b: &Burst,
    t: f32,
    right: V3,
    up: V3,
    tex: &dyn Fn(&str) -> u32,
    floor: f32,
    light: [u8; 2],
) {
    let s = style(b.kind);
    let since = t - b.t;
    if since < 0.0 || since > s.life * 1.3 + s.over {
        return;
    }
    let many = if matches!(b.kind, "boom" | "pieces" | "smoke" | "blood" | "cloud") {
        (s.count as f32 * b.size) as usize
    } else {
        s.count
    };
    for i in 0..many.min(400) {
        let r = |k: i32| rnd(i as i32, k, b.seed);
        let life = s.life * (0.7 + 0.6 * r(1));
        let age = since - s.over * r(2);
        if age < 0.0 || age > life {
            continue;
        }
        let k = age / life;
        let round = r(3) * std::f32::consts::TAU;
        let high = r(4) * 2.0 - 1.0;
        let flat = (1.0 - high * high).sqrt();
        let way = [round.cos() * flat, high, round.sin() * flat];
        let wide = s.spread * if b.kind == "boom" { b.size } else { 1.0 };
        let start = add(b.at, [way[0] * wide * r(5), way[1] * wide * r(6), way[2] * wide * r(7)]);
        let drag = (1.0 - (-2.2 * age).exp()) / 2.2;
        let v = mul(way, s.speed * (0.4 + 0.6 * r(8)));
        let mut p =
            add(start, [v[0] * drag, v[1] * drag + s.up * (0.5 + r(9)) * age - s.fall * age * age * 0.5, v[2] * drag]);
        if s.fall > 0.0 {
            p[1] = p[1].max(floor + 0.05);
        }
        let mut size = s.size * (0.75 + 0.5 * r(10)) * if b.kind == "sweep" { b.size } else { 1.0 };
        if matches!(b.kind, "flame" | "crit" | "pieces" | "blood" | "cloud") {
            size *= 1.0 - k * k * 0.7;
        }
        let (layer, c, uv) = match b.tex {
            None if matches!(b.kind, "blood" | "cloud") => {
                (0, s.colors[(r(11) * s.colors.len() as f32) as usize % s.colors.len()], [0.5; 4])
            }
            Some((layer, c)) => {
                let (u, v) = ((r(11) * 3.0).floor() / 4.0, (r(12) * 3.0).floor() / 4.0);
                (layer, c, [u, v, u + 0.25, v + 0.25])
            }
            None => {
                let j = if s.plays { (k * s.files.len() as f32) as usize } else { 0 };
                let c = s.colors[(r(13) * s.colors.len() as f32) as usize % s.colors.len()];
                (tex(s.files[j.min(s.files.len() - 1)]), c, [0.0, 0.0, 1.0, 1.0])
            }
        };
        let bright = matches!(b.kind, "flame" | "clash" | "totem" | "boom" | "sweep" | "portal");
        let light = [if bright { 255 } else { light[0] * 17 }, light[1] * 17, if bright { 8 } else { 6 }, 0];
        sprite(out, p, size, right, up, layer, c, uv, light);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn sprite(
    out: &mut Vec<Vertex>,
    p: V3,
    size: f32,
    right: V3,
    up: V3,
    tex: u32,
    c: V3,
    uv: [f32; 4],
    light: [u8; 4],
) {
    let (r, u) = (mul(right, size), mul(up, size));
    let color = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255];
    let at = [add(sub(p, r), u), sub(sub(p, r), u), sub(add(p, r), u), add(add(p, r), u)];
    let uvs = [[uv[0], uv[1]], [uv[0], uv[3]], [uv[2], uv[3]], [uv[2], uv[1]]];
    let v = [0, 1, 2, 3].map(|i| Vertex { at: at[i], uv: uvs[i], tex, color, light, gi: [0; 4] });
    out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
}
