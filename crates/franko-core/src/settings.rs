//! Einstellungsdatei (`settings.toml`) als Datenmodell.
//!
//! Die Datei trägt ein Versionsfeld, damit spätere Versionen alte Dateien migrieren können.
//! Lesen und Schreiben der Datei übernimmt `franko-app`; hier stehen nur Modell, Defaults und
//! (De-)Serialisierung.

use serde::{Deserialize, Serialize};

use crate::external::{Approved, ExternalContent};

use crate::account::{Account, AccountId};
use crate::i18n::trf;

/// Aktuelle Version des Dateiformats.
pub const SETTINGS_VERSION: u32 = 1;

/// Fehler beim Lesen oder Schreiben der Einstellungen.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("{}", trf("Einstellungsdatei ist kein gültiges TOML: {error}", &[("error", .0)]))]
    Parse(#[from] toml::de::Error),
    #[error("{}", trf(
        "Einstellungen lassen sich nicht als TOML schreiben: {error}",
        &[("error", .0)]
    ))]
    Serialize(#[from] toml::ser::Error),
    #[error("{}", trf(
        "Einstellungsdatei hat Version {found}, diese Franko-Version kennt nur bis {supported}",
        &[("found", .found), ("supported", .supported)]
    ))]
    TooNew { found: u32, supported: u32 },
}

/// Einstellungen → Schreiben.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Writing {
    /// Senden verzögern um so viele Sekunden (0 = aus), mit Rückgängig.
    pub send_delay: u32,
    /// Vor dem Senden auf leeren Betreff hinweisen (M14).
    pub check_subject: bool,
    /// Vor dem Senden auf einen erwähnten, aber fehlenden Anhang hinweisen (M14).
    pub check_attachment: bool,
}

impl Default for Writing {
    fn default() -> Self {
        Self {
            send_delay: 0,
            check_subject: true,
            check_attachment: true,
        }
    }
}

/// Wahlmöglichkeiten für „Senden verzögern“ in Sekunden.
pub const SEND_DELAYS: [u32; 5] = [0, 5, 10, 20, 30];

/// Einstellungsseite „Allgemein“ (M14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct General {
    /// Schließen des Hauptfensters minimiert in den Infobereich; Franko läuft weiter.
    pub close_to_tray: bool,
    /// Beim Start auf eine neue Version hinweisen (Abfrage der GitHub-Releases, M15).
    pub check_updates: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            close_to_tray: false,
            check_updates: true,
        }
    }
}

/// Ausführlichkeit des Protokolls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LogLevel {
    /// Meldungen, Warnungen und Fehler.
    #[default]
    Normal,
    /// Zusätzlich Einzelheiten zur Fehlersuche (ohne Inhalte, Passwörter, Tokens).
    Verbose,
}

impl LogLevel {
    pub const ALL: [LogLevel; 2] = [LogLevel::Normal, LogLevel::Verbose];

    /// Beschriftung (deutsch, über `i18n::tr` übersetzt).
    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Normal => "Normal",
            LogLevel::Verbose => "Ausführlich",
        }
    }
}

/// Einstellungsseite „Erweitert“ (M14).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Advanced {
    pub log_level: LogLevel,
}

/// Größe, Lage und Zustand des Hauptfensters beim letzten Mal (in logischen Pixeln).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct MainWindow {
    /// Größe des nicht maximierten Fensters.
    pub width: u32,
    pub height: u32,
    /// Lage des nicht maximierten Fensters; fehlt, wo das System sie nicht verrät (Wayland).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    pub maximized: bool,
}

/// Alle Einstellungen von Franko.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    /// Version des Dateiformats, siehe [`SETTINGS_VERSION`].
    pub version: u32,
    /// Allgemein (M14).
    pub general: General,
    /// Erweitert (M14).
    pub advanced: Advanced,
    /// Darstellung.
    pub appearance: Appearance,
    /// Hauptfenster, wie es zuletzt stand; fehlt: Vorgabe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<MainWindow>,
    /// Lesen.
    pub reading: Reading,
    /// Gemeinsame Ansicht über alle Konten.
    pub shared: Shared,
    /// Schreiben (M10).
    pub writing: Writing,
    /// Eigene Verschiebe-Knöpfe der Aktionsleiste.
    pub toolbar: crate::buttons::Toolbar,
    /// Abweichende Tastenkürzel (Befehl → Kürzel wie `Strg+Shift+R`, leer = keins).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub keys: crate::keys::KeyOverrides,
    /// Signaturen (M11).
    pub signatures: crate::signature::Signatures,
    /// Kontakte (ADR 0015).
    pub contacts: Contacts,
    /// OpenPGP-Schlüssel anderer und Verschlüsseln (Seite „Schlüssel & Zertifikate“, ADR 0023).
    pub crypto: CryptoSettings,
    /// Konten in der Reihenfolge des Ordnerbaums. Passwörter stehen nie hier, sondern im
    /// Schlüsselbund.
    #[serde(rename = "account", skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Account>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            general: General::default(),
            advanced: Advanced::default(),
            appearance: Appearance::default(),
            window: None,
            reading: Reading::default(),
            shared: Shared::default(),
            writing: Writing::default(),
            toolbar: crate::buttons::Toolbar::default(),
            keys: crate::keys::KeyOverrides::new(),
            signatures: crate::signature::Signatures::default(),
            contacts: Contacts::default(),
            crypto: CryptoSettings::default(),
            accounts: Vec::new(),
        }
    }
}

/// Bereich „Gemeinsam“ im Ordnerbaum (Seite „Allgemein“): Hauptschalter, Posteingang und diese
/// Rollen, zusammengefasst über die Konten mit [`Account::in_shared`]. Er erscheint erst, wenn
/// [`Shared::MIN_ACCOUNTS`] Konten dazugehören.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Shared {
    /// Hauptschalter; aus behält die Auswahl darunter.
    pub enabled: bool,
    /// Gemeinsamen Posteingang zeigen.
    pub inbox: bool,
    pub roles: Vec<crate::roles::SpecialRole>,
}

impl Default for Shared {
    fn default() -> Self {
        use crate::roles::SpecialRole;
        Self {
            enabled: true,
            inbox: true,
            roles: vec![SpecialRole::Sent, SpecialRole::Drafts],
        }
    }
}

impl Shared {
    /// Mit nur einem Konto wiederholt „Gemeinsam“ dessen Ordner – dann bleibt der Bereich weg.
    pub const MIN_ACCOUNTS: usize = 2;

    /// Eingeschaltet und mindestens ein Ordner gewählt?
    pub fn active(&self) -> bool {
        self.enabled && (self.inbox || !self.roles.is_empty())
    }
}

impl Settings {
    /// Zahl der Konten, die zur gemeinsamen Ansicht gehören.
    pub fn shared_members(&self) -> usize {
        self.accounts.iter().filter(|a| a.in_shared).count()
    }

    /// Steht „Gemeinsam“ in der Ordnerleiste?
    pub fn shared_shown(&self) -> bool {
        self.shared.active() && self.shared_members() >= Shared::MIN_ACCOUNTS
    }

    pub fn account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.iter().find(|a| &a.id == id)
    }

    pub fn account_mut(&mut self, id: &AccountId) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| &a.id == id)
    }

    /// Fügt ein Konto hinzu oder ersetzt das mit gleicher ID.
    pub fn upsert_account(&mut self, account: Account) {
        match self.account_mut(&account.id) {
            Some(existing) => *existing = account,
            None => self.accounts.push(account),
        }
    }

    /// Nächste freie Kontofarbe (Index in `color.accounts`), reihum.
    pub fn next_account_color(&self, palette_len: usize) -> usize {
        if palette_len == 0 {
            return 0;
        }
        (0..palette_len)
            .find(|i| !self.accounts.iter().any(|a| a.color == *i))
            .unwrap_or(self.accounts.len() % palette_len)
    }
}

/// Einstellungsseite „Darstellung“.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Appearance {
    /// Farbschema: wie das System, hell oder dunkel.
    pub color_scheme: ColorScheme,
    /// Sprache der Oberfläche: wie das System, Deutsch oder Englisch.
    pub language: crate::i18n::Language,
    /// Fensterleiste des Systems statt der eigenen (ADR 0014).
    pub system_titlebar: bool,
    /// Gezogene Breite der Ordnerleiste in px; fehlt: Vorgabe aus dem Design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_width: Option<u32>,
    /// Gezogene Breite der Nachrichtenliste in px; fehlt: Vorgabe aus dem Design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_width: Option<u32>,
    /// Gezogene Höhe der Liste im Layout „untereinander“ in px; fehlt: Vorgabe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_height: Option<u32>,
    /// Ordnerleiste links, rechts oder ausgeblendet.
    pub folder_pane: crate::layout::FolderPane,
    /// Seite der Ordnerleiste, bevor sie ausgeblendet wurde (für F9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_pane_was: Option<crate::layout::FolderPane>,
    /// Liste und Vorschau nebeneinander, untereinander oder nur Liste.
    pub reading_pane: crate::layout::ReadingPane,
    /// Listenzeilen zweizeilig, einzeilig mit Spalten oder wie das Layout.
    pub list_rows: crate::layout::ListRows,
    /// Dichte komfortabel oder kompakt.
    pub density: crate::layout::Density,
    /// Abstand zwischen den Konten in der Ordnerleiste.
    pub account_gap: crate::layout::AccountGap,
    /// Spalten der einzeiligen Liste in ihrer Reihenfolge.
    pub columns: crate::layout::Columns,
}

impl Appearance {
    /// Zeigt die Liste einzeilige Zeilen mit Spalten?
    pub fn one_line(&self) -> bool {
        self.list_rows.one_line(self.reading_pane)
    }
}

/// Was mit OpenPGP-Schlüsseln geschieht, die in Mails mitkommen (Autocrypt, Gossip, Anhang;
/// ADR 0023).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyOffers {
    /// Als Angebot merken; gilt erst nach **Schlüssel übernehmen**.
    #[default]
    Ask,
    /// Sofort übernehmen (Trust on first use, wie Autocrypt es vorsieht).
    Accept,
    /// Nicht merken.
    Never,
}

/// Verzeichnis für OpenPGP-Schlüssel (ADR 0023 §4). Die Reihenfolge von [`KeyDirectory::ALL`]
/// ist die Reihenfolge der Suche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyDirectory {
    /// Web Key Directory der Domain (erweitert, dann direkt).
    #[serde(rename = "wkd")]
    Wkd,
    /// `OPENPGPKEY`-Eintrag im DNS, nur mit geprüftem DNSSEC.
    #[serde(rename = "dane")]
    Dane,
    #[serde(rename = "keys.openpgp.org")]
    KeysOpenpgpOrg,
    #[serde(rename = "keys.mailvelope.com")]
    Mailvelope,
    /// HKP-Schlüsselserver, nur nach Fingerabdruck.
    #[serde(rename = "keyserver.ubuntu.com")]
    Hkp,
}

impl KeyDirectory {
    pub const ALL: [KeyDirectory; 5] = [
        KeyDirectory::Wkd,
        KeyDirectory::Dane,
        KeyDirectory::KeysOpenpgpOrg,
        KeyDirectory::Mailvelope,
        KeyDirectory::Hkp,
    ];

    /// Bestätigt das Verzeichnis die Adresse? Dann gilt ein Treffer nach Adresse sofort als
    /// angenommen. Den HKP-Server fragt Franko nie nach einer Adresse.
    pub fn by_address(self) -> bool {
        self != KeyDirectory::Hkp
    }

    /// Fragt Franko das Verzeichnis nach einem Fingerabdruck?
    pub fn by_fingerprint(self) -> bool {
        matches!(self, KeyDirectory::KeysOpenpgpOrg | KeyDirectory::Hkp)
    }

    /// Name wie in den Einstellungen.
    pub fn name(self) -> &'static str {
        match self {
            KeyDirectory::Wkd => "Web Key Directory",
            KeyDirectory::Dane => "DANE",
            KeyDirectory::KeysOpenpgpOrg => "keys.openpgp.org",
            KeyDirectory::Mailvelope => "keys.mailvelope.com",
            KeyDirectory::Hkp => "keyserver.ubuntu.com",
        }
    }
}

fn default_directories() -> Vec<KeyDirectory> {
    vec![
        KeyDirectory::Wkd,
        KeyDirectory::Dane,
        KeyDirectory::KeysOpenpgpOrg,
    ]
}

/// Liest die Verzeichnisliste nachsichtig: Unbekannte Namen (aus einer neueren Version) fallen
/// weg, statt die ganzen Einstellungen unlesbar zu machen.
fn lenient_directories<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<KeyDirectory>, D::Error> {
    let names: Vec<String> = Deserialize::deserialize(d)?;
    let mut out = Vec::new();
    for name in names {
        let found = KeyDirectory::ALL
            .into_iter()
            .find(|k| serde_json::to_value(k).is_ok_and(|v| v.as_str() == Some(name.as_str())));
        if let Some(k) = found
            && !out.contains(&k)
        {
            out.push(k);
        }
    }
    Ok(out)
}

/// Seite „Schlüssel & Zertifikate“: Einstellungen, die nicht an einem Schlüssel hängen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct CryptoSettings {
    /// Schlüssel aus Mails: nachfragen, automatisch übernehmen oder nie.
    pub key_offers: KeyOffers,
    /// Beim Verschlüsseln den Betreff mit verschlüsseln (RFC 9788, außen „[...]“).
    pub encrypt_subject: bool,
    /// Beim Verfassen und für neue Kontakte Schlüssel in den Verzeichnissen suchen.
    pub auto_lookup: bool,
    /// Angenommene fremde Schlüssel etwa wöchentlich aktualisieren.
    pub refresh: bool,
    /// Gewählte Verzeichnisse.
    #[serde(deserialize_with = "lenient_directories")]
    pub directories: Vec<KeyDirectory>,
}

impl CryptoSettings {
    /// Ist dieses Verzeichnis gewählt?
    pub fn uses(&self, directory: KeyDirectory) -> bool {
        self.directories.contains(&directory)
    }

    /// Gewählte Verzeichnisse in der Reihenfolge der Suche.
    pub fn directories_in_order(&self) -> Vec<KeyDirectory> {
        KeyDirectory::ALL
            .into_iter()
            .filter(|d| self.uses(*d))
            .collect()
    }
}

impl Default for CryptoSettings {
    fn default() -> Self {
        Self {
            key_offers: KeyOffers::Ask,
            encrypt_subject: true,
            auto_lookup: true,
            refresh: true,
            directories: default_directories(),
        }
    }
}

/// Seite „Kontakte“ (ADR 0015).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Contacts {
    /// Adressbücher des Systems beim Schreiben vorschlagen.
    pub system_address_books: bool,
}

impl Default for Contacts {
    fn default() -> Self {
        Self {
            system_address_books: true,
        }
    }
}

/// Einstellungsseite „Lesen“.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Reading {
    /// Wann eine angezeigte Mail als gelesen gilt.
    pub mark_read: MarkRead,
    /// Textmails in einer Schrift mit fester Zeichenbreite zeigen.
    pub monospace: bool,
    /// Bevorzugte Fassung bei `multipart/alternative`.
    pub prefer: Preferred,
    /// Externe Inhalte (global; pro Konto überschreibbar).
    pub external: ExternalContent,
    /// Freigegebene Absender und Domains.
    pub approved: Approved,
    /// Mails als Konversationen zeigen (Vorgabe für alle Ordner).
    pub threads: bool,
    /// Ansichten, in denen es umgekehrt ist (`gemeinsam:<rolle>` bzw. `<konto>:<ordner>`).
    pub thread_exceptions: std::collections::BTreeSet<String>,
    /// Eigene Antworten aus Gesendet in Konversationen zeigen.
    pub own_replies: bool,
}

/// Bevorzugte Fassung einer Mail mit HTML- und Textteil.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Preferred {
    #[default]
    Html,
    Text,
}

impl Default for Reading {
    fn default() -> Self {
        Self {
            mark_read: MarkRead::Immediately,
            monospace: false,
            prefer: Preferred::Html,
            external: ExternalContent::Never,
            approved: Approved::default(),
            threads: true,
            thread_exceptions: std::collections::BTreeSet::new(),
            own_replies: true,
        }
    }
}

/// Wann eine angezeigte Mail als gelesen markiert wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MarkRead {
    /// Sobald sie angezeigt wird (Default).
    Immediately,
    /// Wenn sie so viele Sekunden angezeigt bleibt.
    AfterSeconds(u32),
    /// Nie automatisch, nur mit „Gelesen“ (M).
    Never,
}

impl MarkRead {
    /// Wartezeit in Sekunden; `None` = nie.
    pub fn delay_secs(self) -> Option<u32> {
        match self {
            Self::Immediately => Some(0),
            Self::AfterSeconds(s) => Some(s),
            Self::Never => None,
        }
    }
}

/// Farbschema laut Einstellungen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorScheme {
    /// Folgt dem Betriebssystem (Default).
    #[default]
    System,
    Light,
    Dark,
}

/// Tatsächlich verwendetes Farbschema.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Light,
    Dark,
}

impl ColorScheme {
    /// Löst die Einstellung gegen das vom System gemeldete Schema auf.
    ///
    /// `system` ist `None`, solange das System (noch) nichts gemeldet hat; dann gilt hell.
    pub fn resolve(self, system: Option<Mode>) -> Mode {
        match self {
            ColorScheme::System => system.unwrap_or_default(),
            ColorScheme::Light => Mode::Light,
            ColorScheme::Dark => Mode::Dark,
        }
    }
}

impl Settings {
    /// Liest Einstellungen aus TOML. Fehlende Felder bekommen ihre Defaults; eine Datei aus einer
    /// neueren Franko-Version wird abgelehnt, damit sie nicht überschrieben wird.
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let mut settings: Settings = toml::from_str(text)?;
        if settings.version > SETTINGS_VERSION {
            return Err(SettingsError::TooNew {
                found: settings.version,
                supported: SETTINGS_VERSION,
            });
        }
        // Migrationen älterer Formate kommen hier hinzu, sobald es welche gibt.
        settings.version = SETTINGS_VERSION;
        Ok(settings)
    }

    /// Schreibt die Einstellungen als TOML.
    pub fn to_toml(&self) -> Result<String, SettingsError> {
        Ok(toml::to_string_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_have_current_version_and_follow_system() {
        let s = Settings::default();
        assert_eq!(s.version, SETTINGS_VERSION);
        assert_eq!(s.appearance.color_scheme, ColorScheme::System);
    }

    #[test]
    fn crypto_section_defaults_and_round_trip() {
        let s = Settings::default();
        assert_eq!(s.crypto.key_offers, KeyOffers::Ask);
        assert!(s.crypto.encrypt_subject);
        // Fehlt der Abschnitt (Einstellungen aus 0.10), gelten die Vorgaben.
        let old = Settings::from_toml("version = 1\n").unwrap();
        assert_eq!(old.crypto, CryptoSettings::default());
        let mut s = Settings::default();
        s.crypto.key_offers = KeyOffers::Never;
        s.crypto.encrypt_subject = false;
        let text = s.to_toml().unwrap();
        assert!(text.contains("[crypto]"), "{text}");
        assert!(text.contains("key-offers = \"never\""), "{text}");
        assert!(text.contains("encrypt-subject = false"), "{text}");
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn key_directories_default_order_and_unknown_names() {
        let s = CryptoSettings::default();
        assert!(s.auto_lookup && s.refresh);
        assert_eq!(
            s.directories_in_order(),
            [
                KeyDirectory::Wkd,
                KeyDirectory::Dane,
                KeyDirectory::KeysOpenpgpOrg
            ]
        );
        let text = Settings::default().to_toml().unwrap();
        let compact: String = text.split_whitespace().collect();
        assert!(
            compact.contains(r#"directories=["wkd","dane","keys.openpgp.org",]"#),
            "{text}"
        );
        // Reihenfolge der Datei zählt nicht, unbekannte Namen fallen weg, doppelte auch.
        let read = Settings::from_toml(
            "version = 1\n[crypto]\nauto-lookup = false\ndirectories = [\"keyserver.ubuntu.com\", \"nirgends.example\", \"wkd\", \"wkd\", \"keys.mailvelope.com\"]\n",
        )
        .unwrap();
        assert!(!read.crypto.auto_lookup);
        assert!(read.crypto.refresh);
        assert_eq!(
            read.crypto.directories_in_order(),
            [
                KeyDirectory::Wkd,
                KeyDirectory::Mailvelope,
                KeyDirectory::Hkp
            ]
        );
        assert!(!KeyDirectory::Hkp.by_address() && KeyDirectory::Hkp.by_fingerprint());
        assert!(KeyDirectory::Dane.by_address() && !KeyDirectory::Dane.by_fingerprint());
    }

    #[test]
    fn roundtrip_keeps_values_and_writes_version() {
        let mut s = Settings::default();
        s.appearance.color_scheme = ColorScheme::Dark;
        let text = s.to_toml().unwrap();
        assert!(text.contains("version = 1"), "{text}");
        assert!(text.contains("color-scheme = \"dark\""), "{text}");
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn accounts_roundtrip_as_array_of_tables() {
        use crate::account::{Account, AccountId};
        let mut s = Settings::default();
        let mut a = Account {
            id: AccountId::from_random([9; 8]),
            display_name: "Arbeit".into(),
            ..Account::default()
        };
        a.imap.host = "imap.example.org".into();
        s.upsert_account(a.clone());
        a.display_name = "Büro".into();
        s.upsert_account(a.clone());
        assert_eq!(s.accounts.len(), 1);
        let text = s.to_toml().unwrap();
        assert!(text.contains("[[account]]"), "{text}");
        assert!(text.contains("[account.imap]"), "{text}");
        let back = Settings::from_toml(&text).unwrap();
        assert_eq!(back.account(&a.id).unwrap().display_name, "Büro");
    }

    #[test]
    fn next_color_takes_first_free_slot() {
        use crate::account::Account;
        let mut s = Settings::default();
        assert_eq!(s.next_account_color(8), 0);
        s.accounts.push(Account {
            color: 0,
            ..Account::default()
        });
        s.accounts.push(Account {
            color: 2,
            ..Account::default()
        });
        assert_eq!(s.next_account_color(8), 1);
        assert_eq!(s.next_account_color(0), 0);
    }

    #[test]
    fn mark_read_roundtrips() {
        let mut s = Settings::default();
        assert_eq!(s.reading.mark_read.delay_secs(), Some(0));
        for value in [
            MarkRead::AfterSeconds(3),
            MarkRead::Never,
            MarkRead::Immediately,
        ] {
            s.reading.mark_read = value;
            let back = Settings::from_toml(&s.to_toml().unwrap()).unwrap();
            assert_eq!(back.reading.mark_read, value);
        }
        let text = "version = 1\n[reading]\nmark-read = { after-seconds = 2 }\n";
        assert_eq!(
            Settings::from_toml(text)
                .unwrap()
                .reading
                .mark_read
                .delay_secs(),
            Some(2)
        );
        assert_eq!(MarkRead::Never.delay_secs(), None);
    }

    #[test]
    fn thread_settings_default_and_roundtrip() {
        // Datei von vor M06: Konversationen an, eigene Antworten an, keine Ausnahmen.
        let old = Settings::from_toml("version = 1\n[reading]\nmonospace = true\n").unwrap();
        assert!(old.reading.threads && old.reading.own_replies);
        assert!(old.reading.thread_exceptions.is_empty());

        let mut s = Settings::default();
        s.reading.threads = false;
        s.reading.own_replies = false;
        s.reading.thread_exceptions.insert("gemeinsam:inbox".into());
        let text = s.to_toml().unwrap();
        assert!(text.contains("thread-exceptions"), "{text}");
        assert!(text.contains("own-replies"), "{text}");
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn folder_roles_default_and_roundtrip() {
        use crate::roles::SpecialRole;
        // Datei von vor M07: gemeinsam Gesendet und Entwürfe, Zugeordnete nicht doppelt, nichts
        // am Server markieren.
        let mut s = Settings::default();
        assert_eq!(s.shared.roles, [SpecialRole::Sent, SpecialRole::Drafts]);
        s.upsert_account(crate::account::Account::default());
        let old = Settings::from_toml(&s.to_toml().unwrap()).unwrap();
        let folders = &old.accounts[0].folders;
        assert!(folders.hide_assigned && !folders.mark_on_server && !folders.show_all);

        let account = &mut s.accounts[0];
        account.folders.sent.added.push("Gesendet".into());
        account.folders.sent.target = Some("Sent".into());
        account.folders.junk.removed.push("Spam".into());
        account.folders.mark_on_server = true;
        s.shared.roles = vec![SpecialRole::Archive];
        let text = s.to_toml().unwrap();
        for key in [
            "[account.folders.sent]",
            "mark-on-server",
            "hide-assigned",
            "[shared]",
        ] {
            assert!(text.contains(key), "{key} fehlt in\n{text}");
        }
        assert!(
            !text.contains("[account.folders.drafts]"),
            "leere Rollen nicht schreiben"
        );
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn toolbar_and_keys_roundtrip() {
        use crate::buttons::{ButtonTarget, MoveButton};
        use crate::keys::{Command, Keymap, Shortcut};
        let mut s = Settings::default();
        s.toolbar.buttons.push(MoveButton {
            label: "Rechnungen".into(),
            icon: "receipt".into(),
            target: ButtonTarget::Folder {
                account: crate::account::AccountId::from_random([1; 8]),
                folder: "Rechnungen".into(),
            },
            mark_read: true,
            ..MoveButton::default()
        });
        s.toolbar.buttons.push(MoveButton {
            target: ButtonTarget::Role {
                role: crate::roles::SpecialRole::Archive,
            },
            hidden: true,
            ..MoveButton::default()
        });
        s.keys.insert(Command::Archive, "E".into());
        let text = s.to_toml().unwrap();
        for key in [
            "[[toolbar.buttons]]",
            "art = \"folder\"",
            "[keys]",
            "archive = \"E\"",
        ] {
            assert!(text.contains(key), "{key} fehlt in\n{text}");
        }
        let back = Settings::from_toml(&text).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.toolbar.visible().count(), 1);
        let map = Keymap::new(&back.keys);
        assert_eq!(
            map.lookup(&Shortcut::parse("E").unwrap()),
            Some(Command::Archive)
        );
        // Ohne Abschnitte: nichts geschrieben.
        let plain = Settings::default().to_toml().unwrap();
        assert!(
            !plain.contains("[keys]") && !plain.contains("buttons"),
            "{plain}"
        );
    }

    #[test]
    fn shared_view_has_a_switch_and_members() {
        // Ältere Dateien kennen `enabled`, `inbox` und `in-shared` nicht: Alles bleibt an.
        let old = Settings::from_toml(
            "[shared]\nroles = [\"sent\"]\n\n[[account]]\ndisplay-name = \"Alt\"\n",
        )
        .unwrap();
        assert!(old.shared.enabled && old.shared.inbox);
        assert!(old.accounts[0].in_shared);

        let mut settings = Settings::default();
        assert!(!settings.shared_shown(), "ohne Konten");
        for name in ["A", "B", "C"] {
            settings.accounts.push(Account {
                display_name: name.into(),
                ..Account::default()
            });
        }
        assert_eq!(settings.shared_members(), 3);
        assert!(settings.shared_shown());
        // Nur noch ein Konto dabei: Der Bereich wiederholte nur dessen Ordner.
        settings.accounts[1].in_shared = false;
        settings.accounts[2].in_shared = false;
        assert_eq!(settings.shared_members(), 1);
        assert!(!settings.shared_shown());
        settings.accounts[2].in_shared = true;
        assert!(settings.shared_shown());

        // Hauptschalter aus: Bereich weg, die Auswahl der Ordner bleibt.
        settings.shared.enabled = false;
        assert!(!settings.shared.active());
        assert!(!settings.shared_shown());
        let back = Settings::from_toml(&settings.to_toml().unwrap()).unwrap();
        assert!(!back.shared.enabled);
        assert_eq!(back.shared.inbox, Shared::default().inbox);
        assert_eq!(back.shared.roles, Shared::default().roles);
        assert!(!back.accounts[1].in_shared && back.accounts[2].in_shared);

        // An, aber kein Ordner gewählt: ebenfalls aus.
        settings.shared = Shared {
            enabled: true,
            inbox: false,
            roles: Vec::new(),
        };
        assert!(!settings.shared.active());
        assert!(!settings.shared_shown());
    }

    #[test]
    fn layout_defaults_and_roundtrip() {
        use crate::layout::{AccountGap, Column, Density, FolderPane, ListRows, ReadingPane};
        // Datei von vor M14: Ordner links, nebeneinander, zweizeilig, komfortabel.
        let old = Settings::from_toml("[appearance]\ncolor-scheme = \"dark\"\n").unwrap();
        let a = &old.appearance;
        assert_eq!(a.folder_pane, FolderPane::Left);
        assert_eq!(a.reading_pane, ReadingPane::Beside);
        assert_eq!(a.list_rows, ListRows::Auto);
        assert_eq!(a.density, Density::Comfortable);
        assert_eq!(a.account_gap, AccountGap::None);
        assert!(!a.one_line());

        let mut s = Settings::default();
        s.appearance.folder_pane = FolderPane::Right;
        s.appearance.reading_pane = ReadingPane::Below;
        s.appearance.density = Density::Compact;
        s.appearance.account_gap = AccountGap::Large;
        s.appearance.list_height = Some(300);
        s.appearance.columns.toggle(Column::Size);
        let text = s.to_toml().unwrap();
        for key in [
            "folder-pane = \"right\"",
            "reading-pane = \"below\"",
            "density = \"compact\"",
            "account-gap = \"large\"",
            "list-height = 300",
            "columns = [",
        ] {
            assert!(text.contains(key), "{key} fehlt in\n{text}");
        }
        let back = Settings::from_toml(&text).unwrap();
        assert_eq!(back, s);
        assert!(back.appearance.one_line());
    }

    #[test]
    fn general_and_advanced_roundtrip() {
        let old = Settings::from_toml("version = 1\n").unwrap();
        assert!(!old.general.close_to_tray && old.general.check_updates);
        assert_eq!(old.advanced.log_level, LogLevel::Normal);
        let mut s = Settings::default();
        s.general.close_to_tray = true;
        s.general.check_updates = false;
        s.advanced.log_level = LogLevel::Verbose;
        let text = s.to_toml().unwrap();
        assert!(text.contains("close-to-tray = true"), "{text}");
        assert!(text.contains("log-level = \"verbose\""), "{text}");
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(Settings::from_toml("").unwrap(), Settings::default());
    }

    #[test]
    fn newer_file_is_rejected() {
        let err = Settings::from_toml("version = 99").unwrap_err();
        assert!(matches!(err, SettingsError::TooNew { found: 99, .. }));
    }

    #[test]
    fn broken_file_is_an_error() {
        assert!(matches!(
            Settings::from_toml("version = ["),
            Err(SettingsError::Parse(_))
        ));
    }

    #[test]
    fn color_scheme_resolution() {
        assert_eq!(ColorScheme::System.resolve(Some(Mode::Dark)), Mode::Dark);
        assert_eq!(ColorScheme::System.resolve(None), Mode::Light);
        assert_eq!(ColorScheme::Light.resolve(Some(Mode::Dark)), Mode::Light);
        assert_eq!(ColorScheme::Dark.resolve(Some(Mode::Light)), Mode::Dark);
    }
}
