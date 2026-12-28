//! Assistent „Konto hinzufügen“ bzw. „Server ändern“: Zustand und Ablauf (die Ansicht liegt in
//! `ui::account_window`).
//!
//! Ablauf (M13): Name, Adresse, Passwort → **Weiter** sucht die Servereinstellungen
//! (`franko_discovery`), der Vorschlag landet editierbar im Formular; **Manuell einrichten**
//! springt direkt dorthin. Anmeldung per Passwort, OAuth2 (im Browser) oder Client-Zertifikat.
//!
//! Suche, Verbindungstest, Anmeldung im Browser und das Speichern im Schlüsselbund laufen als
//! Tasks im Hintergrund; der UI-Thread berührt weder Netz noch Schlüsselbund.

use std::path::PathBuf;
use std::sync::Arc;

use franko_core::account::{
    Account, AccountId, AuthMethod, CertFingerprint, ClientCert, Identity, OAuth2Settings,
    Protocol, Security, ServerConfig,
};
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use franko_discovery::Proposal;
use franko_discovery::oauth::Tokens;
use franko_net::{CertInfo, NetError};
use franko_secrets::{SecretKey, SecretStore};
use zeroize::Zeroize;

/// Eingabefelder mit Text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Address,
    Password,
    SmtpPassword,
    Host(Protocol),
    Port(Protocol),
    Username(Protocol),
    /// Client-Zertifikat: Datei (PKCS#12 oder PEM).
    CertPath(Protocol),
    /// Client-Zertifikat: eigene Schlüsseldatei (nur PEM).
    KeyPath(Protocol),
    /// Passphrase der Zertifikats- bzw. Schlüsseldatei.
    CertPassphrase(Protocol),
    OAuthAuthUrl,
    OAuthTokenUrl,
    OAuthClientId,
    OAuthScopes,
    OAuthClientSecret,
}

/// Abschnitt des Assistenten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    /// Name, Adresse, Passwort.
    #[default]
    Start,
    /// Die Suche nach den Servereinstellungen läuft.
    Searching,
    /// Das ganze Formular mit beiden Servern.
    Servers,
}

/// Stand der Anmeldung im Browser.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SignIn {
    #[default]
    Idle,
    Waiting,
    Done,
    Failed(String),
}

/// Stand des Verbindungstests eines Servers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TestStatus {
    #[default]
    Idle,
    Running,
    Ok(String),
    Failed(String),
}

/// Ergebnis eines Verbindungstests.
#[derive(Debug, Clone)]
pub enum TestOutcome {
    Ok(String),
    Failed(String),
    Untrusted(Box<CertInfo>),
}

#[derive(Debug, Clone)]
pub enum WizardMessage {
    /// **Weiter**: Servereinstellungen suchen.
    Next,
    /// **Manuell einrichten**.
    Manual,
    /// Ergebnis der Suche.
    Discovered(Option<Box<Proposal>>),
    /// Client-Zertifikat verwenden (an/aus).
    UseCert(Protocol, bool),
    /// Gemerktes Serverzertifikat vergessen („Server ändern“).
    Untrust(Protocol, usize),
    /// Datei wählen (`true`: Schlüsseldatei).
    ChooseFile(Protocol, bool),
    FileChosen(Protocol, bool, Option<PathBuf>),
    /// **Im Browser anmelden**.
    SignIn,
    SignedIn(Result<Box<Tokens>, String>),
    Edit(Field, String),
    Security(Protocol, Security),
    Auth(Protocol, AuthMethod),
    SmtpSamePassword(bool),
    PlaintextAck(bool),
    Test,
    TestDone(Protocol, TestOutcome),
    TrustCertificate,
    RejectCertificate,
    Finish,
    /// Gespeichert: das Konto (bei geschützter Kopie des Zertifikats mit neuem Pfad).
    Saved(Result<Box<Account>, String>),
    Cancel,
}

/// Angaben zu einem Server, wie im Formular eingegeben.
#[derive(Debug, Clone)]
pub struct ServerDraft {
    pub host: String,
    pub port: String,
    pub security: Security,
    pub auth: AuthMethod,
    pub username: String,
    pub trusted: Vec<CertFingerprint>,
    pub status: TestStatus,
    /// Client-Zertifikat verwenden.
    pub use_cert: bool,
    pub cert_path: String,
    pub key_path: String,
    pub cert_passphrase: String,
    username_follows_address: bool,
}

impl ServerDraft {
    fn new(protocol: Protocol) -> Self {
        Self {
            host: String::new(),
            port: Security::Tls.default_port(protocol).to_string(),
            security: Security::Tls,
            auth: AuthMethod::Automatic,
            username: String::new(),
            trusted: Vec::new(),
            status: TestStatus::Idle,
            use_cert: false,
            cert_path: String::new(),
            key_path: String::new(),
            cert_passphrase: String::new(),
            username_follows_address: true,
        }
    }

    fn from_config(config: &ServerConfig) -> Self {
        let cert = config.client_cert.as_ref();
        Self {
            host: config.host.clone(),
            port: config.port.to_string(),
            security: config.security,
            auth: config.auth,
            username: config.username.clone(),
            trusted: config.trusted_certs.clone(),
            status: TestStatus::Idle,
            use_cert: cert.is_some(),
            cert_path: cert
                .map(|c| c.path.display().to_string())
                .unwrap_or_default(),
            key_path: cert
                .and_then(|c| c.key_path.as_ref())
                .map(|k| k.display().to_string())
                .unwrap_or_default(),
            cert_passphrase: String::new(),
            username_follows_address: false,
        }
    }

    /// Braucht dieser Server ein Passwort (nicht OAuth2, nicht nur das Zertifikat)?
    pub fn needs_password(&self) -> bool {
        !matches!(self.auth, AuthMethod::OAuth2 | AuthMethod::External)
    }

    /// Das eingetragene Client-Zertifikat, falls verwendet.
    pub fn client_cert(&self) -> Option<ClientCert> {
        let path = self.cert_path.trim();
        (self.use_cert && !path.is_empty()).then(|| ClientCert {
            path: PathBuf::from(path),
            key_path: Some(self.key_path.trim())
                .filter(|k| !k.is_empty())
                .map(PathBuf::from),
        })
    }

    fn cert_passphrase(&self) -> Option<Secret> {
        (!self.cert_passphrase.is_empty()).then(|| Secret::new(self.cert_passphrase.clone()))
    }

    /// Wechselt die Verschlüsselung; ein Standard-Port wandert mit.
    fn set_security(&mut self, protocol: Protocol, security: Security) {
        let old_default = self.security.default_port(protocol).to_string();
        if self.port.trim().is_empty() || self.port.trim() == old_default {
            self.port = security.default_port(protocol).to_string();
        }
        self.security = security;
        self.status = TestStatus::Idle;
    }

    fn to_config(&self, protocol: Protocol) -> Result<ServerConfig, String> {
        let port = self
            .port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| {
                trf(
                    "{server}: Port muss eine Zahl zwischen 1 und 65535 sein",
                    &[("server", &label(protocol))],
                )
            })?;
        Ok(ServerConfig {
            host: self.host.trim().to_owned(),
            port,
            security: self.security,
            auth: self.auth,
            username: self.username.trim().to_owned(),
            trusted_certs: self.trusted.clone(),
            client_cert: self.client_cert(),
        })
    }
}

fn label(protocol: Protocol) -> &'static str {
    tr(match protocol {
        Protocol::Imap => "Posteingang (IMAP)",
        Protocol::Smtp => "Postausgang (SMTP)",
    })
}

/// Der Assistent.
#[derive(Debug)]
pub struct Wizard {
    pub name: String,
    pub address: String,
    pub password: String,
    pub smtp_password: String,
    pub smtp_same_password: bool,
    pub imap: ServerDraft,
    pub smtp: ServerDraft,
    pub plaintext_ack: bool,
    /// Abgelehnte Zertifikate, die auf eine Entscheidung warten (das erste wird gezeigt).
    pub pending_certs: Vec<(Protocol, Box<CertInfo>)>,
    /// Was vor Test oder Speichern noch fehlt.
    pub problems: Vec<String>,
    pub saving: bool,
    /// Konto, dessen Passwörter gerade gespeichert werden.
    pub pending_account: Option<Account>,
    pub step: Step,
    /// Herkunft des Vorschlags (Text) und ob er unverschlüsselt geladen wurde.
    pub found: Option<(String, bool)>,
    /// Die Suche lief, fand aber nichts.
    pub nothing_found: bool,
    /// Der Anbieter nennt OAuth2 (Autoconfig); Franko bringt keine Client-ID mit.
    pub oauth_offered: bool,
    /// „Server ändern“: das bestehende Konto.
    pub editing: Option<Box<Account>>,
    pub oauth_auth_url: String,
    pub oauth_token_url: String,
    pub oauth_client_id: String,
    pub oauth_scopes: String,
    pub oauth_client_secret: String,
    pub sign_in: SignIn,
    /// Tokens nach der Anmeldung im Browser (bis zum Speichern nur im Arbeitsspeicher).
    pub tokens: Option<Box<Tokens>>,
}

impl Default for Wizard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Wizard {
    fn drop(&mut self) {
        self.password.zeroize();
        self.smtp_password.zeroize();
        self.oauth_client_secret.zeroize();
        self.imap.cert_passphrase.zeroize();
        self.smtp.cert_passphrase.zeroize();
    }
}

impl Wizard {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            password: String::new(),
            smtp_password: String::new(),
            smtp_same_password: true,
            imap: ServerDraft::new(Protocol::Imap),
            smtp: ServerDraft::new(Protocol::Smtp),
            plaintext_ack: false,
            pending_certs: Vec::new(),
            problems: Vec::new(),
            saving: false,
            pending_account: None,
            step: Step::Start,
            found: None,
            nothing_found: false,
            oauth_offered: false,
            editing: None,
            oauth_auth_url: String::new(),
            oauth_token_url: String::new(),
            oauth_client_id: String::new(),
            oauth_scopes: String::new(),
            oauth_client_secret: String::new(),
            sign_in: SignIn::Idle,
            tokens: None,
        }
    }

    /// „Server ändern“ für ein bestehendes Konto: Formular mit dessen Angaben, Passwörter leer
    /// (leer bleibt das gespeicherte).
    pub fn for_account(account: &Account) -> Self {
        let mut w = Self::new();
        let identity = account.identities.first();
        w.name = identity.map(|i| i.name.clone()).unwrap_or_default();
        w.address = identity.map(|i| i.address.clone()).unwrap_or_default();
        w.imap = ServerDraft::from_config(&account.imap);
        w.smtp = ServerDraft::from_config(&account.smtp);
        w.plaintext_ack = w.plaintext_chosen();
        if let Some(o) = &account.oauth2 {
            w.oauth_auth_url = o.auth_url.clone();
            w.oauth_token_url = o.token_url.clone();
            w.oauth_client_id = o.client_id.clone();
            w.oauth_scopes = o.scopes.join(" ");
        }
        w.step = Step::Servers;
        w.editing = Some(Box::new(account.clone()));
        w
    }

    /// Vorschlag der Suche übernehmen (immer editierbar). Unverschlüsselte Vorschläge übernimmt
    /// Franko mit „Keine Verschlüsselung“ – Testen und Speichern gehen dann erst nach der
    /// ausdrücklichen Bestätigung der Warnung.
    pub fn apply_proposal(&mut self, proposal: Option<Proposal>) {
        self.step = Step::Servers;
        let Some(p) = proposal else {
            self.nothing_found = true;
            self.found = None;
            return;
        };
        self.nothing_found = false;
        self.found = Some((p.source.label(), p.source.insecure()));
        let address = self.address.trim().to_owned();
        let mut take = |draft: &mut ServerDraft, server: &franko_discovery::autoconfig::Server| {
            draft.host = server.host.clone();
            draft.port = server.port.to_string();
            draft.security = server.security;
            draft.auth = server.auth.method();
            if !server.username.is_empty() {
                draft.username_follows_address = server.username == address;
                draft.username = server.username.clone();
            }
            draft.status = TestStatus::Idle;
            if server.auth == franko_discovery::autoconfig::Auth::OAuth2 {
                self.oauth_offered = true;
            }
        };
        take(&mut self.imap, &p.imap);
        if let Some(smtp) = &p.smtp {
            take(&mut self.smtp, smtp);
        }
        if !self.plaintext_chosen() {
            self.plaintext_ack = false;
        }
    }

    /// Verlangt der Anbieter ein App-Passwort? Dann die Seite, auf der man es erstellt.
    pub fn app_password_page(&self) -> Option<&'static str> {
        [&self.imap, &self.smtp]
            .into_iter()
            .filter(|s| s.needs_password())
            .find_map(|s| franko_core::account::app_password_page(&s.host, &self.address))
    }

    /// Dasselbe für einen Server, der die Anmeldung gerade abgelehnt hat.
    pub fn rejected_app_password(&self, protocol: Protocol) -> Option<&'static str> {
        let s = self.server(protocol);
        let rejected =
            matches!(&s.status, TestStatus::Failed(e) if e.starts_with(tr("Anmeldung abgelehnt")));
        (rejected && s.needs_password())
            .then(|| franko_core::account::app_password_page(&s.host, &self.address))
            .flatten()
    }

    /// OAuth2-Einstellungen aus dem Formular.
    pub fn oauth_settings(&self) -> OAuth2Settings {
        OAuth2Settings {
            auth_url: self.oauth_auth_url.trim().to_owned(),
            token_url: self.oauth_token_url.trim().to_owned(),
            client_id: self.oauth_client_id.trim().to_owned(),
            scopes: self
                .oauth_scopes
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            client_secret: !self.oauth_client_secret.is_empty()
                || self.editing.as_ref().is_some_and(|a| {
                    a.oauth2.as_ref().is_some_and(|o| o.client_secret)
                        && self.oauth_client_secret.is_empty()
                }),
        }
    }

    /// Meldet sich ein Server mit OAuth2 an?
    pub fn uses_oauth(&self) -> bool {
        self.imap.auth == AuthMethod::OAuth2 || self.smtp.auth == AuthMethod::OAuth2
    }

    /// Anbieter für die Anmeldung im Browser.
    pub fn provider(&self) -> franko_discovery::oauth::Provider {
        franko_discovery::oauth::Provider::from_settings(
            &self.oauth_settings(),
            (!self.oauth_client_secret.is_empty())
                .then(|| Secret::new(self.oauth_client_secret.clone())),
        )
    }

    /// Gibt es schon eine gültige Freigabe (neu angemeldet oder unverändert gespeichert)?
    fn signed_in(&self) -> bool {
        self.tokens.is_some()
            || self.editing.as_ref().is_some_and(|a| {
                a.oauth2.as_ref().is_some_and(|o| {
                    let now = self.oauth_settings();
                    o.auth_url == now.auth_url
                        && o.token_url == now.token_url
                        && o.client_id == now.client_id
                })
            })
    }

    pub fn server(&self, protocol: Protocol) -> &ServerDraft {
        match protocol {
            Protocol::Imap => &self.imap,
            Protocol::Smtp => &self.smtp,
        }
    }

    pub fn server_mut(&mut self, protocol: Protocol) -> &mut ServerDraft {
        match protocol {
            Protocol::Imap => &mut self.imap,
            Protocol::Smtp => &mut self.smtp,
        }
    }

    pub fn password_for(&self, protocol: Protocol) -> Secret {
        match protocol {
            Protocol::Smtp if !self.smtp_same_password => Secret::new(self.smtp_password.clone()),
            _ => Secret::new(self.password.clone()),
        }
    }

    /// Mindestens ein Server ist auf „Keine Verschlüsselung“ gestellt.
    pub fn plaintext_chosen(&self) -> bool {
        self.imap.security == Security::None || self.smtp.security == Security::None
    }

    pub fn edit(&mut self, field: Field, value: String) {
        self.problems.clear();
        match field {
            Field::Name => self.name = value,
            Field::Address => {
                for server in [&mut self.imap, &mut self.smtp] {
                    if server.username_follows_address {
                        server.username = value.trim().to_owned();
                    }
                }
                self.address = value;
            }
            Field::Password => {
                self.password.zeroize();
                self.password = value;
                self.reset_status();
            }
            Field::SmtpPassword => {
                self.smtp_password.zeroize();
                self.smtp_password = value;
                self.smtp.status = TestStatus::Idle;
            }
            Field::Host(p) => {
                let s = self.server_mut(p);
                s.host = value;
                s.status = TestStatus::Idle;
            }
            Field::Port(p) => {
                let s = self.server_mut(p);
                s.port = value.chars().filter(char::is_ascii_digit).take(5).collect();
                s.status = TestStatus::Idle;
            }
            Field::Username(p) => {
                let s = self.server_mut(p);
                s.username_follows_address = false;
                s.username = value;
                s.status = TestStatus::Idle;
            }
            Field::CertPath(p) => {
                let s = self.server_mut(p);
                s.cert_path = value;
                s.status = TestStatus::Idle;
            }
            Field::KeyPath(p) => {
                let s = self.server_mut(p);
                s.key_path = value;
                s.status = TestStatus::Idle;
            }
            Field::CertPassphrase(p) => {
                let s = self.server_mut(p);
                s.cert_passphrase.zeroize();
                s.cert_passphrase = value;
                s.status = TestStatus::Idle;
            }
            Field::OAuthAuthUrl => self.oauth_edit(|w| &mut w.oauth_auth_url, value),
            Field::OAuthTokenUrl => self.oauth_edit(|w| &mut w.oauth_token_url, value),
            Field::OAuthClientId => self.oauth_edit(|w| &mut w.oauth_client_id, value),
            Field::OAuthScopes => self.oauth_edit(|w| &mut w.oauth_scopes, value),
            Field::OAuthClientSecret => {
                self.oauth_client_secret.zeroize();
                self.oauth_edit(|w| &mut w.oauth_client_secret, value);
            }
        }
    }

    /// Geänderte Anbieterdaten machen eine Anmeldung ungültig.
    fn oauth_edit(&mut self, field: impl FnOnce(&mut Self) -> &mut String, value: String) {
        *field(self) = value;
        self.tokens = None;
        self.sign_in = SignIn::Idle;
        self.reset_status();
    }

    /// Vergisst ein gemerktes Serverzertifikat; beim nächsten Verbinden fragt Franko wieder.
    pub fn untrust(&mut self, protocol: Protocol, index: usize) {
        let s = self.server_mut(protocol);
        if index < s.trusted.len() {
            s.trusted.remove(index);
            s.status = TestStatus::Idle;
        }
    }

    pub fn set_use_cert(&mut self, protocol: Protocol, on: bool) {
        let s = self.server_mut(protocol);
        s.use_cert = on;
        s.status = TestStatus::Idle;
        if !on && s.auth == AuthMethod::External {
            s.auth = AuthMethod::Automatic;
        }
        self.problems.clear();
    }

    /// Anmeldung im Browser ist fertig.
    pub fn signed_in_with(&mut self, result: Result<Box<Tokens>, String>) {
        match result {
            Ok(tokens) => {
                self.tokens = Some(tokens);
                self.sign_in = SignIn::Done;
                self.problems.clear();
            }
            Err(e) => {
                self.tokens = None;
                self.sign_in = SignIn::Failed(e);
            }
        }
        self.reset_status();
    }

    fn reset_status(&mut self) {
        self.imap.status = TestStatus::Idle;
        self.smtp.status = TestStatus::Idle;
    }

    pub fn set_security(&mut self, protocol: Protocol, security: Security) {
        self.server_mut(protocol).set_security(protocol, security);
        if !self.plaintext_chosen() {
            self.plaintext_ack = false;
        }
        self.problems.clear();
    }

    pub fn set_auth(&mut self, protocol: Protocol, auth: AuthMethod) {
        let s = self.server_mut(protocol);
        s.auth = auth;
        s.status = TestStatus::Idle;
        if auth == AuthMethod::External {
            s.use_cert = true;
        }
        self.problems.clear();
    }

    /// Baut das Konto. Fehler sind fertige Sätze für die Anzeige.
    pub fn build(&self, id: AccountId, color: usize) -> Result<Account, Vec<String>> {
        let mut problems = Vec::new();
        let imap = self
            .imap
            .to_config(Protocol::Imap)
            .map_err(|e| problems.push(e));
        let smtp = self
            .smtp
            .to_config(Protocol::Smtp)
            .map_err(|e| problems.push(e));
        let (Ok(imap), Ok(smtp)) = (imap, smtp) else {
            return Err(problems);
        };
        let address = self.address.trim().to_owned();
        let name = self.name.trim().to_owned();
        let oauth2 = self.uses_oauth().then(|| self.oauth_settings());
        let account = match &self.editing {
            // Server ändern: alles andere am Konto bleibt.
            Some(existing) => Account {
                imap,
                smtp,
                oauth2,
                ..(**existing).clone()
            },
            None => Account {
                id,
                display_name: if name.is_empty() {
                    address.clone()
                } else {
                    name.clone()
                },
                color,
                imap,
                smtp,
                oauth2,
                identities: vec![Identity {
                    name,
                    address,
                    reply_to: None,
                    ..Identity::default()
                }],
                ..Account::default()
            },
        };
        problems.extend(account.validate().iter().map(ToString::to_string));
        if problems.is_empty() {
            Ok(account)
        } else {
            Err(problems)
        }
    }

    /// Vor der Suche: eine Adresse, aus der sich die Domain ablesen lässt.
    pub fn check_start(&self) -> Vec<String> {
        if franko_core::account::looks_like_address(self.address.trim()) {
            Vec::new()
        } else {
            vec![tr("Bitte gib deine E-Mail-Adresse ein.").to_owned()]
        }
    }

    /// Was vor Test oder Speichern noch fehlt (inklusive Passwort und Warnung).
    pub fn check_ready(&self) -> Vec<String> {
        let mut problems = match self.build(AccountId::from_random([0; 8]), 0) {
            Ok(_) => Vec::new(),
            Err(p) => p,
        };
        // Beim Ändern bleibt ein leeres Passwort das gespeicherte.
        let editing = self.editing.is_some();
        if !editing && self.imap.needs_password() && self.password.is_empty() {
            problems.push(tr("Bitte gib dein Passwort ein.").into());
        }
        if !editing
            && self.smtp.needs_password()
            && (if self.smtp_same_password {
                self.password.is_empty() && !self.imap.needs_password()
            } else {
                self.smtp_password.is_empty()
            })
        {
            problems.push(tr("Bitte gib das Passwort für den Postausgang ein.").into());
        }
        if self.uses_oauth() && self.oauth_settings().is_complete() && !self.signed_in() {
            problems.push(tr("Bitte melde dich im Browser an.").into());
        }
        for p in [Protocol::Imap, Protocol::Smtp] {
            let s = self.server(p);
            if s.use_cert && s.cert_path.trim().is_empty() && s.auth != AuthMethod::External {
                problems.push(trf(
                    "Bitte wähle das Client-Zertifikat für {server}.",
                    &[("server", &protocol_name(p))],
                ));
            }
        }
        if self.plaintext_chosen() && !self.plaintext_ack {
            problems.push(
                tr("Bitte bestätige die Warnung zur Verbindung ohne Verschlüsselung.").into(),
            );
        }
        problems
    }

    /// Startet den Test: setzt die Anzeige und liefert, was zu prüfen ist.
    pub fn begin_test(&mut self, protocols: &[Protocol]) -> Vec<TestJob> {
        self.problems = self.check_ready();
        if !self.problems.is_empty() {
            return Vec::new();
        }
        let mut jobs = Vec::new();
        for p in protocols {
            let draft = self.server(*p);
            if let Ok(cfg) = draft.to_config(*p) {
                let secret = match cfg.auth {
                    AuthMethod::OAuth2 => self.tokens.as_ref().map(|t| t.access.clone()),
                    AuthMethod::External => Some(Secret::default()),
                    _ => Some(self.password_for(*p)).filter(|s| !s.is_empty()),
                };
                let cert = cfg
                    .client_cert
                    .clone()
                    .map(|c| (c, draft.cert_passphrase()));
                jobs.push(TestJob {
                    protocol: *p,
                    // Beim Ändern ohne neue Eingabe: das gespeicherte Passwort bzw. Token.
                    stored: self.editing.as_ref().map(|a| (**a).clone()),
                    server: cfg,
                    secret,
                    cert,
                });
                self.server_mut(*p).status = TestStatus::Running;
            }
        }
        jobs
    }

    /// Was beim Speichern in den Schlüsselbund und ins Datenverzeichnis geht.
    pub fn persist_job(&self, account: Account) -> Persist {
        let mut passwords = Vec::new();
        for p in [Protocol::Imap, Protocol::Smtp] {
            let secret = self.password_for(p);
            if self.server(p).needs_password() && !secret.is_empty() {
                passwords.push((p, secret));
            }
        }
        let certs = [Protocol::Imap, Protocol::Smtp]
            .into_iter()
            .filter_map(|p| {
                let d = self.server(p);
                d.client_cert().map(|c| (p, c, d.cert_passphrase()))
            })
            .collect();
        Persist {
            account,
            passwords,
            certs,
            client_secret: (!self.oauth_client_secret.is_empty())
                .then(|| Secret::new(self.oauth_client_secret.clone())),
            tokens: self.tokens.clone(),
        }
    }

    pub fn apply_outcome(&mut self, protocol: Protocol, outcome: TestOutcome) {
        let status = match outcome {
            TestOutcome::Ok(summary) => TestStatus::Ok(summary),
            TestOutcome::Failed(message) => TestStatus::Failed(message),
            TestOutcome::Untrusted(info) => {
                let text = trf(
                    "Zertifikat nicht vertrauenswürdig: {problem}",
                    &[("problem", &info.problem)],
                );
                self.pending_certs.retain(|(p, _)| *p != protocol);
                self.pending_certs.push((protocol, info));
                TestStatus::Failed(text)
            }
        };
        self.server_mut(protocol).status = status;
    }

    /// Das Zertifikat, über das der Nutzer gerade entscheidet.
    pub fn current_certificate(&self) -> Option<&(Protocol, Box<CertInfo>)> {
        self.pending_certs.first()
    }

    /// „Diesem Zertifikat vertrauen“: pinnt es für jeden Server, der genau dieses Zertifikat
    /// vorgelegt hat. Liefert die Server, die neu getestet werden.
    pub fn trust_current(&mut self) -> Vec<Protocol> {
        let Some((_, info)) = self.pending_certs.first() else {
            return Vec::new();
        };
        let fp = info.fingerprint.clone();
        let mut retest = Vec::new();
        self.pending_certs.retain(|(p, i)| {
            if i.fingerprint == fp {
                retest.push(*p);
                false
            } else {
                true
            }
        });
        for p in &retest {
            let s = self.server_mut(*p);
            if !s.trusted.contains(&fp) {
                s.trusted.push(fp.clone());
            }
        }
        retest
    }

    /// „Abbrechen“ im Zertifikatsdialog.
    pub fn reject_current(&mut self) {
        if !self.pending_certs.is_empty() {
            self.pending_certs.remove(0);
        }
    }
}

/// Ein Verbindungstest.
#[derive(Debug, Clone)]
pub struct TestJob {
    pub protocol: Protocol,
    pub server: ServerConfig,
    /// Passwort bzw. Token; `None`: das gespeicherte des Kontos ([`TestJob::stored`]).
    pub secret: Option<Secret>,
    /// Client-Zertifikat mit der eingetragenen Passphrase.
    pub cert: Option<(ClientCert, Option<Secret>)>,
    /// Beim Ändern: das gespeicherte Konto (für Passwort, Token und Passphrase).
    pub stored: Option<Account>,
}

/// Verbindungstest (läuft im Hintergrund): lädt fehlende Zugangsdaten aus dem Schlüsselbund und
/// das Client-Zertifikat aus der Datei.
pub async fn run_job(job: TestJob, secrets: Option<Arc<dyn SecretStore>>) -> TestOutcome {
    let stored = match (&job.stored, secrets) {
        (Some(account), Some(secrets)) if job.secret.is_none() || job.cert.is_some() => {
            let mut account = account.clone();
            *account.server_mut(job.protocol) = job.server.clone();
            crate::access::load(secrets, account, job.protocol)
                .await
                .ok()
        }
        _ => None,
    };
    let Some(secret) = job
        .secret
        .clone()
        .or_else(|| stored.as_ref().map(|a| a.secret.clone()))
    else {
        return TestOutcome::Failed(
            if job.server.auth == AuthMethod::OAuth2 {
                tr("Bitte melde dich im Browser an.")
            } else {
                tr("Bitte gib dein Passwort ein.")
            }
            .to_owned(),
        );
    };
    let identity = match &job.cert {
        Some((cert, passphrase)) => {
            let (cert, passphrase) = (cert.clone(), passphrase.clone());
            let loaded = tokio::task::spawn_blocking(move || {
                franko_net::ClientIdentity::load(&cert, passphrase.as_ref())
            })
            .await;
            match loaded {
                Ok(Ok(identity)) => Some(identity),
                // Ohne eingetragene Passphrase: die gespeicherte.
                Ok(Err(_)) if stored.as_ref().is_some_and(|a| a.identity.is_some()) => {
                    stored.as_ref().and_then(|a| a.identity.clone())
                }
                Ok(Err(e)) => {
                    return TestOutcome::Failed(trf(
                        "Client-Zertifikat nicht lesbar: {error}",
                        &[("error", &e.to_string())],
                    ));
                }
                Err(e) => return TestOutcome::Failed(e.to_string()),
            }
        }
        None => None,
    };
    run_test(job.protocol, job.server, secret, identity).await
}

/// Verbindungstest für einen Server (läuft im Hintergrund).
pub async fn run_test(
    protocol: Protocol,
    server: ServerConfig,
    password: Secret,
    identity: Option<franko_net::ClientIdentity>,
) -> TestOutcome {
    let result = match protocol {
        Protocol::Imap => {
            let mut cfg = franko_imap::ImapConfig::from_server(&server);
            cfg.trust.client = identity;
            franko_imap::test_connection(&cfg, &password)
                .await
                .map(|r| summary(r.tls_version, r.mechanism.map(|m| m.sasl_name())))
                .map_err(|e| match e {
                    franko_imap::ImapError::Net(NetError::Untrusted(info)) => Err(info),
                    other => Ok(other.to_string()),
                })
        }
        Protocol::Smtp => {
            let mut cfg = franko_smtp::SmtpConfig::from_server(&server);
            cfg.trust.client = identity;
            franko_smtp::test_connection(&cfg, &password)
                .await
                .map(|r| summary(r.tls_version, r.mechanism.map(|m| m.sasl_name())))
                .map_err(|e| match e {
                    franko_smtp::SmtpError::Net(NetError::Untrusted(info)) => Err(info),
                    other => Ok(other.to_string()),
                })
        }
    };
    match result {
        Ok(text) => TestOutcome::Ok(text),
        Err(Err(info)) => TestOutcome::Untrusted(info),
        Err(Ok(message)) => TestOutcome::Failed(message),
    }
}

fn summary(tls: Option<&'static str>, mechanism: Option<&'static str>) -> String {
    let tls = tls.unwrap_or_else(|| tr("ohne Verschlüsselung"));
    match mechanism {
        Some(m) => trf(
            "Verbunden · {tls} · Anmeldung mit {mechanism}",
            &[("tls", &tls), ("mechanism", &m)],
        ),
        None => trf("Verbunden · {tls} · ohne Anmeldung", &[("tls", &tls)]),
    }
}

/// Was „Fertig“ speichert: Passwörter, Zertifikat-Passphrasen (bzw. eine geschützte Kopie),
/// OAuth2-Client-Secret und Tokens.
#[derive(Debug)]
pub struct Persist {
    pub account: Account,
    pub passwords: Vec<(Protocol, Secret)>,
    pub certs: Vec<(Protocol, ClientCert, Option<Secret>)>,
    pub client_secret: Option<Secret>,
    pub tokens: Option<Box<Tokens>>,
}

/// Speichert alles im Hintergrund und liefert das Konto zurück (mit dem Pfad einer geschützten
/// Zertifikatskopie, falls Franko eine angelegt hat).
pub async fn persist(
    store: Arc<dyn SecretStore>,
    job: Persist,
    data_dir: Option<PathBuf>,
) -> Result<Box<Account>, String> {
    let Persist {
        mut account,
        passwords,
        certs,
        client_secret,
        tokens,
    } = job;
    let blocking_store = store.clone();
    account = tokio::task::spawn_blocking(move || -> Result<Account, String> {
        let store = blocking_store;
        let name = account.display_name.clone();
        for (protocol, secret) in &passwords {
            store
                .set(
                    &SecretKey::new(account.id.clone(), *protocol),
                    &name,
                    secret,
                )
                .map_err(|e| {
                    trf(
                        "Passwort nicht gespeichert: {error}",
                        &[("error", &e.to_string())],
                    )
                })?;
        }
        for (protocol, cert, passphrase) in &certs {
            let unchanged = account.server(*protocol).client_cert.as_ref() == Some(cert)
                && passphrase.is_none();
            if unchanged {
                continue;
            }
            let adopted = crate::access::adopt_client_cert(
                store.as_ref(),
                &account,
                *protocol,
                cert,
                passphrase.as_ref(),
                data_dir.as_deref(),
            )?;
            account.server_mut(*protocol).client_cert = Some(adopted);
        }
        if let Some(secret) = &client_secret {
            store
                .set(
                    &SecretKey::oauth2(
                        account.id.clone(),
                        franko_secrets::SecretKind::OAuth2ClientSecret,
                    ),
                    &name,
                    secret,
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(account)
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(tokens) = tokens {
        let token_store = crate::access::token_store(store, &account)
            .await
            .map_err(|m| m.message())?;
        token_store.save(*tokens).await.map_err(|e| e.to_string())?;
    }
    Ok(Box::new(account))
}

/// Suche nach den Servereinstellungen (Netz, im Hintergrund).
pub async fn discover(address: String) -> Option<Box<Proposal>> {
    let net = franko_discovery::net::SystemNet::new();
    franko_discovery::discover(&net, &address)
        .await
        .map(Box::new)
}

/// Anmeldung im Browser: Empfänger starten, Browser öffnen, auf die Weiterleitung warten und den
/// Code gegen Tokens tauschen.
pub async fn sign_in(
    provider: franko_discovery::oauth::Provider,
    login_hint: String,
) -> Result<Box<Tokens>, String> {
    use franko_discovery::oauth;
    let hint = Some(login_hint.as_str()).filter(|h| !h.is_empty());
    let auth = oauth::start_authorization(&provider, hint)
        .await
        .map_err(|e| e.to_string())?;
    let url = auth.url().to_owned();
    tokio::task::spawn_blocking(move || opener::open_browser(&url))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let client = oauth::OAuthClient::new().map_err(|e| e.to_string())?;
    auth.finish(&client, &provider, oauth::BROWSER_WAIT)
        .await
        .map(Box::new)
        .map_err(|e| e.to_string())
}

fn protocol_name(p: Protocol) -> &'static str {
    match p {
        Protocol::Imap => "IMAP",
        Protocol::Smtp => "SMTP",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn filled() -> Wizard {
        let mut w = Wizard::new();
        w.edit(Field::Name, "Tim".into());
        w.edit(Field::Address, "tim@example.org".into());
        w.edit(Field::Password, "pw".into());
        w.edit(Field::Host(Protocol::Imap), "imap.example.org".into());
        w.edit(Field::Host(Protocol::Smtp), "smtp.example.org".into());
        w
    }

    #[test]
    fn username_follows_address_until_edited() {
        let mut w = filled();
        assert_eq!(w.imap.username, "tim@example.org");
        w.edit(Field::Username(Protocol::Smtp), "tim".into());
        w.edit(Field::Address, "tim@example.net".into());
        assert_eq!(w.imap.username, "tim@example.net");
        assert_eq!(w.smtp.username, "tim");
    }

    #[test]
    fn default_ports_follow_security() {
        let mut w = Wizard::new();
        assert_eq!(w.imap.port, "993");
        assert_eq!(w.smtp.port, "465");
        w.set_security(Protocol::Imap, Security::StartTls);
        w.set_security(Protocol::Smtp, Security::StartTls);
        assert_eq!((w.imap.port.as_str(), w.smtp.port.as_str()), ("143", "587"));
        w.edit(Field::Port(Protocol::Imap), "1993x".into());
        assert_eq!(w.imap.port, "1993");
        w.set_security(Protocol::Imap, Security::Tls);
        assert_eq!(w.imap.port, "1993");
    }

    #[test]
    fn ready_check_names_missing_things() {
        let w = Wizard::new();
        let problems = w.check_ready();
        assert!(
            problems.iter().any(|p| p.contains("Passwort")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("Adresse")),
            "{problems:?}"
        );
        let mut w = filled();
        assert!(w.check_ready().is_empty(), "{:?}", w.check_ready());
        w.set_security(Protocol::Smtp, Security::None);
        assert!(w.check_ready()[0].contains("Warnung"));
        w.plaintext_ack = true;
        assert!(w.check_ready().is_empty());
        w.set_security(Protocol::Smtp, Security::Tls);
        assert!(
            !w.plaintext_ack,
            "Bestätigung verfällt ohne unverschlüsselten Server"
        );
    }

    #[test]
    fn built_account_has_no_password() {
        let w = filled();
        let a = w.build(AccountId::from_random([1; 8]), 3).unwrap();
        assert_eq!(a.display_name, "Tim");
        assert_eq!(a.color, 3);
        assert_eq!(a.address(), Some("tim@example.org"));
        let mut s = franko_core::settings::Settings::default();
        s.upsert_account(a);
        assert!(!s.to_toml().unwrap().contains("\"pw\""));
    }

    #[test]
    fn trusting_pins_every_server_with_that_certificate() {
        let mut w = filled();
        let info = |fp: u8, problem| {
            Box::new(CertInfo {
                problem,
                subject: "CN=localhost".into(),
                issuer: "CN=x".into(),
                not_before: "2026-01-01".into(),
                not_after: "2027-01-01".into(),
                fingerprint: CertFingerprint::from_sha256(&[fp; 32]),
            })
        };
        w.apply_outcome(
            Protocol::Imap,
            TestOutcome::Untrusted(info(1, franko_net::CertProblem::SelfSigned)),
        );
        w.apply_outcome(
            Protocol::Smtp,
            TestOutcome::Untrusted(info(1, franko_net::CertProblem::SelfSigned)),
        );
        assert_eq!(w.current_certificate().unwrap().0, Protocol::Imap);
        assert_eq!(w.trust_current(), vec![Protocol::Imap, Protocol::Smtp]);
        assert!(w.current_certificate().is_none());
        assert_eq!(w.imap.trusted.len(), 1);
        assert_eq!(w.smtp.trusted, w.imap.trusted);

        w.apply_outcome(
            Protocol::Smtp,
            TestOutcome::Untrusted(info(2, franko_net::CertProblem::Expired)),
        );
        w.reject_current();
        assert!(w.current_certificate().is_none());
        assert_eq!(w.smtp.trusted.len(), 1);
    }
}
