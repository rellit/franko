//! Fremde OpenPGP-Schlüssel finden: Autocrypt-Kopfzeile (Level 1, nur lesen) und Web Key
//! Directory (draft-koch-openpgp-webkey-service). Abgerufen wird in der App; hier stehen nur
//! Auswertung und Adressen.

use sha1::Digest as _;

use crate::error::{CryptoError, Result};
use crate::mime;

/// Eine ausgewertete `Autocrypt:`-Kopfzeile.
#[derive(Clone, PartialEq, Eq)]
pub struct Autocrypt {
    /// Adresse in Kleinbuchstaben.
    pub addr: String,
    /// `prefer-encrypt=mutual`.
    pub prefer_encrypt: bool,
    /// Öffentlicher Schlüssel (binär).
    pub keydata: Vec<u8>,
}

impl std::fmt::Debug for Autocrypt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Autocrypt")
            .field("prefer_encrypt", &self.prefer_encrypt)
            .field("keydata", &self.keydata.len())
            .finish_non_exhaustive()
    }
}

impl Autocrypt {
    /// Liest den Wert einer `Autocrypt:`-Kopfzeile. Unbekannte Attribute ohne `_` machen die
    /// Kopfzeile ungültig (Autocrypt Level 1, 2.1).
    pub fn parse(value: &str) -> Result<Self> {
        let mut addr = None;
        let mut prefer_encrypt = false;
        let mut keydata = None;
        for part in value.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (k, v) = part.split_once('=').ok_or_else(|| {
                CryptoError::Malformed("Autocrypt attribute without value".into())
            })?;
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            match k.as_str() {
                "addr" => addr = Some(v.trim_matches('"').to_ascii_lowercase()),
                "prefer-encrypt" => prefer_encrypt = v.eq_ignore_ascii_case("mutual"),
                "keydata" => keydata = mime::decode_base64(v.as_bytes()),
                "type" if v == "1" => {}
                k if k.starts_with('_') => {}
                other => {
                    return Err(CryptoError::Unsupported(format!(
                        "Autocrypt attribute {other}"
                    )));
                }
            }
        }
        let addr = addr
            .filter(|a| a.contains('@'))
            .ok_or_else(|| CryptoError::Malformed("Autocrypt without addr".into()))?;
        let keydata = keydata
            .filter(|k| !k.is_empty())
            .ok_or_else(|| CryptoError::Malformed("Autocrypt without keydata".into()))?;
        Ok(Self {
            addr,
            prefer_encrypt,
            keydata,
        })
    }

    /// Die Autocrypt-Kopfzeile einer Mail, wenn es genau eine für die Absenderadresse gibt
    /// (sonst keine, wie die Spezifikation verlangt).
    pub fn from_message(raw: &[u8]) -> Option<Self> {
        let data = mime::normalize_crlf(raw);
        let (head, _) = mime::split_head(&data);
        let fields = mime::fields(head);
        let from = mime::field(&fields, "from").and_then(mime::address_of)?;
        if mime::field(&fields, "content-type")
            .is_some_and(|ct| mime::ContentType::parse(ct).is("multipart/report"))
        {
            return None;
        }
        let mut found: Vec<Self> = fields
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case("autocrypt"))
            .filter_map(|f| Self::parse(&f.value).ok())
            .filter(|a| a.addr == from)
            .collect();
        (found.len() == 1).then(|| found.remove(0))
    }
}

/// Adressen im Web Key Directory für eine Mailadresse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WkdUrls {
    /// `https://openpgpkey.<domain>/.well-known/openpgpkey/<domain>/hu/<hash>?l=<lokal>` – zuerst
    /// versuchen.
    pub advanced: String,
    /// `https://<domain>/.well-known/openpgpkey/hu/<hash>?l=<lokal>` – wenn die erweiterte
    /// Variante nicht erreichbar ist (DNS).
    pub direct: String,
}

/// WKD-Adressen (z-base32 von SHA-1 über den klein geschriebenen lokalen Teil).
pub fn wkd_urls(email: &str) -> Result<WkdUrls> {
    let email = email.trim();
    let (local, domain) = email
        .rsplit_once('@')
        .filter(|(l, d)| !l.is_empty() && !d.is_empty())
        .ok_or_else(|| CryptoError::Malformed(format!("not an address: {}", short(email))))?;
    let domain = domain.to_ascii_lowercase();
    let hash = wkd_hash(local);
    let l = percent_encode(local);
    Ok(WkdUrls {
        advanced: format!(
            "https://openpgpkey.{domain}/.well-known/openpgpkey/{domain}/hu/{hash}?l={l}"
        ),
        direct: format!("https://{domain}/.well-known/openpgpkey/hu/{hash}?l={l}"),
    })
}

/// z-base32(SHA-1(lokaler Teil in Kleinbuchstaben)), 32 Zeichen.
pub fn wkd_hash(local: &str) -> String {
    let digest = sha1::Sha1::digest(local.to_ascii_lowercase().as_bytes());
    zbase32(&digest)
}

fn zbase32(data: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ybndrfg8ejkmcpqxot1uwisza345h769";
    let mut out = String::with_capacity(data.len() * 8 / 5 + 1);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for &b in data {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Adresse gekürzt fürs Log: `al…@example.org`.
pub(crate) fn short(email: &str) -> String {
    match email.split_once('@') {
        Some((l, d)) => format!("{}…@{d}", l.chars().take(2).collect::<String>()),
        None => "…".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wkd_example_from_draft() {
        // draft-koch-openpgp-webkey-service, Abschnitt 3.1
        assert_eq!(wkd_hash("Joe.Doe"), "iy9q119eutrkn8s1mk4r39qejnbu3n5q");
        let urls = wkd_urls("Joe.Doe@Example.ORG").unwrap();
        assert_eq!(
            urls.advanced,
            "https://openpgpkey.example.org/.well-known/openpgpkey/example.org/hu/iy9q119eutrkn8s1mk4r39qejnbu3n5q?l=Joe.Doe"
        );
        assert_eq!(
            urls.direct,
            "https://example.org/.well-known/openpgpkey/hu/iy9q119eutrkn8s1mk4r39qejnbu3n5q?l=Joe.Doe"
        );
        assert!(wkd_urls("keine-adresse").is_err());
        assert_eq!(percent_encode("a+b c"), "a%2Bb%20c");
    }

    #[test]
    fn autocrypt_attributes() {
        let a = Autocrypt::parse(
            "addr=Alice@Example.org; prefer-encrypt=mutual; keydata=AAEC\r\n AwQ=",
        )
        .unwrap();
        assert_eq!(a.addr, "alice@example.org");
        assert!(a.prefer_encrypt);
        assert_eq!(a.keydata, vec![0, 1, 2, 3, 4]);
        assert!(Autocrypt::parse("addr=a@b.org; _ignored=1; keydata=AAEC").is_ok());
        assert!(Autocrypt::parse("addr=a@b.org; critical=1; keydata=AAEC").is_err());
        assert!(Autocrypt::parse("addr=a@b.org").is_err());
        assert!(Autocrypt::parse("keydata=AAEC").is_err());
        let raw = b"From: Alice <alice@example.org>\r\nAutocrypt: addr=alice@example.org; keydata=AAEC\r\nSubject: x\r\n\r\nHallo";
        assert!(Autocrypt::from_message(raw).is_some());
        let other = b"From: Bob <bob@example.org>\r\nAutocrypt: addr=alice@example.org; keydata=AAEC\r\n\r\nHallo";
        assert!(Autocrypt::from_message(other).is_none());
        assert_eq!(short("alice@example.org"), "al…@example.org");
    }
}
