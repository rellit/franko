//! Client-Zertifikate für die TLS-Anmeldung (M13, ADR 0017): PKCS#12 oder PEM.
//!
//! - PKCS#12 (`.p12`/`.pfx`) mit modernem (PBES2/AES) und altem Schutz (3DES/RC2, SHA-1) über
//!   `p12-keystore`.
//! - PEM: Zertifikat(e) und Schlüssel in einer oder zwei Dateien; der Schlüssel als PKCS#8,
//!   verschlüsseltes PKCS#8 (PBES2), PKCS#1 (`RSA PRIVATE KEY`) oder SEC1 (`EC PRIVATE KEY`).
//!   Das alte OpenSSL-Format mit `Proc-Type: 4,ENCRYPTED` wird nicht gelesen.
//!
//! Geheimnisse (Konzept, „Harte Regeln“): Franko verweist nur auf passphrasegeschützte Dateien;
//! die Passphrase liegt im Schlüsselbund. Einen unverschlüsselten PEM-Schlüssel ([`protected`]
//! ist `false`) übernimmt die Oberfläche nicht als Verweis, sondern legt mit [`to_pkcs12`] eine
//! eigene, verschlüsselte Kopie an.
//!
//! [`protected`]: ClientIdentity::protected
//! [`to_pkcs12`]: ClientIdentity::to_pkcs12

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use franko_core::account::ClientCert;
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use rustls::client::ResolvesClientCert;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::sign::CertifiedKey;
use rustls::{SignatureScheme, crypto::CryptoProvider};
use zeroize::Zeroizing;

use crate::cert::{CertInfo, CertProblem};

/// Fehler beim Lesen eines Client-Zertifikats. Die Texte gehen so in die Oberfläche.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClientCertError {
    #[error("{}", trf("Datei nicht lesbar ({detail})", &[("detail", .0)]))]
    Io(String),
    #[error("{}", tr("Die Datei ist geschützt – Passphrase eingeben"))]
    PassphraseNeeded,
    #[error("{}", tr("Passphrase falsch oder Datei beschädigt"))]
    WrongPassphrase,
    #[error("{}", tr("Die Datei enthält kein Zertifikat"))]
    NoCertificate,
    #[error("{}", tr("Zum Zertifikat fehlt der private Schlüssel"))]
    NoKey,
    #[error("{}", tr("Der private Schlüssel gehört nicht zu diesem Zertifikat"))]
    KeyMismatch,
    #[error("{}", trf("Format wird nicht unterstützt ({detail})", &[("detail", .0)]))]
    Unsupported(String),
    #[error("{}", trf("Kein gültiges Zertifikat oder kein gültiger Schlüssel ({detail})", &[("detail", .0)]))]
    Invalid(String),
}

/// Zertifikat samt privatem Schlüssel für die TLS-Client-Anmeldung. Billig klonbar; `Debug`
/// zeigt nur Inhaber und Fingerabdruck, nie den Schlüssel.
#[derive(Clone)]
pub struct ClientIdentity {
    certified: Arc<CertifiedKey>,
    /// Schlüssel als PKCS#8 (für [`to_pkcs12`](Self::to_pkcs12)); wird beim Freigeben überschrieben.
    pkcs8: Arc<Zeroizing<Vec<u8>>>,
    protected: bool,
}

impl fmt::Debug for ClientIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let info = self.info();
        f.debug_struct("ClientIdentity")
            .field("subject", &info.subject)
            .field("fingerprint", &info.fingerprint.as_hex())
            .finish_non_exhaustive()
    }
}

impl ClientIdentity {
    /// Liest eine PKCS#12-Datei. Eine leere Passphrase ist erlaubt (manche Exporte haben keine).
    pub fn from_pkcs12(data: &[u8], passphrase: &Secret) -> Result<Self, ClientCertError> {
        use p12_keystore::error::Error as P12;
        use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
        let mut last = None;
        for policy in [Pkcs12ImportPolicy::Strict, Pkcs12ImportPolicy::Relaxed] {
            let store =
                KeyStore::from_pkcs12(data, passphrase.expose(), policy).map_err(|e| match e {
                    P12::MacError(_) | P12::UnpadError | P12::Pkcs5Error(_) => {
                        if passphrase.is_empty() {
                            ClientCertError::PassphraseNeeded
                        } else {
                            ClientCertError::WrongPassphrase
                        }
                    }
                    P12::UnsupportedEncryptionScheme | P12::UnsupportedMacAlgorithm => {
                        ClientCertError::Unsupported(e.to_string())
                    }
                    other => ClientCertError::Invalid(other.to_string()),
                })?;
            let Some((_, chain)) = store.private_key_chain() else {
                last = Some(ClientCertError::NoKey);
                continue;
            };
            if chain.certs().is_empty() {
                last = Some(ClientCertError::NoCertificate);
                continue;
            }
            let certs = chain
                .certs()
                .iter()
                .map(|c| CertificateDer::from(c.as_der().to_vec()))
                .collect();
            let key = Zeroizing::new(chain.key().as_der().to_vec());
            return Self::build(certs, Key::Pkcs8(key), true);
        }
        Err(last.unwrap_or(ClientCertError::NoKey))
    }

    /// Liest PEM: Zertifikat(e) aus `certs`, den Schlüssel aus `key` oder – ohne `key` – aus
    /// derselben Datei. `passphrase` nur für einen verschlüsselten Schlüssel.
    pub fn from_pem(
        certs: &[u8],
        key: Option<&[u8]>,
        passphrase: Option<&Secret>,
    ) -> Result<Self, ClientCertError> {
        let blocks = pem_blocks(certs)?;
        let chain: Vec<CertificateDer<'static>> = blocks
            .iter()
            .filter(|b| b.label == "CERTIFICATE")
            .map(|b| CertificateDer::from(b.data.to_vec()))
            .collect();
        if chain.is_empty() {
            return Err(ClientCertError::NoCertificate);
        }
        let key_blocks = match key {
            Some(k) => pem_blocks(k)?,
            None => blocks,
        };
        let mut found = None;
        for b in key_blocks {
            if b.encrypted_legacy {
                return Err(ClientCertError::Unsupported(
                    tr("altes verschlüsseltes PEM-Format, bitte als PKCS#8 oder PKCS#12 speichern")
                        .into(),
                ));
            }
            found = match b.label.as_str() {
                "PRIVATE KEY" => Some((Key::Pkcs8(b.data), false)),
                "RSA PRIVATE KEY" => Some((Key::Pkcs1(b.data), false)),
                "EC PRIVATE KEY" => Some((Key::Sec1(b.data), false)),
                "ENCRYPTED PRIVATE KEY" => {
                    let pass = passphrase
                        .filter(|p| !p.is_empty())
                        .ok_or(ClientCertError::PassphraseNeeded)?;
                    Some((Key::Pkcs8(decrypt_pkcs8(&b.data, pass)?), true))
                }
                _ => continue,
            };
            break;
        }
        let (key, protected) = found.ok_or(ClientCertError::NoKey)?;
        Self::build(chain, key, protected)
    }

    /// Liest die Dateien aus den Kontoeinstellungen (blockierend – nicht im UI-Thread).
    /// PKCS#12 und PEM werden am Inhalt erkannt.
    pub fn load(cert: &ClientCert, passphrase: Option<&Secret>) -> Result<Self, ClientCertError> {
        let data = Zeroizing::new(read(&cert.path)?);
        if looks_like_pem(&data) {
            let key = match &cert.key_path {
                Some(path) => Some(Zeroizing::new(read(path)?)),
                None => None,
            };
            Self::from_pem(&data, key.as_deref().map(Vec::as_slice), passphrase)
        } else {
            let empty = Secret::default();
            Self::from_pkcs12(&data, passphrase.unwrap_or(&empty))
        }
    }

    fn build(
        chain: Vec<CertificateDer<'static>>,
        key: Key,
        protected: bool,
    ) -> Result<Self, ClientCertError> {
        let pkcs8 = key.to_pkcs8()?;
        let der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8.to_vec()));
        let provider: Arc<CryptoProvider> = crate::crypto_provider();
        let certified = CertifiedKey::from_der(chain, der, &provider).map_err(|e| match e {
            rustls::Error::InconsistentKeys(_) => ClientCertError::KeyMismatch,
            other => ClientCertError::Invalid(other.to_string()),
        })?;
        Ok(Self {
            certified: Arc::new(certified),
            pkcs8: Arc::new(pkcs8),
            protected,
        })
    }

    /// Kam das Zertifikat aus einer passphrasegeschützten Quelle? Wenn nicht, legt die
    /// Oberfläche mit [`to_pkcs12`](Self::to_pkcs12) eine geschützte Kopie an, statt auf die
    /// Datei zu verweisen.
    pub fn protected(&self) -> bool {
        self.protected
    }

    /// Angaben zum Anzeigen (Inhaber, Aussteller, Gültigkeit, Fingerabdruck).
    pub fn info(&self) -> CertInfo {
        let ee = self
            .certified
            .cert
            .first()
            .cloned()
            .unwrap_or_else(|| CertificateDer::from(Vec::new()));
        CertInfo::parse(&ee, CertProblem::Other(String::new()))
    }

    /// Die Kette, wie sie an den Server geht (Inhaber zuerst).
    pub fn chain(&self) -> &[CertificateDer<'static>] {
        &self.certified.cert
    }

    /// Schreibt Zertifikat(e) und Schlüssel als PKCS#12 (AES-256, PBKDF2/SHA-256), geschützt mit
    /// `passphrase` – für die eigene Kopie eines ungeschützten PEM-Schlüssels.
    pub fn to_pkcs12(&self, passphrase: &Secret) -> Result<Vec<u8>, ClientCertError> {
        use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, PrivateKey, PrivateKeyChain};
        let key = PrivateKey::from_der(&self.pkcs8)
            .map_err(|e| ClientCertError::Invalid(e.to_string()))?;
        let certs = self
            .certified
            .cert
            .iter()
            .map(|c| Certificate::from_der(c.as_ref()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| ClientCertError::Invalid(e.to_string()))?;
        let id = crate::fingerprint(&self.certified.cert[0]);
        let chain = PrivateKeyChain::new(id.as_hex().as_bytes(), key, certs);
        let mut store = KeyStore::new();
        store.add_entry("franko", KeyStoreEntry::PrivateKeyChain(chain));
        store
            .writer(passphrase.expose())
            .encryption_iterations(100_000)
            .mac_iterations(100_000)
            .write()
            .map_err(|e| ClientCertError::Invalid(e.to_string()))
    }

    pub(crate) fn resolver(&self) -> Arc<dyn ResolvesClientCert> {
        Arc::new(Resolver(self.certified.clone()))
    }
}

/// Zufällige Passphrase für eine eigene PKCS#12-Kopie (32 Byte, Base64).
pub fn random_passphrase() -> Secret {
    use rand::RngCore as _;
    let mut raw = Zeroizing::new([0u8; 32]);
    rand::thread_rng().fill_bytes(raw.as_mut());
    Secret::new(B64.encode(raw.as_ref()))
}

/// Gibt immer dasselbe Zertifikat zurück, wenn der Server eins verlangt.
#[derive(Debug)]
struct Resolver(Arc<CertifiedKey>);

impl ResolvesClientCert for Resolver {
    fn resolve(
        &self,
        _root_hint_subjects: &[&[u8]],
        _sigschemes: &[SignatureScheme],
    ) -> Option<Arc<CertifiedKey>> {
        tracing::info!("Server verlangt ein Client-Zertifikat – wird gesendet");
        Some(self.0.clone())
    }

    fn has_certs(&self) -> bool {
        true
    }
}

fn read(path: &Path) -> Result<Vec<u8>, ClientCertError> {
    std::fs::read(path).map_err(|e| ClientCertError::Io(e.kind().to_string()))
}

fn looks_like_pem(data: &[u8]) -> bool {
    let start = data
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(data.len());
    data[start..].starts_with(b"-----BEGIN ")
}

// ------------------------------------------------------------------------------------------------
// Schlüssel

enum Key {
    Pkcs8(Zeroizing<Vec<u8>>),
    Pkcs1(Zeroizing<Vec<u8>>),
    Sec1(Zeroizing<Vec<u8>>),
}

/// OID rsaEncryption (1.2.840.113549.1.1.1) mit NULL-Parametern, als AlgorithmIdentifier-Inhalt.
const RSA_ALG: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00,
];
/// OID id-ecPublicKey (1.2.840.10045.2.1).
const EC_ALG: &[u8] = &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];

impl Key {
    /// Alles auf PKCS#8 bringen (das braucht PKCS#12); prüft dabei, ob ring den Schlüssel kennt.
    fn to_pkcs8(&self) -> Result<Zeroizing<Vec<u8>>, ClientCertError> {
        let invalid = |what: &str| ClientCertError::Invalid(what.to_owned());
        let out = match self {
            Key::Pkcs8(der) => der.clone(),
            // Ob der Inhalt stimmt, prüft ring beim Laden (`CertifiedKey::from_der`).
            Key::Pkcs1(der) => {
                if der.first() != Some(&0x30) {
                    return Err(invalid("PKCS#1"));
                }
                wrap_pkcs8(RSA_ALG, der)
            }
            Key::Sec1(der) => {
                let curve = sec1_curve(der).ok_or_else(|| {
                    ClientCertError::Unsupported(tr("EC-Schlüssel ohne Kurvenangabe").into())
                })?;
                let mut alg = EC_ALG.to_vec();
                alg.extend_from_slice(&curve);
                wrap_pkcs8(&alg, der)
            }
        };
        Ok(out)
    }
}

/// `PrivateKeyInfo ::= SEQUENCE { 0, AlgorithmIdentifier, OCTET STRING key }` (RFC 5208).
fn wrap_pkcs8(algorithm: &[u8], key: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut body = Zeroizing::new(vec![0x02, 0x01, 0x00]);
    body.extend_from_slice(&der_tlv(0x30, algorithm));
    body.extend_from_slice(&der_tlv(0x04, key));
    Zeroizing::new(der_tlv(0x30, &body))
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes: Vec<u8> = len
            .to_be_bytes()
            .into_iter()
            .skip_while(|b| *b == 0)
            .collect();
        out.push(0x80 | bytes.len() as u8);
        out.extend_from_slice(&bytes);
    }
    out.extend_from_slice(content);
    out
}

/// Liest ein DER-Element: (Tag, Inhalt, Rest).
fn der_read(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = input.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        let len = rest[..n]
            .iter()
            .fold(0usize, |acc, b| (acc << 8) | usize::from(*b));
        (len, &rest[n..])
    };
    (rest.len() >= len).then(|| (tag, &rest[..len], &rest[len..]))
}

/// Kurven-OID (als vollständiges DER-Element) aus `ECPrivateKey` (RFC 5915), Feld `[0]`.
fn sec1_curve(der: &[u8]) -> Option<Vec<u8>> {
    let (tag, mut body, _) = der_read(der)?;
    if tag != 0x30 {
        return None;
    }
    while !body.is_empty() {
        let (tag, content, rest) = der_read(body)?;
        if tag == 0xa0 {
            let (oid_tag, _, _) = der_read(content)?;
            return (oid_tag == 0x06).then(|| content.to_vec());
        }
        body = rest;
    }
    None
}

fn decrypt_pkcs8(der: &[u8], passphrase: &Secret) -> Result<Zeroizing<Vec<u8>>, ClientCertError> {
    let info = pkcs8::EncryptedPrivateKeyInfoRef::try_from(der)
        .map_err(|e| ClientCertError::Invalid(e.to_string()))?;
    let doc = info
        .decrypt(passphrase.expose().as_bytes())
        .map_err(|e| match e {
            pkcs8::Error::EncryptedPrivateKey(pkcs8::pkcs5::Error::UnsupportedAlgorithm {
                ..
            }) => ClientCertError::Unsupported(e.to_string()),
            _ => ClientCertError::WrongPassphrase,
        })?;
    Ok(Zeroizing::new(doc.as_bytes().to_vec()))
}

// ------------------------------------------------------------------------------------------------
// PEM

struct PemBlock {
    label: String,
    data: Zeroizing<Vec<u8>>,
    /// Altes OpenSSL-Format mit `Proc-Type: 4,ENCRYPTED`.
    encrypted_legacy: bool,
}

/// Zerlegt PEM-Text in Blöcke; Text außerhalb der Blöcke wird übersprungen.
fn pem_blocks(data: &[u8]) -> Result<Vec<PemBlock>, ClientCertError> {
    let text = std::str::from_utf8(data)
        .map_err(|_| ClientCertError::Invalid(tr("PEM ist kein Text").into()))?;
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(label) = line
            .trim()
            .strip_prefix("-----BEGIN ")
            .and_then(|l| l.strip_suffix("-----"))
        else {
            continue;
        };
        let end = format!("-----END {label}-----");
        let mut body = Zeroizing::new(String::new());
        let mut encrypted_legacy = false;
        let mut closed = false;
        for line in lines.by_ref() {
            let line = line.trim();
            if line == end {
                closed = true;
                break;
            }
            if line.starts_with("Proc-Type:") && line.contains("ENCRYPTED") {
                encrypted_legacy = true;
            }
            if line.contains(':') {
                continue; // Kopfzeilen (Proc-Type, DEK-Info)
            }
            body.push_str(line);
        }
        if !closed {
            return Err(ClientCertError::Invalid(trf(
                "PEM-Block „{label}“ ohne Ende",
                &[("label", &label)],
            )));
        }
        let data = Zeroizing::new(B64.decode(body.as_bytes()).map_err(|_| {
            ClientCertError::Invalid(trf("PEM-Block „{label}“ beschädigt", &[("label", &label)]))
        })?);
        out.push(PemBlock {
            label: label.to_owned(),
            data,
            encrypted_legacy,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use rustls::pki_types::pem::PemObject;

    use super::*;
    use crate::testing::fixtures_dir;

    fn file(name: &str) -> Vec<u8> {
        std::fs::read(fixtures_dir().join(name)).unwrap()
    }

    fn pass() -> Secret {
        Secret::new("franko-test")
    }

    #[test]
    fn pkcs12_modern_and_legacy() {
        for name in ["client.p12", "client-legacy.p12"] {
            let id = ClientIdentity::from_pkcs12(&file(name), &pass()).unwrap();
            assert!(id.protected(), "{name}");
            assert!(id.info().subject.contains("franko-client"), "{name}");
            assert_eq!(id.chain().len(), 2, "{name}: Inhaber und CA");
            assert_eq!(
                id.info().fingerprint,
                crate::fingerprint(&CertificateDer::from_pem_slice(&file("client.crt")).unwrap())
            );
        }
        assert_eq!(
            ClientIdentity::from_pkcs12(&file("client.p12"), &Secret::new("falsch")).unwrap_err(),
            ClientCertError::WrongPassphrase
        );
        assert_eq!(
            ClientIdentity::from_pkcs12(&file("client.p12"), &Secret::default()).unwrap_err(),
            ClientCertError::PassphraseNeeded
        );
        assert!(matches!(
            ClientIdentity::from_pkcs12(b"kein pkcs12", &pass()),
            Err(ClientCertError::Invalid(_))
        ));
    }

    #[test]
    fn pem_key_formats() {
        let crt = file("client.crt");
        let plain = ClientIdentity::from_pem(&crt, Some(&file("client.key")), None).unwrap();
        assert!(!plain.protected(), "unverschlüsselter Schlüssel");
        let sec1 = ClientIdentity::from_pem(&crt, Some(&file("client-sec1.key")), None).unwrap();
        assert_eq!(sec1.info().fingerprint, plain.info().fingerprint);
        assert_eq!(*sec1.pkcs8.as_slice().first().unwrap(), 0x30);
        let enc =
            ClientIdentity::from_pem(&crt, Some(&file("client-enc.key")), Some(&pass())).unwrap();
        assert!(enc.protected());
        assert_eq!(
            ClientIdentity::from_pem(&crt, Some(&file("client-enc.key")), None).unwrap_err(),
            ClientCertError::PassphraseNeeded
        );
        assert_eq!(
            ClientIdentity::from_pem(&crt, Some(&file("client-enc.key")), Some(&Secret::new("x")))
                .unwrap_err(),
            ClientCertError::WrongPassphrase
        );
        let rsa =
            ClientIdentity::from_pem(&file("client-rsa.crt"), Some(&file("client-rsa.key")), None)
                .unwrap();
        assert!(rsa.info().subject.contains("franko-client-rsa"));
        // Zertifikat und Schlüssel in einer Datei.
        let mut both = crt.clone();
        both.extend_from_slice(&file("client.key"));
        ClientIdentity::from_pem(&both, None, None).unwrap();
    }

    #[test]
    fn pem_problems_are_named() {
        let crt = file("client.crt");
        assert_eq!(
            ClientIdentity::from_pem(&crt, None, None).unwrap_err(),
            ClientCertError::NoKey
        );
        assert_eq!(
            ClientIdentity::from_pem(&file("client.key"), None, None).unwrap_err(),
            ClientCertError::NoCertificate
        );
        assert_eq!(
            ClientIdentity::from_pem(&crt, Some(&file("client-foreign.key")), None).unwrap_err(),
            ClientCertError::KeyMismatch
        );
        let legacy = b"-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAAAA\n-----END RSA PRIVATE KEY-----\n";
        assert!(matches!(
            ClientIdentity::from_pem(&crt, Some(legacy), None),
            Err(ClientCertError::Unsupported(_))
        ));
        assert!(matches!(
            ClientIdentity::from_pem(b"-----BEGIN CERTIFICATE-----\nAAAA\n", None, None),
            Err(ClientCertError::Invalid(_))
        ));
    }

    #[test]
    fn unprotected_pem_becomes_protected_pkcs12() {
        let plain =
            ClientIdentity::from_pem(&file("client-rsa.crt"), Some(&file("client-rsa.key")), None)
                .unwrap();
        let secret = random_passphrase();
        assert_eq!(secret.expose().len(), 44);
        let p12 = plain.to_pkcs12(&secret).unwrap();
        let back = ClientIdentity::from_pkcs12(&p12, &secret).unwrap();
        assert!(back.protected());
        assert_eq!(back.info().fingerprint, plain.info().fingerprint);
        assert_eq!(
            ClientIdentity::from_pkcs12(&p12, &Secret::new("falsch")).unwrap_err(),
            ClientCertError::WrongPassphrase
        );
    }

    #[test]
    fn load_detects_the_format_and_debug_hides_the_key() {
        let dir = fixtures_dir();
        let p12 = ClientIdentity::load(
            &ClientCert {
                path: dir.join("client.p12"),
                key_path: None,
            },
            Some(&pass()),
        )
        .unwrap();
        let pem = ClientIdentity::load(
            &ClientCert {
                path: dir.join("client.crt"),
                key_path: Some(dir.join("client-enc.key")),
            },
            Some(&pass()),
        )
        .unwrap();
        assert_eq!(p12.info().fingerprint, pem.info().fingerprint);
        let debug = format!("{p12:?}");
        assert!(debug.contains("franko-client"), "{debug}");
        assert!(!debug.to_lowercase().contains("key:"), "{debug}");
        assert!(matches!(
            ClientIdentity::load(
                &ClientCert {
                    path: dir.join("gibt-es-nicht.p12"),
                    key_path: None
                },
                None
            ),
            Err(ClientCertError::Io(_))
        ));
    }
}
