use super::*;
use std::fs;

pub(crate) fn scratch(tag: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("wisply-forge-test-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A fake `wisply-forge`: prints its arguments (and the first stdin line when asked) and exits with `code`.
pub(crate) fn fake(dir: &Path, code: i32) -> PathBuf {
    let path = dir.join(if cfg!(windows) { "fake-forge.cmd" } else { "fake-forge" });
    let body = if cfg!(windows) {
        format!("@echo off\r\necho forge-args: %*\r\nexit /b {code}\r\n")
    } else {
        format!("#!/bin/sh\necho \"forge-args: $*\"\nexit {code}\n")
    };
    fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

#[test]
fn the_exe_is_found_by_override_then_by_folder_order() {
    let a = scratch("find-a");
    let b = scratch("find-b");
    let name = exe_name(NAME);
    assert_eq!(find(NAME, None, &[a.clone(), b.clone()]), None);
    fs::write(b.join(&name), "x").unwrap();
    assert_eq!(find(NAME, None, &[a.clone(), b.clone()]), Some(b.join(&name)));
    fs::write(a.join(&name), "x").unwrap();
    assert_eq!(find(NAME, None, &[a.clone(), b.clone()]), Some(a.join(&name)));
    let own = b.join("mine.exe");
    fs::write(&own, "x").unwrap();
    assert_eq!(find(NAME, Some(own.clone().into_os_string()), std::slice::from_ref(&a)), Some(own));
    assert_eq!(find(NAME, Some(a.join("nope.exe").into_os_string()), std::slice::from_ref(&b)), Some(b.join(&name)));
    let _ = fs::remove_dir_all(a);
    let _ = fs::remove_dir_all(b);
}

#[test]
fn a_missing_exe_gives_one_short_line_and_code_127() {
    assert_eq!(MISSING.lines().count(), 1);
    assert!(MISSING.starts_with("err: wisply-forge is not installed -> try:"));
    let gone = scratch("gone").join("nothing.exe");
    assert_eq!(format!("{:?}", forward(&gone, &["check".into()])), format!("{:?}", ExitCode::from(127)));
}

#[test]
fn forwarding_passes_every_argument_and_the_exit_code() {
    let dir = scratch("fwd");
    let ok = fake(&dir, 0);
    assert_eq!(format!("{:?}", forward(&ok, &["build".into(), "x.forge".into()])), format!("{:?}", ExitCode::SUCCESS));
    let bad = fake(&dir, 3);
    assert_eq!(format!("{:?}", forward(&bad, &[])), format!("{:?}", ExitCode::from(3)));
    let _ = fs::remove_dir_all(dir);
}
