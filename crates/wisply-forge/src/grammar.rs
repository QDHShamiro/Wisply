//! What an AI has to read to write `.forge` files: a short core for every model and chapters that are
//! only printed when a task needs them, so nobody pays for the rules of people when building a chair.

/// `wisply-forge grammar`
pub const CORE: &str = include_str!("../grammar.md");

/// `wisply-forge grammar human`: name, other words for it, text.
pub const CHAPTERS: &[(&str, &[&str], &str)] = &[
    ("human", &["people", "person", "man", "woman", "character", "mensch"], include_str!("../grammar/human.md")),
    ("creature", &["animal", "animals", "dragon", "horse", "dinosaur", "tier"], include_str!("../grammar/creature.md")),
    ("motion", &["film", "animation", "joint", "joints", "camera", "clip"], include_str!("../grammar/motion.md")),
    ("nature", &["water", "plants", "weather", "films", "natur"], include_str!("../grammar/nature.md")),
    ("rooms", &["room", "scatter", "house", "street", "city", "raum"], include_str!("../grammar/rooms.md")),
    ("photo", &["photos", "picture", "foto"], include_str!("../grammar/photo.md")),
    ("export", &["exports", "lod", "collider", "viewer", "variants"], include_str!("../grammar/export.md")),
    ("prove", &["print", "strength", "load", "stand", "stress", "druck"], include_str!("../grammar/prove.md")),
];

/// The core without words, else the asked chapters (`all` = everything).
pub fn text<S: AsRef<str>>(words: &[S]) -> Result<String, String> {
    if words.is_empty() {
        return Ok(CORE.into());
    }
    let mut out = String::new();
    let mut add = |t: &str| {
        if !out.contains(t) {
            out += t;
        }
    };
    for w in words {
        let w = w.as_ref().to_ascii_lowercase();
        if w == "all" {
            add(CORE);
            CHAPTERS.iter().for_each(|c| add(c.2));
            continue;
        }
        let hit = CHAPTERS.iter().find(|c| c.0 == w || c.1.contains(&w.as_str()));
        let Some(c) = hit else {
            let names: Vec<&str> = CHAPTERS.iter().map(|c| c.0).collect();
            return Err(format!("no chapter '{w}' | hint: {} (without a word: the core)", names.join(" ")));
        };
        add(c.2);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapters_come_only_when_asked() {
        assert_eq!(text::<&str>(&[]).unwrap(), CORE);
        assert!(CORE.contains("Chapters") && !CORE.contains("photo.png@"));
        for c in CHAPTERS {
            assert!(CORE.contains(&format!("`{}`", c.0)) || CORE.contains(&format!("grammar {}`", c.0)), "{}", c.0);
        }
        let two = text(&["human", "film", "person"]).unwrap();
        assert!(two.contains("photo.png@") && two.contains("joint door hinge") && !two.contains("## Shapes"));
        assert_eq!(two.matches("photo.png@").count(), 1, "a chapter is printed once");
        assert!(text(&["cooking"]).unwrap_err().contains("human creature motion"));
        // every task pays for the core, so it stays short; a chapter is about one screen
        assert!(CORE.len() < 7_700, "{}", CORE.len());
        for c in CHAPTERS {
            assert!(c.2.len() < 1_800, "{} {}", c.0, c.2.len());
        }
    }
}
