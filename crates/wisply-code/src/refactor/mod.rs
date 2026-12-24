//! Changes code by the names in it: gives something a new name everywhere, replaces, adds or deletes a whole
//! function or type. The syntax tree says what a place is; what it cannot say is shown and not changed.

mod book;
mod judge;
mod parts;
mod rename;
mod scan;
mod step;

use std::path::Path;

pub use parts::{delete, insert, replace};
pub use rename::{Rename, rename};
pub use step::undo;

/// Why nothing was changed, and what to do instead.
#[derive(Debug, Clone, PartialEq)]
pub struct No {
    pub what: String,
    pub hint: String,
}

impl No {
    fn new(what: impl Into<String>, hint: impl Into<String>) -> No {
        No { what: what.into(), hint: hint.into() }
    }
}

/// What every change is told: where, which name, and how sure the caller is.
#[derive(Debug, Clone, Copy)]
pub struct Ask<'a> {
    pub home: &'a Path,
    pub root: &'a Path,
    /// `name`, `Type.name` or `function.variable`.
    pub name: &'a str,
    /// A file, or `file:line`, when several definitions have the name.
    pub file: Option<&'a str>,
    pub yes: bool,
}

#[cfg(test)]
mod tests;
