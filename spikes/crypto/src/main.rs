//! Spike M01: Interop von rPGP (`pgp`) mit GnuPG und von RustCrypto `cms` mit OpenSSL.
//!
//! Wegwerf-Code. Erst `crypto/make-fixtures.sh <ordner>`, dann
//!     cargo run -p spike-crypto -- <ordner>
//! Liest, was GnuPG/OpenSSL erzeugt haben, und erzeugt selbst Signaturen und verschlüsselte
//! Nachrichten, die anschließend mit `gpg` und `openssl` geprüft werden.

use std::path::{Path, PathBuf};
use std::process::Command;

use cms::builder::{
    ContentEncryptionAlgorithm, EnvelopedDataBuilder, KeyEncryptionInfo,
    KeyTransRecipientInfoBuilder, SignedDataBuilder, SignerInfoBuilder,
};
use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::ContentInfo;
use cms::enveloped_data::{EnvelopedData, RecipientIdentifier, RecipientInfo};
use cms::signed_data::{EncapsulatedContentInfo, SignedData, SignerIdentifier};
use der::asn1::OctetString;
use der::referenced::OwnedToRef;
use der::{Any, Decode, DecodePem, Encode, Tag};
use pgp::composed::{
    Deserializable, DetachedSignature, Message, MessageBuilder, SignedPublicKey, SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::types::{KeyDetails, Password};
use rsa::pkcs8::DecodePrivateKey;
use sha2::Digest;
use signature::Verifier;
use x509_cert::Certificate;
use x509_cert::spki::AlgorithmIdentifierOwned;

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn c<T>(r: Result<T, cms::builder::Error>) -> R<T> {
    r.map_err(|e| format!("{e:?}").into())
}

fn report(results: &mut Vec<(String, bool)>, name: impl Into<String>, r: R<bool>) {
    let name = name.into();
    match r {
        Ok(ok) => results.push((name, ok)),
        Err(e) => {
            results.push((format!("{name} – {e}"), false));
        }
    }
}

// ---------------------------------------------------------------- OpenPGP

fn pgp_keys(dir: &Path, k: &str) -> R<(SignedPublicKey, SignedSecretKey)> {
    let (pk, _) = SignedPublicKey::from_reader_single(std::fs::read(dir.join(format!("{k}.pub.asc")))?.as_slice())?;
    pk.verify_bindings()?;
    let (sk, _) = SignedSecretKey::from_reader_single(std::fs::read(dir.join(format!("{k}.sec.asc")))?.as_slice())?;
    sk.verify_bindings()?;
    Ok((pk, sk))
}

fn pgp_verify_gpg(dir: &Path, k: &str, msg: &[u8]) -> R<bool> {
    let (pk, _) = pgp_keys(dir, k)?;
    let (sig, _) = DetachedSignature::from_reader_single(std::fs::read(dir.join(format!("msg.{k}.sig")))?.as_slice())?;
    sig.verify(&pk, msg)?;
    // Gegenprobe: veränderte Nachricht muss scheitern.
    let mut tampered = msg.to_vec();
    tampered[0] ^= 1;
    Ok(sig.verify(&pk, &tampered).is_err())
}

fn pgp_decrypt_gpg(dir: &Path, k: &str, msg: &[u8]) -> R<bool> {
    let (_, sk) = pgp_keys(dir, k)?;
    let enc = std::fs::read(dir.join(format!("msg.{k}.asc")))?;
    let (m, _) = Message::from_reader(enc.as_slice())?;
    let mut m = m.decrypt(&Password::empty(), &sk)?;
    if m.is_compressed() {
        m = m.decompress()?;
    }
    Ok(m.as_data_vec()? == msg)
}

fn pgp_sign_for_gpg(dir: &Path, k: &str, msg: &[u8]) -> R<bool> {
    let (_, sk) = pgp_keys(dir, k)?;
    let sig = DetachedSignature::sign_binary_data(rand::thread_rng(), &sk.primary_key, &Password::empty(), HashAlgorithm::Sha256, msg)?;
    let out = dir.join(format!("rust.{k}.sig"));
    std::fs::write(&out, sig.to_armored_bytes(None.into())?)?;
    let st = Command::new("gpg")
        .env("GNUPGHOME", dir.join("gnupg"))
        .args(["--batch", "--quiet", "--verify"])
        .arg(&out)
        .arg(dir.join("msg.txt"))
        .output()?;
    Ok(st.status.success())
}

fn pgp_encrypt_for_gpg(dir: &Path, k: &str, msg: &[u8]) -> R<bool> {
    let (pk, _) = pgp_keys(dir, k)?;
    let sub = pk
        .public_subkeys
        .iter()
        .find(|s| s.algorithm().can_encrypt())
        .ok_or("kein Verschlüsselungs-Unterschlüssel")?;
    let mut b = MessageBuilder::from_bytes("", msg.to_vec()).seipd_v1(rand::thread_rng(), SymmetricKeyAlgorithm::AES256);
    b.encrypt_to_key(rand::thread_rng(), sub)?;
    let out = dir.join(format!("rust.{k}.asc"));
    std::fs::write(&out, b.to_armored_string(rand::thread_rng(), None.into())?)?;
    let o = Command::new("gpg")
        .env("GNUPGHOME", dir.join("gnupg"))
        .args(["--batch", "--quiet", "--pinentry-mode", "loopback", "--passphrase", "", "--decrypt"])
        .arg(&out)
        .output()?;
    Ok(o.status.success() && o.stdout == msg)
}

// ---------------------------------------------------------------- S/MIME (CMS)

fn smime_material(dir: &Path) -> R<(Certificate, rsa::RsaPrivateKey)> {
    let cert = Certificate::from_pem(std::fs::read(dir.join("smime.crt"))?)?;
    let key = rsa::RsaPrivateKey::from_pkcs8_pem(&std::fs::read_to_string(dir.join("smime.key"))?)?;
    Ok((cert, key))
}

fn cms_verify_openssl(dir: &Path, msg: &[u8]) -> R<bool> {
    let ci = ContentInfo::from_der(&std::fs::read(dir.join("signed.der"))?)?;
    let sd: SignedData = ci.content.decode_as()?;
    let content = sd
        .encap_content_info
        .econtent
        .as_ref()
        .ok_or("kein eingebetteter Inhalt")?
        .decode_as::<OctetString>()?;
    let si = sd.signer_infos.0.get(0).ok_or("kein SignerInfo")?;
    let attrs = si.signed_attrs.as_ref().ok_or("keine signierten Attribute")?;
    // messageDigest (1.2.840.113549.1.9.4) muss zum Inhalt passen.
    let md_attr = attrs
        .iter()
        .find(|a| a.oid == const_oid::db::rfc5911::ID_MESSAGE_DIGEST)
        .ok_or("kein messageDigest")?;
    let md = md_attr.values.get(0).ok_or("leer")?.decode_as::<OctetString>()?;
    let digest_ok = md.as_bytes() == sha2::Sha256::digest(content.as_bytes()).as_slice();
    // Zertifikat aus dem SignedData holen und die Signatur über die DER-kodierten Attribute prüfen.
    let cert = sd
        .certificates
        .as_ref()
        .and_then(|c| c.0.iter().find_map(|c| match c {
            CertificateChoices::Certificate(c) => Some(c.clone()),
            _ => None,
        }))
        .ok_or("kein Zertifikat")?;
    let pk = rsa::RsaPublicKey::try_from(cert.tbs_certificate.subject_public_key_info.owned_to_ref())?;
    let vk = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(pk);
    let sig = rsa::pkcs1v15::Signature::try_from(si.signature.as_bytes())?;
    let sig_ok = vk.verify(&attrs.to_der()?, &sig).is_ok();
    Ok(digest_ok && sig_ok && content.as_bytes() == msg)
}

fn cms_decrypt(dir: &Path, file: &str, msg: &[u8]) -> R<bool> {
    let (_, key) = smime_material(dir)?;
    let ci = ContentInfo::from_der(&std::fs::read(dir.join(file))?)?;
    let ed: EnvelopedData = ci.content.decode_as()?;
    let RecipientInfo::Ktri(ktri) = ed.recip_infos.0.get(0).ok_or("kein Empfänger")? else {
        return Err("kein KeyTransRecipientInfo".into());
    };
    let cek = match ktri.key_enc_alg.oid {
        const_oid::db::rfc5912::RSA_ENCRYPTION => key.decrypt(rsa::Pkcs1v15Encrypt, ktri.enc_key.as_bytes())?,
        const_oid::db::rfc5912::ID_RSAES_OAEP => key.decrypt(rsa::Oaep::new::<sha1_fallback::Sha1>(), ktri.enc_key.as_bytes())?,
        other => return Err(format!("Schlüsseltransport {other} nicht unterstützt").into()),
    };
    let alg = &ed.encrypted_content.content_enc_alg;
    if alg.oid != const_oid::db::rfc5911::ID_AES_256_CBC {
        return Err(format!("Inhaltsverschlüsselung {} nicht unterstützt", alg.oid).into());
    }
    let iv = alg.parameters.as_ref().ok_or("keine IV")?.decode_as::<OctetString>()?;
    let ct = ed.encrypted_content.encrypted_content.as_ref().ok_or("kein Inhalt")?;
    use aes::cipher::{BlockDecryptMut, KeyIvInit, block_padding::Pkcs7};
    let pt = cbc::Decryptor::<aes::Aes256>::new_from_slices(&cek, iv.as_bytes())?
        .decrypt_padded_vec_mut::<Pkcs7>(ct.as_bytes())
        .map_err(|e| format!("{e:?}"))?;
    Ok(pt == msg)
}

mod sha1_fallback {
    // OAEP in OpenSSL-CMS nutzt standardmäßig SHA-1 als Hash und MGF1-SHA-1.
    pub use sha1::Sha1;
}

fn cms_sign_for_openssl(dir: &Path, msg: &[u8]) -> R<bool> {
    let (cert, key) = smime_material(dir)?;
    let encap = EncapsulatedContentInfo {
        econtent_type: const_oid::db::rfc5911::ID_DATA,
        econtent: Some(Any::new(Tag::OctetString, msg.to_vec())?),
    };
    let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(key);
    let digest = AlgorithmIdentifierOwned { oid: const_oid::db::rfc5912::ID_SHA_256, parameters: None };
    let sid = SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: cert.tbs_certificate.issuer.clone(),
        serial_number: cert.tbs_certificate.serial_number.clone(),
    });
    let sib = c(SignerInfoBuilder::new(&signer, sid, digest.clone(), &encap, None))?;
    let mut sdb = SignedDataBuilder::new(&encap);
    c(sdb.add_digest_algorithm(digest))?;
    c(sdb.add_certificate(CertificateChoices::Certificate(cert)))?;
    c(sdb.add_signer_info::<_, rsa::pkcs1v15::Signature>(sib))?;
    let ci = c(sdb.build())?;
    let out = dir.join("rust-signed.der");
    std::fs::write(&out, ci.to_der()?)?;
    let o = Command::new("openssl")
        .args(["cms", "-verify", "-inform", "DER", "-purpose", "any", "-CAfile"])
        .arg(dir.join("smime.crt"))
        .arg("-in")
        .arg(&out)
        .output()?;
    Ok(o.status.success() && o.stdout == msg)
}

fn cms_encrypt_for_openssl(dir: &Path, msg: &[u8]) -> R<bool> {
    let (cert, _) = smime_material(dir)?;
    let pk = rsa::RsaPublicKey::try_from(cert.tbs_certificate.subject_public_key_info.owned_to_ref())?;
    let rid = RecipientIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
        issuer: cert.tbs_certificate.issuer.clone(),
        serial_number: cert.tbs_certificate.serial_number.clone(),
    });
    let mut rng = rand::thread_rng();
    let mut rng2 = rand::thread_rng();
    let ktri = c(KeyTransRecipientInfoBuilder::new(rid, KeyEncryptionInfo::Rsa(pk), &mut rng))?;
    let mut edb = c(EnvelopedDataBuilder::new(None, msg, ContentEncryptionAlgorithm::Aes256Cbc, None))?;
    c(edb.add_recipient_info(ktri))?;
    let ed = c(edb.build_with_rng(&mut rng2))?;
    let ci = ContentInfo { content_type: const_oid::db::rfc5911::ID_ENVELOPED_DATA, content: Any::encode_from(&ed)? };
    let out = dir.join("rust-enveloped.der");
    std::fs::write(&out, ci.to_der()?)?;
    let o = Command::new("openssl")
        .args(["cms", "-decrypt", "-inform", "DER", "-inkey"])
        .arg(dir.join("smime.key"))
        .arg("-recip")
        .arg(dir.join("smime.crt"))
        .arg("-in")
        .arg(&out)
        .output()?;
    Ok(o.status.success() && o.stdout == msg)
}

fn main() -> R<()> {
    let dir: PathBuf = std::env::args().nth(1).ok_or("Arbeitsordner aus make-fixtures.sh angeben")?.into();
    let msg = std::fs::read(dir.join("msg.txt"))?;
    let mut res = Vec::new();
    for k in ["ed", "rsa"] {
        report(&mut res, format!("OpenPGP {k}: GnuPG-Signatur prüfen (+ Manipulation erkannt)"), pgp_verify_gpg(&dir, k, &msg));
        report(&mut res, format!("OpenPGP {k}: GnuPG-verschlüsselte Nachricht entschlüsseln"), pgp_decrypt_gpg(&dir, k, &msg));
        report(&mut res, format!("OpenPGP {k}: rPGP-Signatur, gpg --verify"), pgp_sign_for_gpg(&dir, k, &msg));
        report(&mut res, format!("OpenPGP {k}: rPGP-Verschlüsselung, gpg --decrypt"), pgp_encrypt_for_gpg(&dir, k, &msg));
    }
    report(&mut res, "S/MIME: OpenSSL-SignedData prüfen (RSA/SHA-256)", cms_verify_openssl(&dir, &msg));
    report(&mut res, "S/MIME: OpenSSL-EnvelopedData entschlüsseln (RSA PKCS#1 v1.5, AES-256-CBC)", cms_decrypt(&dir, "enveloped.der", &msg));
    report(&mut res, "S/MIME: OpenSSL-EnvelopedData entschlüsseln (RSA-OAEP, AES-256-CBC)", cms_decrypt(&dir, "enveloped-oaep.der", &msg));
    report(&mut res, "S/MIME: cms-Builder signiert, openssl cms -verify", cms_sign_for_openssl(&dir, &msg));
    report(&mut res, "S/MIME: cms-Builder verschlüsselt, openssl cms -decrypt", cms_encrypt_for_openssl(&dir, &msg));
    for (name, ok) in res {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    }
    Ok(())
}
