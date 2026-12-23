//! Redis and what speaks like it (Valkey, KeyDB, Dragonfly): which keys there are, what is in one, and one command
//! that only reads.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::address::{Server, Tls};
use crate::wire::Wire;
use crate::{Ask, No, ROWS, ROWS_MAX, Rows, bytes, show};

const KEYS: usize = 20_000;
const LOOK: Duration = Duration::from_secs(3);
const GROUPS: usize = 40;
const CLOSE: usize = 10;
const LONGEST: usize = 64 * 1024 * 1024;
const DEEPEST: usize = 8;
/// A part of a key longer than this is an id, with or without a number in it.
const NAME: usize = 24;

/// Left out on purpose: `keys` stops a big server for a while, `config` shows its password, and `hvals` and `hscan`
/// give values without the name that says which one is private.
const READS: &[&str] = &[
    "get",
    "mget",
    "getrange",
    "strlen",
    "exists",
    "type",
    "ttl",
    "pttl",
    "hget",
    "hmget",
    "hgetall",
    "hkeys",
    "hlen",
    "hexists",
    "lrange",
    "llen",
    "lindex",
    "smembers",
    "scard",
    "sismember",
    "zrange",
    "zrevrange",
    "zrangebyscore",
    "zrevrangebyscore",
    "zcard",
    "zscore",
    "zrank",
    "zrevrank",
    "zcount",
    "xrange",
    "xrevrange",
    "xlen",
    "geopos",
    "geodist",
    "geosearch",
    "json.get",
    "json.type",
    "dbsize",
    "info",
    "time",
    "ping",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Reply {
    Nil,
    Int(i64),
    Text(Vec<u8>),
    List(Vec<Reply>),
}

impl Reply {
    fn text(&self) -> String {
        match self {
            Reply::Nil => "null".into(),
            Reply::Int(n) => n.to_string(),
            Reply::Text(t) => bytes(t),
            Reply::List(l) => l.iter().map(Reply::text).collect::<Vec<_>>().join(" "),
        }
    }

    fn cell(&self) -> Option<String> {
        (*self != Reply::Nil).then(|| self.text())
    }

    fn list(self) -> Result<Vec<Reply>, No> {
        match self {
            Reply::List(l) => Ok(l),
            Reply::Nil => Ok(Vec::new()),
            _ => Err(cut_short()),
        }
    }
}

fn cut_short() -> No {
    No::new("the server's answer cannot be read", "is this really a Redis?")
}

fn refused(said: &str) -> No {
    let next = match said.split(' ').next().unwrap_or_default() {
        "NOAUTH" => "the password goes into the address: redis://:password@host",
        "WRONGPASS" => "check user and password",
        "WRONGTYPE" => "wisply db <which> <key> shows a key of any type",
        _ => "wisply db <which> names the keys",
    };
    No::new(said, next)
}

struct Redis {
    wire: Wire,
    title: String,
}

impl Redis {
    fn open(s: &Server) -> Result<Redis, No> {
        let mut wire = Wire::open(s)?;
        if s.tls != Tls::Off {
            wire.secure(s.tls)
                .map_err(|e| No { next: "?ssl_cert_reqs=none in the address if that server is yours".into(), ..e })?;
        }
        let mut r = Redis { wire, title: String::new() };
        if !s.password.0.is_empty() {
            let mut auth = vec!["auth"];
            if !s.user.is_empty() {
                auth.push(&s.user);
            }
            auth.push(&s.password.0);
            match r.ask(&auth) {
                // A password in the settings and none on the server.
                Err(e) if ["without any password", "no password is set"].iter().any(|w| e.what.contains(w)) => {}
                other => drop(other.map_err(|e| No { next: "check user and password".into(), ..e })?),
            }
        }
        if s.db != "0" {
            r.ask(&["select", &s.db])?;
        }
        let info = r.ask(&["info", "server"])?.text();
        let of = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)).map(str::trim);
        r.title = match (of("valkey_version:"), of("redis_version:")) {
            (Some(v), _) => format!("Valkey {v}"),
            (None, Some(v)) => format!("Redis {v}"),
            (None, None) => "Redis".into(),
        };
        Ok(r)
    }

    fn ask<S: AsRef<str>>(&mut self, words: &[S]) -> Result<Reply, No> {
        let mut out = format!("*{}\r\n", words.len());
        for w in words {
            let w = w.as_ref();
            out += &format!("${}\r\n{w}\r\n", w.len());
        }
        self.wire.send(out.as_bytes())?;
        self.reply(0)
    }

    fn reply(&mut self, depth: usize) -> Result<Reply, No> {
        let line = self.wire.line()?;
        let (kind, rest) = line.split_first().ok_or_else(cut_short)?;
        let rest = String::from_utf8_lossy(rest);
        let number = || rest.parse::<i64>().map_err(|_| cut_short());
        Ok(match kind {
            b'+' => Reply::Text(rest.as_bytes().to_vec()),
            b'-' => return Err(refused(&rest)),
            b':' => Reply::Int(number()?),
            b'$' | b'*' if number()? < 0 => Reply::Nil,
            b'$' => {
                let len = usize::try_from(number()?).ok().filter(|n| *n <= LONGEST);
                let len = len.ok_or_else(|| No::new("this value is too long to show", "strlen and getrange"))?;
                let text = self.wire.take(len)?;
                self.wire.take(2)?;
                Reply::Text(text)
            }
            b'*' if depth < DEEPEST => {
                let mut list = Vec::new();
                for _ in 0..number()? {
                    list.push(self.reply(depth + 1)?);
                }
                Reply::List(list)
            }
            _ => return Err(cut_short()),
        })
    }

    /// Follows one of the `scan` commands until there is more than `max` or the time is over; whether that was all.
    fn scan(&mut self, what: &[&str], like: &str, count: &str, max: usize) -> Result<(Vec<Reply>, bool), No> {
        let t0 = Instant::now();
        let mut out = Vec::new();
        let mut at = "0".to_string();
        loop {
            let words = [what, &[at.as_str(), "match", like, "count", count]].concat();
            let two = self.ask(&words)?.list()?;
            let [next, some] = <[Reply; 2]>::try_from(two).map_err(|_| cut_short())?;
            out.extend(some.list()?);
            at = next.text();
            if at == "0" || out.len() > max || t0.elapsed() > LOOK {
                return Ok((out, at == "0"));
            }
        }
    }

    /// Up to `max` keys, and whether these are all.
    fn keys(&mut self, like: &str, max: usize) -> Result<(Vec<String>, bool), No> {
        let (some, done) = self.scan(&["scan"], like, "1000", max)?;
        let mut out: Vec<String> = some.iter().map(Reply::text).collect();
        // The server may name a key twice.
        out.sort();
        out.dedup();
        let whole = done && out.len() <= max;
        out.truncate(max);
        Ok((out, whole))
    }

    fn overview(&mut self, s: &Server) -> Result<String, No> {
        let count = self.ask(&["dbsize"])?.text();
        let (keys, whole) = self.keys("*", KEYS)?;
        let (groups, more) = groups(&keys);
        let mut out = vec![format!("{} {}, {count} keys", self.title, s.label())];
        for (name, count, one) in groups {
            let kind = self.ask(&["type", one])?.text();
            out.push(format!("{name} ({count}) {kind}"));
        }
        if more > 0 {
            out.push(format!("... and {more} other names"));
        }
        if !whole {
            out.push(format!("(counted in the first {} keys)", keys.len()));
        }
        let space = self.ask(&["info", "keyspace"])?.text();
        let own = format!("db{}:", s.db);
        let others: Vec<&str> = space.lines().filter(|l| l.starts_with("db") && !l.starts_with(&own)).collect();
        if !others.is_empty() {
            out.push(format!("other databases of this server: {}", others.join("  ")));
        }
        out.push(
            "-> wisply db <which> \"player:*\" (keys)   wisply db <which> <key>   wisply db <which> hget <key> <field>"
                .into(),
        );
        Ok(out.join("\n"))
    }

    /// The keys behind a pattern with their types.
    fn list(&mut self, like: &str, max: usize) -> Result<String, No> {
        let (keys, whole) = self.keys(like, max)?;
        if keys.is_empty() {
            return Err(No::new(format!("no key fits {like}"), "wisply db <which> names the keys"));
        }
        let mut out = Vec::new();
        for key in &keys {
            out.push(format!("{key} {}", self.ask(&["type", key])?.text()));
        }
        if !whole {
            out.push(format!("(the first {}, --max N for more)", keys.len()));
        }
        Ok(out.join("\n"))
    }

    /// What is in a key, whatever type it has; `None` when there is no such key.
    fn key(&mut self, ask: &Ask<'_>, key: &str, max: usize) -> Result<Option<String>, No> {
        let kind = self.ask(&["type", key])?.text();
        let (most, last) = (max.to_string(), (max - 1).to_string());
        let (size, get) = match kind.as_str() {
            "none" => return Ok(None),
            "string" => ("strlen", vec!["getrange", key, "0", "65535"]),
            "hash" => ("hlen", Vec::new()),
            "list" => ("llen", vec!["lrange", key, "0", &last]),
            "set" => ("scard", Vec::new()),
            "zset" => ("zcard", vec!["zrevrange", key, "0", &last, "withscores"]),
            "stream" => ("xlen", vec!["xrevrange", key, "+", "-", "count", &most]),
            _ => return Ok(Some(format!("{key} {kind}\n-> a type of a module, ask with its own command"))),
        };
        let size = self.ask(&[size, key])?.text();
        let got = match kind.as_str() {
            "hash" => Reply::List(self.scan(&["hscan", key], "*", &most, 2 * max)?.0),
            "set" => Reply::List(self.scan(&["sscan", key], "*", &most, max)?.0),
            _ => self.ask(&get)?,
        };
        // The name of a private key hides what is in it.
        let head = if show::secret(key) { key } else { "value" };
        let mut rows = Rows { heads: vec![head.into()], ..Rows::default() };
        match kind.as_str() {
            "string" => rows.rows = vec![vec![got.cell()]],
            "hash" => rows = upright(got.list()?, max),
            "zset" => {
                rows.heads = vec!["member".into(), "score".into()];
                rows.rows = got.list()?.chunks(2).map(|p| p.iter().map(Reply::cell).collect()).collect();
            }
            "stream" => {
                rows.heads = vec!["id".into(), "entry".into()];
                for one in got.list()? {
                    let [id, fields] = <[Reply; 2]>::try_from(one.list()?).map_err(|_| cut_short())?;
                    rows.rows.push(vec![id.cell(), Some(entry(&fields.list()?, ask.show))]);
                }
            }
            _ => rows.rows = got.list()?.iter().take(max).map(|v| vec![v.cell()]).collect(),
        }
        let count = match kind.as_str() {
            "string" => usize::MAX,
            "hash" => rows.heads.len(),
            _ => rows.rows.len(),
        };
        let unit = if kind == "string" { " bytes" } else { "" };
        let ends = match self.ask(&["ttl", key])? {
            Reply::Int(n) if n >= 0 => format!(", ends in {}", time(n)),
            _ => String::new(),
        };
        let mut out = format!("{key} {kind} ({size}{unit}{ends})\n{}", show::answer(&rows, ask.show, ask.full));
        if size.parse::<usize>().is_ok_and(|n| n > count) {
            out += &format!("\n(the first {count}, --max N for more)");
        }
        Ok(Some(out))
    }

    fn question(&mut self, ask: &Ask<'_>, words: &[String], max: usize) -> Result<String, No> {
        let command = words[0].to_lowercase();
        let reply = self.ask(words)?;
        if command == "info" {
            return Ok(reply.text().replace('\r', "").trim().to_string());
        }
        let named = match command.as_str() {
            "hget" | "hmget" => &words[2..],
            "mget" => &words[1..],
            _ => &[],
        };
        let cut = matches!(&reply, Reply::List(l) if command == "hgetall" && l.len() / 2 > max);
        let rows = match reply {
            Reply::List(l) if command == "hgetall" => upright(l, max),
            Reply::List(l) if !named.is_empty() => {
                Rows { heads: named.to_vec(), rows: vec![l.iter().map(Reply::cell).collect()], more: false }
            }
            Reply::List(l) => Rows {
                heads: vec![words.get(1).unwrap_or(&command).clone()],
                more: l.len() > max,
                rows: l.iter().take(max).map(|v| vec![v.cell()]).collect(),
            },
            one => {
                let head = named.first().or(words.get(1)).unwrap_or(&command).clone();
                Rows { heads: vec![head], rows: vec![vec![one.cell()]], more: false }
            }
        };
        let rest = if cut { format!("\n(the first {max}, --max N for more)") } else { String::new() };
        Ok(show::answer(&rows, ask.show, ask.full) + &rest)
    }
}

/// Field and value in turns become one row with the fields as its columns.
fn upright(flat: Vec<Reply>, max: usize) -> Rows {
    let mut pairs: Vec<(String, Option<String>)> =
        flat.chunks(2).map(|p| (p[0].text(), p.get(1).and_then(Reply::cell))).collect();
    pairs.sort();
    pairs.dedup();
    pairs.truncate(max);
    let (heads, row): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let rows = if heads.is_empty() { Vec::new() } else { vec![row] };
    Rows { heads, rows, more: false }
}

fn entry(fields: &[Reply], open: bool) -> String {
    let one = |p: &[Reply]| {
        let (name, value) = (p[0].text(), p.get(1).map(Reply::text).unwrap_or_default());
        if !open && show::secret(&name) { format!("{name}={}", show::HIDDEN) } else { format!("{name}={value}") }
    };
    fields.chunks(2).map(one).collect::<Vec<_>>().join(" ")
}

fn time(seconds: i64) -> String {
    match seconds {
        0..=119 => format!("{seconds} s"),
        120..=7199 => format!("{} min", seconds / 60),
        7200..=172_799 => format!("{} h", seconds / 3600),
        _ => format!("{} days", seconds / 86_400),
    }
}

/// `player:4711:stats` and `player:0815:stats` are both `player:*:stats`.
fn pattern(key: &str) -> String {
    let id = |p: &str| p.chars().any(|c| c.is_ascii_digit()) || p.chars().count() > NAME;
    key.split(':').map(|p| if id(p) { "*" } else { p }).collect::<Vec<_>>().join(":")
}

/// The kinds of keys with their count and one key of each, the biggest first, and how many do not fit in the list.
fn groups(keys: &[String]) -> (Vec<(String, usize, &str)>, usize) {
    let by = |name: &dyn Fn(&str) -> String| {
        let mut all: BTreeMap<String, (usize, &str)> = BTreeMap::new();
        for key in keys {
            all.entry(name(key)).or_insert((0, key)).0 += 1;
        }
        all
    };
    let mut all = by(&pattern);
    if all.len() > GROUPS {
        // Names of players or pages have no number in them: only the first part says what the key is.
        all = by(&|key| key.split_once(':').map_or_else(|| pattern(key), |(first, _)| format!("{}:*", pattern(first))));
    }
    let mut out: Vec<(String, usize, &str)> = all.into_iter().map(|(name, (n, key))| (name, n, key)).collect();
    out.sort_by_key(|group| Reverse(group.1));
    let more = out.len().saturating_sub(GROUPS);
    out.truncate(GROUPS);
    (out, more)
}

/// The words of a command, with quotes around one that has spaces.
fn split(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.get_or_insert_default().push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => out.extend(word.take()),
            None => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    out
}

pub fn on(ask: &Ask<'_>, s: &Server, rest: &[String]) -> Result<String, No> {
    let words = match rest {
        [one] => split(one),
        more => more.to_vec(),
    };
    let max = ask.max.unwrap_or(ROWS).clamp(1, ROWS_MAX);
    let reads = words.first().is_some_and(|w| READS.contains(&w.to_lowercase().as_str()));
    match words.as_slice() {
        [] => Redis::open(s)?.overview(s),
        [like] if like.contains(['*', '?', '[']) => Redis::open(s)?.list(like, max),
        [key] => {
            let mut r = Redis::open(s)?;
            if let Some(found) = r.key(ask, key, max)? {
                return Ok(found);
            }
            if reads {
                return r.question(ask, &words, max);
            }
            let (close, _) = r.keys(&format!("*{key}*"), CLOSE)?;
            let next = if close.is_empty() { "wisply db <which> names the keys".into() } else { close.join(", ") };
            Err(No::new(format!("no key {key}"), next))
        }
        [first, ..] if !reads => Err(No::new(
            format!("wisply db only reads, `{first}` is none of the commands it lets through"),
            "wisply db <which> \"player:*\" for keys, <key> for what is in one",
        )),
        _ => Redis::open(s)?.question(ask, &words, max),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_with_an_id_are_one_kind() {
        let keys: Vec<String> =
            ["player:1", "player:22", "player:22:stats", "queue"].iter().map(|k| (*k).into()).collect();
        let (all, more) = groups(&keys);
        let all: Vec<String> = all.iter().map(|(name, n, key)| format!("{name} {n} {key}")).collect();
        assert_eq!(all, ["player:* 2 player:1", "player:*:stats 1 player:22:stats", "queue 1 queue"]);
        assert_eq!(more, 0);
        let name =
            |i: usize| char::from(b'a' + (i / 26) as u8).to_string() + &char::from(b'a' + (i % 26) as u8).to_string();
        let keys: Vec<String> = (0..100).map(|i| format!("home:{}", name(i))).collect();
        assert_eq!(groups(&keys).0, [("home:*".to_string(), 100, "home:aa")]);
    }

    #[test]
    fn a_command_is_split_at_its_quotes() {
        assert_eq!(split("hget  player:1 'full name'"), ["hget", "player:1", "full name"]);
        assert_eq!(split("get \"\""), ["get", ""]);
        assert!(split("  ").is_empty());
    }

    #[test]
    fn a_hash_stands_upright_and_a_stream_hides_what_is_private() {
        let words = |w: &[&str]| w.iter().map(|w| Reply::Text(w.as_bytes().to_vec())).collect::<Vec<_>>();
        let rows = upright(words(&["name", "Ann", "coins", "3"]), 5);
        assert_eq!(rows.heads, ["coins", "name"]);
        assert_eq!(rows.rows, [[Some("3".to_string()), Some("Ann".to_string())]]);
        assert!(upright(Vec::new(), 5).rows.is_empty());
        let fields = words(&["name", "Ann", "token", "x"]);
        assert_eq!(entry(&fields, false), "name=Ann token=***");
        assert_eq!(entry(&fields, true), "name=Ann token=x");
    }

    #[test]
    fn nothing_that_changes_is_let_through() {
        for no in ["set", "del", "flushall", "config", "eval", "getdel", "getex", "sort", "keys", "script", "debug"] {
            assert!(!READS.contains(&no), "{no}");
        }
    }
}
