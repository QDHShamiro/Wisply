//! A second Wisply with its own `WISPLY_HOME` (one project, a test) ends when nobody used it for a while. It watches the
//! PC, the chats and the files just like the first one, so a forgotten one costs as much. The next command starts it again.

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::{Daemon, agents, config, go, local, local_now};

const REST_S: u64 = 2 * 3_600;
const LOOK: Duration = Duration::from_secs(300);

/// If something is on here that goes on without a command: the phone, a calendar, a reminder, a model another program uses.
fn stays(home: &Path) -> bool {
    let cfg = config::load(home);
    let on = |key: &str| config::on(&cfg, key);
    let filled = |key: &str| !config::text(&cfg, key).trim().is_empty();
    on("phone_api")
        || on("fallback")
        || (on("agents") && config::is_set(home, "agents"))
        || config::text(&cfg, "push") != "off"
        || filled("calendar_feeds")
        || filled("servers_file")
        || go::planned(home)
        || !local::state::load(home).running().is_empty()
}

pub fn start(d: &Arc<Daemon>) {
    if wisply_proto::is_default_home(&d.home) {
        return;
    }
    let d = Arc::clone(d);
    let watch = move || {
        loop {
            thread::sleep(LOOK);
            if d.free_for(REST_S) && d.hosts.alive().is_empty() && !agents::works() && !stays(&d.home) {
                eprintln!("{} not used for two hours, ends until the next command", local_now());
                d.release();
                super::leave();
            }
        }
    };
    let _ = thread::Builder::new().name("aside".into()).spawn(watch);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_goes_on_without_a_command_keeps_a_second_wisply_running() {
        let home = std::env::temp_dir().join(format!("wisply-aside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        assert!(!stays(&home), "a fresh home has nothing to wait for");
        let with = |cfg: serde_json::Value| {
            std::fs::write(home.join("config.json"), cfg.to_string()).unwrap();
            stays(&home)
        };
        assert!(with(json!({"phone_api": true})));
        assert!(with(json!({"push": "ntfy"})));
        assert!(with(json!({"agents": true})), "somebody turned it on here");
        assert!(with(json!({"calendar_feeds": "https://example.org/a.ics"})));
        assert!(!with(json!({"agents": false, "phone_api": false})));
        go::plan_for_test(&home);
        assert!(stays(&home), "a reminder is still to come");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
