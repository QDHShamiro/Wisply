//! Wisply Motion GPU renderer: decodes clips, runs effect and transition
//! plugins, composites layers and feeds the encoder. Headless, so the same
//! code serves the desktop preview, the CLI and AI agents.

pub mod beat;
mod blur;
mod draft;
mod edt;
pub mod export;
pub mod gpu;
pub mod lru;
pub mod media;
pub mod pipes;
pub mod render;
pub mod shaders;
pub mod shake;
pub mod shape;
pub mod shutter;
pub mod space;
pub mod text;

pub use export::{Cancelled, ExportOptions, ExportReport, Exporter, Progress, export};
pub use motion_media::write_png;
pub use render::{Hit, RenderOptions, Renderer};
