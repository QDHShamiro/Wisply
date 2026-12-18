use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use super::files::{self, Ignore};
use super::report::{Hit, Meta, Sev};

const MAX_NAMES: usize = 150;
const THREADS: usize = 8;
const WAIT: Duration = Duration::from_secs(12);
const AGENT_NAME: &str = "wisply-slop/1 (package name check)";
const NPM: &str = "https://registry.npmjs.org/";
const PYPI: &str = "https://pypi.org/pypi/";
const NPM_GROUPS: &[&str] = &["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"];
const INDEX_FLAGS: &[&str] = &["--index-url", "--extra-index-url", "-i ", "--find-links", "-f "];

pub const CHECKS: &[Meta] = &[Meta {
    id: "sec.unknown-package",
    sev: Sev::High,
    why: "this package does not exist on the public registry; AI tools invent names that attackers then register",
    fix: "check the exact name on npmjs.com or pypi.org; a private one goes in .slopignore as package:<name>",
}];

static NPM_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(@[a-z0-9][a-z0-9._~-]*/)?[a-z0-9._~-]+$").expect("npm name"));
static PY_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Za-z0-9][A-Za-z0-9._-]*)").expect("py name"));
static PY_SEP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-_.]+").expect("py sep"));
static NPMRC_SCOPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*(@[^:\s]+):registry\s*=").expect("npmrc scope"));
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent(AGENT_NAME)
        .timeout_global(Some(WAIT))
        .build()
        .into()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Registry {
    Npm,
    Pypi,
}

#[derive(Debug, Clone, PartialEq)]
struct Wanted {
    registry: Registry,
    name: String,
    file: String,
    line: usize,
    other_index: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Answer {
    Found,
    Missing,
    Failed,
}

fn line_of(text: &str, needle: &str) -> usize {
    text.lines().position(|l| l.contains(needle)).map_or(0, |i| i + 1)
}

fn alias_name(alias: &str) -> String {
    let from = usize::from(alias.starts_with('@'));
    let end = alias[from..].find('@').map_or(alias.len(), |i| i + from);
    alias[..end].to_string()
}

fn npm_names(file: &str, text: &str, own: &HashSet<String>, private: &[String]) -> Vec<Wanted> {
    let Ok(json) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let mut out = Vec::new();
    for group in NPM_GROUPS {
        let Some(map) = json.get(group).and_then(Value::as_object) else { continue };
        for (name, spec) in map {
            let spec = spec.as_str().unwrap_or("");
            let real = match spec.strip_prefix("npm:") {
                Some(alias) => alias_name(alias),
                None if spec.contains('/') || spec.contains(':') => continue,
                None => name.clone(),
            };
            let scope_private = private.iter().any(|s| real.starts_with(&format!("{s}/")));
            if own.contains(&real) || scope_private || !NPM_NAME.is_match(&real) {
                continue;
            }
            let line = line_of(text, &format!("\"{name}\""));
            out.push(Wanted { registry: Registry::Npm, name: real, file: file.into(), line, other_index: false });
        }
    }
    out
}

fn normalize(name: &str) -> String {
    PY_SEP.replace_all(&name.to_lowercase(), "-").into_owned()
}

fn requirement(spec: &str) -> Option<(String, String)> {
    let spec = spec.trim();
    let local = spec.starts_with(['-', '#', '.', '/']) || spec.contains("://") || spec.contains('@');
    if spec.is_empty() || local {
        return None;
    }
    PY_NAME.captures(spec).map(|c| (normalize(&c[1]), c[1].to_string()))
}

fn requirements(file: &str, text: &str) -> Vec<Wanted> {
    let other_index = text.lines().any(|l| INDEX_FLAGS.iter().any(|f| l.trim_start().starts_with(f)));
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.split(" #").next().unwrap_or("");
        if let Some((name, _)) = requirement(line) {
            out.push(Wanted { registry: Registry::Pypi, name, file: file.into(), line: i + 1, other_index });
        }
    }
    out
}

fn strings(value: Option<&toml::Value>) -> Vec<String> {
    value.and_then(toml::Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
}

fn local_source(value: &toml::Value) -> bool {
    value.as_table().is_some_and(|t| ["path", "git", "url", "workspace"].iter().any(|k| t.contains_key(*k)))
}

fn poetry_names(poetry: &toml::Value) -> Vec<String> {
    let mut tables = vec![poetry.get("dependencies"), poetry.get("dev-dependencies")];
    if let Some(groups) = poetry.get("group").and_then(toml::Value::as_table) {
        tables.extend(groups.values().map(|g| g.get("dependencies")));
    }
    let mut out = Vec::new();
    for table in tables.into_iter().flatten().filter_map(toml::Value::as_table) {
        out.extend(table.iter().filter(|(k, v)| *k != "python" && !local_source(v)).map(|(k, _)| k.clone()));
    }
    out
}

fn pyproject(file: &str, text: &str, own: &HashSet<String>) -> Vec<Wanted> {
    let Ok(doc) = text.parse::<toml::Table>() else { return Vec::new() };
    let project = doc.get("project");
    let tool = doc.get("tool");
    let mut specs = strings(project.and_then(|p| p.get("dependencies")));
    let optional = project.and_then(|p| p.get("optional-dependencies")).and_then(toml::Value::as_table);
    specs.extend(optional.into_iter().flat_map(|t| t.values()).flat_map(|v| strings(Some(v))));
    let groups = doc.get("dependency-groups").and_then(toml::Value::as_table);
    specs.extend(groups.into_iter().flat_map(|t| t.values()).flat_map(|v| strings(Some(v))));
    specs.extend(tool.and_then(|t| t.get("poetry")).map(poetry_names).unwrap_or_default());
    let sources = tool.and_then(|t| t.get("uv")).and_then(|u| u.get("sources")).and_then(toml::Value::as_table);
    let local: HashSet<String> = sources.into_iter().flat_map(|t| t.keys()).map(|k| normalize(k)).collect();
    let other_index = ["poetry", "uv", "pdm"].iter().any(|t| {
        let tool = tool.and_then(|v| v.get(*t));
        tool.is_some_and(|v| v.get("source").is_some() || v.get("index").is_some())
    });
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for spec in specs {
        let Some((name, raw)) = requirement(&spec) else { continue };
        if own.contains(&name) || local.contains(&name) || !seen.insert(name.clone()) {
            continue;
        }
        let line = line_of(text, &raw);
        out.push(Wanted { registry: Registry::Pypi, name, file: file.into(), line, other_index });
    }
    out
}

fn base(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn collect(root: &Path, names: &[String], ignore: &Ignore) -> Vec<Wanted> {
    let usable = |n: &&String| !files::is_test(n) && !ignore.path(n);
    let manifests: Vec<(&String, String)> = names
        .iter()
        .filter(usable)
        .filter(|n| {
            let file = base(n);
            file == "package.json" || file == "pyproject.toml" || file == ".npmrc" || file.starts_with("requirements")
        })
        .filter_map(|n| std::fs::read_to_string(root.join(n)).ok().map(|t| (n, t)))
        .collect();
    let mut own = HashSet::new();
    let mut private = Vec::new();
    for (name, text) in &manifests {
        match base(name) {
            "package.json" => {
                let json = serde_json::from_str::<Value>(text).ok();
                own.extend(json.and_then(|j| j.get("name").and_then(Value::as_str).map(String::from)));
            }
            "pyproject.toml" => {
                let doc = text.parse::<toml::Table>().ok();
                let own_name = doc.and_then(|d| d.get("project")?.get("name")?.as_str().map(normalize));
                own.extend(own_name);
            }
            ".npmrc" => private.extend(NPMRC_SCOPE.captures_iter(text).map(|c| c[1].to_string())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (name, text) in &manifests {
        let file = base(name);
        match file {
            "package.json" => out.extend(npm_names(name, text, &own, &private)),
            "pyproject.toml" => out.extend(pyproject(name, text, &own)),
            _ if file.starts_with("requirements") && file.ends_with(".txt") => out.extend(requirements(name, text)),
            _ => {}
        }
    }
    out.retain(|w| !ignore.package(&w.name));
    out
}

fn url(registry: Registry, name: &str) -> String {
    match registry {
        Registry::Npm => format!("{NPM}{}", name.replacen('/', "%2f", 1)),
        Registry::Pypi => format!("{PYPI}{name}/json"),
    }
}

fn ask(registry: Registry, name: &str) -> Answer {
    let mut request = AGENT.get(url(registry, name));
    if registry == Registry::Npm {
        request = request.header("accept", "application/vnd.npm.install-v1+json");
    }
    match request.call() {
        Ok(r) if r.status().is_success() => Answer::Found,
        Ok(r) if r.status().as_u16() == 404 => Answer::Missing,
        _ => Answer::Failed,
    }
}

fn ask_all(unique: &[(Registry, String)]) -> Vec<Answer> {
    let mut answers = vec![Answer::Failed; unique.len()];
    let chunk = unique.len().div_ceil(THREADS).max(1);
    std::thread::scope(|s| {
        for (slots, names) in answers.chunks_mut(chunk).zip(unique.chunks(chunk)) {
            s.spawn(move || {
                for (slot, (registry, name)) in slots.iter_mut().zip(names) {
                    *slot = ask(*registry, name);
                }
            });
        }
    });
    answers
}

fn hit(w: &Wanted) -> Hit {
    let site = if w.registry == Registry::Npm { "npm" } else { "PyPI" };
    let scoped = w.registry == Registry::Npm && w.name.starts_with('@');
    let detail = match (scoped, w.other_index) {
        (true, _) => format!("{} on {site}, or a private package", w.name),
        (_, true) => format!("{} on {site}; the project also uses another index", w.name),
        _ => format!("{} on {site}", w.name),
    };
    let hit = CHECKS[0].hit(&w.file, w.line).more(detail);
    if scoped || w.other_index { hit.sev(Sev::Medium) } else { hit }
}

fn judge(wanted: &[Wanted], unique: &[(Registry, String)], answers: &[Answer]) -> Vec<Hit> {
    let missing: BTreeMap<&(Registry, String), ()> =
        unique.iter().zip(answers).filter(|(_, a)| **a == Answer::Missing).map(|(u, _)| (u, ())).collect();
    wanted.iter().filter(|w| missing.contains_key(&(w.registry, w.name.clone()))).map(hit).collect()
}

pub fn check(root: &Path, names: &[String], ignore: &Ignore) -> Result<(Vec<Hit>, usize), String> {
    let wanted = collect(root, names, ignore);
    if wanted.is_empty() {
        return Ok((Vec::new(), 0));
    }
    let mut unique: Vec<(Registry, String)> = wanted.iter().map(|w| (w.registry, w.name.clone())).collect();
    unique.sort();
    unique.dedup();
    unique.truncate(MAX_NAMES);
    let answers = ask_all(&unique);
    if answers.iter().all(|a| *a == Answer::Failed) {
        return Err("npm and PyPI did not answer".into());
    }
    Ok((judge(&wanted, &unique, &answers), unique.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_give_registry_names_and_skip_local_ones() {
        let pkg = r#"{"name":"app","dependencies":{"react":"^19","huggingface-cli":"1.0.0","@acme/ui":"workspace:*","left":"file:../left","alias":"npm:@scope/real@^2","gh":"user/repo","@corp/secret":"^1","app":"*"},"devDependencies":{"vitest":"^3"}}"#;
        let own = HashSet::from(["app".to_string()]);
        let private = vec!["@corp".to_string()];
        let names: Vec<String> = npm_names("package.json", pkg, &own, &private).into_iter().map(|w| w.name).collect();
        assert_eq!(names, ["react", "huggingface-cli", "@scope/real", "vitest"]);
        let req = "requests>=2.31\n# note\nFlask_Login==0.6  # login\n-e .\ngit+https://x/y.git\nnumpy ; python_version>'3'\npkg @ https://x/pkg.whl\n";
        let got: Vec<(String, usize)> = requirements("r.txt", req).into_iter().map(|w| (w.name, w.line)).collect();
        assert_eq!(got, [("requests".to_string(), 1), ("flask-login".to_string(), 3), ("numpy".to_string(), 6)]);
        let py = "[project]\nname = \"me\"\ndependencies = [\"httpx>=0.27\", \"Pydantic[email]\", \"me[dev]\", \"mylib\"]\n[project.optional-dependencies]\ndev = [\"pytest\"]\n[tool.poetry.dependencies]\npython = \"^3.12\"\nrich = \"^13\"\nlocal = { path = \"../local\" }\n[tool.uv.sources]\nmylib = { workspace = true }\n";
        let own = HashSet::from(["me".to_string()]);
        let got: Vec<(String, usize)> =
            pyproject("pyproject.toml", py, &own).into_iter().map(|w| (w.name, w.line)).collect();
        assert_eq!(got, [("httpx".into(), 3), ("pydantic".into(), 3), ("pytest".into(), 5), ("rich".into(), 8)]);
    }

    #[test]
    fn missing_names_become_hits_with_the_right_weight() {
        let wanted = vec![
            Wanted {
                registry: Registry::Npm,
                name: "react-hook-magic".into(),
                file: "package.json".into(),
                line: 4,
                other_index: false,
            },
            Wanted {
                registry: Registry::Npm,
                name: "@acme/ui".into(),
                file: "package.json".into(),
                line: 5,
                other_index: false,
            },
            Wanted {
                registry: Registry::Pypi,
                name: "requests".into(),
                file: "r.txt".into(),
                line: 1,
                other_index: false,
            },
        ];
        let unique: Vec<(Registry, String)> = wanted.iter().map(|w| (w.registry, w.name.clone())).collect();
        let hits = judge(&wanted, &unique, &[Answer::Missing, Answer::Missing, Answer::Found]);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].sev, hits[0].at()), (Sev::High, "package.json:4".to_string()));
        assert_eq!(hits[1].sev, Sev::Medium);
        assert!(hits[1].why.contains("private"));
        assert_eq!(url(Registry::Npm, "@acme/ui"), "https://registry.npmjs.org/@acme%2fui");
        assert_eq!(url(Registry::Pypi, "flask-login"), "https://pypi.org/pypi/flask-login/json");
        assert_eq!(alias_name("@scope/real@^2"), "@scope/real");
        assert_eq!(alias_name("left-pad@1"), "left-pad");
    }
}
