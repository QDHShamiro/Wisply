use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::super::secure::allow;
use super::super::secure::fetch::Client;
use super::live::{JWT, claims, host_of, path_of};
use super::report::{Hit, Meta, Sev};

const TIMED: usize = 5;
const SLOW_MS: u128 = 800;
const VERY_SLOW_MS: u128 = 1800;
const EVIL: &str = "https://evil.example";
const MAX_TABLES: usize = 12;
const MAX_API: usize = 3;
const MAX_NAMES: usize = 12;
const TABLES: &[&str] =
    &["profiles", "users", "accounts", "customers", "orders", "payments", "messages", "posts", "todos", "notes"];
const COLLECTIONS: &[&str] =
    &["users", "profiles", "accounts", "customers", "orders", "payments", "messages", "chats", "posts", "notes"];
const RISKY_API: &[&str] = &[
    "delete", "remove", "drop", "reset", "logout", "signout", "pay", "charge", "checkout", "send", "create", "update",
    "cancel", "refund", "webhook", "admin", "cron", "seed", "migrate", "upload",
];
const PRIVATE_FIELDS: &[&str] = &[
    "email", "phone", "password", "token", "secret", "address", "iban", "stripe", "birth", "ssn", "salary", "ip_",
    "_ip", "card", "passport",
];

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "sec.supabase-open-table",
        sev: Sev::High,
        why: "anyone with the public key can read rows of this table",
        fix: "turn on RLS for the table and add policies that check auth.uid()",
    },
    Meta {
        id: "sec.rtdb-readable",
        sev: Sev::High,
        why: "anyone can read the whole Firebase Realtime Database",
        fix: "set rules so .read needs auth and checks the user id; never leave test mode on",
    },
    Meta {
        id: "sec.firestore-readable",
        sev: Sev::High,
        why: "anyone can read this Firestore collection",
        fix: "write rules that check request.auth.uid for every collection",
    },
    Meta {
        id: "sec.storage-listable",
        sev: Sev::Medium,
        why: "anyone can list the files in Firebase Storage",
        fix: "set storage rules so list and read need auth",
    },
    Meta {
        id: "sec.cors-any-origin",
        sev: Sev::High,
        why: "the server lets any website read its answers with the visitor's cookies",
        fix: "allow only your own origins in CORS and never echo the Origin header back",
    },
    Meta {
        id: "sec.backend-found",
        sev: Sev::Info,
        why: "the site talks to a backend that is not in your allowed sites, so it was not tested",
        fix: "if it is yours, run wisply secure allow <host> and test again with --attack",
    },
    Meta {
        id: "speed.slow-server",
        sev: Sev::Medium,
        why: "the server is slow to send the first byte",
        fix: "cache pages or make them static, use a CDN, and fix slow database calls",
    },
];

fn meta(id: &str) -> &'static Meta {
    CHECKS.iter().find(|m| m.id == id).expect("probe check id")
}

static SUPABASE_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https://([a-z0-9]{20})\.supabase\.co").expect("supabase url"));
static PUBLISHABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bsb_publishable_[A-Za-z0-9_-]{20,}").expect("publishable"));
static FB_PROJECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["']?projectId["']?\s*:\s*["']([a-z0-9-]{4,40})["']"#).expect("project"));
static FB_DATABASE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"["']?databaseURL["']?\s*:\s*["'](https://[a-z0-9.-]+\.(?:firebaseio\.com|firebasedatabase\.app))/?["']"#,
    )
    .expect("database")
});
static FB_BUCKET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["']?storageBucket["']?\s*:\s*["']([a-z0-9._-]+\.(?:appspot\.com|firebasestorage\.app))["']"#)
        .expect("bucket")
});
static API_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"["'`](/api/[A-Za-z0-9_/-]{1,60})["'`]"#).expect("api path"));

#[derive(Default, Debug)]
pub struct Backend {
    pub supabase: Option<String>,
    pub key: Option<String>,
    pub project: Option<String>,
    pub database: Option<String>,
    pub bucket: Option<String>,
}

fn claim(token: &str, key: &str) -> Option<String> {
    claims(token)?.get(key)?.as_str().map(String::from)
}

impl Backend {
    pub fn find(text: &str) -> Backend {
        let anon = JWT.find_iter(text).map(|m| m.as_str()).find(|t| {
            claim(t, "role").as_deref() == Some("anon") && claim(t, "iss").is_some_and(|i| i.contains("supabase"))
        });
        let key = PUBLISHABLE.find(text).map(|m| m.as_str().to_string()).or(anon.map(String::from));
        let from_key = anon.and_then(|t| claim(t, "ref"));
        let first = |re: &Regex| re.captures(text).map(|c| c[1].to_string());
        Backend {
            supabase: first(&SUPABASE_URL).or(from_key),
            key,
            project: first(&FB_PROJECT),
            database: first(&FB_DATABASE),
            bucket: first(&FB_BUCKET),
        }
    }

    pub fn any(&self) -> bool {
        self.supabase.is_some() || self.project.is_some() || self.database.is_some()
    }
}

fn names(row: &Map<String, Value>) -> (String, bool) {
    let keys: Vec<&str> = row.keys().map(String::as_str).take(MAX_NAMES).collect();
    let private = keys.iter().any(|k| PRIVATE_FIELDS.iter().any(|p| k.to_lowercase().contains(p)));
    (keys.join(", "), private)
}

fn weigh(hit: Hit, private: bool) -> Hit {
    if private { hit } else { hit.sev(Sev::Medium).more("fine only if this data is meant to be public") }
}

fn supabase(client: &mut Client, project: &str, key: &str) -> (Vec<Hit>, String) {
    let base = format!("https://{project}.supabase.co/rest/v1/");
    let bearer = format!("Bearer {key}");
    let mut headers = vec![("apikey", key)];
    if key.starts_with("eyJ") {
        headers.push(("authorization", bearer.as_str()));
    }
    let schema = client.fetch(&base, &headers, 2_000_000).ok().filter(|(r, _)| r.status == 200);
    let spec = schema.and_then(|(r, _)| serde_json::from_slice::<Value>(&r.body).ok());
    let paths = spec.as_ref().and_then(|s| s.get("paths")).and_then(Value::as_object);
    let listed: Vec<String> = paths
        .into_iter()
        .flat_map(|p| p.keys())
        .map(|p| p.trim_matches('/').to_string())
        .filter(|p| !p.is_empty() && !p.starts_with("rpc/"))
        .collect();
    let from_schema = !listed.is_empty();
    let mut tables = if from_schema { listed } else { TABLES.iter().map(|t| t.to_string()).collect() };
    tables.truncate(MAX_TABLES);
    let mut hits = Vec::new();
    for table in &tables {
        let url = format!("{base}{table}?select=*&limit=1");
        let Ok((resp, _)) = client.fetch(&url, &headers, 200_000) else { continue };
        let rows = (resp.status == 200).then(|| serde_json::from_slice::<Value>(&resp.body).ok()).flatten();
        if let Some(Value::Object(row)) = rows.as_ref().and_then(|r| r.as_array()?.first()) {
            let (cols, private) = names(row);
            let hit = meta("sec.supabase-open-table").hit(format!("table {table}"), 0).more(format!("columns: {cols}"));
            hits.push(weigh(hit, private));
        }
    }
    let how = if from_schema { "from the API schema" } else { "common names" };
    (hits, format!("Supabase: {} tables read with the public key ({how})", tables.len()))
}

fn firebase(client: &mut Client, b: &Backend, project: &str) -> (Vec<Hit>, Vec<String>) {
    let (mut hits, mut checked) = (Vec::new(), Vec::new());
    if let Some(db) = &b.database {
        let url = format!("{db}/.json?shallow=true");
        if let Ok((r, _)) = client.fetch(&url, &[], 500_000)
            && r.status == 200
            && let Ok(Value::Object(top)) = serde_json::from_slice::<Value>(&r.body)
        {
            hits.push(
                meta("sec.rtdb-readable").hit(host_of(db).to_string(), 0).more(format!("{} top keys", top.len())),
            );
        }
        checked.push("Firebase Realtime Database read test".into());
    }
    let docs = format!("https://firestore.googleapis.com/v1/projects/{project}/databases/(default)/documents");
    for col in COLLECTIONS {
        let Ok((r, _)) = client.fetch(&format!("{docs}/{col}?pageSize=1"), &[], 300_000) else { continue };
        let body = (r.status == 200).then(|| serde_json::from_slice::<Value>(&r.body).ok()).flatten();
        let first = body.as_ref().and_then(|b| b.get("documents")?.as_array()?.first()?.get("fields")?.as_object());
        if let Some(fields) = first {
            let (cols, private) = names(fields);
            let hit =
                meta("sec.firestore-readable").hit(format!("collection {col}"), 0).more(format!("fields: {cols}"));
            hits.push(weigh(hit, private));
        }
    }
    checked.push(format!("Firestore: {} collections tried", COLLECTIONS.len()));
    if let Some(bucket) = &b.bucket {
        let url = format!("https://firebasestorage.googleapis.com/v0/b/{bucket}/o?maxResults=1");
        if let Ok((r, _)) = client.fetch(&url, &[], 100_000)
            && r.status == 200
            && serde_json::from_slice::<Value>(&r.body)
                .is_ok_and(|v| v.get("items").is_some() || v.get("prefixes").is_some())
        {
            hits.push(meta("sec.storage-listable").hit(bucket.clone(), 0));
        }
        checked.push("Firebase Storage list test".into());
    }
    (hits, checked)
}

fn api_paths(bundle: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in API_PATH.captures_iter(bundle) {
        let path = c[1].trim_end_matches('/').to_string();
        let low = path.to_lowercase();
        if !RISKY_API.iter().any(|w| low.contains(w)) && !out.contains(&path) {
            out.push(path);
        }
    }
    out.truncate(MAX_API);
    out
}

fn cors(client: &mut Client, url: &str) -> Option<Hit> {
    let (resp, _) = client.fetch(url, &[("origin", EVIL)], 0).ok()?;
    if resp.header("access-control-allow-origin")? != EVIL {
        return None;
    }
    let cookies =
        resp.header("access-control-allow-credentials").is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
    let hit = meta("sec.cors-any-origin").hit(path_of(url), 0);
    Some(if cookies { hit } else { hit.sev(Sev::Low).more("without cookies, so only public data") })
}

fn unchecked(host: String) -> Hit {
    meta("sec.backend-found").hit(host.clone(), 0).more(format!("wisply secure allow {host}"))
}

pub fn attack(
    client: &mut Client,
    home: &Path,
    page: &str,
    b: &Backend,
    bundle: &str,
) -> (Vec<Hit>, Vec<String>, Vec<String>) {
    let (mut hits, mut checked, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    let origin = super::live::origin(page).to_string();
    let urls: Vec<String> =
        std::iter::once(page.to_string()).chain(api_paths(bundle).iter().map(|p| format!("{origin}{p}"))).collect();
    hits.extend(urls.iter().filter_map(|u| cors(client, u)));
    checked.push(format!("CORS with a foreign origin on {} URLs", urls.len()));
    match (&b.supabase, &b.key) {
        (Some(project), Some(key)) if allow::permitted(home, &format!("{project}.supabase.co")) => {
            let (found, line) = supabase(client, project, key);
            hits.extend(found);
            checked.push(line);
        }
        (Some(project), Some(_)) => hits.push(unchecked(format!("{project}.supabase.co"))),
        (Some(_), None) => notes.push("Supabase found but no public key in the page code, not tested".into()),
        _ => {}
    }
    if let Some(project) = &b.project {
        let hosts = [format!("{project}.firebaseapp.com"), format!("{project}.web.app")];
        let ours = hosts.iter().any(|h| allow::permitted(home, h) || host_of(page) == h.as_str());
        if ours {
            let (found, lines) = firebase(client, b, project);
            hits.extend(found);
            checked.extend(lines);
        } else {
            hits.push(unchecked(hosts[0].clone()));
        }
    }
    (hits, checked, notes)
}

pub fn timing(client: &mut Client, url: &str) -> (Vec<Hit>, Vec<String>) {
    let mut times: Vec<u128> = (0..TIMED)
        .filter_map(|_| client.fetch(url, &[], 0).ok())
        .filter(|(r, _)| r.status < 400)
        .map(|(_, t)| t.as_millis())
        .collect();
    if times.len() < 3 {
        return (Vec::new(), vec!["server time: too few answers to measure".into()]);
    }
    times.sort_unstable();
    let median = times[times.len() / 2];
    let mut hits = Vec::new();
    if median > SLOW_MS {
        let hit = meta("speed.slow-server").hit(path_of(url), 0).more(format!("{median} ms to the first byte"));
        hits.push(if median > VERY_SLOW_MS { hit.sev(Sev::High) } else { hit });
    }
    (hits, vec![format!("server answer time {median} ms (median of {})", times.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backends_and_safe_api_paths_are_found_in_page_code() {
        let code = r#"createClient("https://abcdefghijklmnopqrst.supabase.co","sb_publishable_AbCdEfGhIjKlMnOpQrStUv");
const firebaseConfig={apiKey:"test-key",projectId:"shop-1234",databaseURL:"https://shop-1234-default-rtdb.firebaseio.com",storageBucket:"shop-1234.appspot.com"};
fetch("/api/products");fetch('/api/user/delete');fetch(`/api/stats/`)"#;
        let b = Backend::find(code);
        assert_eq!(b.supabase.as_deref(), Some("abcdefghijklmnopqrst"));
        assert_eq!(b.key.as_deref(), Some("sb_publishable_AbCdEfGhIjKlMnOpQrStUv"));
        assert_eq!(b.project.as_deref(), Some("shop-1234"));
        assert_eq!(b.database.as_deref(), Some("https://shop-1234-default-rtdb.firebaseio.com"));
        assert_eq!(b.bucket.as_deref(), Some("shop-1234.appspot.com"));
        assert_eq!(api_paths(code), ["/api/products", "/api/stats"]);
        let row: Map<String, Value> = serde_json::from_str(r#"{"id":1,"user_email":"x","name":"y"}"#).unwrap();
        assert_eq!(names(&row), ("id, user_email, name".to_string(), true));
        assert!(!Backend::default().any());
    }
}
