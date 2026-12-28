//! Kontomodell: IMAP- und SMTP-Zugang, Identitäten, Regeln je Konto.
//!
//! Passwörter gehören nicht hierher – sie liegen im Schlüsselbund (`franko-secrets`). In der
//! Einstellungsdatei steht nur, *wo* sie liegen (Konto-ID und Dienst).

use std::fmt;
use std::path::PathBuf;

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
    /// OAuth2 mit den Tokens des Kontos ([`Account::oauth2`]): SASL `OAUTHBEARER`, sonst `XOAUTH2`.
    #[serde(rename = "oauth2")]
    OAuth2,
    /// SASL `EXTERNAL`: Anmeldung allein über das Client-Zertifikat ([`ServerConfig::client_cert`]).
    External,
}

impl AuthMethod {
    /// Alle Werte in der Reihenfolge der Auswahlliste.
    pub const ALL: [AuthMethod; 11] = [
        AuthMethod::Automatic,
        AuthMethod::ScramSha256Plus,
        AuthMethod::ScramSha256,
        AuthMethod::ScramSha1Plus,
        AuthMethod::ScramSha1,
        AuthMethod::Plain,
        AuthMethod::Login,
        AuthMethod::ImapLogin,
        AuthMethod::CramMd5,
        AuthMethod::OAuth2,
        AuthMethod::External,
    ];

    /// Braucht das Verfahren ein Passwort? OAuth2 nimmt Tokens, EXTERNAL das Client-Zertifikat.
    pub fn needs_password(self) -> bool {
        !matches!(self, AuthMethod::OAuth2 | AuthMethod::External)
    }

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
            AuthMethod::OAuth2 => crate::i18n::tr("OAuth2 (Anmeldung im Browser)"),
            AuthMethod::External => crate::i18n::tr("Client-Zertifikat (EXTERNAL)"),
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
    /// Client-Zertifikat für die TLS-Verbindung (mit [`AuthMethod::External`] auch die Anmeldung).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_cert: Option<ClientCert>,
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
            client_cert: None,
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

/// Client-Zertifikat für die TLS-Anmeldung (Konzept „Verbindungssicherheit“, M13).
///
/// Hier steht nur, *wo* es liegt. Die Datei ist passphrasegeschützt – PKCS#12 (`.p12`/`.pfx`) oder
/// PEM mit verschlüsseltem PKCS#8-Schlüssel –, die Passphrase liegt im Schlüsselbund
/// (`franko-secrets`, Art „Client-Zertifikat“). Einen unverschlüsselten PEM-Schlüssel übernimmt
/// Franko nicht so, sondern importiert ihn in eine eigene, verschlüsselte PKCS#12-Datei
/// (`franko_net::ClientIdentity::to_pkcs12`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct ClientCert {
    /// PKCS#12-Datei oder PEM mit Zertifikat(en), bei PEM ggf. auch mit dem Schlüssel.
    pub path: PathBuf,
    /// Privater Schlüssel als eigene PEM-Datei; `None`, wenn er in `path` steht.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_path: Option<PathBuf>,
}

/// OAuth2-Anbieter eines Kontos (M13): generisch mit eigenen Endpunkten und eigener Client-ID.
/// Vorkonfigurierte Anbieter folgen erst nach der Registrierung (M13, Offene Punkte).
///
/// Gilt für IMAP und SMTP gemeinsam (ein Token für beide). Tokens und ein etwaiges Client-Secret
/// liegen im Schlüsselbund, nie hier.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct OAuth2Settings {
    /// Anmeldeseite (Authorization Endpoint).
    pub auth_url: String,
    /// Token-Endpunkt.
    pub token_url: String,
    pub client_id: String,
    pub scopes: Vec<String>,
    /// Im Schlüsselbund liegt ein Client-Secret (manche Anbieter verlangen auch bei Desktop-Apps eins).
    pub client_secret: bool,
}

impl OAuth2Settings {
    /// Sind Endpunkte und Client-ID angegeben, und sind die Endpunkte gesichert (HTTPS; HTTP nur
    /// zu `localhost`/`127.0.0.1`, etwa für eine lokale Bridge oder Tests)?
    pub fn is_complete(&self) -> bool {
        endpoint_ok(&self.auth_url)
            && endpoint_ok(&self.token_url)
            && !self.client_id.trim().is_empty()
    }
}

/// HTTPS, oder HTTP zu einer Loopback-Adresse (RFC 8252, 8.3).
pub fn endpoint_ok(url: &str) -> bool {
    let url = url.trim();
    if let Some(rest) = url.strip_prefix("https://") {
        return !rest.is_empty() && !rest.starts_with('/');
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// Absender-Identität.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Verfahren für Signieren und Verschlüsseln (M12).
    #[serde(skip_serializing_if = "CryptoMethod::is_default")]
    pub crypto: CryptoMethod,
    /// Neue Mails standardmäßig signieren (M12).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sign: bool,
    /// Den eigenen OpenPGP-Schlüssel per `Autocrypt:` mitschicken (ADR 0023, Standard an).
    #[serde(skip_serializing_if = "is_true")]
    pub autocrypt: bool,
    /// `prefer-encrypt=mutual` in der Autocrypt-Kopfzeile: lieber verschlüsselt.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prefer_encrypt: bool,
    /// *Verschlüsseln* von selbst einschalten, sobald alle Empfänger einen Schlüssel haben.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub encrypt_when_possible: bool,
    /// Den öffentlichen OpenPGP-Schlüssel als Anhang mitsenden.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub attach_key: bool,
}

fn is_true(v: &bool) -> bool {
    *v
}

impl Default for Identity {
    fn default() -> Self {
        Self {
            name: String::new(),
            address: String::new(),
            reply_to: None,
            editor: EditorMode::default(),
            reply_below: false,
            signature_new: None,
            signature_reply: None,
            spell_language: None,
            crypto: CryptoMethod::default(),
            sign: false,
            autocrypt: true,
            prefer_encrypt: false,
            encrypt_when_possible: false,
            attach_key: false,
        }
    }
}

/// Verfahren für Signatur und Verschlüsselung einer Identität.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CryptoMethod {
    #[default]
    #[serde(rename = "openpgp")]
    OpenPgp,
    #[serde(rename = "smime")]
    Smime,
}

impl CryptoMethod {
    fn is_default(&self) -> bool {
        *self == CryptoMethod::default()
    }
}

/// Modus des Editors im Verfassen-Fenster.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditorMode {
    /// Reiner Text, versendet als `format=flowed`.
    Plain,
    /// Formatiert (WYSIWYG, ADR 0021), versendet als HTML mit Textfassung.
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

/// Seite, auf der man bei Google ein App-Passwort erstellt.
pub const GOOGLE_APP_PASSWORDS: &str = "https://myaccount.google.com/apppasswords";

/// Verlangt der Anbieter statt des normalen Passworts ein App-Passwort? Dann die Seite, auf der
/// man es erstellt. Erkannt am Server (auch Google Workspace mit eigener Domain) oder, solange
/// noch keiner feststeht, an der Adresse.
pub fn app_password_page(host: &str, address: &str) -> Option<&'static str> {
    let host = host.trim().to_ascii_lowercase();
    let domain = if host.is_empty() {
        address
            .trim()
            .rsplit_once('@')
            .map(|(_, d)| d.to_ascii_lowercase())?
    } else {
        host
    };
    ["gmail.com", "googlemail.com"]
        .iter()
        .any(|g| {
            domain
                .strip_suffix(g)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
        .then_some(GOOGLE_APP_PASSWORDS)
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
    /// Gehört zur gemeinsamen Ansicht („Gemeinsam“, F5).
    pub in_shared: bool,
    /// In der Ordnerleiste zugeklappt.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// OAuth2-Anbieter, wenn ein Server mit [`AuthMethod::OAuth2`] anmeldet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth2: Option<OAuth2Settings>,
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
            in_shared: true,
            collapsed: false,
            oauth2: None,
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
            if server.auth == AuthMethod::External && server.client_cert.is_none() {
                problems.push(AccountProblem::MissingClientCert(protocol));
            }
        }
        let uses_oauth2 = [Protocol::Imap, Protocol::Smtp]
            .into_iter()
            .any(|p| self.server(p).auth == AuthMethod::OAuth2);
        if uses_oauth2
            && !self
                .oauth2
                .as_ref()
                .is_some_and(OAuth2Settings::is_complete)
        {
            problems.push(AccountProblem::OAuth2Incomplete);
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
    /// EXTERNAL gewählt, aber kein Client-Zertifikat hinterlegt.
    MissingClientCert(Protocol),
    /// OAuth2 gewählt, aber Endpunkte oder Client-ID fehlen bzw. sind nicht per HTTPS.
    OAuth2Incomplete,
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
            AccountProblem::MissingClientCert(p) => f.write_str(&trf(
                "{protocol}: Anmeldung mit Client-Zertifikat gewählt, aber keins hinterlegt",
                &[("protocol", &name(p))],
            )),
            AccountProblem::OAuth2Incomplete => f.write_str(tr(
                "OAuth2: Anmeldeseite, Token-Adresse (beide HTTPS) und Client-ID angeben",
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

    #[test]
    fn google_needs_an_app_password() {
        let page = Some(GOOGLE_APP_PASSWORDS);
        assert_eq!(app_password_page("", "tim@gmail.com"), page);
        assert_eq!(app_password_page("", " Tim@GoogleMail.com "), page);
        assert_eq!(
            app_password_page("imap.gmail.com", "tim@firma.example"),
            page
        );
        assert_eq!(app_password_page("imap.example.org", "tim@gmail.com"), None);
        assert_eq!(app_password_page("", "tim@notgmail.com"), None);
        assert_eq!(app_password_page("imap.gmail.com.example.org", ""), None);
        assert_eq!(app_password_page("", "tim"), None);
    }

    #[test]
    fn identity_crypto_settings_round_trip_and_stay_quiet_by_default() {
        let plain = toml::to_string(&Identity::default()).unwrap();
        assert!(
            !plain.contains("crypto") && !plain.contains("sign"),
            "{plain}"
        );
        let id = Identity {
            crypto: CryptoMethod::Smime,
            sign: true,
            ..Identity::default()
        };
        let text = toml::to_string(&id).unwrap();
        assert!(text.contains("crypto = \"smime\""), "{text}");
        assert!(text.contains("sign = true"), "{text}");
        let back: Identity = toml::from_str(&text).unwrap();
        assert_eq!(back, id);
    }

    #[test]
    fn identity_openpgp_options_default_and_round_trip() {
        // Autocrypt ist an, auch wenn die Zeile fehlt (Einstellungen aus 0.10).
        let old: Identity = toml::from_str("name = \"A\"\naddress = \"a@example.org\"\n").unwrap();
        assert!(old.autocrypt);
        assert!(!old.prefer_encrypt && !old.encrypt_when_possible && !old.attach_key);
        let plain = toml::to_string(&Identity::default()).unwrap();
        for key in [
            "autocrypt",
            "prefer-encrypt",
            "encrypt-when-possible",
            "attach-key",
        ] {
            assert!(!plain.contains(key), "{plain}");
        }
        let id = Identity {
            autocrypt: false,
            prefer_encrypt: true,
            encrypt_when_possible: true,
            attach_key: true,
            ..Identity::default()
        };
        let text = toml::to_string(&id).unwrap();
        assert!(text.contains("autocrypt = false"), "{text}");
        assert!(text.contains("prefer-encrypt = true"), "{text}");
        assert!(text.contains("encrypt-when-possible = true"), "{text}");
        assert!(text.contains("attach-key = true"), "{text}");
        let back: Identity = toml::from_str(&text).unwrap();
        assert_eq!(back, id);
    }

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
    fn oauth2_and_client_cert_in_settings_without_secrets() {
        let mut account = sample();
        account.imap.auth = AuthMethod::OAuth2;
        account.smtp.auth = AuthMethod::External;
        assert_eq!(
            account.validate(),
            vec![
                AccountProblem::MissingClientCert(Protocol::Smtp),
                AccountProblem::OAuth2Incomplete
            ]
        );
        account.smtp.client_cert = Some(ClientCert {
            path: PathBuf::from("/home/erika/.config/franko/certs/erika.p12"),
            key_path: None,
        });
        account.oauth2 = Some(OAuth2Settings {
            auth_url: "https://login.example.org/authorize".into(),
            token_url: "http://login.example.org/token".into(),
            client_id: "franko".into(),
            scopes: vec!["imap".into(), "smtp".into()],
            client_secret: true,
        });
        assert_eq!(account.validate(), vec![AccountProblem::OAuth2Incomplete]);
        account.oauth2.as_mut().unwrap().token_url = "https://login.example.org/token".into();
        assert!(account.validate().is_empty());

        let text = toml::to_string(&account).unwrap();
        assert!(text.contains("auth = \"oauth2\""), "{text}");
        assert!(text.contains("auth = \"external\""), "{text}");
        assert!(text.contains("client-secret = true"), "{text}");
        assert!(text.contains("[smtp.client-cert]"), "{text}");
        let back: Account = toml::from_str(&text).unwrap();
        assert_eq!(back, account);
        assert!(!AuthMethod::OAuth2.needs_password());
        assert!(!AuthMethod::External.needs_password());
        assert!(AuthMethod::Automatic.needs_password());
    }

    #[test]
    fn oauth2_endpoints_need_https_except_loopback() {
        assert!(endpoint_ok("https://login.example.org/token"));
        assert!(endpoint_ok("http://127.0.0.1:8080/token"));
        assert!(endpoint_ok("http://localhost/token"));
        assert!(endpoint_ok("http://[::1]:9/token"));
        assert!(!endpoint_ok("http://login.example.org/token"));
        assert!(!endpoint_ok("http://localhost.example.org/token"));
        assert!(!endpoint_ok("ftp://login.example.org"));
        assert!(!endpoint_ok("https://"));
        assert!(!endpoint_ok(""));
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
