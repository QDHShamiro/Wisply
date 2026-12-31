//! The kinds: real size, colours, what they carry, and the function that models each.

use super::sculpt::{Sculpt, Shape};
use super::skin::{Coat, Cover};

/// What a kind is.
pub(super) struct Kit {
    /// real nose to tail length in metres
    pub length: f32,
    pub build: fn(&mut Sculpt, &Shape),
    pub coat: Coat,
    pub horns: f32,
    pub crest: f32,
    pub wings: f32,
    pub mane: bool,
    /// legs it stands on
    pub legs: u8,
    /// the build function makes its own horns from `horns=`
    pub own_horns: bool,
    pub horn: [f32; 3],
    pub eye: [f32; 3],
    pub mane_col: [f32; 3],
}

pub(super) fn lin(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) })
}

pub(super) fn hex(s: &str) -> [f32; 3] {
    lin(crate::lang::parse_color(s).unwrap_or([0.5, 0.5, 0.5]))
}

fn coat(cover: Cover, base: &str, belly: &str, pattern: &str, mark: &str, points: &str, hoof: &str) -> Coat {
    Coat {
        base: hex(base),
        belly: hex(belly),
        pattern: pattern.into(),
        mark: hex(mark),
        points: hex(points),
        hoof: hex(hoof),
        size: 1.0,
        cover,
        muzzle: None,
        back: 0.0,
        neck_z: 0.0,
        tail_z: 0.0,
    }
}

fn kit_of(length: f32, build: fn(&mut Sculpt, &Shape), coat: Coat) -> Kit {
    Kit {
        length,
        build,
        coat,
        horns: 0.0,
        crest: 0.0,
        wings: 0.0,
        mane: false,
        legs: 4,
        own_horns: false,
        horn: hex("#2a2420"),
        eye: hex("#2a1a0c"),
        mane_col: hex("#1a1412"),
    }
}

pub(super) fn kit(kind: &str) -> Kit {
    use Cover::{Feathers, Fur, Hide, Scales};
    match kind {
        "raptor" => Kit {
            legs: 2,
            eye: hex("#c98a1a"),
            horn: hex("#2b2622"),
            mane_col: hex("#4a3220"),
            ..kit_of(
                2.9,
                super::raptor::build,
                coat(Scales, "#8a6a45", "#e3d3b5", "stripes", "#3b2a1c", "#2a2220", "#2a2420"),
            )
        },
        "longneck" => Kit {
            horn: hex("#3a3630"),
            eye: hex("#2a1c10"),
            ..kit_of(
                21.0,
                super::longneck::build,
                coat(Hide, "#7c8068", "#c9c2a6", "spots", "#5a5a44", "#4a463c", "#3a3630"),
            )
        },
        "horse" => Kit {
            mane: true,
            eye: hex("#1a1008"),
            ..kit_of(2.4, super::horse::build, coat(Fur, "#6a3f22", "#7a4c2c", "coat", "#000000", "#1c1612", "#2a2420"))
        },
        "dragon" => Kit {
            horns: 0.85,
            crest: 0.5,
            wings: 1.0,
            horn: hex("#d8cdb0"),
            eye: hex("#ffb000"),
            ..kit_of(
                9.5,
                super::dragon::build,
                coat(Scales, "#6e1d17", "#d4a24a", "scales", "#2a0c0a", "#1a1010", "#2a2420"),
            )
        },
        "dog" => kit_of(
            1.3,
            super::mammal::build_dog,
            coat(Fur, "#a0713f", "#cfb184", "saddle", "#1f1712", "#1c1310", "#2a2420"),
        ),
        "cat" => Kit {
            eye: hex("#737846"),
            horn: hex("#d8cbb8"),
            ..kit_of(
                0.7,
                super::mammal::build_cat,
                coat(Fur, "#9c7c58", "#ddcfb6", "stripes", "#3f2e20", "#7a4440", "#2a2420"),
            )
        },
        "cow" => Kit {
            horns: 1.0,
            own_horns: true,
            horn: hex("#cdbf9c"),
            mane_col: hex("#1a1512"),
            ..kit_of(
                2.4,
                super::mammal::build_cow,
                coat(Fur, "#e6dfd3", "#eee8de", "patches", "#1b1613", "#4a3836", "#4a4038"),
            )
        },
        "bird" => Kit {
            legs: 2,
            eye: hex("#e3a21a"),
            horn: hex("#1c1814"),
            mane_col: hex("#2e2016"),
            ..kit_of(
                0.75,
                super::bird::build,
                coat(Feathers, "#4d3521", "#8a6a44", "plain", "#2a1c10", "#2a2018", "#c99a2a"),
            )
        },
        "triceratops" => Kit {
            horns: 1.0,
            own_horns: true,
            horn: hex("#cabd9b"),
            eye: hex("#8a5a18"),
            ..kit_of(
                8.5,
                super::beast::build_triceratops,
                coat(Scales, "#716a55", "#b7aa8a", "spots", "#453d30", "#3f382c", "#55463a"),
            )
        },
        "stegosaurus" => Kit {
            own_horns: true,
            horn: hex("#c3b595"),
            eye: hex("#6a4a18"),
            ..kit_of(
                8.0,
                super::beast::build_stegosaurus,
                coat(Scales, "#62693f", "#bcb088", "plain", "#8e482a", "#3f3c28", "#4a4034"),
            )
        },
        // trex and everything unknown
        _ => Kit {
            legs: 2,
            eye: hex("#a8681a"),
            horn: hex("#3b3026"),
            ..kit_of(
                12.0,
                super::trex::build,
                coat(Scales, "#6b5c3c", "#c4b083", "stripes", "#33271a", "#453a2c", "#2a2420"),
            )
        },
    }
}
