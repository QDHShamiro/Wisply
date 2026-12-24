//! `wisply-forge patch`: only the changed blocks are sent, the file keeps the rest.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const TABLE: &str = "# side table\nmodel table\nlet h = 0.5\n\npart top mat=oak\n  box 0.5 0.03 0.5 at 0 h-0.015 0 round 0.004\n\npart legs mat=oak\n  cyl 0.018 h-0.03 at 0.2 (h-0.03)/2 0.2 mirror xz\n";

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("forge-patch-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn patch(dir: &Path, change: &str, more: &[&str]) -> (String, i32) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_wisply-forge"))
        .args(["patch", "t.forge"])
        .args(more)
        .current_dir(dir)
        .env("FORGE_HOME", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(change.as_bytes()).unwrap();
    let out = c.wait_with_output().unwrap();
    (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code().unwrap())
}

#[test]
fn a_change_gives_the_same_model_as_the_whole_file() {
    let d = folder("same");
    std::fs::write(d.join("t.forge"), TABLE).unwrap();
    let change = "let h = 0.6\npart top mat=marble\n  cyl 0.27 0.03 at 0 h-0.015 0 round 0.004\n";
    let (said, code) = patch(&d, change, &["-o", "a.glb"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.starts_with("2 changed\nok table "), "{said}");
    let text = std::fs::read_to_string(d.join("t.forge")).unwrap();
    assert!(
        text.starts_with("# side table\nmodel table\nlet h = 0.6\n\npart top mat=marble\n")
            && text.contains("part legs")
    );
    assert!(!d.join("t.forge.new").exists());
    let whole = wisply_forge::build(
        "t.forge",
        &text,
        &wisply_forge::BuildOpts { outs: vec![d.join("b.glb")], ..Default::default() },
    );
    assert!(whole.ok, "{:?}", whole.diags);
    assert_eq!(std::fs::read(d.join("a.glb")).unwrap(), std::fs::read(d.join("b.glb")).unwrap());
    // the answer for an AI stays short
    assert!(said.len() < 120, "{} characters: {said}", said.len());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_wrong_change_leaves_the_file_alone() {
    let d = folder("bad");
    std::fs::write(d.join("t.forge"), TABLE).unwrap();
    for (change, want) in
        [("drop chair\n", "no part, def or let"), ("box 1 1 1\n", "whole blocks"), ("", "nothing to change")]
    {
        let (said, code) = patch(&d, change, &[]);
        assert!(code == 1 && said.starts_with("t.forge:1:1: error: ") && said.contains(want), "{said}");
        assert_eq!(std::fs::read_to_string(d.join("t.forge")).unwrap(), TABLE);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn json_stays_json() {
    let d = folder("json");
    std::fs::write(d.join("t.forge"), TABLE).unwrap();
    let (said, code) = patch(&d, "let h = 0.55\n", &["--json"]);
    assert!(code == 0 && said.trim_start().starts_with('{') && said.trim_end().ends_with('}'), "{said}");
    let _ = std::fs::remove_dir_all(&d);
}
