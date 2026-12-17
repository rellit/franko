//! Passwörter und Tokens im Schlüsselbund des Betriebssystems.
//!
//! - Linux: Secret Service (GNOME Keyring, KWallet) über D-Bus,
//!   macOS: Schlüsselbund, Windows: Anmeldeinformationsverwaltung.
//! - Einträge heißen `franko` (Dienst) mit dem Benutzer `<konto-id>:<imap|smtp>` (Passwort),
//!   `<konto-id>:<imap|smtp>:cert` (Passphrase des Client-Zertifikats) bzw.
//!   `<konto-id>:oauth2-…` (OAuth2, gilt für IMAP und SMTP); das sichtbare Label bzw. Ziel beginnt
//!   mit „franko“, damit man sie im System findet.
//! - Fehlt der Schlüsselbund, gibt es [`MemoryStore`]: Passwörter gelten nur bis zum Beenden, und
//!   Franko fragt beim Start danach.
//!
//! Alle Aufrufe können blockieren (D-Bus, Entsperr-Dialog) und gehören nie in den UI-Thread.
//! Fehlermeldungen enthalten nie den Inhalt eines Eintrags.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use franko_core::account::{AccountId, Protocol};
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;

/// Dienstname aller Einträge.
pub const SERVICE: &str = "franko";

/// Art des Geheimnisses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SecretKind {
    /// Passwort des Servers.
    #[default]
    Password,
    /// Passphrase der Datei mit dem Client-Zertifikat (PKCS#12 bzw. verschlüsselter Schlüssel).
    ClientCert,
    /// OAuth2-Refresh-Token des Kontos (IMAP und SMTP gemeinsam).
    OAuth2Refresh,
    /// Zuletzt ausgestelltes OAuth2-Zugangs-Token mit Ablaufzeit (nur ein Zwischenspeicher).
    OAuth2Access,
    /// Client-Secret des OAuth2-Anbieters, falls er eins verlangt.
    OAuth2ClientSecret,
    /// Passphrase eines eigenen OpenPGP-Schlüssels bzw. S/MIME-Schlüssels (M12); kontounabhängig,
    /// der Name steht in [`SecretKey::name`].
    CryptoKey,
}

/// Welches Geheimnis.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SecretKey {
    pub account: AccountId,
    /// Bei kontoweiten Einträgen (OAuth2) ohne Bedeutung.
    pub protocol: Protocol,
    pub kind: SecretKind,
    /// Nur bei [`SecretKind::CryptoKey`]: stabiler Name des Schlüssels
    /// (`franko-crypto:openpgp:<Fingerprint>`).
    pub name: String,
}

impl SecretKey {
    /// Passwort eines Servers.
    pub fn new(account: AccountId, protocol: Protocol) -> Self {
        Self {
            account,
            protocol,
            kind: SecretKind::Password,
            name: String::new(),
        }
    }

    /// Passphrase eines eigenen Krypto-Schlüssels (`name` wie `KeyRef::secret_name`).
    pub fn crypto(name: impl Into<String>) -> Self {
        Self {
            account: AccountId::from_random([0; 8]),
            protocol: Protocol::Imap,
            kind: SecretKind::CryptoKey,
            name: name.into(),
        }
    }

    /// Passphrase des Client-Zertifikats eines Servers.
    pub fn client_cert(account: AccountId, protocol: Protocol) -> Self {
        Self {
            account,
            protocol,
            kind: SecretKind::ClientCert,
            name: String::new(),
        }
    }

    /// Kontoweiter OAuth2-Eintrag (`kind`: eine der `OAuth2…`-Arten).
    pub fn oauth2(account: AccountId, kind: SecretKind) -> Self {
        Self {
            account,
            protocol: Protocol::Imap,
            kind,
            name: String::new(),
        }
    }

    /// Benutzerteil des Eintrags, z. B. `0a1b2c3d4e5f6071:imap`.
    pub fn user(&self) -> String {
        let proto = self.protocol.key();
        match self.kind {
            SecretKind::Password => format!("{}:{proto}", self.account),
            SecretKind::ClientCert => format!("{}:{proto}:cert", self.account),
            SecretKind::OAuth2Refresh => format!("{}:oauth2-refresh", self.account),
            SecretKind::OAuth2Access => format!("{}:oauth2-access", self.account),
            SecretKind::OAuth2ClientSecret => format!("{}:oauth2-client-secret", self.account),
            SecretKind::CryptoKey => self.name.clone(),
        }
    }

    /// Sichtbare Bezeichnung im Schlüsselbund.
    pub fn label(&self, account_name: &str) -> String {
        let proto = match self.protocol {
            Protocol::Imap => "IMAP",
            Protocol::Smtp => "SMTP",
        };
        match self.kind {
            SecretKind::Password => format!("franko: {account_name} ({proto})"),
            SecretKind::ClientCert => format!("franko: {account_name} ({proto}, Zertifikat)"),
            SecretKind::OAuth2Refresh => format!("franko: {account_name} (OAuth2)"),
            SecretKind::OAuth2Access => format!("franko: {account_name} (OAuth2, Zugang)"),
            SecretKind::OAuth2ClientSecret => {
                format!("franko: {account_name} (OAuth2, Client-Secret)")
            }
            // `account_name` ist hier die Beschreibung des Schlüssels („OpenPGP 3A1F …“).
            SecretKind::CryptoKey => format!("franko: {account_name}"),
        }
    }
}

/// Art des Speichers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreKind {
    /// Schlüsselbund des Betriebssystems.
    Keyring,
    /// Nur im Arbeitsspeicher – kein Schlüsselbund verfügbar.
    Memory,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretError {
    #[error("{}", trf("Kein Schlüsselbund verfügbar ({detail})", &[("detail", .0)]))]
    Unavailable(String),
    #[error("{}", trf(
        "Zugriff auf den Schlüsselbund verweigert oder gesperrt ({detail})",
        &[("detail", .0)]
    ))]
    Denied(String),
    #[error("{}", tr("Eintrag im Schlüsselbund ist beschädigt"))]
    BadData,
    #[error("{}", trf("Schlüsselbund-Fehler ({detail})", &[("detail", .0)]))]
    Platform(String),
}

impl SecretError {
    /// Übersetzt Fehler der keyring-Crates, ohne Inhalte (manche Varianten tragen die Bytes des
    /// Eintrags) in Text zu übernehmen.
    fn from_keyring(e: keyring_core::Error) -> Self {
        use keyring_core::Error as K;
        match e {
            K::NoDefaultStore => SecretError::Unavailable(tr("kein Dienst").into()),
            K::NoStorageAccess(p) => SecretError::Denied(p.to_string()),
            K::PlatformFailure(p) => SecretError::Platform(p.to_string()),
            K::BadEncoding(_) | K::BadDataFormat(..) => SecretError::BadData,
            K::BadStoreFormat(s) => SecretError::Platform(s),
            K::TooLong(field, _) => {
                SecretError::Platform(trf("{field} zu lang", &[("field", &field)]))
            }
            K::Invalid(field, why) => SecretError::Platform(format!("{field}: {why}")),
            K::Ambiguous(_) => SecretError::Platform(tr("mehrdeutiger Eintrag").into()),
            other => SecretError::Platform(format!("{:?}", std::mem::discriminant(&other))),
        }
    }
}

/// Speicher für Geheimnisse.
pub trait SecretStore: Send + Sync + fmt::Debug {
    fn kind(&self) -> StoreKind;
    /// `Ok(None)`, wenn es keinen Eintrag gibt.
    fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError>;
    /// Legt an oder überschreibt. `account_name` dient nur dem sichtbaren Label.
    fn set(&self, key: &SecretKey, account_name: &str, secret: &Secret) -> Result<(), SecretError>;
    /// Entfernt; ein fehlender Eintrag ist kein Fehler.
    fn delete(&self, key: &SecretKey) -> Result<(), SecretError>;
}

/// Öffnet den Schlüsselbund; ist keiner nutzbar, den Speicher im Arbeitsspeicher.
/// Liefert zusätzlich den Grund, falls auf den Arbeitsspeicher ausgewichen wurde.
pub fn open_default() -> (Arc<dyn SecretStore>, Option<SecretError>) {
    match KeyringStore::open() {
        Ok(store) => (Arc::new(store), None),
        Err(e) => {
            tracing::warn!(error = %e, "Kein Schlüsselbund – Passwörter nur für diese Sitzung");
            (Arc::new(MemoryStore::default()), Some(e))
        }
    }
}

// ------------------------------------------------------------------------------------------------

/// Schlüsselbund des Betriebssystems.
#[derive(Debug)]
pub struct KeyringStore {
    _private: (),
}

impl KeyringStore {
    /// Prüft, ob der Schlüsselbund erreichbar ist (Lesen eines Probe-Eintrags, der nicht
    /// existieren muss).
    pub fn open() -> Result<Self, SecretError> {
        if let Err(e) = keyring::Entry::store_status() {
            return Err(SecretError::Unavailable(short(e)));
        }
        let store = Self { _private: () };
        let probe = entry("probe", None)?;
        match probe.get_password() {
            Ok(_) | Err(keyring_core::Error::NoEntry) => Ok(store),
            Err(keyring_core::Error::NoStorageAccess(p)) => Err(SecretError::Denied(p.to_string())),
            Err(e) => Err(SecretError::Unavailable(short(&e))),
        }
    }
}

fn short(e: &keyring_core::Error) -> String {
    match e {
        keyring_core::Error::BadEncoding(_) | keyring_core::Error::BadDataFormat(..) => {
            tr("beschädigter Eintrag").into()
        }
        other => other.to_string(),
    }
}

/// Eintrag mit plattformspezifischer Bezeichnung.
fn entry(user: &str, label: Option<&str>) -> Result<keyring_core::Entry, SecretError> {
    #[allow(unused_mut)]
    let mut mods: HashMap<&str, &str> = HashMap::new();
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(label) = label {
        mods.insert("label", label);
    }
    #[cfg(target_os = "windows")]
    let target = format!("{SERVICE}:{user}");
    #[cfg(target_os = "windows")]
    mods.insert("target", &target);
    let _ = label;
    if mods.is_empty() {
        keyring_core::Entry::new(SERVICE, user)
    } else {
        keyring_core::Entry::new_with_modifiers(SERVICE, user, &mods)
    }
    .map_err(SecretError::from_keyring)
}

impl SecretStore for KeyringStore {
    fn kind(&self) -> StoreKind {
        StoreKind::Keyring
    }

    fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError> {
        match entry(&key.user(), None)?.get_password() {
            Ok(p) => Ok(Some(Secret::new(p))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretError::from_keyring(e)),
        }
    }

    fn set(&self, key: &SecretKey, account_name: &str, secret: &Secret) -> Result<(), SecretError> {
        let label = key.label(account_name);
        entry(&key.user(), Some(&label))?
            .set_password(secret.expose())
            .map_err(SecretError::from_keyring)?;
        tracing::info!(entry = %key.user(), "Geheimnis im Schlüsselbund gespeichert");
        Ok(())
    }

    fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        match entry(&key.user(), None)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretError::from_keyring(e)),
        }
    }
}

// ------------------------------------------------------------------------------------------------

/// Speicher nur für die laufende Sitzung (kein Schlüsselbund) und für Tests.
#[derive(Default)]
pub struct MemoryStore {
    entries: Mutex<HashMap<SecretKey, Secret>>,
}

impl fmt::Debug for MemoryStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.entries.lock().map(|m| m.len()).unwrap_or(0);
        write!(f, "MemoryStore({n} Einträge)")
    }
}

impl SecretStore for MemoryStore {
    fn kind(&self) -> StoreKind {
        StoreKind::Memory
    }

    fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError> {
        let map = self
            .entries
            .lock()
            .map_err(|_| SecretError::Platform(tr("Sperre vergiftet").into()))?;
        Ok(map.get(key).cloned())
    }

    fn set(
        &self,
        key: &SecretKey,
        _account_name: &str,
        secret: &Secret,
    ) -> Result<(), SecretError> {
        let mut map = self
            .entries
            .lock()
            .map_err(|_| SecretError::Platform(tr("Sperre vergiftet").into()))?;
        map.insert(key.clone(), secret.clone());
        Ok(())
    }

    fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        let mut map = self
            .entries
            .lock()
            .map_err(|_| SecretError::Platform(tr("Sperre vergiftet").into()))?;
        map.remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn key(p: Protocol) -> SecretKey {
        SecretKey::new(AccountId::from_random([1, 2, 3, 4, 5, 6, 7, 8]), p)
    }

    #[test]
    fn entry_names_start_with_franko() {
        let k = key(Protocol::Smtp);
        assert_eq!(k.user(), "0102030405060708:smtp");
        assert_eq!(k.label("Arbeit"), "franko: Arbeit (SMTP)");
        assert_eq!(SERVICE, "franko");
    }

    #[test]
    fn kinds_have_their_own_entries() {
        let id = AccountId::from_random([1, 2, 3, 4, 5, 6, 7, 8]);
        let cert = SecretKey::client_cert(id.clone(), Protocol::Smtp);
        assert_eq!(cert.user(), "0102030405060708:smtp:cert");
        assert_eq!(cert.label("Arbeit"), "franko: Arbeit (SMTP, Zertifikat)");
        let refresh = SecretKey::oauth2(id.clone(), SecretKind::OAuth2Refresh);
        assert_eq!(refresh.user(), "0102030405060708:oauth2-refresh");
        assert_eq!(
            SecretKey::oauth2(id.clone(), SecretKind::OAuth2Access).user(),
            "0102030405060708:oauth2-access"
        );
        assert_eq!(
            SecretKey::oauth2(id, SecretKind::OAuth2ClientSecret).label("A"),
            "franko: A (OAuth2, Client-Secret)"
        );
        let s = MemoryStore::default();
        s.set(&key(Protocol::Imap), "x", &Secret::new("pw"))
            .unwrap();
        s.set(&refresh, "x", &Secret::new("rt")).unwrap();
        assert_eq!(s.get(&key(Protocol::Imap)).unwrap().unwrap().expose(), "pw");
        assert_eq!(s.get(&refresh).unwrap().unwrap().expose(), "rt");
    }

    #[test]
    fn memory_store_roundtrip() {
        let s = MemoryStore::default();
        let k = key(Protocol::Imap);
        assert_eq!(s.get(&k).unwrap(), None);
        s.set(&k, "x", &Secret::new("pw")).unwrap();
        assert_eq!(s.get(&k).unwrap().unwrap().expose(), "pw");
        assert!(!format!("{s:?}").contains("pw"));
        s.delete(&k).unwrap();
        s.delete(&k).unwrap();
        assert_eq!(s.get(&k).unwrap(), None);
        assert_eq!(s.kind(), StoreKind::Memory);
    }

    #[test]
    fn keyring_errors_never_carry_contents() {
        let e = SecretError::from_keyring(keyring_core::Error::BadEncoding(b"geheim".to_vec()));
        assert_eq!(e, SecretError::BadData);
        assert!(!e.to_string().contains("geheim"));
    }

    /// Schreibt in den echten Schlüsselbund – nur von Hand: `cargo test -p franko-secrets -- --ignored`.
    #[test]
    #[ignore = "braucht einen entsperrten Schlüsselbund"]
    fn real_keyring_roundtrip() {
        let store = KeyringStore::open().unwrap();
        let k = SecretKey::new(AccountId::from_random([0xfe; 8]), Protocol::Imap);
        store
            .set(&k, "Franko-Test", &Secret::new("testwert"))
            .unwrap();
        assert_eq!(store.get(&k).unwrap().unwrap().expose(), "testwert");
        store.delete(&k).unwrap();
        assert_eq!(store.get(&k).unwrap(), None);
    }
}
