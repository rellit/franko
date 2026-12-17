//! Kontomodell: IMAP- und SMTP-Zugang, Identitäten, Regeln je Konto.
//!
//! Passwörter gehören nicht hierher – sie liegen im Schlüsselbund (`franko-secrets`). In der
//! Einstellungsdatei steht nur, *wo* sie liegen (Konto-ID und Dienst).

use std::fmt;

use serde::{Deserialize, Serialize};

/// Stabile Kennung eines Kontos (16 Hex-Zeichen, zufällig beim Anlegen).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct AccountId(String);

impl AccountId {
    /// Erzeugt eine ID aus 8 Zufallsbytes (die Zufallsquelle liefert der Aufrufer).
    pub fn from_random(bytes: [u8; 8]) -> Self {
        Self(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// ID aus gespeichertem Text (Cache, Einstellungen).
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AccountId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Protokoll eines Server-Zugangs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Protocol {
    Imap,
    Smtp,
}

impl Protocol {
    /// Kurzname für Schlüsselbund-Einträge und Logs.
    pub fn key(self) -> &'static str {
        match self {
            Protocol::Imap => "imap",
            Protocol::Smtp => "smtp",
        }
    }
}

/// Verbindungssicherheit (Konzept, „Verbindungssicherheit“).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Security {
    /// Implizites TLS ab dem ersten Byte (Default, RFC 8314).
    #[default]
    Tls,
    /// Pflicht-STARTTLS: Abbruch, wenn der Server es nicht anbietet.
    #[serde(rename = "starttls")]
    StartTls,
    /// Unverschlüsselt – nur nach ausdrücklicher Warnung.
    None,
}

impl Security {
    /// Übliche Ports je Protokoll.
    pub fn default_port(self, protocol: Protocol) -> u16 {
        match (protocol, self) {
            (Protocol::Imap, Security::Tls) => 993,
            (Protocol::Imap, _) => 143,
            (Protocol::Smtp, Security::Tls) => 465,
            (Protocol::Smtp, _) => 587,
        }
    }

    /// `true`, wenn die Verbindung verschlüsselt ist (TLS oder STARTTLS).
    pub fn is_encrypted(self) -> bool {
        !matches!(self, Security::None)
    }
}

/// Anmeldeverfahren laut Einstellung. `Automatic` wählt das stärkste angebotene.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuthMethod {
    #[default]
    Automatic,
    ScramSha256Plus,
    ScramSha256,
    ScramSha1Plus,
    ScramSha1,
    Plain,
    Login,
    /// IMAP-Befehl `LOGIN` (kein SASL).
    ImapLogin,
    /// Nur auf ausdrücklichen Wunsch.
    CramMd5,
}

impl AuthMethod {
    /// Alle Werte in der Reihenfolge der Auswahlliste.
    pub const ALL: [AuthMethod; 9] = [
        AuthMethod::Automatic,
        AuthMethod::ScramSha256Plus,
        AuthMethod::ScramSha256,
        AuthMethod::ScramSha1Plus,
        AuthMethod::ScramSha1,
        AuthMethod::Plain,
        AuthMethod::Login,
        AuthMethod::ImapLogin,
        AuthMethod::CramMd5,
    ];

    /// Anzeigename in der Oberfläche.
    pub fn label(self) -> &'static str {
        match self {
            AuthMethod::Automatic => crate::i18n::tr("Automatisch"),
            AuthMethod::ScramSha256Plus => "SCRAM-SHA-256-PLUS",
            AuthMethod::ScramSha256 => "SCRAM-SHA-256",
            AuthMethod::ScramSha1Plus => "SCRAM-SHA-1-PLUS",
            AuthMethod::ScramSha1 => "SCRAM-SHA-1",
            AuthMethod::Plain => "PLAIN",
            AuthMethod::Login => "LOGIN",
            AuthMethod::ImapLogin => "IMAP-LOGIN",
            AuthMethod::CramMd5 => "CRAM-MD5",
        }
    }
}

/// SHA-256-Fingerabdruck eines Server-Zertifikats, als Kleinbuchstaben-Hex gespeichert.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CertFingerprint(String);

impl CertFingerprint {
    pub fn from_sha256(digest: &[u8; 32]) -> Self {
        Self(digest.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// Liest einen Fingerabdruck mit oder ohne Doppelpunkte, Groß- oder Kleinschreibung.
    pub fn parse(text: &str) -> Option<Self> {
        let hex: String = text
            .chars()
            .filter(|c| !matches!(c, ':' | ' '))
            .map(|c| c.to_ascii_lowercase())
            .collect();
        (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(Self(hex))
    }

    pub fn as_hex(&self) -> &str {
        &self.0
    }

    /// Anzeige in Zweiergruppen mit Doppelpunkt, Großbuchstaben (wie in Browsern).
    pub fn grouped(&self) -> String {
        self.0
            .as_bytes()
            .chunks(2)
            .map(|pair| String::from_utf8_lossy(pair).to_uppercase())
            .collect::<Vec<_>>()
            .join(":")
    }
}

/// Zugang zu einem Server (IMAP oder SMTP).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub auth: AuthMethod,
    pub username: String,
    /// Zertifikate, denen der Nutzer für dieses Konto ausdrücklich vertraut hat.
    pub trusted_certs: Vec<CertFingerprint>,
}

impl ServerConfig {
    pub fn new(protocol: Protocol) -> Self {
        Self {
            host: String::new(),
            port: Security::Tls.default_port(protocol),
            security: Security::Tls,
            auth: AuthMethod::Automatic,
            username: String::new(),
            trusted_certs: Vec::new(),
        }
    }

    pub fn trusts(&self, fingerprint: &CertFingerprint) -> bool {
        self.trusted_certs.contains(fingerprint)
    }

    /// Merkt sich ein Zertifikat (ohne Doppelte).
    pub fn trust(&mut self, fingerprint: CertFingerprint) {
        if !self.trusts(&fingerprint) {
            self.trusted_certs.push(fingerprint);
        }
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self::new(Protocol::Imap)
    }
}

/// Absender-Identität.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Identity {
    pub name: String,
    pub address: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    /// Modus des Editors bei neuen Mails (M10).
    pub editor: EditorMode,
    /// Beim Antworten steht der eigene Text unter dem Zitat (Standard: darüber).
    pub reply_below: bool,
    /// Signatur für neue Mails (Kennung aus der Liste, `None` = keine).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_new: Option<String>,
    /// Signatur für Antworten und Weiterleitungen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature_reply: Option<String>,
    /// Vorgabesprache der Rechtschreibprüfung (`de-DE`); `None` = Sprache des Systems.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spell_language: Option<String>,
}

/// Modus des Editors im Verfassen-Fenster.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditorMode {
    /// Reiner Text, versendet als `format=flowed`.
    Plain,
    /// Markdown, versendet als Text und HTML.
    #[default]
    Formatted,
}

/// Regel für externe Inhalte (Konzept, „Bilder und externe Inhalte“), pro Konto überschreibbar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImageRule {
    /// Globale Einstellung gilt.
    #[default]
    Global,
    Never,
    TrustedSenders,
    Always,
}

/// Synchronisationsumfang je Konto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct SyncScope {
    /// Inhalte der letzten n Tage vorab laden (Kopfzeilen immer).
    pub prefetch_days: u32,
    /// Abfrageintervall in Sekunden für Ordner ohne Push.
    pub poll_interval_secs: u32,
    /// Höchstzahl gleichzeitiger IMAP-Verbindungen (1 = kein Push, nur Abfrage im Intervall).
    pub max_connections: u32,
}

impl Default for SyncScope {
    fn default() -> Self {
        Self {
            prefetch_days: 30,
            poll_interval_secs: 300,
            max_connections: 2,
        }
    }
}

/// Ein Konto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Account {
    pub id: AccountId,
    pub display_name: String,
    /// Index in die Kontofarben der Design-Tokens (`color.accounts`).
    pub color: usize,
    pub imap: ServerConfig,
    pub smtp: ServerConfig,
    pub identities: Vec<Identity>,
    pub images: ImageRule,
    pub sync: SyncScope,
    /// Kopie gesendeter Mails im Gesendet-Ordner ablegen.
    pub save_sent_copy: bool,
    /// Sonderordner-Rollen und Ordnerbaum (`[account.folders]`).
    pub folders: crate::roles::FolderSettings,
    /// Benachrichtigung bei neuen Mails im Posteingang (M14).
    pub notify: bool,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            id: AccountId::default(),
            display_name: String::new(),
            color: 0,
            imap: ServerConfig::new(Protocol::Imap),
            smtp: ServerConfig::new(Protocol::Smtp),
            identities: Vec::new(),
            images: ImageRule::Global,
            sync: SyncScope::default(),
            save_sent_copy: true,
            folders: crate::roles::FolderSettings::default(),
            notify: true,
        }
    }
}

impl Account {
    pub fn server(&self, protocol: Protocol) -> &ServerConfig {
        match protocol {
            Protocol::Imap => &self.imap,
            Protocol::Smtp => &self.smtp,
        }
    }

    pub fn server_mut(&mut self, protocol: Protocol) -> &mut ServerConfig {
        match protocol {
            Protocol::Imap => &mut self.imap,
            Protocol::Smtp => &mut self.smtp,
        }
    }

    /// Hauptadresse (erste Identität).
    pub fn address(&self) -> Option<&str> {
        self.identities.first().map(|i| i.address.as_str())
    }

    /// Prüft die Pflichtangaben; leer heißt gültig.
    pub fn validate(&self) -> Vec<AccountProblem> {
        let mut problems = Vec::new();
        match self.identities.first() {
            None => problems.push(AccountProblem::MissingAddress),
            Some(identity) if !looks_like_address(&identity.address) => {
                problems.push(AccountProblem::InvalidAddress);
            }
            Some(_) => {}
        }
        for protocol in [Protocol::Imap, Protocol::Smtp] {
            let server = self.server(protocol);
            if server.host.trim().is_empty() || server.host.contains(char::is_whitespace) {
                problems.push(AccountProblem::InvalidHost(protocol));
            }
            if server.port == 0 {
                problems.push(AccountProblem::InvalidPort(protocol));
            }
            if server.username.trim().is_empty() {
                problems.push(AccountProblem::MissingUsername(protocol));
            }
        }
        problems
    }

    /// Server, die unverschlüsselt verbunden würden (für die Warnung vor dem Speichern).
    pub fn unencrypted_servers(&self) -> Vec<Protocol> {
        [Protocol::Imap, Protocol::Smtp]
            .into_iter()
            .filter(|p| !self.server(*p).security.is_encrypted())
            .collect()
    }
}

/// Fehlende oder ungültige Angaben im Assistenten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountProblem {
    MissingAddress,
    InvalidAddress,
    InvalidHost(Protocol),
    InvalidPort(Protocol),
    MissingUsername(Protocol),
}

impl fmt::Display for AccountProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use crate::i18n::{tr, trf};
        let name = |p: &Protocol| match p {
            Protocol::Imap => "IMAP",
            Protocol::Smtp => "SMTP",
        };
        match self {
            AccountProblem::MissingAddress => f.write_str(tr("E-Mail-Adresse fehlt")),
            AccountProblem::InvalidAddress => f.write_str(tr("E-Mail-Adresse ist ungültig")),
            AccountProblem::InvalidHost(p) => f.write_str(&trf(
                "{protocol}-Server fehlt oder ist ungültig",
                &[("protocol", &name(p))],
            )),
            AccountProblem::InvalidPort(p) => f.write_str(&trf(
                "{protocol}-Port ist ungültig",
                &[("protocol", &name(p))],
            )),
            AccountProblem::MissingUsername(p) => f.write_str(&trf(
                "{protocol}-Benutzername fehlt",
                &[("protocol", &name(p))],
            )),
        }
    }
}

/// Grobe Plausibilitätsprüfung: `lokal@domain` ohne Leerzeichen.
pub fn looks_like_address(address: &str) -> bool {
    let address = address.trim();
    match address.rsplit_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.is_empty()
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !address.contains(char::is_whitespace)
        }
        None => false,
    }
}

/// Kürzt eine Adresse für Logs (`m…@example.org`), damit keine vollständigen Adressen im
/// Protokoll stehen.
pub fn shorten_address(address: &str) -> String {
    match address.rsplit_once('@') {
        Some((local, domain)) => {
            let first = local.chars().next().map(String::from).unwrap_or_default();
            format!("{first}…@{domain}")
        }
        None => address.chars().take(1).chain("…".chars()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Account {
        let mut account = Account {
            id: AccountId::from_random([1, 2, 3, 4, 5, 6, 7, 8]),
            display_name: "Privat".into(),
            identities: vec![Identity {
                name: "Erika Beispiel".into(),
                address: "erika@example.org".into(),
                reply_to: None,
                ..Identity::default()
            }],
            ..Account::default()
        };
        account.imap.host = "imap.example.org".into();
        account.imap.username = "erika@example.org".into();
        account.smtp.host = "smtp.example.org".into();
        account.smtp.username = "erika@example.org".into();
        account
    }

    #[test]
    fn id_is_hex() {
        assert_eq!(
            AccountId::from_random([0, 1, 0xab, 0xff, 0, 0, 0, 1]).as_str(),
            "0001abff00000001"
        );
    }

    #[test]
    fn default_ports_follow_rfc_8314() {
        assert_eq!(Security::Tls.default_port(Protocol::Imap), 993);
        assert_eq!(Security::StartTls.default_port(Protocol::Imap), 143);
        assert_eq!(Security::Tls.default_port(Protocol::Smtp), 465);
        assert_eq!(Security::StartTls.default_port(Protocol::Smtp), 587);
        assert_eq!(Security::None.default_port(Protocol::Smtp), 587);
        let account = Account::default();
        assert_eq!(account.imap.port, 993);
        assert_eq!(account.smtp.port, 465);
    }

    #[test]
    fn valid_account_has_no_problems() {
        assert!(sample().validate().is_empty());
    }

    #[test]
    fn validation_finds_missing_fields() {
        let mut account = sample();
        account.identities[0].address = "erika".into();
        account.imap.host = " ".into();
        account.smtp.port = 0;
        account.smtp.username.clear();
        let problems = account.validate();
        assert_eq!(
            problems,
            vec![
                AccountProblem::InvalidAddress,
                AccountProblem::InvalidHost(Protocol::Imap),
                AccountProblem::InvalidPort(Protocol::Smtp),
                AccountProblem::MissingUsername(Protocol::Smtp),
            ]
        );
    }

    #[test]
    fn unencrypted_servers_are_listed() {
        let mut account = sample();
        assert!(account.unencrypted_servers().is_empty());
        account.smtp.security = Security::None;
        assert_eq!(account.unencrypted_servers(), vec![Protocol::Smtp]);
    }

    #[test]
    fn fingerprint_parse_and_group() {
        let digest = [0xabu8; 32];
        let fp = CertFingerprint::from_sha256(&digest);
        assert_eq!(fp.as_hex().len(), 64);
        assert!(fp.grouped().starts_with("AB:AB:"));
        assert_eq!(CertFingerprint::parse(&fp.grouped()), Some(fp.clone()));
        assert_eq!(CertFingerprint::parse("ab:cd"), None);
        let mut server = ServerConfig::new(Protocol::Imap);
        server.trust(fp.clone());
        server.trust(fp.clone());
        assert_eq!(server.trusted_certs.len(), 1);
        assert!(server.trusts(&fp));
    }

    #[test]
    fn toml_roundtrip_without_secrets() {
        let mut account = sample();
        account.imap.security = Security::StartTls;
        account.imap.auth = AuthMethod::ScramSha256;
        let text = toml::to_string(&account).unwrap();
        assert!(text.contains("security = \"starttls\""), "{text}");
        assert!(text.contains("auth = \"scram-sha256\""), "{text}");
        assert!(!text.to_lowercase().contains("password"), "{text}");
        let back: Account = toml::from_str(&text).unwrap();
        assert_eq!(back, account);
    }

    #[test]
    fn addresses_are_shortened_for_logs() {
        assert_eq!(shorten_address("erika@example.org"), "e…@example.org");
        assert_eq!(shorten_address("x"), "x…");
        assert!(looks_like_address("a@b.de"));
        assert!(!looks_like_address("a@.de"));
        assert!(!looks_like_address("a b@c.de"));
    }
}
