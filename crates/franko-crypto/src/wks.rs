//! Mails für den Web Key Service (draft-koch-openpgp-webkey-service) und die Autocrypt Setup
//! Message (Autocrypt Level 1, 4.4) – bauen und erkennen, ohne Netz (ADR 0023 §5, §6).
//!
//! - **WKS:** Die Einreichung geht verschlüsselt an die Submission-Adresse des Anbieters und
//!   enthält den öffentlichen Schlüssel (`application/pgp-keys`). Der Anbieter antwortet mit einer
//!   Bestätigungsanfrage (`application/vnd.gnupg.wks`, `type: confirmation-request`), die an den
//!   eingereichten Schlüssel verschlüsselt ist; die Antwort (`confirmation-response` mit der
//!   Nonce) geht wieder verschlüsselt an den Anbieter.
//! - **Setup Message:** Der geheime Schlüssel, symmetrisch verschlüsselt mit einem Setup-Code aus
//!   36 Ziffern, als Anhang `autocrypt-setup-message.html` einer Mail an sich selbst.

use pgp::composed::{
    ArmorOptions, Deserializable, Message, MessageBuilder, SignedPublicKey, SignedSecretKey,
};
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::types::{Password, StringToKey};
use zeroize::Zeroizing;

use crate::error::{CryptoError, Result};
use crate::store::{Unlocked, UnlockedKey};
use crate::{mime, openpgp};

/// Größte Mail, die als WKS-Anfrage oder Setup Message durchsucht wird.
const MAX_SCAN: usize = 512 * 1024;

/// Bestätigungsanfrage eines Web Key Service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WksRequest {
    /// Submission-Adresse des Anbieters (an sie geht die Antwort).
    pub sender: String,
    /// Die Adresse, deren Schlüssel veröffentlicht werden soll.
    pub address: String,
    pub fingerprint: String,
    pub nonce: String,
}

/// Datum für den Mailkopf (RFC 5322, UTC).
fn date_header(now: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = now.div_euclid(86_400);
    let secs = now.rem_euclid(86_400);
    // Zivildatum aus Tagen seit 1970 (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{}, {day} {} {year} {:02}:{:02}:{:02} +0000",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(month - 1) as usize],
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

fn message_id(from: &str) -> String {
    use rand::RngCore as _;
    let mut raw = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut raw);
    let id: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let domain = from.rsplit_once('@').map_or("franko.invalid", |(_, d)| d);
    format!("<{id}@{domain}>")
}

/// Kopf einer Mail von Franko selbst (ohne `Content-Type`).
fn head(from: &str, to: &str, subject: &str, now: i64, extra: &[(&str, &str)]) -> String {
    let mut out = format!(
        "From: <{from}>\r\nTo: <{to}>\r\nSubject: {subject}\r\nDate: {}\r\nMessage-ID: {}\r\n",
        date_header(now),
        message_id(from)
    );
    for (name, value) in extra {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("MIME-Version: 1.0\r\n");
    out
}

fn server_key(data: &[u8]) -> Result<SignedPublicKey> {
    openpgp::parse_keys(data)?
        .into_iter()
        .map(|k| match k {
            pgp::composed::PublicOrSecret::Public(p) => p,
            pgp::composed::PublicOrSecret::Secret(s) => s.to_public_key(),
        })
        .next()
        .ok_or_else(|| CryptoError::InvalidKey("no key".into()))
}

/// Verschlüsselt `inner` (eine MIME-Entität) an den Schlüssel des Anbieters und setzt den Kopf
/// davor.
fn encrypted_mail(head: String, inner: &[u8], server: &[u8], now: i64) -> Result<Vec<u8>> {
    let key = server_key(server)?;
    let armored = openpgp::encrypt(inner, &[&key], None, now)?;
    let mut out = head.into_bytes();
    out.extend_from_slice(&crate::protect::pgp_encrypted(&armored));
    Ok(out)
}

/// Einreichung beim Web Key Service: `key` (ASCII-Armor, nur mit der User-ID für `from`) an
/// `submission`, verschlüsselt an dessen Schlüssel `server` (aus dem WKD des Anbieters).
pub fn wks_submission(
    from: &str,
    submission: &str,
    key: &str,
    server: &[u8],
    now: i64,
) -> Result<Vec<u8>> {
    let head = head(
        from,
        submission,
        "Key publishing request",
        now,
        &[("Wks-Draft-Version", "3")],
    );
    let mut inner = b"Content-Type: application/pgp-keys\r\n\r\n".to_vec();
    inner.extend_from_slice(&mime::normalize_crlf(key.as_bytes()));
    encrypted_mail(head, &inner, server, now)
}

/// Antwort auf eine Bestätigungsanfrage, verschlüsselt an den Schlüssel `server` des Anbieters.
pub fn wks_response(from: &str, request: &WksRequest, server: &[u8], now: i64) -> Result<Vec<u8>> {
    let head = head(
        from,
        &request.sender,
        "Key publication confirmation",
        now,
        &[("Wks-Draft-Version", "3"), ("Wks-Phase", "confirm")],
    );
    let inner = format!(
        "Content-Type: application/vnd.gnupg.wks\r\n\r\n\
         type: confirmation-response\r\nsender: {}\r\naddress: {}\r\nnonce: {}\r\n",
        request.sender, request.address, request.nonce
    );
    encrypted_mail(head, inner.as_bytes(), server, now)
}

/// Sucht in einer (entschlüsselten) Mail eine Bestätigungsanfrage eines Web Key Service. GnuPG
/// verschlüsselt den Teil `application/vnd.gnupg.wks` noch einmal an den eingereichten
/// Schlüssel; dafür braucht es die entsperrten eigenen Schlüssel `keys`.
pub fn wks_request(raw: &[u8], keys: &[&UnlockedKey]) -> Option<WksRequest> {
    if raw.len() > MAX_SCAN {
        return None;
    }
    let data = mime::normalize_crlf(raw);
    let body = find_part(&data, 0, &|e| e.ctype.mime == "application/vnd.gnupg.wks")?;
    let plain: Zeroizing<Vec<u8>> = if mime::find(&body, b"-----BEGIN PGP MESSAGE-----").is_some() {
        let secrets: Vec<openpgp::Secret<'_>> = keys
            .iter()
            .filter_map(|k| match &k.inner {
                Unlocked::OpenPgp(s) => Some(openpgp::Secret { key: s.as_ref() }),
                Unlocked::Smime { .. } => None,
            })
            .collect();
        if secrets.is_empty() {
            return None;
        }
        let none = |_: &openpgp::Issuer| None;
        openpgp::read_message(&body, &secrets, &none).ok()?.0
    } else {
        Zeroizing::new(body)
    };
    parse_wks_request(&plain)
}

fn parse_wks_request(plain: &[u8]) -> Option<WksRequest> {
    let text = String::from_utf8_lossy(plain);
    let mut fields = std::collections::HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            fields.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
        }
    }
    if fields.get("type").map(String::as_str) != Some("confirmation-request") {
        return None;
    }
    let get = |k: &str| fields.get(k).filter(|v| !v.is_empty()).cloned();
    let nonce = get("nonce")?;
    // Nonce und Adressen kommen in die Antwort: nur harmlose Zeichen.
    let plain = |v: &str| {
        v.chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '<' | '>' | '"' | '\\'))
    };
    let sender = get("sender")?;
    let address = get("address")?;
    (plain(&nonce) && plain(&sender) && plain(&address) && sender.contains('@')).then(|| {
        WksRequest {
            sender: sender.to_ascii_lowercase(),
            address: address.to_ascii_lowercase(),
            fingerprint: get("fingerprint").unwrap_or_default().to_ascii_uppercase(),
            nonce,
        }
    })
}

/// Der Inhalt des ersten passenden Teils (dekodiert).
fn find_part(
    data: &[u8],
    depth: usize,
    want: &dyn Fn(&mime::Entity<'_>) -> bool,
) -> Option<Vec<u8>> {
    if depth > 8 {
        return None;
    }
    let e = mime::entity(data);
    if e.ctype.is_multipart() {
        let b = e.ctype.param("boundary")?;
        let mp = mime::multipart(e.body, b)?;
        return mp
            .parts
            .into_iter()
            .find_map(|r| find_part(&e.body[r], depth + 1, want));
    }
    want(&e).then(|| mime::decode_transfer(e.body, &e.cte))
}

// ------------------------------------------------------------------------------------------------
// Autocrypt Setup Message

/// Neuer Setup-Code: 36 Ziffern in neun Vierergruppen (`1234-5678-…`).
pub fn setup_code() -> Zeroizing<String> {
    use rand::Rng as _;
    let mut rng = rand::thread_rng();
    let digits: Zeroizing<String> = Zeroizing::new(
        (0..36)
            .map(|_| char::from(b'0' + rng.gen_range(0..10u8)))
            .collect(),
    );
    format_code(&digits)
}

fn format_code(digits: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(44));
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        out.push(c);
    }
    out
}

/// Setup-Code, wie ihn jemand eintippt (Leerzeichen, ohne Striche …) → `1234-5678-…`; `None`,
/// wenn es keine 36 Ziffern sind.
pub fn normalize_setup_code(input: &str) -> Option<Zeroizing<String>> {
    let digits: Zeroizing<String> =
        Zeroizing::new(input.chars().filter(char::is_ascii_digit).collect());
    let others = input
        .chars()
        .any(|c| !c.is_ascii_digit() && !c.is_whitespace() && c != '-');
    (digits.len() == 36 && !others).then(|| format_code(&digits))
}

/// Verschlüsselt den (entsperrten) geheimen Schlüssel mit dem Setup-Code (AES-128, Autocrypt
/// 4.4.2). Ergebnis: ASCII-Armor mit `Passphrase-Format` und `Passphrase-Begin`.
pub(crate) fn seal_setup(
    key: &SignedSecretKey,
    code: &str,
    prefer_encrypt: bool,
) -> Result<String> {
    let mut rng = rand::thread_rng();
    let mut plain = Zeroizing::new(openpgp::armored_secret(key)?);
    if prefer_encrypt {
        // Kopfzeile im Klartext-Armor, wie Autocrypt 4.4.2 sie beschreibt.
        if let Some(pos) = plain.find('\n') {
            plain.insert_str(pos + 1, "Autocrypt-Prefer-Encrypt: mutual\n");
        }
    }
    let mut builder = MessageBuilder::from_bytes("", plain.as_bytes().to_vec())
        .seipd_v1(&mut rng, SymmetricKeyAlgorithm::AES128);
    builder
        .encrypt_with_password(StringToKey::new_default(&mut rng), &Password::from(code))
        .map_err(CryptoError::protect)?;
    let mut headers = pgp::armor::Headers::new();
    headers.insert("Passphrase-Format".into(), vec!["numeric9x4".into()]);
    headers.insert(
        "Passphrase-Begin".into(),
        vec![code.chars().take(2).collect()],
    );
    builder
        .to_armored_string(
            &mut rng,
            ArmorOptions {
                headers: Some(&headers),
                include_checksum: true,
            },
        )
        .map_err(CryptoError::protect)
}

/// Öffnet eine Setup Message: der geheime Schlüssel (ungeschützt, nur im Speicher).
/// Falscher Code → [`CryptoError::WrongPassphrase`].
pub(crate) fn open_setup(payload: &str, code: &str) -> Result<SignedSecretKey> {
    let (msg, _) = Message::from_armor(std::io::Cursor::new(payload.as_bytes().to_vec()))
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    let mut msg = msg
        .decrypt_with_password(&Password::from(code))
        .map_err(|_| CryptoError::WrongPassphrase)?;
    if msg.is_compressed() {
        msg = msg
            .decompress()
            .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    }
    let data = Zeroizing::new(
        msg.as_data_vec()
            .map_err(|_| CryptoError::WrongPassphrase)?,
    );
    let (key, _) = SignedSecretKey::from_armor_single(std::io::Cursor::new(data.to_vec()))
        .map_err(|e| CryptoError::InvalidKey(e.to_string()))?;
    Ok(key)
}

/// Die Mail mit der Setup Message, an sich selbst. `text`: Erklärung im Klartextteil (in der
/// Sprache der Oberfläche).
pub fn setup_mail(from: &str, payload: &str, text: &str, now: i64) -> Vec<u8> {
    let b = format!("franko-setup-{}", &message_id(from)[1..13]);
    let mut out = head(
        from,
        from,
        "Autocrypt Setup Message",
        now,
        &[("Autocrypt-Setup-Message", "v1")],
    );
    out.push_str(&format!(
        "Content-Type: multipart/mixed; boundary=\"{b}\"\r\n\r\n\
         --{b}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n\
         {}\r\n\r\n\
         --{b}\r\nContent-Type: application/autocrypt-setup\r\n\
         Content-Disposition: attachment; filename=\"autocrypt-setup-message.html\"\r\n\r\n\
         <html><body><p>This is the Autocrypt Setup File used to transfer settings and keys \
         between clients. You can decrypt it using the Setup Code presented on your old device, \
         and then import the contained key into your keyring.</p>\r\n<pre>\r\n{}</pre></body></html>\r\n\
         --{b}--\r\n",
        text.replace('\n', "\r\n"),
        payload.replace("\r\n", "\n").replace('\n', "\r\n"),
    ));
    out.into_bytes()
}

/// Erkennt eine Autocrypt Setup Message: der verschlüsselte Inhalt (ASCII-Armor) und die ersten
/// zwei Ziffern des Codes, falls angegeben.
pub fn setup_payload(raw: &[u8]) -> Option<(String, Option<String>)> {
    if raw.len() > MAX_SCAN {
        return None;
    }
    let data = mime::normalize_crlf(raw);
    let (head, _) = mime::split_head(&data);
    let fields = mime::fields(head);
    if !mime::field(&fields, "autocrypt-setup-message")
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("v1"))
    {
        return None;
    }
    let body = find_part(&data, 0, &|e| e.ctype.mime == "application/autocrypt-setup")?;
    let text = String::from_utf8_lossy(&body);
    let start = text.find("-----BEGIN PGP MESSAGE-----")?;
    let end_marker = "-----END PGP MESSAGE-----";
    let end = text[start..].find(end_marker)? + start + end_marker.len();
    let armored = text[start..end].replace("\r\n", "\n") + "\n";
    let begin = armored
        .lines()
        .find_map(|l| l.strip_prefix("Passphrase-Begin:"))
        .map(|v| v.trim().to_owned())
        .filter(|v| v.len() <= 4 && v.chars().all(|c| c.is_ascii_digit()));
    Some((armored, begin))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn dates_and_codes() {
        assert_eq!(date_header(0), "Thu, 1 Jan 1970 00:00:00 +0000");
        assert_eq!(
            date_header(1_766_400_000),
            "Mon, 22 Dec 2025 10:40:00 +0000"
        );
        let code = setup_code();
        assert_eq!(code.len(), 44);
        assert_eq!(code.matches('-').count(), 8);
        let typed = code.replace('-', " ");
        assert_eq!(*normalize_setup_code(&typed).unwrap(), *code);
        assert!(normalize_setup_code("1234").is_none());
        assert!(normalize_setup_code(&format!("{}x", *code)).is_none());
    }

    #[test]
    fn confirmation_requests_are_recognized() {
        let mail = "From: key-submission@example.org\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n\
            --b\r\nContent-Type: text/plain\r\n\r\nPlease confirm.\r\n\
            --b\r\nContent-Type: application/vnd.gnupg.wks\r\nContent-Transfer-Encoding: 8bit\r\n\r\n\
            type: confirmation-request\r\nsender: key-submission@example.org\r\naddress: Ed@Example.org\r\n\
            fingerprint: abcd\r\nnonce: 5ifyqmyx3i8wu9cuwnszkk76wpp4tkbr\r\n\r\n--b--\r\n";
        let r = wks_request(mail.as_bytes(), &[]).unwrap();
        assert_eq!(r.sender, "key-submission@example.org");
        assert_eq!(r.address, "ed@example.org");
        assert_eq!(r.fingerprint, "ABCD");
        assert_eq!(r.nonce, "5ifyqmyx3i8wu9cuwnszkk76wpp4tkbr");
        // Andere Typen und eingeschmuggelte Zeichen zählen nicht.
        let other = mail.replace("confirmation-request", "confirmation-response");
        assert!(wks_request(other.as_bytes(), &[]).is_none());
        assert!(wks_request(mail.replace("5ifyq", "5if<yq").as_bytes(), &[]).is_none());
    }
}
