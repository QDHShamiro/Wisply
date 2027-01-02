//! `wisply forge <args...>`: hands everything 1:1 to the sibling `wisply-forge` program (the 3D engine).
//! Stdin, stdout, stderr and the exit code pass through. The program is found like the other siblings
//! (`wisply-ui`, `wisply-browser`): next to the running wisply, then in the Wisply home `bin` folder.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::setup::place::exe_name;

pub const NAME: &str = "wisply-forge";
const OVERRIDE: &str = "WISPLY_FORGE_EXE";
const MISSING: &str = "err: wisply-forge is not installed -> try: wisply setup (it needs wisply-forge next to wisply)";

/// First hit wins: an explicit file, then each folder in order.
fn find(name: &str, explicit: Option<OsString>, dirs: &[PathBuf]) -> Option<PathBuf> {
    let explicit = explicit.map(PathBuf::from).filter(|p| p.is_file());
    explicit.or_else(|| dirs.iter().map(|d| d.join(exe_name(name))).find(|p| p.is_file()))
}

pub fn locate() -> Option<PathBuf> {
    sibling(NAME, OVERRIDE)
}

/// A program that ships with wisply, or the file the variable `over` names.
pub fn sibling(name: &str, over: &str) -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.push(dir);
    }
    dirs.push(wisply_proto::home().join("bin"));
    find(name, env::var_os(over), &dirs)
}

pub fn missing() -> &'static str {
    MISSING
}

pub fn run(args: &[String]) -> ExitCode {
    let Some(exe) = locate() else {
        println!("{MISSING}");
        return ExitCode::from(127);
    };
    forward(&exe, args)
}

/// Runs `exe args...` with the standard streams of this process and returns its exit code.
pub fn forward(exe: &Path, args: &[String]) -> ExitCode {
    match Command::new(exe).args(args).status() {
        Ok(status) => ExitCode::from(status.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)),
        Err(e) => {
            println!("err: cannot start {} ({e}) -> try: wisply setup", exe.display());
            ExitCode::from(127)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
