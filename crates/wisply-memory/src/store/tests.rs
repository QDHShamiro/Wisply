use super::*;

fn home(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ltm-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn unit(seed: usize) -> Vec<f32> {
    let mut v = vec![0.0; VEC_DIM];
    v[seed] = 1.0;
    v
}

#[test]
fn notes_are_found_by_words_and_vectors() {
    let dir = home("notes");
    let mut s = Store::open(&dir).unwrap();
    let new = |title: &'static str, project: &'static str| NewNote {
        project,
        kind: "fact",
        title,
        body: "",
        source: "user",
        session: "s1",
    };
    let a = s.add_note(&new("Brave is the only browser", "wisply")).unwrap().unwrap();
    let b = s.add_note(&new("Deploy with ship.sh and token: abcdefgh1", "other")).unwrap().unwrap();
    assert_eq!(s.add_note(&new("   ", "x")).unwrap(), None);
    assert_eq!(s.note(b).unwrap().unwrap().title, "Deploy with ship.sh and token: [secret]");
    let hits = s.search("which browser", "wisply", 8, None, 0.0).unwrap();
    assert_eq!(hits.iter().map(|h| h.note.id).collect::<Vec<_>>(), [a]);
    s.save_vecs(&[(a, unit(1)), (b, unit(2))]).unwrap();
    let hits = s.search("zzz", "", 8, Some(&unit(2)), 0.0).unwrap();
    assert_eq!(hits[0].note.id, b);
    assert!(hits[0].sim.is_some_and(|v| (v - 1.0).abs() < 1e-3));
    s.count_uses(&[a], "", "search").unwrap();
    assert_eq!(s.note(a).unwrap().unwrap().hits, 1);
    assert_eq!(s.forget(a).unwrap(), Ok(1));
    assert!(s.note(a).unwrap().is_none() && s.search("browser", "", 8, None, 0.0).unwrap().is_empty());
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_typed_search_finds_words_the_normal_one_leaves_out() {
    let dir = home("typed");
    let mut s = Store::open(&dir).unwrap();
    let new =
        |title: &'static str| NewNote { project: "p", kind: "fact", title, body: "", source: "user", session: "" };
    let a = s.add_note(&new("Wisply runs on this PC")).unwrap().unwrap();
    s.add_note(&new("Brave is the only browser")).unwrap().unwrap();
    assert!(s.search("wisply", "", 8, None, 0.0).unwrap().is_empty());
    assert_eq!(s.typed("Wisply", 8, None).unwrap().iter().map(|n| n.id).collect::<Vec<_>>(), [a]);
    assert!(s.typed("wisply browser", 8, None).unwrap().is_empty());
    assert!(s.typed("wisply", 8, Some(&HashSet::new())).unwrap().is_empty());
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn todos_keep_status_and_notes() {
    let dir = home("todos");
    let s = Store::open(&dir).unwrap();
    let one = s.todo_add("p", "write the spec", "", "todo").unwrap();
    let two = s.todo_add("p", "ship it", "release", "doing").unwrap();
    s.todo_add("q", "elsewhere", "", "todo").unwrap();
    let open: Vec<i64> = s.todos(Some("p"), true).unwrap().iter().map(|t| t.id).collect();
    assert_eq!(open, [one, two]);
    let done = s.todo_set(one, Some("done"), Some("  all   good ")).unwrap().unwrap();
    assert!(done.status == "done" && done.note.ends_with(" all good"), "{done:?}");
    assert_eq!(s.todos(Some("p"), true).unwrap().len(), 1);
    assert_eq!(s.todos(None, false).unwrap().len(), 3);
    assert!(s.todo_set(99, Some("done"), None).unwrap().is_none());
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}
fn mix(parts: &[(usize, f32)]) -> Vec<f32> {
    let mut v = vec![0.0f32; VEC_DIM];
    for (i, w) in parts {
        v[*i] = *w;
    }
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

#[test]
fn semantic_recall_ranks_by_vector_closeness() {
    let dir = home("semantic");
    let mut s = Store::open(&dir).unwrap();
    let new =
        |title: &'static str| NewNote { project: "", kind: "fact", title, body: "", source: "user", session: "s1" };
    let a = s.add_note(&new("alpha nimbus")).unwrap().unwrap();
    let b = s.add_note(&new("beta quartz")).unwrap().unwrap();
    let c = s.add_note(&new("gamma cobalt")).unwrap().unwrap();
    let e = s.add_note(&new("delta ember")).unwrap().unwrap();
    s.save_vecs(&[(a, mix(&[(10, 1.0)])), (b, mix(&[(11, 1.0)])), (c, mix(&[(12, 1.0)])), (e, mix(&[(13, 1.0)]))])
        .unwrap();
    let cases: &[(Vec<f32>, i64)] = &[
        (mix(&[(10, 0.95), (11, 0.31)]), a),
        (mix(&[(11, 1.0)]), b),
        (mix(&[(12, 0.95), (13, 0.3)]), c),
        (mix(&[(13, 0.97), (12, 0.24)]), e),
    ];
    for (q, want) in cases {
        let hits = s.search("qqqq zzzz", "", 8, Some(q), 0.0).unwrap();
        assert_eq!(hits[0].note.id, *want, "query toward {want} ranked {:?} first", hits[0].note.id);
        let top = hits[0].sim.expect("top carries a similarity");
        assert!(top >= crate::rank::SEMANTIC_SURE, "top sim {top} below the sure threshold");
        for w in hits.windows(2) {
            let (x, y) = (w[0].sim.unwrap_or(0.0), w[1].sim.unwrap_or(0.0));
            assert!(x >= y - 1e-6, "similarity not sorted: {x} then {y}");
        }
    }
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_hit_by_meaning_beats_a_stray_word() {
    let dir = home("meaning");
    let mut s = Store::open(&dir).unwrap();
    let new =
        |title: &'static str| NewNote { project: "", kind: "fact", title, body: "", source: "user", session: "s1" };
    let gate = s.add_note(&new("The garden gate squeaks and needs oil before winter")).unwrap().unwrap();
    let door = s.add_note(&new("Door codes for the office are in the vault")).unwrap().unwrap();
    let bill = s.add_note(&new("Pay the phone bill each month")).unwrap().unwrap();
    let toward = |sim: f32, own: usize| mix(&[(20, sim), (own, (1.0 - sim * sim).sqrt())]);
    s.save_vecs(&[(gate, toward(0.85, 21)), (door, toward(0.6, 22)), (bill, toward(0.55, 23))]).unwrap();
    let hits = s.search("noisy door hinge", "", 8, Some(&mix(&[(20, 1.0)])), 0.0).unwrap();
    let ids: Vec<i64> = hits.iter().map(|h| h.note.id).collect();
    assert_eq!(ids, [gate, door, bill], "the gate is meant, the door only shares a word, the bill is noise");
    assert!(hits[1].sim.is_some_and(|v| (v - 0.6).abs() < 0.01), "a word hit keeps its similarity");
    assert!(
        hits[0].score > hits[1].score * 1.2,
        "the meaning hit leads clearly: {} vs {}",
        hits[0].score,
        hits[1].score
    );
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rare_exact_words_beat_a_closer_meaning() {
    let dir = home("exact");
    let mut s = Store::open(&dir).unwrap();
    let new =
        |title: &'static str| NewNote { project: "", kind: "fact", title, body: "", source: "user", session: "s1" };
    let flags = s.add_note(&new("Sniper LotTag NavRetry flags for survival")).unwrap().unwrap();
    let near = s.add_note(&new("New commands and menu for the bot")).unwrap().unwrap();
    s.save_vecs(&[(near, mix(&[(20, 1.0)]))]).unwrap();
    let hits = s.search("Sniper LotTag NavRetry", "", 8, Some(&mix(&[(20, 1.0)])), 0.0).unwrap();
    let ids: Vec<i64> = hits.iter().map(|h| h.note.id).collect();
    assert_eq!(ids, [flags, near], "the note with every rare word leads, not the one closer in meaning");
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn many_first_opens_at_once_all_get_the_store() {
    for round in 0..20 {
        let dir = home(&format!("race{round}"));
        let gate = std::sync::Arc::new(std::sync::Barrier::new(8));
        let opens: Vec<_> = (0..8)
            .map(|_| {
                let (dir, gate) = (dir.clone(), gate.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    Store::open(&dir).map(|_| ()).map_err(|e| e.to_string())
                })
            })
            .collect();
        for open in opens {
            assert_eq!(open.join().unwrap(), Ok(()), "round {round}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_old_word_index_loses_its_prefix_part_and_still_finds_notes() {
    let dir = home("lean");
    let mut s = Store::open(&dir).unwrap();
    let new =
        NewNote { project: "p", kind: "fact", title: "Zebra crossing rules", body: "", source: "user", session: "s" };
    let id = s.add_note(&new).unwrap().unwrap();
    s.db.execute_batch(
        "drop table notes_fts;
         create virtual table notes_fts using fts5(title, body, content='notes', content_rowid='id',
           tokenize='unicode61 remove_diacritics 2', prefix='3');
         insert into notes_fts(notes_fts) values ('rebuild');",
    )
    .unwrap();
    drop(s);
    let s = Store::open(&dir).unwrap();
    let sql: String =
        s.db.query_row("select sql from sqlite_master where name = 'notes_fts'", [], |r| r.get(0)).unwrap();
    assert!(!sql.contains("prefix"), "{sql}");
    let hit: i64 =
        s.db.query_row("select rowid from notes_fts where notes_fts match 'zebr*'", [], |r| r.get(0)).unwrap();
    assert_eq!(hit, id);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_version_number_finds_its_note() {
    let dir = home("version");
    let mut s = Store::open(&dir).unwrap();
    let new =
        |title: &'static str| NewNote { project: "", kind: "fact", title, body: "", source: "user", session: "s1" };
    let want = s.add_note(&new("Lighting v2.0.0 compatibility with old configs")).unwrap().unwrap();
    s.add_note(&new("Lighting release notes for the next build")).unwrap().unwrap();
    let hits = s.search("Lighting 2.0.0", "", 5, None, 0.0).unwrap();
    assert_eq!(hits.first().map(|h| h.note.id), Some(want), "the version must pick the note that names it");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_named_day_lifts_the_notes_of_that_day_and_the_two_after() {
    let dir = home("dated");
    let mut s = Store::open(&dir).unwrap();
    let new =
        |title: &'static str| NewNote { project: "", kind: "fact", title, body: "", source: "user", session: "s1" };
    let early = s.add_note(&new("AsyncRust structures ported")).unwrap().unwrap();
    let late = s.add_note(&new("AsyncRust structures ported again")).unwrap().unwrap();
    let day = |m: u32, d: u32| -> f64 {
        let now = now();
        let [_, nm, nd, ..] = local_parts(now);
        now - f64::from(nm * 31 + nd - (m * 31 + d)) * 86_400.0
    };
    let [_, m, d, ..] = local_parts(now());
    let (qm, qd) = if d > 10 { (m, d - 8) } else { (m, d) };
    s.db.execute("update notes set updated = ?1 where id = ?2", params![day(qm, qd) + 86_400.0, early]).unwrap();
    s.db.execute("update notes set updated = ?1 where id = ?2", params![day(qm, qd) + 5.0 * 86_400.0, late]).unwrap();
    let hits = s.search(&format!("was wurde am {qd:02}.{qm:02}. bei AsyncRust gemacht"), "", 5, None, 0.0).unwrap();
    assert_eq!(hits.first().map(|h| h.note.id), Some(early), "a note saved a day after the named day comes first");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_mapped_file_shows_every_change_of_another_connection() {
    let dir = home("mapped");
    let (mut a, b) = (Store::open(&dir).unwrap(), Store::open(&dir).unwrap());
    let mapped: i64 = b.db.query_row("pragma mmap_size", [], |r| r.get(0)).unwrap();
    assert_eq!(mapped, MAPPED);
    let titles: Vec<String> = (0..400).map(|i| format!("Note number{i} about the river")).collect();
    let body = "water ".repeat(500);
    let new = |title| NewNote { project: "p", kind: "fact", title, body: &body, source: "user", session: "" };
    let ids: Vec<i64> = titles.iter().map(|t| a.add_note(&new(t)).unwrap().unwrap()).collect();
    let seen = |s: &Store| -> (i64, i64) {
        s.db.query_row("select count(*), sum(length(body)) from notes", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
    };
    a.db.execute_batch("pragma wal_checkpoint(truncate)").unwrap();
    assert_eq!((seen(&a), seen(&b).0), (seen(&b), 400));
    // The file gets smaller while the other connection still has all of it mapped.
    a.db.execute("delete from notes where id > ?1", [ids[9]]).unwrap();
    a.db.execute_batch("vacuum; pragma wal_checkpoint(truncate)").unwrap();
    assert_eq!((seen(&a), seen(&b).0), (seen(&b), 10));
    assert_eq!(b.note(ids[3]).unwrap().unwrap().title, titles[3]);
    let whole: String = b.db.query_row("pragma integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(whole, "ok");
    drop((a, b));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn how_close_a_note_is_counts_and_not_its_place_in_the_list() {
    let dir = home("near");
    let mut s = Store::open(&dir).unwrap();
    let mut put = |title: &str, sim: f32| {
        let new = NewNote { project: "p", kind: "fact", title, body: "x", source: "session", session: "s" };
        let id = s.add_note(&new).unwrap().unwrap();
        let mut v = vec![0.0f32; VEC_DIM];
        (v[0], v[1]) = (sim, (1.0 - sim * sim).sqrt());
        s.save_vecs(&[(id, v)]).unwrap();
        id
    };
    let word = put("Lantern in the harbour", 0.1);
    let close = put("Which boat has light", 0.9);
    let far = put("Price of bread", 0.55);
    let mut q = vec![0.0f32; VEC_DIM];
    q[0] = 1.0;
    let order = |s: &mut Store, v: Option<&[f32]>| -> Vec<i64> {
        s.search("lantern ship", "", 3, v, 0.0).unwrap().iter().map(|h| h.note.id).collect()
    };
    assert_eq!(order(&mut s, None), [word], "without the meaning only the word counts");
    assert_eq!(order(&mut s, Some(&q)), [close, word, far], "the second closest note is far away and stays last");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn each_model_is_read_in_its_own_scale() {
    let dir = home("scale");
    let mut s = Store::open(&dir).unwrap();
    let mut put = |title: &str, sim: f32| {
        let new = NewNote { project: "p", kind: "fact", title, body: "x", source: "session", session: "s" };
        let id = s.add_note(&new).unwrap().unwrap();
        let mut v = vec![0.0f32; VEC_DIM];
        (v[0], v[1]) = (sim, (1.0 - sim * sim).sqrt());
        s.save_vecs(&[(id, v)]).unwrap();
        id
    };
    let word = put("Lantern in the harbour", 0.1);
    let close = put("Which boat has light", 0.55);
    let mut q = vec![0.0f32; VEC_DIM];
    q[0] = 1.0;
    let found = |s: &mut Store| -> Vec<i64> {
        let hits = s.search("lantern ship", "", 3, Some(&q), 0.6).unwrap();
        hits.iter().map(|h| h.note.id).collect()
    };
    s.set_read_by("another.gguf", false).unwrap();
    assert_eq!(found(&mut s), [word], "0.55 is below the limit for a model with the usual scale");
    s.set_read_by(crate::OWN_READER, false).unwrap();
    assert!(found(&mut s).contains(&close), "the own model's 0.55 counts as 0.65");
    let _ = fs::remove_dir_all(&dir);
}
