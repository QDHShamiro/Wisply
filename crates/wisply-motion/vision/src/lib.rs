//! Wisply Motion vision: finds faces on this PC, with no cloud and no Python.
//! Models are optional downloads (`wisply motion setup face`), checked against a
//! pinned SHA-256 before use.

pub mod cutout;
pub mod face;
pub mod follow;
pub mod models;
pub mod runtime;
