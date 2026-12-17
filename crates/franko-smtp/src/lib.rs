//! SMTP für Franko: Verbindung (TLS, STARTTLS ohne Downgrade), EHLO, Anmeldung per SASL.
//!
//! Eigener schlanker Client statt `lettre`, weil Franko pro Konto gepinnte Zertifikate, einen
//! Zertifikatsdialog und Channel Binding braucht, die `lettre` nicht bietet (ADR 0010).
//! Versand (M10): `MAIL FROM` (mit `SIZE`), `RCPT TO`, `DATA` mit Dot-Stuffing ([`SmtpSession::send`],
//! [`submit`]); den Postausgang führt die App.
//!
//! Logs enthalten nur Befehlsnamen und Antwortcodes, nie Adressen oder Zugangsdaten.

mod reply;
mod send;
#[cfg(feature = "testing")]
pub mod testing;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::account::{AuthMethod, Security, ServerConfig};
use franko_core::i18n::{Lang, current, tr, trf};
use franko_core::sasl::{
    self, ChannelBinding, Mechanism, SaslError, SaslExchange, ScramError, SelectContext,
    SelectError, ServerOffer,
};
use franko_core::secret::Secret;
use franko_net::{NetError, Stage, Stream, Timeouts, Trust};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

pub use reply::Reply;
use reply::ReplyReader;
pub use send::{dot_stuffed, probe_size, submit};

/// Name im EHLO. Bewusst eine Adress-Literal statt des Rechnernamens, damit der Rechnername nicht
/// in den Kopfzeilen jeder Mail landet.
const EHLO_NAME: &str = "[127.0.0.1]";

/// Alles, was eine Verbindung braucht (ohne Passwort).
#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub auth: AuthMethod,
    pub username: String,
    pub trust: Trust,
    pub timeouts: Timeouts,
    pub plaintext_confirmed: bool,
}

impl SmtpConfig {
    pub fn from_server(server: &ServerConfig) -> Self {
        Self {
            host: server.host.clone(),
            port: server.port,
            security: server.security,
            auth: server.auth,
            username: server.username.clone(),
            trust: Trust {
                pinned: server.trusted_certs.clone(),
                extra_roots: Vec::new(),
                // Das Zertifikat lädt der Aufrufer (Datei und Schlüsselbund, blockierend):
                // `ClientIdentity::load`.
                client: None,
            },
            timeouts: Timeouts::default(),
            plaintext_confirmed: server.security == Security::None,
        }
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum SmtpError {
    #[error(transparent)]
    Net(#[from] NetError),
    #[error("{}", trf(
        "Der Server bietet kein STARTTLS an. Franko sendet die Anmeldung nicht unverschlüsselt – \
         wähle „TLS“ (meist Port {port}).",
        &[("port", &465)]
    ))]
    StartTlsUnavailable,
    #[error("{}", trf("Der Server hat STARTTLS abgelehnt ({detail})", &[("detail", .0)]))]
    StartTlsRejected(String),
    #[error("{}", trf("Der Server nimmt keine Verbindung an ({detail})", &[("detail", .0)]))]
    Refused(String),
    #[error("{}", auth_rejected(.0))]
    AuthRejected(String),
    #[error("{0}")]
    NoMechanism(#[from] SelectError),
    #[error("{}", trf("Anmeldung fehlgeschlagen: {error}", &[("error", .0)]))]
    Scram(#[from] ScramError),
    #[error("{}", trf("Unerwartete Antwort des Servers ({detail})", &[("detail", .0)]))]
    Protocol(String),
    #[error("{}", tr("Der Server hat die Verbindung unerwartet geschlossen"))]
    Closed,
    /// Der Server lehnt einen Schritt des Versands ab (`MAIL FROM`, `RCPT TO`, `DATA`).
    #[error("{}", mail_rejected(*.code, .text))]
    Rejected {
        stage: &'static str,
        code: u16,
        text: String,
    },
    #[error("{}", trf(
        "Die Mail ist zu groß: {size} MB, der Server nimmt höchstens {limit} MB an",
        &[("size", &megabytes(*.size)), ("limit", &megabytes(*.limit))]
    ))]
    TooLarge { size: u64, limit: u64 },
    #[error("{}", tr("Der Server kann keine Adressen mit Umlauten (SMTPUTF8)"))]
    Utf8Unsupported,
    /// Die Mail ist vollständig übertragen, aber die Bestätigung fehlt. Ob sie angekommen ist,
    /// lässt sich nicht sagen; automatisch erneut senden könnte sie doppelt zustellen.
    #[error(
        "{}",
        tr(
            "Der Server hat den Empfang nicht bestätigt – die Mail ist vielleicht schon angekommen"
        )
    )]
    Unconfirmed,
}

impl SmtpError {
    /// Hilft nur ein Eingriff (Adresse, Passwort, Größe), oder lohnt ein neuer Versuch später?
    pub fn is_permanent(&self) -> bool {
        match self {
            SmtpError::Net(_) | SmtpError::Closed | SmtpError::Refused(_) => false,
            SmtpError::Rejected { code, .. } => *code >= 500,
            SmtpError::Protocol(_) => false,
            SmtpError::StartTlsUnavailable
            | SmtpError::StartTlsRejected(_)
            | SmtpError::AuthRejected(_)
            | SmtpError::NoMechanism(_)
            | SmtpError::Scram(_)
            | SmtpError::TooLarge { .. }
            | SmtpError::Utf8Unsupported
            | SmtpError::Unconfirmed => true,
        }
    }
}

fn megabytes(bytes: u64) -> String {
    megabytes_in(current(), bytes)
}

/// Megabyte mit einer Nachkommastelle unter 10 MB, im Format der Sprache.
fn megabytes_in(lang: Lang, bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    let text = if mb < 10.0 {
        format!("{mb:.1}")
    } else {
        format!("{mb:.0}")
    };
    match lang {
        Lang::De => text.replace('.', ","),
        Lang::En => text,
    }
}

/// „Anmeldung abgelehnt“, dazu der Text des Servers, falls er einen schickt.
fn auth_rejected(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        tr("Anmeldung abgelehnt").to_owned()
    } else {
        trf(
            "Anmeldung abgelehnt – der Server meldet: {text}",
            &[("text", &text)],
        )
    }
}

fn mail_rejected(code: u16, text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        trf("Der Server lehnt die Mail ab ({code})", &[("code", &code)])
    } else {
        trf(
            "Der Server lehnt die Mail ab ({code} – der Server meldet: {text})",
            &[("code", &code), ("text", &text)],
        )
    }
}

impl From<SaslError> for SmtpError {
    fn from(e: SaslError) -> Self {
        match e {
            SaslError::Scram(e) => SmtpError::Scram(e),
            other => SmtpError::Protocol(other.to_string()),
        }
    }
}

/// SMTP-Erweiterungen aus der EHLO-Antwort (Großbuchstaben).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extensions {
    lines: Vec<String>,
}

impl Extensions {
    fn parse(reply: &Reply) -> Self {
        Self {
            lines: reply
                .lines
                .iter()
                .skip(1)
                .map(|l| l.trim().to_ascii_uppercase())
                .collect(),
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.lines.iter().any(|l| {
            l.split([' ', '='])
                .next()
                .is_some_and(|w| w.eq_ignore_ascii_case(name))
        })
    }

    /// SASL-Verfahren aus `AUTH …` (bzw. altem `AUTH=…`).
    pub fn auth_mechanisms(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in &self.lines {
            let rest = l.strip_prefix("AUTH ").or_else(|| l.strip_prefix("AUTH="));
            if let Some(rest) = rest {
                for m in rest.split(' ').filter(|m| !m.is_empty()) {
                    if !out.iter().any(|o| o == m) {
                        out.push(m.to_owned());
                    }
                }
            }
        }
        out
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(String::as_str)
    }

    /// Größte angenommene Mail in Bytes (`SIZE n`, RFC 1870); `None` ohne Angabe oder bei 0.
    pub fn size_limit(&self) -> Option<u64> {
        self.lines.iter().find_map(|l| {
            let rest = l.strip_prefix("SIZE")?;
            let n: u64 = rest.trim().parse().ok()?;
            (n > 0).then_some(n)
        })
    }
}

/// Eine SMTP-Verbindung.
#[derive(Debug)]
pub struct SmtpSession {
    stream: Option<Stream>,
    reader: ReplyReader,
    buf: Box<[u8]>,
    host: String,
    port: u16,
    trust: Trust,
    timeouts: Timeouts,
    ext: Extensions,
}

impl SmtpSession {
    /// Verbindet, liest die Begrüßung, sendet EHLO und führt bei Bedarf STARTTLS aus.
    pub async fn connect(cfg: &SmtpConfig) -> Result<Self, SmtpError> {
        let stream = match cfg.security {
            Security::Tls => {
                Stream::connect_tls(&cfg.host, cfg.port, &cfg.trust, cfg.timeouts).await?
            }
            Security::StartTls | Security::None => {
                Stream::connect_plain(&cfg.host, cfg.port, cfg.timeouts).await?
            }
        };
        let mut s = Self {
            stream: Some(stream),
            reader: ReplyReader::default(),
            buf: vec![0u8; 8192].into_boxed_slice(),
            host: cfg.host.clone(),
            port: cfg.port,
            trust: cfg.trust.clone(),
            timeouts: cfg.timeouts,
            ext: Extensions::default(),
        };
        let greeting = s.read_reply().await?;
        if greeting.code != 220 {
            return Err(SmtpError::Refused(greeting.text()));
        }
        s.ehlo().await?;
        if cfg.security == Security::StartTls {
            if !s.ext.has("STARTTLS") {
                tracing::warn!("Server bietet kein STARTTLS an – Abbruch ohne Anmeldung");
                return Err(SmtpError::StartTlsUnavailable);
            }
            let r = s.command("STARTTLS", b"STARTTLS\r\n").await?;
            if r.code != 220 {
                return Err(SmtpError::StartTlsRejected(r.text()));
            }
            if s.reader.buffered() > 0 {
                return Err(SmtpError::Protocol(
                    tr("Daten nach STARTTLS vor dem TLS-Handshake").into(),
                ));
            }
            let stream = s.stream.take().ok_or(SmtpError::Closed)?;
            s.stream = Some(stream.upgrade(&s.host, &s.trust, s.timeouts).await?);
            s.ext = Extensions::default();
            s.ehlo().await?;
        }
        tracing::info!(tls = s.tls_version().unwrap_or("keins"), "SMTP verbunden");
        Ok(s)
    }

    pub fn extensions(&self) -> &Extensions {
        &self.ext
    }

    pub fn is_tls(&self) -> bool {
        self.stream.as_ref().is_some_and(Stream::is_tls)
    }

    pub fn tls_version(&self) -> Option<&'static str> {
        self.stream.as_ref().and_then(Stream::tls_version)
    }

    async fn ehlo(&mut self) -> Result<(), SmtpError> {
        let line = format!("EHLO {EHLO_NAME}\r\n");
        let r = self.command("EHLO", line.as_bytes()).await?;
        if r.code == 250 {
            self.ext = Extensions::parse(&r);
            return Ok(());
        }
        // Sehr alte Server kennen nur HELO – dann ohne Erweiterungen (also auch ohne STARTTLS).
        let line = format!("HELO {EHLO_NAME}\r\n");
        let r = self.command("HELO", line.as_bytes()).await?;
        if r.code != 250 {
            return Err(SmtpError::Protocol(format!("EHLO/HELO: {}", r.code)));
        }
        self.ext = Extensions::default();
        Ok(())
    }

    /// Schreibt einen Befehl und liest die Antwort. `log` ist das, was ins Log darf.
    async fn command(&mut self, log: &str, bytes: &[u8]) -> Result<Reply, SmtpError> {
        tracing::debug!(command = log, "→");
        self.write(bytes).await?;
        self.read_reply().await
    }

    async fn write(&mut self, bytes: &[u8]) -> Result<(), SmtpError> {
        let limit = self.timeouts.response;
        let stream = self.stream.as_mut().ok_or(SmtpError::Closed)?;
        let io = async {
            stream.write_all(bytes).await?;
            stream.flush().await
        };
        match tokio::time::timeout(limit, io).await {
            Err(_) => Err(SmtpError::Net(NetError::Timeout(Stage::Response))),
            Ok(Err(e)) => Err(SmtpError::Net(NetError::io(&e))),
            Ok(Ok(())) => Ok(()),
        }
    }

    async fn read_reply(&mut self) -> Result<Reply, SmtpError> {
        loop {
            if let Some(reply) = self.reader.next_reply().map_err(SmtpError::Protocol)? {
                tracing::debug!(code = reply.code, "←");
                return Ok(reply);
            }
            let stream = self.stream.as_mut().ok_or(SmtpError::Closed)?;
            let n = match tokio::time::timeout(self.timeouts.response, stream.read(&mut self.buf))
                .await
            {
                Err(_) => return Err(SmtpError::Net(NetError::Timeout(Stage::Response))),
                Ok(Err(e)) => return Err(SmtpError::Net(NetError::io(&e))),
                Ok(Ok(n)) => n,
            };
            if n == 0 {
                self.stream = None;
                return Err(SmtpError::Closed);
            }
            self.reader.push(&self.buf[..n]);
        }
    }

    /// Meldet an. `None`, wenn der Server keine Anmeldung anbietet (offenes Relay im Intranet).
    ///
    /// `password` ist bei [`AuthMethod::OAuth2`] das Zugangs-Token und bei
    /// [`AuthMethod::External`] ohne Bedeutung (das Client-Zertifikat steckt in `trust`).
    pub async fn login(
        &mut self,
        username: &str,
        password: &Secret,
        choice: AuthMethod,
        plaintext_confirmed: bool,
    ) -> Result<Option<Mechanism>, SmtpError> {
        let offer = ServerOffer {
            sasl: self.ext.auth_mechanisms(),
            login_command: false,
        };
        if offer.sasl.is_empty() && choice == AuthMethod::Automatic {
            tracing::info!("Server bietet keine Anmeldung an");
            return Ok(None);
        }
        let cb = self.stream.as_ref().and_then(Stream::tls_exporter);
        let ctx = SelectContext {
            tls: self.is_tls(),
            plaintext_confirmed,
            channel_binding: cb.is_some(),
            client_cert: self.is_tls() && self.trust.client.is_some(),
        };
        let mech = sasl::select(&offer, choice, ctx)?;
        tracing::info!(mechanism = %mech, "Anmeldung");
        let binding = sasl::binding_for(mech, &offer, cb);
        match self.authenticate(mech, username, password, binding).await {
            Err(SmtpError::Scram(ScramError::Server(e)))
                if sasl::uses_channel_binding(mech)
                    && choice == AuthMethod::Automatic
                    && sasl::is_channel_binding_problem(&e) =>
            {
                let fallback = sasl::without_plus(mech);
                tracing::warn!(mechanism = %fallback, "Channel Binding abgelehnt – ohne erneut");
                self.authenticate(fallback, username, password, ChannelBinding::Unsupported)
                    .await?;
                Ok(Some(fallback))
            }
            other => other.map(|()| Some(mech)),
        }
    }

    async fn authenticate(
        &mut self,
        mech: Mechanism,
        username: &str,
        password: &Secret,
        binding: ChannelBinding,
    ) -> Result<(), SmtpError> {
        let nonce = {
            use rand::RngCore as _;
            let mut raw = [0u8; 18];
            rand::thread_rng().fill_bytes(&mut raw);
            B64.encode(raw)
        };
        let mut exchange = SaslExchange::new(
            mech,
            username,
            password,
            binding,
            &nonce,
            (&self.host, self.port),
        )?;
        let mut line = Zeroizing::new(format!("AUTH {}", mech.sasl_name()));
        if let Some(initial) = exchange.initial()? {
            line.push(' ');
            if initial.is_empty() {
                line.push('=');
            } else {
                line.push_str(&B64.encode(&*initial));
            }
        }
        line.push_str("\r\n");
        let mut reply = self
            .command(&format!("AUTH {mech}"), line.as_bytes())
            .await?;
        loop {
            match reply.code {
                334 => {
                    let text = reply.text();
                    let challenge = if text.trim().is_empty() {
                        Vec::new()
                    } else {
                        B64.decode(text.trim())
                            .map_err(|_| SmtpError::Protocol(tr("ungültiges Base64").into()))?
                    };
                    match exchange.respond(&challenge) {
                        Ok(resp) => {
                            let mut out = Zeroizing::new(B64.encode(&*resp));
                            out.push_str("\r\n");
                            self.write(out.as_bytes()).await?;
                            reply = self.read_reply().await?;
                        }
                        Err(e) => {
                            self.write(b"*\r\n").await?;
                            let _ = self.read_reply().await;
                            return Err(e.into());
                        }
                    }
                }
                235 => {
                    exchange.finished()?;
                    tracing::info!("Angemeldet");
                    // Nach der Anmeldung können sich die Erweiterungen ändern (RFC 4954, 4).
                    return Ok(());
                }
                534 | 535 | 538 | 454 => {
                    tracing::warn!(code = reply.code, "Anmeldung abgelehnt");
                    let text = match exchange.oauth_error() {
                        Some(e) => {
                            tracing::warn!(status = %e.status, "OAuth2-Token abgelehnt");
                            let text = reply.text();
                            let text = text.trim();
                            if text.is_empty() {
                                format!("OAuth2: {}", e.status)
                            } else {
                                format!("{text} (OAuth2: {})", e.status)
                            }
                        }
                        None => reply.text(),
                    };
                    return Err(SmtpError::AuthRejected(text));
                }
                code => {
                    return Err(SmtpError::Protocol(format!("AUTH: {code}")));
                }
            }
        }
    }

    /// Beendet die Sitzung höflich.
    pub async fn quit(mut self) {
        let _ = self.command("QUIT", b"QUIT\r\n").await;
        if let Some(mut stream) = self.stream.take() {
            let _ = stream.shutdown().await;
        }
    }
}

/// Ergebnis von „Verbindung testen“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionReport {
    pub tls_version: Option<&'static str>,
    /// `None`, wenn der Server keine Anmeldung verlangt.
    pub mechanism: Option<Mechanism>,
    pub features: Vec<&'static str>,
}

const NOTABLE: [&str; 5] = ["SIZE", "8BITMIME", "SMTPUTF8", "PIPELINING", "CHUNKING"];

/// Verbindet, meldet an und beendet die Sitzung wieder.
pub async fn test_connection(
    cfg: &SmtpConfig,
    password: &Secret,
) -> Result<ConnectionReport, SmtpError> {
    let mut s = SmtpSession::connect(cfg).await?;
    let mechanism = s
        .login(&cfg.username, password, cfg.auth, cfg.plaintext_confirmed)
        .await?;
    let report = ConnectionReport {
        tls_version: s.tls_version(),
        mechanism,
        features: NOTABLE.into_iter().filter(|f| s.ext.has(f)).collect(),
    };
    s.quit().await;
    Ok(report)
}

#[cfg(test)]
mod tests;
