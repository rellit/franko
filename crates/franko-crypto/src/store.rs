//! Schlüsselablage: eigene und fremde Schlüssel und Zertifikate in einem Ordner, dazu die
//! Trust-on-first-use-Einträge und ausdrücklich vertraute Zertifikate.
//!
//! ```text
//! <ordner>/openpgp/<FPR>.pub.asc   öffentlicher Schlüssel (ASCII-Armor)
//! <ordner>/openpgp/<FPR>.sec.asc   eigener geheimer Schlüssel, S2K-geschützt (AES-256)
//! <ordner>/smime/<SHA256>.crt      Zertifikat (PEM)
//! <ordner>/smime/<SHA256>.key      eigener privater Schlüssel, verschlüsseltes PKCS#8
//! <ordner>/state.toml              TOFU-Einträge, vertraute Zertifikate
//! ```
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
use crate::openpgp::{self, KdfStrength};
use crate::pkcs;
use crate::smime::Cert;
use crate::trust;
use crate::types::{KeyInfo, KeyRef, Method};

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
}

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
    /// widerrufen). Bei OpenPGP gewinnt der Schlüssel aus dem TOFU-Eintrag, sonst der neueste.
    pub fn find_for(&self, method: Method, email: &str) -> Option<KeyInfo> {
        self.find_for_at(method, email, now_unix())
    }

    pub(crate) fn find_for_at(&self, method: Method, email: &str, now: i64) -> Option<KeyInfo> {
        let email = email.trim().to_ascii_lowercase();
        match method {
            Method::OpenPgp => {
                let candidates: Vec<KeyInfo> = self
                    .pgp
                    .values()
                    .map(|e| self.pgp_info(e, now))
                    .filter(|k| {
                        k.has_email(&email) && k.can_encrypt && !k.revoked && !k.expired_at(now)
                    })
                    .collect();
                if let Some(r) = self.tofu(&email)
                    && let Some(k) = candidates
                        .iter()
                        .find(|k| k.key.fingerprint == r.fingerprint)
                {
                    return Some(k.clone());
                }
                candidates.into_iter().max_by_key(|k| k.created)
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
                self.state.tofu.retain(|r| r.fingerprint != *fpr);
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
        self.state.tofu.push(record);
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
        let key = openpgp::generate(name, email, passphrase, self.strength)?;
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
        let keys = openpgp::parse_keys(data)?;
        let mut out = Vec::new();
        let now = now_unix();
        for k in keys {
            let public = match k {
                PublicOrSecret::Public(p) => p,
                PublicOrSecret::Secret(s) => s.to_public_key(),
            };
            let info = self.put_pgp_public(public)?;
            // Bewusst importiert: bekannt (grün). Aus Mails: neu bis zur nächsten Mail.
            for email in &info.emails {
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

    /// Öffentlicher Schlüssel binär (für Autocrypt).
    pub fn export_openpgp_binary(&self, key: &KeyRef) -> Result<Vec<u8>> {
        let e = self
            .pgp
            .get(&key.fingerprint)
            .ok_or(CryptoError::KeyNotFound)?;
        openpgp::binary_public(&e.public)
    }

    /// Übernimmt den Schlüssel aus einer Autocrypt-Kopfzeile (Quelle „Autocrypt“; die Mail
    /// selbst bleibt beim ersten Mal gelb).
    pub fn import_autocrypt(
        &mut self,
        header: &Autocrypt,
        message_id: Option<&str>,
    ) -> Result<KeyInfo> {
        let infos = self.import_openpgp_from(&header.keydata, KeySource::Autocrypt, message_id)?;
        infos
            .into_iter()
            .find(|k| k.has_email(&header.addr))
            .ok_or_else(|| CryptoError::InvalidKey("Autocrypt key without matching address".into()))
    }

    /// Übernimmt einen per WKD geholten Schlüssel; nur Schlüssel mit User-ID für `email`.
    pub fn import_wkd(&mut self, email: &str, data: &[u8]) -> Result<KeyInfo> {
        let email = email.trim().to_ascii_lowercase();
        let keys = openpgp::parse_keys(data)?;
        let mut found = None;
        for k in keys {
            let public = match k {
                PublicOrSecret::Public(p) => p,
                PublicOrSecret::Secret(s) => s.to_public_key(),
            };
            if openpgp::emails(&public).contains(&email) {
                found = Some(public);
                break;
            }
        }
        let public = found
            .ok_or_else(|| CryptoError::InvalidKey(format!("WKD key without {}", short(&email))))?;
        let info = self.put_pgp_public(public)?;
        if self.tofu(&email).is_none() {
            self.put_tofu(TofuRecord {
                email,
                fingerprint: info.key.fingerprint.clone(),
                first_seen: now_unix(),
                first_message: None,
                verified: false,
                source: KeySource::Wkd,
            });
        }
        self.save_state()?;
        Ok(info)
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
