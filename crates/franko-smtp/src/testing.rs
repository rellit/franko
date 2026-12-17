//! Mock-SMTP-Server für Tests (Feature `testing`). Nie im ausgelieferten Programm.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::sasl::{ScramHash, ScramServer, cram_md5_response, oauth_server_check};
use franko_core::secret::Secret;
pub use franko_net::testing::ClientAuth;
use franko_net::testing::TestStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockTls {
    Implicit,
    StartTls,
    Plain,
}

#[derive(Debug, Clone)]
pub struct MockConfig {
    pub tls: MockTls,
    pub cert: &'static str,
    /// Angebotene Verfahren; ohne TLS bietet der Server (wie üblich) keine an.
    pub mechanisms: Vec<&'static str>,
    pub auth_without_tls: bool,
    pub username: String,
    pub password: String,
    pub inject_after_starttls: bool,
    /// Größenlimit in `SIZE` (0 = keins nennen).
    pub size: u64,
    /// Empfänger, die mit 550 abgelehnt werden.
    pub reject: Vec<String>,
    /// `SMTPUTF8` anbieten.
    pub smtputf8: bool,
    /// Nach dem abschließenden Punkt die Verbindung ohne Antwort schließen (Mail ist da).
    pub drop_after_data: bool,
    /// Angenommenes OAuth2-Token (OAUTHBEARER, XOAUTH2).
    pub oauth_token: Option<String>,
    /// Client-Zertifikat der Test-CA verlangen (EXTERNAL: `commonName` = Benutzer).
    pub client_auth: ClientAuth,
}

/// Eine angenommene Mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// Parameter nach `MAIL FROM:` (z. B. `<a@b> SIZE=123`).
    pub from: String,
    pub rcpts: Vec<String>,
    /// Inhalt ohne Dot-Stuffing, CRLF.
    pub data: Vec<u8>,
}

#[derive(Debug, Default)]
struct Shared {
    offline: bool,
    messages: Vec<Received>,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            tls: MockTls::Implicit,
            cert: "server-a",
            mechanisms: vec!["SCRAM-SHA-256", "PLAIN", "LOGIN"],
            auth_without_tls: false,
            username: "tim@example.org".into(),
            password: "franko-test".into(),
            inject_after_starttls: false,
            size: 10_240_000,
            reject: Vec::new(),
            smtputf8: false,
            drop_after_data: false,
            oauth_token: None,
            client_auth: ClientAuth::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MockServer {
    pub port: u16,
    log: Arc<Mutex<Vec<String>>>,
    shared: Arc<Mutex<Shared>>,
}

impl MockServer {
    pub async fn start(cfg: MockConfig) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let log = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::new(Mutex::new(Shared::default()));
        let server = Self {
            port,
            log: log.clone(),
            shared: shared.clone(),
        };
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                if shared.lock().unwrap().offline {
                    // „Netz weg“: Verbindung sofort wieder zu.
                    drop(tcp);
                    continue;
                }
                let cfg = cfg.clone();
                let log = log.clone();
                let shared = shared.clone();
                tokio::spawn(async move {
                    let _ = serve(tcp, cfg, log, shared).await;
                });
            }
        });
        server
    }

    /// Angenommene Mails in Eingangsreihenfolge.
    pub fn messages(&self) -> Vec<Received> {
        self.shared.lock().unwrap().messages.clone()
    }

    /// Simuliert einen Netzausfall: neue Verbindungen werden sofort geschlossen.
    pub fn set_offline(&self, offline: bool) {
        self.shared.lock().unwrap().offline = offline;
    }

    /// Empfangene Befehle, z. B. `EHLO`, `AUTH PLAIN`.
    pub fn commands(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }
}

struct Conn {
    stream: TestStream,
    buf: Vec<u8>,
    cfg: MockConfig,
}

impl Conn {
    async fn send(&mut self, text: &str) -> std::io::Result<()> {
        self.stream.write_all(text.as_bytes()).await?;
        self.stream.flush().await
    }

    async fn line(&mut self) -> std::io::Result<Option<String>> {
        let mut tmp = [0u8; 4096];
        loop {
            if let Some(end) = self.buf.windows(2).position(|w| w == b"\r\n") {
                let line: Vec<u8> = self.buf.drain(..end + 2).collect();
                return Ok(Some(String::from_utf8_lossy(&line[..end]).into_owned()));
            }
            let n = self.stream.read(&mut tmp).await?;
            if n == 0 {
                return Ok(None);
            }
            self.buf.extend_from_slice(&tmp[..n]);
        }
    }

    fn ehlo_lines(&self) -> Vec<String> {
        let mut lines = vec!["franko-mock".to_string(), "PIPELINING".into()];
        if self.cfg.size > 0 {
            lines.push(format!("SIZE {}", self.cfg.size));
        }
        if self.cfg.smtputf8 {
            lines.push("SMTPUTF8".into());
        }
        if self.cfg.tls == MockTls::StartTls && !self.stream.is_tls() {
            lines.push("STARTTLS".into());
        }
        if self.stream.is_tls() || self.cfg.auth_without_tls {
            let mechs: Vec<&str> = self
                .cfg
                .mechanisms
                .iter()
                .copied()
                .filter(|m| !m.ends_with("-PLUS") || self.stream.is_tls())
                .collect();
            if !mechs.is_empty() {
                lines.push(format!("AUTH {}", mechs.join(" ")));
            }
        }
        lines.push("8BITMIME".into());
        lines
    }
}

async fn serve(
    tcp: TcpStream,
    cfg: MockConfig,
    log: Arc<Mutex<Vec<String>>>,
    shared: Arc<Mutex<Shared>>,
) -> std::io::Result<()> {
    let acceptor = franko_net::testing::acceptor_with(cfg.cert, cfg.client_auth, None);
    let stream = match cfg.tls {
        MockTls::Implicit => TestStream::Tls(Box::new(acceptor.accept(tcp).await?)),
        _ => TestStream::Plain(tcp),
    };
    let mut c = Conn {
        stream,
        buf: Vec::new(),
        cfg,
    };
    c.send("220 franko-mock ESMTP bereit\r\n").await?;
    let mut from: Option<String> = None;
    let mut rcpts: Vec<String> = Vec::new();
    while let Some(line) = c.line().await? {
        let mut words = line.split(' ');
        let verb = words.next().unwrap_or_default().to_ascii_uppercase();
        let entry = if verb == "AUTH" {
            format!(
                "AUTH {}",
                words
                    .clone()
                    .next()
                    .unwrap_or_default()
                    .to_ascii_uppercase()
            )
        } else {
            verb.clone()
        };
        log.lock().unwrap().push(entry);
        match verb.as_str() {
            "EHLO" => {
                let lines = c.ehlo_lines();
                let mut out = String::new();
                for (i, l) in lines.iter().enumerate() {
                    let sep = if i + 1 == lines.len() { ' ' } else { '-' };
                    out.push_str(&format!("250{sep}{l}\r\n"));
                }
                c.send(&out).await?;
            }
            "STARTTLS" if c.cfg.tls == MockTls::StartTls && !c.stream.is_tls() => {
                let mut reply = "220 Ready to start TLS\r\n".to_string();
                if c.cfg.inject_after_starttls {
                    reply.push_str("250 eingeschleust\r\n");
                }
                c.send(&reply).await?;
                let plain = std::mem::replace(&mut c.stream, TestStream::Gone);
                c.buf.clear();
                c.stream = plain.upgrade(&acceptor).await?;
            }
            "AUTH" => {
                let mech = words.next().unwrap_or_default().to_ascii_uppercase();
                let initial = words.next().map(|ir| {
                    if ir == "=" {
                        Vec::new()
                    } else {
                        B64.decode(ir).unwrap_or_default()
                    }
                });
                auth(&mut c, &mech, initial).await?;
            }
            "MAIL" => {
                let arg = line[4..].trim_start();
                match arg
                    .strip_prefix("FROM:")
                    .or_else(|| arg.strip_prefix("from:"))
                {
                    Some(rest) => {
                        let size = rest
                            .split(' ')
                            .find_map(|p| p.strip_prefix("SIZE="))
                            .and_then(|n| n.parse::<u64>().ok());
                        if c.cfg.size > 0 && size.is_some_and(|n| n > c.cfg.size) {
                            c.send("552 Zu groß\r\n").await?;
                        } else {
                            from = Some(rest.trim().to_owned());
                            rcpts.clear();
                            c.send("250 OK\r\n").await?;
                        }
                    }
                    None => c.send("501 Syntax\r\n").await?,
                }
            }
            "RCPT" => {
                let arg = line[4..].trim_start();
                let addr = arg
                    .strip_prefix("TO:")
                    .or_else(|| arg.strip_prefix("to:"))
                    .map(|a| {
                        a.trim()
                            .trim_start_matches('<')
                            .trim_end_matches('>')
                            .to_owned()
                    });
                match (addr, &from) {
                    (Some(a), Some(_))
                        if c.cfg.reject.iter().any(|r| r.eq_ignore_ascii_case(&a)) =>
                    {
                        c.send("550 5.1.1 Unbekannter Empfänger\r\n").await?;
                    }
                    (Some(a), Some(_)) => {
                        rcpts.push(a);
                        c.send("250 OK\r\n").await?;
                    }
                    (_, None) => c.send("503 Erst MAIL\r\n").await?,
                    (None, _) => c.send("501 Syntax\r\n").await?,
                }
            }
            "DATA" if from.is_none() || rcpts.is_empty() => {
                c.send("503 Erst MAIL und RCPT\r\n").await?;
            }
            "DATA" => {
                c.send("354 Los\r\n").await?;
                let mut data = Vec::new();
                loop {
                    let Some(l) = c.line().await? else {
                        return Ok(());
                    };
                    if l == "." {
                        break;
                    }
                    let l = l.strip_prefix('.').unwrap_or(&l);
                    data.extend_from_slice(l.as_bytes());
                    data.extend_from_slice(b"\r\n");
                }
                shared.lock().unwrap().messages.push(Received {
                    from: from.take().unwrap_or_default(),
                    rcpts: std::mem::take(&mut rcpts),
                    data,
                });
                if c.cfg.drop_after_data {
                    return Ok(());
                }
                c.send("250 2.0.0 Angenommen\r\n").await?;
            }
            "RSET" => {
                from = None;
                rcpts.clear();
                c.send("250 OK\r\n").await?;
            }
            "NOOP" => c.send("250 OK\r\n").await?,
            "QUIT" => {
                c.send("221 Tschüss\r\n").await?;
                return Ok(());
            }
            _ => c.send("502 Unbekannter Befehl\r\n").await?,
        }
    }
    Ok(())
}

async fn auth(c: &mut Conn, mech: &str, initial: Option<Vec<u8>>) -> std::io::Result<()> {
    let offered = c
        .ehlo_lines()
        .iter()
        .any(|l| l.starts_with("AUTH ") && l.split(' ').any(|m| m == mech));
    if !offered {
        return c.send("504 Verfahren nicht angeboten\r\n").await;
    }
    macro_rules! ask {
        ($challenge:expr) => {{
            c.send(&format!("334 {}\r\n", B64.encode($challenge)))
                .await?;
            match c.line().await? {
                Some(l) if l == "*" => return c.send("501 Abgebrochen\r\n").await,
                Some(l) => B64.decode(l.as_bytes()).unwrap_or_default(),
                None => return Ok(()),
            }
        }};
    }
    let user = c.cfg.username.clone();
    let pass = c.cfg.password.clone();
    let ok = match mech {
        "PLAIN" => {
            let msg = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            let parts: Vec<&[u8]> = msg.split(|b| *b == 0).collect();
            parts.len() == 3 && parts[1] == user.as_bytes() && parts[2] == pass.as_bytes()
        }
        "LOGIN" => {
            let u = ask!(b"Username:");
            let p = ask!(b"Password:");
            u == user.as_bytes() && p == pass.as_bytes()
        }
        "CRAM-MD5" => {
            let challenge = b"<4711.0815@franko-mock>";
            let resp = ask!(challenge);
            resp == cram_md5_response(&user, &Secret::new(pass.clone()), challenge)
        }
        m if m.starts_with("SCRAM-") => {
            let hash = if m.starts_with("SCRAM-SHA-256") {
                ScramHash::Sha256
            } else {
                ScramHash::Sha1
            };
            let plus = c
                .ehlo_lines()
                .iter()
                .any(|l| l.starts_with("AUTH ") && l.contains("-PLUS"));
            let mut server = ScramServer::new(hash, &user, &pass, plus, c.stream.channel_binding());
            let first = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            match server.server_first(&String::from_utf8_lossy(&first)) {
                Err(_) => false,
                Ok(sf) => {
                    let cf = ask!(sf.as_bytes());
                    match server.server_final(&String::from_utf8_lossy(&cf)) {
                        Err(_) => false,
                        Ok(v) => {
                            let _ = ask!(v.as_bytes());
                            true
                        }
                    }
                }
            }
        }
        "OAUTHBEARER" | "XOAUTH2" => {
            let bearer = mech == "OAUTHBEARER";
            let msg = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            if oauth_server_check(&msg, bearer, &user, c.cfg.oauth_token.as_deref()) {
                true
            } else {
                let error = if bearer {
                    r#"{"status":"invalid_token","scope":"mail"}"#
                } else {
                    r#"{"status":"401","schemes":"bearer","scope":"https://mail.example/"}"#
                };
                let ack = ask!(error.as_bytes());
                let expected: &[u8] = if bearer { b"\x01" } else { b"" };
                if ack != expected {
                    return c.send("501 Fehler nicht bestätigt\r\n").await;
                }
                false
            }
        }
        "EXTERNAL" => {
            let authzid = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            match c.stream.peer_common_name() {
                Some(cn) => cn == user && (authzid.is_empty() || authzid == cn.as_bytes()),
                None => false,
            }
        }
        _ => false,
    };
    if ok {
        c.send("235 2.7.0 Authentication successful\r\n").await
    } else {
        c.send("535 5.7.8 Authentication credentials invalid\r\n")
            .await
    }
}
