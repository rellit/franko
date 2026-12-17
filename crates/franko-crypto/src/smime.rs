//! S/MIME mit RustCrypto `cms` (ADR 0009): Zertifikate lesen, SignedData prüfen und erzeugen,
//! EnvelopedData entschlüsseln und erzeugen. Die MIME-Schicht darüber steht in
//! [`crate::message`]; Kettenprüfung in [`crate::trust`].
//!
//! Unterstützt: RSA (PKCS#1 v1.5 und PSS) und ECDSA P-256/P-384 zum Prüfen; RSA zum Signieren und
//! Entschlüsseln (Schlüsseltransport PKCS#1 v1.5 und OAEP), AES-128/192/256-CBC und 3DES-CBC für
//! den Inhalt. Verschlüsselt wird mit AES-256-CBC und RSA PKCS#1 v1.5 (das lesen Outlook,
//! Thunderbird und OpenSSL). Nicht unterstützt: ECDH-Empfänger (KeyAgreeRecipientInfo),
//! AuthEnvelopedData (AES-GCM), RC2.

use cms::builder::{
    ContentEncryptionAlgorithm, EnvelopedDataBuilder, KeyEncryptionInfo,
    KeyTransRecipientInfoBuilder, SignedDataBuilder, SignerInfoBuilder,
    create_signing_time_attribute,
};
use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::ContentInfo;
use cms::enveloped_data::{EnvelopedData, RecipientIdentifier, RecipientInfo};
use cms::signed_data::{EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo};
use const_oid::ObjectIdentifier;
use der::asn1::{Ia5StringRef, OctetString, PrintableStringRef, Utf8StringRef};
use der::{Any, Decode, DecodePem, Encode, EncodePem, Tag, Tagged as _};
use rsa::pkcs8::DecodePublicKey as _;
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha2::Digest as _;
use spki::AlgorithmIdentifierOwned;
use x509_cert::Certificate;
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::ext::pkix::{
    AuthorityKeyIdentifier, BasicConstraints, ExtendedKeyUsage, KeyUsage, KeyUsages,
    SubjectAltName, SubjectKeyIdentifier,
};
use zeroize::Zeroizing;

use crate::error::{CryptoError, Result};
use crate::openpgp::hex_upper;
use crate::types::{CertDetails, KeyInfo, KeyRef};

/// Objektkennungen, die hier gebraucht werden.
pub(crate) mod oid {
    use const_oid::ObjectIdentifier as O;

    pub const DATA: O = O::new_unwrap("1.2.840.113549.1.7.1");
    pub const SIGNED_DATA: O = O::new_unwrap("1.2.840.113549.1.7.2");
    pub const ENVELOPED_DATA: O = O::new_unwrap("1.2.840.113549.1.7.3");
    pub const ENCRYPTED_DATA: O = O::new_unwrap("1.2.840.113549.1.7.6");
    pub const AUTH_ENVELOPED_DATA: O = O::new_unwrap("1.2.840.113549.1.9.16.1.23");
    pub const CONTENT_TYPE: O = O::new_unwrap("1.2.840.113549.1.9.3");
    pub const MESSAGE_DIGEST: O = O::new_unwrap("1.2.840.113549.1.9.4");
    pub const SIGNING_TIME: O = O::new_unwrap("1.2.840.113549.1.9.5");
    pub const EMAIL_ADDRESS: O = O::new_unwrap("1.2.840.113549.1.9.1");
    pub const CN: O = O::new_unwrap("2.5.4.3");

    pub const SHA1: O = O::new_unwrap("1.3.14.3.2.26");
    pub const SHA256: O = O::new_unwrap("2.16.840.1.101.3.4.2.1");
    pub const SHA384: O = O::new_unwrap("2.16.840.1.101.3.4.2.2");
    pub const SHA512: O = O::new_unwrap("2.16.840.1.101.3.4.2.3");

    pub const RSA: O = O::new_unwrap("1.2.840.113549.1.1.1");
    pub const RSA_OAEP: O = O::new_unwrap("1.2.840.113549.1.1.7");
    pub const RSA_PSS: O = O::new_unwrap("1.2.840.113549.1.1.10");
    pub const SHA1_RSA: O = O::new_unwrap("1.2.840.113549.1.1.5");
    pub const SHA256_RSA: O = O::new_unwrap("1.2.840.113549.1.1.11");
    pub const SHA384_RSA: O = O::new_unwrap("1.2.840.113549.1.1.12");
    pub const SHA512_RSA: O = O::new_unwrap("1.2.840.113549.1.1.13");
    pub const EC_PUBLIC_KEY: O = O::new_unwrap("1.2.840.10045.2.1");
    pub const ECDSA_SHA256: O = O::new_unwrap("1.2.840.10045.4.3.2");
    pub const ECDSA_SHA384: O = O::new_unwrap("1.2.840.10045.4.3.3");
    pub const ECDSA_SHA512: O = O::new_unwrap("1.2.840.10045.4.3.4");
    pub const P256: O = O::new_unwrap("1.2.840.10045.3.1.7");
    pub const P384: O = O::new_unwrap("1.3.132.0.34");

    pub const AES128_CBC: O = O::new_unwrap("2.16.840.1.101.3.4.1.2");
    pub const AES192_CBC: O = O::new_unwrap("2.16.840.1.101.3.4.1.22");
    pub const AES256_CBC: O = O::new_unwrap("2.16.840.1.101.3.4.1.42");
    pub const DES_EDE3_CBC: O = O::new_unwrap("1.2.840.113549.3.7");

    pub const KP_EMAIL_PROTECTION: O = O::new_unwrap("1.3.6.1.5.5.7.3.4");
    pub const KP_ANY: O = O::new_unwrap("2.5.29.37.0");
}

// ------------------------------------------------------------------------------------------------
// Zertifikate

/// Ein X.509-Zertifikat mit seinem DER.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Cert {
    pub der: Vec<u8>,
    pub cert: Certificate,
}

impl std::fmt::Debug for Cert {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cert({})", self.fingerprint())
    }
}

impl Cert {
    pub fn from_der(der: &[u8]) -> Result<Self> {
        let cert = Certificate::from_der(der).map_err(CryptoError::invalid_key)?;
        Ok(Self {
            der: der.to_vec(),
            cert,
        })
    }

    pub fn from_certificate(cert: Certificate) -> Result<Self> {
        let der = cert.to_der().map_err(CryptoError::invalid_key)?;
        Ok(Self { der, cert })
    }

    /// PEM (auch mehrere Zertifikate hintereinander) oder ein einzelnes DER-Zertifikat.
    pub fn parse_many(data: &[u8]) -> Result<Vec<Self>> {
        if crate::mime::find(data, b"-----BEGIN CERTIFICATE-----").is_none() {
            return Ok(vec![Self::from_der(data)?]);
        }
        let mut out = Vec::new();
        let mut rest = data;
        while let Some(start) = crate::mime::find(rest, b"-----BEGIN CERTIFICATE-----") {
            let after = &rest[start..];
            let end = crate::mime::find(after, b"-----END CERTIFICATE-----")
                .ok_or_else(|| CryptoError::InvalidKey("PEM block without end".into()))?
                + "-----END CERTIFICATE-----".len();
            let cert = Certificate::from_pem(&after[..end]).map_err(CryptoError::invalid_key)?;
            out.push(Self::from_certificate(cert)?);
            rest = &after[end..];
        }
        Ok(out)
    }

    pub fn to_pem(&self) -> Result<String> {
        self.cert
            .to_pem(der::pem::LineEnding::LF)
            .map_err(CryptoError::invalid_key)
    }

    /// SHA-256 über das DER (Hex, Großbuchstaben).
    pub fn fingerprint(&self) -> String {
        hex_upper(&sha2::Sha256::digest(&self.der))
    }

    pub fn key_ref(&self) -> KeyRef {
        KeyRef::smime(self.fingerprint())
    }

    fn tbs(&self) -> &x509_cert::TbsCertificate {
        &self.cert.tbs_certificate
    }

    pub fn subject(&self) -> String {
        self.tbs().subject.to_string()
    }

    pub fn issuer(&self) -> String {
        self.tbs().issuer.to_string()
    }

    pub fn serial_hex(&self) -> String {
        hex_upper(self.tbs().serial_number.as_bytes())
    }

    pub fn not_before(&self) -> i64 {
        self.tbs().validity.not_before.to_unix_duration().as_secs() as i64
    }

    pub fn not_after(&self) -> i64 {
        self.tbs().validity.not_after.to_unix_duration().as_secs() as i64
    }

    /// Ist das Zertifikat selbst ausgestellt (Inhaber = Aussteller)?
    pub fn self_issued(&self) -> bool {
        self.tbs().subject == self.tbs().issuer
    }

    fn name_strings(name: &x509_cert::name::Name, wanted: ObjectIdentifier) -> Vec<String> {
        let mut out = Vec::new();
        for rdn in name.0.iter() {
            for atv in rdn.0.iter() {
                if atv.oid == wanted
                    && let Some(s) = any_string(&atv.value)
                {
                    out.push(s);
                }
            }
        }
        out
    }

    pub fn common_name(&self) -> Option<String> {
        Self::name_strings(&self.tbs().subject, oid::CN)
            .into_iter()
            .next()
    }

    /// Adressen aus subjectAltName (rfc822Name) und `emailAddress` im Inhaber, Kleinbuchstaben.
    pub fn emails(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Ok(Some((_, san))) = self.tbs().get::<SubjectAltName>() {
            for name in san.0 {
                if let GeneralName::Rfc822Name(m) = name {
                    out.push(m.to_string().to_ascii_lowercase());
                }
            }
        }
        for m in Self::name_strings(&self.tbs().subject, oid::EMAIL_ADDRESS) {
            out.push(m.to_ascii_lowercase());
        }
        out.dedup();
        let mut unique: Vec<String> = Vec::new();
        for m in out {
            if !unique.contains(&m) {
                unique.push(m);
            }
        }
        unique
    }

    pub fn is_ca(&self) -> bool {
        matches!(self.tbs().get::<BasicConstraints>(), Ok(Some((_, bc))) if bc.ca)
    }

    fn key_usage(&self) -> Option<KeyUsage> {
        self.tbs().get::<KeyUsage>().ok().flatten().map(|(_, k)| k)
    }

    /// Erweiterte Verwendung erlaubt E-Mail-Schutz (fehlt die Erweiterung, ist alles erlaubt).
    pub fn email_protection(&self) -> bool {
        match self.tbs().get::<ExtendedKeyUsage>() {
            Ok(Some((_, eku))) => eku
                .0
                .iter()
                .any(|o| *o == oid::KP_EMAIL_PROTECTION || *o == oid::KP_ANY),
            _ => true,
        }
    }

    pub fn can_sign(&self) -> bool {
        !self.is_ca()
            && self.email_protection()
            && self.key_usage().is_none_or(|k| {
                k.0.contains(KeyUsages::DigitalSignature) || k.0.contains(KeyUsages::NonRepudiation)
            })
    }

    pub fn can_encrypt(&self) -> bool {
        !self.is_ca()
            && self.email_protection()
            && self.is_rsa()
            && self
                .key_usage()
                .is_none_or(|k| k.0.contains(KeyUsages::KeyEncipherment))
    }

    pub fn is_rsa(&self) -> bool {
        self.tbs().subject_public_key_info.algorithm.oid == oid::RSA
    }

    pub fn rsa_public_key(&self) -> Result<RsaPublicKey> {
        let spki = self
            .tbs()
            .subject_public_key_info
            .to_der()
            .map_err(CryptoError::invalid_key)?;
        RsaPublicKey::from_public_key_der(&spki).map_err(CryptoError::invalid_key)
    }

    pub fn subject_key_id(&self) -> Option<Vec<u8>> {
        self.tbs()
            .get::<SubjectKeyIdentifier>()
            .ok()
            .flatten()
            .map(|(_, s)| s.0.as_bytes().to_vec())
    }

    pub fn authority_key_id(&self) -> Option<Vec<u8>> {
        self.tbs()
            .get::<AuthorityKeyIdentifier>()
            .ok()
            .flatten()
            .and_then(|(_, a)| a.key_identifier.map(|k| k.as_bytes().to_vec()))
    }

    fn algorithm(&self) -> String {
        let spki = &self.tbs().subject_public_key_info;
        if spki.algorithm.oid == oid::RSA {
            use rsa::traits::PublicKeyParts as _;
            match self.rsa_public_key() {
                Ok(k) => format!("RSA {}", k.n().bits()),
                Err(_) => "RSA".into(),
            }
        } else if spki.algorithm.oid == oid::EC_PUBLIC_KEY {
            let curve = spki
                .algorithm
                .parameters
                .as_ref()
                .and_then(|p| p.decode_as::<ObjectIdentifier>().ok());
            match curve {
                Some(c) if c == oid::P256 => "ECDSA P-256".into(),
                Some(c) if c == oid::P384 => "ECDSA P-384".into(),
                _ => "ECDSA".into(),
            }
        } else {
            spki.algorithm.oid.to_string()
        }
    }

    pub fn details(&self, trusted: bool) -> CertDetails {
        CertDetails {
            subject: self.subject(),
            issuer: self.issuer(),
            serial: self.serial_hex(),
            not_before: self.not_before(),
            not_after: self.not_after(),
            ca: self.is_ca(),
            trusted,
        }
    }

    pub fn info(&self, has_secret: bool, trusted: bool) -> KeyInfo {
        KeyInfo {
            key: self.key_ref(),
            user_ids: self
                .common_name()
                .map(|c| vec![c])
                .unwrap_or_else(|| vec![self.subject()]),
            emails: self.emails(),
            algorithm: self.algorithm(),
            created: self.not_before(),
            expires: Some(self.not_after()),
            has_secret,
            can_sign: self.can_sign(),
            can_encrypt: self.can_encrypt(),
            revoked: false,
            cert: Some(self.details(trusted)),
        }
    }

    /// Passt der Empfänger-/Unterzeichner-Bezeichner zu diesem Zertifikat?
    fn matches_issuer_serial(&self, isn: &IssuerAndSerialNumber) -> bool {
        self.tbs().issuer == isn.issuer && self.tbs().serial_number == isn.serial_number
    }

    fn matches_ski(&self, ski: &[u8]) -> bool {
        self.subject_key_id().is_some_and(|s| s == ski)
    }
}

/// Text aus einem Namensattribut (UTF8String, PrintableString, IA5String).
fn any_string(value: &Any) -> Option<String> {
    match value.tag() {
        Tag::Utf8String => value
            .decode_as::<Utf8StringRef<'_>>()
            .ok()
            .map(|s| s.to_string()),
        Tag::PrintableString => value
            .decode_as::<PrintableStringRef<'_>>()
            .ok()
            .map(|s| s.to_string()),
        Tag::Ia5String => value
            .decode_as::<Ia5StringRef<'_>>()
            .ok()
            .map(|s| s.to_string()),
        _ => std::str::from_utf8(value.value()).ok().map(str::to_owned),
    }
}

// ------------------------------------------------------------------------------------------------
// Hashes und Signaturen

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    fn from_oid(o: &ObjectIdentifier) -> Option<Self> {
        Some(match *o {
            x if x == oid::SHA1 => Hash::Sha1,
            x if x == oid::SHA256 => Hash::Sha256,
            x if x == oid::SHA384 => Hash::Sha384,
            x if x == oid::SHA512 => Hash::Sha512,
            _ => return None,
        })
    }

    pub(crate) fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Hash::Sha1 => sha1::Sha1::digest(data).to_vec(),
            Hash::Sha256 => sha2::Sha256::digest(data).to_vec(),
            Hash::Sha384 => sha2::Sha384::digest(data).to_vec(),
            Hash::Sha512 => sha2::Sha512::digest(data).to_vec(),
        }
    }

    fn pkcs1v15(self) -> rsa::Pkcs1v15Sign {
        match self {
            Hash::Sha1 => rsa::Pkcs1v15Sign::new::<sha1::Sha1>(),
            Hash::Sha256 => rsa::Pkcs1v15Sign::new::<sha2::Sha256>(),
            Hash::Sha384 => rsa::Pkcs1v15Sign::new::<sha2::Sha384>(),
            Hash::Sha512 => rsa::Pkcs1v15Sign::new::<sha2::Sha512>(),
        }
    }

    fn pss(self, salt: usize) -> rsa::Pss {
        match self {
            Hash::Sha1 => rsa::Pss::new_with_salt::<sha1::Sha1>(salt),
            Hash::Sha256 => rsa::Pss::new_with_salt::<sha2::Sha256>(salt),
            Hash::Sha384 => rsa::Pss::new_with_salt::<sha2::Sha384>(salt),
            Hash::Sha512 => rsa::Pss::new_with_salt::<sha2::Sha512>(salt),
        }
    }
}

/// Prüft `signature` über `data` mit dem Schlüssel aus `cert`. `alg` ist der Signatur-
/// Algorithmus, `digest_hint` der Hash, wenn der Algorithmus ihn nicht selbst nennt (CMS
/// `rsaEncryption` mit eigenem digestAlgorithm).
pub(crate) fn verify_signature(
    cert: &Cert,
    alg: &AlgorithmIdentifierOwned,
    digest_hint: Option<Hash>,
    data: &[u8],
    signature: &[u8],
) -> std::result::Result<(), SigError> {
    let o = alg.oid;
    let rsa_hash = match o {
        x if x == oid::SHA1_RSA => Some(Hash::Sha1),
        x if x == oid::SHA256_RSA => Some(Hash::Sha256),
        x if x == oid::SHA384_RSA => Some(Hash::Sha384),
        x if x == oid::SHA512_RSA => Some(Hash::Sha512),
        x if x == oid::RSA => digest_hint,
        _ => None,
    };
    if let Some(h) = rsa_hash {
        let key = cert
            .rsa_public_key()
            .map_err(|e| SigError::Unsupported(e.to_string()))?;
        return key
            .verify(h.pkcs1v15(), &h.digest(data), signature)
            .map_err(|e| SigError::Bad(e.to_string()));
    }
    if o == oid::RSA_PSS {
        let params = alg
            .parameters
            .as_ref()
            .ok_or_else(|| SigError::Unsupported("RSA-PSS without parameters".into()))?
            .to_der()
            .map_err(|e| SigError::Unsupported(e.to_string()))?;
        let params = rsa::pkcs1::RsaPssParams::from_der(&params)
            .map_err(|e| SigError::Unsupported(e.to_string()))?;
        let h = Hash::from_oid(&params.hash.oid)
            .ok_or_else(|| SigError::Unsupported(format!("PSS hash {}", params.hash.oid)))?;
        let key = cert
            .rsa_public_key()
            .map_err(|e| SigError::Unsupported(e.to_string()))?;
        return key
            .verify(h.pss(params.salt_len.into()), &h.digest(data), signature)
            .map_err(|e| SigError::Bad(e.to_string()));
    }
    let ec_hash = match o {
        x if x == oid::ECDSA_SHA256 => Some(Hash::Sha256),
        x if x == oid::ECDSA_SHA384 => Some(Hash::Sha384),
        x if x == oid::ECDSA_SHA512 => Some(Hash::Sha512),
        x if x == oid::EC_PUBLIC_KEY => digest_hint,
        _ => None,
    };
    if let Some(h) = ec_hash {
        return verify_ecdsa(cert, &h.digest(data), signature);
    }
    Err(SigError::Unsupported(format!("signature algorithm {o}")))
}

fn verify_ecdsa(
    cert: &Cert,
    prehash: &[u8],
    signature: &[u8],
) -> std::result::Result<(), SigError> {
    use signature::hazmat::PrehashVerifier as _;
    let spki = &cert.tbs().subject_public_key_info;
    let point = spki.subject_public_key.raw_bytes();
    let curve = spki
        .algorithm
        .parameters
        .as_ref()
        .and_then(|p| p.decode_as::<ObjectIdentifier>().ok());
    match curve {
        Some(c) if c == oid::P256 => {
            let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .map_err(|e| SigError::Unsupported(e.to_string()))?;
            let sig = p256::ecdsa::Signature::from_der(signature)
                .map_err(|e| SigError::Bad(e.to_string()))?;
            key.verify_prehash(prehash, &sig)
                .map_err(|e| SigError::Bad(e.to_string()))
        }
        Some(c) if c == oid::P384 => {
            let key = p384::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .map_err(|e| SigError::Unsupported(e.to_string()))?;
            let sig = p384::ecdsa::Signature::from_der(signature)
                .map_err(|e| SigError::Bad(e.to_string()))?;
            key.verify_prehash(prehash, &sig)
                .map_err(|e| SigError::Bad(e.to_string()))
        }
        _ => Err(SigError::Unsupported("EC curve".into())),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SigError {
    Bad(String),
    Unsupported(String),
}

/// Prüft die Signatur von `cert` mit dem Schlüssel von `issuer` (Ketten).
pub(crate) fn verify_cert_signature(cert: &Cert, issuer: &Cert) -> bool {
    let Some(tbs) = tbs_bytes(&cert.der) else {
        return false;
    };
    let Some(sig) = cert.cert.signature.as_bytes() else {
        return false;
    };
    verify_signature(issuer, &cert.cert.signature_algorithm, None, tbs, sig).is_ok()
}

/// Die Original-Bytes des `tbsCertificate` (erstes Element der äußeren SEQUENCE).
fn tbs_bytes(der: &[u8]) -> Option<&[u8]> {
    let (outer, _) = der_tlv(der)?;
    let inner_start = header_len(outer)?;
    let (tbs, _) = der_tlv(&outer[inner_start..])?;
    Some(tbs)
}

/// Länge des Tag-Length-Kopfs eines DER-Elements.
fn header_len(data: &[u8]) -> Option<usize> {
    let len_byte = *data.get(1)?;
    Some(if len_byte & 0x80 == 0 {
        2
    } else {
        2 + usize::from(len_byte & 0x7f)
    })
}

/// Ein vollständiges DER-Element (Tag, Länge, Wert) und der Rest.
fn der_tlv(data: &[u8]) -> Option<(&[u8], &[u8])> {
    let len_byte = *data.get(1)?;
    let (len, head) = if len_byte & 0x80 == 0 {
        (usize::from(len_byte), 2)
    } else {
        let n = usize::from(len_byte & 0x7f);
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = (len << 8) | usize::from(*data.get(2 + i)?);
        }
        (len, 2 + n)
    };
    let end = head.checked_add(len)?;
    (end <= data.len()).then(|| (&data[..end], &data[end..]))
}

// ------------------------------------------------------------------------------------------------
// SignedData prüfen

/// Technisches Ergebnis einer S/MIME-Signaturprüfung.
#[derive(Debug, Clone)]
pub(crate) struct SmimeCheck {
    /// Signierter Inhalt (abgetrennt übergeben oder eingebettet).
    pub content: Vec<u8>,
    pub signer: Option<Cert>,
    /// Kennzeichen aus der Signatur, auch ohne Zertifikat.
    pub signer_id: String,
    pub outcome: crate::openpgp::Outcome,
    /// Mitgeschickte Zertifikate (Kette, Unterzeichner).
    pub certs: Vec<Cert>,
    pub signing_time: Option<i64>,
}

/// Prüft eine CMS-SignedData. `detached` ist der Inhalt bei `multipart/signed`; sonst muss der
/// Inhalt eingebettet sein. `known` sind weitere Zertifikate (aus der Ablage), falls die Mail
/// das Unterzeichnerzertifikat nicht mitschickt.
pub(crate) fn verify_signed_data(
    der: &[u8],
    detached: Option<&[u8]>,
    known: &[Cert],
) -> Result<SmimeCheck> {
    use crate::openpgp::Outcome;
    let ci = ContentInfo::from_der(der).map_err(CryptoError::malformed)?;
    if ci.content_type != oid::SIGNED_DATA {
        return Err(CryptoError::Malformed(format!(
            "expected SignedData, got {}",
            ci.content_type
        )));
    }
    let sd: SignedData = ci.content.decode_as().map_err(CryptoError::malformed)?;
    let content = match (&sd.encap_content_info.econtent, detached) {
        (Some(e), _) => e
            .decode_as::<OctetString>()
            .map_err(CryptoError::malformed)?
            .as_bytes()
            .to_vec(),
        (None, Some(d)) => d.to_vec(),
        (None, None) => return Err(CryptoError::Malformed("SignedData without content".into())),
    };
    let mut certs = Vec::new();
    if let Some(set) = &sd.certificates {
        for c in set.0.iter() {
            if let CertificateChoices::Certificate(c) = c
                && let Ok(c) = Cert::from_certificate(c.clone())
            {
                certs.push(c);
            }
        }
    }
    let si: &SignerInfo = sd
        .signer_infos
        .0
        .get(0)
        .ok_or_else(|| CryptoError::Malformed("SignedData without SignerInfo".into()))?;
    let signer = certs
        .iter()
        .chain(known.iter())
        .find(|c| match &si.sid {
            SignerIdentifier::IssuerAndSerialNumber(isn) => c.matches_issuer_serial(isn),
            SignerIdentifier::SubjectKeyIdentifier(ski) => c.matches_ski(ski.0.as_bytes()),
        })
        .cloned();
    let signer_id = match (&signer, &si.sid) {
        (Some(c), _) => c.fingerprint(),
        (None, SignerIdentifier::IssuerAndSerialNumber(isn)) => {
            format!(
                "{} / {}",
                isn.issuer,
                hex_upper(isn.serial_number.as_bytes())
            )
        }
        (None, SignerIdentifier::SubjectKeyIdentifier(ski)) => hex_upper(ski.0.as_bytes()),
    };
    let mut check = SmimeCheck {
        content,
        signer: signer.clone(),
        signer_id,
        outcome: Outcome::NoKey,
        certs,
        signing_time: None,
    };
    let Some(signer) = signer else {
        return Ok(check);
    };
    let Some(hash) = Hash::from_oid(&si.digest_alg.oid) else {
        check.outcome = Outcome::Unsupported(format!("digest {}", si.digest_alg.oid));
        return Ok(check);
    };
    let digest = hash.digest(&check.content);
    let signed = match &si.signed_attrs {
        Some(attrs) => {
            let md = attrs
                .iter()
                .find(|a| a.oid == oid::MESSAGE_DIGEST)
                .and_then(|a| a.values.get(0))
                .and_then(|v| v.decode_as::<OctetString>().ok());
            match md {
                Some(md) if md.as_bytes() == digest.as_slice() => {}
                Some(_) => {
                    check.outcome = Outcome::Bad("message digest mismatch".into());
                    return Ok(check);
                }
                None => {
                    check.outcome = Outcome::Bad("messageDigest attribute missing".into());
                    return Ok(check);
                }
            }
            let ct = attrs
                .iter()
                .find(|a| a.oid == oid::CONTENT_TYPE)
                .and_then(|a| a.values.get(0))
                .and_then(|v| v.decode_as::<ObjectIdentifier>().ok());
            if ct.is_some_and(|ct| ct != sd.encap_content_info.econtent_type) {
                check.outcome = Outcome::Bad("content type attribute mismatch".into());
                return Ok(check);
            }
            check.signing_time = attrs
                .iter()
                .find(|a| a.oid == oid::SIGNING_TIME)
                .and_then(|a| a.values.get(0))
                .and_then(|v| v.to_der().ok())
                .and_then(|d| x509_cert::time::Time::from_der(&d).ok())
                .map(|t| t.to_unix_duration().as_secs() as i64);
            attrs.to_der().map_err(CryptoError::malformed)?
        }
        None => check.content.clone(),
    };
    check.outcome = match verify_signature(
        &signer,
        &si.signature_algorithm,
        Some(hash),
        &signed,
        si.signature.as_bytes(),
    ) {
        Ok(()) => Outcome::Good,
        Err(SigError::Bad(e)) => Outcome::Bad(e),
        Err(SigError::Unsupported(e)) => Outcome::Unsupported(e),
    };
    Ok(check)
}

/// Inhaltstyp einer ContentInfo (SignedData, EnvelopedData …).
pub(crate) fn content_type(der: &[u8]) -> Option<ObjectIdentifier> {
    ContentInfo::from_der(der).ok().map(|c| c.content_type)
}

// ------------------------------------------------------------------------------------------------
// EnvelopedData

/// Empfänger einer EnvelopedData, als Text (Aussteller/Seriennummer oder Key-ID).
pub(crate) fn recipients(der: &[u8]) -> Result<Vec<RecipientIdentifier>> {
    let ed = enveloped(der)?;
    Ok(ed
        .recip_infos
        .0
        .iter()
        .filter_map(|ri| match ri {
            RecipientInfo::Ktri(k) => Some(k.rid.clone()),
            _ => None,
        })
        .collect())
}

pub(crate) fn recipient_matches(rid: &RecipientIdentifier, cert: &Cert) -> bool {
    match rid {
        RecipientIdentifier::IssuerAndSerialNumber(isn) => cert.matches_issuer_serial(isn),
        RecipientIdentifier::SubjectKeyIdentifier(ski) => cert.matches_ski(ski.0.as_bytes()),
    }
}

fn enveloped(der: &[u8]) -> Result<EnvelopedData> {
    let ci = ContentInfo::from_der(der).map_err(CryptoError::malformed)?;
    if ci.content_type == oid::AUTH_ENVELOPED_DATA {
        return Err(CryptoError::Unsupported(
            "S/MIME AuthEnvelopedData (AES-GCM)".into(),
        ));
    }
    if ci.content_type != oid::ENVELOPED_DATA {
        return Err(CryptoError::Malformed(format!(
            "expected EnvelopedData, got {}",
            ci.content_type
        )));
    }
    ci.content.decode_as().map_err(CryptoError::malformed)
}

/// Entschlüsselt eine EnvelopedData mit einem der Schlüssel (Zertifikat + privater Schlüssel).
pub(crate) fn decrypt(der: &[u8], keys: &[(&Cert, &RsaPrivateKey)]) -> Result<Zeroizing<Vec<u8>>> {
    let ed = enveloped(der)?;
    let mut found = None;
    for ri in ed.recip_infos.0.iter() {
        let RecipientInfo::Ktri(ktri) = ri else {
            continue;
        };
        if let Some((_, key)) = keys.iter().find(|(c, _)| recipient_matches(&ktri.rid, c)) {
            found = Some((ktri, *key));
            break;
        }
    }
    let Some((ktri, key)) = found else {
        if ed
            .recip_infos
            .0
            .iter()
            .all(|r| !matches!(r, RecipientInfo::Ktri(_)))
        {
            return Err(CryptoError::Unsupported(
                "S/MIME recipient without RSA key transport".into(),
            ));
        }
        return Err(CryptoError::NoSecretKey);
    };
    let enc_key = ktri.enc_key.as_bytes();
    let cek = Zeroizing::new(match ktri.key_enc_alg.oid {
        x if x == oid::RSA => key
            .decrypt(rsa::Pkcs1v15Encrypt, enc_key)
            .map_err(|e| CryptoError::Decrypt(e.to_string()))?,
        x if x == oid::RSA_OAEP => {
            let hash = oaep_hash(&ktri.key_enc_alg)?;
            let padding = match hash {
                Hash::Sha1 => rsa::Oaep::new::<sha1::Sha1>(),
                Hash::Sha256 => rsa::Oaep::new::<sha2::Sha256>(),
                Hash::Sha384 => rsa::Oaep::new::<sha2::Sha384>(),
                Hash::Sha512 => rsa::Oaep::new::<sha2::Sha512>(),
            };
            key.decrypt(padding, enc_key)
                .map_err(|e| CryptoError::Decrypt(e.to_string()))?
        }
        other => {
            return Err(CryptoError::Unsupported(format!("key transport {other}")));
        }
    });
    let alg = &ed.encrypted_content.content_enc_alg;
    let iv = alg
        .parameters
        .as_ref()
        .ok_or_else(|| CryptoError::Malformed("content encryption without IV".into()))?
        .decode_as::<OctetString>()
        .map_err(CryptoError::malformed)?;
    let ct = ed
        .encrypted_content
        .encrypted_content
        .as_ref()
        .ok_or_else(|| CryptoError::Malformed("EnvelopedData without content".into()))?;
    cbc_decrypt(&alg.oid, &cek, iv.as_bytes(), ct.as_bytes())
}

/// Hash aus RSAES-OAEP-params (fehlt er, gilt SHA-1; MGF1 nutzt denselben Hash).
fn oaep_hash(alg: &AlgorithmIdentifierOwned) -> Result<Hash> {
    let Some(params) = &alg.parameters else {
        return Ok(Hash::Sha1);
    };
    let der = params.to_der().map_err(CryptoError::malformed)?;
    let params = rsa::pkcs1::RsaOaepParams::from_der(&der).map_err(CryptoError::malformed)?;
    Hash::from_oid(&params.hash.oid)
        .ok_or_else(|| CryptoError::Unsupported(format!("OAEP hash {}", params.hash.oid)))
}

/// Symmetrisch entschlüsseln: AES-CBC oder 3DES-CBC mit PKCS#7-Padding.
pub(crate) fn cbc_decrypt(
    alg: &ObjectIdentifier,
    key: &[u8],
    iv: &[u8],
    data: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    use aes::cipher::block_padding::Pkcs7;
    use aes::cipher::{BlockDecryptMut, KeyIvInit};
    let fail = |e: &dyn std::fmt::Display| CryptoError::Decrypt(e.to_string());
    let out = match *alg {
        x if x == oid::AES128_CBC => cbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv)
            .map_err(|e| fail(&e))?
            .decrypt_padded_vec_mut::<Pkcs7>(data)
            .map_err(|e| fail(&e))?,
        x if x == oid::AES192_CBC => cbc::Decryptor::<aes::Aes192>::new_from_slices(key, iv)
            .map_err(|e| fail(&e))?
            .decrypt_padded_vec_mut::<Pkcs7>(data)
            .map_err(|e| fail(&e))?,
        x if x == oid::AES256_CBC => cbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv)
            .map_err(|e| fail(&e))?
            .decrypt_padded_vec_mut::<Pkcs7>(data)
            .map_err(|e| fail(&e))?,
        x if x == oid::DES_EDE3_CBC => cbc::Decryptor::<des::TdesEde3>::new_from_slices(key, iv)
            .map_err(|e| fail(&e))?
            .decrypt_padded_vec_mut::<Pkcs7>(data)
            .map_err(|e| fail(&e))?,
        other => {
            return Err(CryptoError::Unsupported(format!(
                "content encryption {other}"
            )));
        }
    };
    Ok(Zeroizing::new(out))
}

// ------------------------------------------------------------------------------------------------
// Signieren und verschlüsseln

fn builder_err(e: cms::builder::Error) -> CryptoError {
    CryptoError::Protect(format!("{e:?}"))
}

/// Abgetrennte Signatur (SignedData ohne Inhalt, SHA-256, RSA PKCS#1 v1.5) mit Zertifikat und
/// Kette; signierte Attribute: Inhaltstyp, Hash, Signaturzeit.
pub(crate) fn sign_detached(
    data: &[u8],
    cert: &Cert,
    chain: &[Cert],
    key: &RsaPrivateKey,
) -> Result<Vec<u8>> {
    if !cert.is_rsa() {
        return Err(CryptoError::CannotSign);
    }
    let encap = EncapsulatedContentInfo {
        econtent_type: oid::DATA,
        econtent: None,
    };
    let digest_alg = AlgorithmIdentifierOwned {
        oid: oid::SHA256,
        parameters: None,
    };
    let digest = sha2::Sha256::digest(data).to_vec();
    let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(key.clone());
    let sid = SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: cert.tbs().issuer.clone(),
        serial_number: cert.tbs().serial_number.clone(),
    });
    let mut sib = SignerInfoBuilder::new(&signer, sid, digest_alg.clone(), &encap, Some(&digest))
        .map_err(builder_err)?;
    sib.add_signed_attribute(create_signing_time_attribute().map_err(builder_err)?)
        .map_err(builder_err)?;
    let mut sdb = SignedDataBuilder::new(&encap);
    sdb.add_digest_algorithm(digest_alg).map_err(builder_err)?;
    sdb.add_certificate(CertificateChoices::Certificate(cert.cert.clone()))
        .map_err(builder_err)?;
    for c in chain {
        sdb.add_certificate(CertificateChoices::Certificate(c.cert.clone()))
            .map_err(builder_err)?;
    }
    sdb.add_signer_info::<_, rsa::pkcs1v15::Signature>(sib)
        .map_err(builder_err)?;
    let ci = sdb.build().map_err(builder_err)?;
    ci.to_der().map_err(CryptoError::protect)
}

/// EnvelopedData mit AES-256-CBC an alle Zertifikate (RSA, PKCS#1 v1.5).
pub(crate) fn encrypt(data: &[u8], recipients: &[&Cert]) -> Result<Vec<u8>> {
    // Jeder Empfänger-Builder hält seinen Zufallsgenerator bis zum Bauen.
    let mut rngs: Vec<rand::rngs::ThreadRng> =
        recipients.iter().map(|_| rand::thread_rng()).collect();
    let mut edb =
        EnvelopedDataBuilder::new(None, data, ContentEncryptionAlgorithm::Aes256Cbc, None)
            .map_err(builder_err)?;
    for (cert, rng) in recipients.iter().zip(rngs.iter_mut()) {
        if !cert.is_rsa() {
            return Err(CryptoError::Unsupported(
                "S/MIME encryption to non-RSA certificates".into(),
            ));
        }
        let rid = RecipientIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
            issuer: cert.tbs().issuer.clone(),
            serial_number: cert.tbs().serial_number.clone(),
        });
        let ktri = KeyTransRecipientInfoBuilder::new(
            rid,
            KeyEncryptionInfo::Rsa(cert.rsa_public_key()?),
            rng,
        )
        .map_err(builder_err)?;
        edb.add_recipient_info(ktri).map_err(builder_err)?;
    }
    let ed = edb
        .build_with_rng(&mut rand::thread_rng())
        .map_err(builder_err)?;
    let ci = ContentInfo {
        content_type: oid::ENVELOPED_DATA,
        content: Any::encode_from(&ed).map_err(CryptoError::protect)?,
    };
    ci.to_der().map_err(CryptoError::protect)
}

/// Passen privater Schlüssel und Zertifikat zusammen?
pub(crate) fn key_matches_cert(key: &RsaPrivateKey, cert: &Cert) -> bool {
    cert.rsa_public_key()
        .is_ok_and(|p| p == key.to_public_key())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_tlv_lengths() {
        assert_eq!(
            der_tlv(&[0x30, 0x01, 0xaa, 0xbb]),
            Some((&[0x30, 0x01, 0xaa][..], &[0xbb][..]))
        );
        let mut long = vec![0x30, 0x81, 0x80];
        long.extend(vec![0u8; 128]);
        assert_eq!(der_tlv(&long).map(|(t, _)| t.len()), Some(131));
        assert_eq!(der_tlv(&[0x30, 0x05, 0x00]), None);
    }
}
