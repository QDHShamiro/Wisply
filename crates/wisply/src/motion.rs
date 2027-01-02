//! `wisply motion <args...>`: hands everything 1:1 to the sibling `wisply-motion` program (the video engine).

use std::process::ExitCode;

use crate::forge;

pub const NAME: &str = "wisply-motion";
const OVERRIDE: &str = "WISPLY_MOTION_EXE";
const MISSING: &str =
    "err: wisply-motion is not installed -> try: wisply setup (it needs wisply-motion next to wisply)";

pub fn run(args: &[String]) -> ExitCode {
    let Some(exe) = forge::sibling(NAME, OVERRIDE) else {
        println!("{MISSING}");
        return ExitCode::from(127);
    };
    forge::forward(&exe, args)
}
