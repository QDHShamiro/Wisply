use std::fs;

use super::*;
use crate::PIN_MAX;

fn open(tag: &str) -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("ltm-tidy-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    (Store::open(&dir).unwrap(), dir)
}

fn new<'a>(project: &'a str, kind: &'a str, title: &'a str, source: &'a str) -> NewNote<'a> {
    NewNote { project, kind, title, body: "", source, session: "" }
}

fn age(s: &Store, id: i64, days: f64) {
    let t = now() - days * 86_400.0;
    s.db.execute("update notes set updated = ?2, created = ?2 where id = ?1", params![id, t]).unwrap();
}

#[test]
fn hashes_ignore_case_and_spacing() {
    assert_eq!(note_hash("Use  PNPM", ""), note_hash("use pnpm", ""));
    assert_ne!(note_hash("use pnpm", ""), note_hash("use npm", ""));
}

#[test]
fn the_same_text_is_kept_once_per_project() {
    let (mut s, dir) = open("dup");
    let first = s.add_unique(&new("web", "fact", "Use pnpm here", "user")).unwrap().unwrap();
    let Kept::New(id) = first else { panic!("{first:?}") };
    assert_eq!(s.add_unique(&new("web", "fact", "use  PNPM here", "user")).unwrap(), Some(Kept::Same(id)));
    assert!(matches!(s.add_unique(&new("api", "fact", "Use pnpm here", "user")).unwrap(), Some(Kept::New(_))));
    assert_eq!(s.add_unique(&new("web", "fact", "  ", "user")).unwrap(), None);
    s.db.execute("update notes set title = 'Use yarn here' where id = ?1", [id]).unwrap();
    assert!(matches!(s.add_unique(&new("web", "fact", "Use pnpm here", "user")).unwrap(), Some(Kept::New(_))));
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn old_notes_get_their_hash_when_the_store_opens() {
    let (s, dir) = open("backfill");
    s.db.execute(
        "insert into notes(project, kind, title, body, source) values ('web', 'fact', 'Old one', '', 'user')",
        [],
    )
    .unwrap();
    s.db.execute("delete from meta where k = ?1", [BACKFILL]).unwrap();
    drop(s);
    let mut s = Store::open(&dir).unwrap();
    assert!(matches!(s.add_unique(&new("web", "fact", "old ONE", "user")).unwrap(), Some(Kept::Same(_))));
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn old_imports_without_hits_fade_but_all_shows_them() {
    let (mut s, dir) = open("fade");
    let old = s.add_note(&new("web", "discovery", "Cart checkout bug in payment", "import")).unwrap().unwrap();
    let kept = s.add_note(&new("web", "discovery", "Cart checkout cache layer rewrite", "import")).unwrap().unwrap();
    let fresh = s.add_note(&new("web", "discovery", "Cart checkout totals rounding", "import")).unwrap().unwrap();
    let mine = s.add_note(&new("web", "fact", "Cart checkout lives in cart.rs", "user")).unwrap().unwrap();
    for id in [old, kept, mine] {
        age(&s, id, 200.0);
    }
    s.count_uses(&[kept], "", "search").unwrap();
    let ids = |s: &mut Store, all: bool, q: &str| {
        let hits = if all {
            s.search_every(q, "web", 8, None, 0.0, None).unwrap()
        } else {
            s.search(q, "web", 8, None, 0.0).unwrap()
        };
        let mut v: Vec<i64> = hits.iter().map(|h| h.note.id).collect();
        v.sort_unstable();
        v
    };
    assert_eq!(ids(&mut s, false, "cart checkout problem"), [kept, fresh, mine]);
    assert_eq!(ids(&mut s, true, "cart checkout problem"), [old, kept, fresh, mine]);
    assert!(ids(&mut s, false, "cart checkout bug in payment").contains(&old));
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_pinned_note_outranks_its_unpinned_twin() {
    let (mut s, dir) = open("rank");
    let first = s.add_note(&new("web", "rule", "Deploy script moved to ops", "user")).unwrap().unwrap();
    let rule = s.add_note(&new("web", "rule", "Deploy script moved to tools", "user")).unwrap().unwrap();
    s.db.execute("update notes set updated = ?2 where id in (?1, ?3)", params![first, now(), rule]).unwrap();
    s.pin(rule, true).unwrap().unwrap();
    let top = s.search("deploy script moved", "web", 2, None, 0.0).unwrap();
    assert_eq!(top[0].note.id, rule);
    s.pin(rule, false).unwrap().unwrap();
    s.pin(first, true).unwrap().unwrap();
    let top = s.search("deploy script moved", "web", 2, None, 0.0).unwrap();
    assert_eq!(top[0].note.id, first);
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn template_notes_with_another_quoted_subject_are_no_clash() {
    let (mut s, dir) = open("template");
    let say = |key: &str, was: &str, now: &str| {
        format!("feature-god prediction wrong at '{key}': recommended '{was}', the user chose '{now}' instead")
    };
    let old = s.add_note(&new("web", "decision", &say("video/format", "16-9", "9-16"), "user")).unwrap().unwrap();
    assert!(similar(&say("video/format", "16-9", "9-16"), &say("paper/kit", "vanilla", "custom")) >= CLASH_SIM);
    assert!(s.clashes("web", "decision", &say("paper/kit", "vanilla", "custom")).unwrap().is_empty());
    let same = s.clashes("web", "decision", &say("video/format", "16-9", "4-3")).unwrap();
    assert_eq!(same.iter().map(|n| n.id).collect::<Vec<_>>(), [old]);
    assert_eq!(quoted("don't use 'npm' here"), Some("npm"));
    assert_eq!(quoted("it's fine"), None);
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn replaced_notes_leave_recall_and_hand_over_the_pin() {
    let (mut s, dir) = open("replace");
    let old = s.add_note(&new("web", "decision", "Package manager is npm", "user")).unwrap().unwrap();
    assert!(s.pin(old, true).unwrap().is_ok());
    let near = s.clashes("web", "decision", "Package manager is pnpm").unwrap();
    assert_eq!(near.iter().map(|n| n.id).collect::<Vec<_>>(), [old]);
    assert!(s.clashes("web", "note", "Package manager is pnpm").unwrap().is_empty());
    let new_id = s.add_note(&new("web", "decision", "Package manager is pnpm", "user")).unwrap().unwrap();
    assert!(s.supersede(old, new_id).unwrap().is_ok());
    let found: Vec<i64> = s.search("package manager", "web", 8, None, 0.0).unwrap().iter().map(|h| h.note.id).collect();
    assert_eq!(found, [new_id]);
    assert_eq!(s.note(old).unwrap().unwrap().superseded_by, new_id);
    let pins: Vec<i64> = s.pinned("web", 10).unwrap().iter().map(|n| n.id).collect();
    assert_eq!(pins, [new_id]);
    assert!(s.clashes("web", "decision", "Package manager is npm").unwrap().iter().all(|n| n.id != old));
    assert!(s.supersede(old, old).unwrap().is_err() && s.supersede(99, 1).unwrap().is_err());
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_project_holds_ten_pins_and_only_rules_and_facts() {
    let (mut s, dir) = open("pins");
    let mut ids = Vec::new();
    for i in 0..PIN_MAX + 1 {
        let title = format!("Rule number {i} for pins");
        ids.push(s.add_note(&new("web", "rule", &title, "user")).unwrap().unwrap());
    }
    for id in &ids[..PIN_MAX] {
        assert!(s.pin(*id, true).unwrap().is_ok());
    }
    let full = s.pin(ids[PIN_MAX], true).unwrap().unwrap_err();
    assert!(full.contains("10 pins already in web"), "{full}");
    let other = s.add_note(&new("api", "rule", "Other project rule", "user")).unwrap().unwrap();
    assert!(s.pin(other, true).unwrap().is_ok());
    let session = s.add_note(&new("web", "session", "Some session", "session")).unwrap().unwrap();
    assert!(s.pin(session, true).unwrap().is_err());
    assert!(s.pin(ids[0], false).unwrap().is_ok());
    assert!(s.pin(ids[PIN_MAX], true).unwrap().is_ok());
    assert_eq!(s.pinned("web", 20).unwrap().len(), PIN_MAX);
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn used_notes_become_pin_suggestions() {
    let (mut s, dir) = open("suggest");
    let a = s.add_note(&new("web", "rule", "Never ship on friday", "user")).unwrap().unwrap();
    let b = s.add_note(&new("web", "rule", "Always run clippy first", "user")).unwrap().unwrap();
    s.count_uses(&[a], "", "search").unwrap();
    s.count_uses(&[b], "", "open").unwrap();
    let got: Vec<i64> = s.pin_suggestions("web", 5).unwrap().iter().map(|n| n.id).collect();
    assert_eq!(got, [b, a]);
    s.pin(b, true).unwrap().unwrap();
    let got: Vec<i64> = s.pin_suggestions("web", 5).unwrap().iter().map(|n| n.id).collect();
    assert_eq!(got, [a]);
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn notes_without_a_project_get_one_from_their_files() {
    let (mut s, dir) = open("origin");
    let repo = dir.join("Shop");
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();
    let file = repo.join("src").join("cart.rs").to_string_lossy().replace('\\', "/");
    let a = s.add_note(&new("", "discovery", "Found in cart code", "import")).unwrap().unwrap();
    let b = s.add_note(&new("", "discovery", "No files at all", "import")).unwrap().unwrap();
    s.db.execute("update notes set files = ?2 where id = ?1", params![a, format!("[\"{file}\"]")]).unwrap();
    assert_eq!(s.tidy_projects(false).unwrap(), Tidy { derived: 1, global: 1 });
    assert_eq!(s.note(a).unwrap().unwrap().project, "");
    assert_eq!(s.tidy_projects(true).unwrap(), Tidy { derived: 1, global: 1 });
    assert_eq!(s.note(a).unwrap().unwrap().project, "Shop");
    assert_eq!(s.note(b).unwrap().unwrap().project, "");
    assert_eq!(s.search("cart code", "Shop", 3, None, 0.0).unwrap()[0].note.id, a);
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}
