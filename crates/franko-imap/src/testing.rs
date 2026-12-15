//! Mock-IMAP-Server für Tests (Feature `testing`). Nie im ausgelieferten Programm.
//!
//! Spricht genug IMAP für Verbindung und Anmeldung: Begrüßung, CAPABILITY, STARTTLS, LOGIN,
//! AUTHENTICATE (PLAIN, LOGIN, CRAM-MD5, SCRAM-SHA-1/-256 mit und ohne -PLUS), NOOP, LOGOUT.
//! Auf Wunsch streut er unbekannte Antworten (mit Literal) ein und schleust nach STARTTLS Daten
//! ein, um die Abwehr zu prüfen.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::sasl::{ScramHash, ScramServer, cram_md5_response};
use franko_core::secret::Secret;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::{TcpListener, TcpStream};

use crate::framing::Framer;

/// Transport des Mock-Servers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockTls {
    /// Implizites TLS ab dem ersten Byte.
    Implicit,
    /// Klartext mit STARTTLS-Angebot.
    StartTls,
    /// Klartext ohne STARTTLS.
    Plain,
}

#[derive(Debug, Clone)]
pub struct MockConfig {
    pub tls: MockTls,
    /// Zertifikat aus `tests/fixtures/tls`.
    pub cert: &'static str,
    /// Angebotene SASL-Verfahren (PLUS-Varianten nur über TLS).
    pub mechanisms: Vec<&'static str>,
    pub sasl_ir: bool,
    pub literal_plus: bool,
    /// Ohne TLS `LOGINDISABLED` melden und keine Verfahren anbieten.
    pub login_disabled_without_tls: bool,
    pub capability_in_greeting: bool,
    pub username: String,
    pub password: String,
    /// Unbekannte Antworten (`* XUNKNOWN …` mit Literal) vor jedem Abschluss.
    pub noise: bool,
    /// Nach `STARTTLS OK` im Klartext eine gefälschte Antwort hinterherschicken.
    pub inject_after_starttls: bool,
    /// SCRAM-PLUS: Bindungsdaten absichtlich falsch melden.
    pub reject_channel_binding: bool,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            tls: MockTls::Implicit,
            cert: "server-a",
            mechanisms: vec!["SCRAM-SHA-256", "PLAIN", "LOGIN"],
            sasl_ir: true,
            literal_plus: true,
            login_disabled_without_tls: true,
            capability_in_greeting: true,
            username: "tim@example.org".into(),
            password: "franko-test".into(),
            noise: true,
            inject_after_starttls: false,
            reject_channel_binding: false,
        }
    }
}

/// Laufender Mock-Server auf `127.0.0.1:port`.
#[derive(Debug, Clone)]
pub struct MockServer {
    pub port: u16,
    log: Arc<Mutex<Vec<String>>>,
}

impl MockServer {
    pub async fn start(cfg: MockConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let server = Self {
            port,
            log: log.clone(),
        };
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let cfg = cfg.clone();
                let log = log.clone();
                tokio::spawn(async move {
                    let _ = serve(tcp, cfg, log).await;
                });
            }
        });
        server
    }

    /// Empfangene Befehle (Name, bei AUTHENTICATE mit Verfahren), z. B. `AUTHENTICATE PLAIN`.
    pub fn commands(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

enum MockStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::server::TlsStream<TcpStream>>),
    Gone,
}

impl AsyncRead for MockStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            MockStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            MockStream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
            MockStream::Gone => Poll::Ready(Ok(())),
        }
    }
}

impl AsyncWrite for MockStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            MockStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            MockStream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
            MockStream::Gone => Poll::Ready(Ok(0)),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            MockStream::Plain(s) => Pin::new(s).poll_flush(cx),
            MockStream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
            MockStream::Gone => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            MockStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            MockStream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
            MockStream::Gone => Poll::Ready(Ok(())),
        }
    }
}

struct Conn {
    stream: MockStream,
    framer: Framer,
    cfg: MockConfig,
    authed: bool,
}

impl Conn {
    fn is_tls(&self) -> bool {
        matches!(self.stream, MockStream::Tls(_))
    }

    fn channel_binding(&self) -> Option<Vec<u8>> {
        let MockStream::Tls(tls) = &self.stream else {
            return None;
        };
        let mut out = vec![0u8; 32];
        tls.get_ref()
            .1
            .export_keying_material(&mut out, b"EXPORTER-Channel-Binding", None)
            .ok()?;
        if self.cfg.reject_channel_binding {
            out[0] ^= 0xff;
        }
        Some(out)
    }

    fn capabilities(&self) -> String {
        let mut caps = vec!["IMAP4rev1".to_string()];
        if self.authed {
            caps.extend(
                [
                    "IDLE",
                    "CONDSTORE",
                    "QRESYNC",
                    "ENABLE",
                    "MOVE",
                    "SPECIAL-USE",
                    "NAMESPACE",
                ]
                .map(String::from),
            );
        } else {
            if self.cfg.tls == MockTls::StartTls && !self.is_tls() {
                caps.push("STARTTLS".into());
            }
            if self.cfg.login_disabled_without_tls && !self.is_tls() {
                caps.push("LOGINDISABLED".into());
            } else {
                for m in &self.cfg.mechanisms {
                    if !m.ends_with("-PLUS") || self.is_tls() {
                        caps.push(format!("AUTH={m}"));
                    }
                }
            }
            if self.cfg.sasl_ir {
                caps.push("SASL-IR".into());
            }
        }
        if self.cfg.literal_plus {
            caps.push("LITERAL+".into());
        }
        caps.join(" ")
    }

    async fn send(&mut self, text: &str) -> std::io::Result<()> {
        self.stream.write_all(text.as_bytes()).await?;
        self.stream.flush().await
    }

    async fn finish(&mut self, tag: &str, rest: &str) -> std::io::Result<()> {
        if self.cfg.noise {
            self.send("* XUNKNOWN vendor-data {5}\r\nab\r\nc\r\n")
                .await?;
        }
        self.send(&format!("{tag} {rest}\r\n")).await
    }

    /// Nächste Einheit vom Client; `None` bei Verbindungsende.
    async fn read_frame(&mut self) -> std::io::Result<Option<Vec<u8>>> {
        let mut buf = [0u8; 4096];
        loop {
            match self.framer.next_frame() {
                Ok(Some(f)) => return Ok(Some(f)),
                Ok(None) => {}
                Err(_) => return Ok(None),
            }
            if self.framer.take_sync_request() {
                self.send("+ Ready for literal\r\n").await?;
            }
            let n = self.stream.read(&mut buf).await?;
            if n == 0 {
                return Ok(None);
            }
            self.framer.push(&buf[..n]);
        }
    }

    async fn read_line(&mut self) -> std::io::Result<Option<String>> {
        Ok(self
            .read_frame()
            .await?
            .map(|f| String::from_utf8_lossy(&f).trim_end().to_string()))
    }
}

async fn serve(
    tcp: TcpStream,
    cfg: MockConfig,
    log: Arc<Mutex<Vec<String>>>,
) -> std::io::Result<()> {
    let acceptor = franko_net::testing::acceptor(cfg.cert);
    let stream = match cfg.tls {
        MockTls::Implicit => MockStream::Tls(Box::new(acceptor.accept(tcp).await?)),
        _ => MockStream::Plain(tcp),
    };
    let mut c = Conn {
        stream,
        framer: Framer::default(),
        cfg,
        authed: false,
    };
    let greeting = if c.cfg.capability_in_greeting {
        format!(
            "* OK [CAPABILITY {}] Franko-Mock bereit\r\n",
            c.capabilities()
        )
    } else {
        "* OK Franko-Mock bereit\r\n".to_string()
    };
    c.send(&greeting).await?;
    while let Some(frame) = c.read_frame().await? {
        let (tag, name, args) = parse_command(&frame);
        let entry = match name.as_str() {
            "AUTHENTICATE" => format!(
                "AUTHENTICATE {}",
                String::from_utf8_lossy(args.first().map(Vec::as_slice).unwrap_or_default())
                    .to_ascii_uppercase()
            ),
            _ => name.clone(),
        };
        log.lock().unwrap().push(entry);
        match name.as_str() {
            "CAPABILITY" => {
                let caps = c.capabilities();
                c.send(&format!("* CAPABILITY {caps}\r\n")).await?;
                c.finish(&tag, "OK CAPABILITY erledigt").await?;
            }
            "NOOP" => c.finish(&tag, "OK NOOP erledigt").await?,
            "LOGOUT" => {
                c.send("* BYE Franko-Mock verabschiedet sich\r\n").await?;
                c.send(&format!("{tag} OK LOGOUT erledigt\r\n")).await?;
                return Ok(());
            }
            "STARTTLS" if c.cfg.tls == MockTls::StartTls && !c.is_tls() => {
                let mut reply = format!("{tag} OK Begin TLS negotiation now\r\n");
                if c.cfg.inject_after_starttls {
                    reply.push_str("* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN] eingeschleust\r\n");
                }
                c.send(&reply).await?;
                let MockStream::Plain(tcp) = std::mem::replace(&mut c.stream, MockStream::Gone)
                else {
                    return Ok(());
                };
                c.framer.clear();
                c.stream = MockStream::Tls(Box::new(acceptor.accept(tcp).await?));
            }
            "LOGIN" => {
                if c.cfg.login_disabled_without_tls && !c.is_tls() {
                    c.finish(&tag, "NO [PRIVACYREQUIRED] Erst TLS").await?;
                    continue;
                }
                let user = args.first().cloned().unwrap_or_default();
                let pass = args.get(1).cloned().unwrap_or_default();
                if user == c.cfg.username.as_bytes() && pass == c.cfg.password.as_bytes() {
                    c.authed = true;
                    let caps = c.capabilities();
                    c.finish(&tag, &format!("OK [CAPABILITY {caps}] Angemeldet"))
                        .await?;
                } else {
                    c.finish(&tag, "NO [AUTHENTICATIONFAILED] Authentication failed.")
                        .await?;
                }
            }
            "AUTHENTICATE" => authenticate(&mut c, &tag, &args).await?,
            _ => c.finish(&tag, "BAD Unbekannter Befehl").await?,
        }
    }
    Ok(())
}

async fn authenticate(c: &mut Conn, tag: &str, args: &[Vec<u8>]) -> std::io::Result<()> {
    let mech = String::from_utf8_lossy(args.first().map(Vec::as_slice).unwrap_or_default())
        .to_ascii_uppercase();
    let offered = c
        .capabilities()
        .split(' ')
        .any(|w| w == format!("AUTH={mech}"));
    if !offered {
        return c.finish(tag, "NO Verfahren nicht angeboten").await;
    }
    let initial = match args.get(1) {
        Some(ir) if ir.as_slice() == b"=" => Some(Vec::new()),
        Some(ir) => Some(B64.decode(ir).unwrap_or_default()),
        None => None,
    };
    let fail = "NO [AUTHENTICATIONFAILED] Authentication failed.";
    // Fragt beim Client nach; `None` bei Abbruch (`*`) oder Verbindungsende.
    macro_rules! ask {
        ($challenge:expr) => {{
            c.send(&format!("+ {}\r\n", B64.encode($challenge))).await?;
            match c.read_line().await? {
                Some(line) if line == "*" => {
                    return c.send(&format!("{tag} BAD Abgebrochen\r\n")).await;
                }
                Some(line) => B64.decode(line.as_bytes()).unwrap_or_default(),
                None => return Ok(()),
            }
        }};
    }
    let ok = match mech.as_str() {
        "PLAIN" => {
            let msg = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            let parts: Vec<&[u8]> = msg.split(|b| *b == 0).collect();
            parts.len() == 3
                && parts[1] == c.cfg.username.as_bytes()
                && parts[2] == c.cfg.password.as_bytes()
        }
        "LOGIN" => {
            let user = ask!(b"Username:");
            let pass = ask!(b"Password:");
            user == c.cfg.username.as_bytes() && pass == c.cfg.password.as_bytes()
        }
        "CRAM-MD5" => {
            let challenge = b"<1896.697170952@franko-mock>";
            let resp = ask!(challenge);
            let expected = cram_md5_response(
                &c.cfg.username,
                &Secret::new(c.cfg.password.clone()),
                challenge,
            );
            resp == expected
        }
        m if m.starts_with("SCRAM-") => {
            let hash = if m.starts_with("SCRAM-SHA-256") {
                ScramHash::Sha256
            } else {
                ScramHash::Sha1
            };
            let plus_offered = c
                .capabilities()
                .split(' ')
                .any(|w| w.starts_with("AUTH=SCRAM-") && w.ends_with("-PLUS"));
            let mut server = ScramServer::new(
                hash,
                &c.cfg.username,
                &c.cfg.password,
                plus_offered,
                c.channel_binding(),
            );
            let client_first = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            // Fehler zum Channel Binding meldet der Server per `e=…` (RFC 5802), falsche
            // Passwörter wie Dovecot mit einem schlichten NO.
            match server.server_first(&String::from_utf8_lossy(&client_first)) {
                Err(e) if e.contains("channel-binding") => {
                    let _ = ask!(e.as_bytes());
                    false
                }
                Err(_) => false,
                Ok(server_first) => {
                    let client_final = ask!(server_first.as_bytes());
                    match server.server_final(&String::from_utf8_lossy(&client_final)) {
                        Err(e) if e.contains("channel-binding") => {
                            let _ = ask!(e.as_bytes());
                            false
                        }
                        Err(_) => false,
                        Ok(v) => {
                            let _ = ask!(v.as_bytes());
                            true
                        }
                    }
                }
            }
        }
        _ => false,
    };
    if ok {
        c.authed = true;
        let caps = c.capabilities();
        c.finish(tag, &format!("OK [CAPABILITY {caps}] Angemeldet"))
            .await
    } else {
        c.finish(tag, fail).await
    }
}

/// Zerlegt einen Client-Befehl in Tag, Namen (Großbuchstaben) und Argumente.
fn parse_command(frame: &[u8]) -> (String, String, Vec<Vec<u8>>) {
    let mut p = 0;
    let word = |p: &mut usize| -> String {
        let start = *p;
        while *p < frame.len() && !matches!(frame[*p], b' ' | b'\r') {
            *p += 1;
        }
        let w = String::from_utf8_lossy(&frame[start..*p]).into_owned();
        if *p < frame.len() && frame[*p] == b' ' {
            *p += 1;
        }
        w
    };
    let tag = word(&mut p);
    let mut name = word(&mut p).to_ascii_uppercase();
    if name == "UID" {
        name = format!("UID {}", word(&mut p).to_ascii_uppercase());
    }
    let mut args = Vec::new();
    while p < frame.len() && frame[p] != b'\r' {
        match frame[p] {
            b' ' => p += 1,
            b'"' => {
                p += 1;
                let mut v = Vec::new();
                while p < frame.len() && frame[p] != b'"' {
                    if frame[p] == b'\\' {
                        p += 1;
                    }
                    v.push(frame[p]);
                    p += 1;
                }
                p += 1;
                args.push(v);
            }
            b'{' => {
                let close = p + frame[p..].iter().position(|b| *b == b'}').unwrap();
                let n: usize = String::from_utf8_lossy(&frame[p + 1..close])
                    .trim_end_matches('+')
                    .parse()
                    .unwrap();
                let start = close + 3;
                args.push(frame[start..start + n].to_vec());
                p = start + n;
            }
            _ => {
                let start = p;
                while p < frame.len() && !matches!(frame[p], b' ' | b'\r') {
                    p += 1;
                }
                args.push(frame[start..p].to_vec());
            }
        }
    }
    (tag, name, args)
}
