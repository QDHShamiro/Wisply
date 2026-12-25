use std::fs;
use std::path::{Component, Path, PathBuf};

const READ_MAX: u64 = 16 << 20;
const GLOB_MAX: usize = 5_000;
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".venv", "__pycache__", ".next", "dist"];

fn bash_path(path: &str) -> Option<PathBuf> {
    if !cfg!(windows) || !path.starts_with('/') || path.starts_with("//") {
        return None;
    }
    let rest = &path[1..];
    let (head, tail) = rest.split_once('/').unwrap_or((rest, ""));
    if head.len() == 1 && head.chars().all(|c| c.is_ascii_alphabetic()) {
        return Some(PathBuf::from(format!("{}:/{tail}", head.to_ascii_uppercase())));
    }
    (head == "tmp").then(|| std::env::temp_dir().join(tail))
}

pub fn resolve(cwd: &Path, path: &str) -> PathBuf {
    let path = path.trim();
    let raw = match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => user_home().map(|h| h.join(rest)).unwrap_or_else(|| PathBuf::from(path)),
        None => bash_path(path).unwrap_or_else(|| PathBuf::from(path)),
    };
    let full = if raw.is_absolute() { raw } else { cwd.join(raw) };
    let mut out = PathBuf::new();
    for part in full.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

pub fn inside(path: &Path, roots: &[PathBuf]) -> bool {
    let low = |p: &Path| shown(p).to_lowercase();
    let path = low(path);
    roots
        .iter()
        .map(|r| low(r))
        .any(|root| path == root || path.starts_with(&format!("{}/", root.trim_end_matches('/'))))
}

fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path).map_err(|e| format!("cannot read {} ({e})", shown(path)))?;
    if meta.is_dir() {
        return Err(format!("{} is a folder, use glob('{}/*')", shown(path), shown(path)));
    }
    if meta.len() > READ_MAX {
        return Err(format!("{} is over {} MB, read a part with $`head` or $`sed`", shown(path), READ_MAX >> 20));
    }
    fs::read(path).map_err(|e| format!("cannot read {} ({e})", shown(path)))
}

pub fn read(path: &Path) -> Result<String, String> {
    let raw = bytes(path)?;
    Ok(Letters::of(&raw).read(&raw))
}

const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Letters {
    Utf8,
    Utf16 { little: bool },
    Windows,
}

impl Letters {
    fn of(raw: &[u8]) -> Letters {
        if raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff") {
            return Letters::Utf16 { little: raw[0] == 0xff };
        }
        let utf8 =
            raw.utf8_chunks().all(|c| c.invalid().is_empty()) || raw.utf8_chunks().any(|c| !c.valid().is_ascii());
        if utf8 { Letters::Utf8 } else { Letters::Windows }
    }

    fn read(self, raw: &[u8]) -> String {
        if self != Letters::Windows {
            return wisply_squeeze::decode(raw);
        }
        raw.iter()
            .map(|b| match b {
                0x80..=0x9f => WINDOWS_1252[usize::from(b - 0x80)],
                _ => char::from(*b),
            })
            .collect()
    }

    fn write(self, text: &str) -> Result<Vec<u8>, char> {
        match self {
            Letters::Utf8 => Ok(text.as_bytes().to_vec()),
            Letters::Utf16 { little } => {
                Ok(text.encode_utf16().flat_map(|u| if little { u.to_le_bytes() } else { u.to_be_bytes() }).collect())
            }
            Letters::Windows => text
                .chars()
                .map(|c| match WINDOWS_1252.iter().position(|w| *w == c) {
                    Some(at) => Ok(0x80 + at as u8),
                    None => u8::try_from(c).map_err(|_| c),
                })
                .collect(),
        }
    }

    fn width(self) -> usize {
        if matches!(self, Letters::Utf16 { .. }) { 2 } else { 1 }
    }
}

fn places(raw: &[u8], part: &[u8], step: usize) -> Vec<usize> {
    let (mut at, mut found) = (0, Vec::new());
    while at + part.len() <= raw.len() {
        if raw[at..].starts_with(part) {
            found.push(at);
            at += part.len();
        } else {
            at += step;
        }
    }
    found
}

pub fn write(path: &Path, text: &str) -> Result<String, String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make the folder {} ({e})", shown(dir)))?;
    }
    fs::write(path, text).map_err(|e| format!("cannot write {} ({e})", shown(path)))?;
    Ok(shown(path))
}

pub fn edit(path: &Path, from: &str, to: &str, all: bool) -> Result<String, String> {
    if from.is_empty() {
        return Err("edit needs the old text, use write() for a new file".into());
    }
    let raw = bytes(path)?;
    let letters = Letters::of(&raw);
    let crlf = letters.read(&raw).contains("\r\n") && !from.contains("\r\n");
    let lines = |t: &str| if crlf { t.replace("\r\n", "\n").replace('\n', "\r\n") } else { t.to_string() };
    let found = letters.write(&lines(from)).map(|part| (places(&raw, &part, letters.width()), part.len()));
    let (spots, len) = found.unwrap_or_default();
    let count = spots.len();
    if count == 0 {
        return Err(format!("the old text was not found in {}, read() it first", shown(path)));
    }
    if count > 1 && !all {
        return Err(format!(
            "the old text is in {} {count} times, give more of the lines around it or pass {{all: true}}",
            shown(path)
        ));
    }
    let to = letters.write(&lines(to)).map_err(|c| {
        format!(
            "{} is saved in the old Windows letters, which have no '{c}', write() the whole file instead",
            shown(path)
        )
    })?;
    let (mut next, mut done) = (Vec::with_capacity(raw.len() + to.len()), 0);
    for at in spots {
        next.extend_from_slice(&raw[done..at]);
        next.extend_from_slice(&to);
        done = at + len;
    }
    next.extend_from_slice(&raw[done..]);
    fs::write(path, next).map_err(|e| format!("cannot write {} ({e})", shown(path)))?;
    Ok(count.to_string())
}

fn options(segment: &str) -> Vec<String> {
    let (Some(open), Some(close)) = (segment.find('{'), segment.find('}')) else {
        return vec![segment.to_string()];
    };
    if close < open {
        return vec![segment.to_string()];
    }
    let (head, tail) = (&segment[..open], &segment[close + 1..]);
    segment[open + 1..close].split(',').flat_map(|mid| options(&format!("{head}{mid}{tail}"))).collect()
}

fn matches(pattern: &[char], name: &[char]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some('*'), _) => matches(&pattern[1..], name) || (!name.is_empty() && matches(pattern, &name[1..])),
        (Some('?'), Some(_)) => matches(&pattern[1..], &name[1..]),
        (Some(p), Some(n)) if p.eq_ignore_ascii_case(n) => matches(&pattern[1..], &name[1..]),
        _ => false,
    }
}

pub(super) fn fits(segment: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    options(segment).iter().any(|option| matches(&option.chars().collect::<Vec<_>>(), &name))
}

fn walk(dir: &Path, segments: &[&str], out: &mut Vec<PathBuf>) {
    if out.len() >= GLOB_MAX {
        return;
    }
    let Some((first, rest)) = segments.split_first() else { return };
    if *first == "**" {
        walk(dir, rest, out);
        for entry in entries(dir).into_iter().filter(|p| p.is_dir()) {
            walk(&entry, segments, out);
        }
        return;
    }
    let plain = !first.contains(['*', '?', '{']);
    let found = if plain { vec![dir.join(first)] } else { entries(dir) };
    for path in found {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !(plain && path.exists()) && !(!plain && fits(first, &name)) {
            continue;
        }
        if rest.is_empty() {
            if out.len() < GLOB_MAX {
                out.push(path);
            }
        } else if path.is_dir() {
            walk(&path, rest, out);
        }
    }
}

fn entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    let mut list: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .filter(|e| {
            !e.file_type().is_ok_and(|t| t.is_dir()) || !SKIP_DIRS.contains(&e.file_name().to_string_lossy().as_ref())
        })
        .map(|e| e.path())
        .collect();
    list.sort();
    list
}

pub fn glob(cwd: &Path, pattern: &str) -> Result<Vec<String>, String> {
    let pattern = pattern.trim().replace('\\', "/");
    if pattern.is_empty() {
        return Err("glob needs a pattern like 'src/**/*.rs'".into());
    }
    let (root, rest) = split_root(cwd, &pattern);
    let segments: Vec<&str> = rest.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    let mut out = Vec::new();
    walk(&root, &segments, &mut out);
    let base = shown(cwd).trim_end_matches('/').to_string() + "/";
    let relative = !Path::new(&pattern).is_absolute() && !pattern.starts_with('~');
    Ok(out
        .iter()
        .map(|p| {
            let full = shown(p);
            match full.strip_prefix(&base) {
                Some(short) if relative => short.to_string(),
                _ => full,
            }
        })
        .collect())
}

fn split_root(cwd: &Path, pattern: &str) -> (PathBuf, String) {
    let parts: Vec<&str> = pattern.split('/').collect();
    let fixed = parts.iter().take_while(|p| !p.contains(['*', '?', '{'])).count().min(parts.len().saturating_sub(1));
    let head = parts[..fixed].join("/");
    let rest = parts[fixed..].join("/");
    let root = if head.is_empty() && pattern.starts_with('/') {
        PathBuf::from("/")
    } else {
        resolve(cwd, if head.is_empty() { "." } else { &head })
    };
    (root, rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_keeps_the_letters_a_file_is_saved_in() {
        let dir = std::env::temp_dir().join(format!("wisply-letters-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        let wide = |t: &str, little| {
            [&[[0xfe, 0xff], [0xff, 0xfe]][usize::from(little)][..], &Letters::Utf16 { little }.write(t).unwrap()]
                .concat()
        };
        let marked = |t: &str| [b"\xef\xbb\xbf", t.as_bytes()].concat();
        let (old, new) = ("größe = 1\r\nfarbe = rot\r\n", "größe = 2\r\nmaß = 3\r\nfarbe = rot\r\n");
        let cases = [
            (old.as_bytes().to_vec(), new.as_bytes().to_vec()),
            (marked(old), marked(new)),
            (wide(old, true), wide(new, true)),
            (wide(old, false), wide(new, false)),
            (Letters::Windows.write(old).unwrap(), Letters::Windows.write(new).unwrap()),
        ];
        for (before, after) in cases {
            fs::write(&file, &before).unwrap();
            assert_eq!(read(&file).unwrap(), old);
            assert_eq!(edit(&file, "größe = 1\nfarbe", "größe = 2\nmaß = 3\nfarbe", false), Ok("1".into()));
            assert_eq!(fs::read(&file).unwrap(), after);
        }
        fs::write(&file, b"\x80 5, gr\xfc\xdfe").unwrap();
        assert_eq!(read(&file).unwrap(), "€ 5, grüße");
        assert!(edit(&file, "grüße", "你好", false).unwrap_err().contains("no '你'"));
        assert_eq!(fs::read(&file).unwrap(), b"\x80 5, gr\xfc\xdfe");
        fs::write(&file, b"gr\xc3\xbcn \xff rot rot").unwrap();
        assert_eq!(edit(&file, "rot", "blau", true), Ok("2".into()));
        assert_eq!(fs::read(&file).unwrap(), b"gr\xc3\xbcn \xff blau blau");
        let _ = fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn git_bash_paths_become_windows_paths() {
        let cwd = Path::new("E:/work");
        assert_eq!(shown(&resolve(cwd, "/c/Users/x/a.js")), "C:/Users/x/a.js");
        assert_eq!(resolve(cwd, "/tmp/claude/a.js"), resolve(&std::env::temp_dir(), "claude/a.js"));
        assert_eq!(shown(&resolve(cwd, "sub/../a.js")), "E:/work/a.js");
        assert_eq!(shown(&resolve(cwd, "/usr/bin/x")), "E:/usr/bin/x");
    }
}
