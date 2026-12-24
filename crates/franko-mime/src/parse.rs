//! Eine Mail für die Anzeige zerlegen: Kopf, Text, Anhänge, eingebettete Mails.

use franko_core::i18n::trf;
use mail_parser::{MessageParser, MessagePart, MessageRef, PartKind};

use crate::header::{Mailbox, decode_bytes};
use crate::text::{Line, quoted_lines, unflow};

/// Wie tief eingebettete Mails (`message/rfc822`) aufgelöst werden.
const MAX_DEPTH: u8 = 8;

/// Eine geparste Mail.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedMail {
    pub subject: Option<String>,
    pub from: Vec<Mailbox>,
    pub to: Vec<Mailbox>,
    pub cc: Vec<Mailbox>,
    pub reply_to: Vec<Mailbox>,
    /// `Date:` als Unix-Sekunden.
    pub date: Option<i64>,
    pub message_id: Option<String>,
    pub in_reply_to: Vec<String>,
    pub references: Vec<String>,
    /// Alle Kopfzeilen in Reihenfolge, Werte dekodiert („Details“).
    pub headers: Vec<(String, String)>,
    /// Textfassung zum Anzeigen (bei reinen HTML-Mails aus dem HTML gewonnen).
    pub text: Vec<Line>,
    /// HTML-Fassung, falls vorhanden (Darstellung ab M05).
    pub html: Option<String>,
    pub attachments: Vec<Attachment>,
    /// Eingebettete Mails; jede ist zugleich ein Anhang.
    pub embedded: Vec<Embedded>,
}

/// Ein Anhang mit dekodiertem Inhalt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub name: String,
    /// z. B. `application/pdf`, klein geschrieben.
    pub mime: String,
    pub data: Vec<u8>,
    pub content_id: Option<String>,
    pub inline: bool,
}

/// Eine eingebettete Mail (`message/rfc822`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Embedded {
    /// Index in [`ParsedMail::attachments`]; dort liegt die Rohmail.
    pub attachment: usize,
    pub mail: Box<ParsedMail>,
}

/// Zerlegt eine Rohmail. Scheitert nie: Kaputtes wird so gut wie möglich gelesen.
pub fn parse(raw: &[u8]) -> ParsedMail {
    parse_depth(raw, 0)
}

fn parse_depth(raw: &[u8], depth: u8) -> ParsedMail {
    match MessageParser::new().parse(raw) {
        Some(msg) => from_message(msg.root(), depth),
        // Ohne erkennbaren Kopf: alles als Text zeigen.
        None => ParsedMail {
            text: quoted_lines(&String::from_utf8_lossy(raw)),
            ..ParsedMail::default()
        },
    }
}

fn mailboxes(list: Option<mail_parser::AddressList<'_>>) -> Vec<Mailbox> {
    list.map(|l| {
        l.mailboxes()
            .map(|m| Mailbox::new(m.name(), m.address()))
            .collect()
    })
    .unwrap_or_default()
}

fn ids(list: Option<mail_parser::TextList<'_>>) -> Vec<String> {
    list.map(|l| l.iter().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn from_message(msg: MessageRef<'_>, depth: u8) -> ParsedMail {
    let headers = msg
        .headers()
        .iter()
        .map(|h| (h.raw_name().to_owned(), decode_bytes(h.raw_value())))
        .collect();

    let mut text: Vec<Line> = Vec::new();
    for part in msg.text_body() {
        let piece = match part.kind() {
            PartKind::Text => text_lines(&part),
            PartKind::Html => part
                .text()
                .map(|html| quoted_lines(&mail_parser::html_to_text(&html))),
            _ => None,
        };
        if let Some(piece) = piece {
            if !text.is_empty() {
                text.push(Line::new(0, ""));
            }
            text.extend(piece);
        }
    }
    let html = msg
        .html_body()
        .find(|p| matches!(p.kind(), PartKind::Html))
        .and_then(|p| p.text().map(|t| t.into_owned()));

    let mut attachments = Vec::new();
    let mut embedded = Vec::new();
    for (i, part) in msg.attachments().enumerate() {
        let data = part.decoded().into_owned();
        let nested = match part.kind() {
            PartKind::Message(_) if depth < MAX_DEPTH => Some(parse_depth(&data, depth + 1)),
            _ => None,
        };
        let name = part
            .attachment_name()
            .map(str::to_owned)
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| default_name(&part, nested.as_ref(), i));
        if let Some(mail) = nested {
            embedded.push(Embedded {
                attachment: attachments.len(),
                mail: Box::new(mail),
            });
        }
        attachments.push(Attachment {
            name,
            mime: mime_of(&part),
            data,
            content_id: part.content_id().map(str::to_owned),
            inline: part.is_inline(),
        });
    }

    ParsedMail {
        subject: msg.subject().map(crate::header::single_line),
        from: mailboxes(msg.from()),
        to: mailboxes(msg.to()),
        cc: mailboxes(msg.cc()),
        reply_to: mailboxes(msg.reply_to()),
        date: msg.date().map(|d| d.to_timestamp()),
        message_id: msg.message_id().map(str::to_owned),
        in_reply_to: ids(msg.in_reply_to()),
        references: ids(msg.references()),
        headers,
        text,
        html,
        attachments,
        embedded,
    }
}

/// Text eines `text/*`-Teils, mit `format=flowed` falls angegeben.
fn text_lines(part: &MessagePart<'_>) -> Option<Vec<Line>> {
    let text = part.text()?;
    let ct = part.content_type();
    let attr = |name: &str| {
        ct.as_ref()
            .and_then(|c| c.attribute(name))
            .is_some_and(|v| v.eq_ignore_ascii_case(expected(name)))
    };
    fn expected(name: &str) -> &'static str {
        if name == "format" { "flowed" } else { "yes" }
    }
    Some(if attr("format") {
        unflow(&text, attr("delsp"))
    } else {
        quoted_lines(&text)
    })
}

fn mime_of(part: &MessagePart<'_>) -> String {
    match part.content_type() {
        Some(ct) => match ct.subtype() {
            Some(sub) => format!("{}/{}", ct.ctype(), sub).to_ascii_lowercase(),
            None => ct.ctype().to_ascii_lowercase(),
        },
        None => "application/octet-stream".to_owned(),
    }
}

/// Ist die Mail verschlüsselt (PGP/MIME, S/MIME oder Inline-PGP)? Solche Inhalte kommen nicht in
/// den Suchindex (M09): Ihr Klartext gehört nicht unverschlüsselt auf die Festplatte, und der
/// Geheimtext taugt nicht zum Suchen.
pub fn is_encrypted(raw: &[u8]) -> bool {
    let Some(msg) = MessageParser::new().parse(raw) else {
        return false;
    };
    let root = msg.root();
    if let Some(ct) = root.content_type() {
        let sub = ct.subtype().unwrap_or_default().to_ascii_lowercase();
        let kind = ct.ctype().to_ascii_lowercase();
        if kind == "multipart" && sub == "encrypted" {
            return true;
        }
        if kind == "application" && (sub == "pkcs7-mime" || sub == "x-pkcs7-mime") {
            // Nur signiert (`smime-type=signed-data`) ist lesbar; alles andere ist verschlüsselt.
            let signed = ct
                .attribute("smime-type")
                .is_some_and(|t| t.eq_ignore_ascii_case("signed-data"));
            return !signed;
        }
    }
    root.text_body().any(|part| {
        part.text()
            .is_some_and(|t| t.trim_start().starts_with("-----BEGIN PGP MESSAGE-----"))
    })
}

/// Name für Anhänge ohne Dateinamen: Betreff bei Mails, sonst „Anhang N“ mit Endung.
fn default_name(part: &MessagePart<'_>, nested: Option<&ParsedMail>, index: usize) -> String {
    if let Some(mail) = nested {
        let subject = mail
            .subject
            .as_deref()
            .map(sanitize_file_name)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| trf("Nachricht {n}", &[("n", &(index + 1))]));
        return format!("{subject}.eml");
    }
    let ext = match mime_of(part).as_str() {
        "text/plain" => ".txt",
        "text/html" => ".html",
        "text/calendar" => ".ics",
        "application/pdf" => ".pdf",
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        _ => "",
    };
    format!("{}{ext}", trf("Anhang {n}", &[("n", &(index + 1))]))
}

/// Macht einen Text zum gültigen Dateinamen auf allen Plattformen.
pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let mut out: String = trimmed.chars().take(120).collect();
    // Reservierte Namen unter Windows.
    let stem = out
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "LPT1" | "LPT2" | "LPT3"
    ) {
        out.insert(0, '_');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_mails_are_recognized() {
        let head = "From: a@example.org\r\nSubject: Geheim\r\nMIME-Version: 1.0\r\n";
        let pgp_mime = format!(
            "{head}Content-Type: multipart/encrypted; protocol=\"application/pgp-encrypted\"; \
             boundary=b\r\n\r\n--b\r\nContent-Type: application/pgp-encrypted\r\n\r\n\
             Version: 1\r\n--b\r\nContent-Type: application/octet-stream\r\n\r\n\
             -----BEGIN PGP MESSAGE-----\r\nxx\r\n-----END PGP MESSAGE-----\r\n--b--\r\n"
        );
        assert!(is_encrypted(pgp_mime.as_bytes()));
        let smime = format!(
            "{head}Content-Type: application/pkcs7-mime; smime-type=enveloped-data; \
             name=smime.p7m\r\nContent-Transfer-Encoding: base64\r\n\r\nMIAGCSqG\r\n"
        );
        assert!(is_encrypted(smime.as_bytes()));
        let signed_only = smime.replace("enveloped-data", "signed-data");
        assert!(!is_encrypted(signed_only.as_bytes()));
        let inline = format!(
            "{head}Content-Type: text/plain\r\n\r\n-----BEGIN PGP MESSAGE-----\r\nxx\r\n\
             -----END PGP MESSAGE-----\r\n"
        );
        assert!(is_encrypted(inline.as_bytes()));
        let plain = format!("{head}Content-Type: text/plain\r\n\r\nHallo Größe\r\n");
        assert!(!is_encrypted(plain.as_bytes()));
    }

    #[test]
    fn simple_mail() {
        let raw = b"From: Anna <anna@example.org>\r\nTo: bob@example.org\r\nSubject: Hallo\r\n\
            Date: Sat, 20 Nov 2021 14:22:01 -0800\r\nMessage-ID: <1@example.org>\r\n\r\n\
            Hallo Bob,\r\n> Zitat\r\n";
        let m = parse(raw);
        assert_eq!(m.subject.as_deref(), Some("Hallo"));
        assert_eq!(m.from[0].full(), "Anna <anna@example.org>");
        assert_eq!(m.to[0].short(), "bob@example.org");
        assert_eq!(m.date, Some(1_637_446_921));
        assert_eq!(m.message_id.as_deref(), Some("1@example.org"));
        assert_eq!(
            m.text,
            vec![Line::new(0, "Hallo Bob,"), Line::new(1, "Zitat")]
        );
        assert_eq!(m.headers.len(), 5);
        assert!(m.attachments.is_empty());
    }

    #[test]
    fn subject_with_encoded_line_break_is_one_line() {
        let m = parse(b"Subject: =?UTF-8?Q?=0D=0ADein_Abo?=\r\n\r\nHallo\r\n");
        assert_eq!(m.subject.as_deref(), Some("Dein Abo"));
    }

    #[test]
    fn garbage_does_not_panic() {
        for raw in [
            &b""[..],
            b"\r\n\r\n",
            b"kein Kopf",
            b"From:\r\n\r\n",
            &[0xff; 64],
        ] {
            let _ = parse(raw);
        }
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(sanitize_file_name("a/b:c?.pdf"), "a_b_c_.pdf");
        assert_eq!(sanitize_file_name(" ..geheim.. "), "geheim");
        assert_eq!(sanitize_file_name("CON.txt"), "_CON.txt");
    }
}
