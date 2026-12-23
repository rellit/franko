//! Schlüsselablage: eigene und fremde Schlüssel und Zertifikate in einem Ordner, dazu die
//! Trust-on-first-use-Einträge und ausdrücklich vertraute Zertifikate.
//!
//! ```text
//! <ordner>/openpgp/<FPR>.pub.asc   öffentlicher Schlüssel (ASCII-Armor)
//! <ordner>/openpgp/<FPR>.sec.asc   eigener geheimer Schlüssel, S2K-geschützt (AES-256)
//! <ordner>/smime/<SHA256>.crt      Zertifikat (PEM)
//! <ordner>/smime/<SHA256>.key      eigener privater Schlüssel, verschlüsseltes PKCS#8
//! <ordner>/state.toml              TOFU-Einträge, Angebote, Autocrypt-Zustand, vertraute
//!                                   Zertifikate
//! ```
//!
//! Fremde OpenPGP-Schlüssel haben je Adresse einen Zustand (ADR 0023): **angeboten** (aus einer
//! Mail, noch nicht bestätigt – prüft Signaturen, verschlüsselt wird nicht daran), **angenommen**
//! (TOFU-Eintrag) und **überprüft** (TOFU-Eintrag mit bestätigtem Fingerprint).
//!
//! Private Schlüssel liegen nie ungeschützt auf der Platte. Die Passphrase kennt die App: der
//! Nutzer tippt sie, oder die App erzeugt eine ([`generate_passphrase`]) und legt sie im
//! Schlüsselbund des Systems ab ([`KeyRef::secret_name`], [`PassphraseSource`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use franko_core::secret::Secret;
use pgp::composed::{PublicOrSecret, SignedPublicKey, SignedSecretKey};
use rsa::RsaPrivateKey;
use serde::{Deserialize, Serialize};

use crate::discovery::{Autocrypt, short};
use crate::error::{CryptoError, Result};
use crate::lifecycle::{self, RevocationReason};
use crate::openpgp::{self, KdfStrength};
use crate::pkcs;
use crate::publish::{Publication, PublishState, PublishTarget, WkdFile};
use crate::smime::Cert;
use crate::trust;
use crate::types::{KeyInfo, KeyRef, Method};
use franko_core::keyrefresh::{self, Candidate};
use franko_core::settings::{KeyDirectory, KeyOffers};

/// Woher ein fremder OpenPGP-Schlüssel stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeySource {
    /// Erste signierte Mail mit diesem Schlüssel.
    Signature,
    /// Autocrypt-Kopfzeile einer Mail.
    Autocrypt,
    /// Web Key Directory.
    Wkd,
    /// Vom Nutzer importiert.
    Import,
    /// Eigener Schlüssel.
    Own,
    /// `Autocrypt-Gossip:` in einer verschlüsselten Mail an mehrere.
    Gossip,
    /// Als Anhang einer Mail mitgeschickt.
    Attachment,
    /// `OPENPGPKEY`-Eintrag im DNS (DANE, mit geprüftem DNSSEC).
    Dane,
    #[serde(rename = "keys.openpgp.org")]
    KeysOpenpgpOrg,
    #[serde(rename = "keys.mailvelope.com")]
    Mailvelope,
    /// HKP-Schlüsselserver, gesucht nach Fingerabdruck.
    #[serde(rename = "keyserver.ubuntu.com")]
    Hkp,
}

impl From<KeyDirectory> for KeySource {
    fn from(d: KeyDirectory) -> Self {
        match d {
            KeyDirectory::Wkd => KeySource::Wkd,
            KeyDirectory::Dane => KeySource::Dane,
            KeyDirectory::KeysOpenpgpOrg => KeySource::KeysOpenpgpOrg,
            KeyDirectory::Mailvelope => KeySource::Mailvelope,
            KeyDirectory::Hkp => KeySource::Hkp,
        }
    }
}

/// Ein Schlüssel, der in einer Mail mitkam und noch nicht übernommen ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// Adresse in Kleinbuchstaben.
    pub email: String,
    pub fingerprint: String,
    pub source: KeySource,
    /// Zuletzt angeboten (Unix-Sekunden).
    pub seen: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

/// Was Autocrypt über eine Adresse weiß (Autocrypt Level 1, 2.3, verkürzt).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub email: String,
    /// Schlüssel der letzten Autocrypt-Kopfzeile.
    pub fingerprint: String,
    /// `prefer-encrypt=mutual`.
    #[serde(default)]
    pub prefer_encrypt: bool,
    /// Datum der Mail mit dieser Kopfzeile (Unix-Sekunden).
    pub timestamp: i64,
}

/// Was aus einem mitgeschickten Schlüssel wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Received {
    /// Nichts (kein passender Schlüssel, abgelehnt, eigener Schlüssel oder *Nie*).
    Nothing,
    /// Ein angenommener Schlüssel wurde aktualisiert (gleicher Fingerprint).
    Updated,
    /// Liegt jetzt als Angebot vor.
    Offered,
    /// Gleich angenommen (*Automatisch übernehmen*).
    Accepted,
}

/// Höchstens so groß darf ein Schlüssel sein, den Franko übernimmt (Schutz vor Key-Flooding).
pub const MAX_KEY_SIZE: usize = 256 * 1024;

/// Höchstens so groß darf `keydata` einer Autocrypt-Kopfzeile sein.
pub const MAX_HEADER_KEY_SIZE: usize = 32 * 1024;

/// Trust on first use: welcher OpenPGP-Schlüssel für eine Adresse gilt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TofuRecord {
    /// Adresse in Kleinbuchstaben.
    pub email: String,
    /// Fingerprint des Primärschlüssels.
    pub fingerprint: String,
    /// Zuerst gesehen (Unix-Sekunden).
    pub first_seen: i64,
    /// Message-ID der Mail, mit der der Schlüssel kam – diese Mail bleibt „neu“ (gelb).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_message: Option<String>,
    /// Fingerprint vom Nutzer bestätigt.
    #[serde(default)]
    pub verified: bool,
    pub source: KeySource,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    tofu: Vec<TofuRecord>,
    /// Ausdrücklich vertraute S/MIME-Zertifikate (Fingerprints).
    #[serde(default)]
    trusted: Vec<String>,
    /// Angebotene, noch nicht übernommene Schlüssel (eins je Adresse).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    offers: Vec<Offer>,
    /// Mit **Nicht übernehmen** abgelehnt: werden nicht wieder angeboten.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rejected: Vec<Offer>,
    /// Autocrypt-Zustand je Adresse.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    peers: Vec<Peer>,
    /// Nächste Aktualisierung je fremdem Schlüssel (Fingerprint → Unix-Sekunden).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    refresh: BTreeMap<String, i64>,
    /// Veröffentlichungen eigener Schlüssel (ADR 0023 §5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    publications: Vec<Publication>,
}

/// Liefert Passphrasen für eigene Schlüssel – etwa aus dem Schlüsselbund des Systems unter
/// [`KeyRef::secret_name`]. `None`: unbekannt, der Nutzer muss sie eingeben.
pub trait PassphraseSource {
    fn passphrase(&self, key: &KeyRef) -> Option<Secret>;
}

/// Zufällige Passphrase (32 Zeichen, ca. 190 Bit) für Schlüssel, deren Passphrase die App im
/// Schlüsselbund des Systems ablegt.
pub fn generate_passphrase() -> Secret {
    use base64::Engine as _;
    use rand::RngCore as _;
    let mut bytes = zeroize::Zeroizing::new([0u8; 24]);
    rand::thread_rng().fill_bytes(bytes.as_mut());
    Secret::new(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes.as_ref()))
}

/// Ein entsperrter eigener Schlüssel – nur im Speicher, nie auf der Platte.
pub struct UnlockedKey {
    info: KeyInfo,
    pub(crate) inner: Unlocked,
}

pub(crate) enum Unlocked {
    /// Geheime Teile ohne Passphrasenschutz (nur im Speicher).
    OpenPgp(Box<SignedSecretKey>),
    Smime {
        key: Box<RsaPrivateKey>,
        cert: Box<Cert>,
        chain: Vec<Cert>,
    },
}

impl std::fmt::Debug for UnlockedKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "UnlockedKey({:?})", self.info.key)
    }
}

impl UnlockedKey {
    pub fn info(&self) -> &KeyInfo {
        &self.info
    }

    pub fn key_ref(&self) -> &KeyRef {
        &self.info.key
    }

    pub fn method(&self) -> Method {
        self.info.key.method
    }
}

struct PgpEntry {
    public: SignedPublicKey,
    secret: Option<SignedSecretKey>,
}

struct CertEntry {
    cert: Cert,
    /// Verschlüsselter privater Schlüssel (PEM), falls eigener.
    key: Option<String>,
}

/// Die Schlüsselablage.
pub struct KeyStore {
    dir: PathBuf,
    strength: KdfStrength,
    pgp: BTreeMap<String, PgpEntry>,
    certs: BTreeMap<String, CertEntry>,
    state: State,
}

impl std::fmt::Debug for KeyStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyStore")
            .field("openpgp", &self.pgp.len())
            .field("smime", &self.certs.len())
            .finish_non_exhaustive()
    }
}

pub(crate) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(CryptoError::store)?;
    std::fs::rename(&tmp, path).map_err(CryptoError::store)
}

fn remove_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CryptoError::store(e)),
    }
}

impl KeyStore {
    /// Öffnet (und legt bei Bedarf an) die Ablage im Ordner `dir`.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        Self::open_with(dir, KdfStrength::Normal)
    }

    /// Wie [`KeyStore::open`], mit wählbarem Aufwand für die Passphrasen-Ableitung
    /// (`KdfStrength::Weak` nur in Tests).
    pub fn open_with(dir: impl Into<PathBuf>, strength: KdfStrength) -> Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(dir.join("openpgp")).map_err(CryptoError::store)?;
        std::fs::create_dir_all(dir.join("smime")).map_err(CryptoError::store)?;
        let mut store = Self {
            dir,
            strength,
            pgp: BTreeMap::new(),
            certs: BTreeMap::new(),
            state: State::default(),
        };
        store.load()?;
        Ok(store)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn load(&mut self) -> Result<()> {
        let state_path = self.dir.join("state.toml");
        if let Ok(text) = std::fs::read_to_string(&state_path) {
            self.state = toml::from_str(&text).map_err(CryptoError::store)?;
        }
        let entries = std::fs::read_dir(self.dir.join("openpgp")).map_err(CryptoError::store)?;
        let mut secrets: Vec<PathBuf> = Vec::new();
        for e in entries.flatten() {
            let path = e.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name.ends_with(".pub.asc") {
                match std::fs::read(&path)
                    .map_err(CryptoError::store)
                    .and_then(|d| openpgp::parse_keys(&d))
                {
                    Ok(keys) => {
                        for k in keys {
                            let public = match k {
                                PublicOrSecret::Public(p) => p,
                                PublicOrSecret::Secret(s) => s.to_public_key(),
                            };
                            let fpr = openpgp::fingerprint_hex(&public.primary_key);
                            self.pgp.insert(
                                fpr,
                                PgpEntry {
                                    public,
                                    secret: None,
                                },
                            );
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "OpenPGP-Schlüssel nicht lesbar"),
                }
            } else if name.ends_with(".sec.asc") {
                secrets.push(path);
            }
        }
        for path in secrets {
            match std::fs::read(&path)
                .map_err(CryptoError::store)
                .and_then(|d| openpgp::parse_keys(&d))
            {
                Ok(keys) => {
                    for k in keys {
                        if let PublicOrSecret::Secret(s) = k {
                            let fpr = openpgp::fingerprint_hex(&s.primary_key);
                            let public = s.to_public_key();
                            let entry = self.pgp.entry(fpr).or_insert(PgpEntry {
                                public,
                                secret: None,
                            });
                            entry.secret = Some(s);
                        }
                    }
                }
                Err(e) => tracing::warn!(error = %e, "geheimer OpenPGP-Schlüssel nicht lesbar"),
            }
        }
        let entries = std::fs::read_dir(self.dir.join("smime")).map_err(CryptoError::store)?;
        let mut keys: Vec<PathBuf> = Vec::new();
        for e in entries.flatten() {
            let path = e.path();
            match path.extension().and_then(|x| x.to_str()) {
                Some("crt") => match std::fs::read(&path)
                    .map_err(CryptoError::store)
                    .and_then(|d| Cert::parse_many(&d))
                {
                    Ok(certs) => {
                        for cert in certs {
                            self.certs
                                .insert(cert.fingerprint(), CertEntry { cert, key: None });
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "Zertifikat nicht lesbar"),
                },
                Some("key") => keys.push(path),
                _ => {}
            }
        }
        for path in keys {
            let Some(fpr) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if let (Some(entry), Ok(pem)) =
                (self.certs.get_mut(fpr), std::fs::read_to_string(&path))
            {
                entry.key = Some(pem);
            }
        }
        Ok(())
    }

    fn save_state(&self) -> Result<()> {
        let text = toml::to_string(&self.state).map_err(CryptoError::store)?;
        write_atomic(&self.dir.join("state.toml"), text.as_bytes())
    }

    fn pgp_path(&self, fpr: &str, secret: bool) -> PathBuf {
        self.dir.join("openpgp").join(if secret {
            format!("{fpr}.sec.asc")
        } else {
            format!("{fpr}.pub.asc")
        })
    }

    /// Widerrufszertifikat eines eigenen Schlüssels.
    fn revocation_path(&self, fpr: &str) -> PathBuf {
        self.dir.join("openpgp").join(format!("{fpr}.rev.asc"))
    }

    fn cert_path(&self, fpr: &str, key: bool) -> PathBuf {
        self.dir.join("smime").join(if key {
            format!("{fpr}.key")
        } else {
            format!("{fpr}.crt")
        })
    }

    // --------------------------------------------------------------------------------------------
    // Auflisten und Nachschlagen

    fn pgp_info(&self, e: &PgpEntry, now: i64) -> KeyInfo {
        openpgp::key_info(&e.public, e.secret.is_some(), now)
    }

    fn cert_info(&self, e: &CertEntry) -> KeyInfo {
        let fpr = e.cert.fingerprint();
        e.cert
            .info(e.key.is_some(), self.state.trusted.contains(&fpr))
    }

    /// Alle Schlüssel und Zertifikate: eigene zuerst, dann nach Name.
    pub fn list(&self) -> Vec<KeyInfo> {
        let now = now_unix();
        let mut out: Vec<KeyInfo> = self
            .pgp
            .values()
            .map(|e| self.pgp_info(e, now))
            .chain(self.certs.values().map(|e| self.cert_info(e)))
            .collect();
        out.sort_by(|a, b| {
            b.has_secret
                .cmp(&a.has_secret)
                .then_with(|| a.user_ids.first().cmp(&b.user_ids.first()))
        });
        out
    }

    pub fn get(&self, key: &KeyRef) -> Option<KeyInfo> {
        match key.method {
            Method::OpenPgp => self
                .pgp
                .get(&key.fingerprint)
                .map(|e| self.pgp_info(e, now_unix())),
            Method::Smime => self.certs.get(&key.fingerprint).map(|e| self.cert_info(e)),
        }
    }

    /// Eigene Schlüssel (mit privatem Teil).
    pub fn own_keys(&self) -> Vec<KeyInfo> {
        self.list().into_iter().filter(|k| k.has_secret).collect()
    }

    /// Eigener Schlüssel für eine Absenderadresse (gültig, kann signieren).
    pub fn own_key_for(&self, method: Method, email: &str) -> Option<KeyInfo> {
        let now = now_unix();
        self.own_keys().into_iter().find(|k| {
            k.key.method == method
                && k.has_email(email)
                && k.can_sign
                && !k.revoked
                && !k.expired_at(now)
        })
    }

    /// Schlüssel bzw. Zertifikat, mit dem an `email` verschlüsselt werden kann (gültig, nicht
    /// widerrufen). Bei OpenPGP nur der angenommene Schlüssel (TOFU-Eintrag) – angebotene gelten
    /// nicht (ADR 0023).
    pub fn find_for(&self, method: Method, email: &str) -> Option<KeyInfo> {
        self.find_for_at(method, email, now_unix())
    }

    pub(crate) fn find_for_at(&self, method: Method, email: &str, now: i64) -> Option<KeyInfo> {
        let email = email.trim().to_ascii_lowercase();
        match method {
            Method::OpenPgp => {
                let r = self.tofu(&email)?;
                let k = self.pgp_info(self.pgp.get(&r.fingerprint)?, now);
                (k.has_email(&email) && k.can_encrypt && !k.revoked && !k.expired_at(now))
                    .then_some(k)
            }
            Method::Smime => self
                .certs
                .values()
                .filter(|e| {
                    e.cert.emails().contains(&email)
                        && e.cert.can_encrypt()
                        && e.cert.not_before() <= now
                        && now < e.cert.not_after()
                })
                .max_by_key(|e| e.cert.not_after())
                .map(|e| self.cert_info(e)),
        }
    }

    /// Adressen, für die kein Schlüssel zum Verschlüsseln vorliegt (für die markierten Chips).
    pub fn missing_for(&self, method: Method, emails: &[&str]) -> Vec<String> {
        emails
            .iter()
            .filter(|e| self.find_for(method, e).is_none())
            .map(|e| e.trim().to_owned())
            .collect()
    }

    /// Liegt der private Teil in der Ablage?
    pub(crate) fn has_secret(&self, key: &KeyRef) -> bool {
        match key.method {
            Method::OpenPgp => self
                .pgp
                .get(&key.fingerprint)
                .is_some_and(|e| e.secret.is_some()),
            Method::Smime => self
                .certs
                .get(&key.fingerprint)
                .is_some_and(|e| e.key.is_some()),
        }
    }

    pub(crate) fn pgp_public(&self, fpr: &str) -> Option<&SignedPublicKey> {
        self.pgp.get(fpr).map(|e| &e.public)
    }

    /// Liegt ein öffentlicher Schlüssel vor, der Signaturen von `signer` prüfen kann
    /// (Fingerabdruck oder lange Key-ID des Schlüssels oder eines Unterschlüssels)?
    pub fn knows_signer(&self, signer: &str) -> bool {
        let id: String = signer
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        if id.is_empty() {
            return false;
        }
        let issuer = if id.len() == 16 {
            openpgp::Issuer {
                fingerprints: Vec::new(),
                key_ids: vec![id],
            }
        } else {
            openpgp::Issuer {
                fingerprints: vec![id],
                key_ids: Vec::new(),
            }
        };
        self.pgp_by_issuer(&issuer).is_some()
    }

    /// Öffentlicher Schlüssel zu einer Signatur.
    pub(crate) fn pgp_by_issuer(&self, issuer: &openpgp::Issuer) -> Option<SignedPublicKey> {
        self.pgp
            .values()
            .find(|e| openpgp::matches_issuer(&e.public, issuer))
            .map(|e| e.public.clone())
    }

    /// Eigene OpenPGP-Schlüssel, deren (Unter-)Schlüssel eine der Key-IDs bzw. Fingerprints hat.
    pub(crate) fn own_pgp_for_recipients(&self, ids: &[String]) -> Vec<KeyRef> {
        let issuer = openpgp::Issuer {
            fingerprints: ids.to_vec(),
            key_ids: ids.to_vec(),
        };
        self.pgp
            .iter()
            .filter(|(_, e)| e.secret.is_some() && openpgp::matches_issuer(&e.public, &issuer))
            .map(|(f, _)| KeyRef::openpgp(f.clone()))
            .collect()
    }

    pub(crate) fn certs(&self) -> Vec<Cert> {
        self.certs.values().map(|e| e.cert.clone()).collect()
    }

    pub(crate) fn cert(&self, fpr: &str) -> Option<&Cert> {
        self.certs.get(fpr).map(|e| &e.cert)
    }

    pub(crate) fn own_certs(&self) -> Vec<&Cert> {
        self.certs
            .values()
            .filter(|e| e.key.is_some())
            .map(|e| &e.cert)
            .collect()
    }

    pub(crate) fn trusted_certs(&self) -> Vec<Cert> {
        self.state
            .trusted
            .iter()
            .filter_map(|f| self.certs.get(f).map(|e| e.cert.clone()))
            .collect()
    }

    pub(crate) fn is_trusted(&self, fpr: &str) -> bool {
        self.state.trusted.iter().any(|t| t == fpr)
    }

    // --------------------------------------------------------------------------------------------
    // Löschen, Vertrauen

    /// Löscht einen Schlüssel bzw. ein Zertifikat samt privatem Teil.
    pub fn delete(&mut self, key: &KeyRef) -> Result<()> {
        let fpr = &key.fingerprint;
        match key.method {
            Method::OpenPgp => {
                if self.pgp.remove(fpr).is_none() {
                    return Err(CryptoError::KeyNotFound);
                }
                remove_if_exists(&self.pgp_path(fpr, true))?;
                remove_if_exists(&self.pgp_path(fpr, false))?;
                remove_if_exists(&self.revocation_path(fpr))?;
                self.state.publications.retain(|p| p.fingerprint != *fpr);
                self.state.tofu.retain(|r| r.fingerprint != *fpr);
                self.state.offers.retain(|o| o.fingerprint != *fpr);
                self.state.rejected.retain(|o| o.fingerprint != *fpr);
                self.state.peers.retain(|o| o.fingerprint != *fpr);
            }
            Method::Smime => {
                if self.certs.remove(fpr).is_none() {
                    return Err(CryptoError::KeyNotFound);
                }
                remove_if_exists(&self.cert_path(fpr, true))?;
                remove_if_exists(&self.cert_path(fpr, false))?;
                self.state.trusted.retain(|t| t != fpr);
            }
        }
        tracing::info!(key = %fpr, "Schlüssel gelöscht");
        self.save_state()
    }

    /// S/MIME: Zertifikat ausdrücklich vertrauen (auch ohne Kette zu einem Anker).
    /// OpenPGP: Fingerprint als bestätigt markieren (für alle Adressen des Schlüssels; ersetzt
    /// abweichende TOFU-Einträge).
    pub fn set_trusted(&mut self, key: &KeyRef, trusted: bool) -> Result<()> {
        match key.method {
            Method::Smime => {
                if !self.certs.contains_key(&key.fingerprint) {
                    return Err(CryptoError::KeyNotFound);
                }
                self.state.trusted.retain(|t| *t != key.fingerprint);
                if trusted {
                    self.state.trusted.push(key.fingerprint.clone());
                }
            }
            Method::OpenPgp => {
                let emails = self
                    .pgp
                    .get(&key.fingerprint)
                    .map(|e| openpgp::emails(&e.public))
                    .ok_or(CryptoError::KeyNotFound)?;
                for email in emails {
                    self.put_tofu(TofuRecord {
                        email,
                        fingerprint: key.fingerprint.clone(),
                        first_seen: now_unix(),
                        first_message: None,
                        verified: trusted,
                        source: KeySource::Import,
                    });
                }
            }
        }
        self.save_state()
    }

    // --------------------------------------------------------------------------------------------
    // Trust on first use

    pub fn tofu(&self, email: &str) -> Option<&TofuRecord> {
        let email = email.trim().to_ascii_lowercase();
        self.state.tofu.iter().find(|r| r.email == email)
    }

    pub fn tofu_records(&self) -> &[TofuRecord] {
        &self.state.tofu
    }

    /// Nimmt nach einem Schlüsselwechsel den neuen Schlüssel für die Adresse an.
    pub fn accept_key(&mut self, email: &str, key: &KeyRef) -> Result<()> {
        if !self.pgp.contains_key(&key.fingerprint) {
            return Err(CryptoError::KeyNotFound);
        }
        self.put_tofu(TofuRecord {
            email: email.trim().to_ascii_lowercase(),
            fingerprint: key.fingerprint.clone(),
            first_seen: now_unix(),
            first_message: None,
            verified: false,
            source: KeySource::Import,
        });
        self.save_state()
    }

    fn put_tofu(&mut self, record: TofuRecord) {
        self.state.tofu.retain(|r| r.email != record.email);
        self.state
            .offers
            .retain(|o| o.email != record.email || o.fingerprint != record.fingerprint);
        self.state.tofu.push(record);
    }

    /// Löst die Zuordnung Adresse → Schlüssel (**Entfernen** im Kontakt); der Schlüssel bleibt in
    /// der Ablage. Liefert den Eintrag für **Rückgängig** ([`KeyStore::relink`]).
    pub fn unlink(&mut self, email: &str, fingerprint: &str) -> Result<Option<TofuRecord>> {
        let email = email.trim().to_ascii_lowercase();
        let Some(i) = self
            .state
            .tofu
            .iter()
            .position(|r| r.email == email && r.fingerprint == fingerprint)
        else {
            return Ok(None);
        };
        let record = self.state.tofu.remove(i);
        self.save_state()?;
        Ok(Some(record))
    }

    /// Stellt eine mit [`KeyStore::unlink`] gelöste Zuordnung wieder her.
    pub fn relink(&mut self, record: TofuRecord) -> Result<()> {
        if !self.pgp.contains_key(&record.fingerprint) {
            return Err(CryptoError::KeyNotFound);
        }
        self.put_tofu(record);
        self.save_state()
    }

    /// Wurde dieser Schlüssel für die Adresse mit **Nicht übernehmen** abgelehnt?
    pub fn is_rejected(&self, email: &str, fingerprint: &str) -> bool {
        let email = email.trim().to_ascii_lowercase();
        self.state
            .rejected
            .iter()
            .any(|o| o.email == email && o.fingerprint == fingerprint)
    }

    /// Legt einen TOFU-Eintrag an, wenn es für die Adresse noch keinen gibt. `true`: neu.
    pub(crate) fn remember(
        &mut self,
        email: &str,
        fpr: &str,
        message_id: Option<&str>,
        source: KeySource,
        now: i64,
    ) -> Result<bool> {
        if self.tofu(email).is_some() {
            return Ok(false);
        }
        self.put_tofu(TofuRecord {
            email: email.trim().to_ascii_lowercase(),
            fingerprint: fpr.to_owned(),
            first_seen: now,
            first_message: message_id.map(str::to_owned),
            verified: false,
            source,
        });
        tracing::debug!(email = %short(email), key = %fpr, "Schlüssel zum ersten Mal gesehen");
        self.save_state()?;
        Ok(true)
    }

    // --------------------------------------------------------------------------------------------
    // OpenPGP

    /// Erzeugt einen eigenen Schlüssel (Ed25519 + Cv25519) mit User-ID `Name <adresse>`.
    pub fn generate_openpgp(
        &mut self,
        name: &str,
        email: &str,
        passphrase: &Secret,
    ) -> Result<KeyInfo> {
        self.generate_openpgp_at(name, email, passphrase, None)
    }

    /// Wie [`KeyStore::generate_openpgp`], mit Erzeugungszeitpunkt `at` (Unix-Sekunden). Für
    /// Tests der Hinweise vor dem Ablauf.
    pub fn generate_openpgp_at(
        &mut self,
        name: &str,
        email: &str,
        passphrase: &Secret,
        at: Option<i64>,
    ) -> Result<KeyInfo> {
        let (key, revocation) = openpgp::generate_at(name, email, passphrase, self.strength, at)?;
        let fpr = openpgp::fingerprint_hex(&key.primary_key);
        self.put_revocation_certificate(&fpr, &revocation)?;
        let info = self.put_pgp_secret(key)?;
        tracing::info!(key = %info.key.fingerprint, "OpenPGP-Schlüssel erzeugt");
        Ok(info)
    }

    fn put_pgp_secret(&mut self, key: SignedSecretKey) -> Result<KeyInfo> {
        if !openpgp::is_protected(&key) {
            return Err(CryptoError::EmptyPassphrase);
        }
        let public = key.to_public_key();
        let fpr = openpgp::fingerprint_hex(&public.primary_key);
        write_atomic(
            &self.pgp_path(&fpr, true),
            openpgp::armored_secret(&key)?.as_bytes(),
        )?;
        write_atomic(
            &self.pgp_path(&fpr, false),
            openpgp::armored_public(&public)?.as_bytes(),
        )?;
        let now = now_unix();
        for email in openpgp::emails(&public) {
            self.put_tofu(TofuRecord {
                email,
                fingerprint: fpr.clone(),
                first_seen: now,
                first_message: None,
                verified: true,
                source: KeySource::Own,
            });
        }
        self.save_state()?;
        let info = openpgp::key_info(&public, true, now);
        self.pgp.insert(
            fpr,
            PgpEntry {
                public,
                secret: Some(key),
            },
        );
        Ok(info)
    }

    fn put_pgp_public(&mut self, public: SignedPublicKey) -> Result<KeyInfo> {
        let fpr = openpgp::fingerprint_hex(&public.primary_key);
        // Gleicher Schlüssel schon da: zusammenführen, damit nichts verloren geht.
        let public = match self.pgp.get(&fpr) {
            Some(old) => openpgp::merge(&old.public, &public),
            None => public,
        };
        write_atomic(
            &self.pgp_path(&fpr, false),
            openpgp::armored_public(&public)?.as_bytes(),
        )?;
        let has_secret = self.pgp.get(&fpr).is_some_and(|e| e.secret.is_some());
        let info = openpgp::key_info(&public, has_secret, now_unix());
        let secret = self.pgp.remove(&fpr).and_then(|e| e.secret);
        self.pgp.insert(fpr, PgpEntry { public, secret });
        Ok(info)
    }

    /// Importiert öffentliche Schlüssel (ASCII-Armor oder binär, auch mehrere). Geheime Teile in
    /// den Daten werden ignoriert – dafür gibt es [`KeyStore::import_openpgp_secret`].
    pub fn import_openpgp(&mut self, data: &[u8]) -> Result<Vec<KeyInfo>> {
        self.import_openpgp_from(data, KeySource::Import, None)
    }

    fn import_openpgp_from(
        &mut self,
        data: &[u8],
        source: KeySource,
        message_id: Option<&str>,
    ) -> Result<Vec<KeyInfo>> {
        if data.len() > MAX_KEY_SIZE * 4 {
            return Err(CryptoError::InvalidKey("key too large".into()));
        }
        let keys = openpgp::parse_keys(data)?;
        let mut out = Vec::new();
        let now = now_unix();
        for k in keys {
            let public = match k {
                PublicOrSecret::Public(p) => p,
                PublicOrSecret::Secret(s) => s.to_public_key(),
            };
            let info = self.put_pgp_public(openpgp::clean(&public))?;
            // Bewusst importiert: bekannt (grün). Ein bewusst importierter Schlüssel ersetzt einen
            // bisherigen, der nicht mehr taugt (abgelaufen, widerrufen, fehlt).
            for email in &info.emails {
                let stale = source == KeySource::Import
                    && self.tofu(email).is_some_and(|r| {
                        r.fingerprint != info.key.fingerprint && self.is_stale(&r.fingerprint, now)
                    });
                if stale {
                    self.state.tofu.retain(|r| r.email != *email);
                }
                self.state
                    .offers
                    .retain(|o| o.email != *email || o.fingerprint != info.key.fingerprint);
                if self.tofu(email).is_none() {
                    self.put_tofu(TofuRecord {
                        email: email.clone(),
                        fingerprint: info.key.fingerprint.clone(),
                        first_seen: now,
                        first_message: message_id.map(str::to_owned),
                        verified: false,
                        source,
                    });
                }
            }
            out.push(info);
        }
        self.save_state()?;
        Ok(out)
    }

    /// Importiert einen eigenen geheimen Schlüssel: entsperrt mit `current` (leer bei
    /// ungeschützten Schlüsseln) und legt ihn mit `new` geschützt ab.
    pub fn import_openpgp_secret(
        &mut self,
        data: &[u8],
        current: &Secret,
        new: &Secret,
    ) -> Result<KeyInfo> {
        let mut secret = openpgp::parse_keys(data)?
            .into_iter()
            .find_map(|k| match k {
                PublicOrSecret::Secret(s) => Some(s),
                PublicOrSecret::Public(_) => None,
            })
            .ok_or_else(|| CryptoError::InvalidKey("no secret key".into()))?;
        let mut open = secret.clone();
        openpgp::unlock_in_place(&mut open, &openpgp::password(current))?;
        self.revocation_for_import(&open)?;
        drop(open);
        openpgp::protect(&mut secret, &openpgp::password(current), new, self.strength)?;
        let info = self.put_pgp_secret(secret)?;
        tracing::info!(key = %info.key.fingerprint, "geheimer OpenPGP-Schlüssel importiert");
        Ok(info)
    }

    pub fn export_openpgp_public(&self, key: &KeyRef) -> Result<String> {
        let e = self
            .pgp
            .get(&key.fingerprint)
            .ok_or(CryptoError::KeyNotFound)?;
        openpgp::armored_public(&e.public)
    }

    /// Geheimer Schlüssel, geschützt mit der Passphrase der Ablage.
    pub fn export_openpgp_secret(&self, key: &KeyRef) -> Result<String> {
        let e = self
            .pgp
            .get(&key.fingerprint)
            .ok_or(CryptoError::KeyNotFound)?;
        let s = e.secret.as_ref().ok_or(CryptoError::KeyNotFound)?;
        openpgp::armored_secret(s)
    }

    // --------------------------------------------------------------------------------------------
    // Lebenszeit eigener OpenPGP-Schlüssel (ADR 0023 §6)

    fn put_revocation_certificate(&self, fpr: &str, sig: &pgp::packet::Signature) -> Result<()> {
        write_atomic(
            &self.revocation_path(fpr),
            lifecycle::armored_revocation(sig)?.as_bytes(),
        )
    }

    /// Beim Import eines geheimen Schlüssels: Widerrufszertifikat anlegen, falls noch keins da
    /// ist und der Schlüssel nicht schon widerrufen ist.
    fn revocation_for_import(&self, open: &SignedSecretKey) -> Result<()> {
        let fpr = openpgp::fingerprint_hex(&open.primary_key);
        if self.revocation_path(&fpr).exists() || openpgp::revoked(&open.to_public_key()) {
            return Ok(());
        }
        let sig = lifecycle::revocation(open, RevocationReason::Unspecified, now_unix())?;
        self.put_revocation_certificate(&fpr, &sig)
    }

    /// Das bei Erzeugen bzw. Import abgelegte Widerrufszertifikat (ASCII-Armor).
    pub fn revocation_certificate(&self, key: &KeyRef) -> Result<String> {
        std::fs::read_to_string(self.revocation_path(&key.fingerprint))
            .map_err(|_| CryptoError::KeyNotFound)
    }

    /// Ändert einen eigenen Schlüssel: entsperrt eine Kopie im Speicher, wendet `f` an und
    /// übernimmt die neuen Signaturen in den geschützten Schlüssel.
    fn change_own(
        &mut self,
        key: &KeyRef,
        passphrase: &Secret,
        f: impl FnOnce(&mut SignedSecretKey) -> Result<()>,
    ) -> Result<KeyInfo> {
        if key.method != Method::OpenPgp {
            return Err(CryptoError::KeyNotFound);
        }
        let protected = self
            .pgp
            .get(&key.fingerprint)
            .and_then(|e| e.secret.clone())
            .ok_or(CryptoError::KeyNotFound)?;
        let mut open = protected.clone();
        openpgp::unlock_in_place(&mut open, &openpgp::password(passphrase))?;
        f(&mut open)?;
        let mut changed = protected;
        changed.details = open.details.clone();
        for (to, from) in changed.secret_subkeys.iter_mut().zip(&open.secret_subkeys) {
            to.signatures = from.signatures.clone();
        }
        drop(open);
        self.put_pgp_secret(changed)
    }

    /// **Gültigkeit verlängern …**: Ablauf `years` Jahre ab jetzt, für Primärschlüssel und
    /// Unterschlüssel.
    pub fn extend_openpgp(
        &mut self,
        key: &KeyRef,
        passphrase: &Secret,
        years: u32,
    ) -> Result<KeyInfo> {
        self.extend_openpgp_at(key, passphrase, years, now_unix())
    }

    pub(crate) fn extend_openpgp_at(
        &mut self,
        key: &KeyRef,
        passphrase: &Secret,
        years: u32,
        now: i64,
    ) -> Result<KeyInfo> {
        if !(1..=10).contains(&years) || self.is_revoked(key) {
            return Err(CryptoError::InvalidKey("cannot extend".into()));
        }
        let info = self.change_own(key, passphrase, |k| {
            lifecycle::set_expiry(k, lifecycle::expiry_after(now, years), now)
        })?;
        tracing::info!(key = %key.fingerprint, years, "Gültigkeit verlängert");
        Ok(info)
    }

    /// **Adresse hinzufügen**: neue User-ID `Name <email>` am eigenen Schlüssel.
    pub fn add_openpgp_user_id(
        &mut self,
        key: &KeyRef,
        passphrase: &Secret,
        name: &str,
        email: &str,
    ) -> Result<KeyInfo> {
        let email = email.trim();
        if !email.contains('@') || email.contains(['<', '>', '\r', '\n']) || self.is_revoked(key) {
            return Err(CryptoError::InvalidKey("invalid address".into()));
        }
        let name = name.trim().replace(['<', '>', '\r', '\n'], "");
        let has = self
            .pgp
            .get(&key.fingerprint)
            .is_some_and(|e| openpgp::emails(&e.public).contains(&email.to_ascii_lowercase()));
        if has {
            return Err(CryptoError::InvalidKey("address already on the key".into()));
        }
        let uid = if name.is_empty() {
            format!("<{email}>")
        } else {
            format!("{name} <{email}>")
        };
        let info = self.change_own(key, passphrase, |k| {
            lifecycle::add_user_id(k, &uid, now_unix())
        })?;
        tracing::info!(key = %key.fingerprint, email = %short(email), "Adresse zum Schlüssel hinzugefügt");
        Ok(info)
    }

    /// **Widerrufen …**: mit Passphrase eine neue Widerrufssignatur mit Grund, sonst das
    /// abgelegte Widerrufszertifikat (ohne Grund). Lässt sich nicht rückgängig machen.
    pub fn revoke_openpgp(
        &mut self,
        key: &KeyRef,
        passphrase: Option<&Secret>,
        reason: RevocationReason,
    ) -> Result<KeyInfo> {
        let info = match passphrase {
            Some(p) => self.change_own(key, p, |k| {
                let sig = lifecycle::revocation(k, reason, now_unix())?;
                lifecycle::apply_revocation(k, sig);
                Ok(())
            })?,
            None => {
                let sig = lifecycle::parse_revocation(&self.revocation_certificate(key)?)?;
                let mut secret = self
                    .pgp
                    .get(&key.fingerprint)
                    .and_then(|e| e.secret.clone())
                    .ok_or(CryptoError::KeyNotFound)?;
                lifecycle::apply_revocation(&mut secret, sig);
                if !openpgp::revoked(&secret.to_public_key()) {
                    return Err(CryptoError::InvalidKey("revocation does not match".into()));
                }
                self.put_pgp_secret(secret)?
            }
        };
        tracing::info!(key = %key.fingerprint, ?reason, "Schlüssel widerrufen");
        Ok(info)
    }

    fn is_revoked(&self, key: &KeyRef) -> bool {
        self.pgp
            .get(&key.fingerprint)
            .is_some_and(|e| openpgp::revoked(&e.public))
    }

    // --------------------------------------------------------------------------------------------
    // Veröffentlichen (ADR 0023 §5)

    /// Veröffentlichungen eines eigenen Schlüssels.
    pub fn publications(&self, key: &KeyRef) -> Vec<Publication> {
        self.state
            .publications
            .iter()
            .filter(|p| p.fingerprint == key.fingerprint)
            .cloned()
            .collect()
    }

    /// Ziele, an die der Schlüssel schon ging (für das automatische Aktualisieren).
    pub fn publication_targets(&self, key: &KeyRef) -> Vec<PublishTarget> {
        let mut out: Vec<PublishTarget> = self
            .publications(key)
            .into_iter()
            .map(|p| p.target)
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Hält den Stand einer Veröffentlichung fest (ersetzt den bisherigen für Ziel und Adresse).
    pub fn set_publication(
        &mut self,
        key: &KeyRef,
        target: PublishTarget,
        email: &str,
        state: PublishState,
    ) -> Result<()> {
        self.put_publication(key, target, email, state, None)
    }

    /// Beim Web Key Service eingereicht: wartet auf die Bestätigungsanfrage von `submission`.
    pub fn set_wks_submitted(&mut self, key: &KeyRef, email: &str, submission: &str) -> Result<()> {
        self.put_publication(
            key,
            PublishTarget::Wks,
            email,
            PublishState::Pending,
            Some(submission),
        )
    }

    fn put_publication(
        &mut self,
        key: &KeyRef,
        target: PublishTarget,
        email: &str,
        state: PublishState,
        via: Option<&str>,
    ) -> Result<()> {
        if !self
            .pgp
            .get(&key.fingerprint)
            .is_some_and(|e| e.secret.is_some())
        {
            return Err(CryptoError::NoOwnKey);
        }
        let email = email.trim().to_ascii_lowercase();
        let same = |p: &Publication| {
            p.fingerprint == key.fingerprint && p.target == target && p.email == email
        };
        let old_via = self
            .state
            .publications
            .iter()
            .find(|p| same(p))
            .map(|p| p.via.clone())
            .unwrap_or_default();
        self.state.publications.retain(|p| !same(p));
        self.state.publications.push(Publication {
            fingerprint: key.fingerprint.clone(),
            target,
            email,
            state,
            via: via
                .map(|v| v.trim().to_ascii_lowercase())
                .unwrap_or(old_via),
            updated: now_unix(),
        });
        self.save_state()
    }

    /// Eigener Schlüssel, der für `email` auf eine Bestätigung bei `target` wartet.
    /// Alle eigenen Schlüssel, deren Veröffentlichung bei `target` für `email` auf die
    /// Bestätigung wartet.
    pub fn pending_publications(&self, target: PublishTarget, email: &str) -> Vec<KeyRef> {
        let email = email.trim().to_ascii_lowercase();
        self.state
            .publications
            .iter()
            .filter(|p| p.target == target && p.email == email && p.state == PublishState::Pending)
            .map(|p| KeyRef::openpgp(p.fingerprint.clone()))
            .collect()
    }

    pub fn pending_publication(&self, target: PublishTarget, email: &str) -> Option<KeyRef> {
        let email = email.trim().to_ascii_lowercase();
        self.state
            .publications
            .iter()
            .find(|p| p.target == target && p.email == email && p.state == PublishState::Pending)
            .map(|p| KeyRef::openpgp(p.fingerprint.clone()))
    }

    /// Passt eine Bestätigungsanfrage eines Web Key Service zu einer eigenen Einreichung
    /// (gleiche Adresse, gleiche Submission-Adresse, gleicher Schlüssel)?
    pub fn pending_wks(&self, request: &crate::wks::WksRequest) -> Option<KeyRef> {
        self.state
            .publications
            .iter()
            .find(|p| {
                p.target == PublishTarget::Wks
                    && p.state == PublishState::Pending
                    && p.email == request.address
                    && p.via == request.sender
                    && (request.fingerprint.is_empty() || request.fingerprint == p.fingerprint)
            })
            .map(|p| KeyRef::openpgp(p.fingerprint.clone()))
    }

    /// Öffentlicher Schlüssel zum Hochladen: bereinigt, nur mit den User-IDs für `emails`
    /// (leer: alle).
    pub fn publishable_key(&self, key: &KeyRef, emails: &[String]) -> Result<String> {
        let e = self
            .pgp
            .get(&key.fingerprint)
            .filter(|e| e.secret.is_some())
            .ok_or(CryptoError::NoOwnKey)?;
        let public = openpgp::clean(&e.public);
        let public = match emails {
            [one] if !openpgp::revoked(&public) => openpgp::minimize(&public, one, now_unix())
                .ok_or_else(|| CryptoError::InvalidKey("no usable key for this address".into()))?,
            _ => public,
        };
        openpgp::armored_public(&public)
    }

    /// **WKD-Dateien exportieren**: je Adresse `hu/<hash>` und `policy` für die erweiterte und
    /// die direkte Methode (siehe [`crate::publish`]). Der Schlüssel enthält nur die User-ID der
    /// jeweiligen Adresse.
    pub fn wkd_files(&self, key: &KeyRef) -> Result<Vec<WkdFile>> {
        let e = self
            .pgp
            .get(&key.fingerprint)
            .filter(|e| e.secret.is_some())
            .ok_or(CryptoError::NoOwnKey)?;
        let now = now_unix();
        let public = openpgp::clean(&e.public);
        let mut out = Vec::new();
        for email in openpgp::emails(&public) {
            let Some(paths) = crate::publish::wkd_paths(&email) else {
                continue;
            };
            let data = match openpgp::minimize(&public, &email, now) {
                Some(min) => openpgp::binary_public(&min)?,
                None => openpgp::binary_public(&public)?,
            };
            for (hu, policy) in paths {
                out.push(WkdFile {
                    path: hu,
                    data: data.clone(),
                });
                if !out.iter().any(|f| f.path == policy) {
                    out.push(WkdFile {
                        path: policy,
                        data: Vec::new(),
                    });
                }
            }
        }
        if out.is_empty() {
            return Err(CryptoError::InvalidKey("no address".into()));
        }
        Ok(out)
    }

    // --------------------------------------------------------------------------------------------
    // Autocrypt Setup Message (ADR 0023 §6)

    /// **Auf anderes Gerät übertragen …**: der geheime Schlüssel, verschlüsselt mit einem neuen
    /// Setup-Code. Ergebnis: (Code, Inhalt für [`crate::wks::setup_mail`]).
    pub fn setup_message(
        &self,
        key: &KeyRef,
        passphrase: &Secret,
        prefer_encrypt: bool,
    ) -> Result<(zeroize::Zeroizing<String>, String)> {
        let unlocked = self.unlock(key, passphrase)?;
        let Unlocked::OpenPgp(open) = &unlocked.inner else {
            return Err(CryptoError::KeyNotFound);
        };
        let code = crate::wks::setup_code();
        let payload = crate::wks::seal_setup(open, &code, prefer_encrypt)?;
        tracing::info!(key = %key.fingerprint, "Setup Message erzeugt");
        Ok((code, payload))
    }

    /// **Schlüssel einrichten**: öffnet eine Setup Message mit dem Setup-Code und legt den
    /// geheimen Schlüssel mit `new` geschützt ab. Falscher Code → [`CryptoError::WrongPassphrase`].
    pub fn import_setup_message(
        &mut self,
        payload: &str,
        code: &str,
        new: &Secret,
    ) -> Result<KeyInfo> {
        let code = crate::wks::normalize_setup_code(code).ok_or(CryptoError::WrongPassphrase)?;
        let mut secret = crate::wks::open_setup(payload, &code)?;
        if openpgp::is_protected(&secret) {
            return Err(CryptoError::InvalidKey(
                "protected key in setup message".into(),
            ));
        }
        self.revocation_for_import(&secret)?;
        openpgp::protect(
            &mut secret,
            &pgp::types::Password::empty(),
            new,
            self.strength,
        )?;
        let info = self.put_pgp_secret(secret)?;
        tracing::info!(key = %info.key.fingerprint, "Schlüssel aus Setup Message eingerichtet");
        Ok(info)
    }

    /// Öffentlicher Schlüssel binär (für Autocrypt).
    pub fn export_openpgp_binary(&self, key: &KeyRef) -> Result<Vec<u8>> {
        let e = self
            .pgp
            .get(&key.fingerprint)
            .ok_or(CryptoError::KeyNotFound)?;
        openpgp::binary_public(&e.public)
    }

    // --------------------------------------------------------------------------------------------
    // Schlüssel aus Mails: Angebote (ADR 0023)

    /// Ein Schlüssel kam in einer Mail für `email` mit (Autocrypt, Gossip, Anhang). Je nach
    /// `policy` wird er angeboten, gleich angenommen oder verworfen; ein angenommener Schlüssel
    /// mit gleichem Fingerprint wird immer aktualisiert. Ein *anderer* Schlüssel für eine Adresse
    /// mit angenommenem Schlüssel wird nur angeboten (nie still ersetzt), aus Gossip gar nicht.
    /// Eigene Schlüssel ändert nichts von außen.
    pub fn receive_key(
        &mut self,
        email: &str,
        data: &[u8],
        source: KeySource,
        message_id: Option<&str>,
        policy: KeyOffers,
    ) -> Result<Received> {
        let keys = self.parse_for(email, data)?;
        let r = self.receive_parsed(email, keys, source, message_id, policy)?;
        self.save_state()?;
        Ok(r)
    }

    /// Schlüssel mit User-ID für `email`, aufgeräumt (siehe [`openpgp::clean`]).
    fn parse_for(&self, email: &str, data: &[u8]) -> Result<Vec<SignedPublicKey>> {
        if data.len() > MAX_KEY_SIZE {
            return Err(CryptoError::InvalidKey("key too large".into()));
        }
        Ok(openpgp::parse_keys(data)?
            .into_iter()
            .map(|k| match k {
                PublicOrSecret::Public(p) => p,
                PublicOrSecret::Secret(s) => s.to_public_key(),
            })
            .filter_map(|k| openpgp::only_email(&openpgp::clean(&k), email))
            .collect())
    }

    fn receive_parsed(
        &mut self,
        email: &str,
        keys: Vec<SignedPublicKey>,
        source: KeySource,
        message_id: Option<&str>,
        policy: KeyOffers,
    ) -> Result<Received> {
        let email = email.trim().to_ascii_lowercase();
        let now = now_unix();
        for public in keys {
            let fpr = openpgp::fingerprint_hex(&public.primary_key);
            if self.has_secret(&KeyRef::openpgp(fpr.clone())) {
                continue;
            }
            let accepted = self.tofu(&email).map(|r| r.fingerprint.clone());
            if accepted.as_deref() == Some(fpr.as_str()) {
                self.put_pgp_public(public)?;
                return Ok(Received::Updated);
            }
            if policy == KeyOffers::Never || self.is_rejected(&email, &fpr) {
                continue;
            }
            if accepted.is_some() && source == KeySource::Gossip {
                continue;
            }
            self.put_pgp_public(public)?;
            if accepted.is_none() && policy == KeyOffers::Accept {
                self.put_tofu(TofuRecord {
                    email: email.clone(),
                    fingerprint: fpr,
                    first_seen: now,
                    first_message: message_id.map(str::to_owned),
                    verified: false,
                    source,
                });
                return Ok(Received::Accepted);
            }
            self.state.offers.retain(|o| o.email != email);
            self.state.offers.push(Offer {
                email: email.clone(),
                fingerprint: fpr,
                source,
                seen: now,
                message_id: message_id.map(str::to_owned),
            });
            tracing::debug!(email = %short(&email), ?source, "Schlüssel angeboten");
            return Ok(Received::Offered);
        }
        Ok(Received::Nothing)
    }

    /// Wertet eine `Autocrypt:`-Kopfzeile aus: merkt sich den Autocrypt-Zustand der Adresse
    /// (`date`: Datum der Mail, Unix-Sekunden; ältere Mails ändern ihn nicht) und behandelt den
    /// Schlüssel wie [`KeyStore::receive_key`].
    pub fn receive_autocrypt(
        &mut self,
        header: &Autocrypt,
        message_id: Option<&str>,
        date: i64,
        policy: KeyOffers,
    ) -> Result<Received> {
        if header.keydata.len() > MAX_HEADER_KEY_SIZE {
            return Err(CryptoError::InvalidKey("Autocrypt key too large".into()));
        }
        let keys = self.parse_for(&header.addr, &header.keydata)?;
        if let Some(k) = keys.first() {
            let fpr = openpgp::fingerprint_hex(&k.primary_key);
            let newer = self.peer(&header.addr).is_none_or(|p| p.timestamp <= date);
            if newer {
                self.state.peers.retain(|p| p.email != header.addr);
                self.state.peers.push(Peer {
                    email: header.addr.clone(),
                    fingerprint: fpr,
                    prefer_encrypt: header.prefer_encrypt,
                    timestamp: date,
                });
            }
        }
        let r =
            self.receive_parsed(&header.addr, keys, KeySource::Autocrypt, message_id, policy)?;
        self.save_state()?;
        Ok(r)
    }

    /// Autocrypt-Zustand einer Adresse.
    pub fn peer(&self, email: &str) -> Option<&Peer> {
        let email = email.trim().to_ascii_lowercase();
        self.state.peers.iter().find(|p| p.email == email)
    }

    /// Will die Adresse verschlüsselt (`prefer-encrypt=mutual`, mit dem angenommenen Schlüssel)?
    pub fn prefers_encryption(&self, email: &str) -> bool {
        match (self.peer(email), self.tofu(email)) {
            (Some(p), Some(r)) => p.prefer_encrypt && p.fingerprint == r.fingerprint,
            _ => false,
        }
    }

    /// Angebotene Schlüssel, neueste zuerst.
    pub fn offers(&self) -> Vec<Offer> {
        let mut out = self.state.offers.clone();
        out.sort_by_key(|o| std::cmp::Reverse(o.seen));
        out
    }

    /// Das Angebot für eine Adresse.
    pub fn offer_for(&self, email: &str) -> Option<&Offer> {
        let email = email.trim().to_ascii_lowercase();
        self.state.offers.iter().find(|o| o.email == email)
    }

    /// Übernimmt einen angebotenen Schlüssel für die Adresse (ersetzt einen bisherigen
    /// angenommenen). Die Mail, mit der er kam, gilt danach nicht mehr als „neu“.
    pub fn accept_offer(&mut self, email: &str, fingerprint: &str) -> Result<()> {
        let email = email.trim().to_ascii_lowercase();
        if !self.pgp.contains_key(fingerprint) {
            return Err(CryptoError::KeyNotFound);
        }
        let source = self
            .state
            .offers
            .iter()
            .chain(&self.state.rejected)
            .find(|o| o.email == email && o.fingerprint == fingerprint)
            .map_or(KeySource::Import, |o| o.source);
        self.state.offers.retain(|o| o.email != email);
        self.state
            .rejected
            .retain(|o| o.email != email || o.fingerprint != fingerprint);
        self.put_tofu(TofuRecord {
            email,
            fingerprint: fingerprint.to_owned(),
            first_seen: now_unix(),
            first_message: None,
            verified: false,
            source,
        });
        self.save_state()
    }

    /// **Nicht übernehmen**: Das Angebot verschwindet und kommt für diesen Schlüssel nicht wieder.
    pub fn reject_offer(&mut self, email: &str, fingerprint: &str) -> Result<()> {
        let email = email.trim().to_ascii_lowercase();
        let Some(pos) = self
            .state
            .offers
            .iter()
            .position(|o| o.email == email && o.fingerprint == fingerprint)
        else {
            return Err(CryptoError::KeyNotFound);
        };
        let offer = self.state.offers.remove(pos);
        self.state.rejected.push(offer);
        self.save_state()
    }

    /// **Rückgängig** nach [`KeyStore::reject_offer`].
    pub fn restore_offer(&mut self, email: &str, fingerprint: &str) -> Result<()> {
        let email = email.trim().to_ascii_lowercase();
        let Some(pos) = self
            .state
            .rejected
            .iter()
            .position(|o| o.email == email && o.fingerprint == fingerprint)
        else {
            return Err(CryptoError::KeyNotFound);
        };
        let offer = self.state.rejected.remove(pos);
        self.state.offers.retain(|o| o.email != email);
        self.state.offers.push(offer);
        self.save_state()
    }

    /// Liegt der Schlüssel nur als Angebot (oder abgelehnt) vor – kein eigener, für keine Adresse
    /// angenommen? Solche Schlüssel zeigt die Seite **Schlüssel & Zertifikate** nicht unter
    /// „Schlüssel anderer“.
    pub fn is_offered_only(&self, key: &KeyRef) -> bool {
        key.method == Method::OpenPgp
            && !self.has_secret(key)
            && !self
                .state
                .tofu
                .iter()
                .any(|r| r.fingerprint == key.fingerprint)
            && self
                .state
                .offers
                .iter()
                .chain(&self.state.rejected)
                .any(|o| o.fingerprint == key.fingerprint)
    }

    // --------------------------------------------------------------------------------------------
    // Schlüssel in ausgehenden Mails (ADR 0023)

    /// `Autocrypt:` für eine ausgehende Mail von `addr` mit dem eigenen Schlüssel `own`
    /// (verkleinert, siehe [`openpgp::minimize`]).
    pub fn autocrypt_for(
        &self,
        own: &KeyRef,
        addr: &str,
        prefer_encrypt: bool,
    ) -> Result<Autocrypt> {
        let e = self
            .pgp
            .get(&own.fingerprint)
            .filter(|e| e.secret.is_some() && !openpgp::revoked(&e.public))
            .ok_or(CryptoError::NoOwnKey)?;
        let min = openpgp::minimize(&e.public, addr, now_unix())
            .ok_or_else(|| CryptoError::InvalidKey("no usable key for this address".into()))?;
        Ok(Autocrypt {
            addr: addr.trim().to_ascii_lowercase(),
            prefer_encrypt,
            keydata: openpgp::binary_public(&min)?,
        })
    }

    /// `Autocrypt-Gossip:` für einen Empfänger mit angenommenem Schlüssel.
    pub fn gossip_for(&self, addr: &str) -> Option<Autocrypt> {
        let info = self.find_for(Method::OpenPgp, addr)?;
        let public = self.pgp_public(&info.key.fingerprint)?;
        let min = openpgp::minimize(public, addr, now_unix())?;
        Some(Autocrypt {
            addr: addr.trim().to_ascii_lowercase(),
            prefer_encrypt: false,
            keydata: openpgp::binary_public(&min).ok()?,
        })
    }

    /// Key-ID des Primärschlüssels (16 Hex-Zeichen), etwa für den Dateinamen des angehängten
    /// Schlüssels (`OpenPGP_0x….asc`).
    pub fn openpgp_key_id(&self, key: &KeyRef) -> Option<String> {
        self.pgp
            .get(&key.fingerprint)
            .map(|e| openpgp::primary_key_id(&e.public))
    }

    // --------------------------------------------------------------------------------------------
    // Treffer aus Schlüsselverzeichnissen (ADR 0023 §4)

    /// Taugt der Schlüssel nicht mehr (widerrufen, abgelaufen, kann nicht verschlüsseln, fehlt)?
    fn is_stale(&self, fingerprint: &str, now: i64) -> bool {
        self.pgp
            .get(fingerprint)
            .map(|e| self.pgp_info(e, now))
            .is_none_or(|k| k.revoked || k.expired_at(now) || !k.can_encrypt)
    }

    /// Treffer einer Suche nach Adresse (WKD, DANE, keys.openpgp.org, keys.mailvelope.com): Das
    /// Verzeichnis bestätigt die Adresse, der Schlüssel gilt sofort als angenommen. Er behält nur
    /// die User-ID dieser Adresse. Hat die Adresse schon einen anderen, noch tauglichen
    /// Schlüssel, wird der neue nur angeboten; abgelehnte Schlüssel bleiben abgelehnt.
    pub fn import_by_address(
        &mut self,
        email: &str,
        data: &[u8],
        directory: KeyDirectory,
    ) -> Result<Received> {
        let email = email.trim().to_ascii_lowercase();
        let source = KeySource::from(directory);
        let now = now_unix();
        let keys = self.parse_for(&email, data)?;
        let mut result = Received::Nothing;
        for public in keys {
            let fpr = openpgp::fingerprint_hex(&public.primary_key);
            if self.has_secret(&KeyRef::openpgp(fpr.clone())) {
                continue;
            }
            let accepted = self.tofu(&email).map(|r| r.fingerprint.clone());
            if accepted.as_deref() == Some(fpr.as_str()) {
                self.put_pgp_public(public)?;
                result = Received::Updated;
                break;
            }
            if self.is_rejected(&email, &fpr) {
                continue;
            }
            self.put_pgp_public(public)?;
            match accepted {
                Some(old) if !self.is_stale(&old, now) => {
                    self.state.offers.retain(|o| o.email != email);
                    self.state.offers.push(Offer {
                        email: email.clone(),
                        fingerprint: fpr,
                        source,
                        seen: now,
                        message_id: None,
                    });
                    result = Received::Offered;
                }
                _ => {
                    self.put_tofu(TofuRecord {
                        email: email.clone(),
                        fingerprint: fpr,
                        first_seen: now,
                        first_message: None,
                        verified: false,
                        source,
                    });
                    result = Received::Accepted;
                }
            }
            break;
        }
        tracing::debug!(email = %short(&email), ?directory, ?result, "Treffer nach Adresse");
        self.save_state()?;
        Ok(result)
    }

    /// Treffer einer Suche nach Fingerabdruck (keys.openpgp.org, HKP): gilt nur, wenn er einen
    /// Primär- oder Unterschlüssel mit genau diesem Fingerabdruck enthält (sonst Fehler, nichts
    /// gespeichert). Ein bekannter Schlüssel wird aktualisiert; ein neuer für jede Adresse aus
    /// `emails` angeboten, für die er eine User-ID hat – nie angenommen.
    pub fn import_by_fingerprint(
        &mut self,
        fingerprint: &str,
        emails: &[String],
        data: &[u8],
        directory: KeyDirectory,
    ) -> Result<Received> {
        let want: String = fingerprint
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        if data.len() > MAX_KEY_SIZE {
            return Err(CryptoError::InvalidKey("key too large".into()));
        }
        let public = openpgp::parse_keys(data)?
            .into_iter()
            .map(|k| match k {
                PublicOrSecret::Public(p) => p,
                PublicOrSecret::Secret(s) => s.to_public_key(),
            })
            .find(|k| openpgp::has_fingerprint(k, &want))
            .ok_or_else(|| CryptoError::InvalidKey("fingerprint mismatch".into()))?;
        let public = openpgp::clean(&public);
        // Gespeichert und angeboten wird der Primärschlüssel.
        let want = openpgp::fingerprint_hex(&public.primary_key);
        if self.has_secret(&KeyRef::openpgp(want.clone())) {
            return Ok(Received::Nothing);
        }
        if self.pgp.contains_key(&want) {
            self.put_pgp_public(public)?;
            self.save_state()?;
            return Ok(Received::Updated);
        }
        let source = KeySource::from(directory);
        let now = now_unix();
        let mut result = Received::Nothing;
        for email in emails {
            let email = email.trim().to_ascii_lowercase();
            if self.is_rejected(&email, &want)
                || self.tofu(&email).is_some_and(|r| r.fingerprint == want)
            {
                continue;
            }
            let Some(only) = openpgp::only_email(&public, &email) else {
                continue;
            };
            self.put_pgp_public(only)?;
            self.state.offers.retain(|o| o.email != email);
            self.state.offers.push(Offer {
                email: email.clone(),
                fingerprint: want.clone(),
                source,
                seen: now,
                message_id: None,
            });
            result = Received::Offered;
        }
        tracing::debug!(?directory, ?result, "Treffer nach Fingerabdruck");
        self.save_state()?;
        Ok(result)
    }

    /// Angenommene fremde Schlüssel mit ihrem nächsten Termin fürs Aktualisieren (eigene,
    /// widerrufene und nur angebotene nicht). Schlüssel ohne Termin bekommen einen, gestreut mit
    /// `spread` (Zufallszahlen aus `[0, 1)`).
    pub fn refresh_candidates(
        &mut self,
        now: i64,
        spread: &mut dyn FnMut() -> f64,
    ) -> Result<Vec<Candidate>> {
        let mut out: Vec<Candidate> = Vec::new();
        for r in &self.state.tofu {
            let Some(e) = self.pgp.get(&r.fingerprint) else {
                continue;
            };
            if e.secret.is_some() || self.pgp_info(e, now).revoked {
                continue;
            }
            let via_wkd = r.source == KeySource::Wkd;
            match out.iter_mut().find(|c| c.fingerprint == r.fingerprint) {
                Some(c) => {
                    if via_wkd && !c.via_wkd {
                        c.via_wkd = true;
                        c.email = r.email.clone();
                    }
                }
                None => out.push(Candidate {
                    fingerprint: r.fingerprint.clone(),
                    email: r.email.clone(),
                    via_wkd,
                    due: 0,
                }),
            }
        }
        let before = self.state.refresh.clone();
        self.state
            .refresh
            .retain(|fpr, _| out.iter().any(|c| &c.fingerprint == fpr));
        for c in &mut out {
            c.due = *self
                .state
                .refresh
                .entry(c.fingerprint.clone())
                .or_insert_with(|| keyrefresh::next_due(now, spread()));
        }
        if self.state.refresh != before {
            self.save_state()?;
        }
        Ok(out)
    }

    /// Der Schlüssel wurde abgerufen (mit oder ohne Ergebnis): nächster Termin.
    pub fn refreshed(&mut self, fingerprint: &str, now: i64, spread: f64) -> Result<()> {
        self.state
            .refresh
            .insert(fingerprint.to_owned(), keyrefresh::next_due(now, spread));
        self.save_state()
    }

    // --------------------------------------------------------------------------------------------
    // S/MIME

    /// Importiert eine PKCS#12-Datei (Zertifikat, privater Schlüssel, Kette). Der private
    /// Schlüssel wird mit `new_passphrase` verschlüsselt abgelegt.
    pub fn import_pkcs12(
        &mut self,
        data: &[u8],
        password: &Secret,
        new_passphrase: &Secret,
    ) -> Result<KeyInfo> {
        let p12 = pkcs::parse(data, password.expose())?;
        let pem = pkcs::encrypt_private_key(&p12.key, new_passphrase, self.strength)?;
        for c in p12.chain {
            self.put_cert(c, None)?;
        }
        let fpr = p12.cert.fingerprint();
        self.put_cert(p12.cert, Some(pem))?;
        tracing::info!(key = %fpr, "S/MIME-Zertifikat mit Schlüssel importiert");
        self.get(&KeyRef::smime(fpr))
            .ok_or(CryptoError::KeyNotFound)
    }

    /// Importiert ein eigenes Zertifikat mit unverschlüsseltem privatem Schlüssel (PEM, PKCS#8
    /// oder PKCS#1), z. B. aus `openssl`. Abgelegt wird der Schlüssel verschlüsselt.
    pub fn import_smime_key_pem(
        &mut self,
        cert_pem: &[u8],
        key_pem: &str,
        new_passphrase: &Secret,
    ) -> Result<KeyInfo> {
        let key = pkcs::parse_plain_private_key(key_pem)?;
        let mut certs = Cert::parse_many(cert_pem)?;
        let pos = certs
            .iter()
            .position(|c| crate::smime::key_matches_cert(&key, c))
            .ok_or_else(|| CryptoError::InvalidKey("certificate does not match key".into()))?;
        let cert = certs.remove(pos);
        let pem = pkcs::encrypt_private_key(&key, new_passphrase, self.strength)?;
        for c in certs {
            self.put_cert(c, None)?;
        }
        let fpr = cert.fingerprint();
        self.put_cert(cert, Some(pem))?;
        self.get(&KeyRef::smime(fpr))
            .ok_or(CryptoError::KeyNotFound)
    }

    /// Importiert Zertifikate (PEM, auch mehrere, oder DER).
    pub fn import_certificates(&mut self, data: &[u8]) -> Result<Vec<KeyInfo>> {
        let certs = Cert::parse_many(data)?;
        let mut out = Vec::new();
        for c in certs {
            let fpr = c.fingerprint();
            self.put_cert(c, None)?;
            if let Some(info) = self.get(&KeyRef::smime(fpr)) {
                out.push(info);
            }
        }
        Ok(out)
    }

    /// Übernimmt ein Zertifikat aus einer gültig signierten Mail (für spätere Verschlüsselung).
    pub(crate) fn remember_cert(&mut self, cert: &Cert) -> Result<()> {
        if self.certs.contains_key(&cert.fingerprint()) || cert.emails().is_empty() {
            return Ok(());
        }
        self.put_cert(cert.clone(), None)
    }

    fn put_cert(&mut self, cert: Cert, key: Option<String>) -> Result<()> {
        let fpr = cert.fingerprint();
        write_atomic(&self.cert_path(&fpr, false), cert.to_pem()?.as_bytes())?;
        let key = match key {
            Some(pem) => {
                write_atomic(&self.cert_path(&fpr, true), pem.as_bytes())?;
                Some(pem)
            }
            None => self.certs.remove(&fpr).and_then(|e| e.key),
        };
        self.certs.insert(fpr, CertEntry { cert, key });
        Ok(())
    }

    pub fn export_certificate(&self, key: &KeyRef) -> Result<String> {
        self.certs
            .get(&key.fingerprint)
            .ok_or(CryptoError::KeyNotFound)?
            .cert
            .to_pem()
    }

    // --------------------------------------------------------------------------------------------
    // Entsperren

    /// Entsperrt einen eigenen Schlüssel (nur im Speicher).
    pub fn unlock(&self, key: &KeyRef, passphrase: &Secret) -> Result<UnlockedKey> {
        match key.method {
            Method::OpenPgp => {
                let e = self
                    .pgp
                    .get(&key.fingerprint)
                    .ok_or(CryptoError::KeyNotFound)?;
                let mut secret = e.secret.clone().ok_or(CryptoError::KeyNotFound)?;
                openpgp::unlock_in_place(&mut secret, &openpgp::password(passphrase))?;
                Ok(UnlockedKey {
                    info: self.pgp_info(e, now_unix()),
                    inner: Unlocked::OpenPgp(Box::new(secret)),
                })
            }
            Method::Smime => {
                let e = self
                    .certs
                    .get(&key.fingerprint)
                    .ok_or(CryptoError::KeyNotFound)?;
                let pem = e.key.as_ref().ok_or(CryptoError::KeyNotFound)?;
                let private = pkcs::decrypt_private_key(pem, passphrase)?;
                let chain = trust::chain_for(&e.cert, &self.certs());
                Ok(UnlockedKey {
                    info: self.cert_info(e),
                    inner: Unlocked::Smime {
                        key: Box::new(private),
                        cert: Box::new(e.cert.clone()),
                        chain,
                    },
                })
            }
        }
    }

    /// Entsperrt mit einer Passphrase aus `source` (z. B. dem Schlüsselbund). `Ok(None)`: die
    /// Quelle kennt keine.
    pub fn unlock_with(
        &self,
        key: &KeyRef,
        source: &dyn PassphraseSource,
    ) -> Result<Option<UnlockedKey>> {
        match source.passphrase(key) {
            Some(p) => self.unlock(key, &p).map(Some),
            None => Ok(None),
        }
    }

    /// Ändert die Passphrase eines eigenen Schlüssels.
    pub fn change_passphrase(&mut self, key: &KeyRef, old: &Secret, new: &Secret) -> Result<()> {
        if new.expose().is_empty() {
            return Err(CryptoError::EmptyPassphrase);
        }
        match key.method {
            Method::OpenPgp => {
                let e = self
                    .pgp
                    .get(&key.fingerprint)
                    .ok_or(CryptoError::KeyNotFound)?;
                let mut secret = e.secret.clone().ok_or(CryptoError::KeyNotFound)?;
                openpgp::protect(&mut secret, &openpgp::password(old), new, self.strength)?;
                self.put_pgp_secret(secret)?;
            }
            Method::Smime => {
                let e = self
                    .certs
                    .get(&key.fingerprint)
                    .ok_or(CryptoError::KeyNotFound)?;
                let pem = e.key.as_ref().ok_or(CryptoError::KeyNotFound)?;
                let private = pkcs::decrypt_private_key(pem, old)?;
                let pem = pkcs::encrypt_private_key(&private, new, self.strength)?;
                let cert = e.cert.clone();
                self.put_cert(cert, Some(pem))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "franko-crypto-{name}-{}-{}",
            std::process::id(),
            now_unix()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn generate_persist_unlock_delete() {
        let dir = temp_dir("store");
        let pw = Secret::new("geheim");
        let fpr;
        {
            let mut store = KeyStore::open_with(&dir, KdfStrength::Weak).unwrap();
            let info = store
                .generate_openpgp("Anna", "Anna@Example.org", &pw)
                .unwrap();
            fpr = info.key.clone();
            assert!(info.has_secret);
            assert_eq!(
                store.tofu("anna@example.org").unwrap().source,
                KeySource::Own
            );
        }
        // Auf der Platte nur geschützt.
        let sec = std::fs::read_to_string(
            dir.join("openpgp")
                .join(format!("{}.sec.asc", fpr.fingerprint)),
        )
        .unwrap();
        assert!(sec.contains("BEGIN PGP PRIVATE KEY BLOCK"));
        let store = KeyStore::open_with(&dir, KdfStrength::Weak).unwrap();
        assert_eq!(store.own_keys().len(), 1);
        assert!(
            store
                .find_for(Method::OpenPgp, "anna@example.org")
                .is_some()
        );
        assert_eq!(
            store.missing_for(Method::OpenPgp, &["anna@example.org", "bob@example.org"]),
            vec!["bob@example.org"]
        );
        assert!(matches!(
            store.unlock(&fpr, &Secret::new("falsch")),
            Err(CryptoError::WrongPassphrase)
        ));
        let unlocked = store.unlock(&fpr, &pw).unwrap();
        assert_eq!(unlocked.key_ref(), &fpr);
        assert!(!format!("{unlocked:?}").contains("geheim"));

        struct Source;
        impl PassphraseSource for Source {
            fn passphrase(&self, _: &KeyRef) -> Option<Secret> {
                Some(Secret::new("geheim"))
            }
        }
        assert!(store.unlock_with(&fpr, &Source).unwrap().is_some());

        let mut store = store;
        store
            .change_passphrase(&fpr, &pw, &Secret::new("neu"))
            .unwrap();
        assert!(store.unlock(&fpr, &Secret::new("neu")).is_ok());
        assert!(store.unlock(&fpr, &pw).is_err());
        store.delete(&fpr).unwrap();
        assert!(store.list().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn generated_passphrases_differ() {
        let a = generate_passphrase();
        let b = generate_passphrase();
        assert_eq!(a.expose().len(), 32);
        assert_ne!(a.expose(), b.expose());
    }
}
