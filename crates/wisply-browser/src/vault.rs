use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Value, json};

static BUSY: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub site: String,
    pub user: String,
    pub pass: String,
}

pub fn site_of(host: &str) -> String {
    host.trim().to_lowercase().trim_start_matches("www.").to_string()
}

fn covers(site: &str, host: &str) -> bool {
    host == site || host.strip_suffix(site).is_some_and(|rest| rest.ends_with('.'))
}

fn file(home: &Path) -> PathBuf {
    home.join("browser").join("logins.bin")
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn unreadable(why: impl std::fmt::Display) -> String {
    format!("the saved logins cannot be read, so nothing was changed: {why}")
}

fn parse(text: &str) -> Option<Vec<Login>> {
    let all = serde_json::from_str::<Value>(text).ok()?;
    let field = |row: &Value, k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let rows = all.get("logins")?.as_array()?.iter();
    let logins = rows.map(|r| Login { site: field(r, "site"), user: field(r, "user"), pass: field(r, "pass") });
    Some(logins.filter(|l| !l.site.is_empty() && !l.pass.is_empty()).collect())
}

fn dump(logins: &[Login]) -> String {
    let rows: Vec<Value> = logins.iter().map(|l| json!({"site": l.site, "user": l.user, "pass": l.pass})).collect();
    json!({"logins": rows}).to_string()
}

pub fn all(home: &Path) -> Result<Vec<Login>, String> {
    match os::load(&file(home))? {
        Some(text) => parse(&text).ok_or_else(|| unreadable("they are damaged")),
        None => Ok(Vec::new()),
    }
}

fn pick<'a>(logins: &'a [Login], host: &str, user: &str) -> Option<&'a Login> {
    let newest = || logins.iter().rev().filter(|l| user.is_empty() || same(&l.user, user));
    newest().find(|l| l.site == host).or_else(|| newest().find(|l| covers(&l.site, host)))
}

pub fn find(home: &Path, host: &str, user: &str) -> Result<Option<Login>, String> {
    Ok(pick(&all(home)?, &site_of(host), user).cloned())
}

pub fn users(home: &Path, site: &str) -> Vec<String> {
    let logins = all(home).unwrap_or_default();
    logins.into_iter().rev().filter(|l| l.site == site && !l.user.is_empty()).map(|l| l.user).collect()
}

fn merge(logins: &mut Vec<Login>, new: Login) {
    let replaced = |l: &Login| same(&l.user, &new.user) || (l.user.is_empty() && l.pass == new.pass);
    logins.retain(|l| l.site != new.site || !replaced(l));
    logins.push(new);
}

fn keep(logins: &mut Vec<Login>, mut new: Login) -> bool {
    if new.user.is_empty()
        && let Some(known) = logins.iter().rev().find(|l| l.site == new.site && l.pass == new.pass)
    {
        new.user = known.user.clone();
    }
    if logins.iter().rev().find(|l| l.site == new.site) == Some(&new) {
        return false;
    }
    merge(logins, new);
    true
}

pub fn put(home: &Path, host: &str, user: &str, pass: &str) -> Result<bool, String> {
    if host.is_empty() || pass.is_empty() {
        return Err("a login needs a site and a password".into());
    }
    let _one = BUSY.lock();
    let mut logins = all(home)?;
    let new = Login { site: site_of(host), user: user.to_string(), pass: pass.to_string() };
    if !keep(&mut logins, new) {
        return Ok(false);
    }
    os::save(&file(home), &dump(&logins)).map(|()| true)
}

pub fn forget(home: &Path, host: &str, user: &str) -> Result<usize, String> {
    let _one = BUSY.lock();
    let mut logins = all(home)?;
    let before = logins.len();
    let site = site_of(host);
    logins.retain(|l| l.site != site || !(user.is_empty() || same(&l.user, user)));
    let gone = before - logins.len();
    if gone > 0 {
        os::save(&file(home), &dump(&logins))?;
    }
    Ok(gone)
}

fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            other => cell.push(other),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn from_csv(text: &str) -> Vec<Login> {
    let rows = csv_rows(text.trim_start_matches('\u{feff}'));
    let Some(head) = rows.first() else { return Vec::new() };
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
    let (Some(url), Some(pass)) = (col(&["url", "login_uri", "website"]), col(&["password", "login_password"])) else {
        return Vec::new();
    };
    let user = col(&["username", "login_username", "user"]);
    rows[1..]
        .iter()
        .filter_map(|r| {
            let site = site_of(&crate::url::host(r.get(url)?));
            let pass = r.get(pass)?.clone();
            let user = user.and_then(|u| r.get(u)).cloned().unwrap_or_default();
            (!site.is_empty() && !pass.is_empty()).then_some(Login { site, user, pass })
        })
        .collect()
}

fn add(logins: &mut Vec<Login>, new: Vec<Login>) {
    let mut fresh = Vec::new();
    for login in new {
        match logins.iter_mut().find(|l| l.site == login.site && same(&l.user, &login.user)) {
            Some(known) => *known = login,
            None => merge(&mut fresh, login),
        }
    }
    logins.splice(0..0, fresh);
}

pub fn import(home: &Path, csv: &str) -> Result<usize, String> {
    let new = from_csv(csv);
    if new.is_empty() {
        return Err("no logins found: the file needs the columns url, username, password".into());
    }
    let _one = BUSY.lock();
    let mut logins = all(home)?;
    let count = new.len();
    add(&mut logins, new);
    os::save(&file(home), &dump(&logins)).map(|()| count)
}

#[cfg(windows)]
mod os {
    use std::fs;
    use std::io::ErrorKind;
    use std::path::Path;

    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: u32::try_from(bytes.len()).unwrap_or(0), pbData: bytes.as_ptr().cast_mut() }
    }

    fn take(out: &CRYPT_INTEGER_BLOB) -> Vec<u8> {
        if out.pbData.is_null() {
            return Vec::new();
        }
        let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe { LocalFree(Some(HLOCAL(out.pbData.cast()))) };
        bytes
    }

    pub fn save(path: &Path, text: &str) -> Result<(), String> {
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(&blob(text.as_bytes()), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
        .map_err(|e| format!("the system could not protect the login vault: {e}"))?;
        wisply_core::save(path, take(&out)).map_err(|e| format!("could not write the login vault: {e}"))
    }

    pub fn load(path: &Path) -> Result<Option<String>, String> {
        let bytes = match fs::read(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Ok(bytes) if bytes.is_empty() => return Ok(None),
            read => read.map_err(super::unreadable)?,
        };
        let locked = |why: String| super::unreadable(format!("{} ({why})", path.display()));
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptUnprotectData(&blob(&bytes), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }
            .map_err(|e| locked(e.message()))?;
        String::from_utf8(take(&out)).map(Some).map_err(|e| locked(e.to_string()))
    }
}

#[cfg(not(windows))]
mod os {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Output, Stdio};

    const SERVICE: &str = "wisply-browser";
    const ACCOUNT: &str = "logins";

    fn hex(text: &str) -> String {
        text.bytes().map(|b| format!("{b:02x}")).collect()
    }

    fn unhex(text: &str) -> Option<String> {
        let t = text.trim();
        let bytes: Option<Vec<u8>> =
            (0..t.len() / 2).map(|i| u8::from_str_radix(t.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
        String::from_utf8(bytes?).ok()
    }

    fn feed(mut cmd: Command, input: &str) -> Result<(), String> {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("the system keychain is not reachable: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(input.as_bytes());
        }
        match child.wait() {
            Ok(status) if status.success() => Ok(()),
            _ => Err("the system keychain refused the login vault".into()),
        }
    }

    fn read(out: std::io::Result<Output>, none: i32) -> Result<Option<String>, String> {
        let out = out.map_err(super::unreadable)?;
        let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
        match out.status.code() {
            Some(0) if out.stdout.is_empty() => Ok(None),
            Some(0) => unhex(&String::from_utf8_lossy(&out.stdout))
                .map(Some)
                .ok_or_else(|| super::unreadable("the entry in the system keychain is damaged")),
            Some(code) if code == none && (none != 1 || said.is_empty()) => Ok(None),
            _ => Err(super::unreadable(format!("the system keychain did not hand them over ({said})"))),
        }
    }

    #[cfg(target_os = "macos")]
    pub fn save(_: &Path, text: &str) -> Result<(), String> {
        let mut cmd = Command::new("/usr/bin/security");
        cmd.arg("-i");
        feed(cmd, &format!("add-generic-password -U -s {SERVICE} -a {ACCOUNT} -w {}\n", hex(text)))
    }

    #[cfg(target_os = "macos")]
    pub fn load(_: &Path) -> Result<Option<String>, String> {
        let mut cmd = Command::new("/usr/bin/security");
        read(cmd.args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"]).output(), 44)
    }

    #[cfg(not(target_os = "macos"))]
    pub fn save(_: &Path, text: &str) -> Result<(), String> {
        let mut cmd = Command::new("secret-tool");
        cmd.args(["store", "--label=Wisply browser logins", "service", SERVICE, "account", ACCOUNT]);
        feed(cmd, &hex(text))
    }

    #[cfg(not(target_os = "macos"))]
    pub fn load(_: &Path) -> Result<Option<String>, String> {
        let mut cmd = Command::new("secret-tool");
        read(cmd.args(["lookup", "service", SERVICE, "account", ACCOUNT]).output(), 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_export_is_read_with_quotes() {
        let csv = "name,url,username,password,note\nShop,https://www.shop.example/login,me@x.de,\"a,b\"\"c\",\nBare,https://b.example,,\n";
        let got = from_csv(csv);
        assert_eq!(got, [Login { site: "shop.example".into(), user: "me@x.de".into(), pass: "a,b\"c".into() }]);
        assert!(from_csv("a,b\n1,2\n").is_empty());
    }

    #[test]
    fn a_login_covers_its_subdomains_only() {
        assert!(covers("shop.example", "login.shop.example"));
        assert!(!covers("shop.example", "evilshop.example"));
        assert_eq!(site_of("WWW.Shop.Example"), "shop.example");
    }

    fn login(site: &str, user: &str, pass: &str) -> Login {
        Login { site: site.into(), user: user.into(), pass: pass.into() }
    }

    #[test]
    fn a_site_keeps_several_accounts_and_the_last_one_used_comes_first() {
        let mut logins = parse(&dump(&[login("a.example", "u", "p")])).unwrap();
        assert!(keep(&mut logins, login("a.example", "u2", "p2")));
        assert_eq!(pick(&logins, "a.example", "").unwrap().user, "u2");
        assert_eq!(pick(&logins, "shop.a.example", "U").unwrap().pass, "p");
        assert_eq!(pick(&logins, "a.example", "u3"), None);
        assert!(!keep(&mut logins, login("a.example", "u2", "p2")));
        assert!(keep(&mut logins, login("a.example", "U", "new")));
        assert_eq!(logins, [login("a.example", "u2", "p2"), login("a.example", "U", "new")]);
    }

    #[test]
    fn a_password_without_a_name_never_replaces_a_named_account() {
        let mut logins = vec![login("a.example", "u", "p")];
        assert!(!keep(&mut logins, login("a.example", "", "p")));
        assert!(keep(&mut logins, login("a.example", "", "other")));
        assert_eq!(logins.len(), 2);
        assert!(keep(&mut logins, login("a.example", "v", "other")));
        assert_eq!(logins, [login("a.example", "u", "p"), login("a.example", "v", "other")]);
    }

    #[test]
    fn an_import_keeps_every_account_and_the_one_in_use() {
        let mut logins = vec![login("a.example", "u", "p")];
        add(
            &mut logins,
            vec![login("a.example", "v", "p2"), login("a.example", "u", "new"), login("b.example", "", "x")],
        );
        assert_eq!(pick(&logins, "a.example", ""), Some(&login("a.example", "u", "new")));
        assert_eq!(pick(&logins, "a.example", "v").unwrap().pass, "p2");
        assert_eq!(logins.len(), 3);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_read_is_never_replaced() {
        let home = std::env::temp_dir().join(format!("wisply-vault-{}", std::process::id()));
        assert_eq!(put(&home, "www.a.example", "u", "p"), Ok(true));
        assert_eq!(put(&home, "a.example", "v", "p2"), Ok(true));
        assert_eq!(users(&home, "a.example"), ["v", "u"]);
        assert_eq!(forget(&home, "a.example", "V"), Ok(1));
        assert_eq!(find(&home, "a.example", "").unwrap().unwrap().user, "u");
        std::fs::write(file(&home), b"not a vault").unwrap();
        assert!(put(&home, "b.example", "u", "p").unwrap_err().contains("nothing was changed"));
        assert!(forget(&home, "a.example", "").is_err());
        assert!(import(&home, "url,username,password\nhttps://c.example,u,p\n").is_err());
        assert_eq!(std::fs::read(file(&home)).unwrap(), b"not a vault");
        std::fs::write(file(&home), b"").unwrap();
        assert_eq!(put(&home, "b.example", "u", "p"), Ok(true));
        let _ = std::fs::remove_dir_all(&home);
    }
}
