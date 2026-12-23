//! Lebenszeit eigener OpenPGP-Schlüssel (ADR 0023 §6): Ablauf setzen und verlängern, Adresse
//! hinzufügen, widerrufen.
//!
//! Alle Funktionen arbeiten mit dem geschützten geheimen Schlüssel und seiner Passphrase; die
//! geheimen Teile werden dabei nicht entsperrt abgelegt. Neue Eigensignaturen übernehmen die
//! Angaben der bisher neuesten (Key-Flags, Algorithmen, eingebettete Rücksignaturen) und ersetzen
//! nur Zeitpunkt und Ablauf – die neueste gilt.

use std::num::NonZero;

use pgp::composed::SignedSecretKey;
use pgp::packet::{
    RevocationCode, Signature, SignatureConfig, SignatureType, Subpacket, SubpacketData,
    SubpacketType, UserId,
};
use pgp::types::{
    ExpirationDuration, KeyDetails, PacketHeaderVersion, Password, SignedUser, SigningKey, Tag,
    Timestamp,
};

use crate::error::{CryptoError, Result};

/// So lange gilt ein neuer Schlüssel (ADR 0023: drei Jahre).
pub const DEFAULT_VALIDITY_YEARS: u32 = 3;

/// Ein Jahr in Sekunden (365 Tage, wie GnuPG `1y`).
const YEAR: i64 = 365 * 86_400;

/// Warum ein Schlüssel widerrufen wird (RFC 9580, 5.2.3.31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevocationReason {
    /// Der geheime Schlüssel ist in fremde Hände geraten.
    Compromised,
    /// Durch einen neuen Schlüssel ersetzt.
    Superseded,
    /// Wird nicht mehr genutzt.
    Retired,
    /// Ohne Angabe (vorab erzeugtes Widerrufszertifikat).
    Unspecified,
}

impl RevocationReason {
    fn code(self) -> RevocationCode {
        match self {
            Self::Compromised => RevocationCode::KeyCompromised,
            Self::Superseded => RevocationCode::KeySuperseded,
            Self::Retired => RevocationCode::KeyRetired,
            Self::Unspecified => RevocationCode::NoReason,
        }
    }
}

/// Ablauf `years` Jahre nach `now` (Unix-Sekunden).
pub fn expiry_after(now: i64, years: u32) -> i64 {
    now + i64::from(years) * YEAR
}

pub(crate) fn timestamp(secs: i64) -> Result<Timestamp> {
    u32::try_from(secs)
        .map(Timestamp::from_secs)
        .map_err(|_| CryptoError::InvalidKey("time out of range".into()))
}

/// Dauer von `created` bis `until` als Ablauf-Subpaket.
fn expiration(created: u32, until: i64) -> Result<ExpirationDuration> {
    let secs = until - i64::from(created);
    let secs = u32::try_from(secs)
        .ok()
        .and_then(NonZero::new)
        .ok_or_else(|| CryptoError::InvalidKey("expiry before creation".into()))?;
    Ok(ExpirationDuration::Expiring { duration: secs })
}

fn pgp_err(e: pgp::errors::Error) -> CryptoError {
    CryptoError::InvalidKey(e.to_string())
}

/// Neueste Eigensignatur in `sigs` (vom Primärschlüssel ausgestellt, mit Konfiguration).
fn newest<'a>(sigs: &'a [Signature], key: &SignedSecretKey) -> Option<&'a Signature> {
    sigs.iter()
        .filter(|s| s.config().is_some() && by_self(s, key))
        .max_by_key(|s| s.created().map(|t| t.as_secs()).unwrap_or(0))
}

/// Eine neue Signaturkonfiguration nach dem Vorbild von `old`: gleiche Angaben, neuer
/// Zeitpunkt, `expires` als Ablauf (`None`: Ablauf wie bisher), ohne `drop`.
fn renewed(
    old: &SignatureConfig,
    typ: SignatureType,
    key: &SignedSecretKey,
    now: Timestamp,
    expires: Option<ExpirationDuration>,
    drop: &[SubpacketType],
) -> Result<SignatureConfig> {
    let mut config = SignatureConfig::v4(typ, key.primary_key.algorithm(), old.hash_alg);
    let mut had_expiry = false;
    for sp in &old.hashed_subpackets {
        let kind = sp.typ();
        if drop.contains(&kind) {
            continue;
        }
        match (&sp.data, expires) {
            (SubpacketData::SignatureCreationTime(_), _) => {
                config.hashed_subpackets.push(
                    Subpacket::regular(SubpacketData::SignatureCreationTime(now))
                        .map_err(pgp_err)?,
                );
            }
            (SubpacketData::KeyExpirationTime(_), Some(e)) => {
                had_expiry = true;
                config.hashed_subpackets.push(
                    Subpacket::regular(SubpacketData::KeyExpirationTime(e)).map_err(pgp_err)?,
                );
            }
            _ => config.hashed_subpackets.push(sp.clone()),
        }
    }
    if !config
        .hashed_subpackets
        .iter()
        .any(|s| matches!(s.data, SubpacketData::SignatureCreationTime(_)))
    {
        config.hashed_subpackets.insert(
            0,
            Subpacket::regular(SubpacketData::SignatureCreationTime(now)).map_err(pgp_err)?,
        );
    }
    if let (Some(e), false) = (expires, had_expiry) {
        config
            .hashed_subpackets
            .push(Subpacket::regular(SubpacketData::KeyExpirationTime(e)).map_err(pgp_err)?);
    }
    config.unhashed_subpackets = vec![
        Subpacket::regular(SubpacketData::IssuerKeyId(key.primary_key.legacy_key_id()))
            .map_err(pgp_err)?,
    ];
    Ok(config)
}

fn is_certification(t: SignatureType) -> bool {
    matches!(
        t,
        SignatureType::CertGeneric
            | SignatureType::CertPersona
            | SignatureType::CertCasual
            | SignatureType::CertPositive
    )
}

fn by_self(sig: &Signature, key: &SignedSecretKey) -> bool {
    let fpr = key.primary_key.fingerprint();
    let id = key.primary_key.legacy_key_id();
    sig.issuer_fingerprint().iter().any(|f| **f == fpr)
        || sig.issuer_key_id().iter().any(|k| **k == id)
}

/// Setzt den Ablauf von Primärschlüssel und Unterschlüsseln auf `until` (Unix-Sekunden): neue
/// Eigensignaturen für jede User-ID und jede Unterschlüssel-Bindung; die bisherigen
/// Eigensignaturen fallen weg (wie GnuPGs `clean`), Widerrufe bleiben. Widerrufene User-IDs
/// bleiben unverändert – eine neue Zertifizierung höbe den Widerruf auf. Erwartet einen
/// entsperrten Schlüssel.
pub(crate) fn set_expiry(key: &mut SignedSecretKey, until: i64, now: i64) -> Result<()> {
    let pw = Password::empty();
    let now = timestamp(now)?;
    let created = key.primary_key.created_at().as_secs();
    let primary_exp = expiration(created, until)?;
    let public = key.primary_key.public_key().clone();
    let mut new_user_sigs = Vec::new();
    for (i, user) in key.details.users.iter().enumerate() {
        let revoked = user
            .signatures
            .iter()
            .any(|s| s.typ() == Some(SignatureType::CertRevocation) && by_self(s, key));
        if revoked {
            continue;
        }
        let Some(old) = newest(&user.signatures, key)
            .and_then(|s| s.config())
            .filter(|c| is_certification(c.typ))
        else {
            continue;
        };
        let config = renewed(old, old.typ, key, now, Some(primary_exp), &[])?;
        let sig = config
            .sign_certification(&key.primary_key, &public, &pw, Tag::UserId, &user.id)
            .map_err(pgp_err)?;
        new_user_sigs.push((i, sig));
    }
    if new_user_sigs.is_empty() {
        return Err(CryptoError::InvalidKey("no self-signed user id".into()));
    }
    let mut new_bindings = Vec::new();
    for (i, sub) in key.secret_subkeys.iter().enumerate() {
        let Some(old) = newest(&sub.signatures, key)
            .and_then(|s| s.config())
            .filter(|c| c.typ == SignatureType::SubkeyBinding)
        else {
            continue;
        };
        let exp = expiration(sub.key.created_at().as_secs(), until)?;
        // Eine eingebettete Rücksignatur (Signier-Unterschlüssel) bleibt gültig.
        let config = renewed(old, SignatureType::SubkeyBinding, key, now, Some(exp), &[])?;
        let sig = config
            .sign_subkey_binding(&key.primary_key, &public, &pw, sub.key.public_key())
            .map_err(pgp_err)?;
        new_bindings.push((i, sig));
    }
    for (i, sig) in new_user_sigs {
        let fpr = key.primary_key.fingerprint();
        let id = key.primary_key.legacy_key_id();
        let sigs = &mut key.details.users[i].signatures;
        sigs.retain(|s| {
            let own = s.issuer_fingerprint().iter().any(|f| **f == fpr)
                || s.issuer_key_id().iter().any(|k| **k == id);
            !(own && s.typ().is_some_and(is_certification))
        });
        sigs.push(sig);
    }
    for (i, sig) in new_bindings {
        let fpr = key.primary_key.fingerprint();
        let id = key.primary_key.legacy_key_id();
        let sigs = &mut key.secret_subkeys[i].signatures;
        sigs.retain(|s| {
            let own = s.issuer_fingerprint().iter().any(|f| **f == fpr)
                || s.issuer_key_id().iter().any(|k| **k == id);
            !(own && s.typ() == Some(SignatureType::SubkeyBinding))
        });
        sigs.push(sig);
    }
    Ok(())
}

/// Ergänzt die User-ID `uid` (etwa `Name <adresse>`), mit den Angaben der Haupt-User-ID.
/// Erwartet einen entsperrten Schlüssel.
pub(crate) fn add_user_id(key: &mut SignedSecretKey, uid: &str, now: i64) -> Result<()> {
    let pw = Password::empty();
    let now = timestamp(now)?;
    let public = key.primary_key.public_key().clone();
    let template = key
        .details
        .users
        .iter()
        .find_map(|u| {
            newest(&u.signatures, key)
                .and_then(|s| s.config())
                .filter(|c| is_certification(c.typ))
        })
        .cloned()
        .ok_or_else(|| CryptoError::InvalidKey("no self-signed user id".into()))?;
    let id = UserId::from_str(PacketHeaderVersion::New, uid).map_err(pgp_err)?;
    let config = renewed(
        &template,
        SignatureType::CertPositive,
        key,
        now,
        None,
        &[SubpacketType::PrimaryUserId],
    )?;
    let sig = config
        .sign_certification(&key.primary_key, &public, &pw, Tag::UserId, &id)
        .map_err(pgp_err)?;
    key.details.users.push(SignedUser {
        id,
        signatures: vec![sig],
    });
    Ok(())
}

/// Widerrufssignatur für den Primärschlüssel (wird nicht angehängt). Erwartet einen entsperrten
/// Schlüssel.
pub(crate) fn revocation(
    key: &SignedSecretKey,
    reason: RevocationReason,
    now: i64,
) -> Result<Signature> {
    let pw = Password::empty();
    let now = timestamp(now)?;
    let mut config = SignatureConfig::v4(
        SignatureType::KeyRevocation,
        key.primary_key.algorithm(),
        key.primary_key.hash_alg(),
    );
    config.hashed_subpackets = vec![
        Subpacket::regular(SubpacketData::SignatureCreationTime(now)).map_err(pgp_err)?,
        Subpacket::regular(SubpacketData::IssuerFingerprint(
            key.primary_key.fingerprint(),
        ))
        .map_err(pgp_err)?,
        Subpacket::regular(SubpacketData::RevocationReason(
            reason.code(),
            pgp::bytes::Bytes::new(),
        ))
        .map_err(pgp_err)?,
    ];
    config.unhashed_subpackets = vec![
        Subpacket::regular(SubpacketData::IssuerKeyId(key.primary_key.legacy_key_id()))
            .map_err(pgp_err)?,
    ];
    config
        .sign_key(&key.primary_key, &pw, key.primary_key.public_key())
        .map_err(pgp_err)
}

/// Widerrufszertifikat zum Aufbewahren, wie GnuPG es ablegt: das Signaturpaket allein als
/// `PGP PUBLIC KEY BLOCK` (GnuPG liest es mit `--import`).
pub(crate) fn armored_revocation(sig: &Signature) -> Result<String> {
    let mut out = Vec::new();
    let mut headers = pgp::armor::Headers::new();
    headers.insert(
        "Comment".into(),
        vec!["Revocation certificate - import it only to revoke this key".into()],
    );
    let packet = pgp::composed::DetachedSignature {
        signature: sig.clone(),
    };
    pgp::armor::write(
        &packet,
        pgp::armor::BlockType::PublicKey,
        &mut out,
        Some(&headers),
        true,
    )
    .map_err(pgp_err)?;
    String::from_utf8(out).map_err(|e| CryptoError::InvalidKey(e.to_string()))
}

/// Liest ein Widerrufszertifikat (siehe [`armored_revocation`]): die erste Signatur darin.
pub(crate) fn parse_revocation(text: &str) -> Result<Signature> {
    use std::io::Read as _;
    let mut dearmor = pgp::armor::Dearmor::new(std::io::BufReader::new(text.as_bytes()));
    let mut data = Vec::new();
    dearmor
        .read_to_end(&mut data)
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    pgp::packet::PacketParser::new(std::io::BufReader::new(data.as_slice()))
        .filter_map(|p| p.ok())
        .find_map(|p| match p {
            pgp::packet::Packet::Signature(s) => Some(s),
            _ => None,
        })
        .filter(|s| s.typ() == Some(SignatureType::KeyRevocation))
        .ok_or_else(|| CryptoError::InvalidKey("no revocation".into()))
}

/// Hängt den Widerruf an.
pub(crate) fn apply_revocation(key: &mut SignedSecretKey, sig: Signature) {
    key.details.revocation_signatures.push(sig);
}
