//! MySQL and MariaDB: log in and ask one question.

use ring::digest;

use crate::address::{Server, Tls};
use crate::wire::Wire;
use crate::{No, Rows, WAIT_MS, bytes};

const LONG_PASSWORD: u32 = 0x1;
const LONG_FLAG: u32 = 0x4;
const WITH_DB: u32 = 0x8;
const PROTOCOL_41: u32 = 0x200;
const TLS: u32 = 0x800;
const TRANSACTIONS: u32 = 0x2000;
const SECURE: u32 = 0x8000;
const PLUGINS: u32 = 0x8_0000;
const UTF8MB4: u8 = 45;
const NATIVE: &str = "mysql_native_password";
const CACHING: &str = "caching_sha2_password";
const PART: usize = 0xff_ffff;
const COLUMNS_MAX: u64 = 4096;
const BINARY: u16 = 63;
const BIT: u8 = 0x10;

pub struct My {
    wire: Wire,
    seq: u8,
    pub version: String,
    pub maria: bool,
    /// Rows of a long answer still wait on the line, so nothing else can be asked.
    full: bool,
}

fn cut_short() -> No {
    No::new("the server's answer cannot be read", "is this really a MySQL or MariaDB?")
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], No> {
        let (a, b) = self.0.split_at_checked(n).ok_or_else(cut_short)?;
        self.0 = b;
        Ok(a)
    }

    fn int(&mut self, n: usize) -> Result<u64, No> {
        Ok(self.take(n)?.iter().rev().fold(0, |sum, b| sum << 8 | u64::from(*b)))
    }

    fn word(&mut self) -> Result<String, No> {
        let end = self.0.iter().position(|b| *b == 0).unwrap_or(self.0.len());
        let word = String::from_utf8_lossy(self.take(end)?).into_owned();
        self.0 = self.0.get(1..).unwrap_or_default();
        Ok(word)
    }

    /// A number that says its own length; `None` is NULL.
    fn size(&mut self) -> Result<Option<u64>, No> {
        Ok(match self.int(1)? {
            0xfb => None,
            0xfc => Some(self.int(2)?),
            0xfd => Some(self.int(3)?),
            0xfe => Some(self.int(8)?),
            0xff => return Err(cut_short()),
            n => Some(n),
        })
    }

    fn field(&mut self) -> Result<Option<&'a [u8]>, No> {
        self.size()?.map(|n| self.take(usize::try_from(n).map_err(|_| cut_short())?)).transpose()
    }
}

/// `#28000Access denied for user ...` without its code.
fn refused(packet: &[u8]) -> No {
    let said = packet.get(3..).unwrap_or_default();
    let said = if said.first() == Some(&b'#') { said.get(6..).unwrap_or_default() } else { said };
    No::new(String::from_utf8_lossy(said).into_owned(), "wisply db <which> names the tables and columns")
}

fn sha(kind: &'static digest::Algorithm, parts: &[&[u8]]) -> Vec<u8> {
    let mut c = digest::Context::new(kind);
    parts.iter().for_each(|p| c.update(p));
    c.finish().as_ref().to_vec()
}

fn xor(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b).map(|(x, y)| x ^ y).collect()
}

/// The answer to the server's random numbers, so the password itself is not sent.
fn scramble(plugin: &str, password: &str, salt: &[u8]) -> Option<Vec<u8>> {
    if password.is_empty() {
        return Some(Vec::new());
    }
    let kind = match plugin {
        NATIVE => &digest::SHA1_FOR_LEGACY_USE_ONLY,
        CACHING => &digest::SHA256,
        _ => return None,
    };
    let once = sha(kind, &[password.as_bytes()]);
    let twice = sha(kind, &[&once]);
    let mix = if plugin == NATIVE { sha(kind, &[salt, &twice]) } else { sha(kind, &[&twice, salt]) };
    Some(xor(&once, &mix))
}

impl My {
    pub fn open(s: &Server) -> Result<My, No> {
        match My::open_with(s, s.tls) {
            Err(e) if e.tls && s.tls == Tls::Prefer => My::open_with(s, Tls::Off),
            other => other,
        }
    }

    fn open_with(s: &Server, tls: Tls) -> Result<My, No> {
        let mut my = My { wire: Wire::open(s)?, seq: 0, version: String::new(), maria: false, full: false };
        let hello = my.packet()?;
        if hello.first() == Some(&0xff) {
            return Err(No { next: "the server has to allow this computer".into(), ..refused(&hello) });
        }
        let mut r = Reader(&hello);
        r.take(1)?;
        let version = r.word()?;
        my.maria = version.contains("MariaDB");
        my.version = version.trim_start_matches("5.5.5-").split('-').next().unwrap_or_default().to_string();
        r.take(4)?;
        let mut salt = r.take(8)?.to_vec();
        r.take(1)?;
        let low = r.int(2)?;
        r.take(3)?;
        let can = (low | r.int(2)? << 16) as u32;
        let len = r.int(1)? as usize;
        r.take(10)?;
        salt.extend(r.take(len.saturating_sub(8).max(13))?);
        salt.truncate(20);
        let mut plugin = if can & PLUGINS != 0 { r.word()? } else { NATIVE.to_string() };
        let mut flags = LONG_PASSWORD | LONG_FLAG | PROTOCOL_41 | TRANSACTIONS | SECURE | PLUGINS;
        if !s.db.is_empty() {
            flags |= WITH_DB;
        }
        let head = |flags: u32| {
            let mut out = flags.to_le_bytes().to_vec();
            out.extend(0x0100_0000u32.to_le_bytes());
            out.push(UTF8MB4);
            out.extend([0; 23]);
            out
        };
        let mut encrypted = false;
        if tls != Tls::Off && can & TLS != 0 {
            flags |= TLS;
            my.write(&head(flags))?;
            my.wire.secure(tls)?;
            encrypted = true;
        } else if matches!(tls, Tls::Require | Tls::Verify) {
            return Err(No::new("the server has no encrypted line", "sslmode=prefer in the address"));
        }
        if scramble(&plugin, "x", &salt).is_none() {
            plugin = NATIVE.into();
        }
        let first = scramble(&plugin, &s.password.0, &salt).unwrap_or_default();
        let mut out = head(flags);
        out.extend(s.user.as_bytes());
        out.push(0);
        out.push(first.len() as u8);
        out.extend(&first);
        if !s.db.is_empty() {
            out.extend(s.db.as_bytes());
            out.push(0);
        }
        out.extend(plugin.as_bytes());
        out.push(0);
        my.write(&out)?;
        my.log_in(s, encrypted)?;
        for set in [
            "set session transaction read only".to_string(),
            format!("set session max_execution_time = {WAIT_MS}"),
            format!("set session max_statement_time = {}", WAIT_MS / 1000),
            "set session information_schema_stats_expiry = 0".into(),
        ] {
            // MySQL knows some of these, MariaDB others.
            let _ = my.run(&set, 1);
        }
        my.run("start transaction read only", 1)?;
        Ok(my)
    }

    fn log_in(&mut self, s: &Server, encrypted: bool) -> Result<(), No> {
        loop {
            let packet = self.packet()?;
            match packet.first() {
                Some(0) => return Ok(()),
                Some(0xff) => {
                    return Err(No { next: "check user, password and database name".into(), ..refused(&packet) });
                }
                Some(0xfe) => {
                    let mut r = Reader(&packet[1..]);
                    let plugin = r.word()?;
                    let salt = r.0.strip_suffix(&[0]).unwrap_or(r.0);
                    let answer = scramble(&plugin, &s.password.0, salt).ok_or_else(|| {
                        No::new(format!("the server wants the login {plugin}, wisply does not know it"), "mysql")
                    })?;
                    let empty = answer.is_empty() && plugin == CACHING;
                    self.write(if empty { &[0] } else { &answer })?;
                }
                // The server knows the password from before (3) or wants it once over an encrypted line (4).
                Some(1) if packet.get(1) == Some(&3) => {}
                Some(1) if packet.get(1) == Some(&4) => {
                    if !encrypted || !self.wire.trusted {
                        return Err(No::new(
                            "the server wants the password as it is, and the line is not safe for that",
                            "ssl-mode=required in the address if that server is yours",
                        ));
                    }
                    self.write(format!("{}\0", s.password.0).as_bytes())?;
                }
                _ => return Err(cut_short()),
            }
        }
    }

    fn packet(&mut self) -> Result<Vec<u8>, No> {
        let mut out = Vec::new();
        loop {
            let head = self.wire.take(4)?;
            let len = usize::from(head[0]) | usize::from(head[1]) << 8 | usize::from(head[2]) << 16;
            self.seq = head[3].wrapping_add(1);
            out.extend(self.wire.take(len)?);
            if len < PART {
                return Ok(out);
            }
        }
    }

    fn write(&mut self, body: &[u8]) -> Result<(), No> {
        if body.len() >= PART {
            return Err(No::new("this question is too long", "a shorter one"));
        }
        let mut out = (body.len() as u32).to_le_bytes()[..3].to_vec();
        out.push(self.seq);
        out.extend(body);
        self.seq = self.seq.wrapping_add(1);
        self.wire.send(&out)
    }

    /// The server takes one statement here: several in one text need a switch that is never set.
    pub fn run(&mut self, sql: &str, limit: usize) -> Result<Rows, No> {
        if self.full {
            return Err(No::new("the last answer was too long", "try again"));
        }
        self.seq = 0;
        let mut ask = vec![3];
        ask.extend(sql.as_bytes());
        self.write(&ask)?;
        let first = self.packet()?;
        match first.first() {
            Some(0) => return Ok(Rows::default()),
            Some(0xff) => return Err(refused(&first)),
            Some(0xfb) | None => return Err(cut_short()),
            _ => {}
        }
        let count = Reader(&first).size()?.filter(|n| *n <= COLUMNS_MAX).ok_or_else(cut_short)?;
        let mut rows = Rows::default();
        let mut binary = Vec::new();
        for _ in 0..count {
            let packet = self.packet()?;
            let mut r = Reader(&packet);
            for _ in 0..4 {
                r.field()?;
            }
            rows.heads.push(String::from_utf8_lossy(r.field()?.unwrap_or_default()).into_owned());
            r.field()?;
            r.take(1)?;
            let charset = r.int(2)? as u16;
            r.take(4)?;
            let kind = r.int(1)? as u8;
            binary.push((charset == BINARY && (0xf9..=0xfe).contains(&kind), kind == BIT));
        }
        self.packet()?;
        loop {
            let packet = self.packet()?;
            match packet.first() {
                Some(0xfe) if packet.len() < 9 => return Ok(rows),
                Some(0xff) => return Err(refused(&packet)),
                _ => {}
            }
            if rows.rows.len() >= limit {
                self.full = true;
                rows.more = true;
                return Ok(rows);
            }
            let mut r = Reader(&packet);
            let mut row = Vec::new();
            for (raw, bit) in &binary {
                row.push(r.field()?.map(|v| match (raw, bit) {
                    (_, true) => v.iter().fold(0u64, |sum, b| sum << 8 | u64::from(*b)).to_string(),
                    (true, _) => bytes(v),
                    _ => String::from_utf8_lossy(v).into_owned(),
                }));
            }
            rows.rows.push(row);
        }
    }
}

impl Drop for My {
    fn drop(&mut self) {
        if !self.full {
            self.seq = 0;
            let _ = self.write(&[1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_answers_undo_what_the_server_does() {
        let salt: Vec<u8> = (1..=20).collect();
        let native = scramble(NATIVE, "secret", &salt).unwrap();
        // The server keeps SHA1(SHA1(password)) and gets SHA1(password) back out of the answer.
        let kept = sha(&digest::SHA1_FOR_LEGACY_USE_ONLY, &[&sha(&digest::SHA1_FOR_LEGACY_USE_ONLY, &[b"secret"])]);
        let once = xor(&native, &sha(&digest::SHA1_FOR_LEGACY_USE_ONLY, &[&salt, &kept]));
        assert_eq!(sha(&digest::SHA1_FOR_LEGACY_USE_ONLY, &[&once]), kept);
        assert_eq!(scramble(CACHING, "secret", &salt).unwrap().len(), 32);
        assert_eq!(scramble(CACHING, "", &salt), Some(Vec::new()));
        assert_eq!(scramble("client_ed25519", "x", &salt), None);
    }

    #[test]
    fn lengths_and_errors_are_read() {
        assert_eq!(Reader(&[0xfc, 0x10, 0x27]).size().unwrap(), Some(10_000));
        assert_eq!(Reader(&[0xfb]).size().unwrap(), None);
        assert!(Reader(&[5, 1]).field().is_err());
        assert_eq!(refused(b"\xff\x15\x04#28000Access denied").what, "Access denied");
    }
}
