//! One connection to a server, plain or encrypted.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::ring;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use rustls_platform_verifier::Verifier;

use crate::No;
use crate::address::{Server, Tls};

const CONNECT_WAIT: Duration = Duration::from_secs(6);
/// Longer than a question may take, so the server's own message comes first.
const ANSWER_WAIT: Duration = Duration::from_secs(25);
const CHUNK: usize = 64 * 1024;

enum Line {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>),
}

pub struct Wire {
    line: Option<Line>,
    buf: Vec<u8>,
    at: usize,
    host: String,
    /// Whether a password may go over this line as it is: nobody else can read it, and it is the right server.
    pub trusted: bool,
}

fn lost(e: &std::io::Error) -> No {
    let slow = matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock);
    let what = if slow { "the server did not answer in time".into() } else { format!("the connection broke: {e}") };
    No::new(what, "try again, or a smaller question")
}

impl Wire {
    pub fn open(s: &Server) -> Result<Wire, No> {
        let place = format!("{}:{}", s.host, s.port);
        let next = if s.here() { "start the database, then again" } else { "check the address and the firewall" };
        let addrs = (s.host.as_str(), s.port)
            .to_socket_addrs()
            .map_err(|_| No::new(format!("no computer is called {}", s.host), next))?;
        let mut last = String::from("no address");
        for addr in addrs {
            match TcpStream::connect_timeout(&addr, CONNECT_WAIT) {
                Ok(tcp) => {
                    let _ = tcp.set_nodelay(true);
                    let _ = tcp.set_read_timeout(Some(ANSWER_WAIT));
                    let _ = tcp.set_write_timeout(Some(ANSWER_WAIT));
                    return Ok(Wire {
                        line: Some(Line::Plain(tcp)),
                        buf: Vec::new(),
                        at: 0,
                        host: s.host.clone(),
                        trusted: s.here(),
                    });
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(No::new(format!("no {} answers at {place}: {last}", s.kind.word()), next))
    }

    pub fn send(&mut self, data: &[u8]) -> Result<(), No> {
        let done = match &mut self.line {
            Some(Line::Plain(t)) => t.write_all(data).and_then(|()| t.flush()),
            Some(Line::Tls(t)) => t.write_all(data).and_then(|()| t.flush()),
            None => Err(std::io::ErrorKind::NotConnected.into()),
        };
        done.map_err(|e| lost(&e))
    }

    pub fn take(&mut self, n: usize) -> Result<Vec<u8>, No> {
        while self.buf.len() - self.at < n {
            self.more()?;
        }
        let out = self.buf[self.at..self.at + n].to_vec();
        self.at += n;
        Ok(out)
    }

    /// Everything up to the next line end, without it.
    pub fn line(&mut self) -> Result<Vec<u8>, No> {
        loop {
            if let Some(len) = self.buf[self.at..].windows(2).position(|w| w == b"\r\n") {
                let out = self.take(len)?;
                self.at += 2;
                return Ok(out);
            }
            self.more()?;
        }
    }

    fn more(&mut self) -> Result<(), No> {
        self.buf.drain(..self.at);
        self.at = 0;
        let old = self.buf.len();
        self.buf.resize(old + CHUNK, 0);
        let got = match &mut self.line {
            Some(Line::Plain(t)) => t.read(&mut self.buf[old..]),
            Some(Line::Tls(t)) => t.read(&mut self.buf[old..]),
            None => Err(std::io::ErrorKind::NotConnected.into()),
        };
        self.buf.truncate(old + *got.as_ref().unwrap_or(&0));
        if got.map_err(|e| lost(&e))? == 0 {
            return Err(No::new("the server closed the connection", "try again"));
        }
        Ok(())
    }

    /// Encrypts the line. `Verify` wants a valid certificate, else one that nobody signed only means that a password
    /// is not sent as it is.
    pub fn secure(&mut self, tls: Tls) -> Result<(), No> {
        if self.at < self.buf.len() {
            return Err(No::new("the server spoke before the line was encrypted", "somebody may be in between"));
        }
        let Some(Line::Plain(mut tcp)) = self.line.take() else { return Err(No::new("no plain line", "try again")) };
        let bad = |e: String| No {
            tls: true,
            ..No::new(format!("no encrypted line: {e}"), "sslmode=disable in the address")
        };
        let provider = Arc::new(ring::default_provider());
        let check = Arc::new(Check {
            inner: Verifier::new(provider.clone()).map_err(|e| bad(e.to_string()))?,
            strict: tls == Tls::Verify,
            valid: AtomicBool::new(false),
        });
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| bad(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(check.clone())
            .with_no_client_auth();
        let name = ServerName::try_from(self.host.clone()).map_err(|e| bad(e.to_string()))?;
        let mut conn = ClientConnection::new(Arc::new(config), name).map_err(|e| bad(e.to_string()))?;
        while conn.is_handshaking() {
            conn.complete_io(&mut tcp).map_err(|e| bad(e.to_string()))?;
        }
        self.trusted |= check.valid.load(Ordering::Relaxed) || tls == Tls::Require;
        self.line = Some(Line::Tls(Box::new(StreamOwned::new(conn, tcp))));
        Ok(())
    }
}

/// Asks the system whether a certificate is valid and lets a self-made one pass, as databases on a rented server
/// have it, unless the address asks for a valid one.
#[derive(Debug)]
struct Check {
    inner: Verifier,
    strict: bool,
    valid: AtomicBool,
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        chain: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match self.inner.verify_server_cert(cert, chain, name, ocsp, now) {
            Ok(yes) => {
                self.valid.store(true, Ordering::Relaxed);
                Ok(yes)
            }
            Err(e) if self.strict => Err(e),
            Err(_) => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.signed(self.inner.verify_tls12_signature(message, cert, dss))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.signed(self.inner.verify_tls13_signature(message, cert, dss))
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

impl Check {
    /// Old servers make certificates that cannot even be read; the signature counts where the certificate does.
    fn signed(
        &self,
        said: Result<HandshakeSignatureValid, rustls::Error>,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        if self.valid.load(Ordering::Relaxed) { said } else { Ok(HandshakeSignatureValid::assertion()) }
    }
}
