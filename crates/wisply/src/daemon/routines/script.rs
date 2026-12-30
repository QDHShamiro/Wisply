use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use wisply_core::{Call, Fail, local_now};

use super::super::Daemon;
use super::super::ctx::{Ctx, now};
use super::learn::{TAGS, prompt_at, prompt_words, stamp};
use super::skills;
use super::store::{self, file, load_all, name_slug, save, stem, text, usage};

static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"\n]*"|'[^'\n]*'|`[^`]*`"#).expect("quoted"));
static VALUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d+(?:[-.:]\d+)+\b|\b\d{3,}\b").expect("value"));
static MONTH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:19|20)\d\d-\d\d$").expect("month"));
static DATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:19|20)\d\d-\d\d-\d\d$").expect("date"));
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:19|20)\d\d$").expect("year"));
const PROMPT_WORDS: usize = 64;
const NAME_WORDS: usize = 3;
const TOLD_WORDS: usize = 5;
const REPLACE_WITHIN_S: f64 = 1800.0;
const FEW_RUNS_DAYS: f64 = 30.0;
const MANY_RUNS_DAYS: f64 = 90.0;
const MANY_RUNS: u64 = 5;
const SHOW_LINES: usize = 80;
const DAY_S: f64 = 86_400.0;
const FIT_WORDS: usize = 2;
const GREW_SHARE: f64 = 0.7;
const NAME_MAX: usize = 60;

pub fn hash(code: &str) -> String {
    let flat: Vec<&str> = code.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    Sha256::digest(flat.join("\n").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn project_of(cwd: &Path) -> PathBuf {
    cwd.ancestors().find(|p| p.join(".git").exists()).unwrap_or(cwd).to_path_buf()
}

fn same_place(a: &str, b: &str) -> bool {
    let flat = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    !a.is_empty() && flat(a) == flat(b)
}

pub fn is_script(r: &Value) -> bool {
    r["script"].is_object()
}

pub fn code_of(home: &Path, name: &str) -> Option<String> {
    super::defaults::ensure(home);
    store::load(home, name).ok().filter(is_script).map(|r| text(&r["script"]["code"]))
}

/// A saved routine by its name, also as a script writes it: `prStatus` and `pr2Status` are `pr-status` and `pr-2-status`.
fn like(home: &Path, name: &str) -> Option<Value> {
    super::defaults::ensure(home);
    let read = |name: &str| serde_json::from_str(&fs::read_to_string(file(home, name)).ok()?).ok();
    let flat = |n: &str| n.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_lowercase();
    let want = flat(name);
    read(name).or_else(|| load_all(home).into_iter().find(|r| !want.is_empty() && flat(&text(&r["name"])) == want))
}

pub fn code_like(home: &Path, name: &str) -> Option<(String, String)> {
    like(home, name).filter(is_script).map(|r| (text(&r["name"]), text(&r["script"]["code"])))
}

/// What a script needs to run a saved one: its code, its check and all its values. A routine made of steps has no
/// code, so only its name comes and it runs as a command.
pub fn piece(home: &Path, name: &str, given: BTreeMap<String, String>) -> Result<Value, Fail> {
    let r = like(home, name).map_or_else(|| store::load(home, name), Ok)?;
    if !is_script(&r) {
        return Ok(json!({"name": r["name"]}));
    }
    let check = if skills::is_skill(&r) { text(&r["learn"]["check"]) } else { String::new() };
    let args = super::run::complete(&r, given)?;
    Ok(json!({"name": r["name"], "code": r["script"]["code"], "check": check, "args": args}))
}

/// Offered only when it was named on purpose or run again since, and when the request says most of its name. The words
/// of the request it was saved from say nothing: with them, 301 of 694 real requests got an offer, nearly all wrong.
pub fn fits(typed: &[String], r: &Value, cwd: &str) -> bool {
    let proven = r["named"] == true || r["stats"]["ok"].as_u64().unwrap_or(0) > 0;
    let name: HashSet<String> = store::words(&text(&r["name"]).replace('-', " ")).iter().map(|w| stem(w)).collect();
    let said = typed.iter().map(|w| stem(w)).collect::<HashSet<_>>().intersection(&name).count();
    proven
        && said >= FIT_WORDS
        && said * 2 > name.len()
        && same_place(&text(&r["script"]["project"]), &project_of(Path::new(cwd)).display().to_string())
}

fn values(r: &Value) -> BTreeMap<String, String> {
    r["params"].as_object().into_iter().flatten().map(|(k, v)| (k.clone(), text(v))).collect()
}

fn next_time(r: &Value) -> String {
    format!("-> again: {}", usage(r, &values(r)))
}

fn guess_name(code: &str) -> String {
    let inside = code.split('`').nth(1).unwrap_or("");
    let name = name_slug(inside, NAME_WORDS);
    if name.is_empty() { "script".to_string() } else { name }
}

fn task_words(prompt: Vec<String>, code: &str) -> Vec<String> {
    let in_code: HashSet<String> = store::words(code).iter().map(|w| stem(w)).collect();
    let (mut out, rest): (Vec<String>, Vec<String>) = prompt.into_iter().partition(|w| in_code.contains(&stem(w)));
    out.extend(rest);
    out.truncate(TAGS);
    out
}

fn kind_of(value: &str) -> Option<&'static str> {
    if MONTH.is_match(value) {
        Some("month")
    } else if DATE.is_match(value) {
        Some("date")
    } else if YEAR.is_match(value) {
        Some("year")
    } else {
        VALUE.find(value).filter(|m| m.as_str() == value).map(|_| "value")
    }
}

pub fn swap(r: &Value, typed: &[String]) -> BTreeMap<String, String> {
    let found: Vec<&String> = typed.iter().filter(|w| w.starts_with(|c: char| c.is_ascii_digit())).collect();
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in r["params"].as_object().into_iter().flatten() {
        let Some(kind) = kind_of(&text(v)) else { continue };
        if let Some(w) = found.iter().find(|w| kind_of(w) == Some(kind) && !out.values().any(|o| o == **w)) {
            out.insert(k.clone(), (*w).clone());
        }
    }
    out
}

fn key_for(value: &str, params: &mut Map<String, Value>) -> String {
    if let Some((k, _)) = params.iter().find(|(_, v)| v.as_str() == Some(value)) {
        return k.clone();
    }
    let kind = kind_of(value).unwrap_or("value");
    let (mut key, mut n) = (kind.to_string(), 2);
    while params.contains_key(&key) {
        key = format!("{kind}{n}");
        n += 1;
    }
    params.insert(key.clone(), json!(value));
    key
}

pub fn values_in(text: &str) -> Vec<String> {
    VALUE.find_iter(text).map(|m| m.as_str().to_string()).collect()
}

fn lift(code: &str, typed: &HashSet<String>) -> (String, Map<String, Value>) {
    let mut params = Map::new();
    let out = QUOTED.replace_all(code, |c: &Captures| {
        let lit = &c[0];
        if lit.contains('\\') || lit.contains("${") {
            return lit.to_string();
        }
        let q = &lit[..1];
        let done = VALUE
            .replace_all(lit, |v: &Captures| {
                if !typed.contains(&v[0]) {
                    return v[0].to_string();
                }
                let key = key_for(&v[0], &mut params);
                if q == "`" { format!("${{args.{key}}}") } else { format!("{q} + args.{key} + {q}") }
            })
            .into_owned();
        if q == "`" || done == lit {
            return done;
        }
        let (head, tail) = (format!("{q}{q} + "), format!(" + {q}{q}"));
        let done = done.strip_prefix(&head).unwrap_or(&done);
        done.strip_suffix(&tail).unwrap_or(done).to_string()
    });
    (out.into_owned(), params)
}

/// What the first line says the script does: `// open pull requests` -> `open-pull-requests`.
fn told_name(code: &str) -> String {
    code.trim_start()
        .strip_prefix("//")
        .map_or_else(String::new, |t| name_slug(&store::main_words(t.lines().next().unwrap_or("")), TOLD_WORDS))
}

fn free_name(home: &Path, base: &str) -> String {
    let (mut name, mut n) = (base.to_string(), 2);
    while file(home, &name).exists() {
        name = format!("{base}-{n}");
        n += 1;
    }
    name
}

struct Fresh<'a> {
    code: &'a str,
    hash: &'a str,
    args: &'a Value,
    calls: &'a Value,
}

fn renew(d: &Daemon, name: &str, new: &Fresh, word: &str, named: bool) -> Option<String> {
    let mut r = store::load(&d.home, name).ok().filter(|r| is_script(r) && !skills::is_skill(r))?;
    let version = r["version"].as_u64().unwrap_or(1) + 1;
    r["version"] = json!(version);
    r["script"]["code"] = json!(new.code);
    r["script"]["hash"] = json!(new.hash);
    r["script"]["calls"] = new.calls.clone();
    r["params"] = new.args.clone();
    r["flaky"] = json!(false);
    r["stats"]["recent"] = json!([]);
    if named {
        r["named"] = json!(true);
    }
    save(&d.home, &r).ok()?;
    Some(format!("{word} routine {name} (now v{version}) {}", next_time(&r)))
}

/// The name the AI gave with `--name` as a file name: `PR Status prüfen` -> `pr-status-pruefen`.
fn given_name(body: &Value) -> Option<String> {
    let t =
        text(&body["name"]).to_lowercase().replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss");
    let name = t.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("-");
    let name: String = name.chars().take(NAME_MAX).collect();
    let name = name.trim_end_matches('-');
    (!name.is_empty()).then(|| name.to_string())
}

/// The saved script a new one is the next version of: the one with the same `--name`, or, without
/// a name, a copy for the same task (`x`, `x-2`, ...) whose code is mostly the same both ways.
fn again(all: &[Value], base: &str, named: bool, code: &str) -> Option<String> {
    let copy_of = |n: &str| {
        n == base
            || (!named
                && n.strip_prefix(base)
                    .and_then(|t| t.strip_prefix('-'))
                    .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())))
    };
    all.iter()
        .filter(|r| is_script(r) && !skills::is_skill(r) && copy_of(&text(&r["name"])))
        .find(|r| named || close(&text(&r["script"]["code"]), code))
        .map(|r| text(&r["name"]))
}

fn recent(at: f64) -> bool {
    now() - at <= REPLACE_WITHIN_S
}

fn grew_from(old: &str, new: &str) -> bool {
    let set = |c: &str| store::words(c).into_iter().collect::<HashSet<String>>();
    let (a, b) = (set(old), set(new));
    let shared = a.intersection(&b).count();
    !a.is_empty() && b.len() > a.len() && shared as f64 >= GREW_SHARE * a.len() as f64
}

fn alike(a: &str, b: &str) -> bool {
    let set = |c: &str| store::words(c).into_iter().collect::<HashSet<String>>();
    let (a, b) = (set(a), set(b));
    let small = a.len().min(b.len());
    small > 0 && a.intersection(&b).count() as f64 >= GREW_SHARE * small as f64
}

/// Most words of the longer code are in the other one too: the same script, a bit changed. Short
/// scripts share `await`, `read` and `write` anyway, so the shorter side alone says too little.
fn close(a: &str, b: &str) -> bool {
    let set = |c: &str| store::words(c).into_iter().collect::<HashSet<String>>();
    let (a, b) = (set(a), set(b));
    let big = a.len().max(b.len());
    big > 0 && a.intersection(&b).count() as f64 >= GREW_SHARE * big as f64
}

pub fn absorb(home: &Path, ctx: &mut Ctx, skill: &Value) -> Vec<String> {
    let code = text(&skill["script"]["code"]);
    let mine = [hash(&code), hash(&text(&skill["learn"]["check"]))];
    let last = ctx.last_script.as_ref().filter(|(_, at, _)| recent(*at)).map(|(n, _, _)| n.clone());
    let mut gone = Vec::new();
    for r in load_all(home).into_iter().filter(|r| is_script(r) && !skills::is_skill(r)) {
        let (name, old) = (text(&r["name"]), text(&r["script"]["code"]));
        let same = mine.iter().any(|h| r["script"]["hash"] == h.as_str() || hash(&old) == *h);
        let tried = last.as_deref() == Some(name.as_str()) && alike(&old, &code);
        if (same || tried) && fs::remove_file(file(home, &name)).is_ok() {
            gone.push(name);
        }
    }
    if last.is_some_and(|n| gone.contains(&n)) {
        ctx.last_script = None;
    }
    gone
}

fn drop_outgrown(d: &Daemon, ctx: &Ctx, code: &str) -> Option<String> {
    let (name, at, _) = ctx.last_script.as_ref()?;
    let path = file(&d.home, name);
    let old: Value = serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
    let unused = old["stats"]["runs"].as_u64().unwrap_or(0) == 0;
    if !(recent(*at)
        && is_script(&old)
        && !skills::is_skill(&old)
        && unused
        && old["named"] != true
        && grew_from(&text(&old["script"]["code"]), code))
    {
        return None;
    }
    fs::remove_file(&path).ok()?;
    Some(name.clone())
}

fn saved(d: &Daemon, ctx: &mut Ctx, body: &Value) -> Result<String, Fail> {
    let code = text(&body["code"]);
    if code.trim().is_empty() {
        return Err(Fail::new("routine script needs the code"));
    }
    let h = hash(&code);
    let all = load_all(&d.home);
    let same = all.iter().filter(|r| r["script"]["hash"] == h.as_str()).max_by_key(|r| skills::is_skill(r));
    if let Some(mut same) = same.cloned() {
        same["stats"]["seen"] = json!(same["stats"]["seen"].as_u64().unwrap_or(1) + 1);
        let note = skills::offer_note(&mut same).map(|n| format!("\n{n}")).unwrap_or_default();
        save(&d.home, &same)?;
        let name = text(&same["name"]);
        if skills::is_skill(&same) {
            return Ok(format!("this script is the skill {name} -> next time: {}", skills::usage_of(&same)));
        }
        return Ok(format!("saved before {}{note}", next_time(&same)));
    }
    let t0 = now() - body["ms"].as_f64().unwrap_or(0.0) / 1000.0;
    let prompts = d.prompts_of(&ctx.sid);
    let typed: HashSet<String> =
        prompt_at(&prompts, t0).into_iter().filter(|w| w.starts_with(|c: char| c.is_ascii_digit())).collect();
    let given = body["args"].as_object().cloned().unwrap_or_default();
    let (code, args) = if given.is_empty() { lift(&code, &typed) } else { (code, given) };
    let args = Value::Object(args);
    let new = Fresh { code: &code, hash: &h, args: &args, calls: &body["calls"] };
    if let Some((name, at)) = ctx.broken_script.take()
        && recent(at)
        && let Some(note) = renew(d, &name, &new, "fixed", false)
    {
        return Ok(note);
    }
    let all = kept(&d.home, all);
    let tags = task_words(prompt_words(&prompts, t0, &args, PROMPT_WORDS), &code);
    let said = name_slug(&tags.join(" "), NAME_WORDS);
    let given = given_name(body);
    let named = given.is_some();
    let told = told_name(&code);
    let said = if told.is_empty() { said } else { told };
    let guessed = !named && said.is_empty();
    let base = given.unwrap_or_else(|| if guessed { guess_name(&code) } else { said });
    let last = ctx.last_script.clone().filter(|(_, at, last)| !named && *last == base && recent(*at)).map(|(n, ..)| n);
    // Two scripts of one request are often two tasks: only one that looks like the last one takes its place.
    let last =
        last.filter(|n| all.iter().any(|r| r["name"] == n.as_str() && alike(&text(&r["script"]["code"]), &code)));
    if let Some(name) = last.or_else(|| (!guessed).then(|| again(&all, &base, named, &code)).flatten())
        && let Some(note) = renew(d, &name, &new, "updated", named)
    {
        ctx.last_script = Some((name, now(), base));
        return Ok(note);
    }
    let replaced = drop_outgrown(d, ctx, &code);
    let name = free_name(&d.home, &base);
    ctx.last_script = Some((name.clone(), now(), base));
    let r = json!({
        "name": name, "version": 1, "source": "script", "created": local_now().chars().take(16).collect::<String>(),
        "params": args, "steps": [], "check": null, "cost": code.chars().count() / 4 + 1, "tags": tags,
        "script": {"code": code, "hash": h, "calls": body["calls"], "project": body["project"]},
        "stats": {"runs": 0, "ok": 0, "fail": 0, "ms": 0, "saved": 0, "seen": 1, "recent": []},
        "flaky": false, "named": named
    });
    save(&d.home, &r)?;
    let was = replaced.map(|old| format!(" (replaces {old}, an earlier try at this task)")).unwrap_or_default();
    let rename = if guessed {
        format!(" (name it after what it does: wisply routine rename {name} <what-it-does>; next script: --name)")
    } else {
        String::new()
    };
    Ok(format!("saved{was} {}{rename}", next_time(&r)))
}

fn ran(d: &Daemon, ctx: &mut Ctx, body: &Value) -> Result<String, Fail> {
    let mut r = store::load(&d.home, &text(&body["routine"]))?;
    if skills::is_skill(&r) {
        return Ok(skills::ran(&d.home, r, body));
    }
    let name = text(&r["name"]);
    let ok = body["ok"] == true;
    let typed = usage(&r, &BTreeMap::new()).chars().count() / 4 + 1;
    let err = body["error"].as_str().map(str::to_string);
    store::record(&d.home, &mut r, ok, body["ms"].as_f64().unwrap_or(0.0), typed, err);
    // The script that runs this one tells its AI what happened, and that script is the one to fix.
    if body["nested"] == true {
        return Ok(String::new());
    }
    if ok {
        ctx.broken_script = None;
        let note = skills::offer_note(&mut r);
        if note.is_some() {
            let _ = save(&d.home, &r);
        }
        return Ok(note.unwrap_or_default());
    }
    if body["error"].as_str().is_some_and(store::away) {
        return Ok(store::away_note(&format!("routine {name}")));
    }
    ctx.broken_script = Some((name.clone(), now()));
    Ok(format!(
        "routine {name} failed -> try: fix the script and run it with wisply codemode, the next working one replaces {name}"
    ))
}

pub fn command(d: &Daemon, ctx: &mut Ctx, rest: &[String]) -> Result<String, Fail> {
    let raw = rest.first().ok_or_else(|| Fail::new("routine script needs a report"))?;
    let body: Value = serde_json::from_str(raw).map_err(|e| Fail::new(format!("routine script got bad json ({e})")))?;
    if body["routine"].is_string() {
        return ran(d, ctx, &body);
    }
    ctx.ep = super::Episode::default();
    saved(d, ctx, &body)
}

pub fn handoff(ctx: &Ctx, c: &Call, name: &str, params: &BTreeMap<String, String>) -> Result<String, Fail> {
    if !ctx.run_stack.is_empty() {
        return Err(Fail::hint(
            format!("{name} is a script routine and cannot run inside routine {}", ctx.run_stack.join(" > ")),
            format!("wisply run {name} on its own"),
        ));
    }
    let pairs: Vec<(String, String)> = params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    Ok(wisply_proto::handoff_line(name, &pairs, c.on("yes")))
}

pub fn show(r: &Value) -> Vec<String> {
    let code = text(&r["script"]["code"]);
    let lines: Vec<&str> = code.lines().collect();
    let mut out: Vec<String> =
        lines.iter().take(SHOW_LINES).enumerate().map(|(i, l)| format!("{:>3} {l}", i + 1)).collect();
    if lines.len() > SHOW_LINES {
        out.push(format!("... {} more lines", lines.len() - SHOW_LINES));
    }
    out
}

pub fn prune(home: &Path) {
    kept(home, load_all(home));
}

/// Takes the scripts nobody ran for long out of the folder and gives back the others.
fn kept(home: &Path, all: Vec<Value>) -> Vec<Value> {
    let few = stamp(now() - FEW_RUNS_DAYS * DAY_S);
    let many = stamp(now() - MANY_RUNS_DAYS * DAY_S);
    let old = |r: &Value| {
        let last =
            r["stats"]["last"].as_str().filter(|l| !l.is_empty()).map_or_else(|| text(&r["created"]), str::to_string);
        let limit = if r["stats"]["runs"].as_u64().unwrap_or(0) >= MANY_RUNS { &many } else { &few };
        is_script(r) && !skills::is_skill(r) && r["named"] != true && last.len() == 16 && last < *limit
    };
    let (gone, stay): (Vec<Value>, Vec<Value>) = all.into_iter().partition(old);
    for r in gone {
        let _ = fs::remove_file(file(home, &text(&r["name"])));
    }
    stay
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
