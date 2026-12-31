use super::*;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisply-script-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn scripts_hash_by_their_lines_and_fit_only_their_own_project() {
    assert_eq!(hash("a\n  b  \n\n"), hash("a\nb"));
    assert_ne!(hash("a\nb"), hash("a\nc"));
    assert_eq!(hash("x").len(), 16);
    assert!(same_place("E:\\Wisply\\", "e:/wisply"));
    assert!(!same_place("", ""));
    let here = scratch("fit");
    fs::create_dir_all(here.join(".git")).unwrap();
    fs::create_dir_all(here.join("src")).unwrap();
    let r = json!({"name": "tiktok-studio-schedule", "named": true, "tags": ["videos", "albion", "sofort"],
        "script": {"project": here.display().to_string()}});
    let inside = here.join("src").display().to_string();
    let ask = |t: &str| store::words(t);
    assert!(fits(&ask("Schedule die Videos auf TikTok"), &r, &inside));
    assert!(!fits(&ask("Lade die Videos auf TikTok hoch"), &r, &inside), "one word of the name is not the task");
    assert!(!fits(&ask("Videos fuer Albion, sofort"), &r, &inside), "words of the old request are not the name");
    let away = scratch("elsewhere");
    assert!(!fits(&ask("Schedule die Videos auf TikTok"), &r, &away.display().to_string()));
    let mut once = r.clone();
    once["named"] = json!(false);
    assert!(!fits(&ask("Schedule die Videos auf TikTok"), &once, &inside), "saved by itself and never run again");
    once["stats"]["ok"] = json!(1);
    assert!(fits(&ask("Schedule die Videos auf TikTok"), &once, &inside));
    let _ = fs::remove_dir_all(&away);
    assert_eq!(guess_name("await $`git status --short`"), "git-status-short");
    assert_eq!(guess_name("1 + 1"), "script");
    assert_eq!(
        told_name("\n// Open pull requests of this repo, newest first\nawait $`gh pr list`"),
        "open-pull-requests-repo-newest"
    );
    assert_eq!(told_name("// PR status of the last build"), "pr-status-last-build");
    assert_eq!(told_name("await $`x` // later"), "");
    let _ = fs::remove_dir_all(&here);
}

#[test]
fn unused_scripts_go_after_30_days_and_often_used_ones_after_90() {
    let home = scratch("prune");
    let day = |n: f64| stamp(now() - n * DAY_S);
    let make = |name: &str, runs: u64, last: String| {
        json!({"name": name, "steps": [], "script": {"code": "1"}, "created": "2026-01-01 00:00",
            "stats": {"runs": runs, "last": last}})
    };
    for r in [
        make("old-few", 1, day(31.0)),
        make("new-few", 1, day(29.0)),
        make("old-many", 5, day(60.0)),
        make("gone-many", 5, day(91.0)),
    ] {
        save(&home, &r).unwrap();
    }
    save(&home, &json!({"name": "steps-only", "steps": [], "created": "2020-01-01 00:00", "stats": {}})).unwrap();
    prune(&home);
    let mut left: Vec<String> = load_all(&home).iter().map(|r| text(&r["name"])).collect();
    left.sort();
    assert_eq!(left, ["new-few", "old-many", "steps-only"]);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn values_from_the_request_become_args_and_the_task_words_name_it() {
    let typed: HashSet<String> = values_in("Monat 2026-10 in data/2026-10, PR 107, sha 27df922").into_iter().collect();
    assert_eq!(typed, HashSet::from(["2026-10".to_string(), "107".to_string()]));
    let code = "const f = await glob(\"data/2026-10/*.csv\");\nawait $`gh pr view 107`;\nconst n = '2026-10';\nreturn \"a\\\"2026-10\" + `${x}2026-10` + '300'";
    let (lifted, params) = lift(code, &typed);
    assert_eq!(params, json!({"month": "2026-10", "value": "107"}).as_object().cloned().unwrap());
    assert!(lifted.contains("glob(\"data/\" + args.month + \"/*.csv\")"), "{lifted}");
    assert!(lifted.contains("$`gh pr view ${args.value}`"), "{lifted}");
    assert!(lifted.contains("const n = args.month;"), "{lifted}");
    assert!(lifted.contains("\"a\\\"2026-10\" + `${x}2026-10` + '300'"), "{lifted}");
    let mut taken = Map::new();
    assert_eq!(key_for("2026-10-05", &mut taken), "date");
    assert_eq!(key_for("2026-11-05", &mut taken), "date2");
    assert_eq!(key_for("2026-10-05", &mut taken), "date");
    assert_eq!(key_for("2027", &mut taken), "year");
    let prompt: Vec<String> =
        ["werkzeug", "hilfe", "rechne", "spalte", "betrag", "gesamtsumme"].map(String::from).into();
    let tags = task_words(prompt, "const i = header.indexOf(\"betrag\"); out.push('Gesamt'); 'Spalte'");
    assert_eq!(tags, ["spalte", "betrag", "gesamtsumme", "werkzeug", "hilfe", "rechne"]);
    assert_eq!(name_slug(&tags.join(" "), NAME_WORDS), "spalte-betrag-gesamtsumme");
}

#[test]
fn an_offer_swaps_in_the_values_of_the_new_request_by_their_kind() {
    let r = json!({"params": {"month": "2026-10", "value": "107", "word": "x", "day": "2026-10-05"}});
    let typed: Vec<String> = ["summe", "2026-11", "112", "27df922"].map(String::from).into();
    let want = BTreeMap::from([("month".to_string(), "2026-11".to_string()), ("value".to_string(), "112".to_string())]);
    assert_eq!(swap(&r, &typed), want);
    assert_eq!((kind_of("2026"), kind_of("2026-10-05"), kind_of("27df922")), (Some("year"), Some("date"), None));
}

#[test]
fn a_later_script_that_grew_out_of_a_first_look_replaces_it() {
    let look = "const files = (await glob(\"data/\" + args.month + \"/*.csv\")).sort();\nconst out = {};\nfor (const f of files) {\n  const t = await read(f);\n  out[f] = t.split(/\\r?\\n/).slice(0, 4);\n  out[f + \" lines\"] = t.split(/\\r?\\n/).length;\n}\nout";
    let task = "const files = (await glob(\"data/\" + args.month + \"/*.csv\")).sort();\nconst rows = [];\nlet total = 0;\nfor (const f of files) {\n  const lines = (await read(f)).split(/\\r?\\n/).filter(l => l.trim() !== \"\");\n  const head = lines[0].split(\",\");\n  const idx = head.indexOf(\"betrag\");\n  let sum = 0;\n  lines.slice(1).forEach(l => { sum += Number(l.split(\",\")[idx]); });\n  total += sum;\n  rows.push({ datei: f, summe: sum.toFixed(2) });\n}\nawait write(\"summen-\" + args.month + \".md\", JSON.stringify(rows));\n({ rows, total })";
    assert!(grew_from(look, task));
    assert!(!grew_from(task, look));
    assert!(!grew_from(look, "const s = await read(\"summen-2026-10.md\");\ns.split(\"|\").length"));
    assert!(!grew_from("", task));
}

#[test]
fn show_numbers_the_code_and_caps_it() {
    let code: Vec<String> = (1..=85).map(|i| format!("line {i}")).collect();
    let shown = show(&json!({"script": {"code": code.join("\n")}}));
    assert_eq!(shown.len(), 81);
    assert_eq!(shown[0], "  1 line 1");
    assert_eq!(shown[80], "... 5 more lines");
}

#[test]
fn a_saved_skill_takes_the_routines_of_its_code_and_its_check() {
    let home = scratch("absorb");
    let mk = |name: &str, code: &str| json!({"name": name, "steps": [], "script": {"code": code, "hash": hash(code)}});
    for r in [mk("count-run", "return 1"), mk("count-check", "return args.result == 1"), mk("other", "return 2")] {
        save(&home, &r).unwrap();
    }
    let skill = json!({"name": "count", "source": "skill", "script": {"code": "return 1"},
        "learn": {"state": "practice", "check": "return args.result == 1"}});
    let mut gone = absorb(&home, &mut Ctx::scratch("t", "g"), &skill);
    gone.sort();
    assert_eq!(gone, ["count-check", "count-run"]);
    assert_eq!(load_all(&home).iter().map(|r| text(&r["name"])).collect::<Vec<_>>(), ["other"]);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_named_or_repeated_script_becomes_a_new_version_and_a_named_one_stays() {
    let home = scratch("again");
    let make = |name: &str, code: &str| json!({"name": name, "steps": [], "script": {"code": code}, "stats": {}});
    let code = "const s = await $`gh pr view ${args.pr} --json state,url`.json();\nawait wisply`open ${s.url}`;\n({ state: s.state })";
    save(&home, &make("pr-status", "await $`gh pr view 1`")).unwrap();
    save(&home, &make("christian-sofort-2", code)).unwrap();
    save(&home, &json!({"name": "mail-senden", "steps": [{"cmd": "click Send"}], "stats": {}})).unwrap();
    assert_eq!(again(&load_all(&home), "pr-status", true, code).as_deref(), Some("pr-status"));
    assert_eq!(again(&load_all(&home), "christian-sofort", false, code).as_deref(), Some("christian-sofort-2"));
    assert_eq!(again(&load_all(&home), "christian-sofort", false, "await $`cargo test`; await $`git push`"), None);
    assert_eq!(again(&load_all(&home), "christian", false, code), None);
    let other = "const a = await read(\"a.txt\");
const b = await read(\"b.txt\");
await write(\"ab.md\", a + b)";
    assert_eq!(again(&load_all(&home), "christian-sofort", false, other), None);
    assert!(
        !close(other, code)
            && close(
                code,
                &format!(
                    "{code}
console.log(s.state)"
                )
            )
    );
    assert_eq!(again(&load_all(&home), "mail-senden", true, code), None);
    assert_eq!(given_name(&json!({"name": " PR Status/../x "})).as_deref(), Some("pr-status-x"));
    assert_eq!(given_name(&json!({"name": "Rechnung prüfen 2026"})).as_deref(), Some("rechnung-pruefen-2026"));
    assert_eq!(given_name(&json!({"name": "--"})), None);
    assert_eq!(given_name(&json!({})), None);
    let old = json!({"name": "old-named", "named": true, "steps": [], "script": {"code": "1"},
        "created": "2020-01-01 00:00", "stats": {"runs": 0}});
    save(&home, &old).unwrap();
    save(
        &home,
        &json!({"name": "old-auto", "steps": [], "script": {"code": "1"}, "created": "2020-01-01 00:00", "stats": {}}),
    )
    .unwrap();
    prune(&home);
    assert!(file(&home, "old-named").exists() && !file(&home, "old-auto").exists());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_script_gets_a_saved_one_by_the_name_it_writes_with_all_its_values() {
    let home = scratch("piece");
    let code = "const n = args.count || 5;\nreturn args.pr + n";
    let r = json!({"name": "pr-2-status", "steps": [], "params": {"pr": "1", "count": "5"}, "script": {"code": code}});
    save(&home, &r).unwrap();
    save(&home, &json!({"name": "by-hand", "steps": [{"cmd": "click"}], "params": {}})).unwrap();
    let given = |k: &str| BTreeMap::from([(k.to_string(), "7".to_string())]);
    for name in ["pr-2-status", "pr2-status", "pr2Status"] {
        let got = piece(&home, name, given("pr")).unwrap();
        assert_eq!((&got["name"], &got["code"], &got["args"]), (&r["name"], &json!(code), &json!({"pr": "7"})));
    }
    assert_eq!(piece(&home, "pr-2-status", given("count")).unwrap_err().msg, "pr-2-status needs pr");
    assert_eq!(piece(&home, "byHand", BTreeMap::new()).unwrap(), json!({"name": "by-hand"}));
    assert!(piece(&home, "nothing", BTreeMap::new()).unwrap_err().msg.contains("no routine"));
    assert_eq!(code_like(&home, "pr2Status").map(|(name, _)| name).as_deref(), Some("pr-2-status"));
    assert_eq!(code_like(&home, "by-hand"), None);
    let _ = fs::remove_dir_all(&home);
}
