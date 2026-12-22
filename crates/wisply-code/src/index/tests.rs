use super::*;

#[test]
fn languages_and_slugs_read_like_2x() {
    assert_eq!(lang_of("src/Main.java"), Some("java"));
    assert_eq!(lang_of("a/b.TSX"), Some("tsx"));
    assert_eq!(lang_of("README.md"), Some("markdown"));
    assert_eq!((lang_of("docs/CHANGELOG.md"), lang_of("db/schema.SQL")), (None, Some("sql")));
    let s = slug(Path::new("E:/plugins/My Plugin"));
    assert!(s.starts_with("My_Plugin-") && s.len() == "My_Plugin-".len() + 8, "{s}");
}

fn run(dir: &Path, args: &[&str]) {
    let who = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "core.autocrlf=false",
        "-c",
        "commit.gpgsign=false",
    ];
    let out = Command::new("git").arg("-C").arg(dir).args(who).args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// The temp folder as git writes it: some computers hand out a short name (`RUNNER~1`) or a link (`/var`).
fn temp() -> PathBuf {
    let real = fs::canonicalize(std::env::temp_dir()).unwrap();
    PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\"))
}

#[test]
fn a_new_worktree_starts_with_the_map_of_its_sibling() {
    let base = temp().join(format!("wisply-code-seed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (home, main, tree) = (base.join("home"), base.join("main"), base.join("tree"));
    fs::create_dir_all(main.join("docs")).unwrap();
    let count = ASK_GIT + 5;
    for n in 0..count {
        fs::write(main.join(format!("docs/p{n}.md")), format!("# Page {n}\n\nText {n}\n")).unwrap();
    }
    run(&main, &["init", "-q"]);
    run(&main, &["add", "."]);
    run(&main, &["commit", "-qm", "one"]);
    let mut first = Index::open(&home, &main).unwrap();
    assert_eq!(first.refresh(None).unwrap(), count);
    drop(first);

    run(&main, &["worktree", "add", "-q", tree.to_str().unwrap(), "-b", "side"]);
    fs::write(tree.join("docs/p1.md"), "# Other page\n\nNew text\n").unwrap();
    fs::remove_file(tree.join("docs/p2.md")).unwrap();
    let mut second = Index::open(&home, &tree).unwrap();
    assert_eq!(second.have().unwrap().len(), count, "copied");
    let changed = second.refresh(None).unwrap();
    assert_eq!(changed, 2, "only the edited file and the lost one");
    let names = |i: &Index, name: &str| -> i64 {
        i.db.query_row("select count(*) from symbols where name = ?1", [name], |r| r.get(0)).unwrap()
    };
    assert_eq!((names(&second, "Other page"), names(&second, "Page 1"), names(&second, "Page 2")), (1, 0, 0));
    assert_eq!(names(&second, "Page 7"), 1);
    assert_eq!(second.refresh(None).unwrap(), 0);
    let first = Index::open(&home, &main).unwrap();
    assert_eq!((names(&first, "Page 1"), names(&first, "Other page")), (1, 0), "the sibling keeps its own map");
    drop((first, second));
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn docs_and_sql_are_mapped_without_any_parser_download() {
    let base = std::env::temp_dir().join(format!("wisply-code-docs-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let root = base.join("proj");
    fs::create_dir_all(root.join("db")).unwrap();
    fs::write(
        root.join("README.md"),
        "# Shop
## Saving the balance
The balance is kept in accounts.
",
    )
    .unwrap();
    fs::write(
        root.join("CHANGELOG.md"),
        "## Added
- things
",
    )
    .unwrap();
    fs::write(
        root.join("db/schema.sql"),
        "create table accounts(id integer, balance real);
",
    )
    .unwrap();
    let mut index = Index::open(&base.join("home"), &root).unwrap();
    index.refresh(None).unwrap();
    let rows: Vec<(String, String, String)> = index
        .db
        .prepare("select s.name, s.kind, f.lang from symbols s join files f on f.path = s.path order by s.line, s.name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let left = index.left;
    let found = index.by_name("saving balance", "none").unwrap();
    drop(index);
    let _ = fs::remove_dir_all(&base);
    let names: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(names, ["Shop", "accounts", "Saving the balance"], "{rows:?}");
    assert_eq!((rows[1].1.as_str(), rows[1].2.as_str(), left), ("table", "sql", 0));
    assert!(found.contains("Saving the balance"), "{found}");
}

#[test]
fn a_file_whose_parser_failed_is_read_again_later() {
    let base = std::env::temp_dir().join(format!("wisply-code-noparser-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let root = base.join("proj");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.kt"), "fun main() {}\n").unwrap();
    lock(&FAILED).insert("kotlin".into(), Instant::now());
    let mut index = Index::open(&base.join("home"), &root).unwrap();
    index.refresh(None).unwrap();
    let stored: i64 = index.db.query_row("select count(*) from files", [], |r| r.get(0)).unwrap();
    let left = index.left;
    lock(&FAILED).remove("kotlin");
    drop(index);
    let _ = fs::remove_dir_all(&base);
    assert_eq!((stored, left), (0, 1), "a file without symbols must stay unread and be counted as left");
}

#[test]
fn a_file_list_keeps_what_it_is_asked_for_and_stops_in_time() {
    let dir = temp().join(format!("wisply-files-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for name in ["src/a.rs", "src/b.txt", "node_modules/c.rs", ".hidden/d.rs", "e.rs"] {
        fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
        fs::write(dir.join(name), "fn x() {}\n").unwrap();
    }
    let rust = |name: &str| name.ends_with(".rs");
    let list = |until| {
        let mut found = files(&dir, &rust, until)?;
        found.sort();
        Some(found)
    };
    let want = vec!["e.rs".to_string(), "src/a.rs".to_string()];
    assert_eq!(list(None), Some(want.clone()), "a plain folder: other endings, packages and hidden folders stay out");
    assert_eq!(list(Some(Instant::now())), None, "the time was up before the first file");

    run(&dir, &["init", "-q"]);
    fs::write(dir.join(".gitignore"), "e.rs\n").unwrap();
    run(&dir, &["add", "src/a.rs"]);
    fs::write(dir.join("src/new.rs"), "fn y() {}\n").unwrap();
    let want = [".hidden/d.rs", "src/a.rs", "src/new.rs"].map(String::from).to_vec();
    assert_eq!(list(None), Some(want), "a repository: tracked and new files, hidden folders too, nothing git ignores");
    let _ = fs::remove_dir_all(&dir);
}
