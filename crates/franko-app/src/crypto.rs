//! Krypto-Dienst der App (M12): Schlüsselablage im Datenverzeichnis (`<Daten>/keys`),
//! Passphrasen eigener Schlüssel im Schlüsselbund des Systems, entsperrte Schlüssel nur im
//! Arbeitsspeicher dieser Sitzung.
//!
//! Alles, was Dateien liest, rechnet oder ins Netz geht, läuft im Hintergrund (`spawn_blocking`
//! bzw. eigene Tasks). Entschlüsselte Inhalte gehen nur an die Leseansicht zurück – nie in den
//! Cache, nie in den Index, nie ins Protokoll.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use franko_core::i18n::{tr, trf};
use franko_core::keyrefresh::Candidate;
use franko_core::secret::Secret;
use franko_core::settings::{KeyDirectory, KeyOffers};
use franko_crypto::wks::WksRequest;
use franko_crypto::{
    CryptoError, CryptoKind, KeyInfo, KeyRef, KeyStore, Method, Offer, OpenContext,
    PassphraseSource, Protection, Publication, PublishState, PublishTarget, Received,
    RevocationReason, SignatureReport, TofuRecord, TrustAnchors, UnlockedKey, WkdFile,
};
use franko_discovery::keys::{self as directory, Endpoints};
use franko_discovery::net::SystemKeyNet;
use franko_discovery::publish::{self, VksStatus};
use franko_secrets::{SecretKey, SecretStore};
use zeroize::Zeroizing;

/// Kennzeichen versiegelter Daten (siehe [`Crypto::seal`]).
pub const SEALED_MAGIC: &[u8] = b"FRANKO-SEALED\n";

/// Geteilter Krypto-Zustand (billig zu klonen).
#[derive(Clone)]
pub struct Crypto {
    inner: Arc<Inner>,
}

struct Inner {
    store: Mutex<KeyStore>,
    /// Entsperrte eigene Schlüssel dieser Sitzung.
    unlocked: Mutex<Vec<Arc<UnlockedKey>>>,
    /// Vertrauensanker für S/MIME (Systemwurzeln), beim ersten Bedarf geladen.
    anchors: OnceLock<TrustAnchors>,
    /// Nur Tests: feste Anker statt der Systemwurzeln.
    fixed_anchors: Option<TrustAnchors>,
    /// Netz der Schlüsselsuche, beim ersten Bedarf angelegt.
    key_net: OnceLock<SystemKeyNet>,
    /// Nur Tests: DNS-Server der Schlüsselsuche statt des Systems.
    key_dns: Option<std::net::SocketAddr>,
    /// Wo die Schlüsselverzeichnisse liegen (Tests: lokaler Server).
    endpoints: Mutex<Endpoints>,
    /// Wann eine Adresse zuletzt automatisch gesucht wurde (Unix-Sekunden) – nicht bei jedem
    /// Tastendruck wieder fragen.
    tried: Mutex<HashMap<String, i64>>,
}

/// So lange sucht Franko eine Adresse nicht wieder von selbst.
const RETRY_AFTER: i64 = 6 * 3600;

/// Ergebnis einer Schlüsselsuche nach Adressen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lookup {
    /// Adressen, für die jetzt ein Schlüssel angenommen ist.
    pub found: Vec<String>,
    /// Adressen, für die ein (anderer) Schlüssel angeboten ist.
    pub offered: Vec<String>,
}

impl std::fmt::Debug for Crypto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Crypto")
    }
}

/// Eine geöffnete (geprüfte bzw. entschlüsselte) Mail – nur im Arbeitsspeicher.
#[derive(Clone)]
pub struct OpenedMail {
    /// Die Mail zum Anzeigen: bei verschlüsselten Mails der Klartext.
    pub message: Zeroizing<Vec<u8>>,
    pub status: Status,
}

impl std::fmt::Debug for OpenedMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenedMail")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Was der Mailkopf zeigt: Siegel und Schloss.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub kind: Option<CryptoKind>,
    /// Verschlüsselt (mit welchem eigenen Schlüssel entschlüsselt).
    pub encrypted: Option<KeyRef>,
    pub signatures: Vec<SignatureReport>,
}

impl Status {
    /// Siegel der Mail (die schlechteste Signatur zählt).
    pub fn seal(&self) -> Option<franko_crypto::Seal> {
        use franko_crypto::Seal;
        self.signatures
            .iter()
            .map(|s| s.verdict.seal())
            .max_by_key(|s| match s {
                Seal::Green => 0,
                Seal::Yellow => 1,
                Seal::Red => 2,
            })
    }
}

/// Warum eine Mail nicht geöffnet werden konnte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// Ein eigener Schlüssel passt, braucht aber die Passphrase.
    Locked(Vec<KeyInfo>),
    /// Kein eigener Schlüssel passt.
    NoKey,
    /// Sonst etwas (Text für die Anzeige).
    Failed(String),
}

/// Passphrasen aus dem Schlüsselbund.
struct Keyring<'a>(&'a dyn SecretStore);

impl PassphraseSource for Keyring<'_> {
    fn passphrase(&self, key: &KeyRef) -> Option<Secret> {
        self.0
            .get(&SecretKey::crypto(key.secret_name()))
            .ok()
            .flatten()
    }
}

/// Bezeichnung eines Schlüssels im Schlüsselbund und in Meldungen.
pub fn key_label(key: &KeyRef) -> String {
    let method = match key.method {
        Method::OpenPgp => "OpenPGP",
        Method::Smime => "S/MIME",
    };
    let short: String = key
        .fingerprint
        .chars()
        .rev()
        .take(16)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{method} {short}")
}

fn locked_err<T>(r: std::sync::LockResult<T>) -> T {
    // Ein Panik-Abbruch in einem anderen Task lässt die Daten gültig (nur Lesen/Ersetzen).
    r.unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Crypto {
    /// Öffnet die Ablage (blockierend: liest die Schlüsseldateien).
    pub fn open(dir: PathBuf) -> Result<Self, String> {
        let store = KeyStore::open(dir).map_err(|e| e.to_string())?;
        Ok(Self::with_store(store, None, None))
    }

    /// Für Tests: schnelle Schlüsselableitung und feste Vertrauensanker.
    pub fn open_for_tests(dir: PathBuf, anchors: TrustAnchors) -> Result<Self, String> {
        let store = KeyStore::open_with(dir, franko_crypto::KdfStrength::Weak)
            .map_err(|e| e.to_string())?;
        // Tests gehen nie ins echte Netz: Verzeichnisse und DNS auf einen Port, der nichts
        // annimmt, bis ein Test [`Crypto::use_key_servers`] aufruft.
        Ok(Self::with_store(
            store,
            Some(anchors),
            Some(([127, 0, 0, 1], 9).into()),
        ))
    }

    fn with_store(
        store: KeyStore,
        fixed_anchors: Option<TrustAnchors>,
        key_dns: Option<std::net::SocketAddr>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store: Mutex::new(store),
                unlocked: Mutex::new(Vec::new()),
                anchors: OnceLock::new(),
                fixed_anchors,
                key_net: OnceLock::new(),
                key_dns,
                endpoints: Mutex::new(match key_dns {
                    Some(_) => Endpoints::local("http://127.0.0.1:9"),
                    None => Endpoints::default(),
                }),
                tried: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Nur Tests: Schlüsselverzeichnisse unter `endpoints` (etwa [`Endpoints::local`]).
    pub fn use_key_servers(&self, endpoints: Endpoints) {
        *locked_err(self.inner.endpoints.lock()) = endpoints;
    }

    fn key_net(&self) -> &SystemKeyNet {
        self.inner.key_net.get_or_init(|| match self.inner.key_dns {
            Some(dns) => SystemKeyNet::with_name_server(dns),
            None => SystemKeyNet::new(),
        })
    }

    fn anchors(&self) -> &TrustAnchors {
        if let Some(a) = &self.inner.fixed_anchors {
            return a;
        }
        self.inner.anchors.get_or_init(TrustAnchors::system)
    }

    /// Alle Schlüssel (eigene und fremde) – aus dem Arbeitsspeicher, ohne Plattenzugriff.
    pub fn list(&self) -> Vec<KeyInfo> {
        locked_err(self.inner.store.lock()).list()
    }

    pub fn tofu_records(&self) -> Vec<TofuRecord> {
        locked_err(self.inner.store.lock()).tofu_records().to_vec()
    }

    /// Eigener Schlüssel für eine Adresse.
    pub fn own_key_for(&self, method: Method, email: &str) -> Option<KeyInfo> {
        locked_err(self.inner.store.lock()).own_key_for(method, email)
    }

    /// Adressen ohne passenden (gültigen) Schlüssel zum Verschlüsseln.
    pub fn missing_for(&self, method: Method, emails: &[&str]) -> Vec<String> {
        locked_err(self.inner.store.lock()).missing_for(method, emails)
    }

    /// Will die Adresse per Autocrypt verschlüsselte Mails (mit ihrem angenommenen Schlüssel)?
    pub fn prefers_encryption(&self, email: &str) -> bool {
        locked_err(self.inner.store.lock()).prefers_encryption(email)
    }

    /// Gibt es für die Adresse einen angenommenen OpenPGP-Schlüssel?
    pub fn has_accepted(&self, email: &str) -> bool {
        locked_err(self.inner.store.lock()).tofu(email).is_some()
    }

    /// Angebotene Schlüssel, neueste zuerst (ADR 0023).
    pub fn offers(&self) -> Vec<Offer> {
        locked_err(self.inner.store.lock()).offers()
    }

    /// Das Angebot für eine Adresse.
    pub fn offer_for(&self, email: &str) -> Option<Offer> {
        locked_err(self.inner.store.lock())
            .offer_for(email)
            .cloned()
    }

    /// Kann ein vorliegender Schlüssel Signaturen von `signer` prüfen (Fingerabdruck bzw. Key-ID
    /// aus der Signatur)?
    pub fn knows_signer(&self, signer: &str) -> bool {
        locked_err(self.inner.store.lock()).knows_signer(signer)
    }

    /// Liegt der Schlüssel nur als Angebot vor (nicht unter „Schlüssel anderer“ zeigen)?
    pub fn is_offered_only(&self, key: &KeyRef) -> bool {
        locked_err(self.inner.store.lock()).is_offered_only(key)
    }

    /// Ein OpenPGP-Schlüssel der Ablage nach Fingerprint.
    pub fn openpgp_key(&self, fingerprint: &str) -> Option<KeyInfo> {
        locked_err(self.inner.store.lock()).get(&KeyRef::openpgp(fingerprint))
    }

    /// Der angenommene OpenPGP-Schlüssel einer Adresse.
    pub fn accepted_for(&self, email: &str) -> Option<TofuRecord> {
        locked_err(self.inner.store.lock()).tofu(email).cloned()
    }

    /// Öffentlicher Schlüssel binär (Export **Mit Schlüsseln exportieren**).
    pub fn export_binary(&self, fingerprint: &str) -> Option<Vec<u8>> {
        locked_err(self.inner.store.lock())
            .export_openpgp_binary(&KeyRef::openpgp(fingerprint))
            .ok()
    }

    /// Öffentliche OpenPGP-Schlüssel importieren (bewusst, wie **Importieren …**); liefert die
    /// Fingerprints. Blockierend.
    pub fn import_public(&self, data: &[u8]) -> Result<Vec<String>, String> {
        locked_err(self.inner.store.lock())
            .import_openpgp(data)
            .map(|keys| keys.into_iter().map(|k| k.key.fingerprint).collect())
            .map_err(|e| e.to_string())
    }

    /// Löst die Zuordnung dieser Adressen zum Schlüssel (**Entfernen** im Kontakt) und liefert
    /// die Einträge für **Rückgängig**. Blockierend.
    pub fn unlink(&self, emails: &[String], fingerprint: &str) -> Result<Vec<TofuRecord>, String> {
        let mut store = locked_err(self.inner.store.lock());
        let mut out = Vec::new();
        for e in emails {
            if let Some(r) = store.unlink(e, fingerprint).map_err(|e| e.to_string())? {
                out.push(r);
            }
        }
        Ok(out)
    }

    /// **Rückgängig** nach [`Crypto::unlink`]. Blockierend.
    pub fn relink(&self, records: Vec<TofuRecord>) -> Result<(), String> {
        let mut store = locked_err(self.inner.store.lock());
        for r in records {
            store.relink(r).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// **Schlüssel übernehmen**. Blockierend.
    pub fn accept_offer(&self, email: &str, fingerprint: &str) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .accept_offer(email, fingerprint)
            .map_err(|e| e.to_string())
    }

    /// **Nicht übernehmen**. Blockierend.
    pub fn reject_offer(&self, email: &str, fingerprint: &str) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .reject_offer(email, fingerprint)
            .map_err(|e| e.to_string())
    }

    /// **Rückgängig** nach [`Crypto::reject_offer`]. Blockierend.
    pub fn restore_offer(&self, email: &str, fingerprint: &str) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .restore_offer(email, fingerprint)
            .map_err(|e| e.to_string())
    }

    /// Kopfzeilen und Anhang mit dem eigenen OpenPGP-Schlüssel für eine ausgehende Mail
    /// (ADR 0023): `Autocrypt:`, `OpenPGP:`, `OpenPGP_0x….asc`.
    pub fn announce(&self, own: &KeyRef, addr: &str, prefer_encrypt: bool) -> Option<Announced> {
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        let store = locked_err(self.inner.store.lock());
        let autocrypt = store.autocrypt_for(own, addr, prefer_encrypt).ok()?;
        // `url=` nur, wo der Schlüssel für diese Adresse veröffentlicht ist (ADR 0023 §5).
        let publications = store.publications(own);
        let published = |target: PublishTarget| {
            publications.iter().any(|p| {
                p.target == target
                    && p.state == PublishState::Published
                    && p.email.eq_ignore_ascii_case(addr.trim())
            })
        };
        let url = if published(PublishTarget::KeysOpenpgpOrg) {
            Some(format!(
                "{}/vks/v1/by-fingerprint/{}",
                endpoints.keys_openpgp_org, own.fingerprint
            ))
        } else if published(PublishTarget::Mailvelope) {
            Some(format!(
                "{}/api/v1/key?fingerprint={}",
                endpoints.mailvelope,
                own.fingerprint.to_ascii_lowercase()
            ))
        } else {
            None
        };
        Some(Announced {
            autocrypt: autocrypt.to_value(),
            openpgp: franko_crypto::OpenPgpHeader {
                id: Some(own.fingerprint.clone()),
                url,
                preference: Some(if prefer_encrypt {
                    franko_crypto::Preference::SignEncrypt
                } else {
                    franko_crypto::Preference::Sign
                }),
            }
            .to_value(),
            key_name: format!("OpenPGP_0x{}.asc", store.openpgp_key_id(own)?),
            key: store.export_openpgp_public(own).ok()?.into_bytes(),
        })
    }

    fn cached(&self, key: &KeyRef) -> Option<Arc<UnlockedKey>> {
        locked_err(self.inner.unlocked.lock())
            .iter()
            .find(|k| k.key_ref() == key)
            .cloned()
    }

    /// Entsperrt einen Schlüssel mit der Passphrase aus dem Schlüsselbund (falls dort eine
    /// liegt). Blockierend.
    fn unlock_from_keyring(
        &self,
        key: &KeyRef,
        secrets: Option<&dyn SecretStore>,
    ) -> Option<Arc<UnlockedKey>> {
        if let Some(k) = self.cached(key) {
            return Some(k);
        }
        let secrets = secrets?;
        let store = locked_err(self.inner.store.lock());
        match store.unlock_with(key, &Keyring(secrets)) {
            Ok(Some(k)) => {
                let k = Arc::new(k);
                locked_err(self.inner.unlocked.lock()).push(k.clone());
                Some(k)
            }
            Ok(None) => None,
            Err(e) => {
                tracing::warn!(error = %e, key = %key_label(key), "Schlüssel nicht entsperrt");
                None
            }
        }
    }

    /// Öffnet eine Mail: entschlüsselt (nur im Speicher) und prüft Signaturen. Blockierend.
    pub fn open_message(
        &self,
        raw: &[u8],
        secrets: Option<&dyn SecretStore>,
        offers: KeyOffers,
    ) -> Result<OpenedMail, OpenError> {
        let needed = {
            let store = locked_err(self.inner.store.lock());
            franko_crypto::decryption_keys(raw, &store)
                .map_err(|e| OpenError::Failed(e.to_string()))?
        };
        for key in &needed {
            let _ = self.unlock_from_keyring(key, secrets);
        }
        let keys: Vec<Arc<UnlockedKey>> = locked_err(self.inner.unlocked.lock()).clone();
        let refs: Vec<&UnlockedKey> = keys.iter().map(|k| k.as_ref()).collect();
        let mut ctx = OpenContext::new(&refs, self.anchors());
        ctx.now = now();
        ctx.offers = offers;
        let opened = {
            let mut store = locked_err(self.inner.store.lock());
            franko_crypto::open_message(raw, &mut store, &ctx)
        };
        match opened {
            Ok(o) => Ok(OpenedMail {
                status: Status {
                    kind: Some(o.kind),
                    encrypted: o.encryption.as_ref().map(|e| e.key.clone()),
                    signatures: o.signatures,
                },
                message: o.message,
            }),
            Err(CryptoError::Locked(refs)) => {
                let store = locked_err(self.inner.store.lock());
                Err(OpenError::Locked(
                    refs.iter().filter_map(|r| store.get(r)).collect(),
                ))
            }
            Err(CryptoError::NoSecretKey) => Err(OpenError::NoKey),
            Err(e) => Err(OpenError::Failed(e.to_string())),
        }
    }

    /// Entsperrt einen eigenen Schlüssel mit einer eingegebenen Passphrase; `remember` legt sie
    /// im Schlüsselbund ab. Blockierend.
    pub fn unlock(
        &self,
        key: &KeyRef,
        passphrase: &Secret,
        remember: Option<&dyn SecretStore>,
    ) -> Result<(), String> {
        let unlocked = locked_err(self.inner.store.lock())
            .unlock(key, passphrase)
            .map_err(|e| e.to_string())?;
        locked_err(self.inner.unlocked.lock()).push(Arc::new(unlocked));
        if let Some(secrets) = remember {
            secrets
                .set(
                    &SecretKey::crypto(key.secret_name()),
                    &key_label(key),
                    passphrase,
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Schützt eine fertige Mail. `sign`: eigener Schlüssel zum Signieren; `encrypt_to`:
    /// Empfängeradressen (zusätzlich wird an `own` bzw. den Signaturschlüssel verschlüsselt).
    /// Ohne geschützte Kopfzeilen und Gossip, siehe [`Crypto::protect_with`]. Blockierend.
    pub fn protect(
        &self,
        raw: &[u8],
        method: Method,
        sign: Option<&KeyRef>,
        encrypt_to: Option<&[String]>,
        own: Option<&KeyRef>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<Vec<u8>, ProtectError> {
        self.protect_with(
            raw,
            &ProtectRequest {
                method,
                sign,
                encrypt_to,
                own,
                protect_headers: false,
                gossip: false,
            },
            secrets,
        )
    }

    /// Schützt eine fertige Mail nach `req`. Blockierend.
    pub fn protect_with(
        &self,
        raw: &[u8],
        req: &ProtectRequest<'_>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<Vec<u8>, ProtectError> {
        let ProtectRequest {
            method,
            sign,
            encrypt_to,
            own,
            ..
        } = *req;
        let signer = match sign {
            Some(key) => Some(
                self.unlock_from_keyring(key, secrets)
                    .ok_or_else(|| ProtectError::Locked(key.clone()))?,
            ),
            None => None,
        };
        let store = locked_err(self.inner.store.lock());
        let p = Protection {
            protect_headers: req.protect_headers,
            gossip: req.gossip,
            ..Protection::new(method, signer.as_deref(), encrypt_to, own)
        };
        franko_crypto::protect_message(raw, &store, &p).map_err(|e| match e {
            CryptoError::MissingKeys(list) => ProtectError::MissingKeys(list),
            other => ProtectError::Failed(other.to_string()),
        })
    }

    /// Erzeugt einen OpenPGP-Schlüssel. Ohne `own` erzeugt Franko die Passphrase und legt sie
    /// im Schlüsselbund ab; mit `own` (kein Schlüsselbund) schützt die Passphrase des Nutzers
    /// den Schlüssel, Franko fragt sie bei Bedarf ab. Blockierend.
    pub fn generate(
        &self,
        name: &str,
        email: &str,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<KeyInfo, String> {
        let passphrase = own
            .cloned()
            .unwrap_or_else(franko_crypto::generate_passphrase);
        let info = locked_err(self.inner.store.lock())
            .generate_openpgp(name, email, &passphrase)
            .map_err(|e| e.to_string())?;
        self.remember_new(&info.key, &passphrase, secrets)?;
        Ok(info)
    }

    /// Neue Passphrase eines eigenen Schlüssels merken und den Schlüssel gleich entsperren.
    fn remember_new(
        &self,
        key: &KeyRef,
        passphrase: &Secret,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<(), String> {
        self.unlock(key, passphrase, secrets)
    }

    /// Importiert eine Datei: öffentliche Schlüssel und Zertifikate direkt, geheime Schlüssel
    /// (OpenPGP, PKCS#12) mit der Passphrase der Datei; Franko schützt sie danach mit einer
    /// eigenen Passphrase im Schlüsselbund. Blockierend.
    pub fn import(
        &self,
        data: &[u8],
        file_passphrase: Option<&Secret>,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<Vec<KeyInfo>, ImportError> {
        let fresh = || {
            own.cloned()
                .unwrap_or_else(franko_crypto::generate_passphrase)
        };
        let text = String::from_utf8_lossy(data);
        let pkcs12 = !text.contains("-----BEGIN") && !looks_like_openpgp_binary(data);
        let secret_pgp = text.contains("PRIVATE KEY BLOCK");
        let secret_pem = text.contains("PRIVATE KEY-----") && !secret_pgp;
        if secret_pem {
            // Zertifikat und ungeschützter Schlüssel in einer PEM-Datei.
            let new = fresh();
            let info = locked_err(self.inner.store.lock())
                .import_smime_key_pem(data, &text, &new)
                .map_err(|e| ImportError::Failed(e.to_string()))?;
            self.remember_new(&info.key, &new, secrets)
                .map_err(ImportError::Failed)?;
            return Ok(vec![info]);
        }
        if pkcs12 || secret_pgp {
            let Some(current) = file_passphrase else {
                return Err(ImportError::NeedsPassphrase);
            };
            let new = fresh();
            let mut store = locked_err(self.inner.store.lock());
            let info = if secret_pgp {
                store.import_openpgp_secret(data, current, &new)
            } else {
                store.import_pkcs12(data, current, &new)
            }
            .map_err(|e| match e {
                CryptoError::WrongPassphrase => ImportError::WrongPassphrase,
                other => ImportError::Failed(other.to_string()),
            })?;
            drop(store);
            self.remember_new(&info.key, &new, secrets)
                .map_err(ImportError::Failed)?;
            return Ok(vec![info]);
        }
        let mut store = locked_err(self.inner.store.lock());
        let result = if text.contains("BEGIN CERTIFICATE") || text.contains("BEGIN PKCS7") {
            store.import_certificates(data)
        } else {
            store.import_openpgp(data)
        };
        result.map_err(|e| ImportError::Failed(e.to_string()))
    }

    /// Öffentlichen Schlüssel bzw. Zertifikat als Text. Blockierend.
    pub fn export_public(&self, key: &KeyRef) -> Result<String, String> {
        let store = locked_err(self.inner.store.lock());
        match key.method {
            Method::OpenPgp => store.export_openpgp_public(key),
            Method::Smime => store.export_certificate(key),
        }
        .map_err(|e| e.to_string())
    }

    /// Exportiert einen eigenen OpenPGP-Schlüssel samt privatem Teil, geschützt mit `export`
    /// (die Passphrase der Sicherung, die der Nutzer wählt). Blockierend.
    pub fn export_secret(
        &self,
        key: &KeyRef,
        export: &Secret,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<String, String> {
        if key.method != Method::OpenPgp {
            return Err(
                tr("Nur OpenPGP-Schlüssel lassen sich mit privatem Teil exportieren.").to_owned(),
            );
        }
        if export.expose().is_empty() {
            return Err(tr("Die Passphrase darf nicht leer sein").to_owned());
        }
        let current = secrets
            .and_then(|s| Keyring(s).passphrase(key))
            .ok_or_else(|| tr("Der private Schlüssel ist gesperrt").to_owned())?;
        let armored = locked_err(self.inner.store.lock())
            .export_openpgp_secret(key)
            .map_err(|e| e.to_string())?;
        // Umschlüsseln in einer Ablage auf Zeit, damit der eigene Schlüssel unverändert bleibt.
        // Dort liegt er nur mit der neuen Passphrase geschützt und wird gleich wieder gelöscht.
        let dir = std::env::temp_dir().join(format!("franko-export-{}", crate::compose::unique()));
        let result = (|| {
            let mut temp = KeyStore::open(&dir).map_err(|e| e.to_string())?;
            temp.import_openpgp_secret(armored.as_bytes(), &current, export)
                .map_err(|e| e.to_string())?;
            temp.export_openpgp_secret(key).map_err(|e| e.to_string())
        })();
        let _ = std::fs::remove_dir_all(&dir);
        result
    }

    /// Löscht einen Schlüssel samt Passphrase im Schlüsselbund. Blockierend.
    pub fn delete(&self, key: &KeyRef, secrets: Option<&dyn SecretStore>) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .delete(key)
            .map_err(|e| e.to_string())?;
        locked_err(self.inner.unlocked.lock()).retain(|k| k.key_ref() != key);
        if let Some(secrets) = secrets {
            let _ = secrets.delete(&SecretKey::crypto(key.secret_name()));
        }
        Ok(())
    }

    /// Fingerprint bestätigt (OpenPGP) bzw. Zertifikat vertraut (S/MIME). Blockierend.
    pub fn set_trusted(&self, key: &KeyRef, trusted: bool) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .set_trusted(key, trusted)
            .map_err(|e| e.to_string())
    }

    /// Nimmt nach einem Schlüsselwechsel den neuen Schlüssel an. Blockierend.
    pub fn accept_key(&self, email: &str, key: &KeyRef) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .accept_key(email, key)
            .map_err(|e| e.to_string())
    }

    /// Schlüssel, die eine Mail offen mitbringt (`Autocrypt:`, Anhang), nach der Einstellung
    /// **Schlüssel aus Mails** anbieten oder übernehmen (ADR 0023). Blockierend.
    pub fn take_keys(&self, raw: &[u8], offers: KeyOffers) {
        let mut store = locked_err(self.inner.store.lock());
        franko_crypto::receive_keys(raw, &mut store, offers, now());
    }

    /// Verschlüsselt Daten an einen eigenen Schlüssel (Entwürfe verschlüsselter Mails im Cache,
    /// M12). Das Ergebnis beginnt mit [`SEALED_MAGIC`]. Blockierend.
    pub fn seal(&self, data: &[u8], own: &KeyRef) -> Result<Vec<u8>, String> {
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(data);
        let mut entity = Zeroizing::new(
            b"Content-Type: application/octet-stream\r\nContent-Transfer-Encoding: base64\r\n\r\n"
                .to_vec(),
        );
        for chunk in encoded.as_bytes().chunks(76) {
            entity.extend_from_slice(chunk);
            entity.extend_from_slice(b"\r\n");
        }
        let store = locked_err(self.inner.store.lock());
        let p = Protection::new(own.method, None, Some(&[]), Some(own));
        let protected =
            franko_crypto::protect_entity(&entity, &store, &p).map_err(|e| e.to_string())?;
        let mut out = SEALED_MAGIC.to_vec();
        out.extend_from_slice(b"MIME-Version: 1.0\r\n");
        out.extend_from_slice(&protected);
        Ok(out)
    }

    /// Gegenstück zu [`Crypto::seal`]; Daten ohne [`SEALED_MAGIC`] kommen unverändert zurück.
    /// Blockierend.
    pub fn unseal(
        &self,
        data: &[u8],
        secrets: Option<&dyn SecretStore>,
    ) -> Result<Zeroizing<Vec<u8>>, String> {
        use base64::Engine as _;
        let Some(sealed) = data.strip_prefix(SEALED_MAGIC) else {
            return Ok(Zeroizing::new(data.to_vec()));
        };
        let opened = self
            .open_message(sealed, secrets, KeyOffers::Never)
            .map_err(|e| match e {
                OpenError::Locked(_) => tr("Der private Schlüssel ist gesperrt").to_owned(),
                OpenError::NoKey => tr("Kein passender privater Schlüssel").to_owned(),
                OpenError::Failed(e) => e,
            })?;
        let message = &opened.message;
        let body = message
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .map(|i| &message[i + 4..])
            .unwrap_or_default();
        let clean: Zeroizing<Vec<u8>> = Zeroizing::new(
            body.iter()
                .copied()
                .filter(|b| !b.is_ascii_whitespace())
                .collect(),
        );
        base64::engine::general_purpose::STANDARD
            .decode(clean.as_slice())
            .map(Zeroizing::new)
            .map_err(|e| e.to_string())
    }

    /// Sucht OpenPGP-Schlüssel für Adressen in den gewählten Verzeichnissen (Netz, im
    /// Hintergrund, eine Adresse nach der anderen) und übernimmt Treffer nach den Regeln der
    /// Ablage: nach Adresse angenommen, ein abweichender Schlüssel nur angeboten. Ohne `force`
    /// (automatische Suche) bleiben Adressen weg, die vor Kurzem schon gesucht wurden.
    pub async fn lookup(
        &self,
        emails: Vec<String>,
        directories: Vec<KeyDirectory>,
        force: bool,
    ) -> Lookup {
        let mut out = Lookup::default();
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        for email in emails {
            let email = email.trim().to_ascii_lowercase();
            let now = now();
            {
                let mut tried = locked_err(self.inner.tried.lock());
                if !force && tried.get(&email).is_some_and(|t| now - t < RETRY_AFTER) {
                    continue;
                }
                tried.insert(email.clone(), now);
            }
            let Some(hit) =
                directory::by_address(self.key_net(), &endpoints, &email, &directories).await
            else {
                continue;
            };
            let this = self.clone();
            let mail = email.clone();
            let received = tokio::task::spawn_blocking(move || {
                locked_err(this.inner.store.lock()).import_by_address(
                    &mail,
                    &hit.data,
                    hit.directory,
                )
            })
            .await;
            match received {
                Ok(Ok(Received::Accepted | Received::Updated)) => out.found.push(email),
                Ok(Ok(Received::Offered)) => out.offered.push(email),
                Ok(Ok(Received::Nothing)) => {}
                Ok(Err(e)) => tracing::debug!("Treffer nicht übernommen: {e}"),
                Err(e) => tracing::warn!("Schlüsselsuche: {e}"),
            }
        }
        out
    }

    /// Sucht den Schlüssel mit diesem Fingerabdruck (keys.openpgp.org, HKP – soweit gewählt) und
    /// bietet ihn für `emails` an bzw. aktualisiert ihn, wenn er schon bekannt ist. `true` bei
    /// einem Treffer.
    pub async fn lookup_fingerprint(
        &self,
        fingerprint: String,
        emails: Vec<String>,
        directories: Vec<KeyDirectory>,
    ) -> bool {
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        let Some(hit) =
            directory::by_fingerprint(self.key_net(), &endpoints, &fingerprint, &directories).await
        else {
            return false;
        };
        let this = self.clone();
        let received = tokio::task::spawn_blocking(move || {
            locked_err(this.inner.store.lock()).import_by_fingerprint(
                &fingerprint,
                &emails,
                &hit.data,
                hit.directory,
            )
        })
        .await;
        matches!(
            received,
            Ok(Ok(Received::Offered
                | Received::Updated
                | Received::Accepted))
        )
    }

    /// Angenommene fremde Schlüssel mit ihrem Termin fürs Aktualisieren. Blockierend.
    pub fn refresh_candidates(&self) -> Vec<Candidate> {
        let mut rng = rand::thread_rng();
        let mut spread = || rand::Rng::gen_range(&mut rng, 0.0..1.0);
        locked_err(self.inner.store.lock())
            .refresh_candidates(now(), &mut spread)
            .unwrap_or_else(|e| {
                tracing::warn!("Aktualisierungstermine: {e}");
                Vec::new()
            })
    }

    /// Aktualisiert einen Schlüssel (Netz): per WKD, wenn er von dort kam, sonst nach
    /// Fingerabdruck bei keys.openpgp.org – nur bei gewählten Verzeichnissen. Danach hat er
    /// einen neuen Termin, auch ohne Treffer.
    pub async fn refresh(&self, candidate: Candidate, directories: Vec<KeyDirectory>) {
        let wkd = candidate.via_wkd && directories.contains(&KeyDirectory::Wkd);
        if wkd {
            self.lookup(vec![candidate.email.clone()], vec![KeyDirectory::Wkd], true)
                .await;
        } else if directories.contains(&KeyDirectory::KeysOpenpgpOrg) {
            self.lookup_fingerprint(
                candidate.fingerprint.clone(),
                Vec::new(),
                vec![KeyDirectory::KeysOpenpgpOrg],
            )
            .await;
        }
        let this = self.clone();
        let spread: f64 = rand::Rng::gen_range(&mut rand::thread_rng(), 0.0..1.0);
        let _ = tokio::task::spawn_blocking(move || {
            locked_err(this.inner.store.lock()).refreshed(&candidate.fingerprint, now(), spread)
        })
        .await;
    }
}

// ------------------------------------------------------------------------------------------------
// Eigene Schlüssel pflegen und veröffentlichen (M17 Teil C, ADR 0023 §5, §6)

/// Was eine Mail rund um eigene Schlüssel anbietet (Leiste in der Leseansicht).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyMail {
    /// Bestätigungsmail eines Schlüsselservers: **Adresse bestätigen** öffnet den Link.
    Verify {
        target: PublishTarget,
        /// Der eigene Schlüssel, den die Mail nennt (Fingerabdruck bzw. Schlüssel-ID).
        key: KeyRef,
        email: String,
        link: String,
    },
    /// Bestätigungsanfrage eines Web Key Service: **Veröffentlichung bestätigen**.
    Wks { key: KeyRef, request: WksRequest },
    /// Autocrypt Setup Message: **Schlüssel einrichten** mit dem Setup-Code. `known`: der
    /// Schlüssel liegt schon als eigener vor.
    Setup {
        payload: String,
        begin: Option<String>,
        known: bool,
        /// Kein Schlüsselbund: der Schlüssel braucht eine eigene Passphrase.
        needs_passphrase: bool,
    },
}

/// Ergebnis von **Veröffentlichen**.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishReport {
    /// Ziele mit Fehler und Meldung.
    pub errors: Vec<(PublishTarget, String)>,
    /// Einreichungen beim Web Key Service: (Adresse, Submission-Adresse, Mail). Verschickt
    /// werden sie über SMTP der Identität.
    pub wks_mails: Vec<(String, String, Vec<u8>)>,
    /// Adressen, deren Anbieter keinen Web Key Service hat.
    pub no_wks: Vec<String>,
    /// Adressen, für die eine Bestätigungsmail kommt.
    pub pending: Vec<String>,
}

/// Name eines Ziels für die Oberfläche.
pub fn target_name(target: PublishTarget) -> &'static str {
    match target {
        PublishTarget::KeysOpenpgpOrg => "keys.openpgp.org",
        PublishTarget::Wks => tr("Web Key Directory deines Anbieters"),
        PublishTarget::Mailvelope => "keys.mailvelope.com",
        PublishTarget::Hkp => "keyserver.ubuntu.com",
    }
}

fn locked_text() -> String {
    tr("Der private Schlüssel ist gesperrt").to_owned()
}

impl Crypto {
    /// Passphrase eines eigenen Schlüssels: eingegeben (`own`, ohne Schlüsselbund) oder aus dem
    /// Schlüsselbund.
    fn passphrase_for(
        &self,
        key: &KeyRef,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Option<Secret> {
        own.cloned()
            .or_else(|| secrets.and_then(|s| Keyring(s).passphrase(key)))
    }

    /// Nach einer Änderung am eigenen Schlüssel den entsperrten Stand dieser Sitzung erneuern.
    fn refresh_unlocked(&self, key: &KeyRef, passphrase: Option<&Secret>) {
        locked_err(self.inner.unlocked.lock()).retain(|k| k.key_ref() != key);
        if let Some(p) = passphrase {
            let _ = self.unlock(key, p, None);
        }
    }

    /// **Gültigkeit verlängern …** um `years` Jahre ab heute. Blockierend.
    pub fn extend(
        &self,
        key: &KeyRef,
        years: u32,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<KeyInfo, String> {
        let pass = self
            .passphrase_for(key, own, secrets)
            .ok_or_else(locked_text)?;
        let info = locked_err(self.inner.store.lock())
            .extend_openpgp(key, &pass, years)
            .map_err(|e| e.to_string())?;
        self.refresh_unlocked(key, Some(&pass));
        Ok(info)
    }

    /// **Adresse hinzufügen**: neue User-ID. Blockierend.
    pub fn add_address(
        &self,
        key: &KeyRef,
        name: &str,
        email: &str,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<KeyInfo, String> {
        let pass = self
            .passphrase_for(key, own, secrets)
            .ok_or_else(locked_text)?;
        let info = locked_err(self.inner.store.lock())
            .add_openpgp_user_id(key, &pass, name, email)
            .map_err(|e| e.to_string())?;
        self.refresh_unlocked(key, Some(&pass));
        Ok(info)
    }

    /// **Widerrufen …**: mit Passphrase und Grund, sonst mit dem abgelegten
    /// Widerrufszertifikat. Blockierend.
    pub fn revoke(
        &self,
        key: &KeyRef,
        reason: RevocationReason,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<KeyInfo, String> {
        let pass = self.passphrase_for(key, own, secrets);
        let info = locked_err(self.inner.store.lock())
            .revoke_openpgp(key, pass.as_ref(), reason)
            .map_err(|e| e.to_string())?;
        self.refresh_unlocked(key, None);
        Ok(info)
    }

    /// **Auf anderes Gerät übertragen …**: Setup-Code und die Setup Message (Mail an
    /// `address`). Blockierend.
    pub fn transfer(
        &self,
        key: &KeyRef,
        address: &str,
        prefer_encrypt: bool,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<(Secret, Vec<u8>), String> {
        let pass = self
            .passphrase_for(key, own, secrets)
            .ok_or_else(locked_text)?;
        let (code, payload) = locked_err(self.inner.store.lock())
            .setup_message(key, &pass, prefer_encrypt)
            .map_err(|e| e.to_string())?;
        let text = tr(
            "Diese Mail enthält deinen privaten OpenPGP-Schlüssel, geschützt mit einem Setup-Code. \
            Öffne sie auf dem anderen Gerät in Franko (oder einem anderen Programm mit Autocrypt) \
            und gib dort den Setup-Code ein, den Franko dir beim Übertragen gezeigt hat.",
        );
        let mail = franko_crypto::wks::setup_mail(address, &payload, text, now());
        Ok((Secret::new(code.as_str()), mail))
    }

    /// **Schlüssel einrichten** aus einer Setup Message. Ohne `own` erzeugt Franko eine
    /// Passphrase und legt sie im Schlüsselbund ab. Blockierend.
    pub fn setup_import(
        &self,
        payload: &str,
        code: &Secret,
        own: Option<&Secret>,
        secrets: Option<&dyn SecretStore>,
    ) -> Result<KeyInfo, String> {
        let new = own
            .cloned()
            .unwrap_or_else(franko_crypto::generate_passphrase);
        let info = locked_err(self.inner.store.lock())
            .import_setup_message(payload, code.expose(), &new)
            .map_err(|e| match e {
                CryptoError::WrongPassphrase => tr("Der Setup-Code stimmt nicht.").to_owned(),
                other => other.to_string(),
            })?;
        self.remember_new(&info.key, &new, secrets)?;
        Ok(info)
    }

    pub fn publications(&self, key: &KeyRef) -> Vec<Publication> {
        locked_err(self.inner.store.lock()).publications(key)
    }

    pub fn publication_targets(&self, key: &KeyRef) -> Vec<PublishTarget> {
        locked_err(self.inner.store.lock()).publication_targets(key)
    }

    /// **WKD-Dateien exportieren**. Blockierend.
    pub fn wkd_files(&self, key: &KeyRef) -> Result<Vec<WkdFile>, String> {
        locked_err(self.inner.store.lock())
            .wkd_files(key)
            .map_err(|e| e.to_string())
    }

    /// Nach **Adresse bestätigen**: gilt als veröffentlicht. Blockierend.
    pub fn confirm_publication(
        &self,
        target: PublishTarget,
        key: &KeyRef,
        email: &str,
    ) -> Result<(), String> {
        let mut store = locked_err(self.inner.store.lock());
        if !store.pending_publications(target, email).contains(key) {
            return Err(tr("Nichts zu bestätigen.").to_owned());
        }
        store
            .set_publication(key, target, email, PublishState::Published)
            .map_err(|e| e.to_string())
    }

    /// Einreichung beim Web Key Service ist im Postausgang. Blockierend.
    pub fn wks_submitted(&self, key: &KeyRef, email: &str, submission: &str) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .set_wks_submitted(key, email, submission)
            .map_err(|e| e.to_string())
    }

    /// Antwort auf die Bestätigungsanfrage ist im Postausgang. Blockierend.
    pub fn wks_confirmed(&self, key: &KeyRef, email: &str) -> Result<(), String> {
        locked_err(self.inner.store.lock())
            .set_publication(key, PublishTarget::Wks, email, PublishState::Published)
            .map_err(|e| e.to_string())
    }

    /// Bietet der Anbieter einer der Adressen einen Web Key Service an? (Netz)
    pub async fn wks_available(&self, emails: Vec<String>) -> bool {
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        for email in emails {
            if publish::wks_service(self.key_net(), &endpoints, &email)
                .await
                .is_some()
            {
                return true;
            }
        }
        false
    }

    /// Veröffentlicht den eigenen Schlüssel bei `targets` (Netz). `locale` für die
    /// Bestätigungsmails von keys.openpgp.org (`de_DE`, `en_US`). Die Einreichungen beim Web Key
    /// Service stehen im Ergebnis; die App verschickt sie.
    pub async fn publish(
        &self,
        key: KeyRef,
        targets: Vec<PublishTarget>,
        locale: &'static str,
    ) -> PublishReport {
        let mut report = PublishReport::default();
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        let (armored, emails, revoked, known) = {
            let store = locked_err(self.inner.store.lock());
            let Some(info) = store.get(&key) else {
                return report;
            };
            match store.publishable_key(&key, &[]) {
                Ok(a) => (
                    a,
                    info.emails.clone(),
                    info.revoked,
                    store.publications(&key),
                ),
                Err(e) => {
                    for t in targets {
                        report.errors.push((t, e.to_string()));
                    }
                    return report;
                }
            }
        };
        let net = self.key_net();
        let published = |target: PublishTarget, email: &str| {
            known.iter().any(|p| {
                p.target == target && p.email == email && p.state == PublishState::Published
            })
        };
        let mut states: Vec<(PublishTarget, String, PublishState)> = Vec::new();
        for target in targets {
            match target {
                PublishTarget::KeysOpenpgpOrg => {
                    let result = async {
                        let up = publish::vks_upload(net, &endpoints, &armored).await?;
                        let unverified: Vec<String> = up
                            .status
                            .iter()
                            .filter(|(e, s)| *s == VksStatus::Unpublished && emails.contains(e))
                            .map(|(e, _)| e.clone())
                            .collect();
                        if unverified.is_empty() || revoked {
                            return Ok(up);
                        }
                        let verify = publish::vks_request_verify(
                            net,
                            &endpoints,
                            &up.token,
                            &unverified,
                            locale,
                        )
                        .await?;
                        let mut status = up.status;
                        for (e, s) in verify.status {
                            status.retain(|(x, _)| *x != e);
                            status.push((e, s));
                        }
                        Ok(publish::VksUpload {
                            token: up.token,
                            status,
                        })
                    }
                    .await;
                    match result {
                        Ok(up) => {
                            for (email, s) in up.status {
                                let state = match s {
                                    VksStatus::Published | VksStatus::Revoked => {
                                        PublishState::Published
                                    }
                                    VksStatus::Pending | VksStatus::Unpublished => {
                                        if !report.pending.contains(&email) {
                                            report.pending.push(email.clone());
                                        }
                                        PublishState::Pending
                                    }
                                };
                                states.push((target, email, state));
                            }
                        }
                        Err(e) => report.errors.push((target, publish_error(&e))),
                    }
                }
                PublishTarget::Mailvelope => {
                    match publish::mailvelope_upload(net, &endpoints, &armored, &emails).await {
                        // Bestätigte Adressen bleiben bestätigt; ein Widerruf braucht keine
                        // Bestätigung.
                        Ok(()) if revoked => {}
                        Ok(()) => {
                            for email in emails.iter().filter(|e| !published(target, e)) {
                                states.push((target, email.clone(), PublishState::Pending));
                                if !report.pending.contains(email) {
                                    report.pending.push(email.clone());
                                }
                            }
                        }
                        Err(e) => report.errors.push((target, publish_error(&e))),
                    }
                }
                PublishTarget::Hkp => match publish::hkp_upload(net, &endpoints, &armored).await {
                    Ok(()) => states.push((target, String::new(), PublishState::Published)),
                    Err(e) => report.errors.push((target, publish_error(&e))),
                },
                PublishTarget::Wks => {
                    for email in &emails {
                        let Some(service) = publish::wks_service(net, &endpoints, email).await
                        else {
                            report.no_wks.push(email.clone());
                            continue;
                        };
                        let built = {
                            let store = locked_err(self.inner.store.lock());
                            store
                                .publishable_key(&key, std::slice::from_ref(email))
                                .and_then(|k| {
                                    franko_crypto::wks::wks_submission(
                                        email,
                                        &service.submission,
                                        &k,
                                        &service.key,
                                        now(),
                                    )
                                })
                        };
                        match built {
                            Ok(mail) => {
                                report
                                    .wks_mails
                                    .push((email.clone(), service.submission, mail));
                            }
                            Err(e) => report.errors.push((target, e.to_string())),
                        }
                    }
                }
            }
        }
        let this = self.clone();
        let key2 = key.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let mut store = locked_err(this.inner.store.lock());
            for (target, email, state) in states {
                if let Err(e) = store.set_publication(&key2, target, &email, state) {
                    tracing::warn!("Veröffentlichung nicht vermerkt: {e}");
                }
            }
        })
        .await;
        tracing::info!(
            key = %key_label(&key),
            errors = report.errors.len(),
            wks = report.wks_mails.len(),
            "Schlüssel veröffentlicht"
        );
        report
    }

    /// Antwort auf eine Bestätigungsanfrage des Web Key Service bauen (Netz: Schlüssel der
    /// Submission-Adresse aus dem WKD).
    pub async fn wks_response(&self, request: WksRequest) -> Result<Vec<u8>, String> {
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        let hit = directory::by_address(
            self.key_net(),
            &endpoints,
            &request.sender,
            &[KeyDirectory::Wkd],
        )
        .await
        .ok_or_else(|| tr("Der Schlüssel des Anbieters ist nicht zu finden.").to_owned())?;
        franko_crypto::wks::wks_response(&request.address, &request, &hit.data, now())
            .map_err(|e| e.to_string())
    }

    /// Erkennt Mails rund um eigene Schlüssel: Bestätigungslinks der Schlüsselserver (nur bei
    /// offener Veröffentlichung für die Empfängeradresse), Bestätigungsanfragen des Web Key
    /// Service (nur zu einer eigenen Einreichung) und Setup Messages (nur von und an eine
    /// eigene Adresse). `plain`: entschlüsselter Inhalt, falls verschlüsselt. Blockierend.
    pub fn key_mail(
        &self,
        raw: &[u8],
        plain: Option<&[u8]>,
        mail: &franko_mime::ParsedMail,
        own_addresses: &[String],
        secrets: Option<&dyn SecretStore>,
    ) -> Option<KeyMail> {
        let from = mail.from.first()?.email.as_deref()?.to_ascii_lowercase();
        let to: Vec<String> = mail
            .to
            .iter()
            .filter_map(|m| m.email.as_deref().map(str::to_ascii_lowercase))
            .collect();
        let own = |a: &str| own_addresses.iter().any(|o| o == a);
        let content = plain.unwrap_or(raw);
        if let Some((payload, begin)) = franko_crypto::wks::setup_payload(raw) {
            if !own(&from) || !to.contains(&from) {
                return None;
            }
            let known = locked_err(self.inner.store.lock())
                .own_keys()
                .into_iter()
                .any(|k| k.key.method == Method::OpenPgp && k.has_email(&from));
            let needs_passphrase =
                !secrets.is_some_and(|s| s.kind() == franko_secrets::StoreKind::Keyring);
            return Some(KeyMail::Setup {
                payload,
                begin,
                known,
                needs_passphrase,
            });
        }
        let endpoints = locked_err(self.inner.endpoints.lock()).clone();
        let prefixes = [
            (
                PublishTarget::KeysOpenpgpOrg,
                format!("{}/verify/", endpoints.keys_openpgp_org),
            ),
            (
                PublishTarget::Mailvelope,
                format!("{}/api/v1/key?op=verify", endpoints.mailvelope),
            ),
        ];
        for (target, prefix) in prefixes {
            let Some(link) = franko_crypto::confirmation_link(content, &[prefix]) else {
                continue;
            };
            // Nur, wenn die Mail den Schlüssel nennt, der auf die Bestätigung wartet: Für einen
            // fremden Schlüssel mit deiner Adresse gibt es keine Leiste.
            let store = locked_err(self.inner.store.lock());
            let (email, key) = to.iter().find_map(|t| {
                store
                    .pending_publications(target, t)
                    .into_iter()
                    .find(|k| {
                        franko_crypto::confirmation_names_key(
                            content,
                            target,
                            &link,
                            &k.fingerprint,
                        )
                    })
                    .map(|k| (t.clone(), k))
            })?;
            return Some(KeyMail::Verify {
                target,
                key,
                email,
                link,
            });
        }
        if content
            .windows(25)
            .any(|w| w.eq_ignore_ascii_case(b"application/vnd.gnupg.wks"))
        {
            // Der innere Teil ist an den eingereichten Schlüssel verschlüsselt.
            let store = locked_err(self.inner.store.lock());
            let own_keys: Vec<KeyRef> = store
                .own_keys()
                .into_iter()
                .filter(|k| k.key.method == Method::OpenPgp && to.iter().any(|t| k.has_email(t)))
                .map(|k| k.key)
                .collect();
            drop(store);
            let unlocked: Vec<Arc<UnlockedKey>> = own_keys
                .iter()
                .filter_map(|k| self.unlock_from_keyring(k, secrets))
                .collect();
            let refs: Vec<&UnlockedKey> = unlocked.iter().map(|k| k.as_ref()).collect();
            let request = franko_crypto::wks::wks_request(content, &refs)?;
            let key = locked_err(self.inner.store.lock()).pending_wks(&request)?;
            return Some(KeyMail::Wks { key, request });
        }
        None
    }
}

fn publish_error(e: &publish::PublishError) -> String {
    match e {
        publish::PublishError::Unreachable => tr("Server nicht erreichbar").to_owned(),
        publish::PublishError::Rejected(status, text) if text.trim().is_empty() => {
            trf("Abgelehnt (Status {status})", &[("status", status)])
        }
        publish::PublishError::Rejected(_, text) => trf("Abgelehnt: {reason}", &[("reason", text)]),
        publish::PublishError::Invalid => tr("Unerwartete Antwort des Servers").to_owned(),
    }
}

fn looks_like_openpgp_binary(data: &[u8]) -> bool {
    // OpenPGP-Pakete beginnen mit gesetztem Bit 7 (Paket-Tag); PKCS#12 ist DER (0x30).
    data.first().is_some_and(|b| b & 0x80 != 0)
}

/// Warum eine Mail nicht geschützt werden konnte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtectError {
    /// Der Signaturschlüssel braucht die Passphrase.
    Locked(KeyRef),
    /// Für diese Empfänger fehlt ein Schlüssel.
    MissingKeys(Vec<String>),
    Failed(String),
}

impl ProtectError {
    pub fn message(&self) -> String {
        match self {
            ProtectError::Locked(key) => trf(
                "Der Schlüssel {key} ist gesperrt – Passphrase eingeben.",
                &[("key", &key_label(key))],
            ),
            ProtectError::MissingKeys(list) => {
                trf("Kein Schlüssel für: {list}", &[("list", &list.join(", "))])
            }
            ProtectError::Failed(e) => e.clone(),
        }
    }
}

/// Warum ein Import scheiterte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    NeedsPassphrase,
    WrongPassphrase,
    Failed(String),
}

impl ImportError {
    pub fn message(&self) -> String {
        match self {
            ImportError::NeedsPassphrase => {
                tr("Die Datei enthält einen privaten Schlüssel – Passphrase eingeben.").to_owned()
            }
            ImportError::WrongPassphrase => tr("Die Passphrase ist falsch").to_owned(),
            ImportError::Failed(e) => e.clone(),
        }
    }
}

/// Wie [`Crypto::protect_with`] eine Mail schützt.
#[derive(Debug, Clone, Copy)]
pub struct ProtectRequest<'a> {
    pub method: Method,
    pub sign: Option<&'a KeyRef>,
    pub encrypt_to: Option<&'a [String]>,
    pub own: Option<&'a KeyRef>,
    /// Kopfzeilen schützen (RFC 9788), außen Betreff „[...]“ – nur beim Verschlüsseln.
    pub protect_headers: bool,
    /// `Autocrypt-Gossip:` beim OpenPGP-Verschlüsseln an mehrere.
    pub gossip: bool,
}

/// Was eine ausgehende Mail über den eigenen OpenPGP-Schlüssel mitbringt, siehe
/// [`Crypto::announce`].
#[derive(Debug, Clone)]
pub struct Announced {
    /// Wert der `Autocrypt:`-Kopfzeile.
    pub autocrypt: String,
    /// Wert der `OpenPGP:`-Kopfzeile.
    pub openpgp: String,
    /// Dateiname des angehängten Schlüssels.
    pub key_name: String,
    /// Öffentlicher Schlüssel (ASCII-Armor).
    pub key: Vec<u8>,
}

/// Was die Leseansicht zum Öffnen braucht (in den Hintergrund-Task mitgegeben).
#[derive(Clone)]
pub struct Opener {
    pub crypto: Crypto,
    pub secrets: Option<Arc<dyn SecretStore>>,
    /// Einstellung **Schlüssel aus Mails** (ADR 0023).
    pub offers: KeyOffers,
    /// Adressen der eigenen Identitäten (klein): Setup Messages zählen nur von und an diese.
    pub own_addresses: Vec<String>,
}

impl std::fmt::Debug for Opener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Opener")
    }
}

/// Krypto-Zustand einer geladenen Mail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Crypt {
    /// Weder signiert noch verschlüsselt.
    #[default]
    None,
    /// Geprüft bzw. entschlüsselt (Inhalt ist der Klartext).
    Opened(Status),
    /// Verschlüsselt, der passende eigene Schlüssel braucht die Passphrase.
    Locked(Vec<KeyInfo>),
    /// Verschlüsselt, kein passender eigener Schlüssel.
    NoKey,
    /// Signiert oder verschlüsselt, aber nicht zu öffnen (Text für die Anzeige).
    Failed(String),
    /// Keine Schlüsselablage (sollte nur ohne Datenverzeichnis vorkommen).
    Unavailable,
}

impl Crypt {
    /// Der Inhalt fehlt (verschlüsselt und nicht entschlüsselt).
    pub fn hides_content(&self, kind: CryptoKind) -> bool {
        kind.is_encrypted() && !matches!(self, Crypt::Opened(_) | Crypt::None)
    }

    pub fn status(&self) -> Option<&Status> {
        match self {
            Crypt::Opened(s) => Some(s),
            _ => None,
        }
    }
}

/// Öffnet eine Mail aus dem Cache: übernimmt einen Autocrypt-Schlüssel, entschlüsselt und prüft
/// (alles im Speicher). Liefert den anzuzeigenden Inhalt und den Zustand. Blockierend.
pub fn open_raw(raw: &[u8], opener: Option<&Opener>) -> (Option<Zeroizing<Vec<u8>>>, Crypt) {
    let kind = franko_crypto::detect(raw);
    let Some(o) = opener else {
        return (
            None,
            if kind == CryptoKind::None {
                Crypt::None
            } else {
                Crypt::Unavailable
            },
        );
    };
    o.crypto.take_keys(raw, o.offers);
    if kind == CryptoKind::None {
        return (None, Crypt::None);
    }
    match o.crypto.open_message(raw, o.secrets.as_deref(), o.offers) {
        Ok(opened) => (Some(opened.message), Crypt::Opened(opened.status)),
        Err(OpenError::Locked(keys)) => (None, Crypt::Locked(keys)),
        Err(OpenError::NoKey) => (None, Crypt::NoKey),
        Err(OpenError::Failed(e)) => (None, Crypt::Failed(e)),
    }
}

/// Name des Verfahrens für die Oberfläche.
pub fn method_name(method: Method) -> &'static str {
    match method {
        Method::OpenPgp => "OpenPGP",
        Method::Smime => "S/MIME",
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use franko_secrets::MemoryStore;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "franko-crypto-app-{name}-{}-{}",
            std::process::id(),
            crate::compose::unique()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn person(email: &str, secrets: &MemoryStore) -> (Crypto, KeyInfo) {
        let crypto = Crypto::open_for_tests(temp(email), TrustAnchors::empty()).unwrap();
        let key = crypto
            .generate("Test", email, Some(&Secret::new("pw")), Some(secrets))
            .unwrap();
        (crypto, key)
    }

    const MAIL: &[u8] = b"From: Anna <anna@example.org>\r\nTo: tim@example.org\r\n\
Subject: Test\r\nMessage-ID: <t1@example.org>\r\nMIME-Version: 1.0\r\n\
Content-Type: text/plain; charset=utf-8\r\n\r\nUnveraendert bleibt das hier.\r\n";

    #[test]
    fn sealed_data_round_trips_and_plain_data_passes() {
        let secrets = MemoryStore::default();
        let (crypto, key) = person("tim@example.org", &secrets);
        let sealed = crypto
            .seal(b"Zitat aus einer geheimen Mail", &key.key)
            .unwrap();
        assert!(sealed.starts_with(SEALED_MAGIC));
        assert!(!String::from_utf8_lossy(&sealed).contains("geheimen"));
        let back = crypto.unseal(&sealed, Some(&secrets)).unwrap();
        assert_eq!(back.as_slice(), b"Zitat aus einer geheimen Mail");
        assert_eq!(crypto.unseal(b"klar", None).unwrap().as_slice(), b"klar");
    }

    #[test]
    fn sealed_draft_hides_its_text_and_opens_again() {
        let secrets: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
        let crypto = Crypto::open_for_tests(temp("draft"), TrustAnchors::empty()).unwrap();
        let key = crypto
            .generate(
                "Tim",
                "tim@example.org",
                Some(&Secret::new("pw")),
                Some(&*secrets),
            )
            .unwrap();
        let mut draft = crate::compose::Draft::new("d1".into(), None, 0, Default::default());
        draft.text = "> Kontonummer aus der verschlüsselten Mail".into();
        draft.subject = "Re: Geheim".into();
        draft.encrypt = true;
        let json = crate::compose::draft_json(&draft, Some((&crypto, &key.key))).unwrap();
        assert!(!json.contains("Kontonummer"), "{json}");
        let opener = Opener {
            crypto,
            secrets: Some(secrets),
            offers: KeyOffers::Ask,
            own_addresses: Vec::new(),
        };
        let back = crate::compose::parse_draft(&json, Some(&opener)).unwrap();
        assert_eq!(back, draft);
        // Ohne Schlüsselablage bleibt er zu.
        assert!(crate::compose::parse_draft(&json, None).is_err());
    }

    #[test]
    fn tampered_signed_mail_is_red_and_still_readable() {
        let secrets = MemoryStore::default();
        let (anna, key) = person("anna@example.org", &secrets);
        let signed = anna
            .protect(
                MAIL,
                Method::OpenPgp,
                Some(&key.key),
                None,
                None,
                Some(&secrets),
            )
            .unwrap();
        let tampered = String::from_utf8(signed)
            .unwrap()
            .replace("Unveraendert", "Manipuliert")
            .into_bytes();
        let tim_secrets = MemoryStore::default();
        let (tim, _) = person("tim@example.org", &tim_secrets);
        tim.import(
            anna.export_public(&key.key).unwrap().as_bytes(),
            None,
            None,
            None,
        )
        .unwrap();
        let opener = Opener {
            crypto: tim,
            secrets: None,
            offers: KeyOffers::Ask,
            own_addresses: Vec::new(),
        };
        let loaded = crate::reader::Loaded::open(tampered, Some(&opener));
        let Crypt::Opened(status) = &loaded.crypt else {
            panic!("geöffnet: {:?}", loaded.crypt);
        };
        assert_eq!(status.seal(), Some(franko_crypto::Seal::Red));
        assert!(!loaded.hides_content());
        let text: String = loaded
            .body
            .iter()
            .flat_map(|b| b.spans.iter().map(|(t, _)| t.as_str()))
            .collect();
        assert!(
            text.contains("Manipuliert"),
            "Inhalt trotzdem sichtbar: {text}"
        );
    }

    #[test]
    fn encrypting_without_a_recipient_key_names_the_recipient() {
        let secrets = MemoryStore::default();
        let (tim, key) = person("tim@example.org", &secrets);
        let err = tim
            .protect(
                MAIL,
                Method::OpenPgp,
                None,
                Some(&["bernd@example.org".to_owned()]),
                Some(&key.key),
                Some(&secrets),
            )
            .unwrap_err();
        assert_eq!(
            err,
            ProtectError::MissingKeys(vec!["bernd@example.org".to_owned()])
        );
    }

    #[test]
    fn locked_key_asks_for_the_passphrase_and_opens_after_unlock() {
        // Ohne Schlüsselbund-Eintrag: gesperrt; nach Eingabe der Passphrase lesbar.
        let anna_secrets = MemoryStore::default();
        let (anna, anna_key) = person("anna@example.org", &anna_secrets);
        let tim = Crypto::open_for_tests(temp("locked"), TrustAnchors::empty()).unwrap();
        let tim_key = tim
            .generate("Tim", "tim@example.org", Some(&Secret::new("pw")), None)
            .unwrap();
        anna.import(
            tim.export_public(&tim_key.key).unwrap().as_bytes(),
            None,
            None,
            None,
        )
        .unwrap();
        let encrypted = anna
            .protect(
                MAIL,
                Method::OpenPgp,
                None,
                Some(&["tim@example.org".to_owned()]),
                Some(&anna_key.key),
                Some(&anna_secrets),
            )
            .unwrap();
        // Neu geöffnet, also ohne entsperrten Schlüssel im Speicher.
        let tim = Crypto::open_for_tests(
            locked_err(tim.inner.store.lock()).dir().to_path_buf(),
            TrustAnchors::empty(),
        )
        .unwrap();
        let opener = Opener {
            crypto: tim.clone(),
            secrets: None,
            offers: KeyOffers::Ask,
            own_addresses: Vec::new(),
        };
        let (_, crypt) = open_raw(&encrypted, Some(&opener));
        assert!(matches!(crypt, Crypt::Locked(ref keys) if keys[0].key == tim_key.key));
        assert!(
            tim.unlock(&tim_key.key, &Secret::new("falsch"), None)
                .is_err()
        );
        tim.unlock(&tim_key.key, &Secret::new("pw"), None).unwrap();
        let (plain, crypt) = open_raw(&encrypted, Some(&opener));
        assert!(matches!(crypt, Crypt::Opened(_)));
        assert!(String::from_utf8_lossy(&plain.unwrap()).contains("Unveraendert"));
    }
}
