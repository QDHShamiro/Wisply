//! Postgres: what `psql` needs to say to log in and ask one question.

use std::num::NonZeroU32;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use md5::{Digest, Md5};
use ring::rand::{SecureRandom, SystemRandom};
use ring::{digest, hmac, pbkdf2};

use crate::address::{Server, Tls};
use crate::wire::Wire;
use crate::{No, Rows, WAIT_MS};

const ASK_TLS: u32 = 80_877_103;
const VERSION: u32 = 196_608;
const LONGEST: usize = 256 * 1024 * 1024;

pub struct Pg {
    wire: Wire,
    pub version: String,
    forced: bool,
}

fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend((body.len() as u32 + 4).to_be_bytes());
    out.extend(body);
    out
}

fn text_of(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).trim_end_matches('\0').to_string()
}

/// What the server says about an error: the message, then its own hint.
fn refused(body: &[u8]) -> No {
    let mut said = (String::new(), String::new());
    for field in body.split(|b| *b == 0) {
        match field.first() {
            Some(b'M') => said.0 = text_of(&field[1..]),
            Some(b'H') => said.1 = text_of(&field[1..]),
            _ => {}
        }
    }
    let (what, hint) = said;
    let next = if hint.is_empty() { "wisply db <which> names the tables and columns".into() } else { hint };
    No::new(what, next)
}

fn cut_short() -> No {
    No::new("the server's answer cannot be read", "is this really a Postgres?")
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], No> {
        let (a, b) = self.0.split_at_checked(n).ok_or_else(cut_short)?;
        self.0 = b;
        Ok(a)
    }

    fn u16(&mut self) -> Result<u16, No> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().expect("two")))
    }

    fn u32(&mut self) -> Result<u32, No> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().expect("four")))
    }

    fn word(&mut self) -> Result<String, No> {
        let end = self.0.iter().position(|b| *b == 0).ok_or_else(cut_short)?;
        let word = text_of(self.take(end)?);
        self.take(1)?;
        Ok(word)
    }
}

impl Pg {
    pub fn open(s: &Server) -> Result<Pg, No> {
        match Pg::open_with(s, s.tls) {
            Err(e) if e.tls && s.tls == Tls::Prefer => Pg::open_with(s, Tls::Off),
            other => other,
        }
    }

    fn open_with(s: &Server, tls: Tls) -> Result<Pg, No> {
        let mut wire = Wire::open(s)?;
        if tls != Tls::Off {
            let mut ask = 8u32.to_be_bytes().to_vec();
            ask.extend(ASK_TLS.to_be_bytes());
            wire.send(&ask)?;
            if wire.take(1)? == b"S" {
                wire.secure(tls)?;
            } else if tls != Tls::Prefer {
                return Err(No::new("the server has no encrypted line", "sslmode=prefer in the address"));
            }
        }
        let user = if s.user.is_empty() { "postgres" } else { &s.user };
        let db = if s.db.is_empty() { user } else { &s.db };
        let mut body = VERSION.to_be_bytes().to_vec();
        for part in ["user", user, "database", db, "application_name", "wisply", "client_encoding", "UTF8", ""] {
            body.extend(part.as_bytes());
            body.push(0);
        }
        let mut hello = (body.len() as u32 + 4).to_be_bytes().to_vec();
        hello.extend(body);
        wire.send(&hello)?;
        let mut pg = Pg { wire, version: String::new(), forced: tls == Tls::Require };
        pg.log_in(user, &s.password.0)?;
        pg.begin()?;
        Ok(pg)
    }

    fn begin(&mut self) -> Result<(), No> {
        self.simple(&format!("begin read only; set local statement_timeout = {WAIT_MS}"))
    }

    /// The next message that means something here: notices and settings are kept or passed over.
    fn next(&mut self) -> Result<(u8, Vec<u8>), No> {
        loop {
            let kind = self.wire.take(1)?[0];
            let len = self.wire.take(4)?;
            let len = u32::from_be_bytes(len.try_into().expect("four")) as usize;
            if !(4..LONGEST).contains(&len) {
                return Err(cut_short());
            }
            let body = self.wire.take(len - 4)?;
            match kind {
                b'S' => {
                    let mut r = Reader(&body);
                    if r.word()? == "server_version" {
                        self.version = r.word()?.split(' ').next().unwrap_or_default().to_string();
                    }
                }
                b'N' | b'A' | b'K' => {}
                _ => return Ok((kind, body)),
            }
        }
    }

    fn log_in(&mut self, user: &str, password: &str) -> Result<(), No> {
        let mut proof = None;
        loop {
            let (kind, body) = self.next()?;
            match kind {
                b'E' => return Err(No { next: "check user, password and database name".into(), ..refused(&body) }),
                b'Z' => return Ok(()),
                b'R' => {}
                _ => return Err(cut_short()),
            }
            let mut r = Reader(&body);
            match r.u32()? {
                0 => {}
                3 if self.wire.trusted || self.forced => self.answer(format!("{password}\0").as_bytes())?,
                3 => {
                    return Err(No::new(
                        "the server wants the password as it is, and its certificate is not valid",
                        "sslmode=require in the address if that server is yours",
                    ));
                }
                5 => {
                    let salt = r.take(4)?;
                    let inner = hex(&Md5::digest(format!("{password}{user}")));
                    let outer = hex(&Md5::digest([inner.as_bytes(), salt].concat()));
                    self.answer(format!("md5{outer}\0").as_bytes())?;
                }
                10 => {
                    if !text_of(r.0).split('\0').any(|m| m == "SCRAM-SHA-256") {
                        return Err(No::new("the server wants a login wisply does not know", "psql"));
                    }
                    let p = Proof::new(password)?;
                    let first = format!("n,,{}", p.bare);
                    let mut out = b"SCRAM-SHA-256\0".to_vec();
                    out.extend((first.len() as u32).to_be_bytes());
                    out.extend(first.as_bytes());
                    self.answer(&out)?;
                    proof = Some(p);
                }
                11 => {
                    let p = proof.as_mut().ok_or_else(cut_short)?;
                    let last = p.answer(&text_of(r.0))?;
                    self.answer(last.as_bytes())?;
                }
                12 => {
                    let sign = proof.as_ref().map(|p| p.server.clone()).ok_or_else(cut_short)?;
                    if !text_of(r.0).split(',').any(|f| f == sign) {
                        return Err(No::new(
                            "the server does not know the password itself",
                            "somebody may be in between",
                        ));
                    }
                }
                _ => return Err(No::new("the server wants a login wisply does not know", "psql")),
            }
        }
    }

    fn answer(&mut self, body: &[u8]) -> Result<(), No> {
        self.wire.send(&message(b'p', body))
    }

    fn simple(&mut self, sql: &str) -> Result<(), No> {
        self.wire.send(&message(b'Q', format!("{sql}\0").as_bytes()))?;
        let mut wrong = None;
        loop {
            match self.next()? {
                (b'E', body) => wrong = Some(refused(&body)),
                (b'Z', _) => return wrong.map_or(Ok(()), Err),
                _ => {}
            }
        }
    }

    /// One statement in the extended protocol, which refuses a second one behind a semicolon.
    pub fn run(&mut self, sql: &str, limit: usize) -> Result<Rows, No> {
        let mut out = message(b'P', format!("\0{sql}\0\0\0").as_bytes());
        out.extend(message(b'B', &[0; 8]));
        out.extend(message(b'D', b"P\0"));
        let mut execute = vec![0];
        // One more than asked for tells whether there are more.
        execute.extend((limit as u32 + 1).to_be_bytes());
        out.extend(message(b'E', &execute));
        out.extend(message(b'S', &[]));
        self.wire.send(&out)?;
        let mut rows = Rows::default();
        let mut wrong = None;
        loop {
            let (kind, body) = self.next()?;
            let mut r = Reader(&body);
            match kind {
                b'T' => {
                    for _ in 0..r.u16()? {
                        rows.heads.push(r.word()?);
                        r.take(18)?;
                    }
                }
                b'D' => {
                    let mut row = Vec::new();
                    for _ in 0..r.u16()? {
                        let len = r.u32()?;
                        row.push(if len == u32::MAX {
                            None
                        } else {
                            Some(String::from_utf8_lossy(r.take(len as usize)?).into_owned())
                        });
                    }
                    rows.rows.push(row);
                }
                b'E' => wrong = Some(refused(&body)),
                b'Z' => break,
                _ => {}
            }
        }
        rows.more = rows.rows.len() > limit;
        rows.rows.truncate(limit);
        let Some(wrong) = wrong else { return Ok(rows) };
        // After an error the server ignores everything until the transaction ends.
        self.simple("rollback")?;
        self.begin()?;
        Err(wrong)
    }
}

impl Drop for Pg {
    fn drop(&mut self) {
        let _ = self.wire.send(&message(b'X', &[]));
    }
}

fn hex(raw: &[u8]) -> String {
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

/// SCRAM-SHA-256 (RFC 7677): both sides prove the password without sending it.
struct Proof {
    password: String,
    nonce: String,
    bare: String,
    /// What the server has to answer at the end.
    server: String,
}

impl Proof {
    fn new(password: &str) -> Result<Proof, No> {
        let mut raw = [0u8; 18];
        SystemRandom::new().fill(&mut raw).map_err(|_| No::new("no random numbers from the system", "try again"))?;
        let nonce = B64.encode(raw);
        Ok(Proof { password: password.into(), bare: format!("n=,r={nonce}"), nonce, server: String::new() })
    }

    fn answer(&mut self, first: &str) -> Result<String, No> {
        let field = |k: &str| first.split(',').find_map(|f| f.strip_prefix(k)).ok_or_else(cut_short);
        let (nonce, salt, times) = (field("r=")?, field("s=")?, field("i=")?);
        let salt = B64.decode(salt).map_err(|_| cut_short())?;
        let times = times.parse::<u32>().ok().filter(|n| *n <= 10_000_000).and_then(NonZeroU32::new);
        let times = times.ok_or_else(cut_short)?;
        if !nonce.starts_with(&self.nonce) {
            return Err(No::new("the server answered somebody else's login", "somebody may be in between"));
        }
        let mut salted = [0u8; 32];
        pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, times, &salt, self.password.as_bytes(), &mut salted);
        let sign = |key: &[u8], text: &str| hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), text.as_bytes());
        let last = format!("c=biws,r={nonce}");
        let all = format!("{},{first},{last}", self.bare);
        let client = sign(&salted, "Client Key");
        let stored = digest::digest(&digest::SHA256, client.as_ref());
        let signed = sign(stored.as_ref(), &all);
        let proof: Vec<u8> = client.as_ref().iter().zip(signed.as_ref()).map(|(a, b)| a ^ b).collect();
        let server = sign(sign(&salted, "Server Key").as_ref(), &all);
        self.server = format!("v={}", B64.encode(server.as_ref()));
        Ok(format!("{last},p={}", B64.encode(proof)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_proof_is_the_one_of_the_standard() {
        let nonce = "rOprNGfwEbeRWgbNEkqO";
        let mut p = Proof {
            password: "pencil".into(),
            nonce: nonce.into(),
            bare: format!("n=user,r={nonce}"),
            server: String::new(),
        };
        let first = "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";
        let last = p.answer(first).unwrap();
        assert_eq!(
            last,
            "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
        );
        assert_eq!(p.server, "v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=");
        assert!(p.answer("r=other,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096").is_err());
        assert!(p.answer("r=rOprNGfwEbeRWgbNEkqOx,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=0").is_err());
    }

    #[test]
    fn an_error_says_the_message_and_the_hint() {
        let e = refused(b"SERROR\0C42703\0Mcolumn \"nam\" does not exist\0HPerhaps you meant \"name\".\0\0");
        assert_eq!(
            (e.what.as_str(), e.next.as_str()),
            ("column \"nam\" does not exist", "Perhaps you meant \"name\".")
        );
    }
}
