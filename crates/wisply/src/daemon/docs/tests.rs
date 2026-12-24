use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder};

use super::find::{Kind, Stores};
use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisply-docs-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, file: &str, text: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn stores(root: &Path) -> Stores {
    Stores {
        cargo: root.join("cargo"),
        maven: vec![root.join("m2")],
        gradle: vec![root.join("gradle")],
        go: root.join("gomod"),
        python: vec![root.join("py")],
    }
}

fn ask(word: &str, question: &str) -> Ask {
    Ask { word: word.into(), question: question.into(), only: None, room: 4000, online: false }
}

const LIB_RS: &str = r#"//! A small web library.
//!
//! Start a server with `serve`.

/// Reads the whole body of a request as JSON.
///
/// ```
/// let user: User = read_json(req)?;
/// ```
#[must_use]
pub fn read_json<T: Deserialize>(
    req: Request,
) -> Result<T, Error> {
    let hidden = 1;
}

/// Waits before the next try.
pub struct Backoff {
    /// The longest pause in seconds.
    pub longest: u64,
    inner: u8,
}

fn private_helper() {}

#[cfg(test)]
mod tests {
    /// Reads JSON in a test.
    pub fn read_json_test() {}
}
"#;

#[test]
fn a_crate_is_answered_from_the_files_cargo_keeps() {
    let root = temp("cargo");
    let project = root.join("app/crates/one");
    fs::create_dir_all(&project).unwrap();
    put(
        &root,
        "app/Cargo.lock",
        "[[package]]\nname = \"tiny-web\"\nversion = \"0.9.0\"\nsource = \"r\"\n\n[[package]]\nname = \"tiny-web\"\nversion = \"0.10.2\"\nsource = \"r\"\n\n[[package]]\nname = \"mine\"\nversion = \"1.0.0\"\n",
    );
    put(&root, "cargo/registry/src/index/tiny-web-0.10.2/src/lib.rs", LIB_RS);
    put(
        &root,
        "cargo/registry/src/index/tiny-web-0.10.2/README.md",
        "# tiny-web\n\nA web library that fits in your pocket and has no surprises.\n",
    );
    let s = stores(&root);
    let out = answer(&root, &project, &s, &ask("tiny_web", "read the body as json")).unwrap();
    assert!(out.starts_with("tiny-web 0.10.2 (cargo, Cargo.lock): "), "{out}");
    assert!(
        out.contains("[src/lib.rs:11]\npub fn read_json<T: Deserialize>( req: Request, ) -> Result<T, Error>"),
        "{out}"
    );
    assert!(out.contains("read_json(req)?") && !out.contains("hidden") && !out.contains("read_json_test"), "{out}");
    let out = answer(&root, &project, &s, &ask("tiny-web", "")).unwrap();
    assert!(out.contains("fits in your pocket") && out.contains("ask: wisply docs tiny-web"), "{out}");
    let fail = answer(&root, &project, &s, &ask("tiny-web", "quaternions")).unwrap_err().text();
    assert!(fail.contains("none of its"), "{fail}");
    assert!(answer(&root, &project, &s, &ask("mine", "x")).is_err(), "a crate of the project itself is no library");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn without_a_lock_file_the_manifest_names_the_version() {
    let root = temp("manifest");
    let project = root.join("app");
    put(
        &root,
        "app/Cargo.toml",
        "[package]\nname = \"app\"\n\n[dependencies]\ntiny-web = \"0.10\"\nweb2 = { package = \"big-web\", version = \"1.2\" }\nown = { path = \"../own\" }\n",
    );
    for v in [
        "tiny-web-0.9.0",
        "tiny-web-0.10.2",
        "tiny-web-0.11.0",
        "tiny-web-core-0.10.9",
        "big-web-1.3.7",
        "big-web-1.4.0",
    ] {
        put(&root, &format!("cargo/registry/src/index/{v}/src/lib.rs"), LIB_RS);
    }
    let s = stores(&root);
    let title = |word: &str| {
        answer(&root, &project, &s, &ask(word, "read the body as json"))
            .map_or_else(|e| e.text(), |o| o.lines().next().unwrap_or_default().to_string())
    };
    assert!(title("tiny_web").starts_with("tiny-web 0.10.2 (cargo, Cargo.toml): "), "{}", title("tiny_web"));
    assert!(title("web2").starts_with("big-web 1.4.0 (cargo, Cargo.toml): "), "{}", title("web2"));
    assert!(title("web2@1.4").starts_with("big-web 1.4.0 (cargo, Cargo.toml): "), "{}", title("web2@1.4"));
    assert!(title("web2@1.3").starts_with("big-web 1.3.7 (cargo, as asked): "), "{}", title("web2@1.3"));
    assert!(title("tiny-web@0.9").starts_with("tiny-web 0.9.0 (cargo, as asked): "), "{}", title("tiny-web@0.9"));
    assert!(title("tiny-web-core").starts_with("tiny-web-core 0.10.9 (cargo, newest on this PC): "));
    assert!(title("tiny-web@7").contains("is not on this PC") && title("own").contains("is not on this PC"));
    // The lock file of a workspace wins over the manifest of its member.
    put(&root, "app/one/Cargo.toml", "[dependencies]\ntiny-web = \"0.10\"\n");
    put(&root, "app/Cargo.lock", "[[package]]\nname = \"tiny-web\"\nversion = \"0.9.0\"\nsource = \"r\"\n");
    let out = answer(&root, &root.join("app/one"), &s, &ask("tiny-web", "read the body as json")).unwrap();
    assert!(out.starts_with("tiny-web 0.9.0 (cargo, Cargo.lock): "), "{out}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_npm_package_speaks_through_its_types() {
    let root = temp("npm");
    put(&root, "node_modules/tinystate/package.json", r#"{"version":"5.0.1","description":"State for apps"}"#);
    put(
        &root,
        "node_modules/tinystate/index.d.ts",
        "/**\n * Subscribes to changes of the store.\n * @returns a function that ends it\n */\nexport declare function subscribe<T>(listener: (state: T) => void): () => void;\nexport declare const version: string;\n",
    );
    put(
        &root,
        "node_modules/tinystate/index.js",
        "/** Internal wiring of the subscribe call. */\nexport function subscribeInternal() {}\n",
    );
    let out = answer(&root, &root, &stores(&root), &ask("tinystate", "how to subscribe to a store")).unwrap();
    assert!(out.contains("tinystate 5.0.1 (npm, node_modules)"), "{out}");
    assert!(
        out.contains(
            "[index.d.ts:5]\nexport declare function subscribe<T>(listener: (state: T) => void): () => void\n"
        ),
        "{out}"
    );
    assert!(!out.contains("subscribeInternal"), "{out}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_python_package_brings_its_docstrings() {
    let root = temp("pip");
    put(
        &root,
        ".venv/Lib/site-packages/Tiny_Http-2.1.dist-info/METADATA",
        "Name: Tiny_Http\nSummary: Small requests\n\n# Tiny\n\nRequests in one line, without any setup at all.\n",
    );
    put(
        &root,
        ".venv/Lib/site-packages/Tiny_Http-2.1.dist-info/RECORD",
        "tiny_http/__init__.py,sha256=x,10\n../../Scripts/t.exe,,\n",
    );
    put(
        &root,
        ".venv/Lib/site-packages/tiny_http/__init__.py",
        "\"\"\"Small requests.\"\"\"\n\nclass Client:\n    \"\"\"Keeps connections open.\"\"\"\n\n    def get(self, url,\n            timeout=5):\n        \"\"\"Loads a page.\n\n        The timeout is in seconds.\n        \"\"\"\n        return secret\n\n    def _raw(self):\n        \"\"\"Loads a page without a timeout.\"\"\"\n",
    );
    let out = answer(&root, &root, &stores(&root), &ask("tiny-http", "timeout of a page load")).unwrap();
    assert!(out.starts_with("Tiny_Http 2.1 (pip, .venv)"), "{out}");
    assert!(
        out.contains(
            "[__init__.py:6 · Client.get]\ndef get(self, url, timeout=5)\nLoads a page.\n\nThe timeout is in seconds."
        ),
        "{out}"
    );
    assert!(!out.contains("secret") && !out.contains("_raw"), "{out}");
    let _ = fs::remove_dir_all(root);
}

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, text) in files {
        let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
        packed.write_all(text.as_bytes()).unwrap();
        let packed = packed.finish().unwrap();
        let at = u32::try_from(out.len()).unwrap();
        let sizes = [packed.len() as u32, text.len() as u32].map(u32::to_le_bytes).concat();
        out.extend(b"PK\x03\x04\x14\0\0\0\x08\0\0\0\0\0\0\0\0\0");
        out.extend(&sizes);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend([0, 0]);
        out.extend(name.as_bytes());
        out.extend(&packed);
        list.extend(b"PK\x01\x02\x14\0\x14\0\0\0\x08\0\0\0\0\0\0\0\0\0");
        list.extend(&sizes);
        list.extend((name.len() as u16).to_le_bytes());
        list.extend([0; 12]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&list);
    out.extend(b"PK\x05\x06\0\0\0\0\0\0\0\0");
    out.extend((list.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

#[test]
fn a_java_library_is_read_from_its_sources_jar() {
    let root = temp("maven");
    put(
        &root,
        "pom.xml",
        "<project><properties><paper.v>1.21.4-R0.1-SNAPSHOT</paper.v></properties><repositories><repository><id>p</id><url>https://repo.example/public</url></repository></repositories><dependencies><dependency><groupId>io.tiny</groupId><artifactId>paper-api</artifactId><version>${paper.v}</version></dependency></dependencies></project>",
    );
    let jar = zip(&[
        (
            "io/tiny/Player.java",
            "package io.tiny;\n\n/** A person on the server. */\npublic interface Player {\n    /**\n     * Teleports the player without blocking the server.\n     *\n     * @param loc where to\n     */\n    @NotNull\n    CompletableFuture<Boolean> teleportAsync(@NotNull Location loc);\n\n    private int count;\n}\n",
        ),
        ("META-INF/LICENSE.md", "teleport teleport teleport teleport teleport teleport teleport"),
    ]);
    let dir = root.join("m2/io/tiny/paper-api/1.21.4-R0.1-SNAPSHOT");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("paper-api-1.21.4-R0.1-SNAPSHOT-sources.jar"), jar).unwrap();
    let s = stores(&root);
    let lib = find::in_project(&root, "paper-api", None, &s).unwrap();
    assert_eq!(
        (lib.name.as_str(), lib.repos.as_slice()),
        ("io.tiny:paper-api", &["https://repo.example/public".to_string()][..])
    );
    let out = answer(&root, &root, &s, &ask("paper-api", "teleport a player async")).unwrap();
    assert!(out.contains("[io/tiny/Player.java:11]\nCompletableFuture<Boolean> teleportAsync(@NotNull Location loc)\nTeleports the player"), "{out}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn gradle_and_go_projects_name_their_versions() {
    let root = temp("gradle");
    let s = stores(&root);
    put(
        &root,
        "a/build.gradle.kts",
        "repositories { maven(\"https://repo.a.dev/m\") }\ndependencies { implementation(\"net.luckperms:api:5.4\") ; compileOnly(\"x.y:z:$zv\") }\n",
    );
    let lib = find::in_project(&root.join("a"), "luckperms", None, &s).unwrap();
    assert_eq!((lib.name.as_str(), lib.version.as_deref()), ("net.luckperms:api", Some("5.4")));
    assert_eq!(lib.repos, ["https://repo.a.dev/m"]);
    assert_eq!(find::in_project(&root.join("a"), "z", None, &s).unwrap().version, None);
    put(
        &root,
        "b/gradle/libs.versions.toml",
        "[versions]\nk = \"3.1\"\n[libraries]\nktor = { module = \"io.ktor:ktor-client\", version.ref = \"k\" }\nold = \"a.b:c:1.0\"\n",
    );
    assert_eq!(find::in_project(&root.join("b"), "ktor-client", None, &s).unwrap().version.as_deref(), Some("3.1"));
    assert_eq!(find::in_project(&root.join("b"), "c", Some(Kind::Maven), &s).unwrap().version.as_deref(), Some("1.0"));
    put(
        &root,
        "c/go.mod",
        "module x\n\nrequire (\n\tgithub.com/go-chi/chi/v5 v5.1.0\n\tgithub.com/BurntSushi/toml v1.4.0 // indirect\n)\n",
    );
    put(
        &root,
        "gomod/github.com/!burnt!sushi/toml@v1.4.0/decode.go",
        "package toml\n\n// Decode reads TOML into a value.\nfunc Decode(data string, v any) (MetaData, error) {\n}\n\n// Reads something else.\nfunc hidden() {}\n",
    );
    assert_eq!(find::in_project(&root.join("c"), "chi", None, &s).unwrap().version.as_deref(), Some("v5.1.0"));
    let out = answer(&root, &root.join("c"), &s, &ask("toml", "decode a value")).unwrap();
    assert!(
        out.contains("[decode.go:4]\nfunc Decode(data string, v any) (MetaData, error)\nDecode reads TOML"),
        "{out}"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn versions_and_names_are_understood() {
    use std::cmp::Ordering::{Greater, Less};
    assert_eq!(find::split_version("react@18.2.0"), ("react", Some("18.2.0")));
    assert_eq!(find::split_version("@types/node"), ("@types/node", None));
    assert_eq!(find::split_version("@types/node@22"), ("@types/node", Some("22")));
    assert_eq!(find::newer("0.10.0", "0.9.9"), Greater);
    assert_eq!(find::newer("2.0.0-rc.1", "2.0.0"), Less);
    assert_eq!(find::newer("26.2.build.112-stable", "26.2.build.31-alpha"), Greater);
    assert!(find::short("2.12") && find::short("3") && !find::short("2.12.1") && !find::short("3.0.0-rc.1"));
    for (have, want, asked, wide) in [
        ("2.12.1", "2.12", true, true),
        ("2.13.0", "2.12", false, true),
        ("2.1.0", "2.12", false, false),
        ("2.120.0", "2.12", false, true),
        ("3.6.0", "2.12", false, false),
        ("0.33.0", "0.32", false, false),
        ("0.32.4", "0.32.1", false, true),
        ("1.0.0", "1.0.0", true, true),
    ] {
        assert_eq!((find::fits(have, want, false), find::fits(have, want, true)), (asked, wide), "{have} for {want}");
    }
    let all = ["2.11.0", "2.12.0", "2.12.3", "3.0.0-rc.1"].map(String::from);
    assert_eq!(find::best(&all, Some("2.12"), false).as_deref(), Some("2.12.3"));
    assert_eq!(find::best(&all, None, false).as_deref(), Some("2.12.3"), "one before a release comes last");
    assert_eq!(find::best(&all, Some("3"), false).as_deref(), Some("3.0.0-rc.1"));
    assert_eq!(by_name("github.com/go-chi/chi"), Some(Kind::Go));
    assert_eq!(by_name("io.papermc.paper:paper-api"), Some(Kind::Maven));
    assert_eq!(by_name("socket.io"), None);
    assert_eq!(by_question("load a page in python"), Some(Kind::Pip));
    assert_eq!(by_question("go back to the last page"), None);
    assert_eq!(words_of("readFileSync").to_lowercase(), "read file sync");
    let root = temp("names");
    assert!(find::in_project(&root, "../..", None, &stores(&root)).is_none());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn archives_are_read_in_memory_and_without_their_tests() {
    let mut tar = Vec::new();
    let long = format!("pkg/src/{}/lib.rs", "deep".repeat(30));
    let pax = format!("{} path={long}\n", long.len() + 10);
    for (name, kind, body) in [
        ("pkg/README.md", b'0', "# Title\n\nSome words about it that are long enough to stay."),
        ("pkg/tests/a.md", b'0', "never"),
        ("PaxHeader", b'x', pax.as_str()),
        ("cut-name", b'0', "/// Doc of it.\npub fn it() {}\n"),
    ] {
        let mut head = [0u8; 512];
        head[..name.len()].copy_from_slice(name.as_bytes());
        head[124..135].copy_from_slice(format!("{:011o}", body.len()).as_bytes());
        head[156] = kind;
        tar.extend(head);
        tar.extend(body.as_bytes());
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.extend([0; 1024]);
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&tar).unwrap();
    let files = pack::untar(&gz.finish().unwrap());
    let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(names, ["README.md", long.strip_prefix("pkg/").unwrap()]);
    assert!(pack::untar(b"no archive").is_empty() && pack::unzip(b"PK\x05\x06").is_empty());
}

#[test]
fn a_downloaded_library_comes_back_the_same_from_its_file() {
    let root = temp("kept");
    let about = guide::About { text: "Tables".into(), sites: vec!["https://x.dev".into()] };
    let parts = vec![
        Part { place: "a.md".into(), name: "Head | two".into(), text: "one\n\n@@ not a mark\nend".into() },
        Part { place: "src/b.rs:3".into(), name: String::new(), text: "pub fn b()".into() },
    ];
    let file = root.join("docs/npm/x-1.md");
    keep(&file, &about, &parts);
    let (a, p) = unpack(&fs::read_to_string(&file).unwrap());
    assert_eq!(a, about);
    assert_eq!((p.len(), p[0].place.as_str(), p[0].name.as_str(), &p[1]), (2, "a.md", "Head | two", &parts[1]));
    assert!(p[0].text.starts_with("one") && p[0].text.ends_with("end"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_method_is_named_after_itself_and_not_after_what_it_returns() {
    let java = "/** Moves the entity. */\ndefault java.util.concurrent.@NotNull CompletableFuture<Boolean> teleportAsync(final @NotNull Location loc) {\n}\n\n/** All of them. */\npublic Map<String, List<Item>> itemsByName();\n";
    let names: Vec<String> = parts::of("Entity.java", java).into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["teleportAsync", "itemsByName"]);
    let ts = "/** Picks one. */\nexport declare function pick<T extends object>(from: T): T;\n/** A list. */\nexport interface Box<T> extends Base<T> {\n";
    let names: Vec<String> = parts::of("a.d.ts", ts).into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["pick", "Box"]);
}

fn part(place: &str, name: &str, text: &str) -> Part {
    Part { place: place.into(), name: name.into(), text: text.into() }
}

#[test]
fn the_name_with_more_of_the_asked_words_comes_first() {
    let doc = "Loads the chunk and then moves the entity there when the chunk is ready, without a pause of the server";
    let mut all = vec![
        part("Close.java:84", "TELEPORT", "TELEPORT\nPlayer is teleported"),
        part("Entity.java:279", "teleportAsync", &format!("Future<Boolean> teleportAsync(Location to)\n{doc}")),
        part("Server.java:9", "getAsyncScheduler", "AsyncScheduler getAsyncScheduler()\nGets the async scheduler"),
    ];
    all.extend(
        (0..40).map(|i| part("Other.java:1", &format!("other{i}"), &format!("void other{i}()\nSomething else {i}"))),
    );
    for question in ["teleportAsync", "teleport async", "teleport a player async"] {
        assert_eq!(choose(&all, question, 4000).keep[0].0, 1, "{question}");
    }
}

#[test]
fn the_same_words_are_shown_once_and_other_forms_by_their_signature() {
    let doc = "Teleports this entity to the given place and keeps its passengers when the flag for them is set";
    let all = [
        part("README.md", "Teleport", &format!("# Teleport\n\n{doc}, as the guide says")),
        part("lib.rs", "Teleport", &format!("{doc}, as the guide says")),
        part("Entity.java:1", "teleport", &format!("boolean teleport(Location to)\n{doc}")),
        part("Entity.java:9", "teleport", &format!("boolean teleport(Location to, Cause why)\n{doc}")),
    ];
    let keep = choose(&all[..2], "teleport entity", 4000).keep;
    assert_eq!(keep.len(), 1, "{keep:?}");
    let keep = choose(&all[2..], "teleport entity", 4000).keep;
    assert_eq!(keep.iter().filter(|k| k.1 == 0).count(), 1, "{keep:?}");
}

#[test]
fn a_namesake_loses_against_the_known_library() {
    // Downloads in a month: react on npm, PyPI and crates.io.
    let mut react = [(Kind::Npm, 1.2e9), (Kind::Pip, 20_919.0), (Kind::Cargo, 9.0)];
    by_fame(&mut react, Some(Kind::Cargo));
    assert_eq!(react[0].0, Kind::Npm);
    // Both are used: the one for the project's language comes first.
    let mut redis = [(Kind::Npm, 3e7), (Kind::Pip, 1e8), (Kind::Cargo, 4e6)];
    by_fame(&mut redis, Some(Kind::Cargo));
    assert_eq!(redis[0].0, Kind::Cargo);
}
