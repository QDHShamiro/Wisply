//! Wisply Motion's command layer: every edit tool, shared by the CLI, the MCP
//! server and the desktop app, so people and AI agents edit the same way.

pub mod ai;
pub mod animate;
pub mod camera;
pub mod check;
pub mod cutout;
pub mod duck;
pub mod edit;
pub mod enhance;
pub mod guide;
pub mod html;
pub mod imagine;
pub mod import;
pub mod library;
pub mod link;
pub mod markers;
pub mod mcp;
pub mod media;
pub mod meta;
pub mod motion_blur;
pub mod pro;
pub mod ramp;
pub mod recent;
pub mod render;
pub mod script;
pub mod setup;
mod setup_whisper;
pub mod shape;
pub mod sound;
pub mod sticker;
pub mod store;
pub mod studio;
pub mod text_look;
pub mod tools;
pub mod track;
pub mod vision;
pub mod voice;
