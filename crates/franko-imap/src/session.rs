//! IMAP-Sitzung: Verbindung, Begrüßung, STARTTLS, Capabilities, Anmeldung, Befehle.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::account::{AuthMethod, Security, ServerConfig};
use franko_core::sasl::{
    self, ChannelBinding, Mechanism, ScramClient, ScramError, SelectContext, ServerOffer,
};
use franko_core::secret::Secret;
use franko_net::{NetError, Stage, Stream, Timeouts, Trust};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::command::{Command, LiteralMode};
use crate::error::ImapError;
use crate::framing::Framer;
use crate::response::{Capabilities, Kind, Response, Status, StatusLine};

/// Alles, was eine Verbindung braucht (ohne Passwort).
#[derive(Debug, Clone)]
pub struct ImapConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub auth: AuthMethod,
    pub username: String,
    pub trust: Trust,
    pub timeouts: Timeouts,
    /// Der Nutzer hat „Unverschlüsselt“ ausdrücklich bestätigt (Warnung im Assistenten).
    pub plaintext_confirmed: bool,
}

impl ImapConfig {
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
            },
            timeouts: Timeouts::default(),
            plaintext_confirmed: server.security == Security::None,
        }
    }
}

/// Ergebnis eines Befehls.
#[derive(Debug)]
pub struct Completion {
    pub status: StatusLine,
    /// Ungetaggte Antworten während des Befehls, auch unbekannte.
    pub untagged: Vec<Response>,
}

/// Eine IMAP-Verbindung.
#[derive(Debug)]
pub struct Session {
    stream: Option<Stream>,
    framer: Framer,
    buf: Box<[u8]>,
    tag: u32,
    caps: Capabilities,
    host: String,
    trust: Trust,
    timeouts: Timeouts,
    authenticated: bool,
    bye: Option<String>,
}

impl Session {
    /// Verbindet, liest die Begrüßung, führt bei Bedarf STARTTLS aus und kennt danach die
    /// Capabilities. STARTTLS ist Pflicht, wenn gewählt – kein Rückfall auf Klartext.
    pub async fn connect(cfg: &ImapConfig) -> Result<Self, ImapError> {
        let stream = match cfg.security {
            Security::Tls => {
                Stream::connect_tls(&cfg.host, cfg.port, &cfg.trust, cfg.timeouts).await?
            }
            Security::StartTls | Security::None => {
                Stream::connect_plain(&cfg.host, cfg.port, cfg.timeouts).await?
            }
        };
        let mut s = Session {
            stream: Some(stream),
            framer: Framer::default(),
            buf: vec![0u8; 16 * 1024].into_boxed_slice(),
            tag: 0,
            caps: Capabilities::default(),
            host: cfg.host.clone(),
            trust: cfg.trust.clone(),
            timeouts: cfg.timeouts,
            authenticated: false,
            bye: None,
        };
        let greeting = s.read().await?;
        let status = match (greeting.kind(), greeting.status()) {
            (Kind::Untagged, Some(status)) => status,
            _ => return Err(ImapError::Protocol("keine IMAP-Begrüßung".into())),
        };
        match status.status {
            Status::Ok => {}
            Status::PreAuth => {
                if cfg.security == Security::StartTls {
                    return Err(ImapError::PreauthWithoutTls);
                }
                s.authenticated = true;
            }
            Status::Bye => return Err(ImapError::Bye(status.text)),
            Status::No | Status::Bad => {
                return Err(ImapError::Protocol("Begrüßung mit Fehlerstatus".into()));
            }
        }
        if let Some(caps) = greeting.capabilities() {
            s.caps = caps;
        }
        if cfg.security == Security::StartTls {
            s.starttls().await?;
        }
        if s.caps.is_empty() {
            s.refresh_capabilities().await?;
        }
        tracing::info!(tls = s.tls_version().unwrap_or("keins"), "IMAP verbunden");
        Ok(s)
    }

    async fn starttls(&mut self) -> Result<(), ImapError> {
        if self.caps.is_empty() {
            self.refresh_capabilities().await?;
        }
        if !self.caps.has("STARTTLS") {
            tracing::warn!("Server bietet kein STARTTLS an – Abbruch ohne Anmeldung");
            return Err(ImapError::StartTlsUnavailable);
        }
        let done = self.run(Command::new("STARTTLS")).await?;
        if done.status.status != Status::Ok {
            return Err(ImapError::StartTlsRejected(done.status.text));
        }
        if self.framer.buffered() > 0 {
            // Was vor dem Handshake im Klartext nachkam, könnte eingeschleust sein (CVE-2011-0411).
            return Err(ImapError::Protocol(
                "Daten nach STARTTLS vor dem TLS-Handshake".into(),
            ));
        }
        let stream = self.stream.take().ok_or(ImapError::Closed)?;
        self.stream = Some(
            stream
                .upgrade(&self.host, &self.trust, self.timeouts)
                .await?,
        );
        // Vor TLS gelernte Fähigkeiten gelten nicht mehr (RFC 3501, 6.2.1).
        self.caps = Capabilities::default();
        self.refresh_capabilities().await
    }

    /// Fragt `CAPABILITY` neu ab.
    pub async fn refresh_capabilities(&mut self) -> Result<(), ImapError> {
        self.run_ok(Command::new("CAPABILITY")).await?;
        if self.caps.is_empty() {
            return Err(ImapError::Protocol("keine Capabilities".into()));
        }
        Ok(())
    }

    pub fn capabilities(&self) -> &Capabilities {
        &self.caps
    }

    pub fn is_tls(&self) -> bool {
        self.stream.as_ref().is_some_and(Stream::is_tls)
    }

    pub fn tls_version(&self) -> Option<&'static str> {
        self.stream.as_ref().and_then(Stream::tls_version)
    }

    pub fn is_authenticated(&self) -> bool {
        self.authenticated
    }

    // --------------------------------------------------------------------------------------------
    // Lesen und Schreiben

    fn next_tag(&mut self) -> String {
        self.tag += 1;
        format!("F{:04}", self.tag)
    }

    fn literal_mode(&self) -> LiteralMode {
        if self.caps.has("LITERAL+") {
            LiteralMode::Plus
        } else if self.caps.has("LITERAL-") {
            LiteralMode::Minus
        } else {
            LiteralMode::Sync
        }
    }

    /// Nächste Antwort mit dem Standard-Zeitlimit.
    pub async fn read(&mut self) -> Result<Response, ImapError> {
        self.read_timeout(Some(self.timeouts.response)).await
    }

    /// Nächste Antwort; `None` wartet unbegrenzt (IDLE).
    pub async fn read_timeout(
        &mut self,
        limit: Option<std::time::Duration>,
    ) -> Result<Response, ImapError> {
        loop {
            if let Some(frame) = self.framer.next_frame()? {
                let r = Response::new(frame);
                tracing::trace!(response = %r.label(), "←");
                return Ok(r);
            }
            let stream = self.stream.as_mut().ok_or(ImapError::Closed)?;
            let read = stream.read(&mut self.buf);
            let n = match limit {
                Some(d) => match tokio::time::timeout(d, read).await {
                    Err(_) => return Err(ImapError::Net(NetError::Timeout(Stage::Response))),
                    Ok(r) => r,
                },
                None => read.await,
            }
            .map_err(|e| ImapError::Net(NetError::io(&e)))?;
            if n == 0 {
                self.stream = None;
                return Err(match self.bye.take() {
                    Some(text) => ImapError::Bye(text),
                    None => ImapError::Closed,
                });
            }
            self.framer.push(&self.buf[..n]);
        }
    }

    /// Schreibt Rohdaten (Befehlsstücke, SASL-Antworten).
    pub(crate) async fn write(&mut self, bytes: &[u8]) -> Result<(), ImapError> {
        let limit = self.timeouts.response;
        let stream = self.stream.as_mut().ok_or(ImapError::Closed)?;
        let io = async {
            stream.write_all(bytes).await?;
            stream.flush().await
        };
        match tokio::time::timeout(limit, io).await {
            Err(_) => Err(ImapError::Net(NetError::Timeout(Stage::Response))),
            Ok(Err(e)) => Err(ImapError::Net(NetError::io(&e))),
            Ok(Ok(())) => Ok(()),
        }
    }

    fn note_untagged(&mut self, r: Response, untagged: &mut Vec<Response>) {
        if let Some(caps) = r.capabilities() {
            self.caps = caps;
        }
        if let Some(status) = r.status()
            && status.status == Status::Bye
        {
            self.bye = Some(status.text);
        }
        untagged.push(r);
    }

    fn complete(&mut self, r: &Response, untagged: Vec<Response>) -> Result<Completion, ImapError> {
        let status = r
            .status()
            .ok_or_else(|| ImapError::Protocol("Abschluss ohne Status".into()))?;
        if let Some(caps) = r.capabilities() {
            self.caps = caps;
        }
        tracing::debug!(response = %r.label(), "←");
        Ok(Completion { status, untagged })
    }

    /// Führt einen Befehl aus und sammelt alle Antworten bis zum Abschluss. `NO`/`BAD` sind hier
    /// kein Fehler; siehe [`run_ok`](Self::run_ok).
    pub async fn run(&mut self, cmd: Command) -> Result<Completion, ImapError> {
        let tag = self.next_tag();
        tracing::debug!(%tag, command = cmd.log_line(), "→");
        let segments = cmd.encode(&tag, self.literal_mode());
        drop(cmd);
        let mut untagged = Vec::new();
        for seg in segments {
            let bytes = Zeroizing::new(seg.bytes);
            self.write(&bytes).await?;
            if seg.wait_for_continuation {
                loop {
                    let r = self.read().await?;
                    match r.kind() {
                        Kind::Continuation(_) => break,
                        Kind::Tagged(t) if t == tag => return self.complete(&r, untagged),
                        Kind::Tagged(_) => return Err(foreign_tag()),
                        Kind::Untagged => self.note_untagged(r, &mut untagged),
                    }
                }
            }
        }
        loop {
            let r = self.read().await?;
            match r.kind() {
                Kind::Tagged(t) if t == tag => return self.complete(&r, untagged),
                Kind::Tagged(_) => return Err(foreign_tag()),
                Kind::Continuation(_) => {
                    return Err(ImapError::Protocol("unerwartete Fortsetzung".into()));
                }
                Kind::Untagged => self.note_untagged(r, &mut untagged),
            }
        }
    }

    /// Wie [`run`](Self::run), aber `NO`/`BAD` werden zum Fehler.
    pub async fn run_ok(&mut self, cmd: Command) -> Result<Completion, ImapError> {
        let name = cmd
            .log_line()
            .split(' ')
            .next()
            .unwrap_or_default()
            .to_owned();
        let done = self.run(cmd).await?;
        match done.status.status {
            Status::Ok => Ok(done),
            _ => Err(ImapError::Command {
                command: name,
                text: done.status.text,
            }),
        }
    }

    /// Meldet ab und schließt die Verbindung. Fehler dabei sind ohne Bedeutung.
    pub async fn logout(mut self) {
        let _ = self.run(Command::new("LOGOUT")).await;
        if let Some(mut stream) = self.stream.take() {
            let _ = stream.shutdown().await;
        }
    }

    // --------------------------------------------------------------------------------------------
    // Anmeldung

    /// Meldet an. Liefert das benutzte Verfahren (`None` bei PREAUTH).
    pub async fn login(
        &mut self,
        username: &str,
        password: &Secret,
        choice: AuthMethod,
        plaintext_confirmed: bool,
    ) -> Result<Option<Mechanism>, ImapError> {
        if self.authenticated {
            return Ok(None);
        }
        let offer = ServerOffer {
            sasl: self.caps.auth_mechanisms(),
            login_command: !self.caps.has("LOGINDISABLED"),
        };
        let cb = self.stream.as_ref().and_then(Stream::tls_exporter);
        let ctx = SelectContext {
            tls: self.is_tls(),
            plaintext_confirmed,
            channel_binding: cb.is_some(),
        };
        let mech = sasl::select(&offer, choice, ctx)?;
        tracing::info!(mechanism = %mech, "Anmeldung");
        let binding = binding_for(mech, &offer, cb);
        match self.login_with(mech, username, password, binding).await {
            Err(ImapError::Scram(ScramError::Server(e)))
                if sasl::uses_channel_binding(mech)
                    && choice == AuthMethod::Automatic
                    && is_channel_binding_problem(&e) =>
            {
                let fallback = without_plus(mech);
                tracing::warn!(mechanism = %fallback, "Channel Binding abgelehnt – ohne erneut");
                self.login_with(fallback, username, password, ChannelBinding::Unsupported)
                    .await?;
                Ok(Some(fallback))
            }
            other => other.map(|()| Some(mech)),
        }
    }

    async fn login_with(
        &mut self,
        mech: Mechanism,
        username: &str,
        password: &Secret,
        binding: ChannelBinding,
    ) -> Result<(), ImapError> {
        if mech == Mechanism::ImapLogin {
            let cmd = Command::new("LOGIN")
                .astring(username)
                .astring(password.expose())
                .sensitive();
            self.caps = Capabilities::default();
            let done = self.run(cmd).await?;
            return self.finish_auth(done).await;
        }
        self.authenticate(mech, username, password, binding).await
    }

    async fn authenticate(
        &mut self,
        mech: Mechanism,
        username: &str,
        password: &Secret,
        binding: ChannelBinding,
    ) -> Result<(), ImapError> {
        let mut machine = SaslMachine::new(mech, username, password, binding)?;
        let tag = self.next_tag();
        let mut line = Zeroizing::new(format!("{tag} AUTHENTICATE {}", mech.sasl_name()));
        if self.caps.has("SASL-IR")
            && let Some(initial) = machine.initial()?
        {
            line.push(' ');
            if initial.is_empty() {
                line.push('=');
            } else {
                line.push_str(&B64.encode(&*initial));
            }
        }
        line.push_str("\r\n");
        tracing::debug!(%tag, command = %format!("AUTHENTICATE {mech}"), "→");
        self.caps = Capabilities::default();
        self.write(line.as_bytes()).await?;
        let mut untagged = Vec::new();
        loop {
            let r = self.read().await?;
            match r.kind() {
                Kind::Continuation(text) => {
                    let challenge = if text.is_empty() {
                        Vec::new()
                    } else {
                        B64.decode(text)
                            .map_err(|_| ImapError::Protocol("ungültiges Base64".into()))?
                    };
                    match machine.respond(&challenge) {
                        Ok(resp) => {
                            let mut out = Zeroizing::new(B64.encode(&*resp));
                            out.push_str("\r\n");
                            self.write(out.as_bytes()).await?;
                        }
                        Err(e) => {
                            self.write(b"*\r\n").await?;
                            loop {
                                let r = self.read().await?;
                                if matches!(r.kind(), Kind::Tagged(t) if t == tag) {
                                    break;
                                }
                            }
                            return Err(e);
                        }
                    }
                }
                Kind::Tagged(t) if t == tag => {
                    let done = self.complete(&r, untagged)?;
                    if done.status.status == Status::Ok {
                        machine.finished()?;
                    }
                    return self.finish_auth(done).await;
                }
                Kind::Tagged(_) => return Err(foreign_tag()),
                Kind::Untagged => self.note_untagged(r, &mut untagged),
            }
        }
    }

    async fn finish_auth(&mut self, done: Completion) -> Result<(), ImapError> {
        match done.status.status {
            Status::Ok => {
                self.authenticated = true;
                tracing::info!("Angemeldet");
                if self.caps.is_empty() {
                    self.refresh_capabilities().await?;
                }
                Ok(())
            }
            Status::No => {
                tracing::warn!(
                    code = done
                        .status
                        .code
                        .as_ref()
                        .map(|c| c.name.as_str())
                        .unwrap_or(""),
                    "Anmeldung abgelehnt"
                );
                self.refresh_capabilities().await.ok();
                Err(ImapError::AuthRejected(done.status.text))
            }
            Status::Bye => Err(ImapError::Bye(done.status.text)),
            Status::Bad | Status::PreAuth => Err(ImapError::Protocol(format!(
                "Anmeldung: {}",
                done.status.text
            ))),
        }
    }
}

fn foreign_tag() -> ImapError {
    ImapError::Protocol("Antwort mit fremdem Tag".into())
}

/// gs2-Kopf: `p` bei -PLUS; `y`, wenn wir binden könnten, der Server -PLUS aber nicht anbietet;
/// sonst `n` (RFC 5802, 6).
fn binding_for(mech: Mechanism, offer: &ServerOffer, cb: Option<Vec<u8>>) -> ChannelBinding {
    match cb {
        Some(data) if sasl::uses_channel_binding(mech) => ChannelBinding::TlsExporter(data),
        Some(_) => {
            let plus = format!("{}-PLUS", mech.sasl_name());
            if offer.sasl.iter().any(|m| m.eq_ignore_ascii_case(&plus)) {
                ChannelBinding::Unsupported
            } else {
                ChannelBinding::SupportedNotUsed
            }
        }
        None => ChannelBinding::Unsupported,
    }
}

fn without_plus(mech: Mechanism) -> Mechanism {
    match mech {
        Mechanism::ScramSha256Plus => Mechanism::ScramSha256,
        Mechanism::ScramSha1Plus => Mechanism::ScramSha1,
        other => other,
    }
}

fn is_channel_binding_problem(server_error: &str) -> bool {
    matches!(
        server_error,
        "channel-binding-not-supported"
            | "unsupported-channel-binding-type"
            | "channel-bindings-dont-match"
    )
}

/// Ablauf eines SASL-Verfahrens auf Client-Seite.
enum SaslMachine {
    Plain {
        response: Zeroizing<Vec<u8>>,
        sent: bool,
    },
    Login {
        username: String,
        password: Secret,
        step: u8,
    },
    CramMd5 {
        username: String,
        password: Secret,
        sent: bool,
    },
    Scram {
        client: Box<ScramClient>,
        step: u8,
    },
}

impl SaslMachine {
    fn new(
        mech: Mechanism,
        username: &str,
        password: &Secret,
        binding: ChannelBinding,
    ) -> Result<Self, ImapError> {
        Ok(match mech {
            Mechanism::Plain => SaslMachine::Plain {
                response: Zeroizing::new(sasl::plain_response(username, password)),
                sent: false,
            },
            Mechanism::Login => SaslMachine::Login {
                username: username.to_owned(),
                password: password.clone(),
                step: 0,
            },
            Mechanism::CramMd5 => SaslMachine::CramMd5 {
                username: username.to_owned(),
                password: password.clone(),
                sent: false,
            },
            Mechanism::ImapLogin => {
                return Err(ImapError::Protocol("LOGIN ist kein SASL-Verfahren".into()));
            }
            scram => {
                let hash = sasl::scram_hash(scram)
                    .ok_or_else(|| ImapError::Protocol("unbekanntes Verfahren".into()))?;
                let nonce = {
                    use rand::RngCore as _;
                    let mut raw = [0u8; 18];
                    rand::thread_rng().fill_bytes(&mut raw);
                    B64.encode(raw)
                };
                SaslMachine::Scram {
                    client: Box::new(ScramClient::new(hash, username, password, &nonce, binding)?),
                    step: 0,
                }
            }
        })
    }

    /// Erste Nachricht für SASL-IR, falls das Verfahren eine hat.
    fn initial(&mut self) -> Result<Option<Zeroizing<Vec<u8>>>, ImapError> {
        Ok(match self {
            SaslMachine::Plain { response, sent } => {
                *sent = true;
                Some(response.clone())
            }
            SaslMachine::Scram { client, step } => {
                *step = 1;
                Some(Zeroizing::new(client.client_first().into_bytes()))
            }
            _ => None,
        })
    }

    fn respond(&mut self, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>, ImapError> {
        let unexpected = || ImapError::Protocol("unerwartete Rückfrage bei der Anmeldung".into());
        Ok(Zeroizing::new(match self {
            SaslMachine::Plain { response, sent } => {
                if *sent {
                    return Err(unexpected());
                }
                *sent = true;
                response.to_vec()
            }
            SaslMachine::Login {
                username,
                password,
                step,
            } => {
                *step += 1;
                match step {
                    1 => username.as_bytes().to_vec(),
                    2 => password.expose().as_bytes().to_vec(),
                    _ => return Err(unexpected()),
                }
            }
            SaslMachine::CramMd5 {
                username,
                password,
                sent,
            } => {
                if *sent {
                    return Err(unexpected());
                }
                *sent = true;
                sasl::cram_md5_response(username, password, challenge)
            }
            SaslMachine::Scram { client, step } => {
                let text = std::str::from_utf8(challenge)
                    .map_err(|_| ImapError::Protocol("SCRAM-Nachricht ist kein Text".into()))?;
                match step {
                    0 => {
                        *step = 1;
                        client.client_first().into_bytes()
                    }
                    1 => {
                        *step = 2;
                        client.client_final(text)?.into_bytes()
                    }
                    2 => {
                        client.verify_server_final(text)?;
                        *step = 3;
                        Vec::new()
                    }
                    _ => return Err(unexpected()),
                }
            }
        }))
    }

    /// Nach `OK`: Bei SCRAM muss der Server sich ausgewiesen haben.
    fn finished(&self) -> Result<(), ImapError> {
        match self {
            SaslMachine::Scram { step, .. } if *step != 3 => {
                Err(ImapError::Scram(ScramError::ServerSignature))
            }
            _ => Ok(()),
        }
    }
}
