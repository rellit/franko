//! Ausgehende Mails signieren und verschlüsseln.
//!
//! - PGP/MIME signiert (RFC 3156, 5): `multipart/signed; micalg=pgp-sha256`, abgetrennte
//!   Signatur `signature.asc`.
//! - PGP/MIME verschlüsselt (RFC 3156, 4 und 6.2): `multipart/encrypted` mit `Version: 1` und
//!   `encrypted.asc`; signiert und verschlüsselt in einer OpenPGP-Nachricht.
//! - S/MIME signiert (RFC 8551, 3.5.3): `multipart/signed; micalg=sha-256`, `smime.p7s`.
//! - S/MIME verschlüsselt: `application/pkcs7-mime; smime-type=enveloped-data`, AES-256-CBC,
//!   RSA-Schlüsseltransport; signiert und verschlüsselt = erst signieren, dann verschlüsseln.
//!
//! Verschlüsselt wird immer auch an den eigenen Schlüssel bzw. das eigene Zertifikat, damit die
//! Kopie in „Gesendet“ lesbar bleibt. Die Kopie bekommt dieselbe geschützte Entität wie die
//! Versandfassung ([`crate::mime::with_entity_of`]).

use pgp::composed::SignedPublicKey;

use crate::error::{CryptoError, Result};
use crate::mime;
use crate::openpgp;
use crate::smime::{self, Cert};
use crate::store::{KeyStore, Unlocked, UnlockedKey, now_unix};
use crate::types::{KeyRef, Method};

/// Wie eine ausgehende Mail geschützt wird.
#[derive(Debug, Clone, Copy)]
pub struct Protection<'a> {
    pub method: Method,
    /// Signieren mit diesem entsperrten eigenen Schlüssel.
    pub sign: Option<&'a UnlockedKey>,
    /// Verschlüsseln an diese Adressen (alle Empfänger aus An, Kopie und Blindkopie) und
    /// zusätzlich an den eigenen Schlüssel. `None`: nicht verschlüsseln.
    pub encrypt_to: Option<&'a [String]>,
    /// Eigener Schlüssel bzw. eigenes Zertifikat zum Mitverschlüsseln; ohne Angabe der
    /// Signaturschlüssel.
    pub own: Option<&'a KeyRef>,
    /// Beim Verschlüsseln die Kopfzeilen schützen (RFC 9788): innen alle, außen Betreff „[...]“.
    pub protect_headers: bool,
    /// Beim OpenPGP-Verschlüsseln an mehrere (An, Kopie) deren Schlüssel als
    /// `Autocrypt-Gossip:` in den verschlüsselten Teil legen, damit alle einander antworten
    /// können. Blindkopien bleiben außen vor.
    pub gossip: bool,
}

impl<'a> Protection<'a> {
    /// Signieren und/oder verschlüsseln, ohne geschützte Kopfzeilen und Gossip.
    pub fn new(
        method: Method,
        sign: Option<&'a UnlockedKey>,
        encrypt_to: Option<&'a [String]>,
        own: Option<&'a KeyRef>,
    ) -> Self {
        Self {
            method,
            sign,
            encrypt_to,
            own,
            protect_headers: false,
            gossip: false,
        }
    }
}

/// Schützt eine vollständige Mail (wie `franko_mime::compose::build` sie liefert): äußere
/// Kopfzeilen bleiben, die MIME-Entität wird signiert und/oder verschlüsselt.
///
/// Beim Verschlüsseln mit [`Protection::protect_headers`] sieht man außen nur noch „[...]“ als
/// Betreff ([`mime::protect_headers`]); die Kopie für „Gesendet“ bekommt dann
/// [`mime::obscure_outer`] auf ihre äußeren Kopfzeilen.
pub fn protect_message(raw: &[u8], store: &KeyStore, p: &Protection<'_>) -> Result<Vec<u8>> {
    let (mut outer, mut entity) = mime::split_message(raw);
    if p.encrypt_to.is_some() {
        if p.gossip && p.method == Method::OpenPgp {
            let rcpts = mime::visible_recipients(&outer);
            if rcpts.len() >= 2 {
                let extra: Vec<(String, String)> = rcpts
                    .iter()
                    .filter_map(|a| store.gossip_for(a))
                    .map(|g| ("Autocrypt-Gossip".to_owned(), g.to_gossip_value()))
                    .collect();
                entity = mime::prepend_fields(&entity, &extra);
            }
        }
        if p.protect_headers {
            (outer, entity) = mime::protect_headers(&outer, &entity);
        }
    }
    let protected = protect_entity(&entity, store, p)?;
    Ok(mime::join_message(&outer, &protected))
}

/// Schützt eine MIME-Entität (nur `Content-*`-Kopfzeilen und Inhalt).
pub fn protect_entity(entity: &[u8], store: &KeyStore, p: &Protection<'_>) -> Result<Vec<u8>> {
    if p.sign.is_none() && p.encrypt_to.is_none() {
        return Ok(mime::normalize_crlf(entity));
    }
    if let Some(k) = p.sign
        && k.method() != p.method
    {
        return Err(CryptoError::CannotSign);
    }
    let prepared = mime::prepare_for_signing(entity);
    tracing::debug!(
        method = %p.method,
        sign = p.sign.is_some(),
        recipients = p.encrypt_to.map_or(0, <[String]>::len),
        "Mail wird geschützt"
    );
    match p.method {
        Method::OpenPgp => {
            let signer = match p.sign.map(|k| &k.inner) {
                Some(Unlocked::OpenPgp(s)) => Some(s.as_ref()),
                Some(Unlocked::Smime { .. }) => return Err(CryptoError::CannotSign),
                None => None,
            };
            match p.encrypt_to {
                None => {
                    let Some(signer) = signer else {
                        return Err(CryptoError::CannotSign);
                    };
                    let sig = openpgp::sign_detached(&prepared, signer)?;
                    Ok(pgp_signed(&prepared, &sig))
                }
                Some(rcpts) => {
                    let keys = pgp_recipients(store, rcpts, own_ref(p))?;
                    let refs: Vec<&SignedPublicKey> = keys.iter().collect();
                    let ct = openpgp::encrypt(&prepared, &refs, signer, now_unix())?;
                    Ok(pgp_encrypted(&ct))
                }
            }
        }
        Method::Smime => {
            let mut out = prepared;
            match p.sign.map(|k| &k.inner) {
                Some(Unlocked::Smime { key, cert, chain }) => {
                    let der = smime::sign_detached(&out, cert, chain, key)?;
                    out = smime_signed(&out, &der);
                }
                Some(Unlocked::OpenPgp(_)) => return Err(CryptoError::CannotSign),
                None => {}
            }
            if let Some(rcpts) = p.encrypt_to {
                let certs = smime_recipients(store, rcpts, own_ref(p))?;
                let refs: Vec<&Cert> = certs.iter().collect();
                let der = smime::encrypt(&out, &refs)?;
                out = smime_enveloped(&der);
            }
            Ok(out)
        }
    }
}

fn own_ref<'a>(p: &Protection<'a>) -> Option<&'a KeyRef> {
    p.own.or(p.sign.map(UnlockedKey::key_ref))
}

fn pgp_recipients(
    store: &KeyStore,
    rcpts: &[String],
    own: Option<&KeyRef>,
) -> Result<Vec<SignedPublicKey>> {
    let own = own
        .filter(|k| k.method == Method::OpenPgp)
        .and_then(|k| store.pgp_public(&k.fingerprint))
        .ok_or(CryptoError::NoOwnKey)?;
    let mut keys = vec![own.clone()];
    let mut missing = Vec::new();
    for addr in rcpts {
        match store
            .find_for(Method::OpenPgp, addr)
            .and_then(|k| store.pgp_public(&k.key.fingerprint))
        {
            Some(k) => {
                if !keys.iter().any(|x| x.primary_key == k.primary_key) {
                    keys.push(k.clone());
                }
            }
            None => missing.push(addr.trim().to_owned()),
        }
    }
    if !missing.is_empty() {
        return Err(CryptoError::MissingKeys(missing));
    }
    Ok(keys)
}

fn smime_recipients(store: &KeyStore, rcpts: &[String], own: Option<&KeyRef>) -> Result<Vec<Cert>> {
    let own = own
        .filter(|k| k.method == Method::Smime)
        .and_then(|k| store.cert(&k.fingerprint))
        .ok_or(CryptoError::NoOwnKey)?;
    let mut certs = vec![own.clone()];
    let mut missing = Vec::new();
    for addr in rcpts {
        match store
            .find_for(Method::Smime, addr)
            .and_then(|k| store.cert(&k.key.fingerprint))
        {
            Some(c) => {
                if !certs.iter().any(|x| x.der == c.der) {
                    certs.push(c.clone());
                }
            }
            None => missing.push(addr.trim().to_owned()),
        }
    }
    if !missing.is_empty() {
        return Err(CryptoError::MissingKeys(missing));
    }
    Ok(certs)
}

/// `multipart/signed` aus signierter Entität und Signaturteil.
fn multipart_signed(
    protocol: &str,
    micalg: &str,
    preamble: &str,
    signed: &[u8],
    signature_part: &[u8],
) -> Vec<u8> {
    let mut all = signed.to_vec();
    all.extend_from_slice(signature_part);
    let b = mime::boundary(&all);
    let mut out = Vec::with_capacity(all.len() + 512);
    out.extend_from_slice(
        format!(
            "Content-Type: multipart/signed; protocol=\"{protocol}\"; micalg={micalg};\r\n boundary=\"{b}\"\r\n\r\n{preamble}\r\n\r\n--{b}\r\n"
        )
        .as_bytes(),
    );
    out.extend_from_slice(signed);
    out.extend_from_slice(format!("\r\n--{b}\r\n").as_bytes());
    out.extend_from_slice(signature_part);
    if !signature_part.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{b}--\r\n").as_bytes());
    out
}

fn pgp_signed(signed: &[u8], armored_sig: &[u8]) -> Vec<u8> {
    let mut part = b"Content-Type: application/pgp-signature; name=\"signature.asc\"\r\n\
Content-Description: OpenPGP digital signature\r\n\
Content-Disposition: attachment; filename=\"signature.asc\"\r\n\r\n"
        .to_vec();
    part.extend_from_slice(armored_sig);
    multipart_signed(
        "application/pgp-signature",
        "pgp-sha256",
        "This is an OpenPGP/MIME signed message (RFC 4880 and 3156)",
        signed,
        &part,
    )
}

pub(crate) fn pgp_encrypted(armored: &[u8]) -> Vec<u8> {
    let b = mime::boundary(armored);
    let mut out = format!(
        "Content-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\";\r\n boundary=\"{b}\"\r\n\r\n\
This is an OpenPGP/MIME encrypted message (RFC 4880 and 3156)\r\n\
--{b}\r\n\
Content-Type: application/pgp-encrypted\r\n\
Content-Description: PGP/MIME version identification\r\n\r\n\
Version: 1\r\n\r\n\
--{b}\r\n\
Content-Type: application/octet-stream; name=\"encrypted.asc\"\r\n\
Content-Description: OpenPGP encrypted message\r\n\
Content-Disposition: inline; filename=\"encrypted.asc\"\r\n\r\n"
    )
    .into_bytes();
    out.extend_from_slice(armored);
    if !armored.ends_with(b"\r\n") {
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    out
}

fn smime_signed(signed: &[u8], der: &[u8]) -> Vec<u8> {
    let mut part = b"Content-Type: application/pkcs7-signature; name=\"smime.p7s\"\r\n\
Content-Transfer-Encoding: base64\r\n\
Content-Disposition: attachment; filename=\"smime.p7s\"\r\n\
Content-Description: S/MIME Cryptographic Signature\r\n\r\n"
        .to_vec();
    part.extend_from_slice(&mime::base64_lines(der));
    multipart_signed(
        "application/pkcs7-signature",
        "sha-256",
        "This is a cryptographically signed message in MIME format.",
        signed,
        &part,
    )
}

fn smime_enveloped(der: &[u8]) -> Vec<u8> {
    let mut out = b"Content-Type: application/pkcs7-mime; smime-type=enveloped-data;\r\n name=\"smime.p7m\"\r\n\
Content-Transfer-Encoding: base64\r\n\
Content-Disposition: attachment; filename=\"smime.p7m\"\r\n\
Content-Description: S/MIME Encrypted Message\r\n\r\n"
        .to_vec();
    out.extend_from_slice(&mime::base64_lines(der));
    out
}
