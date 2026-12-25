//! `wisply-forge help` is all an AI needs to make its first model.

use std::process::Command;

fn said(args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_wisply-forge")).args(args).env("FORGE_HOME", "off").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (text, out.status.code().unwrap())
}

#[test]
fn the_help_says_how_to_read_the_language_build_and_look() {
    for args in [&[][..], &["help"], &["--help"], &["build", "--help"], &["check", "-h"]] {
        let (text, code) = said(args);
        assert_eq!(code, if args.is_empty() { 2 } else { 0 }, "{args:?}: {text}");
        let start: String = text.lines().take(6).collect::<Vec<_>>().join("\n");
        for step in ["wisply-forge grammar", "write x.forge", "--png x.png", "look", "wisply-forge patch x.forge"] {
            assert!(start.contains(step), "{args:?} lacks {step}: {start}");
        }
    }
}

const BOX: &str = "model box\npart a mat=oak\n  box 0.2 0.2 0.2 at 0 0.1 0\n";

fn build_in(dir: &std::path::Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_wisply-forge"))
        .args(["build", "box.forge"])
        .args(args)
        .current_dir(dir)
        .env("FORGE_HOME", "off")
        .output()
        .unwrap();
    (String::from_utf8_lossy(&out.stdout).into_owned(), out.status.code().unwrap())
}

#[test]
fn a_missing_folder_is_made_and_a_file_that_cannot_be_written_is_named() {
    let dir = std::env::temp_dir().join(format!("forge-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("box.forge"), BOX).unwrap();
    let (said, code) = build_in(&dir, &["-o", "a/b/box.glb", "c/box.obj", "--png", "d/box.png"]);
    assert_eq!(code, 0, "{said}");
    for file in ["a/b/box.glb", "c/box.obj", "c/box.mtl", "d/box.png"] {
        assert!(dir.join(file).is_file(), "{file}: {said}");
    }
    // a file where the folder should be
    for (option, file) in [("-o", "box.forge/in/box.glb"), ("--png", "box.forge/in/box.png")] {
        let (said, code) = build_in(&dir, &[option, file]);
        assert_eq!(code, 1, "{said}");
        let line = said.lines().find(|l| l.contains("error")).unwrap_or_default().replace('\\', "/");
        assert!(line.starts_with(&format!("{file}: error: cannot write: ")), "{said}");
        assert!(!said.contains(":1:1:"), "{said}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
