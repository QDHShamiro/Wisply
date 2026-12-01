use std::collections::{HashMap, HashSet, VecDeque};

use super::ask::{place, syms};
use super::impact::family;
use super::index::Index;

const DEPTH: usize = 8;
/// A call to a name defined in this many files or more (`new`, `run`, `get`) is a guess, so it is not followed.
const COMMON: usize = 5;

/// One function: its lower-case name and the file that defines it.
type Node = (String, String);

struct Hop {
    from: Node,
    to: Node,
    caller: String,
    callee: String,
    path: String,
    line: i64,
}

/// `Type.method`, `Type::method` and `name()` all mean the last name.
fn key(raw: &str) -> String {
    let bare = raw.trim().trim_end_matches("()");
    let last = bare.rsplit("::").next().unwrap_or(bare);
    last.rsplit('.').next().unwrap_or(last).to_lowercase()
}

struct Graph {
    next: HashMap<Node, Vec<Hop>>,
    defs: HashMap<String, Vec<String>>,
}

impl Graph {
    fn walk(&self, from: &str, to: &str) -> Option<Vec<&Hop>> {
        let starts: Vec<Node> =
            self.defs.get(from).into_iter().flatten().map(|p| (from.to_string(), p.clone())).collect();
        let mut came: HashMap<&Node, &Hop> = HashMap::new();
        let mut seen: HashSet<&Node> = starts.iter().collect();
        let mut queue: VecDeque<(&Node, usize)> = starts.iter().map(|n| (n, 0)).collect();
        while let Some((node, depth)) = queue.pop_front() {
            if node.0 == to {
                let mut hops = Vec::new();
                let mut at = node;
                while let Some(hop) = came.get(at) {
                    hops.push(*hop);
                    at = &hop.from;
                }
                hops.reverse();
                return Some(hops);
            }
            if depth == DEPTH {
                continue;
            }
            for hop in self.next.get(node).into_iter().flatten() {
                if seen.insert(&hop.to) {
                    came.insert(&hop.to, hop);
                    queue.push_back((&hop.to, depth + 1));
                }
            }
        }
        None
    }
}

impl Hop {
    fn line(&self) -> String {
        format!("  {}:{} {} calls {}", self.path, self.line, self.caller, self.callee)
    }
}

impl Index {
    /// Calls by name, tied to files: a name defined in the calling file means that one, a name defined
    /// in a few files means each of them, a name defined almost everywhere is left out.
    fn graph(&self, langs: &HashSet<String>, to: &str) -> rusqlite::Result<Graph> {
        let mut q = self.db.prepare("select path, lang from files")?;
        let lang_of: HashMap<String, String> = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, family(&r.get::<_, String>(1)?).to_string())))?
            .collect::<Result<_, _>>()?;
        let ours = |p: &str| lang_of.get(p).is_some_and(|l| langs.contains(l));
        let mut defs: HashMap<String, Vec<String>> = HashMap::new();
        let mut q = self.db.prepare("select distinct low, path from symbols order by path")?;
        for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            let (low, path) = row?;
            if ours(&path) {
                defs.entry(low).or_default().push(path);
            }
        }
        let mut q = self.db.prepare(
            "select caller, name, low, path, line from refs where caller is not null and caller != '' order by path, line",
        )?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get(3)?, r.get(4)?))
        })?;
        let mut next: HashMap<Node, Vec<Hop>> = HashMap::new();
        let mut have: HashSet<(Node, Node)> = HashSet::new();
        let outside = [String::new()];
        for row in rows {
            let (caller, callee, low, path, line): (String, String, String, String, i64) = row?;
            let from = (caller.to_lowercase(), path.clone());
            if !ours(&path) || from.0 == low {
                continue;
            }
            let places: &[String] = match defs.get(&low) {
                Some(all) if all.contains(&path) => std::slice::from_ref(&path),
                Some(all) if all.len() < COMMON => all,
                None if low == to => &outside,
                _ => continue,
            };
            for p in places {
                let target = (low.clone(), p.clone());
                if have.insert((from.clone(), target.clone())) {
                    let hop = Hop {
                        from: from.clone(),
                        to: target,
                        caller: caller.clone(),
                        callee: callee.clone(),
                        path: path.clone(),
                        line,
                    };
                    next.entry(from.clone()).or_default().push(hop);
                }
            }
        }
        Ok(Graph { next, defs })
    }

    fn known(&self, low: &str) -> rusqlite::Result<bool> {
        self.db.query_row(
            "select exists(select 1 from symbols where low = ?1) or exists(select 1 from refs where low = ?1)",
            [low],
            |r| r.get(0),
        )
    }

    /// The shortest chain of calls from one function to another, followed by name.
    pub fn path(&self, from: &str, to: &str) -> rusqlite::Result<String> {
        let (a, b) = (key(from), key(to));
        for (raw, low) in [(from, &a), (to, &b)] {
            if !self.known(low)? {
                return Ok(format!(
                    "nothing named \"{raw}\" in {} (wisply code \"<what it does>\" searches by meaning)",
                    self.name()
                ));
            }
        }
        let mut q = self
            .db
            .prepare("select distinct f.lang from symbols s join files f on f.path = s.path where s.low in (?1, ?2)")?;
        let langs: HashSet<String> = q
            .query_map([&a, &b], |r| r.get::<_, String>(0))?
            .filter_map(Result::ok)
            .map(|l| family(&l).to_string())
            .collect();
        let graph = self.graph(&langs, &b)?;
        let target = syms(&self.db, "select * from symbols where low = ?1 order by path limit 1", [&b])?;
        let defined = target.first().map(|s| format!("\n{} is at\n{}", s.name, place(s))).unwrap_or_default();
        let calls = |n: usize| if n == 1 { "1 call".to_string() } else { format!("{n} calls") };
        if let Some(hops) = graph.walk(&a, &b) {
            let mut lines = vec![format!("{from} reaches {to} in {} (matched by name):", calls(hops.len()))];
            lines.extend(hops.iter().map(|h| h.line()));
            return Ok(lines.join("\n") + &defined);
        }
        if let Some(hops) = graph.walk(&b, &a) {
            let mut lines =
                vec![format!("{from} does not call into {to}, but {to} reaches {from} in {}:", calls(hops.len()))];
            lines.extend(hops.iter().map(|h| h.line()));
            return Ok(lines.join("\n"));
        }
        Ok(format!(
            "no call path between {from} and {to} (searched {DEPTH} calls deep both ways, by name; names defined in {COMMON} or more files, like new or run, are not followed). wisply code callers {to} shows who calls it."
        ))
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;

    use super::*;

    fn index(tag: &str) -> Index {
        let dir = std::env::temp_dir().join(format!("code-path-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("proj");
        std::fs::create_dir_all(&root).unwrap();
        Index::open(&dir, &root).unwrap()
    }

    fn def(ix: &Index, name: &str, path: &str, line: i64) {
        ix.db
            .execute(
                "insert into symbols(path, name, low, kind, line, end_line, parent, sig) values (?1, ?2, ?3, 'function', ?4, ?4, '', '')",
                params![path, name, name.to_lowercase(), line],
            )
            .unwrap();
        ix.db
            .execute("insert or ignore into files(path, mtime, lang, lines) values (?1, 0, 'rust', 99)", [path])
            .unwrap();
    }

    fn call(ix: &Index, path: &str, line: i64, caller: &str, name: &str) {
        ix.db
            .execute(
                "insert into refs(path, name, low, line, caller) values (?1, ?2, ?3, ?4, ?5)",
                params![path, name, name.to_lowercase(), line, caller],
            )
            .unwrap();
    }

    fn chain(tag: &str) -> Index {
        let ix = index(tag);
        def(&ix, "main", "src/main.rs", 1);
        def(&ix, "run", "src/app.rs", 10);
        def(&ix, "load", "src/store.rs", 20);
        def(&ix, "parse", "src/store.rs", 40);
        call(&ix, "src/main.rs", 3, "main", "run");
        call(&ix, "src/app.rs", 12, "run", "load");
        call(&ix, "src/app.rs", 14, "run", "println");
        call(&ix, "src/store.rs", 25, "load", "parse");
        call(&ix, "src/store.rs", 26, "load", "parse");
        ix
    }

    #[test]
    fn the_shortest_chain_shows_every_call_with_file_and_line() {
        let out = chain("chain").path("main", "Store::parse").unwrap();
        let rows: Vec<&str> = out.lines().collect();
        assert_eq!(rows[0], "main reaches Store::parse in 3 calls (matched by name):", "{out}");
        assert_eq!(
            rows[1..4],
            ["  src/main.rs:3 main calls run", "  src/app.rs:12 run calls load", "  src/store.rs:25 load calls parse"]
        );
        assert!(out.ends_with("src/store.rs:40 function parse"), "{out}");
    }

    #[test]
    fn the_other_way_round_is_told_and_unknown_names_are_named() {
        let ix = chain("back");
        let back = ix.path("parse", "main").unwrap();
        assert!(back.starts_with("parse does not call into main, but main reaches parse in 3 calls:"), "{back}");
        assert!(ix.path("main", "nothing_like_this").unwrap().starts_with("nothing named \"nothing_like_this\""));
        let none = ix.path("println", "parse").unwrap();
        assert!(none.starts_with("no call path between println and parse"), "{none}");
    }

    #[test]
    fn names_defined_everywhere_are_not_walked_through() {
        let ix = index("common");
        def(&ix, "start", "src/a.rs", 1);
        def(&ix, "target", "src/z.rs", 1);
        for i in 0..6 {
            def(&ix, "new", &format!("src/n{i}.rs"), 1);
        }
        call(&ix, "src/a.rs", 2, "start", "new");
        call(&ix, "src/n3.rs", 2, "new", "target");
        assert!(ix.path("start", "target").unwrap().starts_with("no call path"), "a path through `new` is a guess");
        def(&ix, "middle", "src/m.rs", 1);
        call(&ix, "src/a.rs", 3, "start", "middle");
        call(&ix, "src/m.rs", 2, "middle", "target");
        assert!(ix.path("start", "target").unwrap().contains("in 2 calls"));
    }
}
