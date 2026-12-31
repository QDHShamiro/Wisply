use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::json;

static RUNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\brun\.(\w+)\s*\(|\brun\(\s*["'`]([^"'`]+)["'`]|\bwisply(?:`|\s+)run\s+([\w-]+)"#).expect("runs")
});
/// A line that does nothing but run a saved script.
static ONLY_RUNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:return\s+)?(?:await\s+)?(?:run\b|wisply`run\s)[^\n]*\s*$").expect("only runs")
});
/// How many saved scripts are looked at before a script that runs them starts.
const INSIDE_MAX: usize = 20;
const SECRET_KEYS: [&str; 6] = ["token", "secret", "pass", "key", "auth", "cookie"];
const SECRET_CODE: [&str; 2] = ["--env", "@secret"];
pub struct Report<'a> {
    pub code: &'a str,
    pub args: &'a BTreeMap<String, String>,
    pub routine: Option<&'a str>,
    pub name: Option<&'a str>,
    pub calls: usize,
    pub ms: u64,
    pub ok: bool,
    pub secret: bool,
    pub error: Option<&'a str>,
    pub checked: bool,
    pub rounds: usize,
    pub dry: bool,
}

pub fn code_of(home: &Path, name: &str) -> Result<String, String> {
    crate::daemon::script_code(home, name)
        .ok_or_else(|| format!("no saved script routine \"{name}\" -> try: wisply routines"))
}

/// The code with that of the saved scripts it runs, and of those they run: a risky step in one of them stops the
/// script before it starts, not halfway.
pub fn whole(home: &Path, code: &str) -> String {
    let (mut all, mut seen, mut from) = (code.to_string(), Vec::new(), 0);
    while from < all.len() && seen.len() < INSIDE_MAX {
        let next = all[from..].to_string();
        from = all.len();
        for c in RUNS.captures_iter(&next) {
            let Some(name) = c.iter().skip(1).flatten().next().map(|m| m.as_str()) else { continue };
            let Some((name, code)) = crate::daemon::script_like(home, name) else { continue };
            if !seen.contains(&name) && seen.len() < INSIDE_MAX {
                seen.push(name);
                all.push('\n');
                all.push_str(&code);
            }
        }
    }
    all
}

fn secret_args(args: &BTreeMap<String, String>) -> bool {
    args.keys().any(|k| {
        let k = k.to_lowercase();
        SECRET_KEYS.iter().any(|w| k.contains(w))
    })
}

pub fn worth_saving(r: &Report<'_>) -> bool {
    r.routine.is_none()
        && r.ok
        && r.calls > 0
        && !ONLY_RUNS.is_match(r.code)
        && !r.secret
        && !secret_args(r.args)
        && !SECRET_CODE.iter().any(|w| r.code.contains(w))
}

pub fn tell(home: &Path, cwd: &Path, sid: &str, r: &Report<'_>) -> Option<String> {
    let body = match r.routine {
        Some(name) => json!({
            "routine": name, "ok": r.ok, "ms": r.ms, "error": r.error, "checked": r.checked, "rounds": r.rounds,
            "dry": r.dry
        }),
        None if worth_saving(r) && crate::daemon::config_on(&crate::daemon::load_config(home), "codemode_save") => {
            json!({
                "code": r.code,
                "name": r.name,
                "args": r.args,
                "calls": r.calls,
                "ms": r.ms,
                "project": crate::daemon::script_project(cwd).display().to_string(),
            })
        }
        None => return None,
    };
    let argv = ["routine".to_string(), "script".to_string(), body.to_string()];
    let (code, out) = crate::client::ask_as(home, &argv, sid, None, cwd).ok()?;
    (code == 0 && !out.trim().is_empty()).then(|| out.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clean_scripts_that_did_something_are_worth_saving() {
        let mut args = BTreeMap::new();
        args.insert("pr".to_string(), "101".to_string());
        let base = Report {
            code: "await $`a`; await $`b`",
            args: &args,
            routine: None,
            name: None,
            calls: 2,
            ms: 9,
            ok: true,
            secret: false,
            error: None,
            checked: false,
            rounds: 0,
            dry: false,
        };
        assert!(worth_saving(&base));
        assert!(worth_saving(&Report { calls: 1, ..base }) && !worth_saving(&Report { calls: 0, ..base }));
        for only in ["await run.prStatus({pr: 5})", "return await run('x')\n", "wisply`run x pr=5`"] {
            assert!(!worth_saving(&Report { code: only, ..base }), "{only}");
        }
        assert!(worth_saving(&Report { code: "const a = await run.x();\nawait $`b ${a}`", ..base }));
        assert!(!worth_saving(&Report { ok: false, ..base }));
        assert!(!worth_saving(&Report { secret: true, ..base }));
        assert!(!worth_saving(&Report { routine: Some("x"), ..base }));
        assert!(!worth_saving(&Report { code: "await wisply`fill Pass @secret --env PW`", ..base }));
        let mut keyed = BTreeMap::new();
        keyed.insert("api_token".to_string(), "abc".to_string());
        assert!(!worth_saving(&Report { args: &keyed, ..base }));
    }

    #[test]
    fn the_scripts_a_script_runs_are_read_before_it_starts() {
        let home = std::env::temp_dir().join(format!("wisply-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(home.join("routines")).unwrap();
        for (name, code) in [("pr-2-status", "await run('deep')"), ("deep", "await $`deep one`; await run.pr2Status()")]
        {
            let r = json!({"name": name, "steps": [], "script": {"code": code}});
            std::fs::write(home.join("routines").join(format!("{name}.json")), r.to_string()).unwrap();
        }
        let all = whole(&home, "await run.pr2Status({a: 1})");
        assert_eq!(all, "await run.pr2Status({a: 1})\nawait run('deep')\nawait $`deep one`; await run.pr2Status()");
        assert_eq!(whole(&home, "wisply`run deep x=1`").lines().count(), 3);
        assert_eq!(whole(&home, "await run.nope()"), "await run.nope()");
        let _ = std::fs::remove_dir_all(&home);
    }
}
