//! Which databases a project knows: SQLite files, addresses and login blocks in its settings.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;

use crate::address::{Kind, Secret, Server, Target, Tls, parse};

const DEPTH: usize = 7;
const ENTRIES: usize = 40_000;
const LOOK: Duration = Duration::from_secs(2);
const SETTINGS: usize = 600;
const SETTINGS_BYTES: u64 = 256 * 1024;
const SOURCES: usize = 40;
const HEAD: &[u8] = b"SQLite format 3\0";
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "appdata",
    "target",
    "dist",
    "build",
    "out",
    "vendor",
    "venv",
    "__pycache__",
    "coverage",
    "libraries",
    "cache",
    "caches",
    "logs",
    "region",
    "entities",
    "poi",
    "playerdata",
    "assets",
    "locales",
    "lang",
    "translations",
];
const FILES: &[&str] = &["db", "sqlite", "sqlite3", "db3", "s3db"];
const TEXTS: &[&str] = &["env", "yml", "yaml", "toml", "json", "properties", "ini", "conf", "cfg"];
const NOT_SETTINGS: &[&str] = &["package.json", "package-lock.json", "composer.lock", "tsconfig.json", "messages.yml"];
const EXAMPLES: &[&str] = &["example", "sample", "template", "dist"];

/// Blocks with a host and a login that are no SQL database.
const OTHERS: &[&str] =
    &["mongo", "mongodb", "mail", "smtp", "rabbitmq", "rabbit", "influx", "influxdb", "ftp", "sftp", "ssh"];
const NO_SERVER: &[&str] = &["sqlite", "sqlite3", "h2", "flatfile", "file", "yaml", "yml", "json", "local", "none"];

static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(?:jdbc:)?(?:postgres(?:ql)?|mysql2?|mariadb|rediss?|valkeys?|sqlite3?|file)(?:\+\w+)?:[^\s"'<>,;`]+"#,
    )
    .expect("address")
});
static HOLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$\{(\w+)(?::?-([^}]*))?\}|\$(\w+)|%(\w+)%").expect("hole"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    /// The file that names it, with the line.
    pub place: String,
    pub target: Target,
}

/// The project a folder belongs to: the nearest one above it with a `.git`, else the folder itself.
pub fn root_of(cwd: &Path) -> PathBuf {
    cwd.ancestors().find(|p| p.join(".git").exists()).unwrap_or(cwd).to_path_buf()
}

pub fn sources(root: &Path) -> Vec<Source> {
    let (mut files, mut settings) = (Vec::new(), Vec::new());
    walk(root, &mut files, &mut settings);
    let mut out: Vec<Source> = Vec::new();
    let mut add = |s: Source| {
        if !out.iter().any(|o| o.target == s.target) {
            out.push(s);
        }
    };
    settings.sort();
    for path in settings.iter().take(SETTINGS) {
        let Ok(text) = fs::read_to_string(path) else { continue };
        let rel = relative(root, path);
        named(&rel, &text, path.parent().unwrap_or(root)).into_iter().for_each(&mut add);
    }
    files.sort();
    for path in files {
        let name = relative(root, &path);
        add(Source { name, place: String::new(), target: Target::File(path) });
    }
    out.truncate(SOURCES);
    out
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn walk(root: &Path, files: &mut Vec<PathBuf>, settings: &mut Vec<PathBuf>) {
    let t0 = Instant::now();
    let mut seen = 0;
    let mut next = vec![root.to_path_buf()];
    for _ in 0..DEPTH {
        for dir in std::mem::take(&mut next) {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                seen += 1;
                if seen > ENTRIES || t0.elapsed() > LOOK {
                    return;
                }
                let (Ok(kind), name) = (e.file_type(), e.file_name().to_string_lossy().to_lowercase()) else {
                    continue;
                };
                if kind.is_dir() {
                    if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str()) {
                        next.push(e.path());
                    }
                    continue;
                }
                let end = name.rsplit_once('.').map_or("", |(_, end)| end);
                if FILES.contains(&end) {
                    if is_sqlite(&e.path()) {
                        files.push(e.path());
                    }
                } else if is_settings(&name, end) && e.metadata().is_ok_and(|m| m.len() <= SETTINGS_BYTES) {
                    settings.push(e.path());
                }
            }
        }
    }
}

fn is_sqlite(path: &Path) -> bool {
    let mut head = [0u8; 16];
    File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head == HEAD
}

fn is_settings(name: &str, end: &str) -> bool {
    let env = name.starts_with(".env");
    (env || TEXTS.contains(&end))
        && !NOT_SETTINGS.contains(&name)
        && !EXAMPLES.iter().any(|x| name.split(['.', '-', '_']).any(|w| w == *x))
}

/// One setting of a file: its path in lower case (`database.mysql.host`), how the file writes it, value and line.
#[derive(Debug, Clone, PartialEq)]
struct Key {
    path: String,
    shown: String,
    value: String,
    line: usize,
}

/// `dbHost`, `DB_HOST`, `db-host` and the key `db:host` are the same words.
pub fn words(path: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut lower = false;
    for c in path.chars() {
        if ['.', '_', '-', ' ', ':'].contains(&c) || c.is_uppercase() && lower {
            out.push(String::new());
        }
        lower = c.is_lowercase() || c.is_ascii_digit();
        if c.is_alphanumeric() {
            out.last_mut().expect("one").extend(c.to_lowercase());
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

fn unquoted(value: &str) -> String {
    let v = value.trim();
    match v.chars().next() {
        Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or_default().to_string(),
        _ => v.split(" #").next().unwrap_or(v).trim().trim_end_matches(',').to_string(),
    }
}

fn from_json(v: &Value, path: &str, out: &mut Vec<Key>) {
    let mut one = |value: String| {
        out.push(Key { path: path.to_lowercase(), shown: path.into(), value, line: 0 });
    };
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                from_json(v, &if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, out);
            }
        }
        Value::Array(a) => a.iter().take(50).for_each(|v| from_json(v, path, out)),
        Value::String(s) => one(s.clone()),
        Value::Number(n) => one(n.to_string()),
        Value::Bool(b) => one(b.to_string()),
        _ => {}
    }
}

/// The settings of a file, read line by line: enough for host, user and password, whatever else is in it.
fn keys(file: &str, text: &str) -> Vec<Key> {
    let name = file.rsplit('/').next().unwrap_or(file).to_lowercase();
    let mut out = Vec::new();
    if name.ends_with(".json") {
        if let Ok(v) = serde_json::from_str::<Value>(text) {
            from_json(&v, "", &mut out);
        }
        return out;
    }
    let yaml = name.ends_with(".yml") || name.ends_with(".yaml");
    let mut above: Vec<(usize, String)> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(['#', ';', '!']) {
            continue;
        }
        if !yaml && line.starts_with('[') {
            let section = line.trim_matches(|c| c == '[' || c == ']').trim().trim_matches('"');
            above = vec![(0, section.to_string())];
            continue;
        }
        let item = line.strip_prefix("- ").map(str::trim);
        let indent = raw.len() - raw.trim_start().len();
        if yaml {
            above.retain(|(at, _)| *at < indent + usize::from(item.is_some()));
        }
        let body = item.unwrap_or(line);
        let pair = if yaml {
            body.split_once(": ").or_else(|| body.strip_suffix(':').map(|k| (k, "")))
        } else {
            body.strip_prefix("export ").unwrap_or(body).split_once('=')
        };
        // `- POSTGRES_USER=app` and `- "5433:5432"` in a compose file.
        let bare = item.map(|w| w.trim_matches(['"', '\'']));
        let (key, value) = match (pair.or_else(|| bare.and_then(|w| w.split_once('='))), bare) {
            (Some(pair), _) => pair,
            (None, Some(whole)) => ("", whole),
            (None, None) => continue,
        };
        let key = key.trim().trim_matches(['"', '\'']);
        let mut path: Vec<&str> = above.iter().map(|(_, k)| k.as_str()).collect();
        if !key.is_empty() {
            path.push(key);
        }
        let shown = path.join(".");
        if value.trim().is_empty() && yaml && !key.is_empty() {
            above.push((indent, key.to_string()));
            continue;
        }
        out.push(Key { path: shown.to_lowercase(), shown, value: unquoted(value), line: i + 1 });
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    Host,
    Port,
    User,
    Password,
    Db,
    Type,
}

/// What a setting is for, and the words before it that hold a login together.
fn role(shown: &str) -> Option<(String, Role)> {
    let w = words(shown);
    let (last, before) = w.split_last()?;
    let pair = before.last().map(String::as_str);
    let role = match last.as_str() {
        "host" | "hostname" | "server" | "address" | "addr" | "ip" => Role::Host,
        "port" => Role::Port,
        "user" | "username" | "login" => Role::User,
        "password" | "passwd" | "pass" | "pw" | "pwd" => Role::Password,
        "database" | "db" | "dbname" | "schema" => Role::Db,
        "name" => match pair {
            Some("user") => return Some((before[..before.len() - 1].join("."), Role::User)),
            Some("host") => return Some((before[..before.len() - 1].join("."), Role::Host)),
            _ => Role::Db,
        },
        "type" | "driver" | "connection" | "dialect" | "engine" | "client" | "backend" | "method" | "mode" => {
            Role::Type
        }
        _ => return None,
    };
    Some((before.join("."), role))
}

/// Fills `${NAME}` from the same file; `None` when one of them is not there.
fn filled(value: &str, all: &[Key]) -> Option<String> {
    let mut missing = false;
    let out = HOLE.replace_all(value, |c: &regex::Captures<'_>| {
        let name = c.get(1).or(c.get(3)).or(c.get(4)).map_or("", |m| m.as_str());
        let known = all.iter().find(|k| k.shown.eq_ignore_ascii_case(name)).map(|k| k.value.clone());
        known.or_else(|| c.get(2).map(|m| m.as_str().to_string())).unwrap_or_else(|| {
            // A `$` inside a password is no hole.
            if c.get(1).is_some() {
                missing = true;
            }
            c[0].to_string()
        })
    });
    let out = out.into_owned();
    (!missing).then_some(out)
}

fn named(file: &str, text: &str, base: &Path) -> Vec<Source> {
    let all = keys(file, text);
    let place = |line: usize| if line == 0 { file.to_string() } else { format!("{file}:{line}") };
    let mut out = Vec::new();
    for k in &all {
        for m in ADDRESS.find_iter(&k.value) {
            let Some(target) = filled(&k.value[m.start()..], &all).and_then(|v| {
                let whole = ADDRESS.find(&v)?.as_str().to_string();
                parse(&whole, base)
            }) else {
                continue;
            };
            // An address of a file counts only when that file is a database.
            if matches!(&target, Target::File(f) if !is_sqlite(f)) {
                continue;
            }
            out.push(Source { name: k.shown.clone(), place: place(k.line), target });
        }
    }
    let mut groups: BTreeMap<String, BTreeMap<Role, &Key>> = BTreeMap::new();
    for k in &all {
        if let Some((group, role)) = role(&k.shown)
            && !k.value.contains("://")
        {
            groups.entry(group).or_default().entry(role).or_insert(k);
        }
    }
    for (group, set) in &groups {
        if let Some((server, first)) = login(group, set, &groups, &all) {
            let name = if group.is_empty() { file.to_string() } else { name_of(group, first) };
            out.push(Source { name, place: place(first.line), target: Target::Server(server) });
        }
    }
    out
}

/// `DB` for `DB_HOST`, `database.mysql` for a block of that name.
fn name_of(group: &str, first: &Key) -> String {
    let env = first.shown.chars().all(|c| !c.is_lowercase() && c != '.');
    if env { group.replace('.', "_").to_uppercase() } else { group.to_string() }
}

fn login<'a>(
    group: &str,
    set: &BTreeMap<Role, &'a Key>,
    groups: &BTreeMap<String, BTreeMap<Role, &Key>>,
    all: &[Key],
) -> Option<(Server, &'a Key)> {
    let value = |r: Role| set.get(&r).and_then(|k| filled(&k.value, all)).filter(|v| !v.is_empty());
    if group.split('.').any(|w| OTHERS.contains(&w)) {
        return None;
    }
    if flag(group, &["enabled", "enable", "use"], all) == Some(false) {
        return None;
    }
    let above = group.rsplit_once('.').map_or("", |(a, _)| a);
    let said = groups.get(above).and_then(|g| g.get(&Role::Type)).map(|k| k.value.to_lowercase());
    let own = value(Role::Type).map(|t| t.to_lowercase());
    // Many settings keep the block of a server they do not use.
    if own.as_deref().or(said.as_deref()).is_some_and(|t| NO_SERVER.contains(&t)) {
        return None;
    }
    let port = value(Role::Port).and_then(|p| p.parse::<u16>().ok());
    let kind = group
        .split('.')
        .rev()
        .find_map(Kind::named)
        .or_else(|| own.as_deref().and_then(Kind::named))
        .or_else(|| said.as_deref().and_then(Kind::named))
        .or(match port {
            Some(5432) => Some(Kind::Postgres),
            Some(3306) => Some(Kind::Mysql),
            Some(6379) => Some(Kind::Redis),
            _ => None,
        })
        // `storage-method: MariaDB` at the top and the login in a block `data`.
        .or_else(|| {
            set.get(&Role::Db)?;
            let types = groups.values().filter_map(|g| g.get(&Role::Type));
            // `cache.type: redis` says nothing about the tables.
            let mut kinds = types.filter_map(|k| Kind::named(&k.value)).filter(|k| *k != Kind::Redis);
            let one = kinds.next()?;
            kinds.all(|k| k == one).then_some(one)
        })?;
    let user = value(Role::User);
    let (host, port) = match value(Role::Host) {
        Some(h) => match h.rsplit_once(':').and_then(|(h, p)| Some((h.to_string(), p.parse::<u16>().ok()?))) {
            Some((h, p)) => (h, Some(p)),
            None => (h, port),
        },
        // A compose file has no host: the port it opens on this computer is the way in.
        None => ("localhost".into(), Some(opened(group, kind, all)?)),
    };
    let first = *set.values().min_by_key(|k| k.line)?;
    let redis = kind == Kind::Redis;
    let db = if redis {
        value(Role::Db).filter(|d| d.parse::<u16>().is_ok()).unwrap_or_else(|| "0".into())
    } else {
        value(Role::Db).or_else(|| user.clone()).unwrap_or_default()
    };
    if user.is_none() && !redis {
        return None;
    }
    // Laravel writes `REDIS_PASSWORD=null` for none.
    let password = value(Role::Password).filter(|p| !redis || p != "null");
    let server = Server {
        kind,
        port: port.unwrap_or(kind.port()),
        host,
        user: user.unwrap_or_default(),
        password: Secret(password.unwrap_or_default()),
        db,
        tls: match redis {
            true if flag(group, &["ssl", "tls", "use.ssl", "use.tls"], all) == Some(true) => Tls::Require,
            true => Tls::Off,
            false => Tls::Prefer,
        },
    };
    Some((server, first))
}

/// What a block says about one of these switches.
fn flag(group: &str, names: &[&str], all: &[Key]) -> Option<bool> {
    let is = |k: &&Key| {
        let path = words(&k.shown).join(".");
        let last = path.strip_prefix(group).map(|p| p.trim_start_matches('.'));
        last.is_some_and(|l| names.contains(&l))
    };
    let said = all.iter().find(is)?.value.to_lowercase();
    match said.as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// `5433` for `ports: - "5433:5432"` of the service this login belongs to.
fn opened(group: &str, kind: Kind, all: &[Key]) -> Option<u16> {
    let service = group.split(".environment").next().filter(|s| *s != group)?;
    let of = |k: &&Key| words(&k.shown).join(".") == format!("{service}.ports");
    all.iter().filter(of).find_map(|k| {
        let (open, inside) = k.value.rsplit_once(':')?;
        (inside.split('/').next()?.parse::<u16>().ok()? == kind.port()).then_some(())?;
        open.rsplit(':').next()?.parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(file: &str, text: &str) -> Vec<(String, String, String)> {
        named(file, text, Path::new("/p"))
            .into_iter()
            .map(|s| match s.target {
                Target::Server(t) => (s.name, format!("{} {}", t.kind.word(), t.label()), t.password.0),
                Target::File(f) => (s.name, f.display().to_string(), String::new()),
            })
            .collect()
    }

    fn one(file: &str, text: &str) -> (String, String, String) {
        let mut all = found(file, text);
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    fn is(got: &(String, String, String), name: &str, label: &str, password: &str) {
        assert_eq!((got.0.as_str(), got.1.as_str(), got.2.as_str()), (name, label, password));
    }

    #[test]
    fn an_env_file_gives_its_address_and_its_login() {
        let url =
            "# db\nDATABASE_URL=\"postgresql://app:s3cret@localhost:5432/shop?schema=public\"\nMONGO_URL=mongodb://x\n";
        is(&one(".env", url), "DATABASE_URL", "Postgres app@localhost:5432/shop", "s3cret");
        let laravel = "DB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT=3306\nDB_DATABASE=shop\nDB_USERNAME=root\nDB_PASSWORD=a#b\nMAIL_HOST=smtp\nMAIL_PORT=25\nMAIL_USERNAME=x\n";
        is(&one(".env", laravel), "DB", "MySQL root@127.0.0.1:3306/shop", "a#b");
        let holes = "U=app\nP=x\nDATABASE_URL=postgres://${U}:${P}@${H:-localhost}/shop\n";
        is(&one(".env", holes), "DATABASE_URL", "Postgres app@localhost:5432/shop", "x");
        assert!(found(".env", "DATABASE_URL=postgres://${U}:${P}@localhost/shop\n").is_empty());
    }

    #[test]
    fn a_plugin_config_gives_its_block() {
        let yml = "# storage\nstorage:\n  type: mysql # or sqlite\n  mysql:\n    host: \"db.example.com\"\n    port: 3306\n    database: 'plugins'\n    username: mc\n    password: 'p#w'\n  redis:\n    host: localhost\n    port: 6379\n    username: x\n    enabled: false\nother: 1\n";
        is(&one("plugins/A/config.yml", yml), "storage.mysql", "MySQL mc@db.example.com:3306/plugins", "p#w");
        let address = "storage-method: MariaDB\ndata:\n  address: localhost:3307\n  database: perms\n  username: root\n  password: ''\n  table-prefix: x\n";
        is(&one("config.yml", address), "data", "MySQL root@localhost:3307/perms", "");
        assert!(found("config.yml", &address.replace("MariaDB", "h2")).is_empty(), "this one is not in use");
        let typed =
            "database:\n  type: postgresql\n  address: localhost:5433\n  name: perms\n  user: root\n  password: ''\n";
        is(&one("config.yml", typed), "database", "Postgres root@localhost:5433/perms", "");
    }

    #[test]
    fn a_redis_needs_no_user() {
        let env =
            "REDIS_CLIENT=phpredis\nREDIS_HOST=127.0.0.1\nREDIS_PASSWORD=null\nREDIS_PORT=6380\nCACHE_DRIVER=redis\n";
        is(&one(".env", env), "REDIS", "Redis 127.0.0.1:6380/0", "");
        is(&one(".env", "REDIS_URL=redis://:p@h:7000/2\n"), "REDIS_URL", "Redis h:7000/2", "p");
        let yml = "redis:\n  enabled: true\n  host: localhost\n  password: 'a b'\n  database: 1\n";
        is(&one("config.yml", yml), "redis", "Redis localhost:6379/1", "a b");
        assert!(found("config.yml", &yml.replace("true", "false")).is_empty(), "this one is not in use");
        let cache = "cache:\n  type: redis\ndb:\n  host: h\n  user: u\n  database: d\n";
        assert!(found("config.yml", cache).is_empty(), "nothing says what kind `db` is");
    }

    #[test]
    fn json_toml_properties_and_compose_are_read() {
        let json = r#"{"db": {"dialect": "mysql", "host": "h", "userName": "u", "password": "p", "database": "d"}}"#;
        is(&one("config/config.json", json), "db", "MySQL u@h:3306/d", "p");
        let toml = "[database]\nurl = \"mysql://u:p@h/d\"\n";
        is(&one("app.toml", toml), "database.url", "MySQL u@h:3306/d", "p");
        let spring = "spring.datasource.url=jdbc:postgresql://localhost/app?user=u&password=p\n";
        is(&one("application.properties", spring), "spring.datasource.url", "Postgres u@localhost:5432/app", "p");
        let compose = "services:\n  db:\n    image: postgres:16\n    environment:\n      POSTGRES_USER: app\n      POSTGRES_PASSWORD: p\n      POSTGRES_DB: shop\n    ports:\n      - \"5433:5432\"\n  web:\n    ports:\n      - \"80:80\"\n";
        is(
            &one("docker-compose.yml", compose),
            "services.db.environment.postgres",
            "Postgres app@localhost:5433/shop",
            "p",
        );
        let list = "services:\n  db:\n    environment:\n      - MYSQL_USER=app\n      - MYSQL_PASSWORD=p\n      - MYSQL_DATABASE=shop\n    ports:\n      - 3306:3306\n";
        is(&one("compose.yaml", list), "services.db.environment.mysql", "MySQL app@localhost:3306/shop", "p");
    }

    #[test]
    fn a_project_is_searched_without_its_packages_and_examples() {
        let root = std::env::temp_dir().join(format!("wisply-db-find-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["data", "node_modules/x", ".git", "src/deep"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in ["data/shop.db", "node_modules/x/a.db"] {
            fs::write(root.join(file), [HEAD, b"rest"].concat()).unwrap();
        }
        fs::write(root.join("data/thumbs.db"), "no database at all").unwrap();
        fs::write(root.join(".env.example"), "DATABASE_URL=postgres://a:b@localhost/x\n").unwrap();
        fs::write(root.join(".env"), "A=file:./data/shop.db\nB=file:./README.md\nC=mysql://u:p@h/d\n").unwrap();
        assert_eq!(root_of(&root.join("src/deep")), root);
        let names: Vec<String> = sources(&root).into_iter().map(|s| format!("{} {}", s.name, s.place)).collect();
        assert_eq!(names, ["A .env:1", "C .env:3"]);
        fs::remove_dir_all(&root).unwrap();
    }
}
