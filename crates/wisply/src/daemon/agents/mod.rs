mod api;
mod auth;
pub(in crate::daemon) mod board;
mod cmd;
pub(in crate::daemon) mod events;
mod extra;
mod files;
mod jobs;
mod limit;
mod model;
mod net;
mod permit;
mod plan;
pub(crate) mod price;
mod push;
mod qr;
mod quiet;
mod relay;
mod remote;
mod rotate;
mod secret;
mod server;
mod source;
mod speech;
mod tasks;
mod transcript;
mod watch;
mod web;

#[cfg(windows)]
pub use remote::{Input, Shot};

use std::path::{Path, PathBuf};

use wisply_core::{Call, Fail};

use super::ctx::Ctx;
use super::{Daemon, Out};

pub use permit::run as permit;
pub use secret::scrub;

pub fn note_ask(home: &Path, question: &str) {
    events::emit(home, "ask", None, "Approval needed", question, false);
}

pub fn start(home: PathBuf) {
    server::start(&home);
    watch::start(home);
}

pub fn run(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<Out, Fail> {
    match c.name.as_str() {
        "agents" => cmd::agents(&d.home, c, ctx.secret.as_deref()).map(Out::Text),
        "mobile" => cmd::mobile(&d.home, c).map(Out::Text),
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
