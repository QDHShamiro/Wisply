//! Animals that are one of the kinds with other measures and another coat: a lion is a cat, a wolf is a dog.

/// What a breed changes. `line` is what its `creature` line would say, options of the real line win.
#[derive(Clone, Copy, Debug)]
pub struct Breed {
    pub names: &'static [&'static str],
    pub kind: &'static str,
    pub line: &'static str,
    /// length of the ears (1 = the kind's own) and how round their tips are (0 pointed .. 1)
    pub ear: [f32; 2],
    /// size of the eyes
    pub eye: f32,
    /// a mane around the whole neck and a tuft at the tail
    pub ruff: bool,
    pub udder: bool,
    /// colour of beak and feet of a bird
    pub beak: Option<&'static str>,
}

/// The kind itself, nothing changed.
pub const PLAIN: Breed =
    Breed { names: &[], kind: "", line: "", ear: [1.0, 0.0], eye: 1.0, ruff: false, udder: true, beak: None };

const BIG_CAT: Breed = Breed { kind: "cat", ear: [0.62, 1.0], eye: 0.62, ..PLAIN };

pub const BREEDS: [Breed; 12] = [
    Breed {
        names: &["wolf"],
        kind: "dog",
        line: "length=1.75 color=#857f75 belly=#cdc5b6 pattern=saddle:#3d3a37 eyes=#b98a2e snout=1.1 leg=1.08 tail=1.1",
        ear: [0.85, 0.2],
        ..PLAIN
    },
    Breed {
        names: &["fox"],
        kind: "dog",
        line: "length=1.1 color=#a5531f belly=#e9e0d3 pattern=plain eyes=#a8741f snout=1.15 leg=0.85 tail=1.45 bulk=0.88",
        ..PLAIN
    },
    Breed {
        names: &["bear", "grizzly"],
        kind: "dog",
        line: "length=2 color=#4a3222 belly=#4f3726 pattern=plain eyes=#1c120b snout=0.85 leg=0.8 tail=0.3 bulk=1.7 neck=0.9",
        ear: [0.5, 1.0],
        eye: 0.7,
        ..PLAIN
    },
    Breed {
        names: &["lion"],
        line: "length=2.8 color=#b98d54 belly=#dcc49b pattern=plain eyes=#a9782a mane=#5a3519 bulk=1.2 snout=1.35 leg=1.2 tail=0.9",
        ruff: true,
        ..BIG_CAT
    },
    Breed {
        names: &["lioness", "cougar", "puma"],
        line: "length=2.5 color=#b98d54 belly=#dcc49b pattern=plain eyes=#a9782a bulk=1.12 snout=1.3 leg=1.2 tail=0.9",
        ..BIG_CAT
    },
    Breed {
        names: &["tiger"],
        line: "length=2.9 color=#b9652a belly=#efe5d3 pattern=stripes:#17120f eyes=#b98f35 bulk=1.2 snout=1.35 leg=1.15 tail=0.9",
        ..BIG_CAT
    },
    Breed {
        names: &["leopard", "cheetah", "jaguar"],
        line: "length=2.1 color=#c39a5c belly=#e8dcc2 pattern=spots:#241a12 eyes=#a98f3c bulk=1.05 snout=1.2 leg=1.15 tail=1.05",
        ..BIG_CAT
    },
    Breed {
        names: &["panther"],
        line: "length=2.1 color=#1b1a1c belly=#242226 pattern=plain eyes=#b5a03a bulk=1.05 snout=1.2 leg=1.15 tail=1.05",
        ..BIG_CAT
    },
    Breed {
        names: &["zebra"],
        kind: "horse",
        line: "length=2.3 color=#e4dfd4 belly=#ece7dc pattern=stripes:#15130f mane=#15130f neck=0.92 leg=0.92",
        ..PLAIN
    },
    Breed {
        names: &["donkey"],
        kind: "horse",
        line: "length=1.9 color=#7d756c belly=#c9c1b4 pattern=plain mane=#2b2724 neck=0.88 leg=0.88 bulk=0.95",
        ..PLAIN
    },
    Breed {
        names: &["bull", "ox"],
        kind: "cow",
        line: "length=2.7 color=#3a2318 belly=#4a2f21 pattern=plain horns=1.4 bulk=1.2 neck=0.95",
        udder: false,
        ..PLAIN
    },
    Breed {
        names: &["crow", "raven"],
        kind: "bird",
        line: "length=0.5 color=#121318 belly=#17181e pattern=plain eyes=#1a1410 mane=#101116",
        beak: Some("#1b1b1d"),
        ..PLAIN
    },
];

/// The breed a word names.
pub fn breed_of(w: &str) -> Option<&'static Breed> {
    BREEDS.iter().find(|b| b.names.iter().any(|n| n.eq_ignore_ascii_case(w)))
}
