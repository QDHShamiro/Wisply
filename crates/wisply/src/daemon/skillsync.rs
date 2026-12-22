//! Every 10 minutes: the skills Wisply keeps and the ones used often get their newest copy in every AI.
//! The files are only read when a folder listing shows that one of them changed.

use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use super::{config, game, lean};
use crate::skill::sync;

const EVERY: Duration = Duration::from_secs(sync::EVERY_MIN * 60);
const FIRST: Duration = Duration::from_secs(120);
const NAP: Duration = Duration::from_secs(30);
/// Counting how often a skill was used reads every session of the last month, so it is not done every time.
const COUNT_AGAIN: Duration = Duration::from_secs(6 * 3600);
pub const SWITCH: &str = "skill_sync";

pub fn start(home: PathBuf) {
    let _ = thread::Builder::new().name("skills".into()).spawn(move || {
        let born = Instant::now();
        let mut last: Option<Instant> = None;
        let mut uses: Option<(Instant, BTreeMap<String, u64>)> = None;
        let mut same: Option<u64> = None;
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
                if uses.as_ref().is_none_or(|(at, _)| at.elapsed() >= COUNT_AGAIN) {
                    uses = Some((Instant::now(), lean::skill_uses(&home, sync::DAYS)));
                    same = None;
                }
                let (user, none) = (wisply_proto::user_dir(), BTreeMap::new());
                let often = uses.as_ref().map_or(&none, |(_, often)| often);
                let now = sync::mark(&home, &user, often);
                if same == Some(now) {
                    sync::still_the_same(&home);
                    return;
                }
                let done = sync::sync(&home, &user, often, false);
                same = done.changed.is_empty().then_some(now);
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
