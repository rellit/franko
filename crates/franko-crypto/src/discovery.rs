//! OpenPGP-Schlüssel in Mails und im Netz: `Autocrypt:` und `Autocrypt-Gossip:` (Autocrypt
//! Level 1, lesen und schreiben), die `OpenPGP:`-Kopfzeile
//! (draft-josefsson-openpgp-mailnews-header), angehängte Schlüssel (`application/pgp-keys`) und
//! Web Key Directory (draft-koch-openpgp-webkey-service). Abgerufen wird in der App; hier stehen
//! nur Auswertung, Erzeugung und Adressen.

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

    /// Wert für die Kopfzeile (`addr=…; [prefer-encrypt=mutual; ]keydata=…`), gefaltet nach
    /// RFC 5322: `keydata` in Folgezeilen zu 76 Zeichen, jede mit einem Leerzeichen davor.
    pub fn to_value(&self) -> String {
        self.value_with(self.prefer_encrypt)
    }

    /// Wert für `Autocrypt-Gossip:` (ohne `prefer-encrypt`, Autocrypt Level 1, 2.4).
    pub fn to_gossip_value(&self) -> String {
        self.value_with(false)
    }

    fn value_with(&self, prefer: bool) -> String {
        use base64::Engine as _;
        let data = base64::engine::general_purpose::STANDARD.encode(&self.keydata);
        let mut out = format!("addr={};", self.addr);
        if prefer {
            out.push_str(" prefer-encrypt=mutual;");
        }
        out.push_str(" keydata=");
        for chunk in data.as_bytes().chunks(76) {
            out.push_str("\r\n ");
            out.push_str(&String::from_utf8_lossy(chunk));
        }
        out
    }

    /// `Autocrypt-Gossip:`-Kopfzeilen aus dem Kopf einer entschlüsselten Entität (Autocrypt
    /// Level 1, 2.4). Ungültige fallen weg.
    pub fn gossip_of(entity: &[u8]) -> Vec<Self> {
        let data = mime::normalize_crlf(entity);
        let (head, _) = mime::split_head(&data);
        mime::fields(head)
            .iter()
            .filter(|f| f.name.eq_ignore_ascii_case("autocrypt-gossip"))
            .filter_map(|f| Self::parse(&f.value).ok())
            .map(|mut a| {
                a.prefer_encrypt = false;
                a
            })
            .collect()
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

/// Was die `OpenPGP:`-Kopfzeile über den bevorzugten Schutz sagt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preference {
    Sign,
    Encrypt,
    SignEncrypt,
    Unprotected,
}

impl Preference {
    fn as_str(self) -> &'static str {
        match self {
            Preference::Sign => "sign",
            Preference::Encrypt => "encrypt",
            Preference::SignEncrypt => "signencrypt",
            Preference::Unprotected => "unprotected",
        }
    }
}

/// Die `OpenPGP:`-Kopfzeile (draft-josefsson-openpgp-mailnews-header): Fingerprint, Adresse
/// zum Abruf des Schlüssels, bevorzugter Schutz.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenPgpHeader {
    /// Fingerprint (Hex, Großbuchstaben) oder Key-ID, wie angegeben.
    pub id: Option<String>,
    /// Nur `https://`-Adressen werden übernommen.
    pub url: Option<String>,
    pub preference: Option<Preference>,
}

impl OpenPgpHeader {
    pub fn parse(value: &str) -> Self {
        let mut out = Self::default();
        for part in value.split(';') {
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            let v = v.trim().trim_matches('"');
            match k.trim().to_ascii_lowercase().as_str() {
                "id" => {
                    let hex: String = v.chars().filter(|c| !c.is_whitespace()).collect();
                    if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                        out.id = Some(hex.to_ascii_uppercase());
                    }
                }
                "url" => {
                    let url: String = v.chars().filter(|c| !c.is_whitespace()).collect();
                    if url.to_ascii_lowercase().starts_with("https://") {
                        out.url = Some(url);
                    }
                }
                "preference" => {
                    out.preference = match v.to_ascii_lowercase().as_str() {
                        "sign" => Some(Preference::Sign),
                        "encrypt" => Some(Preference::Encrypt),
                        "signencrypt" => Some(Preference::SignEncrypt),
                        "unprotected" => Some(Preference::Unprotected),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Die erste `OpenPGP:`-Kopfzeile einer Mail.
    pub fn from_message(raw: &[u8]) -> Option<Self> {
        let data = mime::normalize_crlf(raw);
        let (head, _) = mime::split_head(&data);
        mime::field(&mime::fields(head), "openpgp").map(Self::parse)
    }

    pub fn to_value(&self) -> String {
        let mut parts = Vec::new();
        if let Some(id) = &self.id {
            parts.push(format!("id={id}"));
        }
        if let Some(url) = &self.url {
            parts.push(format!("url={url}"));
        }
        if let Some(p) = self.preference {
            parts.push(format!("preference={}", p.as_str()));
        }
        parts.join("; ")
    }
}

/// Höchstens so viele angehängte Schlüssel je Mail und so groß darf jeder sein.
const MAX_ATTACHED: usize = 4;
const MAX_ATTACHED_SIZE: usize = 256 * 1024;

/// Angehängte öffentliche Schlüssel einer (entschlüsselten) Mail: Teile mit
/// `application/pgp-keys` oder `.asc`-Dateien mit einem `PUBLIC KEY BLOCK` (so hängen
/// Thunderbird und andere Programme den eigenen Schlüssel an).
pub fn attached_keys(raw: &[u8]) -> Vec<Vec<u8>> {
    fn walk(data: &[u8], depth: usize, out: &mut Vec<Vec<u8>>) {
        if depth > 8 || out.len() >= MAX_ATTACHED {
            return;
        }
        let e = mime::entity(data);
        if e.ctype.is_multipart() {
            if let Some(b) = e.ctype.param("boundary")
                && let Some(mp) = mime::multipart(e.body, b)
            {
                for r in mp.parts {
                    walk(&e.body[r], depth + 1, out);
                }
            }
            return;
        }
        let name = e
            .ctype
            .param("name")
            .map(str::to_owned)
            .or_else(|| {
                mime::field(&e.fields, "content-disposition")
                    .map(mime::ContentType::parse)
                    .and_then(|d| d.param("filename").map(str::to_owned))
            })
            .unwrap_or_default()
            .to_ascii_lowercase();
        let keys = e.ctype.mime == "application/pgp-keys";
        if !(keys || name.ends_with(".asc")) || e.body.len() > MAX_ATTACHED_SIZE * 2 {
            return;
        }
        let body = mime::decode_transfer(e.body, &e.cte);
        if body.len() > MAX_ATTACHED_SIZE {
            return;
        }
        let armored = mime::find(&body, b"-----BEGIN PGP PUBLIC KEY BLOCK-----").is_some();
        let binary = keys && body.first().is_some_and(|b| b & 0x80 != 0);
        if armored || binary {
            out.push(body);
        }
    }
    let data = mime::normalize_crlf(raw);
    let mut out = Vec::new();
    walk(&data, 0, &mut out);
    out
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

/// Öffentliche Schlüssel aus einem Abruf (höchstens [`crate::MAX_KEY_SIZE`]).
fn public_keys(data: &[u8]) -> Vec<pgp::composed::SignedPublicKey> {
    if data.len() > crate::MAX_KEY_SIZE {
        return Vec::new();
    }
    crate::openpgp::parse_keys(data)
        .unwrap_or_default()
        .into_iter()
        .map(|k| match k {
            pgp::composed::PublicOrSecret::Public(p) => p,
            pgp::composed::PublicOrSecret::Secret(s) => s.to_public_key(),
        })
        .collect()
}

/// Enthält `data` einen OpenPGP-Schlüssel mit User-ID für `email`? Damit prüft die Suche einen
/// Treffer nach Adresse, bevor er zählt.
pub fn has_key_for(data: &[u8], email: &str) -> bool {
    let email = email.trim().to_ascii_lowercase();
    public_keys(data)
        .iter()
        .any(|k| crate::openpgp::only_email(k, &email).is_some())
}

/// Enthält `data` den Schlüssel mit genau diesem Fingerabdruck (Primär- oder Unterschlüssel)?
pub fn has_fingerprint(data: &[u8], fingerprint: &str) -> bool {
    let want: String = fingerprint
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    public_keys(data)
        .iter()
        .any(|k| crate::openpgp::has_fingerprint(k, &want))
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
    fn openpgp_header_round_trip() {
        let h = OpenPgpHeader::parse(
            "id=0123 4567 89AB CDEF 0123  4567 89ab cdef 0123 4567; url=\"https://example.org/k.asc\"; preference=signencrypt",
        );
        assert_eq!(
            h.id.as_deref(),
            Some("0123456789ABCDEF0123456789ABCDEF01234567")
        );
        assert_eq!(h.url.as_deref(), Some("https://example.org/k.asc"));
        assert_eq!(h.preference, Some(Preference::SignEncrypt));
        assert_eq!(OpenPgpHeader::parse(&h.to_value()), h);
        let bad = OpenPgpHeader::parse("url=http://example.org/k; id=xyz; preference=immer");
        assert_eq!(bad, OpenPgpHeader::default());
        let raw = b"From: a@example.org\r\nOpenPGP: id=AB12; preference=sign\r\n\r\nx";
        assert_eq!(
            OpenPgpHeader::from_message(raw).unwrap().preference,
            Some(Preference::Sign)
        );
    }

    #[test]
    fn autocrypt_value_is_folded_and_parses_back() {
        let a = Autocrypt {
            addr: "anna@example.org".into(),
            prefer_encrypt: true,
            keydata: (0..=255u8).cycle().take(700).collect(),
        };
        let v = a.to_value();
        assert!(
            v.starts_with("addr=anna@example.org; prefer-encrypt=mutual; keydata=\r\n "),
            "{v}"
        );
        assert!(v.split("\r\n").all(|l| l.len() <= 78), "{v}");
        let raw = format!(
            "From: anna@example.org\r\nAutocrypt: {v}\r\nContent-Type: text/plain\r\n\r\nx"
        );
        assert!(Autocrypt::from_message(raw.as_bytes()) == Some(a.clone()));
        let g = a.to_gossip_value();
        assert!(!g.contains("prefer-encrypt"), "{g}");
        let entity = format!(
            "Autocrypt-Gossip: {g}\r\nAutocrypt-Gossip: kaputt\r\nContent-Type: text/plain\r\n\r\nx"
        );
        let gossip = Autocrypt::gossip_of(entity.as_bytes());
        assert_eq!(gossip.len(), 1);
        assert!(!gossip[0].prefer_encrypt);
        assert_eq!(gossip[0].keydata, a.keydata);
    }

    #[test]
    fn attached_keys_are_found_in_parts() {
        let key = "-----BEGIN PGP PUBLIC KEY BLOCK-----\r\n\r\nxjMEAA==\r\n-----END PGP PUBLIC KEY BLOCK-----\r\n";
        let raw = format!(
            "From: a@example.org\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nHallo\r\n--b\r\nContent-Type: application/pgp-keys; name=\"OpenPGP_0xABC.asc\"\r\nContent-Disposition: attachment; filename=\"OpenPGP_0xABC.asc\"\r\n\r\n{key}\r\n--b\r\nContent-Type: application/octet-stream; name=\"notiz.asc\"\r\n\r\nnur Text\r\n--b--\r\n"
        );
        let found = attached_keys(raw.as_bytes());
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with(b"-----BEGIN PGP PUBLIC KEY BLOCK-----"));
        assert!(
            attached_keys(b"From: a@example.org\r\nContent-Type: text/plain\r\n\r\nx").is_empty()
        );
    }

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
