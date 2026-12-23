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
//! - **Schlüssel in Mails (ADR 0023):** [`receive_keys`] nimmt `Autocrypt:` und angehängte
//!   Schlüssel entgegen, [`open_message`] Gossip und Anhänge im verschlüsselten Teil. Je nach
//!   [`franko_core::settings::KeyOffers`] werden sie angeboten ([`KeyStore::offers`]), gleich
//!   angenommen oder verworfen; verschlüsselt wird nur an angenommene. Ausgehend:
//!   [`KeyStore::autocrypt_for`], [`OpenPgpHeader`], Gossip und geschützte Kopfzeilen über
//!   [`Protection`].
//! - **Finden:** Web Key Directory ([`wkd_urls`]).
//! - **Eigene Schlüssel pflegen (ADR 0023 §5, §6):** Ablauf nach
//!   [`DEFAULT_VALIDITY_YEARS`] Jahren, [`KeyStore::extend_openpgp`],
//!   [`KeyStore::add_openpgp_user_id`], [`KeyStore::revoke_openpgp`] (Widerrufszertifikat liegt
//!   ab Erzeugen bzw. Import bereit), Veröffentlichungsstand ([`Publication`]), WKD-Dateien,
//!   Web-Key-Service- und Setup-Mails ([`wks`]).
//!
//! Grenzen (V1): keine Sperrlisten/OCSP; eigene S/MIME-Schlüssel nur RSA; keine ECDH-Empfänger
//! und kein AuthEnvelopedData (AES-GCM) bei S/MIME; kein bzip2, kein PBMAC1 bei PKCS#12; Krypto
//! wird nur in der obersten MIME-Ebene erkannt; geschützte Kopfzeilen (RFC 9788) nur beim
//! Verschlüsseln, ohne Legacy Display.

mod detect;
mod discovery;
mod error;
mod lifecycle;
pub mod mime;
mod open;
mod openpgp;
mod pkcs;
mod protect;
mod publish;
mod smime;
mod store;
mod trust;
mod types;
pub mod wks;

pub use detect::{CryptoKind, detect};
pub use discovery::{
    Autocrypt, OpenPgpHeader, Preference, WkdUrls, attached_keys, has_fingerprint, has_key_for,
    wkd_hash, wkd_urls,
};
pub use error::{CryptoError, Result};
pub use lifecycle::{DEFAULT_VALIDITY_YEARS, RevocationReason, expiry_after};
pub use open::{Encryption, OpenContext, Opened, decryption_keys, open_message, receive_keys};
pub use openpgp::KdfStrength;
pub use protect::{Protection, protect_entity, protect_message};
pub use publish::{
    Publication, PublishState, PublishTarget, WkdFile, confirmation_link, confirmation_names_key,
};
pub use store::{
    KeySource, KeyStore, MAX_HEADER_KEY_SIZE, MAX_KEY_SIZE, Offer, PassphraseSource, Peer,
    Received, TofuRecord, UnlockedKey, generate_passphrase,
};
pub use trust::TrustAnchors;
pub use types::*;
