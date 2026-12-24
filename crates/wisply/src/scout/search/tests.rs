use std::fs;

use super::block::{Span, around, constant, is_function};
use super::*;

fn project(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("wisply-search-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (name, text) in files {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

/// The span around line `at`, both counted from 1.
fn span(text: &str, at: usize) -> (usize, usize, Option<usize>) {
    let Span { start, end, head } = around(&lines_of(text), at - 1);
    (start + 1, end + 1, head.map(|h| h + 1))
}

/// What a question hits, shown without a code map beside it.
fn hit(search: &mut Search, question: &str) -> String {
    let found = search.find(question);
    search.first(&found, false)
}

const CACHE: &str = "//! Kept answers.\n\nconst KEEP_DAYS: u64 = 7;\n\n/// Drops answers nobody asked for lately.\n\
                     fn sweep(cache: &mut Cache) {\n    cache.retain(|a| a.age < KEEP_DAYS);\n}\n\n\
                     fn load(path: &str) {\n    open(path);\n}\n";
const HTTP: &str =
    "/// Asks again after a timeout.\nfn retry(call: Call) {\n    for _ in 0..3 {\n        call.send();\n    }\n}\n";

#[test]
fn a_question_becomes_its_telling_words() {
    assert_eq!(
        words("How long does the shellCache keep 3 running jobs?"),
        ["long", "shell", "cach", "keep", "runn", "jobs"]
    );
    assert_eq!(words("Wo wird die Größe geprüft, und wann?"), ["größ", "geprüft"]);
    assert!(words("where is it").is_empty());
}

#[test]
fn a_word_hits_where_a_word_starts_and_a_pattern_anywhere() {
    let text = plain("let shellCache = precached(cacheDir);");
    assert_eq!(Want::Word("cache".into()).hits(&text).len(), 2);
    let hits = |p: &str| Want::pattern(p).map(|w| w.hits("fn a() {}\n\n  fn check(b) {}\n").len());
    assert_eq!(hits(r"^\s*fn \w+"), Some(2));
    assert_eq!(hits("FN CHECK"), Some(1));
    assert_eq!(hits("fn check(b"), Some(1), "an open bracket is searched by its longest name");
    assert_eq!(hits("x*"), None, "a pattern for nothing finds everything");
}

#[test]
fn a_hit_belongs_to_the_function_around_it() {
    let rust = "use a;\n\n/// Says it.\n#[inline]\npub(crate) fn say(\n    a: u8,\n) -> u8 {\n    if a > 1 {\n        2\n    }\n}\n\nfn b() {}\n";
    assert_eq!(span(rust, 9), (3, 11, Some(5)));
    assert_eq!(span(rust, 3), (3, 11, Some(5)), "its comment is a part of it");
    assert_eq!(span(rust, 13), (13, 13, Some(13)));
    let python = "class A:\n    def go(self):\n        x = 1\n\n        return x\n\n    LIMIT = 3\n";
    assert_eq!(span(python, 5), (2, 5, Some(2)));
    assert_eq!(span(python, 7), (7, 7, None));
    let java = "class A {\n    @Override\n    public void run(Player p) {\n        if (p.dead()) {\n            return;\n        }\n    }\n}\n";
    assert_eq!(span(java, 5), (2, 7, Some(3)));
    let script = "const LIMIT = 3;\nexport const go = async (a) => {\n  await a();\n};\nfunction b() {\n  c();\n}\n";
    assert_eq!(span(script, 3), (2, 4, Some(2)));
    assert_eq!(span(script, 6), (5, 7, Some(5)));
}

#[test]
fn functions_and_constants_are_told_from_calls() {
    for line in
        ["static int add(int a, int b) {", "void Foo::run(", "  private final List<String> names(A a) {", "  open(a) {"]
    {
        assert!(is_function(line), "{line}");
    }
    for line in ["  return add(a, b) {", "} else if (a) {", "  if (a) {", "    call(a, b);", "  let x = add(a);"] {
        assert!(!is_function(line), "{line}");
    }
    assert_eq!(constant("pub const LIMIT: usize = 3;"), Some("LIMIT"));
    assert_eq!(constant("    private static final int MAX_AGE = 3;"), Some("MAX_AGE"));
    assert_eq!(constant("#define ROOM 24"), Some("ROOM"));
    assert_eq!(constant("if LIMIT == 3 {"), None);
}

#[test]
fn the_function_with_the_rare_words_comes_first_with_its_constants() {
    let test = "#[test]\nfn sweep_drops_answers() {\n    sweep(&mut cache_of_kept_answers());\n}\n";
    let root = project("first", &[("src/cache.rs", CACHE), ("src/http.rs", HTTP), ("tests/cache.rs", test)]);
    let mut search = Search::new(&root, "").unwrap();
    let first = hit(&mut search, "After how many days are kept answers dropped from the cache?");
    assert!(first.starts_with("== src/cache.rs:5-8\n3: const KEEP_DAYS: u64 = 7;\n  …\n5: /// Drops"), "{first}");
    assert!(first.contains("== tests/cache.rs:1-4") && !first.contains("fn retry"), "{first}");
    assert_eq!(hit(&mut search, "Who paints the blue elephant?"), "none");
    assert!(search.look(&["sweep\\(", "retry"]).starts_with("== src/http.rs:1-6"), "the others are shown already");
    assert_eq!(search.look(&["sweep\\("]), "No hits.");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn files_named_after_the_question_are_shown_with_what_they_define() {
    let files: Vec<String> =
        ["src/cut.rs", "src/readview.rs", "src/reads.rs", "src/startup.rs", "src/view/mod.rs", "tests/reads.rs"]
            .map(String::from)
            .to_vec();
    let named = |words: &[&str]| -> Vec<&str> {
        let words: Vec<String> = words.iter().map(ToString::to_string).collect();
        names::namesakes(&files, &words).into_iter().map(|i| files[i].as_str()).collect()
    };
    assert_eq!(named(&["truncat", "read", "start"]), ["src/startup.rs", "src/reads.rs", "src/readview.rs"]);
    assert_eq!(named(&["view"]), ["src/readview.rs", "src/view/mod.rs"], "a mod.rs is called like its folder");
    assert!(named(&["cut", "mod", "elephant"]).is_empty(), "a short word stands in too many names");
    let many: Vec<String> = (0..13).map(|i| format!("src/read{i}.rs")).collect();
    assert!(names::namesakes(&many, &["read".into()]).is_empty(), "a word in every name says nothing");
    assert_eq!(names::namesakes(&many[..12], &["read".into()]).len(), 8);

    let root = project("named", &[("src/cache.rs", CACHE), ("src/http.rs", HTTP)]);
    let first = hit(&mut Search::new(&root, "").unwrap(), "Wie lange bleibt der Cache voll?");
    assert!(first.starts_with("none\n\n== outline src/cache.rs\n3: const KEEP_DAYS"), "{first}");
    assert!(!first.contains("http.rs"), "{first}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_helper_can_ask_for_lines_and_for_an_outline() {
    let long: String = (1..=300).map(|i| format!("line({i});\n")).collect();
    let root = project("look", &[("src/cache.rs", CACHE), ("src/long.js", &long)]);
    let mut search = Search::new(&root, "").unwrap();
    let lines = |text: &str| text.lines().skip(1).map(str::to_string).collect::<Vec<_>>();
    let few = search.look(&["- `src/long.js:100-104`"]);
    assert_eq!((few.lines().next(), lines(&few).len()), (Some("== src/long.js:100-104"), 5));
    let one = search.look(&["long.js:100"]);
    assert_eq!((one.lines().next(), lines(&one).len()), (Some("== src/long.js:94-130"), 37));
    let many = search.look(&["src/long.js:1-300"]);
    assert_eq!(lines(&many).len(), 160);
    let outline = "== outline src/cache.rs\n3: const KEEP_DAYS: u64 = 7;\n6: fn sweep(cache: &mut Cache)\n10: fn load(path: &str)";
    assert_eq!(search.look(&["file: src/cache.rs"]), outline);
    assert_eq!(search.look(&["src/cache.rs"]), outline);
    assert_eq!(search.look(&["src/none.rs:3-9", "elephant"]), "No hits.");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn what_the_map_finds_is_shown_as_code_once() {
    let root = project("mapped", &[("src/cache.rs", CACHE), ("src/http.rs", HTTP)]);
    let mut search = Search::new(&root, "").unwrap();
    let map = ["src/http.rs:2 retry", "src/cache.rs:6 sweep, 10 load", "gone.rs:3 x", "src/cache.rs:900 y"];
    let map = [map.map(String::from).to_vec()];
    let one = search.mapped(&map, 1);
    assert!(one.starts_with("== src/http.rs:1-6\n1: /// Asks again") && !one.contains("== src/cache.rs"), "{one}");
    let list = "== closest names per file\nsrc/http.rs\n  2 retry — Asks again after a timeout\nsrc/cache.rs  (Kept answers)\n  6 \
                sweep — Drops answers nobody asked for lately\n  10 load\n  900 y\ngone.rs\n  3 x";
    assert!(one.ends_with(list), "{one}");
    let two = search.mapped(&map, 5);
    assert!(
        two.starts_with("== src/cache.rs:") && two.contains("cache.retain") && !two.contains("== src/http"),
        "{two}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_file_the_map_finds_names_its_other_functions() {
    let many: String = (0..60).map(|i| format!("fn step_number_{i}() {{}}\n")).collect();
    let text = format!("{CACHE}\nfn drop_all() {{}}\n\nfn new() {{}}\n\nmod tests {{\n    fn checks() {{}}\n}}\n");
    let root = project("others", &[("src/cache.rs", &text), ("src/steps.rs", &many)]);
    let mut search = Search::new(&root, "").unwrap();
    let list = search.mapped(&[["src/cache.rs:6 sweep", "src/steps.rs:1 step_number_0"].map(String::from).to_vec()], 0);
    assert!(list.contains("nobody asked for lately\n  also: load drop_all\nsrc/steps.rs"), "{list}");
    let last = list.lines().last().unwrap();
    assert!(last.starts_with("  also: step_number_1 step_number_2 ") && last.len() < 410, "{last}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_words_the_code_must_hold_find_its_function() {
    assert_eq!(
        code_words("`fs::remove_file`, retain( \"POST\" if Retain"),
        ["fs::remove_file", "retain", "POST", "remove_file"]
    );
    let root = project("written", &[("src/cache.rs", CACHE), ("src/http.rs", HTTP), ("web/a.js", "f();\n")]);
    let mut search = Search::new(&root, "").unwrap();
    assert_eq!(search.languages(), "rust, javascript");
    let found = search.find_written("cache.retain( age elephant");
    assert_eq!(
        search.written(&found),
        "src/cache.rs:5-8  fn sweep(cache: &mut Cache)  — Drops answers nobody asked for lately."
    );
    search.look(&["fn sweep"]);
    assert_eq!(search.written(&found), "", "it was shown");
    assert_eq!(search.written(&search.find_written("")), "");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_short_functions_a_shown_one_calls_stand_below_it() {
    let long: String = (1..=30).map(|i| format!("    step({i});\n")).collect();
    let text = format!(
        "fn close(all: Vec<Job>) {{\n    flush(&all);\n    wait_for(all);\n    other();\n}}\n\nfn wait_for(all: Vec<Job>) \
         {{\n{long}}}\n\n/// Writes the rest.\nfn flush(all: &[Job]) {{\n    all.iter().for_each(write);\n}}\n"
    );
    let root = project("called", &[("src/jobs.rs", &text)]);
    let mut search = Search::new(&root, "").unwrap();
    let told = search.look(&["fn close"]);
    assert!(told.contains("== src/jobs.rs:41-43  (called there)\n41: fn flush(all: &[Job]) {\n42:"), "{told}");
    assert!(told.ends_with("== src/jobs.rs:7-38  wait_for, called there, not shown"), "{told}");
    assert_eq!(search.look(&["fn flush"]), "No hits.", "it was shown");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn beside_a_code_map_the_words_show_less() {
    let many: String = (1..=9).map(|i| format!("fn drop_answer_{i}() {{\n    old_answer({i});\n}}\n\n")).collect();
    let root = project("beside", &[("src/answer.rs", &many)]);
    let mut search = Search::new(&root, "").unwrap();
    let found = search.find("where are old answers dropped");
    let beside = search.first(&found, true);
    assert_eq!((beside.matches("old_answer(").count(), beside.contains("== outline")), (2, false), "{beside}");
    let alone = hit(&mut Search::new(&root, "").unwrap(), "where are old answers dropped");
    assert_eq!((alone.matches("old_answer(").count(), alone.contains("== outline")), (5, true), "{alone}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_list_of_files_stays_short() {
    let root = project(
        "names",
        &[("src/a.rs", CACHE), ("src/b.rs", HTTP), ("tests/c.rs", "fn c() {}\n"), ("run.py", "x = 1\n")],
    );
    assert_eq!(Search::new(&root, "").unwrap().names(), ".: run.py\nsrc: a.rs b.rs");
    let mut one = Search::new(&root, "src/").unwrap();
    assert_eq!(one.names(), "src: a.rs b.rs", "one folder, its paths still start at the root");
    assert!(!one.look(&["x = 1"]).contains("run.py"), "it lies above that folder");
    let _ = fs::remove_dir_all(root);
    let many: Vec<String> = (0..400).map(|i| format!("src/a_file_with_a_long_name_{i}.rs")).collect();
    let many: Vec<(&str, &str)> = many.iter().map(|name| (name.as_str(), "x")).collect();
    let root = project("many", &many);
    assert_eq!(Search::new(&root, "").unwrap().names(), "src (400)");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn only_what_somebody_wrote_is_searched() {
    for name in ["a.rs", "web/App.VUE", "Makefile", "ci/Dockerfile", "a.json", "build.gradle"] {
        assert!(wanted(name), "{name}");
    }
    for name in ["a.min.js", "web/package-lock.json", "logo.png", "notes.md", "LICENSE"] {
        assert!(!wanted(name), "{name}");
    }
    let root = project("none", &[("data.json", "{}"), ("notes.md", "x")]);
    assert!(Search::new(&root, "").is_none(), "data alone is no code");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_name_is_found_where_it_is_defined_and_called() {
    let rust = "impl Loop {\n    fn tick(&mut self) {\n        self.send();\n    }\n}\n\nfn send() {}\n\nfn go() {\n    \
                // send() later\n    send::<u8>();\n    resend();\n    let sent = send;\n}\n\nfn far<T>(\n    of: T,\n) -> T\nwhere\n    T: Copy,\n{\n    send();\n    \
                of\n}\n\n#[cfg(all(test, unix))]\n#[allow(unused)]\nmod tests {\n    fn t() {\n        send();\n    \
                }\n}\n\n#[cfg(not(test))]\nfn last() {\n    send();\n}\n";
    let c = "void send(int a);\n\nstatic void run(void) {\n    send(1);\n    return send(2);\n}\n";
    let go = "func (s *Server) send(x int) {\n}\n";
    let python = "class Mail:\n    def send(self):\n        pass\n\n    def later(self):\n        self.send()\n";
    let root = project(
        "uses",
        &[("src/a.rs", rust), ("b.c", c), ("c.go", go), ("d.py", python), ("tests/e.rs", "fn t() { send(); }\n")],
    );
    let search = Search::new(&root, "").unwrap();
    let uses = search.uses(&["send".to_string()]).remove(0);
    let told = |lines: &[Line]| lines.iter().map(|l| format!("{}:{} {}", l.path, l.line, l.inside)).collect::<Vec<_>>();
    let (mut defs, mut calls) = (told(&uses.defs), told(&uses.calls));
    defs.sort();
    calls.sort();
    assert_eq!(defs, ["c.go:1 Server", "d.py:2 Mail", "src/a.rs:7 "]);
    let rust = ["src/a.rs:11 go", "src/a.rs:22 far", "src/a.rs:3 tick", "src/a.rs:36 last"];
    assert_eq!(calls, [&["b.c:4 run", "b.c:5 run", "d.py:6 later"][..], &rust].concat());
    let _ = fs::remove_dir_all(root);
}
