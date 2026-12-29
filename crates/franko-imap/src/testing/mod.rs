//! Mock-IMAP-Server für Tests (Feature `testing`). Nie im ausgelieferten Programm.
//!
//! Spricht genug IMAP für Verbindung und Anmeldung: Begrüßung, CAPABILITY, STARTTLS, LOGIN,
//! AUTHENTICATE (PLAIN, LOGIN, CRAM-MD5, SCRAM-SHA-1/-256 mit und ohne -PLUS, OAUTHBEARER und
//! XOAUTH2 mit einem festen Token samt Fehler-JSON, EXTERNAL mit dem Client-Zertifikat der
//! Test-CA), NOOP, LOGOUT.
//! Auf Wunsch streut er unbekannte Antworten (mit Literal) ein und schleust nach STARTTLS Daten
//! ein, um die Abwehr zu prüfen.
//!
//! Für den Abgleich führt er ein Postfach ([`Mailstore`]) und kennt ENABLE, LIST/LSUB (auch mit
//! RETURN), SELECT/EXAMINE mit CONDSTORE/QRESYNC, STATUS, UID FETCH/SEARCH/STORE, APPEND, IDLE
//! und NOTIFY – jeweils so weit, wie Franko sie nutzt. Die Erweiterungen lassen sich einzeln
//! abschalten; der Server zählt Verbindungen und kann „unerreichbar“ werden.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod commands;
mod mailstore;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub use mailstore::{Mailstore, MockFolder, MockMessage, sample_mail};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::sasl::{ScramHash, ScramServer, cram_md5_response, oauth_server_check};
use franko_core::secret::Secret;
pub use franko_net::testing::ClientAuth;
use franko_net::testing::TestStream as MockStream;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

use crate::deflate::Deflate;
use crate::framing::Framer;
use mailstore::mailbox as mbox;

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
    /// ESEARCH (RFC 4731).
    pub esearch: bool,
    /// Ohne TLS `LOGINDISABLED` melden und keine Verfahren anbieten.
    pub login_disabled_without_tls: bool,
    pub capability_in_greeting: bool,
    pub username: String,
    pub password: String,
    /// Angenommenes OAuth2-Token (OAUTHBEARER, XOAUTH2); änderbar mit
    /// [`MockServer::set_oauth_token`].
    pub oauth_token: Option<String>,
    /// Client-Zertifikat der Test-CA verlangen (EXTERNAL meldet den `commonName` als Benutzer an).
    pub client_auth: ClientAuth,
    /// Unbekannte Antworten (`* XUNKNOWN …` mit Literal) vor jedem Abschluss.
    pub noise: bool,
    /// Nach `STARTTLS OK` im Klartext eine gefälschte Antwort hinterherschicken.
    pub inject_after_starttls: bool,
    /// SCRAM-PLUS: Bindungsdaten absichtlich falsch melden.
    pub reject_channel_binding: bool,
    /// Erweiterungen nach der Anmeldung.
    pub condstore: bool,
    pub qresync: bool,
    pub idle: bool,
    pub notify: bool,
    pub special_use: bool,
    pub list_extended: bool,
    /// METADATA (RFC 5464) mit `/private/specialuse` (RFC 6154).
    pub metadata: bool,
    /// MOVE (RFC 6851); ohne verschiebt der Client per COPY + EXPUNGE.
    pub move_: bool,
    /// LIST-STATUS (RFC 5819).
    pub list_status: bool,
    /// COMPRESS=DEFLATE (RFC 4978).
    pub compress: bool,
    /// UTF8=ACCEPT (RFC 6855).
    pub utf8: bool,
    /// ID (RFC 2971).
    pub id: bool,
    /// Gmail-Erweiterungen (`X-GM-EXT-1`).
    pub gmail: bool,
}

impl Default for MockConfig {
    fn default() -> Self {
        Self {
            tls: MockTls::Implicit,
            cert: "server-a",
            mechanisms: vec!["SCRAM-SHA-256", "PLAIN", "LOGIN"],
            sasl_ir: true,
            literal_plus: true,
            esearch: false,
            login_disabled_without_tls: true,
            capability_in_greeting: true,
            username: "tim@example.org".into(),
            password: "franko-test".into(),
            oauth_token: None,
            client_auth: ClientAuth::None,
            noise: true,
            inject_after_starttls: false,
            reject_channel_binding: false,
            condstore: true,
            qresync: true,
            idle: true,
            notify: false,
            special_use: true,
            list_extended: true,
            metadata: false,
            move_: true,
            list_status: false,
            compress: false,
            utf8: false,
            id: false,
            gmail: false,
        }
    }
}

impl MockConfig {
    /// Ein Server wie ein älteres Courier/UW-IMAP: ohne CONDSTORE, QRESYNC, NOTIFY, LIST-EXTENDED
    /// und SPECIAL-USE, aber mit IDLE.
    pub fn basic() -> Self {
        Self {
            condstore: false,
            qresync: false,
            notify: false,
            special_use: false,
            list_extended: false,
            ..Self::default()
        }
    }
}

/// Eine Änderung am Postfach, die andere Verbindungen (im IDLE) erfahren.
#[derive(Debug, Clone)]
pub(crate) struct MockEvent {
    /// Verbindung, die die Änderung ausgelöst hat (`usize::MAX`: Test).
    origin: usize,
    folder: String,
    kind: EventKind,
}

#[derive(Debug, Clone)]
pub(crate) enum EventKind {
    New,
    Flags(u32),
    Expunge { uid: u32, seq: usize },
    Reset,
}

/// Zahlen zu den Verbindungen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConnectionStats {
    pub active: usize,
    pub max_active: usize,
    pub total: usize,
}

#[derive(Debug)]
pub(crate) struct Shared {
    mailstore: Mutex<Mailstore>,
    events: broadcast::Sender<MockEvent>,
    log: Mutex<Vec<String>>,
    active: AtomicUsize,
    max_active: AtomicUsize,
    total: AtomicUsize,
    next_id: AtomicUsize,
    reachable: AtomicBool,
    tasks: Mutex<Vec<tokio::task::AbortHandle>>,
    oauth_token: Mutex<Option<String>>,
}

impl Shared {
    fn store(&self) -> std::sync::MutexGuard<'_, Mailstore> {
        self.mailstore
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn emit(&self, origin: usize, folder: &str, kind: EventKind) {
        let _ = self.events.send(MockEvent {
            origin,
            folder: folder.to_string(),
            kind,
        });
    }
}

/// Zählt eine Verbindung, solange sie lebt.
struct ConnGuard(Arc<Shared>);

impl ConnGuard {
    fn new(shared: Arc<Shared>) -> Self {
        let now = shared.active.fetch_add(1, Ordering::SeqCst) + 1;
        shared.max_active.fetch_max(now, Ordering::SeqCst);
        shared.total.fetch_add(1, Ordering::SeqCst);
        Self(shared)
    }
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Laufender Mock-Server auf `127.0.0.1:port`.
#[derive(Debug, Clone)]
pub struct MockServer {
    pub port: u16,
    shared: Arc<Shared>,
}

/// So meldet der Test selbst Änderungen (wie ein anderes Programm am Server).
const TEST_ORIGIN: usize = usize::MAX;

impl MockServer {
    pub async fn start(cfg: MockConfig) -> Self {
        Self::start_with(cfg, Mailstore::default()).await
    }

    pub async fn start_with(cfg: MockConfig, mailstore: Mailstore) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared = Arc::new(Shared {
            mailstore: Mutex::new(mailstore),
            events: broadcast::channel(4096).0,
            log: Mutex::new(Vec::new()),
            active: AtomicUsize::new(0),
            max_active: AtomicUsize::new(0),
            total: AtomicUsize::new(0),
            next_id: AtomicUsize::new(0),
            reachable: AtomicBool::new(true),
            tasks: Mutex::new(Vec::new()),
            oauth_token: Mutex::new(cfg.oauth_token.clone()),
        });
        let server = Self {
            port,
            shared: shared.clone(),
        };
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                if !shared.reachable.load(Ordering::SeqCst) {
                    drop(tcp);
                    continue;
                }
                let cfg = cfg.clone();
                let shared2 = shared.clone();
                let task = tokio::spawn(async move {
                    let _guard = ConnGuard::new(shared2.clone());
                    let _ = serve(tcp, cfg, shared2).await;
                });
                let mut tasks = shared.tasks.lock().unwrap();
                tasks.retain(|t| !t.is_finished());
                tasks.push(task.abort_handle());
            }
        });
        server
    }

    /// Empfangene Befehle (Name, bei AUTHENTICATE mit Verfahren), z. B. `AUTHENTICATE PLAIN`.
    pub fn commands(&self) -> Vec<String> {
        self.shared.log.lock().unwrap().clone()
    }

    pub fn clear_commands(&self) {
        self.shared.log.lock().unwrap().clear();
    }

    pub fn connections(&self) -> ConnectionStats {
        ConnectionStats {
            active: self.shared.active.load(Ordering::SeqCst),
            max_active: self.shared.max_active.load(Ordering::SeqCst),
            total: self.shared.total.load(Ordering::SeqCst),
        }
    }

    /// Ab jetzt gilt nur noch dieses OAuth2-Token (wie nach dem Ablauf des alten).
    pub fn set_oauth_token(&self, token: Option<&str>) {
        *self.shared.oauth_token.lock().unwrap() = token.map(str::to_owned);
    }

    /// `false`: alle Verbindungen brechen ab, neue werden sofort geschlossen.
    pub fn set_reachable(&self, reachable: bool) {
        self.shared.reachable.store(reachable, Ordering::SeqCst);
        if !reachable {
            for t in self.shared.tasks.lock().unwrap().drain(..) {
                t.abort();
            }
        }
    }

    /// Liest das Postfach.
    pub fn with_mailstore<T>(&self, f: impl FnOnce(&Mailstore) -> T) -> T {
        f(&self.shared.store())
    }

    pub fn create_folder(&self, name: &str, special_use: Option<&str>, subscribed: bool) {
        self.shared
            .store()
            .folders
            .push(MockFolder::new(name, special_use, subscribed));
    }

    /// Legt eine Mail ab, als käme sie von außen; liefert die UID.
    pub fn append(&self, folder: &str, raw: &[u8], flags: &[&str], internal_date: i64) -> u32 {
        let flags: Vec<String> = flags.iter().map(|f| (*f).to_string()).collect();
        let uid = self
            .shared
            .store()
            .folder_mut(folder)
            .expect("Ordner")
            .append(raw, &flags, internal_date);
        self.shared.emit(TEST_ORIGIN, folder, EventKind::New);
        uid
    }

    /// Legt viele Mails auf einmal ab (ohne Push-Meldung).
    pub fn append_bulk(
        &self,
        folder: &str,
        count: u32,
        mut make: impl FnMut(u32) -> (Vec<u8>, i64),
    ) {
        let mut store = self.shared.store();
        let f = store.folder_mut(folder).expect("Ordner");
        f.messages.reserve(count as usize);
        for i in 0..count {
            let (raw, date) = make(i);
            f.append(&raw, &[], date);
        }
    }

    /// Setzt die Flags einer Mail (wie ein anderes Programm).
    pub fn set_flags(&self, folder: &str, uid: u32, flags: &[&str]) {
        {
            let mut store = self.shared.store();
            let f = store.folder_mut(folder).expect("Ordner");
            let modseq = f.next_modseq();
            let seq = f.seq_of(uid).expect("UID");
            let m = &mut f.messages[seq - 1];
            m.flags = flags.iter().map(|f| (*f).to_string()).collect();
            m.modseq = modseq;
        }
        self.shared.emit(TEST_ORIGIN, folder, EventKind::Flags(uid));
    }

    pub fn expunge(&self, folder: &str, uid: u32) {
        let seq = self
            .shared
            .store()
            .folder_mut(folder)
            .expect("Ordner")
            .expunge(uid)
            .expect("UID");
        self.shared
            .emit(TEST_ORIGIN, folder, EventKind::Expunge { uid, seq });
    }

    /// Neue UIDVALIDITY: alle Mails bekommen neue UIDs (wie nach einer Server-Migration).
    pub fn bump_uidvalidity(&self, folder: &str) {
        {
            let mut store = self.shared.store();
            let f = store.folder_mut(folder).expect("Ordner");
            f.uidvalidity += 1;
            f.expunged.clear();
            let old = std::mem::take(&mut f.messages);
            f.uidnext = 1;
            for m in old {
                let flags = m.flags.clone();
                f.append(&m.raw, &flags, m.internal_date);
            }
        }
        self.shared.emit(TEST_ORIGIN, folder, EventKind::Reset);
    }

    pub fn uids(&self, folder: &str) -> Vec<u32> {
        self.with_mailstore(|s| {
            s.folder(folder)
                .map(|f| f.messages.iter().map(|m| m.uid).collect())
                .unwrap_or_default()
        })
    }

    pub fn flags(&self, folder: &str, uid: u32) -> Option<Vec<String>> {
        self.with_mailstore(|s| {
            let f = s.folder(folder)?;
            Some(f.messages[f.seq_of(uid)? - 1].flags.clone())
        })
    }

    /// Special-Use-Attribut eines Ordners am Server.
    /// Betreffzeilen eines Ordners (aus den Roh-Mails), nach UID.
    pub fn subjects(&self, folder: &str) -> Vec<String> {
        self.with_mailstore(|m| {
            m.folder(folder)
                .map(|f| {
                    f.messages
                        .iter()
                        .map(|msg| {
                            let text = String::from_utf8_lossy(&msg.raw);
                            text.lines()
                                .find_map(|l| l.strip_prefix("Subject: "))
                                .unwrap_or_default()
                                .trim()
                                .to_owned()
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// Gibt es den Ordner (noch) und ist er abonniert?
    pub fn folder_state(&self, folder: &str) -> Option<bool> {
        self.with_mailstore(|m| m.folder(folder).map(|f| f.subscribed))
    }

    pub fn special_use(&self, folder: &str) -> Option<String> {
        self.with_mailstore(|s| s.folder(folder)?.special_use.clone())
    }
}

struct Conn {
    id: usize,
    stream: MockStream,
    framer: Framer,
    cfg: MockConfig,
    shared: Arc<Shared>,
    authed: bool,
    /// Gewählter Ordner und ob nur lesend (EXAMINE).
    selected: Option<String>,
    read_only: bool,
    qresync: bool,
    notify: bool,
    /// Der Client hat `UTF8=ACCEPT` eingeschaltet.
    utf8: bool,
    deflate: Option<Deflate>,
}

impl Conn {
    /// Ordnername für den Client; das Postfach führt ihn in modifiziertem UTF-7.
    fn mbox(&self, name: &str) -> String {
        if self.utf8 {
            mbox(&franko_core::mailbox::decode_mutf7(name))
        } else {
            mbox(name)
        }
    }

    async fn send_bytes(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        match &mut self.deflate {
            Some(d) => {
                let packed = d.pack(bytes)?;
                self.stream.write_all(&packed).await?;
            }
            None => self.stream.write_all(bytes).await?,
        }
        self.stream.flush().await
    }

    fn is_tls(&self) -> bool {
        self.stream.is_tls()
    }

    fn channel_binding(&self) -> Option<Vec<u8>> {
        let mut out = self.stream.channel_binding()?;
        if self.cfg.reject_channel_binding {
            out[0] ^= 0xff;
        }
        Some(out)
    }

    fn capabilities(&self) -> String {
        let mut caps = vec!["IMAP4rev1".to_string()];
        if self.authed {
            let c = &self.cfg;
            for (on, name) in [
                (c.idle, "IDLE"),
                (c.condstore, "CONDSTORE"),
                (c.qresync, "QRESYNC"),
                (true, "ENABLE"),
                (true, "UIDPLUS"),
                (c.move_, "MOVE"),
                (c.special_use, "SPECIAL-USE"),
                (c.list_extended, "LIST-EXTENDED"),
                (c.notify, "NOTIFY"),
                (c.metadata, "METADATA"),
                (c.esearch, "ESEARCH"),
                (c.list_status, "LIST-STATUS"),
                (c.compress, "COMPRESS=DEFLATE"),
                (c.utf8, "UTF8=ACCEPT"),
                (c.id, "ID"),
                (c.gmail, "X-GM-EXT-1"),
                (true, "NAMESPACE"),
            ] {
                if on {
                    caps.push(name.into());
                }
            }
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
        self.send_bytes(text.as_bytes()).await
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
            match &mut self.deflate {
                Some(d) => d.unpack(&buf[..n], |plain| self.framer.push(plain))?,
                None => self.framer.push(&buf[..n]),
            }
        }
    }

    async fn read_line(&mut self) -> std::io::Result<Option<String>> {
        Ok(self
            .read_frame()
            .await?
            .map(|f| String::from_utf8_lossy(&f).trim_end().to_string()))
    }
}

async fn serve(tcp: TcpStream, cfg: MockConfig, shared: Arc<Shared>) -> std::io::Result<()> {
    let mut events = shared.events.subscribe();
    let acceptor = franko_net::testing::acceptor_with(cfg.cert, cfg.client_auth, None);
    let stream = match cfg.tls {
        MockTls::Implicit => MockStream::Tls(Box::new(acceptor.accept(tcp).await?)),
        _ => MockStream::Plain(tcp),
    };
    let mut c = Conn {
        id: shared.next_id.fetch_add(1, Ordering::SeqCst),
        stream,
        framer: Framer::default(),
        cfg,
        shared: shared.clone(),
        authed: false,
        selected: None,
        read_only: false,
        qresync: false,
        notify: false,
        utf8: false,
        deflate: None,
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
            // Mit Angaben: Tests prüfen, dass nichts Persönliches darin steht.
            "ID" => {
                let words: Vec<_> = args.iter().map(|a| String::from_utf8_lossy(a)).collect();
                format!("ID {}", words.join(" "))
            }
            _ => name.clone(),
        };
        shared.log.lock().unwrap().push(entry);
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
                let plain = std::mem::replace(&mut c.stream, MockStream::Gone);
                c.framer.clear();
                c.stream = plain.upgrade(&acceptor).await?;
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
            "IDLE" if c.authed && c.cfg.idle => {
                if !commands::idle(&mut c, &tag, &mut events).await? {
                    return Ok(());
                }
            }
            "COMPRESS" if c.authed && c.cfg.compress && c.deflate.is_none() => {
                c.finish(&tag, "OK DEFLATE aktiv").await?;
                c.deflate = Some(Deflate::default());
            }
            "ID" if c.authed && c.cfg.id => {
                c.send("* ID (\"name\" \"Franko-Mock\")\r\n").await?;
                c.finish(&tag, "OK ID erledigt").await?;
            }
            _ if c.authed => commands::mailbox(&mut c, &tag, &name, &args).await?,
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
        "OAUTHBEARER" | "XOAUTH2" => {
            let bearer = mech == "OAUTHBEARER";
            let msg = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            let expected = c.shared.oauth_token.lock().unwrap().clone();
            if oauth_server_check(&msg, bearer, &c.cfg.username, expected.as_deref()) {
                true
            } else {
                // RFC 7628, 3.2.2: Fehler als JSON, der Client bestätigt mit ^A (XOAUTH2: leer).
                let error = if bearer {
                    r#"{"status":"invalid_token","scope":"mail","openid-configuration":"http://127.0.0.1/.well-known/openid-configuration"}"#
                } else {
                    r#"{"status":"401","schemes":"bearer","scope":"https://mail.example/"}"#
                };
                let ack = ask!(error.as_bytes());
                let expected_ack: &[u8] = if bearer { b"\x01" } else { b"" };
                if ack != expected_ack {
                    return c.finish(tag, "BAD Fehler nicht bestätigt").await;
                }
                false
            }
        }
        "EXTERNAL" => {
            let authzid = match initial {
                Some(m) => m,
                None => ask!(b""),
            };
            // Benutzer ist der commonName des Zertifikats; eine andere Identität gibt es nicht.
            match c.stream.peer_common_name() {
                Some(cn) => {
                    cn == c.cfg.username && (authzid.is_empty() || authzid == cn.as_bytes())
                }
                None => false,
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
