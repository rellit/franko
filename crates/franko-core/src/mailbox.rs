//! Ordnernamen: modifiziertes UTF-7 (RFC 3501, 5.1.3) und Hierarchie über das Trennzeichen.

use base64::Engine as _;
use base64::alphabet::IMAP_MUTF7;
use base64::engine::{GeneralPurpose, GeneralPurposeConfig};

const MUTF7: GeneralPurpose = GeneralPurpose::new(
    &IMAP_MUTF7,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
);

/// Dekodiert einen Ordnernamen aus modifiziertem UTF-7. Ungültige Stellen bleiben, wie sie sind –
/// lieber ein seltsamer Name als ein fehlender Ordner.
pub fn decode_mutf7(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut rest = name;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('-') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let encoded = &after[..end];
        if encoded.is_empty() {
            out.push('&');
        } else {
            match MUTF7.decode(encoded) {
                Ok(bytes) if bytes.len() % 2 == 0 => {
                    let units: Vec<u16> = bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_be_bytes(*c))
                        .collect();
                    match String::from_utf16(&units) {
                        Ok(s) => out.push_str(&s),
                        Err(_) => out.push_str(&rest[start..start + end + 2]),
                    }
                }
                _ => out.push_str(&rest[start..start + end + 2]),
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Kodiert einen Ordnernamen in modifiziertes UTF-7 (für neue Ordner, M07).
pub fn encode_mutf7(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending: Vec<u16> = Vec::new();
    let flush = |pending: &mut Vec<u16>, out: &mut String| {
        if pending.is_empty() {
            return;
        }
        let bytes: Vec<u8> = pending.iter().flat_map(|u| u.to_be_bytes()).collect();
        out.push('&');
        out.push_str(&MUTF7.encode(bytes));
        out.push('-');
        pending.clear();
    };
    for c in name.chars() {
        if c == '&' {
            flush(&mut pending, &mut out);
            out.push_str("&-");
        } else if (' '..='~').contains(&c) {
            flush(&mut pending, &mut out);
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            pending.extend_from_slice(c.encode_utf16(&mut buf));
        }
    }
    flush(&mut pending, &mut out);
    out
}

/// Anzeigename (letzter Teil) und Tiefe eines Ordners in der Hierarchie.
pub fn leaf_and_depth(name: &str, delimiter: Option<char>) -> (&str, usize) {
    match delimiter {
        Some(d) => {
            let depth = name.matches(d).count();
            (name.rsplit(d).next().unwrap_or(name), depth)
        }
        None => (name, 0),
    }
}

/// Ist `name` der Posteingang? (`INBOX` ist laut RFC 3501 unabhängig von Groß-/Kleinschreibung.)
pub fn is_inbox(name: &str) -> bool {
    name.eq_ignore_ascii_case("INBOX")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3501_example_and_umlauts() {
        // RFC 3501, 5.1.3
        assert_eq!(
            decode_mutf7("~peter/mail/&U,BTFw-/&ZeVnLIqe-"),
            "~peter/mail/台北/日本語"
        );
        assert_eq!(decode_mutf7("Entw&APw-rfe"), "Entwürfe");
        assert_eq!(decode_mutf7("A &- B"), "A & B");
        assert_eq!(encode_mutf7("Entwürfe"), "Entw&APw-rfe");
        assert_eq!(
            encode_mutf7("~peter/mail/台北/日本語"),
            "~peter/mail/&U,BTFw-/&ZeVnLIqe-"
        );
        assert_eq!(encode_mutf7("A & B"), "A &- B");
        for s in ["Gelöschte Elemente", "Ärger", "📬 Post", "plain"] {
            assert_eq!(decode_mutf7(&encode_mutf7(s)), s);
        }
    }

    #[test]
    fn broken_names_stay_readable() {
        assert_eq!(decode_mutf7("Kaputt&ohne-Ende"), "Kaputt&ohne-Ende");
        assert_eq!(decode_mutf7("offen&ABC"), "offen&ABC");
    }

    #[test]
    fn hierarchy() {
        assert_eq!(
            leaf_and_depth("INBOX/Projekte/Franko", Some('/')),
            ("Franko", 2)
        );
        assert_eq!(leaf_and_depth("INBOX.Archiv", Some('.')), ("Archiv", 1));
        assert_eq!(leaf_and_depth("Flach", None), ("Flach", 0));
        assert!(is_inbox("Inbox"));
    }
}
