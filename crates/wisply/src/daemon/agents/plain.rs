//! Whether plain `claude` comes by Wisply (`src/plain.rs`): once there is something to do beside it, that is a second
//! Claude account or a paired phone.

use std::path::Path;

use serde_json::{Map, Value};

use super::ais;
use super::auth;
use crate::daemon::config;
use crate::setup::plain;

const KEY: &str = "agents_claude";
const CLAUDE: &str = "claude";

/// `there`: it comes by already. An account whose login cannot be read for a moment does not take it away again.
fn wanted(cfg: &Map<String, Value>, home: &Path, there: bool) -> bool {
    if !config::on(cfg, "agents") || !config::on(cfg, KEY) {
        return false;
    }
    let more = |a: &ais::Ai| a.of == CLAUDE && !a.account().is_empty() && a.id != ais::CREDITS;
    auth::paired(home)
        || ais::all().iter().filter(|a| more(a)).any(|a| there || ais::state(a, false)["state"] == "ready")
}

/// Sets it up or takes it away. Costs a few small files to read, and the rest only when something changes.
pub fn keep(home: &Path, cfg: &Map<String, Value>) {
    let there = plain::there(home);
    let done = if wanted(cfg, home, there) { plain::set_up(home) } else { plain::take_away(home) };
    if let Err(e) = done {
        eprintln!("wisply agents: plain claude: {e}");
    }
}
