use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// The folders of Git for Windows that can hold the real program.
const REAL: &[&str] = &["mingw64", "ucrt64", "clangarm64", "mingw32"];

/// Git to read with. On Windows the `git` on the PATH only starts the real one: that is a second program start each
/// time, and stopped at the wrong moment it leaves the real one behind, frozen and with our output in its hands.
pub fn git() -> Command {
    static FOUND: OnceLock<Option<(PathBuf, OsString)>> = OnceLock::new();
    let found = FOUND.get_or_init(|| {
        let path = env::var_os("PATH").filter(|_| cfg!(windows))?;
        let git = real_git(&mut env::split_paths(&path))?;
        // A filter like git-lfs lies next to it, and the program we leave out puts that folder on the PATH.
        let more = env::join_paths(env::split_paths(&path).chain(git.parent().map(PathBuf::from))).ok()?;
        Some((git, more))
    });
    // An update of git can take the folder away while the daemon runs.
    let Some((git, path)) = found.as_ref().filter(|(git, _)| git.is_file()) else { return Command::new("git") };
    let mut cmd = Command::new(git);
    cmd.env("PATH", path);
    cmd
}

fn real_git(path: &mut dyn Iterator<Item = PathBuf>) -> Option<PathBuf> {
    let first = path.find(|dir| dir.join("git.exe").is_file())?;
    let base = first.parent()?;
    REAL.iter().map(|dir| base.join(dir).join("bin").join("git.exe")).find(|git| git.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_real_git_next_to_the_one_on_the_path_is_taken() {
        let base = env::temp_dir().join(format!("wisply-git-{}", std::process::id()));
        let put = |dir: &str| {
            fs::create_dir_all(base.join(dir)).unwrap();
            fs::write(base.join(dir).join("git.exe"), "").unwrap();
            base.join(dir)
        };
        let (empty, cmd, alone) = (base.join("none"), put("Git/cmd"), put("shims/bin"));
        assert_eq!(real_git(&mut [empty.clone(), cmd.clone()].into_iter()), None);
        let real = put("Git/ucrt64/bin");
        assert_eq!(real_git(&mut [empty, cmd.clone()].into_iter()), Some(real.join("git.exe")));
        assert_eq!(real_git(&mut [alone, cmd].into_iter()), None, "the first git on the PATH is the one that counts");
        assert_eq!(real_git(&mut [real].into_iter()), None, "the real one is on the PATH itself");
        let _ = fs::remove_dir_all(&base);
        assert!(git().arg("--version").output().is_ok_and(|o| o.status.success()));
    }
}
