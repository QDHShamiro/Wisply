use std::path::{Path, PathBuf};

use serde_json::{Value, json};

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

fn parse(text: &str) -> Vec<Login> {
    let rows =
        serde_json::from_str::<Value>(text).ok().and_then(|v| v.get("logins").and_then(Value::as_array).cloned());
    let field = |row: &Value, k: &str| row.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    rows.unwrap_or_default()
        .iter()
        .map(|r| Login { site: field(r, "site"), user: field(r, "user"), pass: field(r, "pass") })
        .filter(|l| !l.site.is_empty() && !l.pass.is_empty())
        .collect()
}

fn dump(logins: &[Login]) -> String {
    let rows: Vec<Value> = logins.iter().map(|l| json!({"site": l.site, "user": l.user, "pass": l.pass})).collect();
    json!({"logins": rows}).to_string()
}

pub fn all(home: &Path) -> Vec<Login> {
    os::load(&file(home)).map(|text| parse(&text)).unwrap_or_default()
}

pub fn find(home: &Path, host: &str) -> Option<Login> {
    let host = site_of(host);
    let logins = all(home);
    logins.iter().find(|l| l.site == host).or_else(|| logins.iter().find(|l| covers(&l.site, &host))).cloned()
}

fn merge(logins: &mut Vec<Login>, new: Login) {
    logins.retain(|l| l.site != new.site);
    logins.push(new);
}

pub fn put(home: &Path, host: &str, user: &str, pass: &str) -> Result<(), String> {
    if host.is_empty() || pass.is_empty() {
        return Err("a login needs a site and a password".into());
    }
    let mut logins = all(home);
    merge(&mut logins, Login { site: site_of(host), user: user.to_string(), pass: pass.to_string() });
    os::save(&file(home), &dump(&logins))
}

pub fn forget(home: &Path, host: &str) -> Result<bool, String> {
    let mut logins = all(home);
    let before = logins.len();
    let site = site_of(host);
    logins.retain(|l| l.site != site);
    if logins.len() == before {
        return Ok(false);
    }
    os::save(&file(home), &dump(&logins)).map(|()| true)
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

pub fn import(home: &Path, csv: &str) -> Result<usize, String> {
    let new = from_csv(csv);
    if new.is_empty() {
        return Err("no logins found: the file needs the columns url, username, password".into());
    }
    let mut logins = all(home);
    let count = new.len();
    for login in new {
        merge(&mut logins, login);
    }
    os::save(&file(home), &dump(&logins)).map(|()| count)
}

#[cfg(windows)]
mod os {
    use std::fs;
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
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        fs::write(path, take(&out)).map_err(|e| format!("could not write the login vault: {e}"))
    }

    pub fn load(path: &Path) -> Option<String> {
        let bytes = fs::read(path).ok()?;
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe { CryptUnprotectData(&blob(&bytes), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }
            .ok()?;
        String::from_utf8(take(&out)).ok()
    }
}

#[cfg(not(windows))]
mod os {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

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

    #[cfg(target_os = "macos")]
    pub fn save(_: &Path, text: &str) -> Result<(), String> {
        let mut cmd = Command::new("/usr/bin/security");
        cmd.arg("-i");
        feed(cmd, &format!("add-generic-password -U -s {SERVICE} -a {ACCOUNT} -w {}\n", hex(text)))
    }

    #[cfg(target_os = "macos")]
    pub fn load(_: &Path) -> Option<String> {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        unhex(&String::from_utf8_lossy(&out.stdout))
    }

    #[cfg(not(target_os = "macos"))]
    pub fn save(_: &Path, text: &str) -> Result<(), String> {
        let mut cmd = Command::new("secret-tool");
        cmd.args(["store", "--label=Wisply browser logins", "service", SERVICE, "account", ACCOUNT]);
        feed(cmd, &hex(text))
    }

    #[cfg(not(target_os = "macos"))]
    pub fn load(_: &Path) -> Option<String> {
        let out = Command::new("secret-tool")
            .args(["lookup", "service", SERVICE, "account", ACCOUNT])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        unhex(&String::from_utf8_lossy(&out.stdout))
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

    #[test]
    fn rows_round_trip_and_replace_by_site() {
        let mut logins = parse(&dump(&[Login { site: "a.example".into(), user: "u".into(), pass: "p".into() }]));
        merge(&mut logins, Login { site: "a.example".into(), user: "u2".into(), pass: "p2".into() });
        assert_eq!(logins.len(), 1);
        assert_eq!(logins[0].user, "u2");
    }
}
