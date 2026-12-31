//! Wisply Forge: a short `.forge` text file in, a finished game-ready 3D model out.
#![allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::chunks_exact_to_as_chunks,
    clippy::should_implement_trait,
    clippy::type_complexity
)]

pub mod aim;
pub mod anim;
pub mod bake;
pub mod cine;
pub mod clash;
pub mod coarse;
pub mod collider;
pub mod creature;
pub mod csg;
pub mod cut2;
pub mod decal;
pub mod diag;
pub mod env;
pub mod exact;
pub mod export;
pub mod expr;
pub mod extras;
pub mod fade;
pub mod far;
pub mod faults;
pub mod film;
pub mod fit;
pub mod gear;
pub mod grammar;
pub mod guide;
pub mod human;
pub mod import;
pub mod instance;
pub mod joints;
pub mod lang;
pub mod library;
pub mod load;
pub mod material;
pub mod math;
pub mod mesh;
pub mod motion;
pub mod moves;
pub mod outline;
pub mod patch;
pub mod photo;
pub mod pipeline;
pub mod prove;
pub mod region;
pub mod render;
pub mod scene;
pub mod sdf;
pub mod stdlib;
pub mod store;
pub mod style;
pub mod subd;
pub mod sweep;
pub mod tex;
pub mod text;

pub use pipeline::{BuildOpts, BuildResult, build, check, info};

use std::path::Path;

/// Read a file from disk (used for `use "lib.forge"`).
pub fn disk_loader(p: &Path) -> std::io::Result<String> {
    std::fs::read_to_string(p)
}

/// Every output file goes through here: a folder on the way that does not exist is made first.
pub(crate) fn write_file(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)
}

/// The one line about an output file that could not be written: the file and the reason, no source position.
pub(crate) fn cannot_write(path: &std::path::Path, why: &dyn std::fmt::Display) -> String {
    let hint = "check the folder and the ending (glb fbx obj stl 3mf step html png)";
    format!("{}: error: cannot write: {why} | hint: {hint}", path.display())
}
