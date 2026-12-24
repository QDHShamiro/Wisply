use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::check::{self, Key, Place, Said};
use super::flash::{self, Def, Map};
use super::{NEAR_SHOWN, Search, TIMEOUT, around, ask, memory, parse, search, stats, without_helper};

fn s(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_string()).collect()
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisply-scout-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

/// A project with `src/proxy.rs`: `fn retry` on line 3, its `send` call on line 5, and `let x = 1;` twice.
fn project(tag: &str) -> PathBuf {
    let root = scratch(tag);
    let text =
        "use std::io;\n\nfn retry(model: &str) {\n    let x = 1;\n    send(model, \"sonnet\");\n    let x = 1;\n}\n";
    fs::write(root.join("src/proxy.rs"), text).unwrap();
    root
}

#[test]
fn parse_reads_the_question_and_its_options() {
    let ask = parse(&s(&["where", "is", "the", "retry", "--with", "Codex", "--fresh", "--timeout", "2m"])).unwrap();
    assert_eq!(ask.question, "where is the retry");
    assert_eq!((ask.with.as_str(), ask.fresh, ask.timeout_s), ("codex", true, 120));
    assert_eq!(parse(&s(&["x", "--timeout", "1s"])).unwrap().timeout_s, TIMEOUT.0);
    assert_eq!(parse(&s(&["x"])).unwrap().timeout_s, TIMEOUT.1);
    assert!(parse(&s(&["help"])).unwrap().help);
    assert!(parse(&s(&[])).is_err());
    assert!(parse(&s(&["x", "--with", "gemini"])).is_err());
    assert!(parse(&s(&["x", "--dir"])).is_err());
    assert!(parse(&s(&["x", "--steps", "3"])).is_err());
}

#[test]
fn verify_keeps_only_what_the_files_hold_and_fixes_near_line_numbers() {
    let root = project("verify");
    let abs = format!("{}\\src\\proxy.rs", root.display()).replace('/', "\\");
    let answer = format!(
        "**ANSWER:** The retry calls send with sonnet.\nmore words\nPLACES:\n- `{abs}:3-7`  retry fn\n\
         src/proxy.rs:1-99 clamped end\nsrc/proxy.rs:3-7 the same place again\nsrc/gone.rs:1-4 a file that is not there\n../outside.rs:1 outside\n\
         src/proxy.rs:50-60 past the end\nKEY LINES:\nsrc/proxy.rs:4: send(model, \"sonnet\");\n\
         ./src/proxy.rs:3: `fn retry(model: &str) {{`\nsrc/proxy.rs:1: let x = 1;\nsrc/proxy.rs:2: fn invented() {{}}\n\
         src/proxy.rs:30: use std::io;\nMISSING: none"
    );
    let said = check::verify(&answer, &root, None);
    assert_eq!(said.answer, "The retry calls send with sonnet. more words");
    assert_eq!(
        said.places,
        vec![
            Place { path: "src/proxy.rs".into(), start: 3, end: 7, what: "retry fn".into() },
            Place { path: "src/proxy.rs".into(), start: 1, end: 7, what: "clamped end".into() },
        ]
    );
    let keys: Vec<(usize, &str)> = said.keys.iter().map(|k| (k.line, k.code.as_str())).collect();
    assert_eq!(keys, vec![(5, "send(model, \"sonnet\");"), (3, "fn retry(model: &str) {"), (1, "use std::io;")]);
    assert_eq!(said.dropped, 5, "gone, outside, past the end, the double `let x`, the invented line");
    assert!(said.missing.is_empty() && said.whole());
    assert_eq!(said.files(), vec!["src/proxy.rs".to_string()]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_cut_quote_only_has_to_start_the_line() {
    let lines: Vec<String> = ["a", "    send(model, \"sonnet\");", "b"].iter().map(|l| (*l).to_string()).collect();
    assert_eq!(check::find_line(&lines, 2, "send(model, ..."), Some(1));
    assert_eq!(check::find_line(&lines, 2, "send(other"), None);
    assert_eq!(check::find_line(&lines, 2, "}"), None);
}

#[test]
fn missing_text_keeps_an_answer_out_of_memory() {
    let (said, _, _) = check::parse("ANSWER: half\nPLACES:\nMISSING: where the limit is set");
    assert_eq!(said.missing, "where the limit is set");
    for none in ["MISSING: none", "MISSING: -", "MISSING: (nothing)", "MISSING:", "MISSING: none (a side note)"] {
        assert!(check::parse(none).0.missing.is_empty(), "{none}");
    }
    for some in ["MISSING: none of the callers", "MISSING: no caller found", "MISSING: `retry` is not there"] {
        assert!(!check::parse(some).0.missing.is_empty(), "{some}");
    }
    let (free, places, _) = check::parse("It is in  src/a.rs,\nnear the top.");
    assert_eq!((free.answer.as_str(), places.len()), ("It is in src/a.rs, near the top.", 0));
}

#[test]
fn render_keeps_the_shape_and_the_size_limit() {
    let place = |i: usize| Place { path: format!("src/f{i}.rs"), start: i, end: i + 9, what: "x".repeat(90) };
    let key = |i: usize| Key { path: format!("src/f{i}.rs"), line: i, code: "y".repeat(170) };
    let said = Said {
        answer: "a".repeat(800),
        places: (1..=6).map(place).collect(),
        keys: (1..=8).map(key).collect(),
        ..Said::default()
    };
    let text = check::render(&said, "(scout: test)");
    assert!(text.chars().count() <= check::OUT_CHARS, "{}", text.chars().count());
    assert!(text.starts_with("ANSWER: aaa") && text.contains("...\nPLACES:\nsrc/f1.rs:1-10  xxx"));
    assert!(text.contains("KEY LINES:\nsrc/f1.rs:1: yyy") && text.ends_with("(scout: test)"));
    let one =
        Said { places: vec![Place { path: "a.rs".into(), start: 4, end: 4, what: String::new() }], ..Said::default() };
    assert_eq!(check::render(&one, ""), "ANSWER: \nPLACES:\na.rs:4");
}

#[test]
fn memory_answers_only_while_every_file_is_unchanged() {
    let root = project("memory");
    let home = scratch("memory-home");
    assert_eq!(memory::key("  Where is `retry`?  "), memory::key("where is retry"));
    let files = vec!["src/proxy.rs".to_string()];
    memory::keep(&home, &root, "Where is retry?", "ANSWER: kept", &files, Some(42), 1.0);
    assert_eq!(memory::find(&home, &root, "where is retry").as_deref(), Some("ANSWER: kept"));
    assert_eq!(memory::note_of(&home, &root, "where is retry"), Some(42));
    assert_eq!(memory::find(&home, &root, "where is send"), None);
    fs::write(root.join("src/proxy.rs"), "changed").unwrap();
    assert_eq!(memory::find(&home, &root, "where is retry"), None, "a changed file asks again");
    assert_eq!(memory::note_of(&home, &root, "where is retry"), Some(42), "the note is still replaced");
    memory::keep(&home, &root, "q", "t", &["src/gone.rs".to_string()], None, 2.0);
    assert_eq!(memory::find(&home, &root, "q"), None, "nothing kept without a file");
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn names_are_the_code_words_of_a_question() {
    let pairs = |q: &str| flash::names(q).into_iter().map(|(p, n)| format!("{p}|{n}")).collect::<Vec<_>>();
    assert_eq!(pairs("where is read_event defined?"), ["|read_event"]);
    assert_eq!(pairs("Where does Index::refresh() run"), ["Index|refresh"]);
    assert_eq!(pairs("who calls `Index` and readEvent, read_event"), ["|Index", "|readEvent", "|read_event"]);
    assert!(pairs("How does the auto proxy retry with Sonnet?").is_empty());
    assert!(pairs("where is `job.rs`").is_empty());
    assert!(flash::asks_where("Wo ist read_event?") && flash::asks_where("which file has the retry"));
    assert!(!flash::asks_where("how do two parts work") && !flash::asks_where("what calls read_event"));
}

#[test]
fn defs_read_the_code_map_reply() {
    let reply =
        "defined:\n  src/a.rs:12 fn read_event in Seen\n  src/b.rs:3 fn read_event\ncalled from:\n  src/c.rs:9 fn x";
    let exact = flash::defs(reply);
    assert_eq!(exact.len(), 2);
    assert_eq!(
        exact[0],
        Def { path: "src/a.rs".into(), line: 12, kind: "fn".into(), name: "read_event".into(), parent: "Seen".into() }
    );
    assert!(flash::defs("no exact match, close names:\n  src/a.rs:1 fn read").is_empty());
    let near = flash::listed("closest by name, per file the lines of its names:\n  src/a.rs:5 retry, 9 Seen.read\n");
    assert_eq!(near, ["src/a.rs:5 retry, 9 Seen.read"]);
}

#[test]
fn the_code_map_answers_alone_only_a_clear_where_question() {
    let root = project("flash");
    let def = |line: usize, parent: &str| Def {
        path: "src/proxy.rs".into(),
        line,
        kind: "fn".into(),
        name: "retry".into(),
        parent: parent.into(),
    };
    let map = |defs: Vec<Def>| Map { exact: vec![("retry".into(), defs)], near: Vec::new() };
    let q = "where is retry defined";
    let names = flash::names("where is `retry` defined");
    let said = flash::answer(q, &names, &map(vec![def(3, "")]), &root).unwrap();
    assert_eq!(said.places[0].path, "src/proxy.rs");
    assert_eq!(said.keys[0].code, "fn retry(model: &str) {");
    assert!(flash::answer(q, &names, &map(vec![def(3, ""), def(9, "")]), &root).is_none(), "two definitions");
    assert!(flash::answer(q, &names, &map(vec![def(4, "")]), &root).is_none(), "the line moved");
    let long = "where is retry defined and what does it send to the proxy";
    assert!(flash::answer(long, &names, &map(vec![def(3, "")]), &root).is_none(), "too long");
    assert!(flash::answer("how does retry work", &names, &map(vec![def(3, "")]), &root).is_none());
    for asks_more in [
        "where is `retry` called",
        "where is retry used",
        "find all callers of `retry`",
        "where does retry get its model",
    ] {
        assert!(flash::answer(asks_more, &names, &map(vec![def(3, "")]), &root).is_none(), "{asks_more}");
    }
    for plain in ["wo ist `retry` definiert?", "which file defines retry()", "where is the fn retry"] {
        assert!(flash::answer(plain, &names, &map(vec![def(3, "")]), &root).is_some(), "{plain}");
    }
    let typed = flash::names("where is Proxy::retry");
    let two = map(vec![def(3, "Proxy"), def(3, "Other")]);
    assert!(flash::answer("where is Proxy::retry", &typed, &two, &root).is_some(), "the type picks one");
    let twice = vec![def(3, "Proxy"), def(3, "Proxy")];
    let near = vec!["src/ask.rs:7 again".to_string()];
    let hints = flash::hints(&Map { exact: vec![("retry".into(), twice)], near });
    assert_eq!(hints, ["src/proxy.rs:3 fn retry in Proxy", "src/ask.rs:7 again"]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn stats_count_answers_by_source_and_estimate_the_saving() {
    let home = scratch("stats");
    assert_eq!(stats(&home), None);
    fs::create_dir_all(home.join("scout")).unwrap();
    let log = [
        r#"{"by":"memory","cost":0,"places":0}"#,
        r#"{"by":"flash","cost":0,"places":1}"#,
        r#"{"by":"claude","cost":0.004,"places":3}"#,
        r#"{"by":"claude","cost":0.002,"places":0}"#,
        r#"{"by":"none","cost":0,"places":0}"#,
    ];
    fs::write(home.join("scout/log.jsonl"), log.join("\n")).unwrap();
    let line = stats(&home).unwrap();
    assert!(
        line.starts_with(
            "scout: 3 answers (1 from memory, 1 from the code map, 1 by the helper, 2 without places) for $0.01"
        ),
        "{line}"
    );
    assert!(line.contains("~14 look-up round trips saved"), "{line}");
    fs::remove_dir_all(&home).unwrap();
}

/// `reply` in `src/gate.rs` calls `shorten` in `src/cut.rs` only for texts over a limit.
fn gated(tag: &str) -> PathBuf {
    let root = scratch(tag);
    let cut =
        "/// Cuts.\npub fn shorten(text: &str) -> String {\n    text.chars().take(9).collect()\n}\n\nfn other() {}\n";
    let gate = "use crate::cut::shorten;\n\nconst SIZE_MIN: usize = 900;\n\npub fn reply(text: &str, on: bool) -> String {\n    \
                let text = text.trim();\n    if !on || text.len() < SIZE_MIN {\n        return text.to_string();\n    }\n    \
                shorten(text)\n}\n\n#[cfg(test)]\nmod tests {\n    fn it_cuts() {\n        shorten(\"x\");\n    }\n}\n";
    fs::write(root.join("src/cut.rs"), cut).unwrap();
    fs::write(root.join("src/gate.rs"), gate).unwrap();
    root
}

#[test]
fn the_first_place_comes_with_its_code_and_callers() {
    let root = gated("code");
    let mut said =
        check::verify("ANSWER: a\nPLACES:\nsrc/cut.rs:2\nKEY LINES:\nsrc/cut.rs:3: text.chars()", &root, None);
    around::add(&mut said, "where is a text cut", &root, Search::new(&root, "").as_ref());
    assert_eq!(
        check::render(&said, "(scout: test)"),
        "ANSWER: a\nPLACES:\nsrc/cut.rs:2\nCODE src/cut.rs:2-4:\npub fn shorten(text: &str) -> String {\n    \
         text.chars().take(9).collect()\n}\nCALLED FROM: src/gate.rs:10 in reply\n(scout: test)"
    );
    assert_eq!(said.files(), ["src/cut.rs", "src/gate.rs"], "a changed caller asks again");
    let mut alone = check::verify("ANSWER: a\nPLACES:\nsrc/cut.rs:2", &root, None);
    around::add(&mut alone, "where is a text cut", &root, None);
    assert!(alone.around.code.is_some() && alone.around.callers.is_empty(), "no search, still the code");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_question_for_a_condition_gets_the_check_before_the_call_and_its_limit() {
    let root = gated("when");
    let mut said = check::verify("ANSWER: a\nPLACES:\nsrc/cut.rs:2-4", &root, None);
    around::add(&mut said, "from what size is a text cut", &root, Search::new(&root, "").as_ref());
    let text = check::render(&said, "");
    let conditions =
        "CONDITIONS THERE:\nsrc/gate.rs:7: if !on || text.len() < SIZE_MIN {\nsrc/gate.rs:10: shorten(text)\n";
    assert!(text.contains(conditions), "{text}");
    assert!(text.ends_with("KEY LINES:\nsrc/gate.rs:3: const SIZE_MIN: usize = 900;"), "{text}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_long_first_place_shows_no_code() {
    let root = scratch("long");
    let long = |lines: usize| format!("fn long() {{\n{}}}\n", "    step();\n".repeat(lines));
    fs::write(root.join("src/a.rs"), long(39)).unwrap();
    fs::write(root.join("src/b.rs"), long(38)).unwrap();
    let code = |answer: &str| {
        let mut said = check::verify(answer, &root, None);
        around::add(&mut said, "where is it", &root, None);
        said.around.code.map(|b| (b.start, b.end))
    };
    assert_eq!(code("PLACES:\nsrc/a.rs:1"), Some((1, 1)));
    assert_eq!(code("PLACES:\nsrc/a.rs:1-41"), None);
    assert_eq!(code("PLACES:\nsrc/b.rs:1"), Some((1, 40)));
    assert_eq!(code("PLACES:\nsrc/a.rs:2-4"), Some((2, 4)), "a part of it still shows");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn checks_are_the_blocks_around_a_call_and_the_exits_before_it() {
    let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();
    let rust = lines(
        "fn other() {\n    if a {\n        return;\n    }\n}\nfn run() {\n    if early {\n        return;\n    }\n    if logs {\n        \
         print();\n    }\n    for x in xs {\n        if x.ok() {\n            skip();\n        } else {\n            work(x);\n        }\n    }\n}",
    );
    let found: Vec<usize> = around::checks(&rust, 16).into_iter().map(|(line, _)| line).collect();
    assert_eq!(found, [7, 14, 16], "not `logs`, which leaves nothing, and nothing from the function above");
    let python = lines("def run(xs):\n    if not xs:\n        return\n    while True:\n        work(xs)");
    let found: Vec<String> = around::checks(&python, 4).into_iter().map(|(_, code)| code).collect();
    assert_eq!(found, ["if not xs:", "while True:"]);
}

#[test]
fn functions_are_read_in_several_languages() {
    for (line, name) in [
        ("pub(crate) async fn read_event<T>(x: T) {", "read_event"),
        ("    def read_event(self):", "read_event"),
        ("export async function readEvent(x) {", "readEvent"),
        ("func (s *Server) ReadEvent(w io.Writer) {", "ReadEvent"),
        ("    public static List<String> readEvent(int x) {", "readEvent"),
        ("    override fun readEvent(x: Int) {", "readEvent"),
        ("export const readEvent = async (x) => {", "readEvent"),
        ("  readEvent: function (x) {", "readEvent"),
        ("static int read_event(struct ev *e)", "read_event"),
        ("void Loop::readEvent(int x) {", "readEvent"),
    ] {
        assert_eq!(search::block::name(line), Some(name), "{line}");
    }
    for line in ["    return read_event(x);", "    let f = read_event(x);", "// the fn that reads"] {
        assert_eq!(search::block::name(line), None, "{line}");
    }
}

#[test]
fn values_are_the_lines_that_set_a_constant() {
    let lines: Vec<String> = ["if n > MAX_N {", "MAX_N == 4", "OTHER_MAX_N = 1", "    pub const MAX_N: usize = 4;"]
        .map(String::from)
        .to_vec();
    assert_eq!(around::value_line(&lines, "MAX_N"), Some(3));
    assert_eq!(around::value_line(&lines, "MIN_N"), None);
}

#[test]
fn questions_for_a_condition_are_told_from_the_others() {
    for q in ["when is a todo stale?", "from what limit is it cut", "Ab wann wird gekürzt", "how often does it ask"] {
        assert!(around::asks_when(q), "{q}");
    }
    for q in ["where is the retry", "how does the proxy pick a model", "wo steht die Liste"] {
        assert!(!around::asks_when(q), "{q}");
    }
}

#[test]
fn places_that_are_not_listed_are_named_in_one_line() {
    let root = project("more");
    let rows: String = (1..=7).map(|i| format!("src/proxy.rs:{i}\n")).collect();
    let said = check::verify(&format!("ANSWER: a\nPLACES:\n{rows}src/proxy.rs:2-4\nsrc/proxy.rs:1\n"), &root, None);
    assert_eq!((said.places.len(), said.dropped), (6, 0));
    let text = check::render(&said, "");
    assert!(text.ends_with("src/proxy.rs:6\n+2 more places: src/proxy.rs:7, src/proxy.rs:2-4"), "{text}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_shortened_path_counts_when_only_one_file_ends_with_it() {
    let root = scratch("short");
    for dir in ["src/a/deep", "src/b/deep"] {
        fs::create_dir_all(root.join(dir)).unwrap();
        fs::write(root.join(dir).join("mod.rs"), "fn x() {}\n").unwrap();
    }
    fs::write(root.join("src/a/deep/only.rs"), "fn only() {}\n").unwrap();
    let answer = "ANSWER: a\nPLACES:\ndeep/only.rs:1\ndeep/mod.rs:1\nly.rs:1\nKEY LINES:\nonly.rs:1: fn only() {}";
    assert_eq!(check::verify(answer, &root, None).dropped, 4, "no project, no search for files");
    let found = |said: Said| {
        let paths: Vec<&str> = said.places.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(paths, ["src/a/deep/only.rs"]);
        assert_eq!((said.keys.len(), said.dropped), (1, 2), "two files end with deep/mod.rs, none with /ly.rs");
    };
    found(check::verify(answer, &root, Search::new(&root, "").as_ref()));
    fs::write(root.join("Cargo.toml"), "").unwrap();
    found(check::verify(answer, &root, None));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_helper_can_ask_the_map_in_other_words() {
    for line in ["ask: limits how often a site is asked", "- `Ask: limits how often a site is asked`"] {
        assert_eq!(ask::in_words(line), Some("limits how often a site is asked"));
    }
    for line in ["ask:", "asked: again", "src/ask.rs:12-20", "fn ask", "file: src/ask.rs"] {
        assert_eq!(ask::in_words(line), None, "{line}");
    }
}

struct Pipe(mpsc::Sender<String>);

impl Write for Pipe {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.send(String::from_utf8_lossy(bytes).into_owned());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_helper_gets_the_question_before_the_map_has_answered() {
    let (tx, got) = mpsc::channel();
    let wait = Duration::from_secs(10);
    let input = ask::feed(Pipe(tx), "Question: q".into());
    assert_eq!(got.recv_timeout(wait).as_deref(), Ok("Question: q"));
    input.send("\n\nCode map hints:\nsrc/a.rs:1 fn q".into()).unwrap();
    assert_eq!(got.recv_timeout(wait).as_deref(), Ok("\n\nCode map hints:\nsrc/a.rs:1 fn q"));
    drop(input);
    assert_eq!(got.recv_timeout(wait), Err(mpsc::RecvTimeoutError::Disconnected), "the input ends with the hints");
}

#[test]
fn the_map_gets_four_seconds_at_most() {
    assert!(flash::until() <= Instant::now() + Duration::from_secs(4));
    assert!(flash::until_after(&[]) < flash::until_after(&["src/a.rs:1 a".into()]));
    let home = scratch("map-home");
    assert_eq!(flash::ask_map(&home, &home, &["retry"], Instant::now()), None, "no look-up once the time is over");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_key_line_can_be_only_its_number() {
    let root = project("numbers");
    fs::write(root.join("src/n.rs"), "fn a() {\n    let limit = 3;\n\n    go(limit);\n}\n").unwrap();
    let said = check::verify(
        "ANSWER: x\nPLACES:\nsrc/n.rs:1-5  all\nKEY LINES:\nsrc/n.rs:2\n- `src/n.rs:4-5`\nsrc/n.rs:3\nsrc/n.rs:99\nMISSING: none",
        &root,
        None,
    );
    let keys: Vec<(usize, &str)> = said.keys.iter().map(|k| (k.line, k.code.as_str())).collect();
    assert_eq!(keys, [(2, "let limit = 3;"), (4, "go(limit);")]);
    assert_eq!(said.dropped, 2, "an empty line and one behind the end prove nothing");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_question_from_nowhere_goes_to_the_project_it_names() {
    let base = scratch("place");
    let (shop, notes) = (base.join("ShopKeeper"), base.join("notes"));
    for dir in [&shop, &notes, &base.join("shopkeeper-copy")] {
        fs::create_dir_all(dir).unwrap();
    }
    let known = [shop.clone()];
    let ask = |from: &PathBuf, user: Option<&PathBuf>, question: &str| {
        super::place::choose(from.clone(), user.map(PathBuf::as_path), question, &known)
            .map(|p| (p.root.clone(), p.other))
            .map_err(|e| e.text())
    };
    assert_eq!(ask(&notes, None, "where does shopkeeper-core buy?"), Ok((shop.clone(), true)));
    let why = ask(&notes, None, "where is the price set?").unwrap_err();
    assert!(why.contains("is no project with code") && why.contains("ShopKeeper"), "{why}");
    fs::write(notes.join("a.py"), "price = 3\n").unwrap();
    assert_eq!(ask(&notes, None, "where is the price set?"), Ok((notes.clone(), false)));
    assert!(ask(&notes, Some(&notes), "where is the price set?").is_err(), "never a whole home folder");
    let copy = base.join("shopkeeper-copy");
    fs::write(copy.join("a.py"), "price = 3\n").unwrap();
    assert_eq!(ask(&copy, None, "where does ShopKeeper set the price?"), Ok((copy.clone(), false)));
    let _ = fs::remove_dir_all(base);
}

#[test]
fn a_named_folder_is_searched_alone_and_its_paths_start_at_the_project() {
    let base = scratch("within");
    fs::create_dir_all(base.join(".git")).unwrap();
    let place = |dir: PathBuf| {
        let ask = parse(&["--dir".into(), dir.to_string_lossy().into_owned(), "where is the price set".into()]);
        super::place::find(&base, &ask.unwrap()).unwrap()
    };
    let (all, src) = (place(base.clone()), place(base.join("src").join("..").join("src")));
    assert_eq!((all.within.as_str(), src.within.as_str()), ("", "src/"));
    assert_eq!(all.root, src.root);
    assert!(src.told("x").starts_with("in ") && src.told("x").ends_with(":\nx"), "the caller stands somewhere else");
    assert_ne!(all.asked("where"), src.asked("where"), "one kept answer each");
    let _ = fs::remove_dir_all(base);
}

#[test]
fn without_a_helper_the_code_map_stands_in_and_says_so() {
    let near: Vec<String> = (1..=20).map(|n| format!("src/f{n}.rs:{n} name{n}")).collect();
    let text = without_helper("the claude helper failed: weekly limit", &near, "").unwrap();
    assert!(text.starts_with("NO ANSWER: the claude helper failed: weekly limit\n"), "{text}");
    assert_eq!(text.lines().filter(|l| l.starts_with("  src/")).count(), NEAR_SHOWN);
    assert!(text.contains("\n  src/f1.rs:1 name1\n"), "{text}");
    assert_eq!(without_helper("why", &near, "docs"), None, "nothing in the folder that was asked for");
    assert_eq!(without_helper("why", &[], ""), None);
}

#[test]
fn the_short_shape_names_files_by_their_end_and_lines_by_number() {
    let root = scratch("short");
    for folder in ["src/one", "src/two"] {
        fs::create_dir_all(root.join(folder)).unwrap();
        fs::write(root.join(folder).join("cut.rs"), "pub fn cut_text() -> usize {\n    let most = 40;\n    most\n}\n")
            .unwrap();
    }
    fs::write(root.join("src/two/keep.rs"), "pub fn keep() {\n    let days = 9;\n}\n").unwrap();
    let mut search = Search::new(&root, "").unwrap();
    let answer = "ANSWER: 40\nPLACES:\ntwo/keep.rs:1-3  keeps\none/cut.rs:1-4  cuts\nKEY LINES: 2, 4, 9\nMISSING: none";
    let said = check::verify(answer, &root, Some(&search));
    assert!(said.whole(), "{said:?}");
    let keys: Vec<(&str, usize)> = said.keys.iter().map(|k| (k.path.as_str(), k.line)).collect();
    assert_eq!(
        keys,
        [("src/two/keep.rs", 2), ("src/one/cut.rs", 4)],
        "the first place, then the only one that holds it"
    );
    assert_eq!(said.dropped, 1, "no place holds line 9");
    let two = "ANSWER: 40\nPLACES: cut.rs:1-4\nKEY LINES: none\nMISSING: none";
    assert_eq!(check::verify(two, &root, Some(&search)).dropped, 1, "two files end with it");
    search.look(&["src/two/cut.rs:1-4"]);
    let said = check::verify(two, &root, Some(&search));
    assert_eq!((said.places[0].path.as_str(), said.dropped), ("src/two/cut.rs", 0), "the one the helper has seen");
    fs::remove_dir_all(&root).unwrap();
}
