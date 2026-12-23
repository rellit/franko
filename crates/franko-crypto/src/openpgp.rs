//! OpenPGP mit rPGP (`pgp`, ADR 0009): Schlüssel erzeugen, lesen,
//! schützen; signieren, verschlüsseln, entschlüsseln und Signaturen prüfen.
//!
//! Hier fällt nur das technische Ergebnis; das Vertrauensurteil (Siegel) trifft
//! [`crate::KeyStore`] mit Trust on first use.

use std::io::Cursor;

use pgp::composed::{
    ArmorOptions, DecryptionOptions, Deserializable, DetachedSignature, EncryptionCaps, Esk,
    KeyType, Message, MessageBuilder, PublicOrSecret, SecretKeyParamsBuilder, SignedKeyDetails,
    SignedPublicKey, SignedPublicSubKey, SignedSecretKey, SubkeyParamsBuilder, TheRing,
};
use pgp::crypto::ecc_curve::ECCCurve;
use pgp::crypto::hash::HashAlgorithm;
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::packet::{PublicKeyEncryptedSessionKey, Signature};
use pgp::types::{
    CompressionAlgorithm, EcdhPublicParams, ExpirationDuration, KeyDetails, Password, PublicParams,
    S2kParams, SignedUser, SigningKey, StringToKey,
};
use smallvec_shim::smallvec;
use zeroize::Zeroizing;

use crate::error::{CryptoError, Result};
use crate::types::{KeyInfo, KeyRef};

/// Kleiner Ersatz für `smallvec!`, damit `franko-crypto` nicht direkt von `smallvec` abhängt.
mod smallvec_shim {
    macro_rules! smallvec {
        ($($x:expr),* $(,)?) => { [$($x),*].into_iter().collect() };
    }
    pub(crate) use smallvec;
}

/// Wie aufwendig Passphrasen abgeleitet werden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KdfStrength {
    /// Für echte Schlüssel.
    #[default]
    Normal,
    /// Nur für Tests: schnell und schwach.
    Weak,
}

/// Hex-Fingerprint (Großbuchstaben).
pub(crate) fn fingerprint_hex(k: &impl KeyDetails) -> String {
    format!("{:X}", k.fingerprint())
}

/// Hex-Key-ID (Großbuchstaben, 16 Zeichen).
pub(crate) fn key_id_hex(k: &impl KeyDetails) -> String {
    hex_upper(k.legacy_key_id().as_ref())
}

pub(crate) fn hex_upper(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn pgp_err(e: pgp::errors::Error) -> CryptoError {
    CryptoError::Malformed(e.to_string())
}

fn io_err(e: std::io::Error) -> CryptoError {
    CryptoError::Malformed(e.to_string())
}

// ------------------------------------------------------------------------------------------------
// Schlüssel lesen

/// Liest öffentliche und geheime Schlüssel: binär oder ASCII-Armor, auch mehrere Blöcke
/// hintereinander. Aufgeräumt wie bei [`clean`], dann werden die Bindungssignaturen geprüft;
/// ungültige Schlüssel sind ein Fehler.
pub(crate) fn parse_keys(data: &[u8]) -> Result<Vec<PublicOrSecret>> {
    let mut out = Vec::new();
    let blocks = armor_blocks(data);
    if blocks.is_empty() {
        let (iter, _) = PublicOrSecret::from_reader_many(Cursor::new(data.to_vec()))
            .map_err(CryptoError::invalid_key)?;
        for k in iter {
            out.push(k.map_err(CryptoError::invalid_key)?);
        }
    } else {
        for block in blocks {
            let (iter, _) = PublicOrSecret::from_reader_many(Cursor::new(block))
                .map_err(CryptoError::invalid_key)?;
            for k in iter {
                out.push(k.map_err(CryptoError::invalid_key)?);
            }
        }
    }
    if out.is_empty() {
        return Err(CryptoError::InvalidKey("no OpenPGP key found".into()));
    }
    for k in &mut out {
        match k {
            PublicOrSecret::Public(p) => *p = clean(p),
            PublicOrSecret::Secret(s) => {
                s.details = clean_details(&s.details, &Owner::of(&s.primary_key));
            }
        }
        k.verify_bindings().map_err(CryptoError::invalid_key)?;
    }
    Ok(out)
}

/// `-----BEGIN PGP PUBLIC KEY BLOCK-----` … `-----END …-----`, je Block.
fn armor_blocks(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = data;
    while let Some(start) = crate::mime::find(rest, b"-----BEGIN PGP ") {
        let after = &rest[start..];
        let Some(end_marker) = crate::mime::find(after, b"-----END PGP ") else {
            break;
        };
        let tail = &after[end_marker + 13..];
        let close = crate::mime::find(tail, b"-----")
            .map(|n| end_marker + 13 + n + 5)
            .unwrap_or(after.len());
        out.push(after[..close].to_vec());
        rest = &after[close..];
    }
    out
}

/// Adressen aus den User-IDs (`Name <a@b>` oder nur `a@b`), Kleinbuchstaben, ohne Doppelte.
pub(crate) fn emails(key: &SignedPublicKey) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for uid in user_ids(key) {
        if let Some(a) = crate::mime::address_of(&uid)
            && !out.contains(&a)
        {
            out.push(a);
        }
    }
    out
}

pub(crate) fn user_ids(key: &SignedPublicKey) -> Vec<String> {
    key.details
        .users
        .iter()
        .map(|u| String::from_utf8_lossy(u.id.id()).into_owned())
        .collect()
}

fn algorithm_name(params: &PublicParams) -> String {
    match params {
        PublicParams::RSA(p) => {
            use rsa::traits::PublicKeyParts as _;
            format!("RSA {}", p.key.n().bits())
        }
        PublicParams::EdDSALegacy(_) | PublicParams::Ed25519(_) => "Ed25519".into(),
        PublicParams::Ed448(_) => "Ed448".into(),
        PublicParams::X25519(_) => "X25519".into(),
        PublicParams::X448(_) => "X448".into(),
        PublicParams::ECDH(p) => match p {
            EcdhPublicParams::Curve25519Legacy { .. } => "Cv25519".into(),
            other => format!("ECDH {:?}", other.curve()),
        },
        PublicParams::ECDSA(p) => format!("ECDSA {:?}", p.curve()),
        PublicParams::DSA(_) => "DSA".into(),
        PublicParams::Elgamal(_) => "Elgamal".into(),
        _ => "?".into(),
    }
}

/// Ablaufzeitpunkt aus der neuesten Selbstsignatur (Unix-Sekunden).
fn primary_expiry(key: &SignedPublicKey) -> Option<i64> {
    let created = i64::from(key.primary_key.created_at().as_secs());
    let sig = key
        .details
        .users
        .iter()
        .flat_map(|u| u.signatures.iter())
        .chain(key.details.direct_signatures.iter())
        .filter(|s| s.key_expiration_time().is_some())
        .max_by_key(|s| s.created().map(|t| t.as_secs()).unwrap_or(0))?;
    duration_secs(sig.key_expiration_time()).map(|d| created + d)
}

fn duration_secs(d: Option<ExpirationDuration>) -> Option<i64> {
    match d? {
        ExpirationDuration::NoExpiration => None,
        ExpirationDuration::Expiring { duration } => Some(i64::from(duration.get())),
    }
}

fn subkey_expiry(sub: &SignedPublicSubKey) -> Option<i64> {
    let created = i64::from(sub.key.created_at().as_secs());
    let sig = sub
        .signatures
        .iter()
        .max_by_key(|s| s.created().map(|t| t.as_secs()).unwrap_or(0))?;
    duration_secs(sig.key_expiration_time()).map(|d| created + d)
}

fn subkey_revoked(sub: &SignedPublicSubKey) -> bool {
    sub.signatures
        .iter()
        .any(|s| s.typ() == Some(pgp::packet::SignatureType::SubkeyRevocation))
}

/// Widerrufen (eine Widerrufssignatur des Primärschlüssels, die sich prüfen lässt).
pub(crate) fn revoked(key: &SignedPublicKey) -> bool {
    key.details
        .revocation_signatures
        .iter()
        .any(|s| s.verify_key(&key.primary_key).is_ok())
}

fn primary_flags_allow_sign(key: &SignedPublicKey) -> bool {
    let sigs: Vec<&Signature> = key
        .details
        .users
        .iter()
        .flat_map(|u| u.signatures.iter())
        .chain(key.details.direct_signatures.iter())
        .collect();
    // Ohne Key-Flags darf der Primärschlüssel signieren, wenn sein Algorithmus es kann.
    let flagged = sigs.iter().any(|s| s.key_flags().sign());
    let any_flags = sigs
        .iter()
        .any(|s| !s.key_flags().to_owned().is_empty_flags());
    flagged || (!any_flags && key.primary_key.algorithm().can_sign())
}

trait FlagsExt {
    fn is_empty_flags(&self) -> bool;
}

impl FlagsExt for pgp::packet::KeyFlags {
    fn is_empty_flags(&self) -> bool {
        !(self.sign()
            || self.certify()
            || self.encrypt_comms()
            || self.encrypt_storage()
            || self.authentication())
    }
}

/// Hat der Schlüssel diesen Fingerprint – als Primär- oder als Unterschlüssel (Signaturen nennen
/// den Unterschlüssel, der signiert hat)? `want` in Großbuchstaben ohne Leerzeichen.
pub(crate) fn has_fingerprint(key: &SignedPublicKey, want: &str) -> bool {
    fingerprint_hex(&key.primary_key) == want
        || key
            .public_subkeys
            .iter()
            .any(|s| fingerprint_hex(&s.key) == want)
}

/// Unterschlüssel zum Verschlüsseln: gültig zum Zeitpunkt `now`, nicht widerrufen, mit
/// passendem Verwendungszweck; der jüngste gewinnt.
pub(crate) fn encryption_subkey(key: &SignedPublicKey, now: i64) -> Option<&SignedPublicSubKey> {
    key.public_subkeys
        .iter()
        .filter(|s| s.key.algorithm().can_encrypt())
        .filter(|s| {
            s.signatures.iter().any(|sig| {
                let f = sig.key_flags();
                f.encrypt_comms() || f.encrypt_storage()
            })
        })
        .filter(|s| !subkey_revoked(s))
        .filter(|s| subkey_expiry(s).is_none_or(|e| e > now))
        .max_by_key(|s| s.key.created_at().as_secs())
}

/// Angaben für die Oberfläche.
pub(crate) fn key_info(key: &SignedPublicKey, has_secret: bool, now: i64) -> KeyInfo {
    let primary = algorithm_name(key.primary_key.public_params());
    let enc = encryption_subkey(key, now);
    let algorithm = match enc.map(|s| algorithm_name(s.key.public_params())) {
        Some(sub) if sub != primary => format!("{primary}/{sub}"),
        _ => primary,
    };
    KeyInfo {
        key: KeyRef::openpgp(fingerprint_hex(&key.primary_key)),
        user_ids: user_ids(key),
        emails: emails(key),
        algorithm,
        created: i64::from(key.primary_key.created_at().as_secs()),
        expires: primary_expiry(key),
        has_secret,
        can_sign: primary_flags_allow_sign(key)
            || key.public_subkeys.iter().any(|s| {
                s.key.algorithm().can_sign() && s.signatures.iter().any(|g| g.key_flags().sign())
            }),
        can_encrypt: enc.is_some(),
        revoked: revoked(key),
        cert: None,
    }
}

// ------------------------------------------------------------------------------------------------
// Aufräumen, verkleinern, zusammenführen (ADR 0023)

/// Fingerprint und Key-ID eines Primärschlüssels, um Eigensignaturen zu erkennen.
struct Owner {
    fpr: String,
    id: String,
}

impl Owner {
    fn of(primary: &impl KeyDetails) -> Self {
        Self {
            fpr: fingerprint_hex(primary),
            id: key_id_hex(primary),
        }
    }

    /// Hat dieser Schlüssel die Signatur selbst ausgestellt (Eigensignatur)?
    fn issued(&self, sig: &Signature) -> bool {
        sig.issuer_fingerprint()
            .iter()
            .any(|f| format!("{f:X}") == self.fpr)
            || sig
                .issuer_key_id()
                .iter()
                .any(|k| hex_upper(k.as_ref()) == self.id)
    }
}

fn is_self_signature(sig: &Signature, key: &SignedPublicKey) -> bool {
    Owner::of(&key.primary_key).issued(sig)
}

fn sig_time(sig: &Signature) -> u32 {
    sig.created().map(|t| t.as_secs()).unwrap_or(0)
}

/// Nur Eigensignaturen; User-IDs ohne Eigensignatur und User-Attribute fallen weg.
fn clean_details(details: &SignedKeyDetails, issuer: &Owner) -> SignedKeyDetails {
    let own = |s: &&Signature| issuer.issued(s);
    SignedKeyDetails {
        revocation_signatures: details
            .revocation_signatures
            .iter()
            .filter(own)
            .cloned()
            .collect(),
        direct_signatures: details
            .direct_signatures
            .iter()
            .filter(own)
            .cloned()
            .collect(),
        users: details
            .users
            .iter()
            .map(|u| SignedUser {
                id: u.id.clone(),
                signatures: u.signatures.iter().filter(own).cloned().collect(),
            })
            .filter(|u| !u.signatures.is_empty())
            .collect(),
        user_attributes: Vec::new(),
    }
}

/// Import-Hygiene: Beglaubigungen Dritter und User-Attribute (Fotos) fallen weg, ebenso
/// User-IDs ohne Eigensignatur und Widerrufe fremder Schlüssel. Schützt vor aufgeblähten
/// Schlüsseln (Key-Flooding), hält die Ablage klein – und rPGP prüft beim Lesen alle
/// Beglaubigungen gegen den Schlüssel selbst, fremde würden den Import scheitern lassen.
pub(crate) fn clean(key: &SignedPublicKey) -> SignedPublicKey {
    SignedPublicKey {
        primary_key: key.primary_key.clone(),
        details: clean_details(&key.details, &Owner::of(&key.primary_key)),
        public_subkeys: key.public_subkeys.clone(),
    }
}

/// Nur die User-IDs mit dieser Adresse (für Schlüssel aus Verzeichnissen und Mails: die übrigen
/// Adressen bestätigt die Quelle nicht). `None`, wenn keine passt.
pub(crate) fn only_email(key: &SignedPublicKey, email: &str) -> Option<SignedPublicKey> {
    let email = email.trim().to_ascii_lowercase();
    let mut out = key.clone();
    out.details.users.retain(|u| {
        crate::mime::address_of(&String::from_utf8_lossy(u.id.id())).as_deref()
            == Some(email.as_str())
    });
    (!out.details.users.is_empty()).then_some(out)
}

/// Unterschlüssel zum Signieren: gültig, nicht widerrufen, mit Key-Flag „signieren“; der
/// jüngste gewinnt.
fn signing_subkey(key: &SignedPublicKey, now: i64) -> Option<&SignedPublicSubKey> {
    key.public_subkeys
        .iter()
        .filter(|s| s.key.algorithm().can_sign())
        .filter(|s| s.signatures.iter().any(|g| g.key_flags().sign()))
        .filter(|s| !subkey_revoked(s))
        .filter(|s| subkey_expiry(s).is_none_or(|e| e > now))
        .max_by_key(|s| s.key.created_at().as_secs())
}

/// Verkleinerter Schlüssel für die `Autocrypt:`-Kopfzeile (Autocrypt Level 1, 2.1.1):
/// Primärschlüssel, aktueller Signier- und Verschlüsselungsunterschlüssel, nur die User-ID mit
/// `email`, jeweils mit der neuesten Eigensignatur. `None` ohne passende User-ID oder ohne
/// gültigen Verschlüsselungsunterschlüssel.
pub(crate) fn minimize(key: &SignedPublicKey, email: &str, now: i64) -> Option<SignedPublicKey> {
    let newest = |sigs: &[Signature]| {
        sigs.iter()
            .filter(|s| is_self_signature(s, key))
            .max_by_key(|s| sig_time(s))
            .cloned()
    };
    let email = email.trim().to_ascii_lowercase();
    let user = key.details.users.iter().find(|u| {
        crate::mime::address_of(&String::from_utf8_lossy(u.id.id())).as_deref()
            == Some(email.as_str())
    })?;
    let user = SignedUser {
        id: user.id.clone(),
        signatures: vec![newest(&user.signatures)?],
    };
    let mut subkeys = Vec::new();
    let enc = encryption_subkey(key, now)?;
    if let Some(sign) = signing_subkey(key, now)
        && fingerprint_hex(&sign.key) != fingerprint_hex(&enc.key)
    {
        subkeys.push(sign);
    }
    subkeys.push(enc);
    let public_subkeys = subkeys
        .into_iter()
        .map(|s| SignedPublicSubKey {
            key: s.key.clone(),
            signatures: s
                .signatures
                .iter()
                .filter(|g| g.typ() == Some(pgp::packet::SignatureType::SubkeyBinding))
                .max_by_key(|g| sig_time(g))
                .cloned()
                .into_iter()
                .collect(),
        })
        .collect();
    Some(SignedPublicKey {
        primary_key: key.primary_key.clone(),
        details: SignedKeyDetails {
            revocation_signatures: key
                .details
                .revocation_signatures
                .iter()
                .filter(|s| is_self_signature(s, key))
                .cloned()
                .collect(),
            direct_signatures: newest(&key.details.direct_signatures).into_iter().collect(),
            users: vec![user],
            user_attributes: Vec::new(),
        },
        public_subkeys,
    })
}

/// Führt zwei Fassungen desselben Schlüssels zusammen (gleicher Fingerprint): alle User-IDs,
/// Unterschlüssel und Signaturen beider, ohne Doppelte. So kommen verlängerte Ablaufzeiten,
/// neue Unterschlüssel und Widerrufe an, ohne dass etwas verloren geht.
pub(crate) fn merge(old: &SignedPublicKey, new: &SignedPublicKey) -> SignedPublicKey {
    use pgp::ser::Serialize as _;
    fn union(a: &[Signature], b: &[Signature]) -> Vec<Signature> {
        let mut out: Vec<Signature> = a.to_vec();
        let mut seen: Vec<Vec<u8>> = a.iter().filter_map(|s| s.to_bytes().ok()).collect();
        for s in b {
            let Ok(bytes) = s.to_bytes() else { continue };
            if !seen.contains(&bytes) {
                seen.push(bytes);
                out.push(s.clone());
            }
        }
        out
    }
    let mut users = old.details.users.clone();
    for u in &new.details.users {
        match users.iter_mut().find(|o| o.id.id() == u.id.id()) {
            Some(o) => o.signatures = union(&o.signatures, &u.signatures),
            None => users.push(u.clone()),
        }
    }
    let mut subkeys = old.public_subkeys.clone();
    for s in &new.public_subkeys {
        let fpr = fingerprint_hex(&s.key);
        match subkeys.iter_mut().find(|o| fingerprint_hex(&o.key) == fpr) {
            Some(o) => o.signatures = union(&o.signatures, &s.signatures),
            None => subkeys.push(s.clone()),
        }
    }
    SignedPublicKey {
        primary_key: old.primary_key.clone(),
        details: SignedKeyDetails {
            revocation_signatures: union(
                &old.details.revocation_signatures,
                &new.details.revocation_signatures,
            ),
            direct_signatures: union(
                &old.details.direct_signatures,
                &new.details.direct_signatures,
            ),
            users,
            user_attributes: old.details.user_attributes.clone(),
        },
        public_subkeys: subkeys,
    }
}

/// Key-ID des Primärschlüssels (16 Hex-Zeichen), etwa für `OpenPGP_0x….asc`.
pub(crate) fn primary_key_id(key: &SignedPublicKey) -> String {
    key_id_hex(&key.primary_key)
}

/// Passt eine Signatur (Aussteller-Fingerprint oder Key-ID) zu diesem Schlüssel oder einem
/// seiner Unterschlüssel?
pub(crate) fn matches_issuer(key: &SignedPublicKey, issuer: &Issuer) -> bool {
    let fprs = std::iter::once(fingerprint_hex(&key.primary_key))
        .chain(key.public_subkeys.iter().map(|s| fingerprint_hex(&s.key)));
    let ids = std::iter::once(key_id_hex(&key.primary_key))
        .chain(key.public_subkeys.iter().map(|s| key_id_hex(&s.key)));
    fprs.into_iter().any(|f| issuer.fingerprints.contains(&f))
        || ids.into_iter().any(|i| issuer.key_ids.contains(&i))
}

// ------------------------------------------------------------------------------------------------
// Eigene Schlüssel

fn s2k(strength: KdfStrength) -> S2kParams {
    let mut rng = rand::thread_rng();
    match strength {
        KdfStrength::Normal => S2kParams::new_default(&mut rng, pgp::types::KeyVersion::V4),
        KdfStrength::Weak => {
            use rand::RngCore as _;
            let mut iv = vec![0u8; 16];
            rng.fill_bytes(&mut iv);
            S2kParams::Cfb {
                sym_alg: SymmetricKeyAlgorithm::AES256,
                s2k: StringToKey::new_iterated(&mut rng, HashAlgorithm::Sha256, 1),
                iv: iv.into(),
            }
        }
    }
}

pub(crate) fn password(secret: &franko_core::secret::Secret) -> Password {
    Password::from(secret.expose())
}

/// Erzeugt Ed25519 (Primärschlüssel: zertifizieren, signieren) + Cv25519 (verschlüsseln) als
/// v4-Schlüssel, wie GnuPG ihn erzeugt – damit lesen ihn auch ältere GnuPG-Versionen. Gültig
/// für [`crate::DEFAULT_VALIDITY_YEARS`] Jahre; dazu ein Widerrufszertifikat zum Aufbewahren.
#[cfg(test)]
pub(crate) fn generate(
    name: &str,
    email: &str,
    passphrase: &franko_core::secret::Secret,
    strength: KdfStrength,
) -> Result<(SignedSecretKey, pgp::packet::Signature)> {
    generate_at(name, email, passphrase, strength, None)
}

/// Wie [`generate`], erzeugt zum Zeitpunkt `at` (Unix-Sekunden; `None`: jetzt).
pub(crate) fn generate_at(
    name: &str,
    email: &str,
    passphrase: &franko_core::secret::Secret,
    strength: KdfStrength,
    at: Option<i64>,
) -> Result<(SignedSecretKey, pgp::packet::Signature)> {
    if passphrase.expose().is_empty() {
        return Err(CryptoError::EmptyPassphrase);
    }
    let uid = if name.trim().is_empty() {
        format!("<{}>", email.trim())
    } else {
        format!("{} <{}>", name.trim(), email.trim())
    };
    let mut sub = SubkeyParamsBuilder::default();
    sub.key_type(KeyType::ECDH(ECCCurve::Curve25519Legacy))
        .can_encrypt(EncryptionCaps::All);
    let mut params = SecretKeyParamsBuilder::default();
    if let Some(at) = at {
        let at = crate::lifecycle::timestamp(at)?;
        sub.created_at(at);
        params.created_at(at);
    }
    let sub = sub.build().map_err(CryptoError::invalid_key)?;
    let params = params
        .key_type(KeyType::Ed25519Legacy)
        .can_certify(true)
        .can_sign(true)
        .primary_user_id(uid)
        .preferred_symmetric_algorithms(smallvec![
            SymmetricKeyAlgorithm::AES256,
            SymmetricKeyAlgorithm::AES128
        ])
        .preferred_hash_algorithms(smallvec![HashAlgorithm::Sha256, HashAlgorithm::Sha512])
        .preferred_compression_algorithms(smallvec![
            CompressionAlgorithm::ZLIB,
            CompressionAlgorithm::ZIP
        ])
        .subkeys(vec![sub])
        .build()
        .map_err(CryptoError::invalid_key)?;
    let mut key = params
        .generate(rand::thread_rng())
        .map_err(CryptoError::invalid_key)?;
    let created = i64::from(key.primary_key.created_at().as_secs());
    let until = crate::lifecycle::expiry_after(created, crate::DEFAULT_VALIDITY_YEARS);
    crate::lifecycle::set_expiry(&mut key, until, created)?;
    let revocation =
        crate::lifecycle::revocation(&key, crate::RevocationReason::Unspecified, created)?;
    protect(&mut key, &Password::empty(), passphrase, strength)?;
    Ok((key, revocation))
}

/// Schützt einen geheimen Schlüssel neu: entsperrt mit `current`, sperrt mit `new` (S2K, AES-256).
pub(crate) fn protect(
    key: &mut SignedSecretKey,
    current: &Password,
    new: &franko_core::secret::Secret,
    strength: KdfStrength,
) -> Result<()> {
    if new.expose().is_empty() {
        return Err(CryptoError::EmptyPassphrase);
    }
    unlock_in_place(key, current)?;
    let pw = password(new);
    key.primary_key
        .set_password_with_s2k(&pw, s2k(strength))
        .map_err(CryptoError::invalid_key)?;
    for sub in &mut key.secret_subkeys {
        sub.key
            .set_password_with_s2k(&pw, s2k(strength))
            .map_err(CryptoError::invalid_key)?;
    }
    Ok(())
}

/// Entfernt den Passphrasenschutz (nur im Speicher); falsche Passphrase → Fehler.
pub(crate) fn unlock_in_place(key: &mut SignedSecretKey, pw: &Password) -> Result<()> {
    key.primary_key
        .remove_password(pw)
        .map_err(|_| CryptoError::WrongPassphrase)?;
    for sub in &mut key.secret_subkeys {
        sub.key
            .remove_password(pw)
            .map_err(|_| CryptoError::WrongPassphrase)?;
    }
    Ok(())
}

/// Ist der Schlüssel überhaupt geschützt (alle geheimen Teile)?
pub(crate) fn is_protected(key: &SignedSecretKey) -> bool {
    use pgp::types::SecretParams;
    matches!(key.primary_key.secret_params(), SecretParams::Encrypted(_))
        && key
            .secret_subkeys
            .iter()
            .all(|s| matches!(s.key.secret_params(), SecretParams::Encrypted(_)))
}

pub(crate) fn armored_public(key: &SignedPublicKey) -> Result<String> {
    key.to_armored_string(ArmorOptions::default())
        .map_err(CryptoError::invalid_key)
}

pub(crate) fn armored_secret(key: &SignedSecretKey) -> Result<String> {
    key.to_armored_string(ArmorOptions::default())
        .map_err(CryptoError::invalid_key)
}

pub(crate) fn binary_public(key: &SignedPublicKey) -> Result<Vec<u8>> {
    use pgp::ser::Serialize as _;
    key.to_bytes().map_err(CryptoError::invalid_key)
}

// ------------------------------------------------------------------------------------------------
// Signieren und verschlüsseln

/// Signierender (Unter-)Schlüssel eines entsperrten geheimen Schlüssels.
fn signing_key(key: &SignedSecretKey) -> Result<&dyn SigningKey> {
    let public = key.to_public_key();
    if let Some(sub) = key
        .secret_subkeys
        .iter()
        .find(|s| s.key.algorithm().can_sign() && s.signatures.iter().any(|g| g.key_flags().sign()))
    {
        return Ok(&sub.key);
    }
    if primary_flags_allow_sign(&public) {
        return Ok(&key.primary_key);
    }
    Err(CryptoError::CannotSign)
}

/// Abgetrennte Signatur (binär über die Bytes, SHA-256), ASCII-Armor mit CRLF.
pub(crate) fn sign_detached(data: &[u8], key: &SignedSecretKey) -> Result<Vec<u8>> {
    // `Box<&dyn SigningKey>` implementiert `SigningKey`, `&dyn SigningKey` nicht.
    let signer: Box<&dyn SigningKey> = Box::new(signing_key(key)?);
    let sig = DetachedSignature::sign_binary_data(
        rand::thread_rng(),
        &signer,
        &Password::empty(),
        HashAlgorithm::Sha256,
        data,
    )
    .map_err(CryptoError::protect)?;
    let armored = sig
        .to_armored_bytes(ArmorOptions::default())
        .map_err(CryptoError::protect)?;
    Ok(crate::mime::normalize_crlf(&armored))
}

/// Verschlüsselt (SEIPDv1, AES-256 – das lesen alle verbreiteten Programme) an die
/// Verschlüsselungs-Unterschlüssel der Empfänger; mit `signer` zugleich signiert (RFC 3156,
/// 6.2: eine OpenPGP-Nachricht, signiert und verschlüsselt).
pub(crate) fn encrypt(
    data: &[u8],
    recipients: &[&SignedPublicKey],
    signer: Option<&SignedSecretKey>,
    now: i64,
) -> Result<Vec<u8>> {
    let mut rng = rand::thread_rng();
    let mut builder = MessageBuilder::from_bytes("", data.to_vec())
        .seipd_v1(&mut rng, SymmetricKeyAlgorithm::AES256);
    for r in recipients {
        let sub = encryption_subkey(r, now).ok_or_else(|| {
            CryptoError::MissingKeys(emails(r).into_iter().take(1).collect::<Vec<_>>())
        })?;
        builder
            .encrypt_to_key(&mut rng, sub)
            .map_err(CryptoError::protect)?;
    }
    if let Some(key) = signer {
        let signing = signing_key(key)?;
        builder.sign(signing, Password::empty(), HashAlgorithm::Sha256);
    }
    let armored = builder
        .to_armored_string(&mut rng, ArmorOptions::default())
        .map_err(CryptoError::protect)?;
    Ok(crate::mime::normalize_crlf(armored.as_bytes()))
}

// ------------------------------------------------------------------------------------------------
// Prüfen und entschlüsseln

/// Wer eine Signatur ausgestellt hat (Hex, Großbuchstaben).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Issuer {
    pub fingerprints: Vec<String>,
    pub key_ids: Vec<String>,
}

impl Issuer {
    fn of(sig: &Signature) -> Self {
        Self {
            fingerprints: sig
                .issuer_fingerprint()
                .into_iter()
                .map(|f| format!("{f:X}"))
                .collect(),
            key_ids: sig
                .issuer_key_id()
                .into_iter()
                .map(|k| hex_upper(k.as_ref()))
                .collect(),
        }
    }

    /// Bestes Kennzeichen für die Anzeige: Fingerprint, sonst Key-ID.
    pub fn display(&self) -> String {
        self.fingerprints
            .first()
            .or(self.key_ids.first())
            .cloned()
            .unwrap_or_default()
    }
}

/// Technisches Ergebnis einer Signaturprüfung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    Good,
    Bad(String),
    NoKey,
    Unsupported(String),
}

#[derive(Debug, Clone)]
pub(crate) struct PgpCheck {
    pub issuer: Issuer,
    pub key: Option<SignedPublicKey>,
    pub outcome: Outcome,
    pub created: Option<i64>,
}

/// Sucht den öffentlichen Schlüssel zu einer Signatur.
pub(crate) type Lookup<'a> = &'a dyn Fn(&Issuer) -> Option<SignedPublicKey>;

/// Ein (Unter-)Schlüssel, der eine Signatur prüfen kann.
pub(crate) enum Cand<'a> {
    Primary(&'a pgp::packet::PublicKey),
    Sub(&'a SignedPublicSubKey),
}

/// Prüft mit dem (Unter-)Schlüssel, der zur Signatur passt.
fn check_with(
    sig: &Signature,
    lookup: Lookup<'_>,
    verify: impl Fn(&Cand<'_>) -> pgp::errors::Result<()>,
) -> PgpCheck {
    let issuer = Issuer::of(sig);
    let created = sig.created().map(|t| i64::from(t.as_secs()));
    let Some(key) = lookup(&issuer) else {
        return PgpCheck {
            issuer,
            key: None,
            outcome: Outcome::NoKey,
            created,
        };
    };
    let mut candidates: Vec<Cand<'_>> = Vec::new();
    let hit = |fpr: String, id: String| {
        issuer.fingerprints.contains(&fpr) || issuer.key_ids.contains(&id)
    };
    if hit(
        fingerprint_hex(&key.primary_key),
        key_id_hex(&key.primary_key),
    ) {
        candidates.push(Cand::Primary(&key.primary_key));
    }
    for s in &key.public_subkeys {
        if hit(fingerprint_hex(&s.key), key_id_hex(&s.key)) {
            candidates.push(Cand::Sub(s));
        }
    }
    let outcome = if candidates.is_empty() {
        Outcome::NoKey
    } else {
        let mut last = String::new();
        let mut good = false;
        for c in &candidates {
            match verify(c) {
                Ok(()) => {
                    good = true;
                    break;
                }
                Err(e) => last = e.to_string(),
            }
        }
        if good {
            Outcome::Good
        } else if last.contains("nsupported") || last.contains("not yet implemented") {
            Outcome::Unsupported(last)
        } else {
            Outcome::Bad(last)
        }
    };
    drop(candidates);
    PgpCheck {
        issuer,
        key: Some(key),
        outcome,
        created,
    }
}

/// Prüft abgetrennte Signaturen (`application/pgp-signature`) über `data`.
pub(crate) fn verify_detached(
    signature: &[u8],
    data: &[u8],
    lookup: Lookup<'_>,
) -> Result<Vec<PgpCheck>> {
    let (sigs, _) =
        DetachedSignature::from_reader_many(Cursor::new(signature.to_vec())).map_err(pgp_err)?;
    let mut out = Vec::new();
    for sig in sigs {
        let sig = sig.map_err(pgp_err)?;
        let s = sig.signature.clone();
        out.push(check_with(&s, lookup, |c| match c {
            Cand::Primary(k) => s.verify(*k, data),
            Cand::Sub(k) => s.verify(*k, data),
        }));
    }
    if out.is_empty() {
        return Err(CryptoError::Malformed("no OpenPGP signature".into()));
    }
    Ok(out)
}

/// Ein entsperrter geheimer Schlüssel für [`read_message`].
pub(crate) struct Secret<'a> {
    pub key: &'a SignedSecretKey,
}

/// Empfänger einer verschlüsselten Nachricht (Key-IDs bzw. Fingerprints, Hex).
pub(crate) fn recipients(data: &[u8]) -> Result<Vec<String>> {
    let msg = parse_message(data)?;
    let Message::Encrypted { esk, .. } = &msg else {
        return Ok(Vec::new());
    };
    Ok(esk
        .iter()
        .filter_map(|e| match e {
            Esk::PublicKeyEncryptedSessionKey(p) => pkesk_id(p),
            Esk::SymKeyEncryptedSessionKey(_) => None,
        })
        .collect())
}

fn pkesk_id(p: &PublicKeyEncryptedSessionKey) -> Option<String> {
    if let Ok(Some(f)) = p.fingerprint() {
        return Some(format!("{f:X}"));
    }
    p.id().ok().map(|id| hex_upper(id.as_ref()))
}

fn parse_message(data: &[u8]) -> Result<Message<'static>> {
    let armored = crate::mime::find(data, b"-----BEGIN PGP").is_some();
    if armored {
        let (m, _) = Message::from_armor(Cursor::new(data.to_vec())).map_err(pgp_err)?;
        Ok(m)
    } else {
        Message::from_bytes(Cursor::new(data.to_vec())).map_err(pgp_err)
    }
}

/// Obergrenze für den entpackten Inhalt einer Nachricht. Wenige hundert Byte bzip2 können sich zu
/// Gigabytes entpacken; ohne Grenze ginge dabei der Speicher aus.
const MAX_PLAIN: u64 = 256 * 1024 * 1024;

/// Liest eine OpenPGP-Nachricht: entschlüsselt (falls nötig, mit einem der Schlüssel),
/// entpackt (höchstens [`MAX_PLAIN`]) und prüft eingebettete Signaturen. Der Klartext bleibt im
/// Speicher.
pub(crate) fn read_message(
    data: &[u8],
    keys: &[Secret<'_>],
    lookup: Lookup<'_>,
) -> Result<(Zeroizing<Vec<u8>>, Vec<PgpCheck>, bool)> {
    read_message_up_to(data, keys, lookup, MAX_PLAIN)
}

fn read_message_up_to(
    data: &[u8],
    keys: &[Secret<'_>],
    lookup: Lookup<'_>,
    max: u64,
) -> Result<(Zeroizing<Vec<u8>>, Vec<PgpCheck>, bool)> {
    let mut msg = parse_message(data)?;
    let encrypted = msg.is_encrypted();
    if encrypted {
        if keys.is_empty() {
            return Err(CryptoError::NoSecretKey);
        }
        let empty = Password::empty();
        let ring = TheRing {
            secret_keys: keys.iter().map(|k| k.key).collect(),
            key_passwords: keys.iter().map(|_| &empty).collect(),
            decrypt_options: DecryptionOptions::new().enable_gnupg_aead(),
            ..Default::default()
        };
        msg = match msg.decrypt_the_ring(ring, true) {
            Ok((m, _)) => m,
            Err(pgp::errors::Error::MissingKey) => return Err(CryptoError::NoSecretKey),
            Err(e) => return Err(CryptoError::Decrypt(e.to_string())),
        };
    }
    let mut guard = 0;
    while msg.is_compressed() && guard < 8 {
        msg = msg.decompress().map_err(pgp_err)?;
        guard += 1;
    }
    if msg.is_signed() {
        msg = msg.decompress().map_err(pgp_err)?;
    }
    if msg.is_encrypted() {
        return Err(CryptoError::Unsupported("nested OpenPGP encryption".into()));
    }
    let mut plain = Zeroizing::new(Vec::new());
    {
        use std::io::Read as _;
        // Ein Byte mehr als erlaubt: So endet eine Nachricht mit genau `max` Bytes regulär (die
        // Prüfung am Ende des Datenstroms läuft mit), eine größere fällt auf.
        (&mut msg)
            .take(max.saturating_add(1))
            .read_to_end(&mut plain)
            .map_err(|e| {
                if encrypted {
                    CryptoError::Decrypt(e.to_string())
                } else {
                    io_err(e)
                }
            })?;
    }
    if plain.len() as u64 > max {
        return Err(CryptoError::TooLarge);
    }
    let mut checks = Vec::new();
    if let Message::Signed { reader, .. } = &msg {
        let n = reader.num_signatures().map_err(io_err)?;
        for i in 0..n {
            let Some(sig) = reader.signature(i).map_err(io_err)? else {
                continue;
            };
            let sig = sig.clone();
            checks.push(check_with(&sig, lookup, |c| {
                match c {
                    Cand::Primary(k) => msg.verify_nested_explicit(i, *k),
                    Cand::Sub(k) => msg.verify_nested_explicit(i, *k),
                }
                .map(|_| ())
            }));
        }
    }
    Ok((plain, checks, encrypted))
}

/// Klarsignierter Text (`-----BEGIN PGP SIGNED MESSAGE-----`, nur lesen): signierter Text in
/// der Originalkodierung und Prüfergebnisse. Byte-genau, damit auch Latin-1-Text prüfbar bleibt.
pub(crate) fn verify_cleartext(
    armored: &[u8],
    lookup: Lookup<'_>,
) -> Result<(Vec<u8>, Vec<PgpCheck>)> {
    let data = crate::mime::normalize_crlf(armored);
    let begin = crate::mime::find(&data, b"-----BEGIN PGP SIGNED MESSAGE-----")
        .ok_or_else(|| CryptoError::Malformed("no cleartext signature".into()))?;
    let after = &data[begin..];
    // Armor-Kopfzeilen („Hash: …“) bis zur Leerzeile.
    let text_start = crate::mime::find(after, b"\r\n\r\n")
        .map(|n| n + 4)
        .ok_or_else(|| CryptoError::Malformed("cleartext without header end".into()))?;
    let rest = &after[text_start..];
    let sig_start = crate::mime::find(rest, b"\r\n-----BEGIN PGP SIGNATURE-----")
        .ok_or_else(|| CryptoError::Malformed("cleartext without signature".into()))?;
    let text = &rest[..sig_start];
    let signature = &rest[sig_start + 2..];
    // Dash-Escaping entfernen, Leerraum am Zeilenende gehört nicht zur Signatur.
    let mut lines: Vec<Vec<u8>> = Vec::new();
    for line in text.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let line = line.strip_prefix(b"- ").unwrap_or(line);
        lines.push(line.to_vec());
    }
    let shown = lines.join(&b"\r\n"[..]);
    let signed: Vec<u8> = lines
        .iter()
        .map(|l| {
            let end = l
                .iter()
                .rposition(|b| *b != b' ' && *b != b'\t')
                .map(|p| p + 1)
                .unwrap_or(0);
            l[..end].to_vec()
        })
        .collect::<Vec<_>>()
        .join(&b"\r\n"[..]);
    let checks = verify_detached(signature, &signed, lookup)?;
    Ok((shown, checks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use franko_core::secret::Secret as Pass;

    fn fixture_bytes(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/crypto")
            .join(name);
        std::fs::read(path).unwrap()
    }

    /// Über [`parse_keys`], also schon aufgeräumt.
    fn public_fixture(name: &str) -> SignedPublicKey {
        match parse_keys(&fixture_bytes(name)).unwrap().remove(0) {
            PublicOrSecret::Public(p) => p,
            PublicOrSecret::Secret(s) => s.to_public_key(),
        }
    }

    fn third_party(key: &SignedPublicKey) -> usize {
        key.details
            .users
            .iter()
            .flat_map(|u| &u.signatures)
            .filter(|s| !is_self_signature(s, key))
            .count()
    }

    #[test]
    fn clean_drops_third_party_certifications_and_only_email_filters() {
        // Roh gelesen: zwei Beglaubigungen von rsa@example.org.
        let (raw, _) =
            SignedPublicKey::from_armor_single(Cursor::new(fixture_bytes("pgp-multi.pub.asc")))
                .unwrap();
        assert_eq!(third_party(&raw), 2);
        let cleaned = clean(&raw);
        assert_eq!(third_party(&cleaned), 0);
        assert_eq!(cleaned.details.users.len(), 2);
        // Der Import räumt vor der Prüfung auf (sonst scheitert rPGP an den fremden Signaturen).
        assert_eq!(third_party(&public_fixture("pgp-multi.pub.asc")), 0);
        let one = only_email(&cleaned, "Multi@Example.org").unwrap();
        assert_eq!(emails(&one), vec!["multi@example.org"]);
        assert!(only_email(&cleaned, "nobody@example.org").is_none());
    }

    #[test]
    fn minimize_keeps_one_user_id_and_current_subkeys() {
        let pw = Pass::new("geheim");
        let key = generate("Test", "test@example.org", &pw, KdfStrength::Weak)
            .unwrap()
            .0
            .to_public_key();
        let min = minimize(&key, "TEST@example.org", 0).unwrap();
        assert_eq!(min.details.users.len(), 1);
        assert_eq!(min.details.users[0].signatures.len(), 1);
        assert_eq!(min.public_subkeys.len(), 1);
        assert!(encryption_subkey(&min, 0).is_some());
        assert!(minimize(&key, "other@example.org", 0).is_none());

        let multi = public_fixture("pgp-multi.pub.asc");
        let min = minimize(&multi, "zweit@example.org", 1_800_000_000).unwrap();
        assert_eq!(emails(&min), vec!["zweit@example.org"]);
        assert_eq!(third_party(&min), 0);
        assert!(binary_public(&min).unwrap().len() < binary_public(&multi).unwrap().len());
    }

    #[test]
    fn merge_unites_without_duplicates() {
        let multi = clean(&public_fixture("pgp-multi.pub.asc"));
        let min = minimize(&multi, "zweit@example.org", 1_800_000_000).unwrap();
        let merged = merge(&min, &multi);
        assert_eq!(merged.details.users.len(), 2);
        assert_eq!(merged.public_subkeys.len(), multi.public_subkeys.len());
        let sigs = |k: &SignedPublicKey| -> usize {
            k.details.users.iter().map(|u| u.signatures.len()).sum()
        };
        assert_eq!(sigs(&merged), sigs(&multi));
        let twice = merge(&multi, &multi);
        assert_eq!(
            binary_public(&twice).unwrap(),
            binary_public(&multi).unwrap()
        );
    }

    #[test]
    fn generate_sign_encrypt_roundtrip() {
        let pw = Pass::new("geheim");
        let (mut key, _) = generate("Test", "test@example.org", &pw, KdfStrength::Weak).unwrap();
        assert!(is_protected(&key));
        let public = key.to_public_key();
        let info = key_info(&public, true, 0);
        assert_eq!(info.emails, vec!["test@example.org"]);
        assert_eq!(info.user_ids, vec!["Test <test@example.org>"]);
        assert_eq!(info.algorithm, "Ed25519/Cv25519");
        assert!(info.can_sign && info.can_encrypt);
        assert!(matches!(
            unlock_in_place(&mut key.clone(), &Password::from("falsch")),
            Err(CryptoError::WrongPassphrase)
        ));
        unlock_in_place(&mut key, &password(&pw)).unwrap();

        let data = b"Content-Type: text/plain\r\n\r\nHallo\r\n";
        let sig = sign_detached(data, &key).unwrap();
        let lookup = |i: &Issuer| matches_issuer(&public, i).then(|| public.clone());
        let checks = verify_detached(&sig, data, &lookup).unwrap();
        assert_eq!(checks[0].outcome, Outcome::Good);
        let checks = verify_detached(&sig, b"anders", &lookup).unwrap();
        assert!(matches!(checks[0].outcome, Outcome::Bad(_)));

        let enc = encrypt(data, &[&public], Some(&key), 0).unwrap();
        assert_eq!(recipients(&enc).unwrap().len(), 1);
        let (plain, checks, encrypted) =
            read_message(&enc, &[Secret { key: &key }], &lookup).unwrap();
        assert!(encrypted);
        assert_eq!(plain.as_slice(), data);
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].outcome, Outcome::Good);
        assert!(matches!(
            read_message(&enc, &[], &lookup),
            Err(CryptoError::NoSecretKey)
        ));
    }

    #[test]
    fn unpacking_stops_at_the_limit() {
        let data = vec![0u8; 100_000];
        let mut builder = MessageBuilder::from_bytes("", data.clone());
        builder.compression(CompressionAlgorithm::BZip2);
        let packed = builder.to_vec(rand::thread_rng()).unwrap();
        assert!(packed.len() < 500, "{}", packed.len());

        let lookup = |_: &Issuer| None;
        let (plain, _, encrypted) = read_message_up_to(&packed, &[], &lookup, 100_000).unwrap();
        assert!(!encrypted);
        assert_eq!(plain.as_slice(), data);
        assert!(matches!(
            read_message_up_to(&packed, &[], &lookup, 99_999),
            Err(CryptoError::TooLarge)
        ));
    }

    #[test]
    fn armor_blocks_split() {
        let data = b"x\n-----BEGIN PGP PUBLIC KEY BLOCK-----\nA\n-----END PGP PUBLIC KEY BLOCK-----\ny\n-----BEGIN PGP PUBLIC KEY BLOCK-----\nB\n-----END PGP PUBLIC KEY BLOCK-----\n";
        let blocks = armor_blocks(data);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[1].ends_with(b"-----END PGP PUBLIC KEY BLOCK-----"));
    }
}
