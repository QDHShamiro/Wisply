//! With `codemode_private` on, the AI reads `[EMAIL_1]` instead of the address. The script itself works with the real
//! values, and a placeholder in the next script becomes the value again.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use regex::{Captures, Regex};

const FOLDER: &str = "private";
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);
const KINDS: [&str; 3] = ["EMAIL", "IBAN", "PHONE"];

static FOUND: LazyLock<Regex> = LazyLock::new(|| {
    let email = r"[\w.+-]+@[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}";
    let iban = r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){3,7}(?: ?[A-Z0-9]{1,3})?\b";
    let phone = r"\+\d{1,3}(?:[ ()/-]{0,2}\d){7,12}\b|\b0\d{2,5}[ /-]\d(?:[ -]?\d){5,8}\b";
    Regex::new(&format!("({email})|({iban})|({phone})")).expect("private values")
});
static HELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(?:EMAIL|IBAN|PHONE)_\d+\]").expect("placeholder"));

pub struct Private {
    file: PathBuf,
    known: Vec<(String, String)>,
}

impl Private {
    pub fn of(home: &Path, sid: &str) -> Private {
        let dir = home.join(FOLDER);
        let old = |p: &Path| {
            let at = fs::metadata(p).and_then(|m| m.modified()).ok();
            at.and_then(|at| SystemTime::now().duration_since(at).ok()).is_some_and(|age| age > KEPT)
        };
        for file in fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| old(p)) {
            let _ = fs::remove_file(file);
        }
        let mut hash = DefaultHasher::new();
        sid.hash(&mut hash);
        let file = dir.join(format!("{:016x}.json", hash.finish()));
        let known = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Private { file, known }
    }

    fn holder(&mut self, kind: &str, value: &str) -> String {
        if let Some((name, _)) = self.known.iter().find(|(_, v)| v == value) {
            return name.clone();
        }
        let n = self.known.iter().filter(|(name, _)| name[1..].starts_with(kind)).count() + 1;
        let name = format!("[{kind}_{n}]");
        self.known.push((name.clone(), value.to_string()));
        name
    }

    /// What the AI may read.
    pub fn hide(&mut self, text: &str) -> String {
        let before = self.known.len();
        let out = FOUND.replace_all(text, |c: &Captures| {
            let kind =
                KINDS.iter().enumerate().find(|(i, _)| c.get(i + 1).is_some()).map_or("EMAIL", |(_, kind)| *kind);
            self.holder(kind, &c[0])
        });
        let out = out.into_owned();
        if self.known.len() != before {
            let list = serde_json::to_string(&self.known).unwrap_or_default();
            let _ =
                fs::create_dir_all(self.file.parent().unwrap_or(&self.file)).and_then(|()| fs::write(&self.file, list));
        }
        out
    }

    /// The real values where the AI wrote placeholders. `None` when there are none.
    pub fn fill(&self, text: &str) -> Option<String> {
        let real = |name: &str| self.known.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        let any = HELD.find_iter(text).any(|m| real(m.as_str()).is_some());
        any.then(|| HELD.replace_all(text, |c: &Captures| real(&c[0]).unwrap_or_else(|| c[0].to_string())).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_values_leave_the_text_and_come_back() {
        let home = std::env::temp_dir().join(format!("wisply-private-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let text = "Ann ann.b@mail.example.com, +49 170 1234567 or 0711/123456, DE89 3704 0044 0532 0130 00; ann.b@mail.example.com";
        let hidden = Private::of(&home, "a").hide(text);
        assert_eq!(hidden, "Ann [EMAIL_1], [PHONE_1] or [PHONE_2], [IBAN_1]; [EMAIL_1]");
        assert_eq!(Private::of(&home, "a").fill(&hidden).as_deref(), Some(text));
        assert_eq!(Private::of(&home, "b").fill(&hidden), None);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn dates_versions_and_numbers_stay() {
        let home = std::env::temp_dir().join(format!("wisply-private-n-{}", std::process::id()));
        for text in
            ["2026-12-30 02:56:11", "1,234,567 +12", "v0.12.3 commit 0a1b2c3d4e", "serde@1.0.2", "10.0.0.1:8080"]
        {
            assert_eq!(Private::of(&home, "a").hide(text), text);
        }
        assert!(!home.exists());
    }
}
