//! Memory groups end to end: remember into groups, recall inside one, fall back to every note.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");

struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> Home {
        let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
        let path = base.join(format!("ltg-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        Home(path)
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(EXE)
            .args(args)
            .env("WISPLY_HOME", &self.0)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CODE_SESSION_ID", "it-groups")
            .env_remove("MSYSTEM")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    }

    fn say(&self, args: &[&str]) -> String {
        self.run(args).1
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.run(&["stop"]);
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn three_notes(home: &Home) {
    let first = home.say(&["remember", "Wemmbu is the strongest fighter.", "--group", "unstable", "--global"]);
    assert_eq!(first, "remembered #1 in unstable (wisply forget 1 undoes it)");
    let second = home.say(&["remember", "group:unstable,lore", "Leo died, Spoke killed him.", "--global"]);
    assert_eq!(second, "remembered #2 in unstable, lore (wisply forget 2 undoes it)");
    let third = home.say(&["remember", "The strongest coffee is espresso.", "--global"]);
    assert_eq!(third, "remembered #3 (wisply forget 3 undoes it)");
}

#[test]
fn recall_inside_a_group_takes_the_closest_name_and_falls_back_to_every_note() {
    let home = Home::new("recall");
    three_notes(&home);
    let everywhere = home.say(&["recall", "strongest", "--global"]);
    assert!(everywhere.contains(" fact {unstable}: Wemmbu") && everywhere.contains("#3 "), "{everywhere}");
    let inside = home.say(&["recall", "group:unstable", "strongest"]);
    assert!(inside.starts_with("#1 ") && !inside.contains("#3 ") && !inside.contains('{'), "{inside}");
    assert_eq!(home.say(&["recall", "strongest", "--group", "unstable"]), inside);
    let typo = home.say(&["recall", "group:unstabel", "strongest"]);
    assert!(typo.starts_with("#1 ") && typo.contains("; group unstabel -> unstable"), "{typo}");
    let wide = home.say(&["recall", "group:lore", "coffee"]);
    assert!(wide.contains("#3 ") && wide.contains("nothing in group lore, searched everywhere"), "{wide}");
    let unknown = home.say(&["recall", "group:garden", "zebra"]);
    let want = "nothing remembered about \"zebra\" (no group \"garden\", searched everywhere";
    assert!(unknown.starts_with(want), "{unknown}");
    let listed = home.say(&["recall", "group:unstable"]);
    assert!(listed.starts_with("group unstable: 2 notes\n#2 ") && listed.contains("\n#1 "), "{listed}");
    assert!(home.say(&["recall", "2"]).ends_with("\ngroups: lore, unstable"));
}

#[test]
fn the_group_command_lists_sorts_in_and_takes_out() {
    let home = Home::new("command");
    three_notes(&home);
    let all = home.say(&["group"]);
    assert!(all.starts_with("2 groups (") && all.ends_with("\n  unstable 2\n  lore 1"), "{all}");
    let sorted = home.say(&["group", "unstable", "--match", "coffee espresso"]);
    assert_eq!(sorted, "added 1 note to group unstable, it has 3 now\nmatched 1: #3 The strongest coffee is espresso.");
    assert_eq!(home.say(&["group", "unstable", "--drop", "3"]), "took 1 note out of group unstable");
    let new = home.say(&["group", "lor", "1"]);
    assert_eq!(new, "added 1 note to group lor, it has 1 now (new group; did you mean lore?)");
    assert!(home.say(&["group", "nothing-here"]).starts_with("no group \"nothing-here\"\n3 groups"));
    assert!(home.say(&["group", "lore"]).starts_with("group lore: 1 note\n#2 "));
    assert_eq!(home.run(&["group", "###"]).0, 1);
    let none = home.say(&["group", "unstable", "--match", "zebra"]);
    assert_eq!(none, "no note has every word of \"zebra\", nothing sorted into unstable");
    let tip = home.say(&["remember", "Tip: recall group:<name> \"words\" or group:unstable searches one", "--global"]);
    assert_eq!(tip, "remembered #4 (wisply forget 4 undoes it)", "group: inside a fact is text");
    let kept = home.say(&["recall", "4"]);
    for word in ["note", "remember"] {
        let shown = home.say(&[word, "4"]);
        assert_eq!(shown, format!("{kept}\n! a bare number is a note to show, not one to keep: ran recall 4"));
    }
    assert!(kept.contains("recall group:<name> \"words\" or group:unstable searches one"), "{kept}");
}
