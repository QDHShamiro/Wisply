//! Every 10 minutes: the skills Wisply keeps and the ones used often get their newest copy in every AI.

use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use super::{config, game, lean};
use crate::skill::sync;

const EVERY: Duration = Duration::from_secs(sync::EVERY_MIN * 60);
const FIRST: Duration = Duration::from_secs(120);
const NAP: Duration = Duration::from_secs(30);
pub const SWITCH: &str = "skill_sync";

pub fn start(home: PathBuf) {
    let _ = thread::Builder::new().name("skills".into()).spawn(move || {
        let born = Instant::now();
        let mut last: Option<Instant> = None;
        loop {
            thread::sleep(NAP);
            if born.elapsed() < FIRST || last.is_some_and(|t| t.elapsed() < EVERY) {
                continue;
            }
            if !config::on(&config::load(&home), SWITCH) || !game::running().is_empty() {
                continue;
            }
            last = Some(Instant::now());
            let run = || {
                let done = sync::sync(&home, &wisply_proto::user_dir(), &lean::skill_uses(&home, sync::DAYS), false);
                if !done.changed.is_empty() {
                    eprintln!("wisply skills: {}", done.changed.join("; "));
                }
            };
            if panic::catch_unwind(AssertUnwindSafe(run)).is_err() {
                eprintln!("wisply skills: a sync failed, see the panic above");
            }
        }
    });
}
