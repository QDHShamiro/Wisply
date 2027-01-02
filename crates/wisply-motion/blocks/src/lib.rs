//! Minecraft scenes for Wisply Motion: a few lines give a world, figures
//! that walk, fight and talk, a camera and the sounds to it. Blocks,
//! textures and sounds come from the Minecraft installed on this PC.

mod act;
mod figure;
mod fx;
mod gi;
mod jar;
mod math;
mod model;
mod nbt;
mod shot;
mod skin;
mod stage;
mod view;
mod voice;
mod world;

pub use jar::{Jar, sound};
pub use skin::mobs;
pub use stage::{Noise, Stage, VOICE};
pub use view::View;
pub use world::WORLDS;
