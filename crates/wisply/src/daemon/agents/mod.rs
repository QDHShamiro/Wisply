mod account;
mod ais;
mod api;
mod asks;
mod auth;
pub(in crate::daemon) mod board;
mod book;
mod chat;
mod cmd;
mod crew;
mod direct;
pub(in crate::daemon) mod events;
mod extra;
mod far;
mod files;
mod helpers;
mod jobs;
mod keep;
mod limit;
mod line;
pub(in crate::daemon) mod live;
mod menu;
mod model;
mod net;
mod permit;
mod plain;
mod plan;
pub(crate) mod price;
mod prompt;
#[cfg(windows)]
mod pty;
mod push;
mod qr;
mod quiet;
mod relay;
mod remote;
mod rotate;
#[cfg(windows)]
mod screen;
pub(crate) mod seat;
mod secret;
mod server;
#[cfg_attr(not(windows), allow(dead_code))]
mod setup;
mod source;
mod speech;
pub(in crate::daemon) mod switch;
mod tasks;
#[cfg(windows)]
mod term;
mod transcript;
pub(super) mod usage;
mod watch;
mod web;
mod work;

#[cfg(windows)]
pub use remote::{Input, Shot};

use std::path::{Path, PathBuf};

use wisply_core::{Call, Fail};

use super::{Daemon, Out};

pub use direct::works;
pub use net::tailscale_here;
pub use permit::run as permit;
pub use plan::parse_date as day_of;
pub use secret::scrub;
pub use usage::keep_plan;
pub use watch::muted;

pub fn note_ask(home: &Path, question: &str) {
    events::emit(home, "ask", None, "Approval needed", question, false);
}

pub fn start(home: PathBuf) {
    // First of all: later it could end what a new message has just started.
    direct::sweep();
    server::start(&home);
    watch::start(home);
}

pub fn run(d: &Daemon, sid: &str, c: &Call) -> Result<Out, Fail> {
    match c.name.as_str() {
        "agents" => cmd::agents(&d.home, c).map(Out::Text),
        "mobile" => cmd::mobile(&d.home, c).map(Out::Text),
        "remote" => cmd::remote(&d.home, sid, c).map(Out::Text),
        _ => cmd::notify(&d.home, c).map(Out::Text),
    }
}

pub fn alert(home: &Path, title: &str, body: &str) {
    let toast = super::config::on(&super::config::load(home), "agents_notify") && super::game::running().is_empty();
    events::emit(home, "bug", None, title, body, toast);
}

pub fn remind(home: &Path, title: &str, body: &str) {
    events::emit(home, "remind", None, title, body, true);
}

pub fn status_line(d: &Daemon) -> Option<String> {
    watch::status_line(&d.home)
}
