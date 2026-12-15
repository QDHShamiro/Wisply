//! How the job guard reads a shell line: the pieces that each start a command, their words without quotes,
//! and what is no argument (assignments, counts, redirections).

/// The pieces of a command line that each start a command. Quotes do not protect a separator here on
/// purpose: `bash -c "a; rm b"` must show `rm` as a head.
pub(super) fn segments(line: &str) -> Vec<String> {
    line.split([';', '&', '|', '\n', '\r', '(', ')', '`'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub(super) fn words(segment: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote, mut quoted) = (Vec::new(), String::new(), None::<char>, false);
    for c in segment.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                quoted = true;
            }
            None if c.is_whitespace() => {
                if !cur.is_empty() || quoted {
                    out.push(std::mem::take(&mut cur));
                }
                quoted = false;
            }
            None => cur.push(c),
        }
    }
    if !cur.is_empty() || quoted {
        out.push(cur);
    }
    out
}

pub(super) fn head_name(word: &str) -> String {
    let base = word.rsplit(['/', '\\']).next().unwrap_or(word).to_lowercase();
    [".exe", ".cmd", ".bat", ".ps1"].iter().find_map(|ext| base.strip_suffix(ext).map(String::from)).unwrap_or(base)
}

pub(super) fn is_assign(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

pub(super) fn is_count(word: &str) -> bool {
    let digits = word.trim_end_matches(['s', 'm', 'h', 'd']);
    !digits.is_empty() && digits.parse::<f64>().is_ok()
}

/// The words without shell redirections: `2>/dev/null` or `> out.txt` are no arguments of the command.
pub(super) fn unredirected(words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut target = false;
    for word in words {
        if std::mem::take(&mut target) {
            continue;
        }
        let op = word.trim_start_matches(|c: char| c.is_ascii_digit());
        if op.starts_with(['<', '>']) {
            target = op.trim_start_matches(['<', '>']).is_empty();
            continue;
        }
        out.push(word.clone());
    }
    out
}
