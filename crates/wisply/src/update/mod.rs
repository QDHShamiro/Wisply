mod apply;
mod auto;
mod plugins;
pub use plugins::{
    add as add_plugin, codex_dir, codex_markets, drop_added as drop_plugin, files as plugin_files,
    missing as plugin_missing, path_git,
};
mod release;
mod restart;
mod state;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::json;

pub use auto::{Gate, start};
pub use release::REPO;
pub(crate) use release::unpack;
pub use restart::{offer_line, waiting};
pub use state::{board, brief, notice, status_line};

const USAGE: &str =
    "wisply update [--check | --plugins | --rollback | --restart <session>]   (config update auto|notify|off)";

fn say(text: impl AsRef<str>) -> ExitCode {
    println!("{}", text.as_ref());
    ExitCode::SUCCESS
}

fn err(text: impl AsRef<str>) -> ExitCode {
    println!("err: {}", text.as_ref());
    ExitCode::from(1)
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let flag = args.first().map(String::as_str).unwrap_or("");
    match flag {
        "--apply" => apply::helper(home, &args[1..]),
        "--restart" => restart::run(home, &args[1..]),
        "--relaunch" => restart::relaunch(&args[1..]),
        "--rollback" => match apply::rollback(home) {
            Ok(done) => say(done),
            Err(why) => err(why),
        },
        "--plugins" => match plugins::catch_up(home, true) {
            said if said.is_empty() => say("no Claude or Codex plugin of wisply is installed"),
            said => say(said.join("\n")),
        },
        "--check" | "" => now(home, flag.is_empty()),
        other => err(format!("unknown update option '{other}' -> try: {USAGE}")),
    }
}

/// The newest release, unpacked, for a setup that began as one downloaded program.
pub fn fetch(home: &Path) -> Result<PathBuf, String> {
    let found = release::latest()?;
    if release::newer(&found.version, state::VERSION) {
        return Err(format!("the newest release is {}, older than this program", found.version));
    }
    release::stage(home, &found)
}

fn now(home: &Path, install: bool) -> ExitCode {
    let found = match release::latest() {
        Ok(found) => found,
        Err(why) => return err(why),
    };
    state::set(home, "checked", json!(state::now()));
    state::set(home, "latest", json!(found.version));
    let have = state::VERSION;
    let mode = state::mode(home);
    if !release::newer(have, &found.version) {
        return say(format!("wisply {have} is current (updates: {mode})"));
    }
    if !install {
        return say(format!(
            "wisply {} is available, you run {have}: wisply update installs it (updates: {mode})",
            found.version
        ));
    }
    let root = match release::stage(home, &found) {
        Ok(root) => root,
        Err(why) => return err(format!("{why} -> try: wisply update again")),
    };
    match apply::launch(home, &root, have, &found.version) {
        Ok(()) => say(format!(
            "wisply {} downloaded and checked (SHA-256), installing in the background; the daemon restarts, `wisply update --rollback` undoes it",
            found.version
        )),
        Err(why) => err(why),
    }
}
