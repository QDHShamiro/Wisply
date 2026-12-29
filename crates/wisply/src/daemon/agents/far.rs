//! The chat of the window on the paired phone: `POST /v1/live` takes the same commands as the window, but only those
//! on this list. The terminal, the microphone of the PC and everything about programs, accounts and keys stay here.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use wisply_core::{Call, Flag, parse};
use wisply_pc::guard::{inside, norm};

use super::api::{Api, Reply, fail};
use super::board::safe_id;
use super::files;
use super::secret;
use super::tasks;

const ARGS_MAX: usize = 40;
const ARG_MAX: usize = 1000;
/// Fields that name something the phone sends back: masked they would lead nowhere.
const NAMES: &[&str] = &["id", "sid", "key", "lost_key", "at", "dir", "path", "root", "account_id", "parent", "under"];

/// What a command names after its verb.
#[derive(Clone, Copy, PartialEq)]
enum Names {
    Nothing,
    Session,
    Choice,
    Words,
    Change,
    Picture,
    File,
}

const SETS: &[&str] = &["model", "effort", "mode", "ultracode"];
const VERBS: &[(&str, Names, &[&str])] = &[
    ("sessions", Names::Nothing, &["all", "usage", "now"]),
    ("ai", Names::Nothing, &["fresh"]),
    ("open", Names::Nothing, &["dir", "ai", "model", "effort", "mode", "ultracode", "name", "under"]),
    ("commands", Names::Nothing, &["dir", "ai", "fresh"]),
    ("read", Names::Session, &["from", "wait", "rev", "before"]),
    ("question", Names::Session, &[]),
    ("say", Names::Session, &[]),
    ("back", Names::Session, &[]),
    ("break", Names::Session, &[]),
    ("warm", Names::Session, &[]),
    ("cool", Names::Session, &[]),
    ("setup", Names::Session, &[]),
    ("set", Names::Session, SETS),
    ("fork", Names::Session, &[]),
    ("stop", Names::Session, &[]),
    ("hide", Names::Session, &[]),
    ("reopen", Names::Session, &[]),
    ("tasks", Names::Session, &[]),
    ("close", Names::Session, &["panel"]),
    ("pick", Names::Choice, &["key"]),
    ("files", Names::Words, &["dir"]),
    ("changes", Names::Change, &["dir", "root"]),
    ("picture", Names::Picture, &["at", "full"]),
    ("keep", Names::File, &[]),
];

pub fn route(_: &Api, method: &str, parts: &[&str], _: &str, body: &[u8]) -> Option<Reply> {
    if (method, parts) != ("POST", &["v1", "live"][..]) {
        return None;
    }
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let argv: Option<Vec<String>> =
        v["argv"].as_array().and_then(|a| a.iter().map(|x| x.as_str().map(String::from)).collect());
    let Some(argv) = argv else { return Some(fail(400, "a command is needed")) };
    let said = v["body"].as_str().map(String::from);
    if !shaped(&argv, said.as_deref()) {
        return Some(fail(403, "not from the phone"));
    }
    Some(Reply::Slow(Box::new(move |api| {
        let c = parse(&argv);
        if !placed(api, &c) {
            return json!({"code": 1, "out": "err: the phone may not look there"});
        }
        let (code, out) = api.backend.live(&argv, said.as_deref());
        let raw = matches!(c.pos[0].as_str(), "picture" | "keep") && code == 0;
        json!({"code": code, "out": if raw { out } else { masked(&out) }})
    })))
}

/// Whether this is a command of the list, with nothing in it the list does not name.
fn shaped(argv: &[String], body: Option<&str>) -> bool {
    if argv.first().is_none_or(|a| a != "agents") || argv.len() > ARGS_MAX || argv.iter().any(|a| a.len() > ARG_MAX) {
        return false;
    }
    let c = parse(argv);
    let Some((verb, rest)) = c.pos.split_first() else { return false };
    let Some((_, names, flags)) = VERBS.iter().find(|(v, ..)| v == verb) else { return false };
    if c.name != "agents" || c.flags.keys().any(|k| !flags.contains(&k.as_str())) {
        return false;
    }
    // A line with "!" runs in a shell, which is the terminal by another name.
    if matches!(verb.as_str(), "say" | "open") && body.is_some_and(|b| b.trim_start().starts_with('!')) {
        return false;
    }
    let one = |at: usize| rest.get(at).is_some_and(|id| safe_id(id));
    let named = match names {
        Names::Nothing => rest.is_empty(),
        Names::Session => rest.len() == 1 && one(0),
        Names::Choice => rest.len() == 2 && one(0),
        Names::Words => true,
        Names::Change => one(0) && (rest.len() == 1 && has(&c, "dir") || rest.len() == 2 && has(&c, "root")),
        Names::Picture => rest.len() == 1 && (!c.flags.contains_key("at") || one(0)),
        Names::File => rest.len() == 1,
    };
    named
        && match verb.as_str() {
            "close" => c.on("panel"),
            "open" | "commands" | "files" => has(&c, "dir"),
            _ => true,
        }
}

fn has(c: &Call, key: &str) -> bool {
    matches!(c.flags.get(key), Some(Flag::Val(v)) if !v.is_empty())
}

/// Whether every folder and file of the command is one the phone may see.
fn placed(api: &Api, c: &Call) -> bool {
    if let Some(dir) = c.val("dir")
        && tasks::allowed(&api.backend.projects(), dir).is_none()
    {
        return false;
    }
    let first = c.pos.get(1).map_or("", String::as_str);
    match c.pos[0].as_str() {
        "changes" => match (c.pos.get(2), c.val("root")) {
            (Some(path), Some(root)) => !path.split(['/', '\\']).any(keeps) && repo(api, root),
            (path, root) => path.is_none() && root.is_none(),
        },
        "picture" if !c.flags.contains_key("at") => {
            local(first) && (files::find(api, first).is_some() || own_copy(&api.home, first))
        }
        _ => true,
    }
}

/// A name in a repository that may hold a key. `.github` and the like are only settings.
fn keeps(name: &str) -> bool {
    let low = name.to_lowercase();
    low.starts_with(".env") || files::private(low.trim_start_matches('.'))
}

/// A path on this PC. Only looking at one of another computer would sign in there.
fn local(path: &str) -> bool {
    Path::new(path).is_absolute() && !path.replace('\\', "/").starts_with("//")
}

fn real(path: &Path) -> Option<String> {
    fs::canonicalize(path).ok().map(|p| norm(&p))
}

/// A file that came with a message and that Wisply keeps.
fn own_copy(home: &Path, path: &str) -> bool {
    let (file, folder) = (real(Path::new(path)), real(&home.join("agents").join("files")));
    file.zip(folder).is_some_and(|(file, folder)| inside(&file, &folder))
}

/// A repository inside of a known project, or the one a known project lies in.
fn repo(api: &Api, root: &str) -> bool {
    let Some(want) = local(root).then(|| real(Path::new(root))).flatten() else { return false };
    api.backend.projects().iter().filter_map(|p| p["dir"].as_str()).any(|dir| {
        let dir = Path::new(dir);
        real(dir).is_some_and(|d| inside(&want, &d))
            || dir.ancestors().find(|a| a.join(".git").exists()).and_then(real).is_some_and(|r| r == want)
    })
}

/// The answer without keys and passwords. What names a session, a question or a file stays as it is.
fn masked(out: &str) -> String {
    match serde_json::from_str::<Value>(out) {
        Ok(mut v) if v.is_object() || v.is_array() => {
            mask(&mut v);
            v.to_string()
        }
        _ => secret::hide(out),
    }
}

fn mask(v: &mut Value) {
    match v {
        Value::String(s) => *s = secret::hide(s),
        Value::Array(list) => list.iter_mut().for_each(mask),
        Value::Object(map) => {
            map.iter_mut().filter(|(k, v)| !(v.is_string() && NAMES.contains(&k.as_str()))).for_each(|(_, v)| mask(v));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use super::super::api::fake::Fake;
    use super::super::auth::Auth;
    use super::*;

    fn argv(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    fn api(tag: &str, project: Option<PathBuf>) -> (Api, Arc<Fake>) {
        let home = std::env::temp_dir().join(format!("wisply-agents-far-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let fake = Arc::new(Fake { project, ..Fake::default() });
        (Api { auth: Auth::new(&home), home, backend: Box::new(Arc::clone(&fake)) }, fake)
    }

    fn ask(api: &Api, line: &str, body: Option<&str>) -> Value {
        let sent = json!({"argv": argv(line), "body": body}).to_string();
        match route(api, "POST", &["v1", "live"], "", sent.as_bytes()).unwrap() {
            Reply::Slow(work) => work(api),
            Reply::Json(code, v) => json!({"code": code, "out": v["error"]}),
            _ => panic!("another kind of answer"),
        }
    }

    #[test]
    fn the_chat_works_from_the_phone() {
        for line in [
            "agents sessions --all --usage",
            "agents ai",
            "agents read aa-11 --from=5 --wait=1 --rev=2",
            "agents say aa11",
            "agents break aa11",
            "agents pick aa11 2 --key=k1",
            "agents set aa11 --model=opus --effort=high",
            "agents open --dir=E:/known --ai=codex --name=x",
            "agents close aa11 --panel",
            "agents hide aa11",
            "agents stop aa11",
        ] {
            assert!(shaped(&argv(line), Some("hello")), "{line}");
        }
    }

    #[test]
    fn terminal_keys_programs_and_unknown_flags_stay_on_the_pc() {
        for line in [
            "agents set aa11 --account=work",
            "config list",
            "agents",
            "agents hear",
            "agents term aa11",
            "agents keys aa11",
            "agents size aa11",
            "agents close aa11",
            "agents start x --dir=E:/known",
            "agents wait aa11",
            "agents screen aa11",
            "agents ask aa11",
            "agents yes aa11",
            "agents ai claude-credits --key=clipboard",
            "agents ai codex",
            "agents ai --key=clipboard",
            "agents hide --done",
            "agents hide aa11 bb22",
            "agents say ../x",
            "agents say aa11 --file=C:/x",
            "agents open --ai=claude",
        ] {
            assert!(!shaped(&argv(line), Some("hello")), "{line}");
        }
        for line in ["agents say aa11", "agents open --dir=E:/known"] {
            assert!(!shaped(&argv(line), Some("  !del x")), "a shell line: {line}");
        }
    }

    #[test]
    fn a_command_goes_through_with_its_text_and_comes_back_without_keys() {
        let (api, fake) = api("masks", None);
        let got = ask(&api, "agents say aa11", Some("hello"));
        assert_eq!(got["code"], 0);
        let out: Value = serde_json::from_str(got["out"].as_str().unwrap()).unwrap();
        assert_eq!(out["id"], "aa11");
        assert!(!out["text"].as_str().unwrap().contains("abcdefghijklmnop"), "{out}");
        assert_eq!(*fake.calls.lock().unwrap(), ["live agents say aa11 hello"]);
        assert_eq!(ask(&api, "agents term aa11", None)["code"], 403);
        let _ = fs::remove_dir_all(&api.home);
    }

    #[test]
    fn only_known_folders_and_their_files_are_looked_at() {
        let base = std::env::temp_dir().join(format!("wisply-agents-far-folders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (project, other) = (base.join("known"), base.join("other"));
        for dir in [&project, &other] {
            fs::create_dir_all(dir.join(".git")).unwrap();
            fs::write(dir.join("a.png"), "x").unwrap();
        }
        fs::write(project.join(".env"), "x").unwrap();
        let (api, _) = api("place", Some(project.clone()));
        let may = |words: &[&str]| {
            let argv: Vec<String> = ["agents"].iter().chain(words).map(|w| (*w).to_string()).collect();
            placed(&api, &parse(&argv))
        };
        let (here, there) = (project.display().to_string(), other.display().to_string());
        assert!(may(&["open", &format!("--dir={here}")]) && !may(&["open", &format!("--dir={there}")]));
        let root = format!("--root={here}");
        assert!(may(&["changes", "aa11", "src/a.rs", &root]) && may(&["changes", "aa11", ".github/ci.yml", &root]));
        assert!(!may(&["changes", "aa11", ".env.local", &root]) && !may(&["changes", "aa11", "x/id_rsa", &root]));
        assert!(!may(&["changes", "aa11", "a.rs", &format!("--root={there}")]));
        assert!(may(&["picture", &project.join("a.png").display().to_string()]));
        assert!(!may(&["picture", &other.join("a.png").display().to_string()]));
        assert!(!may(&["picture", &project.join(".env").display().to_string()]));
        for path in [r"\\pc\share\a.png", "//pc/share/a.png", "a.png"] {
            assert!(!local(path), "{path}");
        }
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&api.home);
    }
}
