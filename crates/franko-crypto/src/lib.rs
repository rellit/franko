//! OpenPGP, S/MIME, Schlüsselverwaltung (M12, ADR 0009).
//!
//! OpenPGP mit rPGP (`pgp`, ohne bzip2), S/MIME mit RustCrypto `cms` und eigener MIME- und
//! Prüfschicht. Kein Netz: WKD-Abruf und Schlüsselbund macht die App.
//!
//! - **Erkennen:** [`detect`] liefert den [`CryptoKind`] einer Mail.
//! - **Lesen:** [`open_message`] entschlüsselt (nur im Speicher), prüft Signaturen und bewertet
//!   sie für die Siegel ([`Verdict`], [`Seal`], [`Notes`]). Fehlt ein entsperrter Schlüssel,
//!   kommt [`CryptoError::Locked`] mit den Schlüsseln, für die die Passphrase gebraucht wird
//!   (vorab: [`decryption_keys`]).
//! - **Versand:** [`protect_message`] signiert und/oder verschlüsselt eine fertig gebaute Mail;
//!   verschlüsselt wird immer auch an den eigenen Schlüssel. Die Kopie für „Gesendet“ bekommt
//!   dieselbe geschützte Entität: [`mime::with_entity_of`].
//! - **Schlüssel:** [`KeyStore`] – erzeugen (Ed25519/Cv25519), importieren (OpenPGP, PKCS#12,
//!   PEM), exportieren, löschen, Trust on first use, vertraute Zertifikate, entsperren.
//! - **Vertrauen:** [`TrustAnchors`] für S/MIME-Ketten (Systemwurzeln oder eigene).
//! - **Finden:** [`Autocrypt`]-Kopfzeilen, Web Key Directory ([`wkd_urls`]).
//!
//! Grenzen (V1): keine Sperrlisten/OCSP; eigene S/MIME-Schlüssel nur RSA; keine ECDH-Empfänger
//! und kein AuthEnvelopedData (AES-GCM) bei S/MIME; kein bzip2, kein PBMAC1 bei PKCS#12; Krypto
//! wird nur in der obersten MIME-Ebene erkannt; geschützte Kopfzeilen (RFC 9788) nur lesen.

mod detect;
mod discovery;
mod error;
pub mod mime;
mod open;
mod openpgp;
mod pkcs;
mod protect;
mod smime;
mod store;
mod trust;
mod types;

pub use detect::{CryptoKind, detect};
pub use discovery::{Autocrypt, WkdUrls, wkd_hash, wkd_urls};
pub use error::{CryptoError, Result};
pub use open::{Encryption, OpenContext, Opened, decryption_keys, open_message};
pub use openpgp::KdfStrength;
pub use protect::{Protection, protect_entity, protect_message};
pub use store::{
    KeySource, KeyStore, PassphraseSource, TofuRecord, UnlockedKey, generate_passphrase,
};
pub use trust::TrustAnchors;
pub use types::*;
