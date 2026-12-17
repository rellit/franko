//! Erkennen, ob und wie eine Mail signiert oder verschlüsselt ist.

use std::ops::Range;

use crate::mime::{self, ContentType};
use crate::smime;
use crate::types::Method;

/// Krypto-Aufbau einer Mail (der äußersten Schicht).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptoKind {
    /// Weder signiert noch verschlüsselt.
    None,
    /// PGP/MIME signiert: `multipart/signed; protocol="application/pgp-signature"`.
    PgpSigned,
    /// PGP/MIME verschlüsselt: `multipart/encrypted; protocol="application/pgp-encrypted"`.
    PgpEncrypted,
    /// Inline-PGP, klarsigniert (`-----BEGIN PGP SIGNED MESSAGE-----` in einem Textteil).
    PgpInlineSigned,
    /// Inline-PGP, verschlüsselt (`-----BEGIN PGP MESSAGE-----` in einem Textteil).
    PgpInlineEncrypted,
    /// S/MIME abgetrennt signiert: `multipart/signed; protocol="application/pkcs7-signature"`
    /// (auch `x-pkcs7-signature`).
    SmimeSigned,
    /// S/MIME undurchsichtig signiert: `application/pkcs7-mime; smime-type=signed-data`.
    SmimeOpaqueSigned,
    /// S/MIME verschlüsselt: `application/pkcs7-mime; smime-type=enveloped-data`.
    SmimeEncrypted,
    /// Signiert oder verschlüsselt, aber in einer Form, die Franko nicht liest (z. B.
    /// `multipart/signed` mit unbekanntem Protokoll, S/MIME `authEnveloped-data` oder
    /// `compressed-data`).
    Unsupported,
}

impl CryptoKind {
    pub fn method(self) -> Option<Method> {
        match self {
            Self::PgpSigned
            | Self::PgpEncrypted
            | Self::PgpInlineSigned
            | Self::PgpInlineEncrypted => Some(Method::OpenPgp),
            Self::SmimeSigned | Self::SmimeOpaqueSigned | Self::SmimeEncrypted => {
                Some(Method::Smime)
            }
            Self::None | Self::Unsupported => None,
        }
    }

    pub fn is_encrypted(self) -> bool {
        matches!(
            self,
            Self::PgpEncrypted | Self::PgpInlineEncrypted | Self::SmimeEncrypted
        )
    }

    pub fn is_signed(self) -> bool {
        matches!(
            self,
            Self::PgpSigned | Self::PgpInlineSigned | Self::SmimeSigned | Self::SmimeOpaqueSigned
        )
    }
}

/// Erkennt den Krypto-Aufbau einer Mail (Rohdaten, RFC 5322) oder einer MIME-Entität.
pub fn detect(raw: &[u8]) -> CryptoKind {
    let data = mime::normalize_crlf(raw);
    let e = mime::entity(&data);
    let kind = detect_entity(&e.ctype, &e.fields, e.body, &e.cte);
    if kind != CryptoKind::None {
        return kind;
    }
    match find_inline(&data) {
        Some(found) if found.encrypted => CryptoKind::PgpInlineEncrypted,
        Some(_) => CryptoKind::PgpInlineSigned,
        None => CryptoKind::None,
    }
}

fn is_pkcs7_mime(ct: &ContentType, fields: &[mime::Field<'_>]) -> bool {
    if ct.is("application/pkcs7-mime") || ct.is("application/x-pkcs7-mime") {
        return true;
    }
    // Manche Programme schicken `application/octet-stream` mit Dateiname `smime.p7m`.
    if ct.is("application/octet-stream") {
        let name = ct
            .param("name")
            .map(str::to_owned)
            .or_else(|| {
                mime::field(fields, "content-disposition")
                    .map(ContentType::parse)
                    .and_then(|d| d.param("filename").map(str::to_owned))
            })
            .unwrap_or_default()
            .to_ascii_lowercase();
        return name.ends_with(".p7m");
    }
    false
}

fn detect_entity(
    ct: &ContentType,
    fields: &[mime::Field<'_>],
    body: &[u8],
    cte: &str,
) -> CryptoKind {
    if ct.is("multipart/signed") {
        let protocol = ct.param("protocol").unwrap_or("").to_ascii_lowercase();
        return match protocol.as_str() {
            "application/pgp-signature" => CryptoKind::PgpSigned,
            "application/pkcs7-signature" | "application/x-pkcs7-signature" => {
                CryptoKind::SmimeSigned
            }
            _ => CryptoKind::Unsupported,
        };
    }
    if ct.is("multipart/encrypted") {
        let protocol = ct.param("protocol").unwrap_or("").to_ascii_lowercase();
        return if protocol == "application/pgp-encrypted" {
            CryptoKind::PgpEncrypted
        } else {
            CryptoKind::Unsupported
        };
    }
    if is_pkcs7_mime(ct, fields) {
        let smime_type = ct.param("smime-type").unwrap_or("").to_ascii_lowercase();
        return match smime_type.as_str() {
            "enveloped-data" => CryptoKind::SmimeEncrypted,
            "signed-data" => CryptoKind::SmimeOpaqueSigned,
            "" => {
                // Ohne smime-type: in den Inhalt schauen.
                let der = mime::decode_transfer(body, cte);
                match smime::content_type(&der) {
                    Some(o) if o == smime::oid::ENVELOPED_DATA => CryptoKind::SmimeEncrypted,
                    Some(o) if o == smime::oid::SIGNED_DATA => CryptoKind::SmimeOpaqueSigned,
                    _ => CryptoKind::Unsupported,
                }
            }
            _ => CryptoKind::Unsupported,
        };
    }
    CryptoKind::None
}

/// Ein Textteil mit Inline-PGP.
#[derive(Debug, Clone)]
pub(crate) struct InlinePart {
    /// Bytebereich des Teils (Kopf und Inhalt) in den normalisierten Daten.
    pub range: Range<usize>,
    /// Dekodierter Text des Teils.
    pub text: Vec<u8>,
    pub encrypted: bool,
}

/// Sucht Inline-PGP im ersten Textteil: die Mail selbst als `text/plain` oder der erste
/// `text/plain`-Teil in `multipart/mixed` bzw. `multipart/alternative` (bis Tiefe 3).
/// `data` muss CRLF-normalisiert sein.
pub(crate) fn find_inline(data: &[u8]) -> Option<InlinePart> {
    find_inline_in(data, 0..data.len(), 0)
}

fn find_inline_in(data: &[u8], range: Range<usize>, depth: usize) -> Option<InlinePart> {
    let part = &data[range.clone()];
    let e = mime::entity(part);
    if e.ctype.is("text/plain") {
        let text = mime::decode_transfer(e.body, &e.cte);
        let encrypted = has_line(&text, b"-----BEGIN PGP MESSAGE-----");
        let signed = has_line(&text, b"-----BEGIN PGP SIGNED MESSAGE-----");
        let encrypted = encrypted && !signed_first(&text);
        return (encrypted || signed).then_some(InlinePart {
            range,
            text,
            encrypted,
        });
    }
    if depth >= 3 || !(e.ctype.is("multipart/mixed") || e.ctype.is("multipart/alternative")) {
        return None;
    }
    let boundary = e.ctype.param("boundary")?;
    let mp = mime::multipart(e.body, boundary)?;
    let body_offset = range.start + (part.len() - e.body.len());
    let first = mp.parts.first()?;
    let sub = body_offset + first.start..body_offset + first.end;
    find_inline_in(data, sub, depth + 1)
}

/// Steht `marker` am Anfang einer Zeile?
pub(crate) fn has_line(text: &[u8], marker: &[u8]) -> bool {
    line_start(text, marker).is_some()
}

pub(crate) fn line_start(text: &[u8], marker: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = mime::find(&text[from..], marker) {
        let pos = from + i;
        if pos == 0 || text[pos - 1] == b'\n' {
            return Some(pos);
        }
        from = pos + 1;
    }
    None
}

/// Kommt die Klarsignatur vor dem verschlüsselten Block?
fn signed_first(text: &[u8]) -> bool {
    match (
        line_start(text, b"-----BEGIN PGP SIGNED MESSAGE-----"),
        line_start(text, b"-----BEGIN PGP MESSAGE-----"),
    ) {
        (Some(s), Some(m)) => s < m,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_types() {
        let k = |ct: &str| detect(format!("Content-Type: {ct}\r\n\r\nx").as_bytes());
        assert_eq!(
            k("multipart/signed; protocol=\"application/pgp-signature\"; boundary=b"),
            CryptoKind::PgpSigned
        );
        assert_eq!(
            k("multipart/signed; protocol=\"application/x-pkcs7-signature\"; boundary=b"),
            CryptoKind::SmimeSigned
        );
        assert_eq!(
            k("multipart/encrypted; protocol=\"application/pgp-encrypted\"; boundary=b"),
            CryptoKind::PgpEncrypted
        );
        assert_eq!(
            k("application/x-pkcs7-mime; smime-type=enveloped-data; name=smime.p7m"),
            CryptoKind::SmimeEncrypted
        );
        assert_eq!(
            k("application/pkcs7-mime; smime-type=signed-data"),
            CryptoKind::SmimeOpaqueSigned
        );
        assert_eq!(
            k("application/pkcs7-mime; smime-type=compressed-data"),
            CryptoKind::Unsupported
        );
        assert_eq!(
            k("multipart/signed; protocol=\"application/foo\"; boundary=b"),
            CryptoKind::Unsupported
        );
        assert_eq!(k("text/plain"), CryptoKind::None);
    }

    #[test]
    fn inline_in_text_and_mixed() {
        let plain =
            b"Content-Type: text/plain\r\n\r\nHallo\r\n-----BEGIN PGP MESSAGE-----\r\nx\r\n";
        assert_eq!(detect(plain), CryptoKind::PgpInlineEncrypted);
        let quoted = b"Content-Type: text/plain\r\n\r\n> -----BEGIN PGP MESSAGE-----\r\n";
        assert_eq!(detect(quoted), CryptoKind::None);
        let mixed = b"Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\n-----BEGIN PGP SIGNED MESSAGE-----\r\nHash: SHA256\r\n\r\nx\r\n--b--\r\n";
        assert_eq!(detect(mixed), CryptoKind::PgpInlineSigned);
        let qp = b"Content-Type: text/plain\r\nContent-Transfer-Encoding: base64\r\n\r\nLS0tLS1CRUdJTiBQR1AgTUVTU0FHRS0tLS0tCg==\r\n";
        assert_eq!(detect(qp), CryptoKind::PgpInlineEncrypted);
    }
}
