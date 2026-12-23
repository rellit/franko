//! IMAP-Sitzung: Verbindung, Begrüßung, STARTTLS, Capabilities, Anmeldung, Befehle.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::account::{AuthMethod, Security, ServerConfig};
use franko_core::i18n::{tr, trf};
use franko_core::sasl::{
    self, ChannelBinding, Mechanism, SaslExchange, ScramError, SelectContext, ServerOffer,
};
use franko_core::secret::Secret;
use franko_net::{NetError, Stage, Stream, Timeouts, Trust};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::command::{Command, LiteralMode};
use crate::deflate::Deflate;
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
                // Das Zertifikat lädt der Aufrufer (Datei und Schlüsselbund, blockierend):
                // `ClientIdentity::load`.
                client: None,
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
    port: u16,
    trust: Trust,
    timeouts: Timeouts,
    authenticated: bool,
    bye: Option<String>,
    /// `UTF8=ACCEPT` ist eingeschaltet (RFC 6855): Ordnernamen gehen und kommen als UTF-8.
    utf8: bool,
    /// Seit `COMPRESS DEFLATE` läuft alles hier durch (RFC 4978).
    deflate: Option<Deflate>,
    /// Zuletzt geöffneter Ordner.
    selected: Option<String>,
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
            port: cfg.port,
            trust: cfg.trust.clone(),
            timeouts: cfg.timeouts,
            authenticated: false,
            bye: None,
            utf8: false,
            deflate: None,
            selected: None,
        };
        let greeting = s.read().await?;
        let status = match (greeting.kind(), greeting.status()) {
            (Kind::Untagged, Some(status)) => status,
            _ => return Err(ImapError::Protocol(tr("keine IMAP-Begrüßung").into())),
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
                return Err(ImapError::Protocol(tr("Begrüßung mit Fehlerstatus").into()));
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
                tr("Daten nach STARTTLS vor dem TLS-Handshake").into(),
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

    /// Gelten Ordnernamen und Suchbegriffe als UTF-8 (`UTF8=ACCEPT`)?
    pub fn is_utf8(&self) -> bool {
        self.utf8
    }

    pub fn is_compressed(&self) -> bool {
        self.deflate.is_some()
    }

    /// Zuletzt geöffneter Ordner (Name wie im Cache).
    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    // --------------------------------------------------------------------------------------------
    // Erweiterungen nach der Anmeldung

    /// Nennt dem Server Programm und Version (RFC 2971), sonst nichts: keine Angaben zu Nutzer,
    /// Rechner oder System. Einige Anbieter lassen ohne `ID` keinen Ordner öffnen.
    pub async fn identify(&mut self) -> Result<(), ImapError> {
        if self.caps.has("ID") {
            let id = format!(
                "(\"name\" \"Franko\" \"version\" \"{}\")",
                env!("CARGO_PKG_VERSION")
            );
            // Lehnt der Server ab, ist nichts verloren.
            self.run(Command::new("ID").raw(&id)).await?;
        }
        Ok(())
    }

    /// Schaltet `QRESYNC` und `UTF8=ACCEPT` ein, soweit angeboten. Liefert, ob QRESYNC gilt.
    pub async fn enable(&mut self) -> Result<bool, ImapError> {
        if !self.caps.has("ENABLE") {
            return Ok(false);
        }
        let mut wanted = Vec::new();
        if self.caps.has("QRESYNC") {
            wanted.push("QRESYNC");
        }
        if self.caps.has("UTF8=ACCEPT") || self.caps.has("UTF8=ONLY") {
            wanted.push("UTF8=ACCEPT");
        }
        if wanted.is_empty() {
            return Ok(false);
        }
        let done = self
            .run(Command::new("ENABLE").raw(&wanted.join(" ")))
            .await?;
        let enabled = |what: &str| {
            done.untagged.iter().any(|r| {
                let line = String::from_utf8_lossy(r.bytes()).to_ascii_uppercase();
                line.strip_prefix("* ENABLED")
                    .is_some_and(|rest| rest.split_whitespace().any(|w| w == what))
            })
        };
        self.utf8 = enabled("UTF8=ACCEPT");
        Ok(enabled("QRESYNC"))
    }

    /// Packt die Verbindung ab jetzt (RFC 4978), wenn der Server das anbietet und annimmt.
    /// Erst nach der Anmeldung: Zugangsdaten laufen nie durch die Kompression.
    pub async fn compress(&mut self) -> Result<(), ImapError> {
        if !self.caps.has("COMPRESS=DEFLATE") || self.deflate.is_some() || !self.authenticated {
            return Ok(());
        }
        let done = self.run(Command::new("COMPRESS").raw("DEFLATE")).await?;
        if done.status.status != Status::Ok {
            return Ok(());
        }
        // Was hinter dem OK schon da ist, ist bereits gepackt.
        let rest = self.framer.take_rest();
        self.deflate
            .get_or_insert_default()
            .unpack(&rest, |plain| self.framer.push(plain))
            .map_err(|e| ImapError::Net(NetError::io(&e)))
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
                let r = Response::with_utf8(frame, self.utf8);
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
            match &mut self.deflate {
                None => self.framer.push(&self.buf[..n]),
                Some(d) => d
                    .unpack(&self.buf[..n], |plain| self.framer.push(plain))
                    .map_err(|e| ImapError::Net(NetError::io(&e)))?,
            }
        }
    }

    /// Schreibt Rohdaten (Befehlsstücke, SASL-Antworten).
    pub(crate) async fn write(&mut self, bytes: &[u8]) -> Result<(), ImapError> {
        let limit = self.timeouts.response;
        let packed = match &mut self.deflate {
            None => None,
            Some(d) => Some(
                d.pack(bytes)
                    .map_err(|e| ImapError::Net(NetError::io(&e)))?,
            ),
        };
        let bytes = packed.as_deref().unwrap_or(bytes);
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

    /// Merkt sich Capabilities und BYE-Texte aus ungetaggten Antworten.
    fn note(&mut self, r: &Response) {
        if let Some(caps) = r.capabilities() {
            self.caps = caps;
        }
        if let Some(status) = r.status()
            && status.status == Status::Bye
        {
            self.bye = Some(status.text);
        }
    }

    fn complete(&mut self, r: &Response) -> Result<StatusLine, ImapError> {
        let status = r
            .status()
            .ok_or_else(|| ImapError::Protocol(tr("Abschluss ohne Status").into()))?;
        if let Some(caps) = r.capabilities() {
            self.caps = caps;
        }
        tracing::debug!(response = %r.label(), "←");
        Ok(status)
    }

    /// Führt einen Befehl aus und sammelt alle Antworten bis zum Abschluss. `NO`/`BAD` sind hier
    /// kein Fehler; siehe [`run_ok`](Self::run_ok).
    pub async fn run(&mut self, cmd: Command) -> Result<Completion, ImapError> {
        let mut untagged = Vec::new();
        let status = self.run_each(cmd, |r| untagged.push(r)).await?;
        Ok(Completion { status, untagged })
    }

    /// Wie [`run`](Self::run), reicht ungetaggte Antworten aber sofort weiter, statt sie zu
    /// sammeln – für große FETCH-Antworten ohne Speicherspitze.
    pub async fn run_each(
        &mut self,
        cmd: Command,
        mut on_untagged: impl FnMut(Response),
    ) -> Result<StatusLine, ImapError> {
        let tag = self.next_tag();
        tracing::debug!(%tag, command = cmd.log_line(), "→");
        if let Some(folder) = cmd.opens() {
            self.selected = Some(folder.to_owned());
        }
        let segments = cmd.encode(&tag, self.literal_mode(), self.utf8);
        for seg in segments {
            let bytes = Zeroizing::new(seg.bytes);
            self.write(&bytes).await?;
            if seg.wait_for_continuation {
                loop {
                    let r = self.read().await?;
                    match r.kind() {
                        Kind::Continuation(_) => break,
                        Kind::Tagged(t) if t == tag => return self.complete(&r),
                        Kind::Tagged(_) => return Err(foreign_tag()),
                        Kind::Untagged => {
                            self.note(&r);
                            on_untagged(r);
                        }
                    }
                }
            }
        }
        loop {
            let r = self.read().await?;
            match r.kind() {
                Kind::Tagged(t) if t == tag => return self.complete(&r),
                Kind::Tagged(_) => return Err(foreign_tag()),
                Kind::Continuation(_) => {
                    return Err(ImapError::Protocol("unerwartete Fortsetzung".into()));
                }
                Kind::Untagged => {
                    self.note(&r);
                    on_untagged(r);
                }
            }
        }
    }

    /// Wie [`run_each`](Self::run_each), aber `NO`/`BAD` werden zum Fehler.
    pub async fn run_each_ok(
        &mut self,
        cmd: Command,
        on_untagged: impl FnMut(Response),
    ) -> Result<StatusLine, ImapError> {
        let name = command_name(&cmd);
        let status = self.run_each(cmd, on_untagged).await?;
        match status.status {
            Status::Ok => Ok(status),
            _ => Err(ImapError::Command {
                command: name,
                text: status.text,
            }),
        }
    }

    // --------------------------------------------------------------------------------------------
    // IDLE (RFC 2177)

    /// Startet IDLE und liefert das Tag. Antworten vor der Fortsetzung gehen an `on_untagged`.
    pub async fn idle_begin(
        &mut self,
        mut on_untagged: impl FnMut(Response),
    ) -> Result<String, ImapError> {
        let tag = self.next_tag();
        tracing::debug!(%tag, command = "IDLE", "→");
        self.write(format!("{tag} IDLE\r\n").as_bytes()).await?;
        loop {
            let r = self.read().await?;
            match r.kind() {
                Kind::Continuation(_) => return Ok(tag),
                Kind::Tagged(t) if t == tag => {
                    let status = self.complete(&r)?;
                    return Err(ImapError::Command {
                        command: "IDLE".into(),
                        text: status.text,
                    });
                }
                Kind::Tagged(_) => return Err(foreign_tag()),
                Kind::Untagged => {
                    self.note(&r);
                    on_untagged(r);
                }
            }
        }
    }

    /// Wartet im IDLE auf die nächste Antwort, höchstens `limit` lang (`None`: nichts kam).
    pub async fn idle_wait(
        &mut self,
        limit: std::time::Duration,
    ) -> Result<Option<Response>, ImapError> {
        match self.read_timeout(Some(limit)).await {
            Ok(r) => {
                self.note(&r);
                Ok(Some(r))
            }
            Err(ImapError::Net(NetError::Timeout(Stage::Response))) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Beendet IDLE (`DONE`) und wartet auf den Abschluss.
    pub async fn idle_end(
        &mut self,
        tag: &str,
        mut on_untagged: impl FnMut(Response),
    ) -> Result<(), ImapError> {
        self.write(b"DONE\r\n").await?;
        loop {
            let r = self.read().await?;
            match r.kind() {
                Kind::Tagged(t) if t == tag => {
                    self.complete(&r)?;
                    return Ok(());
                }
                Kind::Tagged(_) => return Err(foreign_tag()),
                Kind::Continuation(_) => {}
                Kind::Untagged => {
                    self.note(&r);
                    on_untagged(r);
                }
            }
        }
    }

    /// Wie [`run`](Self::run), aber `NO`/`BAD` werden zum Fehler.
    pub async fn run_ok(&mut self, cmd: Command) -> Result<Completion, ImapError> {
        let name = command_name(&cmd);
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
    ///
    /// `password` ist bei [`AuthMethod::OAuth2`] das Zugangs-Token und bei
    /// [`AuthMethod::External`] ohne Bedeutung (das Client-Zertifikat steckt in `trust`).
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
            client_cert: self.is_tls() && self.trust.client.is_some(),
        };
        let mech = sasl::select(&offer, choice, ctx)?;
        tracing::info!(mechanism = %mech, "Anmeldung");
        let binding = sasl::binding_for(mech, &offer, cb);
        match self.login_with(mech, username, password, binding).await {
            Err(ImapError::Scram(ScramError::Server(e)))
                if sasl::uses_channel_binding(mech)
                    && choice == AuthMethod::Automatic
                    && sasl::is_channel_binding_problem(&e) =>
            {
                let fallback = sasl::without_plus(mech);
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
            return self.finish_auth(done.status).await;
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
        let nonce = {
            use rand::RngCore as _;
            let mut raw = [0u8; 18];
            rand::thread_rng().fill_bytes(&mut raw);
            B64.encode(raw)
        };
        let mut machine = SaslExchange::new(
            mech,
            username,
            password,
            binding,
            &nonce,
            (&self.host, self.port),
        )?;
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
        loop {
            let r = self.read().await?;
            match r.kind() {
                Kind::Continuation(text) => {
                    let challenge = if text.is_empty() {
                        Vec::new()
                    } else {
                        B64.decode(text)
                            .map_err(|_| ImapError::Protocol(tr("ungültiges Base64").into()))?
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
                            return Err(e.into());
                        }
                    }
                }
                Kind::Tagged(t) if t == tag => {
                    let mut done = self.complete(&r)?;
                    if done.status == Status::Ok {
                        machine.finished()?;
                    }
                    if let Some(e) = machine.oauth_error() {
                        // Grund des Servers (z. B. `invalid_token`) für Anzeige und Erneuerung.
                        tracing::warn!(status = %e.status, "OAuth2-Token abgelehnt");
                        done.text = oauth_rejected(&done.text, &e.status);
                    }
                    return self.finish_auth(done).await;
                }
                Kind::Tagged(_) => return Err(foreign_tag()),
                Kind::Untagged => self.note(&r),
            }
        }
    }

    async fn finish_auth(&mut self, done: StatusLine) -> Result<(), ImapError> {
        match done.status {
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
                    code = done.code.as_ref().map(|c| c.name.as_str()).unwrap_or(""),
                    "Anmeldung abgelehnt"
                );
                self.refresh_capabilities().await.ok();
                Err(ImapError::AuthRejected(done.text))
            }
            Status::Bye => Err(ImapError::Bye(done.text)),
            Status::Bad | Status::PreAuth => Err(ImapError::Protocol(trf(
                "Anmeldung: {text}",
                &[("text", &done.text)],
            ))),
        }
    }
}

/// Servertext mit dem OAuth2-Status, z. B. „Authentication failed. (invalid_token)“.
pub(crate) fn oauth_rejected(text: &str, status: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        format!("OAuth2: {status}")
    } else {
        format!("{text} (OAuth2: {status})")
    }
}

fn foreign_tag() -> ImapError {
    ImapError::Protocol(tr("Antwort mit fremdem Tag").into())
}

fn command_name(cmd: &Command) -> String {
    cmd.log_line()
        .split(' ')
        .next()
        .unwrap_or_default()
        .to_owned()
}
