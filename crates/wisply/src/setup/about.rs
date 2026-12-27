use std::path::Path;

use super::answers::Answers;
use super::claude;

const OPEN: &str = "<!-- wisply:about: setup wrote this part from your answers, change it as you like -->";
const CLOSE: &str = "<!-- /wisply:about -->";
const HEAD: &str = "## About me";

/// The lines around the part; they are no rule of the user about Wisply.
pub fn marker(line: &str) -> bool {
    [OPEN, CLOSE].contains(&line.trim())
}

fn or(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} or {last}", most.join(", ")),
    }
}

fn worded(items: &[String], words: &[(&str, &str)]) -> Vec<String> {
    items.iter().filter(|item| *item != "none").map(|item| sentence(item, words)).collect()
}

/// The fixed sentence for a value, or the user's own words as they are.
fn sentence(value: &str, fixed: &[(&str, &str)]) -> String {
    fixed.iter().find(|(name, _)| *name == value).map_or(value, |(_, text)| *text).to_string()
}

/// What the answers say about the user, as rules an AI reads in each session.
pub fn lines(a: &Answers) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(name) = a.one("name").filter(|n| *n != "none") {
        out.push(format!("Call me {name}."));
    }
    out.extend(a.one("language").map(|language| match language {
        "same" => "Answer in the language I write in.".to_string(),
        _ => format!("Answer in {language}. Code, commits and file names keep the language of the project."),
    }));
    out.extend(a.one("style").map(|v| {
        sentence(
            v,
            &[
                ("short", "Keep answers short: the result first, then only what I have to decide or check."),
                ("normal", "The result first, then the reason in a few sentences."),
                ("detailed", "The result first, then explain in detail how it works and why."),
            ],
        )
    }));
    out.extend(a.one("level").map(|v| {
        sentence(
            v,
            &[
                (
                    "new",
                    "I am new to computers and code: everyday words, explain a technical word once, and do it for me \
                     instead of telling me how.",
                ),
                ("some", "I know the basics: explain only what is unusual."),
                ("pro", "I am experienced: skip the basics, name files, commands and trade-offs."),
            ],
        )
    }));
    let work = worded(
        a.many("work"),
        &[
            ("code", "programs and websites"),
            ("office", "documents, school and work"),
            ("games", "games and 3D"),
            ("daily", "everyday things like research, mails and shopping"),
        ],
    );
    if !work.is_empty() {
        out.push(format!("I use you for: {}.", work.join("; ")));
    }
    let first = worded(
        a.many("ask_first"),
        &[
            ("delete", "delete files"),
            ("pay", "spend money"),
            ("send", "send messages in my name"),
            ("publish", "publish or push anything"),
        ],
    );
    if !first.is_empty() {
        out.push(format!("Always ask me before you {}.", or(&first)));
    }
    out.extend(a.one("check").map(|v| {
        sentence(
            v,
            &[
                ("prove", "Before you say something is done, run or test it and say how you checked it."),
                ("tell", "Keep checks short: say what is done and what I should look at myself."),
            ],
        )
    }));
    out.into_iter().map(|line| format!("- {line}")).collect()
}

/// Where the part stands in the text, markers included.
fn place(text: &str) -> Result<Option<(usize, usize)>, &'static str> {
    let Some(start) = text.find(OPEN) else { return Ok(None) };
    let end = text[start..].find(CLOSE).ok_or("the line that ends the part about you is gone, left alone")?;
    Ok(Some((start, start + end + CLOSE.len())))
}

/// Writes the part about the user into the file, at its end or in its old place. Every byte around it stays, and so do
/// lines the user added inside it; `before` are the lines the answers gave the last time.
pub fn put(file: &Path, new: &[String], before: &[String]) -> Result<bool, String> {
    if new.is_empty() {
        return Ok(false);
    }
    let text = claude::read(file)?;
    let eol = claude::eol(&text);
    let at = place(&text).map_err(|why| format!("{}: {why}", file.display()))?;
    let inside = at.map_or("", |(start, end)| &text[start..end]);
    let ours =
        |line: &&str| marker(line) || line.is_empty() || *line == HEAD || new.iter().chain(before).any(|l| l == line);
    let own = inside.lines().map(str::trim_end).filter(|line| !ours(line));
    let part: Vec<&str> =
        [OPEN, HEAD].into_iter().chain(new.iter().map(String::as_str)).chain(own).chain([CLOSE]).collect();
    let part = part.join(eol);
    let out = match at {
        Some((start, end)) => format!("{}{part}{}", &text[..start], &text[end..]),
        None if text.trim().is_empty() => format!("{part}{eol}"),
        None => {
            let gap = if text.ends_with('\n') { "" } else { eol };
            format!("{text}{gap}{eol}{part}{eol}")
        }
    };
    if out == text {
        return Ok(false);
    }
    claude::save(file, &out)?;
    Ok(true)
}

/// Uninstall leaves what the user said about themselves and takes only the marker lines out.
pub fn release(file: &Path) -> Result<bool, String> {
    let text = claude::read(file)?;
    let kept: String = text.split_inclusive('\n').filter(|line| !marker(line)).collect();
    if kept == text {
        return Ok(false);
    }
    claude::save(file, &kept)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn said(words: &[&str]) -> Answers {
        Answers::read(&words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>()).unwrap()
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-about-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn each_answer_is_one_line_and_own_words_stay() {
        let got = lines(&said(&[
            "name=Max",
            "language=German",
            "style=short",
            "level=new",
            "work=code,daily,my band",
            "ask_first=delete,pay,call anyone",
            "check=prove",
        ]));
        assert_eq!(got.len(), 7, "{got:?}");
        assert_eq!(got[0], "- Call me Max.");
        assert!(got[1].starts_with("- Answer in German. "), "{}", got[1]);
        assert!(got[4].ends_with("; my band."), "{}", got[4]);
        assert_eq!(got[5], "- Always ask me before you delete files, spend money or call anyone.");
        assert!(lines(&said(&["name=none", "ask_first=none", "rights=auto"])).is_empty());
        assert_eq!(lines(&said(&["style=only tables"])), ["- only tables"]);
        assert_eq!(lines(&said(&["language=same"])), ["- Answer in the language I write in."]);
    }

    #[test]
    fn the_part_is_added_once_and_everything_around_it_stays_byte_for_byte() {
        let dir = scratch("put");
        let file = dir.join("CLAUDE.md");
        let own = "# Me\r\n- be short  \n\n\n- mixed ends\r\n- no end";
        fs::write(&file, own).unwrap();
        let (one, two) = (lines(&said(&["name=Max", "style=short"])), lines(&said(&["name=Mia", "style=short"])));
        assert!(put(&file, &one, &[]).unwrap() && !put(&file, &one, &one).unwrap());
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(own) && text.contains("- Call me Max.\r\n"), "{text}");
        let more = text.replace("- Call me Max.\r\n", "- Call me Max.\r\n- I like tea\r\n") + "- after it\n";
        fs::write(&file, &more).unwrap();
        assert!(put(&file, &two, &one).unwrap());
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(own) && text.ends_with("- after it\n"), "{text}");
        assert!(text.contains("- Call me Mia.") && !text.contains("Max") && text.contains("- I like tea"), "{text}");
        assert_eq!(text.matches(HEAD).count(), 1);
        assert!(release(&file).unwrap() && !release(&file).unwrap());
        let text = fs::read_to_string(&file).unwrap();
        assert!(!text.contains("wisply:about") && text.contains(HEAD) && text.contains("- I like tea"), "{text}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_part_without_its_end_is_left_alone_and_no_answers_write_nothing() {
        let dir = scratch("broken");
        let file = dir.join("CLAUDE.md");
        assert!(!put(&file, &[], &[]).unwrap() && !file.exists());
        let broken = format!("{OPEN}\n{HEAD}\n- mine\n");
        fs::write(&file, &broken).unwrap();
        assert!(put(&file, &lines(&said(&["name=Max"])), &[]).unwrap_err().contains("left alone"));
        assert_eq!(fs::read_to_string(&file).unwrap(), broken);
        let _ = fs::remove_dir_all(&dir);
    }
}
