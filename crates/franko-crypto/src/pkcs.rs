//! PKCS#12 (`.p12`/`.pfx`) lesen und private S/MIME-Schlüssel als verschlüsseltes PKCS#8
//! ablegen.
//!
//! PKCS#12 mit den RustCrypto-Typen aus `pkcs12` 0.1 und eigener Entschlüsselung:
//! - aktuell (OpenSSL 3+, Windows 10+): PBES2 mit PBKDF2 (HMAC-SHA-1/-256) und AES-CBC oder
//!   3DES-CBC, MAC HMAC-SHA-1/-256/-384/-512;
//! - alt (`openssl pkcs12 -legacy`, ältere Windows-/macOS-Exporte): PKCS#12-PBE mit
//!   SHA-1 und 3DES (3 oder 2 Schlüssel) bzw. RC2-128/RC2-40.
//!
//! Nicht unterstützt: PBMAC1 (RFC 9579), RC4, Integrität per Public-Key (statt Passwort),
//! andere Schlüsseltypen als RSA.

use der::asn1::{ContextSpecific, OctetString};
use der::{Any, Decode, Encode};
use hmac::Mac as _;
use pkcs12::cert_type::CertBag;
use pkcs12::kdf::{Pkcs12KeyType, derive_key_utf8};
use pkcs12::pbe_params::{EncryptedPrivateKeyInfo, Pkcs12PbeParams};
use pkcs12::pfx::Pfx;
use pkcs12::safe_bag::SafeContents;
use rsa::RsaPrivateKey;
use rsa::pkcs8::{DecodePrivateKey as _, EncodePrivateKey as _};
use spki::AlgorithmIdentifierOwned;
use zeroize::Zeroizing;

use crate::error::{CryptoError, Result};
use crate::openpgp::KdfStrength;
use crate::smime::{Cert, key_matches_cert, oid};

const PBES2: const_oid::ObjectIdentifier =
    const_oid::ObjectIdentifier::new_unwrap("1.2.840.113549.1.5.13");
const LOCAL_KEY_ID: const_oid::ObjectIdentifier =
    const_oid::ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.21");

/// `localKeyId` eines Bags (verbindet Schlüssel und Zertifikat).
type LocalKeyId = Vec<u8>;

/// Inhalt einer PKCS#12-Datei: privater Schlüssel, passendes Zertifikat und die übrigen
/// Zertifikate (Kette).
pub(crate) struct P12 {
    pub key: RsaPrivateKey,
    pub cert: Cert,
    pub chain: Vec<Cert>,
}

fn p12_err(e: impl std::fmt::Display) -> CryptoError {
    CryptoError::Pkcs12(e.to_string())
}

/// Liest eine PKCS#12-Datei mit ihrem Passwort.
pub(crate) fn parse(data: &[u8], password: &str) -> Result<P12> {
    let pfx = Pfx::from_der(data).map_err(p12_err)?;
    if pfx.auth_safe.content_type != oid::DATA {
        return Err(CryptoError::Unsupported(
            "PKCS#12 with public-key integrity".into(),
        ));
    }
    let auth: OctetString = pfx.auth_safe.content.decode_as().map_err(p12_err)?;
    let auth = auth.as_bytes();
    if let Some(mac) = &pfx.mac_data {
        verify_mac(mac, auth, password)?;
    }
    let safes: Vec<cms::content_info::ContentInfo> = Vec::from_der(auth).map_err(p12_err)?;
    let mut keys: Vec<(Zeroizing<Vec<u8>>, Option<LocalKeyId>)> = Vec::new();
    let mut certs: Vec<(Cert, Option<LocalKeyId>)> = Vec::new();
    for ci in safes {
        let contents: Zeroizing<Vec<u8>> = if ci.content_type == oid::DATA {
            let os: OctetString = ci.content.decode_as().map_err(p12_err)?;
            Zeroizing::new(os.as_bytes().to_vec())
        } else if ci.content_type == oid::ENCRYPTED_DATA {
            let ed: cms::encrypted_data::EncryptedData = ci.content.decode_as().map_err(p12_err)?;
            let ct = ed
                .enc_content_info
                .encrypted_content
                .as_ref()
                .ok_or_else(|| p12_err("EncryptedData without content"))?;
            decrypt_pbe(
                &ed.enc_content_info.content_enc_alg,
                password,
                ct.as_bytes(),
            )?
        } else {
            continue;
        };
        let bags = SafeContents::from_der(&contents).map_err(p12_err)?;
        for bag in bags {
            let local_id = bag.bag_attributes.as_ref().and_then(|attrs| {
                attrs
                    .iter()
                    .find(|a| a.oid == LOCAL_KEY_ID)
                    .and_then(|a| a.values.get(0))
                    .and_then(|v| v.decode_as::<OctetString>().ok())
                    .map(|o| o.as_bytes().to_vec())
            });
            if bag.bag_id == pkcs12::PKCS_12_CERT_BAG_OID {
                let cs: ContextSpecific<CertBag> =
                    ContextSpecific::from_der(&bag.bag_value).map_err(p12_err)?;
                if cs.value.cert_id == pkcs12::PKCS_12_X509_CERT_OID {
                    certs.push((Cert::from_der(cs.value.cert_value.as_bytes())?, local_id));
                }
            } else if bag.bag_id == pkcs12::PKCS_12_PKCS8_KEY_BAG_OID {
                let cs: ContextSpecific<EncryptedPrivateKeyInfo> =
                    ContextSpecific::from_der(&bag.bag_value).map_err(p12_err)?;
                let pki = decrypt_pbe(
                    &cs.value.encryption_algorithm,
                    password,
                    cs.value.encrypted_data.as_bytes(),
                )?;
                keys.push((pki, local_id));
            } else if bag.bag_id == pkcs12::PKCS_12_KEY_BAG_OID {
                let cs: ContextSpecific<Any> =
                    ContextSpecific::from_der(&bag.bag_value).map_err(p12_err)?;
                keys.push((
                    Zeroizing::new(cs.value.to_der().map_err(p12_err)?),
                    local_id,
                ));
            }
        }
    }
    let (pki, key_id) = keys
        .into_iter()
        .next()
        .ok_or_else(|| p12_err("no private key"))?;
    let key = RsaPrivateKey::from_pkcs8_der(&pki)
        .map_err(|_| CryptoError::Unsupported("S/MIME keys other than RSA".into()))?;
    let pos = certs
        .iter()
        .position(|(c, _)| key_matches_cert(&key, c))
        .or_else(|| {
            key_id
                .as_ref()
                .and_then(|id| certs.iter().position(|(_, l)| l.as_ref() == Some(id)))
        })
        .ok_or_else(|| p12_err("no certificate for the private key"))?;
    let (cert, _) = certs.remove(pos);
    Ok(P12 {
        key,
        cert,
        chain: certs.into_iter().map(|(c, _)| c).collect(),
    })
}

/// Prüft den MAC über die AuthenticatedSafe; ein falscher MAC heißt fast immer: falsches Passwort.
fn verify_mac(mac: &pkcs12::mac_data::MacData, data: &[u8], password: &str) -> Result<()> {
    let salt = mac.mac_salt.as_bytes();
    let rounds = mac.iterations;
    let expected = mac.mac.digest.as_bytes();
    let alg = mac.mac.algorithm.oid;
    macro_rules! check {
        ($d:ty) => {{
            let len = <$d as sha2::digest::OutputSizeUser>::output_size();
            let mut ok = false;
            // Leeres Passwort: manche Programme nehmen nur den Nullterminator, manche gar nichts.
            let mut candidates = vec![Zeroizing::new(
                derive_key_utf8::<$d>(password, salt, Pkcs12KeyType::Mac, rounds, len)
                    .map_err(p12_err)?,
            )];
            if password.is_empty() {
                candidates.push(Zeroizing::new(pkcs12::kdf::derive_key::<$d>(
                    &[],
                    salt,
                    Pkcs12KeyType::Mac,
                    rounds,
                    len,
                )));
            }
            for key in candidates {
                let mut m = hmac::Hmac::<$d>::new_from_slice(&key).map_err(p12_err)?;
                m.update(data);
                if m.verify_slice(expected).is_ok() {
                    ok = true;
                    break;
                }
            }
            ok
        }};
    }
    let ok = match alg {
        x if x == oid::SHA1 => check!(sha1::Sha1),
        x if x == oid::SHA256 => check!(sha2::Sha256),
        x if x == oid::SHA384 => check!(sha2::Sha384),
        x if x == oid::SHA512 => check!(sha2::Sha512),
        other => {
            return Err(CryptoError::Unsupported(format!("PKCS#12 MAC {other}")));
        }
    };
    if ok {
        Ok(())
    } else {
        Err(CryptoError::WrongPassphrase)
    }
}

/// Entschlüsselt mit PBES2 oder PKCS#12-PBE.
fn decrypt_pbe(
    alg: &AlgorithmIdentifierOwned,
    password: &str,
    data: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    if alg.oid == PBES2 {
        let der = alg.to_der().map_err(p12_err)?;
        let scheme = pkcs5::EncryptionScheme::try_from(der.as_slice()).map_err(p12_err)?;
        return scheme
            .decrypt(password.as_bytes(), data)
            .map(Zeroizing::new)
            .map_err(|_| CryptoError::WrongPassphrase);
    }
    let params: Pkcs12PbeParams = alg
        .parameters
        .as_ref()
        .ok_or_else(|| p12_err("PBE without parameters"))?
        .decode_as()
        .map_err(p12_err)?;
    let salt = params.salt.as_bytes();
    let rounds = params.iterations;
    let derive = |kind: Pkcs12KeyType, len: usize| -> Result<Zeroizing<Vec<u8>>> {
        derive_key_utf8::<sha1::Sha1>(password, salt, kind, rounds, len)
            .map(Zeroizing::new)
            .map_err(p12_err)
    };
    use cbc::cipher::block_padding::Pkcs7;
    use cbc::cipher::{BlockDecryptMut, InnerIvInit, KeyIvInit};
    let wrong = |_| CryptoError::WrongPassphrase;
    let out = match alg.oid {
        x if x == pkcs12::PKCS_12_PBE_WITH_SHAAND3_KEY_TRIPLE_DES_CBC => {
            let key = derive(Pkcs12KeyType::EncryptionKey, 24)?;
            let iv = derive(Pkcs12KeyType::Iv, 8)?;
            cbc::Decryptor::<des::TdesEde3>::new_from_slices(&key, &iv)
                .map_err(p12_err)?
                .decrypt_padded_vec_mut::<Pkcs7>(data)
                .map_err(wrong)?
        }
        x if x == pkcs12::PKCS_12_PBE_WITH_SHAAND2_KEY_TRIPLE_DES_CBC => {
            let key = derive(Pkcs12KeyType::EncryptionKey, 16)?;
            let iv = derive(Pkcs12KeyType::Iv, 8)?;
            cbc::Decryptor::<des::TdesEde2>::new_from_slices(&key, &iv)
                .map_err(p12_err)?
                .decrypt_padded_vec_mut::<Pkcs7>(data)
                .map_err(wrong)?
        }
        x if x == pkcs12::PKCS_12_PBE_WITH_SHAAND128_BIT_RC2_CBC
            || x == pkcs12::PKCS_12_PBEWITH_SHAAND40_BIT_RC2_CBC =>
        {
            let len = if x == pkcs12::PKCS_12_PBEWITH_SHAAND40_BIT_RC2_CBC {
                5
            } else {
                16
            };
            let key = derive(Pkcs12KeyType::EncryptionKey, len)?;
            let iv = derive(Pkcs12KeyType::Iv, 8)?;
            let cipher = rc2::Rc2::new_with_eff_key_len(&key, len * 8);
            cbc::Decryptor::<rc2::Rc2>::inner_iv_slice_init(cipher, &iv)
                .map_err(p12_err)?
                .decrypt_padded_vec_mut::<Pkcs7>(data)
                .map_err(wrong)?
        }
        other => {
            return Err(CryptoError::Unsupported(format!(
                "PKCS#12 encryption {other}"
            )));
        }
    };
    Ok(Zeroizing::new(out))
}

// ------------------------------------------------------------------------------------------------
// Verschlüsseltes PKCS#8 für die Ablage

/// Privater Schlüssel als `ENCRYPTED PRIVATE KEY` (PBES2: PBKDF2-HMAC-SHA-256 + AES-256-CBC).
pub(crate) fn encrypt_private_key(
    key: &RsaPrivateKey,
    passphrase: &franko_core::secret::Secret,
    strength: KdfStrength,
) -> Result<String> {
    use rand::RngCore as _;
    if passphrase.expose().is_empty() {
        return Err(CryptoError::EmptyPassphrase);
    }
    let mut salt = [0u8; 16];
    let mut iv = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut iv);
    let iterations = match strength {
        KdfStrength::Normal => 600_000,
        KdfStrength::Weak => 1_000,
    };
    let params = pkcs5::pbes2::Parameters::pbkdf2_sha256_aes256cbc(iterations, &salt, &iv)
        .map_err(CryptoError::store)?;
    let plain = key.to_pkcs8_der().map_err(CryptoError::store)?;
    let pki = pkcs8::PrivateKeyInfo::try_from(plain.as_bytes()).map_err(CryptoError::store)?;
    let doc = pki
        .encrypt_with_params(params, passphrase.expose().as_bytes())
        .map_err(CryptoError::store)?;
    let pem = doc
        .to_pem("ENCRYPTED PRIVATE KEY", pkcs8::LineEnding::LF)
        .map_err(CryptoError::store)?;
    Ok(pem.to_string())
}

/// Liest einen mit [`encrypt_private_key`] abgelegten Schlüssel.
pub(crate) fn decrypt_private_key(
    pem: &str,
    passphrase: &franko_core::secret::Secret,
) -> Result<RsaPrivateKey> {
    RsaPrivateKey::from_pkcs8_encrypted_pem(pem, passphrase.expose().as_bytes())
        .map_err(|_| CryptoError::WrongPassphrase)
}

/// Liest einen unverschlüsselten privaten RSA-Schlüssel (PKCS#8- oder PKCS#1-PEM).
pub(crate) fn parse_plain_private_key(pem: &str) -> Result<RsaPrivateKey> {
    use rsa::pkcs1::DecodeRsaPrivateKey as _;
    RsaPrivateKey::from_pkcs8_pem(pem)
        .or_else(|_| RsaPrivateKey::from_pkcs1_pem(pem))
        .map_err(CryptoError::invalid_key)
}
