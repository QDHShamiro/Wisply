//! One command line as words, and one text of several commands as its steps.
//!
//! The lines come from AIs, through JSON, a shell or a script, so the backslashes in front of inner quotes are there,
//! gone or doubled. Several readings are tried, and the first one that leaves no quote open wins.

/// How `\"` and `'` are read.
#[derive(Clone, Copy, PartialEq)]
enum Reading {
    /// `\"` is a quote inside the text, except right before a space, a `;` or the end: there it closes a Windows path
    /// ("C:\x\").
    Near,
    /// Every `\"` inside quotes belongs to the text.
    All,
    /// A backslash is only a backslash.
    Off,
    /// Like `Off`, and an apostrophe inside a word is only an apostrophe (it's).
    Word,
}

#[derive(Clone, Copy, PartialEq)]
enum At {
    Bare,
    Quoted,
    /// A quote that starts or ends a quoted part.
    Mark,
}

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// Goes through a line and says for every character that counts where it stands. False when a quote stays open.
fn walk(line: &str, how: Reading, mut each: impl FnMut(usize, char, At)) -> bool {
    let escapes = matches!(how, Reading::Near | Reading::All);
    // The quote that is open, and whether it was written as `\"`: then only `\"` closes it.
    let mut open: Option<(char, bool)> = None;
    let mut inner = false;
    let mut before = ' ';
    let mut chars = line.char_indices();
    while let Some((i, ch)) = chars.next() {
        let pair = escapes && ch == '\\' && line[i + 1..].starts_with('"');
        match open {
            Some(('"', true)) if pair => {
                chars.next();
                open = None;
                each(i + 1, '"', At::Mark);
            }
            Some(('"', false)) if pair => {
                let rest = &line[i + 2..];
                inner |= how == Reading::All || !(rest.is_empty() || rest.starts_with(SPACE) || rest.starts_with(';'));
                if inner {
                    chars.next();
                    each(i + 1, '"', At::Quoted);
                } else {
                    each(i, ch, At::Quoted);
                }
            }
            Some((q, false)) if ch == q => {
                open = None;
                inner = false;
                each(i, ch, At::Mark);
            }
            Some(_) => each(i, ch, At::Quoted),
            None if pair => {
                chars.next();
                open = Some(('"', true));
                each(i + 1, '"', At::Mark);
            }
            None if ch == '"' || (ch == '\'' && !(how == Reading::Word && before.is_alphanumeric())) => {
                open = Some((ch, false));
                each(i, ch, At::Mark);
            }
            None => each(i, ch, At::Bare),
        }
        before = ch;
    }
    open.is_none()
}

fn reading(line: &str) -> Option<Reading> {
    [Reading::Near, Reading::All, Reading::Off, Reading::Word].into_iter().find(|how| walk(line, *how, |_, _, _| ()))
}

/// The words of one command line, split like a POSIX shell does it. A backslash only counts in front of a double quote.
pub fn words(line: &str) -> Result<Vec<String>, String> {
    let how = reading(line).ok_or("No closing quotation")?;
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut started = false;
    walk(line, how, |_, ch, at| match at {
        At::Bare if SPACE.contains(&ch) => {
            if started {
                out.push(std::mem::take(&mut cur));
                started = false;
            }
        }
        At::Mark => started = true,
        _ => {
            cur.push(ch);
            started = true;
        }
    });
    if started {
        out.push(cur);
    }
    Ok(out)
}

/// The steps of a text with several commands: cut at every `;` and new line outside of quotes, and at `&&` when a
/// command follows, so that `a && b` in a text stays one value.
pub fn steps(text: &str, is_command: impl Fn(&str) -> bool) -> Vec<String> {
    let mut cuts = Vec::new();
    walk(text, reading(text).unwrap_or(Reading::Off), |i, ch, at| match ch {
        _ if at != At::Bare => (),
        ';' | '\n' => cuts.push((i, i + 1)),
        '&' if text[i..].starts_with("&& ") && text[..i].ends_with([' ', '\t', '"', '\'']) => {
            let next = own(&text[i + 2..]);
            if is_command(next.split([' ', '\t', '\r', '\n', ';']).next().unwrap_or_default()) {
                cuts.push((i, i + 2));
            }
        }
        _ => (),
    });
    cuts.push((text.len(), text.len()));
    let mut from = 0;
    let mut out = Vec::new();
    for (at, next) in cuts {
        let step = text[from..at].trim();
        if !step.is_empty() {
            out.push(step.to_string());
        }
        from = next;
    }
    out
}

/// A command without the program's own name in front: `wisply snap` means `snap` where only commands can stand.
pub fn own(command: &str) -> &str {
    let command = command.trim_start();
    ["wisply", "lighting"]
        .iter()
        .find_map(|name| command.strip_prefix(name).filter(|rest| rest.starts_with(SPACE)))
        .map_or(command, str::trim_start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(line: &str) -> Vec<String> {
        words(line).unwrap()
    }

    fn s(text: &str) -> Vec<String> {
        steps(text, |name| matches!(name, "click" | "snap" | "text"))
    }

    #[test]
    fn splits_like_python_shlex_posix_without_escapes() {
        assert_eq!(w("snap -f price"), ["snap", "-f", "price"]);
        assert_eq!(w(r#"fill "Email=a@b.c" --submit"#), ["fill", "Email=a@b.c", "--submit"]);
        assert_eq!(w(r#"click "Sign in""#), ["click", "Sign in"]);
        assert_eq!(w(r#"a "" b"#), ["a", "", "b"]);
        assert_eq!(w(r#"x"y z"w 'it''s'"#), ["xy zw", "its"]);
        assert_eq!(w(r"type e3 C:\Users\x"), ["type", "e3", r"C:\Users\x"]);
        assert_eq!(w(r#"say 'he said "hi"'"#), ["say", r#"he said "hi""#]);
        assert_eq!(w(" \t\r\nsnap\n"), ["snap"]);
        assert_eq!(w("type e3 Grüße 😀"), ["type", "e3", "Grüße", "😀"]);
        assert!(w("").is_empty());
        assert_eq!(words(r#"click "Sign in"#), Err("No closing quotation".to_string()));
    }

    #[test]
    fn a_quote_inside_quotes_needs_a_backslash_and_loses_it() {
        assert_eq!(w(r#"type e5 "say \"hi\" now""#), ["type", "e5", r#"say "hi" now"#]);
        assert_eq!(w(r#"type e5 "5\" wide""#), ["type", "e5", r#"5" wide"#]);
        assert_eq!(
            w(r#"do "fill \"Name=Lena Vogt\"; click \"Save all\"" --quiet"#),
            ["do", r#"fill "Name=Lena Vogt"; click "Save all""#, "--quiet"]
        );
        // Escaped once too often on the way through JSON.
        assert_eq!(
            w(r#"fill \"Name=Lena Vogt\" \"Plan=Team\" --submit"#),
            ["fill", "Name=Lena Vogt", "Plan=Team", "--submit"]
        );
        assert_eq!(w(r#"js 'f("a\"b")'"#), ["js", r#"f("a\"b")"#]);
    }

    #[test]
    fn a_folder_that_ends_in_a_backslash_closes_its_quotes() {
        assert_eq!(w(r#"upload "C:\x\""#), ["upload", r"C:\x\"]);
        assert_eq!(w(r#"copy "C:\x y\" "D:\y\" now"#), ["copy", r"C:\x y\", r"D:\y\", "now"]);
        assert_eq!(w(r#"open C:\dir\"my file""#), ["open", r"C:\dir\my file"]);
    }

    #[test]
    fn an_apostrophe_in_a_word_does_not_open_a_quote_that_never_ends() {
        assert_eq!(w("fill Name=O'Brien"), ["fill", "Name=O'Brien"]);
        assert_eq!(s("type e5 it's fine; click Save"), ["type e5 it's fine", "click Save"]);
    }

    #[test]
    fn steps_end_at_a_semicolon_a_new_line_and_before_a_chained_command() {
        assert_eq!(s("click e3; type e4 \"a;b\"\npress Enter;;"), ["click e3", "type e4 \"a;b\"", "press Enter"]);
        assert_eq!(s("  ; \n"), Vec::<String>::new());
        assert_eq!(s("type e1 'it''s; ok'"), ["type e1 'it''s; ok'"]);
        assert_eq!(s(r#"fill "A=b" && wisply click "X" && snap"#), [r#"fill "A=b""#, r#"wisply click "X""#, "snap"]);
        assert_eq!(s("type e1 salt && pepper"), ["type e1 salt && pepper"]);
        assert_eq!(s(r#"type e1 "say \"a; b\" now"; snap"#), [r#"type e1 "say \"a; b\" now""#, "snap"]);
        assert_eq!(s(r#"upload "C:\x\"; snap"#), [r#"upload "C:\x\""#, "snap"]);
        assert_eq!(s("type e1 \"open end; snap"), ["type e1 \"open end; snap"]);
    }

    #[test]
    fn the_programs_own_name_in_front_is_dropped() {
        assert_eq!(own(" wisply  click X"), "click X");
        assert_eq!(own("lighting snap"), "snap");
        assert_eq!((own("wisply"), own("wisplyx snap")), ("wisply", "wisplyx snap"));
    }
}
