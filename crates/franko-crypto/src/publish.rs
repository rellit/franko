//! Eigene Schlüssel veröffentlichen (ADR 0023 §5): Ziele, Zustand je Ziel und Adresse,
//! WKD-Dateien und Bestätigungslinks in Mails. Ohne Netz – hochladen macht `franko-discovery`.

use serde::{Deserialize, Serialize};

use crate::mime;

/// Wohin ein eigener Schlüssel veröffentlicht wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublishTarget {
    /// keys.openpgp.org (VKS): jede Adresse wird per Mail bestätigt.
    KeysOpenpgpOrg,
    /// Web Key Directory des Anbieters über dessen Web Key Service (Mail an die
    /// Submission-Adresse, Bestätigung per Mail).
    Wks,
    /// keys.mailvelope.com: Bestätigung per Mail.
    Mailvelope,
    /// keyserver.ubuntu.com (HKP): ohne Bestätigung, lässt sich nie mehr löschen.
    Hkp,
}

impl PublishTarget {
    pub const ALL: [PublishTarget; 4] = [
        PublishTarget::KeysOpenpgpOrg,
        PublishTarget::Wks,
        PublishTarget::Mailvelope,
        PublishTarget::Hkp,
    ];

    /// Vorausgewählt im Dialog **Veröffentlichen …**.
    pub fn default_on(self) -> bool {
        matches!(self, PublishTarget::KeysOpenpgpOrg | PublishTarget::Wks)
    }

    /// Veröffentlicht je Adresse (sonst den ganzen Schlüssel auf einmal).
    pub fn per_address(self) -> bool {
        self != PublishTarget::Hkp
    }
}

/// Stand einer Veröffentlichung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublishState {
    /// Hochgeladen bzw. eingereicht, die Bestätigung per Mail steht aus.
    Pending,
    /// Veröffentlicht (bestätigt bzw. ohne Bestätigung angenommen).
    Published,
}

/// Eine Veröffentlichung eines eigenen Schlüssels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publication {
    pub fingerprint: String,
    pub target: PublishTarget,
    /// Adresse in Kleinbuchstaben; leer, wenn das Ziel den ganzen Schlüssel nimmt (HKP).
    #[serde(default)]
    pub email: String,
    pub state: PublishState,
    /// Web Key Service: die Submission-Adresse, an die eingereicht wurde. Nur deren
    /// Bestätigungsanfragen zählen.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub via: String,
    /// Zuletzt geändert (Unix-Sekunden).
    pub updated: i64,
}

/// Eine Datei für das Web Key Directory: Pfad relativ zum gewählten Ordner, Inhalt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WkdFile {
    pub path: String,
    pub data: Vec<u8>,
}

/// Pfade der WKD-Dateien für `email` (ohne Inhalt): je Domain ein Ordner für die erweiterte
/// Methode (`openpgpkey.<domain>/…`) und einer für die direkte (`<domain>/…`), jeweils das
/// Wurzelverzeichnis der Website.
pub(crate) fn wkd_paths(email: &str) -> Option<[(String, String); 2]> {
    let (local, domain) = email.trim().rsplit_once('@')?;
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    if local.is_empty() || domain.is_empty() || domain.contains(['/', '\\', ' ']) {
        return None;
    }
    let hash = crate::wkd_hash(local);
    Some([
        (
            format!("openpgpkey.{domain}/.well-known/openpgpkey/{domain}/hu/{hash}"),
            format!("openpgpkey.{domain}/.well-known/openpgpkey/{domain}/policy"),
        ),
        (
            format!("{domain}/.well-known/openpgpkey/hu/{hash}"),
            format!("{domain}/.well-known/openpgpkey/policy"),
        ),
    ])
}

/// Sucht in einer Mail einen Bestätigungslink, der mit einem der `prefixes` beginnt (zuerst im
/// Klartext, dann im HTML-Teil).
pub fn confirmation_link(raw: &[u8], prefixes: &[String]) -> Option<String> {
    if raw.len() > 512 * 1024 || prefixes.is_empty() {
        return None;
    }
    let data = mime::normalize_crlf(raw);
    let mut texts: Vec<(bool, Vec<u8>)> = Vec::new();
    collect_texts(&data, 0, &mut texts);
    texts.sort_by_key(|(html, _)| *html);
    for (html, body) in texts {
        let text = String::from_utf8_lossy(&body);
        for prefix in prefixes {
            if let Some(pos) = text.find(prefix.as_str()) {
                let rest = &text[pos..];
                let end = rest
                    .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
                    .unwrap_or(rest.len());
                let link = &rest[..end];
                let link = if html {
                    link.replace("&amp;", "&")
                } else {
                    link.to_owned()
                };
                let link = link.trim_end_matches(['.', ',', ')']).to_owned();
                if link.len() > prefix.len() && link.is_ascii() {
                    return Some(link);
                }
            }
        }
    }
    None
}

/// Gilt eine Bestätigungsmail mit `link` dem Schlüssel `fingerprint`? Ein Fremder kann für
/// seinen eigenen Schlüssel mit deiner Adresse eine Bestätigung anfordern; deren Link darf nicht
/// als Bestätigung deines Schlüssels erscheinen.
///
/// - keys.openpgp.org nennt den Fingerabdruck im Text („OpenPGP key: …“).
/// - keys.mailvelope.com setzt die lange Schlüssel-ID in den Link (`keyId=`, 16 Hex-Zeichen).
///
/// Andere Ziele bestätigen nicht per Link.
pub fn confirmation_names_key(
    raw: &[u8],
    target: PublishTarget,
    link: &str,
    fingerprint: &str,
) -> bool {
    let fpr: String = fingerprint
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    if fpr.len() < 32 || !fpr.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    match target {
        PublishTarget::KeysOpenpgpOrg => {
            if raw.len() > 512 * 1024 {
                return false;
            }
            let data = mime::normalize_crlf(raw);
            let mut texts = Vec::new();
            collect_texts(&data, 0, &mut texts);
            texts.iter().any(|(_, body)| {
                let text: String = String::from_utf8_lossy(body)
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect::<String>()
                    .to_ascii_uppercase();
                text.contains(&fpr)
            })
        }
        PublishTarget::Mailvelope => {
            // v4: die ID ist das Ende des Fingerabdrucks, v6: der Anfang.
            let id = if fpr.len() == 40 {
                &fpr[24..]
            } else {
                &fpr[..16]
            };
            let query = link.split_once('?').map_or("", |(_, q)| q);
            query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .any(|(k, v)| {
                    k.eq_ignore_ascii_case("keyId")
                        && (v.eq_ignore_ascii_case(id) || v.eq_ignore_ascii_case(&fpr))
                })
        }
        PublishTarget::Wks | PublishTarget::Hkp => false,
    }
}

fn collect_texts(data: &[u8], depth: usize, out: &mut Vec<(bool, Vec<u8>)>) {
    if depth > 8 || out.len() > 8 {
        return;
    }
    let e = mime::entity(data);
    if e.ctype.is_multipart() {
        if let Some(b) = e.ctype.param("boundary")
            && let Some(mp) = mime::multipart(e.body, b)
        {
            for r in mp.parts {
                collect_texts(&e.body[r], depth + 1, out);
            }
        }
        return;
    }
    match e.ctype.mime.as_str() {
        "text/plain" | "" => out.push((false, mime::decode_transfer(e.body, &e.cte))),
        "text/html" => out.push((true, mime::decode_transfer(e.body, &e.cte))),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn confirmations_must_name_the_own_key() {
        const FPR: &str = "0123456789ABCDEF0123456789ABCDEFB8E4105C";
        let hagrid = |fpr: &str| {
            format!(
                "From: keyserver@keys.openpgp.org\r\nContent-Type: text/plain; charset=utf-8\r\n\
                 Content-Transfer-Encoding: quoted-printable\r\n\r\n\
                 Hi,\r\n\r\nOpenPGP key: {fpr}\r\n\r\n\
                 To let others find this key, please follow the link below:\r\n\r\n\
                 \x20   https://keys.openpgp.org/verify/abc\r\n"
            )
            .into_bytes()
        };
        let link = "https://keys.openpgp.org/verify/abc";
        let kt = PublishTarget::KeysOpenpgpOrg;
        assert!(confirmation_names_key(&hagrid(FPR), kt, link, FPR));
        // Mit Leerzeichen oder klein geschrieben.
        let spaced = "0123 4567 89ab cdef 0123  4567 89AB CDEF B8E4 105C";
        assert!(confirmation_names_key(&hagrid(spaced), kt, link, FPR));
        assert!(confirmation_names_key(
            &hagrid(FPR),
            kt,
            link,
            &FPR.to_lowercase()
        ));
        // Ein anderer Schlüssel mit derselben Adresse: nicht deine Bestätigung.
        let other = "FFFF456789ABCDEF0123456789ABCDEFB8E4105C";
        assert!(!confirmation_names_key(&hagrid(other), kt, link, FPR));
        assert!(!confirmation_names_key(
            b"Content-Type: text/plain\r\n\r\nHi",
            kt,
            link,
            FPR
        ));

        let mv = PublishTarget::Mailvelope;
        let mail = b"Content-Type: text/plain\r\n\r\nHallo";
        let ok = "https://keys.mailvelope.com/api/v1/key?op=verify&keyId=0123456789abcdefb8e4105c&nonce=1";
        assert!(
            !confirmation_names_key(mail, mv, ok, FPR),
            "nur die lange ID"
        );
        let ok = "https://keys.mailvelope.com/api/v1/key?op=verify&keyId=89abcdefb8e4105c&nonce=1";
        assert!(confirmation_names_key(mail, mv, ok, FPR));
        let bad = "https://keys.mailvelope.com/api/v1/key?op=verify&keyId=89abcdefb8e4105d&nonce=1";
        assert!(!confirmation_names_key(mail, mv, bad, FPR));
        let none = "https://keys.mailvelope.com/api/v1/key?op=verify&nonce=1";
        assert!(!confirmation_names_key(mail, mv, none, FPR));
        assert!(!confirmation_names_key(
            &hagrid(FPR),
            PublishTarget::Hkp,
            link,
            FPR
        ));
    }

    #[test]
    fn links_are_found_in_text_and_html() {
        let prefixes = vec!["https://keys.openpgp.org/verify/".to_owned()];
        let mail = b"From: keyserver@keys.openpgp.org\r\nContent-Type: multipart/alternative; boundary=x\r\n\r\n\
            --x\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n\
            Hi,\r\nconfirm: https://keys.openpgp.org/verify/abc=\r\ndef123.\r\n\
            --x\r\nContent-Type: text/html\r\n\r\n<a href=\"https://keys.openpgp.org/verify/zzz\">x</a>\r\n--x--\r\n";
        assert_eq!(
            confirmation_link(mail, &prefixes).as_deref(),
            Some("https://keys.openpgp.org/verify/abcdef123")
        );
        let html = b"Content-Type: text/html\r\n\r\n<a href=\"https://keys.mailvelope.com/api/v1/key?op=verify&amp;keyId=1&amp;nonce=2\">";
        assert_eq!(
            confirmation_link(
                html,
                &["https://keys.mailvelope.com/api/v1/key?op=verify".into()]
            )
            .as_deref(),
            Some("https://keys.mailvelope.com/api/v1/key?op=verify&keyId=1&nonce=2")
        );
        // Fremde Links zählen nicht, ein Präfix allein auch nicht.
        assert!(confirmation_link(b"\r\nhttps://evil.example/verify/x", &prefixes).is_none());
        assert!(confirmation_link(b"\r\nhttps://keys.openpgp.org/verify/ ", &prefixes).is_none());
    }

    #[test]
    fn wkd_paths_follow_both_methods() {
        let [adv, direct] = wkd_paths("Joe.Doe@Example.ORG").unwrap();
        assert_eq!(
            adv.0,
            "openpgpkey.example.org/.well-known/openpgpkey/example.org/hu/iy9q119eutrkn8s1mk4r39qejnbu3n5q"
        );
        assert_eq!(
            adv.1,
            "openpgpkey.example.org/.well-known/openpgpkey/example.org/policy"
        );
        assert_eq!(
            direct.0,
            "example.org/.well-known/openpgpkey/hu/iy9q119eutrkn8s1mk4r39qejnbu3n5q"
        );
        assert!(wkd_paths("x@a/b").is_none());
    }
}
