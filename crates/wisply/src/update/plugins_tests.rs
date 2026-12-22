use super::*;

fn dir(tag: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("wisply-plugins-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join(".claude-plugin")).unwrap();
    dir
}

fn market(dir: &Path, source: Value) {
    let body = json!({"name": "m", "plugins": [{"name": "other", "source": "./x"}, {"name": NAME, "source": source}]});
    fs::write(dir.join(".claude-plugin").join("marketplace.json"), body.to_string()).unwrap();
}

#[test]
fn installed_reads_the_user_install_of_wisply_from_every_marketplace() {
    let plugins = json!({"version": 2, "plugins": {
        "wisply@wisply": [{"scope": "project", "version": "1.0.0"}, {"scope": "user", "version": "3.0.0"}],
        "wisply@mine": [{"scope": "project", "version": "2.0.0"}],
        "other@wisply": [{"scope": "user", "version": "9.9.9"}],
        "wisply@dev": [{"scope": "user"}]
    }});
    let mut found = installed(&plugins);
    found.sort_by(|a, b| a.market.cmp(&b.market));
    assert_eq!(
        found,
        vec![
            Install { market: "dev".into(), version: String::new() },
            Install { market: "wisply".into(), version: "3.0.0".into() },
        ]
    );
    assert!(installed(&json!({})).is_empty() && installed(&Value::Null).is_empty());
}

#[test]
fn offered_reads_the_tag_of_a_pinned_source_or_the_manifest_of_a_folder() {
    let pinned = dir("pinned");
    market(&pinned, json!({"source": "github", "repo": "QDHShamiro/Wisply", "ref": "v3.6.1"}));
    assert_eq!(offered(&pinned).as_deref(), Some("3.6.1"));
    market(&pinned, json!({"source": "url", "url": "https://github.com/QDHShamiro/Wisply.git", "ref": "v3.7.0"}));
    assert_eq!(offered(&pinned).as_deref(), Some("3.7.0"));
    market(&pinned, json!({"source": "github", "repo": "QDHShamiro/Wisply"}));
    assert_eq!(offered(&pinned), None);
    let folder = dir("folder");
    market(&folder, json!("./"));
    assert_eq!(offered(&folder), None);
    fs::write(folder.join(".claude-plugin").join("plugin.json"), r#"{"name":"wisply","version":"3.0.0"}"#).unwrap();
    assert_eq!(offered(&folder).as_deref(), Some("3.0.0"));
    assert_eq!(offered(&folder.join("missing")), None);
    for d in [pinned, folder] {
        fs::remove_dir_all(d).unwrap();
    }
}

#[test]
fn decide_updates_only_to_exactly_this_version() {
    assert_eq!(decide(VERSION, Some("0.0.1"), "m", None), Step::Current);
    assert_eq!(decide("999.0.0", None, "m", None), Step::Current);
    assert_eq!(decide("0.0.1", Some(VERSION), "m", None), Step::Update);
    assert_eq!(decide("", Some(&format!("v{VERSION}")), "m", None), Step::Update);
    let Step::Skip(why) = decide("0.0.1", Some("0.0.2"), "wisply", Some("E:\\Wisply")) else { panic!("no skip") };
    assert!(why.starts_with("its marketplace wisply is the folder E:\\Wisply and offers only 0.0.2; "), "{why}");
    assert!(
        why.ends_with("claude plugin marketplace add QDHShamiro/Wisply, claude plugin install wisply@wisply"),
        "{why}"
    );
    let Step::Skip(why) = decide("0.0.1", None, "wisply", None) else { panic!("no skip") };
    assert_eq!(why, "its marketplace wisply offers no fixed version");
}

#[test]
fn codex_markets_are_enabled_wisply_plugins_from_git_marketplaces() {
    let config = r#"
model = "x"
[plugins."wisply@git"]
enabled = true
[plugins."wisply@off"]
enabled = false
[plugins."wisply@local"]
enabled = true
[plugins."wisply@gone"]
[plugins."other@git"]
enabled = true
[marketplaces.git]
source_type = "git"
source = "https://example.invalid/w.git"
[marketplaces.off]
source_type = "git"
[marketplaces.local]
source_type = "local"
"#;
    assert_eq!(codex_markets(config), vec!["git".to_string()]);
    assert!(codex_markets("not = [toml").is_empty() && codex_markets("").is_empty());
}

#[test]
fn three_failed_tries_stop_the_automatic_runs_for_this_version() {
    let home = dir("tries");
    for _ in 0..TRIES - 1 {
        failed(&home, "claude", "3.0.0", "boom");
        assert!(!tried_out(&home, "claude"));
    }
    failed(&home, "claude", "3.0.0", "boom");
    assert!(tried_out(&home, "claude") && !tried_out(&home, "codex"));
    let mut s = state::load(&home);
    s["plugins"]["claude"]["to"] = json!("0.0.1");
    state::save(&home, &s);
    assert!(!tried_out(&home, "claude"));
    record(&home, "claude", json!({"ok": true}));
    assert_eq!(state::load(&home)["plugins"]["claude"], json!({"to": VERSION, "ok": true}));
    fs::remove_dir_all(home).unwrap();
}

#[test]
fn the_marketplace_pins_the_plugin_to_a_release() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let market = read_json(&repo.join(".claude-plugin").join("marketplace.json"));
    let source = market["plugins"].as_array().and_then(|p| p.iter().find(|p| p["name"] == json!(NAME))).unwrap();
    assert_eq!(source["source"]["source"], json!("url"), "https needs no SSH key, a github source does on update");
    assert_eq!(source["source"]["url"], json!("https://github.com/QDHShamiro/Wisply.git"));
    let tag = source["source"]["ref"].as_str().unwrap();
    assert!(
        tag.starts_with('v') && parse(tag).is_some() && !newer(VERSION, tag),
        "{tag} is not out yet: the marketplace offers a version after its release (scripts/release.sh --offer)"
    );
    assert_eq!(offered(&repo).as_deref(), Some(&tag[1..]));
    let manifest = read_json(&repo.join(".claude-plugin").join("plugin.json"));
    assert_eq!(manifest["version"], json!(VERSION));
}

/// A stand-in for the claude command: it writes its arguments to `said` and fails when they contain `bad`.
fn claude_that_says(dir: &Path, bad: &str) -> (PathBuf, PathBuf) {
    let said = dir.join("said.txt");
    let _ = fs::remove_file(&said);
    let exe = dir.join(if cfg!(windows) { "claude.cmd" } else { "claude" });
    let script = if cfg!(windows) {
        format!(
            "@echo off\r\necho %*>>\"{}\"\r\necho %* | findstr /c:\"{bad}\" >nul && exit /b 1\r\nexit /b 0\r\n",
            said.display()
        )
    } else {
        format!("#!/bin/sh\necho \"$@\" >> '{}'\ncase \"$*\" in *'{bad}'*) exit 1;; esac\n", said.display())
    };
    fs::write(&exe, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    }
    (exe, said)
}

#[test]
fn setup_adds_the_claude_plugin_over_https_and_uninstall_takes_it_out() {
    let dir = dir("add");
    let lines =
        |said: &Path| fs::read_to_string(said).unwrap().lines().map(|l| l.trim().to_string()).collect::<Vec<_>>();
    let (exe, said) = claude_that_says(&dir, "no such word");
    assert_eq!(add_with(&exe, &json!({})), Ok("wisply@wisply".into()));
    assert_eq!(
        lines(&said),
        [
            "plugin marketplace add https://github.com/QDHShamiro/Wisply.git",
            "plugin install wisply@wisply --scope user"
        ]
    );
    let (exe, said) = claude_that_says(&dir, "no such word");
    assert_eq!(add_with(&exe, &json!({"wisply": {"source": {}}})), Ok("wisply@wisply".into()));
    assert_eq!(lines(&said)[0], "plugin marketplace update wisply");
    let (exe, said) = claude_that_says(&dir, "marketplace add");
    assert!(add_with(&exe, &json!({})).is_err());
    assert_eq!(lines(&said).len(), 1, "no install from a marketplace that is not there");
    let (exe, said) = claude_that_says(&dir, "no such word");
    assert_eq!(drop_with(&exe), "removed the Claude Code plugin wisply@wisply");
    assert_eq!(lines(&said), ["plugin uninstall wisply@wisply --scope user", "plugin marketplace remove wisply"]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_wisply_plugin_in_any_scope_or_marketplace_counts_as_there() {
    assert_eq!(keys(&json!({"plugins": {"wisply@dev": [{"scope": "project"}], "wisplyx@m": []}})), ["wisply@dev"]);
    assert!(keys(&json!({"plugins": {"other@wisply": []}})).is_empty() && keys(&Value::Null).is_empty());
}

#[test]
fn short_keeps_the_line_that_names_the_cause() {
    let clone = "Checking for updates…\n✘ Failed to update plugin \"wisply@m\": Failed to clone repository: Cloning into 'C:\\x'...\n\
                 git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.\n\n\
                 and the repository exists.\n";
    assert_eq!(short(clone), "git@github.com: Permission denied (publickey).");
    assert_eq!(short("✘ Failed: Command 'git' not found\n"), "Failed: Command 'git' not found");
    assert_eq!(short("one\ntwo\n\n"), "two");
    assert_eq!(short(""), "no output");
}

#[test]
fn the_newest_github_desktop_git_comes_first() {
    let desktop = dir("desktop");
    for app in ["app-3.6.9", "app-3.7.0", "packages"] {
        fs::create_dir_all(desktop.join(app)).unwrap();
    }
    let spots = desktop_gits(&desktop);
    assert_eq!(spots.len(), 2, "{spots:?}");
    assert!(spots[0].starts_with(desktop.join("app-3.7.0")) && spots[0].ends_with("git/cmd"), "{spots:?}");
    assert!(desktop_gits(&desktop.join("none")).is_empty());
    let _ = fs::remove_dir_all(&desktop);
}
