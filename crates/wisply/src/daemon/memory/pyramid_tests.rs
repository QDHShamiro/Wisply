use super::*;

#[test]
fn goal_check_and_decisions_are_split_from_one_line() {
    let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        agreed("More preorders | 3 test orders go through | Stripe | no login", None, None),
        s("More preorders", "3 test orders go through", "Stripe; no login")
    );
    assert_eq!(agreed("More preorders", None, None), s("More preorders", "", ""));
    assert_eq!(agreed("", Some(" Goal "), Some("Check")), s("Goal", "Check", ""));
    assert_eq!(agreed("cargo test | dark theme", Some("Goal"), None), s("Goal", "cargo test", "dark theme"));
    assert_eq!(agreed("Goal | | ", None, None), s("Goal", "", ""));
}

#[test]
fn examples_are_kept_as_link_file_or_text() {
    let link = described("", "https://example.com/shop", "clean layout");
    assert_eq!(
        link,
        ("clean layout: https://example.com/shop".to_string(), "link: https://example.com/shop".to_string())
    );
    assert_eq!(described("", "http://x.y", "").0, "http://x.y");

    let dir = std::env::temp_dir().join(format!("wisply-pyramid-example-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("hero.html"), "<h1>").expect("file");
    let full = dir.join("hero.html").to_string_lossy().replace('\\', "/");
    let file = described(&dir.to_string_lossy(), "hero.html", "big photo on top");
    assert_eq!(file, (format!("big photo on top: {full}"), format!("file: {full}")));
    assert_eq!(described("", &full, "").1, format!("file: {full}"));
    let _ = std::fs::remove_dir_all(&dir);

    let text = described("", "A dark landing page with big photos. Order button on top.", "it sells");
    assert_eq!(text.0, "A dark landing page with big photos.");
    assert_eq!(text.1, "A dark landing page with big photos. Order button on top.\nwhy: it sells");
    assert_eq!(described("", "Short and clear", ""), ("Short and clear".to_string(), String::new()));
    assert_eq!(described("", "missing/file.html", "").1, "", "a path that does not exist is text");
}

#[test]
fn praise_is_short_and_without_a_but() {
    for said in
        ["perfekt", "Wow, das ist perfekt!", "sieht super aus", "Danke, genau so", "looks great", "mega geil", "top"]
    {
        assert!(praise(said), "praise: {said}");
    }
    let long = format!("perfekt {}", "und ".repeat(30));
    for said in [
        "perfekt, aber der Button fehlt",
        "Ist das perfekt?",
        "perfekt, jetzt bau mir noch einen Shop für die Seite",
        "nicht perfekt",
        "Fix den Bug",
        "",
        long.as_str(),
        "super, but the colors are wrong",
    ] {
        assert!(!praise(said), "no praise: {said}");
    }
}

#[test]
fn answers_become_notes_but_approvals_do_not() {
    let note = |q: &str| known_answer(q).map(|(title, body)| (title, body.is_empty()));
    assert_eq!(
        note("Which queue? -> The new worker queue"),
        Some(("Which queue? -> The new worker queue".to_string(), true))
    );
    assert_eq!(note("Welche Farbe? -> Grün (Empfohlen)"), Some(("Welche Farbe? -> Grün".to_string(), true)));
    assert_eq!(note("Mobile first? -> Ja (Recommended)"), Some(("Mobile first? -> Ja".to_string(), true)));
    for line in [
        "Approvst du die Liste? -> Alles approved (Empfohlen)",
        "Soll ich loslegen? -> Ja",
        "Shall I proceed with the plan? -> Yes",
        "Passt das so? -> Ja",
        "no arrow here",
        "Frage? -> (Empfohlen)",
        " -> x",
    ] {
        assert_eq!(known_answer(line), None, "skipped: {line}");
    }
    let long = format!("Welche Seiten soll der Shop haben? -> {}", "Startseite, Menü, Bestellung, Kontakt, ".repeat(6));
    let (title, body) = known_answer(&long).expect("long answer");
    assert!(title.chars().count() <= TITLE_MAX && title.ends_with('…'));
    assert_eq!(body, long.trim());
}
