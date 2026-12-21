mod cmd;
mod ember;
mod fallback;
mod pick;
mod probe;
mod providers;
mod reply;
mod serve;
mod server;
mod state;
mod upstream;
mod wire;

#[cfg(test)]
mod flow_tests;

use wisply_core::{Call, Fail};

use super::{Daemon, Out};

pub fn start(d: &Daemon) {
    cmd::start(&d.home);
}

pub fn run(d: &Daemon, c: &Call) -> Result<Out, Fail> {
    cmd::run(&d.home, c).map(Out::Text)
}

pub use ember::{DEFAULT_TOOLS as EMBER_TOOLS, MODEL as EMBER_MODEL, loading_mark as ember_loading_mark};
pub use reply::strip_own_thinking;

/// The relay's free lane, where a `ember` request goes: the relay is started for it when it is not up yet.
pub fn ember_lane(home: &std::path::Path) -> Result<String, String> {
    let port = server::ensure(home)?;
    Ok(format!("http://127.0.0.1:{port}/free"))
}

pub fn status_line() -> Option<String> {
    state::enabled().then(|| {
        if state::limited() { "fallback: active (Claude limit)".to_string() } else { "fallback: on".to_string() }
    })
}
