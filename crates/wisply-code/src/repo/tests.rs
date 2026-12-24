use std::process::Command;

use super::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
    let quiet = ["-c", "core.autocrlf=false", "-c", "core.quotePath=false"];
    let out = Command::new("git").arg("-C").arg(dir).args(who).args(quiet).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn write(dir: &Path, names: &[&str]) {
    for name in names {
        fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        fs::write(dir.join(name), "x\n").unwrap();
    }
}

fn folder(name: &str) -> PathBuf {
    let real = fs::canonicalize(env::temp_dir()).unwrap();
    let dir = PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\"));
    let dir = dir.join(format!("wisply-repo-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The same two lists and the same commit as git gives them.
fn like_git(dir: &Path) -> (Vec<String>, Vec<String>) {
    let list = |args: &[&str]| {
        let text = git(dir, &[&["ls-files", "-z"], args, &["."]].concat());
        let mut names: Vec<String> = text.split('\0').filter(|n| !n.is_empty()).map(String::from).collect();
        names.sort_unstable();
        names
    };
    let repo = Repo::of(dir).unwrap();
    let (mut tracked, loose) = (repo.tracked().unwrap(), repo.loose(&[], None).unwrap());
    tracked.sort_unstable();
    assert_eq!(tracked, list(&["-c"]), "tracked in {}", dir.display());
    assert_eq!(loose, list(&["-o", "--exclude-standard"]), "loose in {}", dir.display());
    (tracked, loose)
}

#[test]
fn the_files_of_a_checkout_are_the_ones_git_names() {
    let base = folder("same");
    let main = base.join("main");
    write(&main, &["src/a.rs", "src/deep/b.rs", "docs/ü name.md", "logs/keep.log", "logs/x.log", "gen/out.rs", "z.rs"]);
    git(&main, &["init", "-q"]);
    let none = Repo::of(&main).unwrap();
    assert_eq!((none.tracked(), none.head()), (Some(Vec::new()), None), "no commit and no index yet");

    fs::write(main.join(".gitignore"), "*.log\n!keep.log\n/gen/\n").unwrap();
    git(&main, &["add", "."]);
    git(&main, &["add", "-f", "gen/out.rs"]);
    git(&main, &["commit", "-qm", "one"]);
    write(
        &main,
        &["src/new.rs", "src/.hidden/n.rs", "gen/more.rs", "node_modules/p/i.js", "src/deep/skip.txt", "own.md"],
    );
    fs::write(main.join("src/deep/.gitignore"), "skip.*\n").unwrap();
    fs::write(main.join(".git/info/exclude"), "own.md\n").unwrap();
    let (tracked, loose) = like_git(&main);
    assert!(tracked.contains(&"gen/out.rs".to_string()) && tracked.contains(&"docs/ü name.md".to_string()));
    assert_eq!(loose, ["node_modules/p/i.js", "src/.hidden/n.rs", "src/deep/.gitignore", "src/new.rs"]);
    like_git(&main.join("src"));
    let skipped = Repo::of(&main).unwrap().loose(&["node_modules", "deep"], None).unwrap();
    assert_eq!(skipped, ["src/.hidden/n.rs", "src/new.rs"]);
    assert_eq!(Repo::of(&main).unwrap().loose(&[], Some(Instant::now())), Some(Vec::new()), "no time is left");
    assert_eq!(Repo::of(&main.join("node_modules")).unwrap().tracked(), None, "git has to say what it is");

    // Another repository inside is one name, and a worktree has its files elsewhere.
    write(&main, &["lib/other/c.rs"]);
    git(&main.join("lib/other"), &["init", "-q"]);
    assert!(like_git(&main).1.contains(&"lib/other/".to_string()));
    let tree = base.join("tree");
    git(&main, &["worktree", "add", "-q", tree.to_str().unwrap(), "-b", "side"]);
    write(&tree, &["here.rs", "own.md"]);
    assert_eq!(like_git(&tree).1, ["here.rs"], "the excludes of the repository count here too");

    for version in ["4", "3", "2"] {
        git(&main, &["update-index", "--index-version", version]);
        git(&main, &["add", "-N", "src/new.rs"]);
        like_git(&main);
        git(&main, &["rm", "-q", "--cached", "src/new.rs"]);
    }
    git(&main, &["update-index", "--split-index"]);
    assert_eq!(Repo::of(&main).unwrap().tracked(), None, "a part of the list is in another file");
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn the_commit_is_found_where_git_keeps_it() {
    let main = folder("head");
    write(&main, &["a.rs"]);
    git(&main, &["init", "-q"]);
    git(&main, &["add", "."]);
    git(&main, &["commit", "-qm", "one"]);
    let same = |why: &str| {
        let head = git(&main, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(Repo::of(&main).unwrap().head(), Some(head), "{why}");
    };
    same("a branch");
    git(&main, &["pack-refs", "--all"]);
    same("a packed branch");
    git(&main, &["checkout", "-q", "--detach"]);
    same("no branch");
    fs::remove_dir_all(&main).unwrap();
}

#[test]
fn what_only_git_reads_right_is_left_to_it() {
    assert_eq!(any_case("[core]\n\tbare = false\n\tignorecase = true\n"), Some(true));
    assert_eq!(any_case("[core]\n\tIgnoreCase=false\n[branch \"worktree\"]\n\tmerge = x\n"), Some(false));
    for special in
        ["[include]\n\tpath = x", "[includeIf \"gitdir:x\"]", "[core]\n excludesFile = x", "objectFormat = sha256"]
    {
        assert_eq!(any_case(special), None, "{special}");
    }
    assert_eq!(names(b"DIRC\0\0\0\x05\0\0\0\0"), None, "a version nobody knows");
    assert_eq!(names(b"DIRC\0\0\0\x02\0\0\0\x02short"), None);
    let alone = folder("none");
    // The temp folder itself may lie in a repository.
    assert_eq!(outside(&alone), top_of(&alone).is_none());
    assert!(!outside(Path::new("src")) && Repo::of(Path::new("src")).is_none(), "nobody knows where that is");
    fs::remove_dir_all(&alone).unwrap();
}
