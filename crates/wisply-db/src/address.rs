//! Where a database is and how to get in.

use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Postgres,
    Mysql,
    Redis,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Postgres => "Postgres",
            Kind::Mysql => "MySQL",
            Kind::Redis => "Redis",
        }
    }

    pub fn port(self) -> u16 {
        match self {
            Kind::Postgres => 5432,
            Kind::Mysql => 3306,
            Kind::Redis => 6379,
        }
    }

    /// The kind a word in a config names, `jdbc:mysql` and `pgsql` too.
    pub fn named(word: &str) -> Option<Kind> {
        let low = word.to_lowercase();
        if low.contains("postgres") || low.contains("pgsql") || low == "pg" {
            Some(Kind::Postgres)
        } else if low.contains("mysql") || low.contains("mariadb") {
            Some(Kind::Mysql)
        } else if ["redis", "valkey", "keydb", "dragonfly"].contains(&low.as_str()) {
            Some(Kind::Redis)
        } else {
            None
        }
    }
}

/// A password: nothing prints it by accident.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tls {
    Off,
    /// Encrypted when the server can, like `psql` and `mysql` do it.
    Prefer,
    /// Encrypted, whoever signed the certificate.
    Require,
    /// Encrypted, and the certificate has to be a valid one for this host.
    Verify,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub kind: Kind,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Secret,
    pub db: String,
    pub tls: Tls,
}

impl Server {
    pub fn here(&self) -> bool {
        let h = self.host.to_lowercase();
        h == "localhost" || h == "::1" || h.starts_with("127.")
    }

    pub fn label(&self) -> String {
        let user = if self.user.is_empty() { String::new() } else { format!("{}@", self.user) };
        let db = if self.db.is_empty() { String::new() } else { format!("/{}", self.db) };
        format!("{user}{}:{}{db}", self.host, self.port)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(PathBuf),
    Server(Server),
}

fn decoded(text: &str) -> String {
    let raw = text.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let byte = (raw[i] == b'%')
            .then(|| raw.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match byte {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(raw[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `sqlite:///shop.db` is a relative path for some libraries and an absolute one for others: the file that exists wins.
fn file(rest: &str, base: &Path) -> Target {
    let path = decoded(rest.split(['?', '#']).next().unwrap_or(rest));
    let bare = path.strip_prefix("//").unwrap_or(&path);
    let ways = [bare, bare.strip_prefix('/').unwrap_or(bare)];
    let found = ways.iter().map(|w| base.join(w)).find(|p| p.is_file());
    Target::File(found.unwrap_or_else(|| base.join(ways[1])))
}

/// Reads an address like `postgres://user:password@host:5432/shop?sslmode=require`; `base` is where relative files start.
pub fn parse(url: &str, base: &Path) -> Option<Target> {
    let url = url.trim();
    let url = url.strip_prefix("jdbc:").unwrap_or(url);
    let (scheme, rest) = url.split_once(':')?;
    let scheme = scheme.split('+').next().unwrap_or(scheme).to_lowercase();
    if ["sqlite", "sqlite3", "file"].contains(&scheme.as_str()) {
        return (!rest.is_empty() && !rest.contains(":memory:")).then(|| file(rest, base));
    }
    let kind = match scheme.as_str() {
        "postgres" | "postgresql" => Kind::Postgres,
        "mysql" | "mariadb" | "mysql2" => Kind::Mysql,
        "redis" | "rediss" | "valkey" | "valkeys" => Kind::Redis,
        _ => return None,
    };
    let rest = rest.strip_prefix("//")?;
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (who, place) = rest.rsplit_once('@').unwrap_or(("", rest));
    let (place, db) = place.split_once('/').unwrap_or((place, ""));
    let (user, password) = who.split_once(':').unwrap_or((who, ""));
    let first = place.split(',').next().unwrap_or(place);
    let (host, port) = match first.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((v6, after)) => (v6, after.strip_prefix(':').unwrap_or("")),
        None => first.split_once(':').unwrap_or((first, "")),
    };
    let port = if port.is_empty() { kind.port() } else { port.parse().ok()? };
    let mut s = Server {
        kind,
        host: if host.is_empty() { "localhost".into() } else { decoded(host) },
        port,
        user: decoded(user),
        password: Secret(decoded(password)),
        db: decoded(db.trim_end_matches('/')),
        tls: match scheme.as_str() {
            "rediss" | "valkeys" => Tls::Verify,
            _ if kind == Kind::Redis => Tls::Off,
            _ => Tls::Prefer,
        },
    };
    for (key, value) in query.split('&').filter_map(|p| p.split_once('=')) {
        let value = decoded(value);
        match key.to_lowercase().replace(['-', '_'], "").as_str() {
            "user" | "username" => s.user = value,
            "password" => s.password = Secret(value),
            "sslcertreqs" if value == "none" => s.tls = Tls::Require,
            "sslmode" | "ssl" | "tls" | "sslaccept" | "usessl" | "requiressl" => s.tls = tls(&value).unwrap_or(s.tls),
            _ => {}
        }
    }
    if kind == Kind::Redis && s.db.parse::<u16>().is_err() {
        s.db = "0".into();
    }
    Some(Target::Server(s))
}

fn tls(word: &str) -> Option<Tls> {
    Some(match word.to_lowercase().replace('_', "-").as_str() {
        "disable" | "disabled" => Tls::Off,
        "require" | "required" | "true" | "1" | "accept-invalid-certs" => Tls::Require,
        "verify-ca" | "verify-full" | "verify-identity" | "strict" => Tls::Verify,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(url: &str) -> Server {
        match parse(url, Path::new("/p")) {
            Some(Target::Server(s)) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_address_gives_its_parts_and_never_prints_the_password() {
        let s = server("postgres://app:p%40ss%2F1@db.example.com:6543/shop?sslmode=require");
        assert_eq!((s.kind, s.port, s.db.as_str(), s.tls), (Kind::Postgres, 6543, "shop", Tls::Require));
        assert_eq!(s.password.0, "p@ss/1");
        assert_eq!(s.label(), "app@db.example.com:6543/shop");
        assert!(!format!("{s:?}").contains("p@ss"));
    }

    #[test]
    fn jdbc_drivers_and_missing_parts_are_read() {
        let s = server("jdbc:mysql://127.0.0.1/mc?user=root&password=x&useSSL=false");
        assert_eq!((s.kind, s.port, s.user.as_str(), s.password.0.as_str()), (Kind::Mysql, 3306, "root", "x"));
        assert!(s.here());
        assert_eq!(server("postgresql+asyncpg://u@[::1]:5433/x").host, "::1");
        assert_eq!(server("mariadb://u:p@h").db, "");
        let redis = server("redis://:x@localhost");
        assert_eq!((redis.port, redis.db.as_str(), redis.tls), (6379, "0", Tls::Off));
        assert_eq!(server("rediss://u:x@h:7000/3").label(), "u@h:7000/3");
        assert_eq!(server("rediss://h?ssl_cert_reqs=none").tls, Tls::Require);
        assert!(parse("mongodb://localhost", Path::new("/p")).is_none());
        assert!(parse("https://example.com", Path::new("/p")).is_none());
        assert!(parse("postgres://u@h:port/x", Path::new("/p")).is_none());
        assert!(parse("sqlite::memory:", Path::new("/p")).is_none());
    }

    #[test]
    fn a_file_address_finds_the_file_that_exists() {
        let dir = std::env::temp_dir().join(format!("wisply-db-address-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shop.db"), "x").unwrap();
        for url in
            ["sqlite:///shop.db", "sqlite://shop.db", "sqlite:shop.db", "file:./shop.db", "jdbc:sqlite:shop.db?a=b"]
        {
            let Some(Target::File(f)) = parse(url, &dir) else { panic!("{url}") };
            assert!(f.is_file(), "{url}: {}", f.display());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
