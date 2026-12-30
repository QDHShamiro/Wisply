//! Change a model by sending only what changes: blocks (`part`, `def`, `let` ...) with the same name take
//! the place of the old ones, new blocks go to the end, `drop NAME` takes one away. The rest of the
//! file keeps every byte.

/// A statement with everything that belongs to it: comments above, indented lines below.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Block<'a> {
    kind: &'a str,
    name: &'a str,
    text: &'a str,
    /// the text without the comments above it
    from: usize,
}

/// Lines that are there once per file, with or without a name.
const ONCE: &[&str] = &["model", "style", "env", "origin", "seed"];
const NAMED: &[&str] = &[
    "part", "def", "let", "human", "creature", "room", "joint", "photo", "use", "camera", "door", "window", "opening",
    "scatter", "morph", "explode", "for",
];

fn head(line: &str) -> (&str, &str) {
    let mut w = line.split(|c: char| c.is_whitespace() || c == '(' || c == '=').filter(|w| !w.is_empty());
    let kind = w.next().unwrap_or("");
    (kind, w.next().unwrap_or(""))
}

/// Cuts a file into its statements. Like the parser: a line that starts no statement of its own belongs to the
/// one above it, indented or not; a `def` whose body is not indented goes on until its `end`.
fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut out: Vec<Block> = Vec::new();
    let (mut start, mut at, mut open, mut from) = (0, 0, None, 0);
    // first line of the comments that may belong to the next statement
    let mut above: Option<usize> = None;
    // Some(true): a def just began, Some(false): inside a def that needs `end`
    let mut def = None;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        let indented = line.starts_with([' ', '\t']);
        if t.is_empty() {
            // an empty line ends what is above it
            above = None;
        } else if t.starts_with('#') && !indented {
            above.get_or_insert(at);
        } else {
            def = match def {
                Some(true) if indented => None,
                Some(_) if t == "end" => None,
                Some(_) => Some(false),
                None => None,
            };
            if open.is_some() && (indented || def.is_some() || !(is_head(t) || head(t).0 == "drop")) {
                above = None;
            } else {
                let cut = above.take().unwrap_or(at);
                if let Some((kind, name)) = open.replace(head(t)) {
                    out.push(Block { kind, name, text: &text[start..cut], from: from - start });
                } else if cut > start {
                    out.push(Block { kind: "", name: "", text: &text[start..cut], from: 0 });
                }
                (start, from) = (cut, at);
                def = (head(t).0 == "def").then_some(true);
            }
        }
        at += line.len();
    }
    match open {
        Some((kind, name)) => out.push(Block { kind, name, text: &text[start..], from: from - start }),
        None if start < text.len() => out.push(Block { kind: "", name: "", text: &text[start..], from: 0 }),
        None => {}
    }
    out
}

fn is_head(t: &str) -> bool {
    let k = head(t).0;
    ONCE.contains(&k) || NAMED.contains(&k)
}

/// `old` with the blocks of `change` in it, and what was done in a few words.
pub fn apply(old: &str, change: &str) -> Result<(String, String), String> {
    let nl = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let change = change.replace("\r\n", "\n");
    let tidy = |b: &Block, all: bool| {
        let t = if all { b.text } else { &b.text[b.from..] };
        t.trim_matches('\n').trim_end().replace('\n', nl) + nl
    };
    let mut parts: Vec<(String, String, String)> =
        blocks(old).iter().map(|b| (b.kind.into(), b.name.into(), b.text.into())).collect();
    let (mut new, mut set, mut gone) = (0, 0, 0);
    let mut unknown = Vec::new();
    for b in blocks(&change) {
        if b.kind.is_empty() || crate::lang::is_prose(b.text[b.from..].lines().next().unwrap_or("")) {
            continue;
        }
        if b.kind == "drop" {
            for name in b.text[b.from..].split_whitespace().skip(1) {
                let n = parts.len();
                parts.retain(|p| p.1 != name || ONCE.contains(&p.0.as_str()));
                if parts.len() == n {
                    unknown.push(format!("no {name} to drop"));
                }
                gone += n - parts.len();
            }
            continue;
        }
        if !is_head(b.text[b.from..].trim_start()) {
            return Err(format!(
                "'{} {}' is no part, def or let; send whole blocks, `drop NAME` removes one",
                b.kind, b.name
            ));
        }
        // one model can be used twice, one picture shown from two sides: those lines are always new
        let many = matches!(b.kind, "photo" | "use" | "scatter");
        let same = |p: &(String, String, String)| p.0 == b.kind && (ONCE.contains(&b.kind) || p.1 == b.name && !many);
        if b.kind == "for" && parts.iter().filter(|p| same(p)).count() > 1 {
            return Err(format!("there are several loops `for {}`; give each its own name in the file", b.name));
        }
        match parts.iter().position(same) {
            Some(i) => {
                // comments above and empty lines below stay where they are
                let was = parts[i].2.clone();
                let lead: String =
                    was.split_inclusive('\n').take_while(|l| l.trim().is_empty() || l.starts_with('#')).collect();
                let tail: String = {
                    let end = was.trim_end().len();
                    was[end..].to_string()
                };
                let body = tidy(&b, false);
                let tail = if tail.is_empty() { nl.to_string() } else { tail };
                parts[i].2 = lead + body.trim_end() + &tail;
                set += 1;
            }
            None => {
                // names are read from top to bottom: values and macros go in front of the first part
                let at = if matches!(b.kind, "let" | "def") {
                    parts.iter().position(|p| p.0 == "part").unwrap_or(parts.len())
                } else {
                    parts.len()
                };
                if at == parts.len()
                    && let Some(p) = parts.last_mut()
                    && !p.2.ends_with('\n')
                {
                    p.2 += nl;
                }
                parts.insert(at, (b.kind.into(), b.name.into(), tidy(&b, true)));
                new += 1;
            }
        }
    }
    if new + set + gone == 0 {
        if !unknown.is_empty() {
            return Err(format!("{}: the file has no part, def or let of this name", unknown.join(", ")));
        }
        return Err("nothing to change: send whole blocks (part, def, let ...) or `drop NAME`".into());
    }
    let mut did = Vec::new();
    for (n, w) in [(set, "changed"), (new, "new"), (gone, "removed")] {
        if n > 0 {
            did.push(format!("{n} {w}"));
        }
    }
    did.append(&mut unknown);
    Ok((parts.into_iter().map(|p| p.2).collect(), did.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHAIR: &str = "# a chair\nmodel chair\nlet h = 0.45\n\ndef leg2(r)\n  cyl r h at 0 h/2 0\n\n# the seat\npart seat mat=oak\n  box 0.4 0.04 0.4 at 0 h 0\n  # soft edge\n  box 0.3 0.01 0.3 at 0 h 0\n\npart legs mat=oak\n  leg2 0.02 at 0.18 0 0.18 mirror xz\n";

    #[test]
    fn blocks_give_back_the_whole_text() {
        for t in [CHAIR, "", "\n\n# only a comment\n", "part a\n  box 1", "def a(x)\nbox x x x\nend\npart b\n  a 1\n"] {
            let all: String = blocks(t).iter().map(|b| b.text).collect();
            assert_eq!(all, t);
        }
        let b = blocks(CHAIR);
        let list = |t| blocks(t).iter().map(|b| format!("{} {}", b.kind, b.name)).collect::<Vec<_>>();
        let names = list(CHAIR);
        assert_eq!(names, ["model chair", "let h", "def leg2", "part seat", "part legs"]);
        assert_eq!(b[3].text.lines().next(), Some("# the seat"));
        assert_eq!(
            list("def a(x)\nlet y = x\nbox y y y\nend\npart b\nbox 1\nsphere 1\npart c\n  a 1\n"),
            ["def a", "part b", "part c"]
        );
    }

    #[test]
    fn a_part_takes_the_place_of_the_old_one() {
        let (t, did) = apply(CHAIR, "part seat mat=walnut\n  cushion 0.4 0.06 0.4 at 0 h 0\n").unwrap();
        assert_eq!(did, "1 changed");
        let want = CHAIR.replace(
            "part seat mat=oak\n  box 0.4 0.04 0.4 at 0 h 0\n  # soft edge\n  box 0.3 0.01 0.3 at 0 h 0\n",
            "part seat mat=walnut\n  cushion 0.4 0.06 0.4 at 0 h 0\n",
        );
        assert_eq!(t, want);
        // the same change again changes nothing more
        assert_eq!(apply(&t, "part seat mat=walnut\n  cushion 0.4 0.06 0.4 at 0 h 0\n").unwrap().0, t);
        // line ends of the file are kept
        let dos = CHAIR.replace('\n', "\r\n");
        let (t, _) = apply(&dos, "let h = 0.5\n").unwrap();
        assert_eq!(t, dos.replace("let h = 0.45", "let h = 0.5"));
    }

    #[test]
    fn a_remark_or_a_wrong_name_does_not_stop_the_rest() {
        let note = "Note: the back is only roughly placed, so it may stand off a little.\n";
        let (t, did) = apply(CHAIR, &format!("{note}part seat mat=walnut\n  box 0.4 0.04 0.4\ndrop table\n")).unwrap();
        assert_eq!(did, "1 changed, no table to drop");
        assert!(t.contains("part seat mat=walnut") && !t.contains("Note:"), "{t}");
        // a remark in the file belongs to nothing and is gone with the block above it
        let old = format!("{CHAIR}\n{note}");
        assert!(!apply(&old, "part legs mat=oak\n  leg2 0.03\n").unwrap().0.contains("Note:"));
    }

    #[test]
    fn new_blocks_and_drop() {
        let (t, did) = apply(
            CHAIR,
            "let w = 0.3\npart back mat=oak\n  box w 0.5 0.03 at 0 0.7 -0.18\ndrop legs leg2\nstyle cartoon\n",
        )
        .unwrap();
        assert_eq!(did, "3 new, 2 removed");
        assert!(!t.contains("legs") && !t.contains("leg2"), "{t}");
        assert!(t.find("let w").unwrap() < t.find("part seat").unwrap(), "values stand in front of the parts:\n{t}");
        assert!(t.ends_with("part back mat=oak\n  box w 0.5 0.03 at 0 0.7 -0.18\nstyle cartoon\n"), "{t}");
        let p = crate::lang::parse("t.forge", &t, &|_| Err(std::io::Error::other("no")), false);
        assert!(p.diags.is_empty(), "{:?}\n{t}", p.diags);
    }

    #[test]
    fn a_loop_is_a_block() {
        let old = "part a\n  box 1 1 1\nfor i=1..3\n  part leg\n    box 0.1 1 0.1 at i 0 0\npart b\n  box 2 2 2\n";
        let (t, _) = apply(old, "for i=1..5\n  part leg\n    cyl 0.1 1 at i 0 0\n").unwrap();
        assert_eq!(
            t,
            old.replace("for i=1..3\n  part leg\n    box 0.1 1 0.1 at", "for i=1..5\n  part leg\n    cyl 0.1 1 at")
        );
        let two = format!("{old}for i=1..2\n  part c\n    box 1 1 i\n");
        assert!(apply(&two, "for i=1..5\n  part leg\n    box 1 1 1\n").unwrap_err().contains("several loops"));
        assert!(apply(&two, "drop leg").is_err(), "a part inside a loop is no block of its own");
    }

    #[test]
    fn mistakes_are_told() {
        assert!(apply(CHAIR, "drop table").unwrap_err().contains("no part, def or let"));
        assert!(apply(CHAIR, "box 1 1 1").unwrap_err().contains("whole blocks"));
        assert!(apply(CHAIR, "# nothing\n").unwrap_err().contains("nothing to change"));
    }
}
