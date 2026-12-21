//! M10 gegen Mailpit: Eine mit `franko-mime` gebaute Mail kommt über `franko-smtp` an – Kopfzeilen,
//! MIME-Aufbau, Markdown als Text und HTML, Anhänge mit Umlauten (RFC 2231), Bcc nur im Umschlag.
//! Geprüft über die Mailpit-API.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-smtp --features it --test mailpit_send -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use franko_core::account::{AuthMethod, Security};
use franko_core::secret::Secret;
use franko_mime::compose::{self, BodyKind, OutAttachment, Outgoing, Purpose};
use franko_mime::{Mailbox, parse};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_smtp::{SmtpConfig, submit};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const API: u16 = 18025;

fn cfg() -> SmtpConfig {
    SmtpConfig {
        host: "localhost".into(),
        port: 11587,
        security: Security::StartTls,
        auth: AuthMethod::Automatic,
        username: "it-send".into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

/// Schlichtes HTTP/1.0-GET auf die Mailpit-API (ohne weitere Abhängigkeit).
async fn get(path: &str) -> Vec<u8> {
    let mut tcp = tokio::net::TcpStream::connect(("localhost", API))
        .await
        .unwrap();
    tcp.write_all(format!("GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut out = Vec::new();
    tcp.read_to_end(&mut out).await.unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&out[..split]).to_string();
    assert!(
        head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200"),
        "{head}"
    );
    out[split + 4..].to_vec()
}

async fn json(path: &str) -> Value {
    serde_json::from_slice(&get(path).await).unwrap()
}

/// Mailpit-ID der Mail mit dieser Message-ID (wartet kurz, bis sie da ist).
async fn find(message_id: &str) -> String {
    for _ in 0..50 {
        let list = json("/api/v1/messages?limit=200").await;
        if let Some(m) = list["messages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["MessageID"] == message_id)
        {
            return m["ID"].as_str().unwrap().to_owned();
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("Mail {message_id} nicht in Mailpit");
}

fn unique() -> String {
    use rand::RngCore as _;
    format!("it{:016x}", rand::thread_rng().next_u64())
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn mailpit_receives_reply_with_markdown_and_umlaut_attachment() {
    let id = unique();
    let mail = Outgoing {
        from: Mailbox::new(Some("Tim Müller"), Some("tim@example.org")),
        reply_to: None,
        to: vec![Mailbox::new(Some("Anna Groß"), Some("anna@example.org"))],
        cc: vec![Mailbox::new(None, Some("bernd@example.org"))],
        bcc: vec![Mailbox::new(None, Some("geheim@example.org"))],
        subject: "Re: Angebot für Köln".into(),
        text: "Hallo **Anna**,\n\n- eins\n- zwei\n\nim Anhang die Übersicht.\n\n> Frage von dir"
            .into(),
        kind: BodyKind::Markdown,
        html: String::new(),
        related: Vec::new(),
        attachments: vec![OutAttachment {
            name: "Übersicht März.pdf".into(),
            mime: "application/pdf".into(),
            data: b"%PDF-1.4\n\xff\xfe\x00 binary".to_vec(),
        }],
        message_id: compose::message_id("tim@example.org", &id),
        date: 1_765_000_000,
        in_reply_to: Some("p3@example.org".into()),
        references: vec!["p1@example.org".into(), "p3@example.org".into()],
    };
    let raw = compose::build(&mail, Purpose::Send).unwrap();
    let (from, rcpts) = compose::envelope(&mail).unwrap();
    submit(&cfg(), &Secret::new("egal"), &from, &rcpts, &raw)
        .await
        .unwrap();

    let mid = format!("{id}@example.org");
    let pid = find(&mid).await;
    let m = json(&format!("/api/v1/message/{pid}")).await;
    assert_eq!(m["Subject"], "Re: Angebot für Köln");
    assert_eq!(m["From"]["Address"], "tim@example.org");
    assert_eq!(m["From"]["Name"], "Tim Müller");
    assert_eq!(m["To"][0]["Address"], "anna@example.org");
    assert_eq!(m["To"][0]["Name"], "Anna Groß");
    assert_eq!(m["Cc"][0]["Address"], "bernd@example.org");
    // Bcc erreicht den Empfänger über den Umschlag.
    assert_eq!(m["Bcc"][0]["Address"], "geheim@example.org", "{m}");
    assert_eq!(m["Attachments"][0]["FileName"], "Übersicht März.pdf");
    assert_eq!(m["Attachments"][0]["ContentType"], "application/pdf");
    assert!(
        m["HTML"]
            .as_str()
            .unwrap()
            .contains("<strong>Anna</strong>")
    );
    assert!(m["Text"].as_str().unwrap().contains("Hallo **Anna**,"));

    let headers = json(&format!("/api/v1/message/{pid}/headers")).await;
    assert_eq!(headers["Message-Id"][0], format!("<{mid}>"), "{headers}");
    assert_eq!(headers["In-Reply-To"][0], "<p3@example.org>");
    assert_eq!(
        headers["References"][0],
        "<p1@example.org> <p3@example.org>"
    );
    assert!(headers["Date"][0].as_str().unwrap().contains("2025"));
    // Mailpit trägt Empfänger, die nur im Umschlag stehen, selbst als `Bcc` ein; maßgeblich
    // ist, dass die verschickte Mail keine Bcc-Kopfzeile hat.
    let sent_head = String::from_utf8_lossy(&raw);
    let sent_head = sent_head
        .split("\r\n\r\n")
        .next()
        .unwrap()
        .to_ascii_lowercase();
    assert!(
        !sent_head.starts_with("bcc:") && !sent_head.contains("\r\nbcc:"),
        "{sent_head}"
    );
    assert!(!sent_head.contains("geheim@example.org"), "{sent_head}");

    // MIME-Aufbau: mixed(alternative(text, html), pdf); Inhalt unverändert.
    let source = get(&format!("/api/v1/message/{pid}/raw")).await;
    let text = String::from_utf8_lossy(&source);
    let top = text.split("\r\n\r\n").next().unwrap().to_ascii_lowercase();
    assert!(top.contains("content-type: multipart/mixed"), "{top}");
    assert!(text.contains("multipart/alternative"));
    assert!(text.contains("format=flowed"));
    let parsed = parse(&source);
    assert_eq!(parsed.attachments[0].data, mail.attachments[0].data);
    assert_eq!(parsed.in_reply_to, ["p3@example.org"]);
    assert_eq!(parsed.references, ["p1@example.org", "p3@example.org"]);
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn mailpit_receives_plain_flowed_text() {
    let id = unique();
    let long = "Ein langer Absatz, der beim Versand umbrochen wird, weil er deutlich länger ist \
                als die übliche Zeilenbreite von knapp achtzig Zeichen.";
    let mail = Outgoing {
        from: Mailbox::new(None, Some("tim@example.org")),
        to: vec![Mailbox::new(None, Some("anna@example.org"))],
        subject: "Nur Text".into(),
        text: format!("{long}\n\nGruß"),
        kind: BodyKind::Plain,
        message_id: compose::message_id("tim@example.org", &id),
        date: 1_765_000_000,
        ..Outgoing::default()
    };
    let raw = compose::build(&mail, Purpose::Send).unwrap();
    let (from, rcpts) = compose::envelope(&mail).unwrap();
    submit(&cfg(), &Secret::new("egal"), &from, &rcpts, &raw)
        .await
        .unwrap();
    let pid = find(&format!("{id}@example.org")).await;
    let source = get(&format!("/api/v1/message/{pid}/raw")).await;
    let parsed = parse(&source);
    assert_eq!(parsed.text[0].text, long, "fließt beim Empfänger zusammen");
    assert!(parsed.html.is_none());
}

/// M16: formatierte Mail mit zwei Bildern – `multipart/alternative` aus Text und
/// `multipart/related` (HTML, zwei Bilder mit Content-ID), Bilder auf die doppelte Breite
/// verkleinert.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn mailpit_receives_formatted_mail_with_two_images() {
    use franko_core::richtext::{Block, Document, Kind, Run, Style};
    let png = |w: u32, h: u32| {
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::new(w, h));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    };
    let (first, second) = (png(1000, 500), png(300, 300));
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    let doc = Document::new(vec![
        Block::text(
            Kind::Paragraph,
            vec![Run::new("Hallo ", Style::default()), Run::new("Anna", bold)],
        ),
        Block::image(1, (1000, 500), 200),
        Block::image(2, (300, 300), 100),
    ]);
    let files = |i: i64| match i {
        1 => Some(first.clone()),
        2 => Some(second.clone()),
        _ => None,
    };
    let id = unique();
    let body = compose::rich_body(&doc, &files, &id).unwrap();
    let mail = Outgoing {
        from: Mailbox::new(Some("Tim Müller"), Some("tim@example.org")),
        to: vec![Mailbox::new(None, Some("anna@example.org"))],
        subject: "Bilder".into(),
        text: body.text,
        kind: BodyKind::Html,
        html: body.html,
        related: body.related,
        message_id: compose::message_id("tim@example.org", &id),
        date: 1_765_000_000,
        ..Outgoing::default()
    };
    let raw = compose::build(&mail, Purpose::Send).unwrap();
    let (from, rcpts) = compose::envelope(&mail).unwrap();
    submit(&cfg(), &Secret::new("egal"), &from, &rcpts, &raw)
        .await
        .unwrap();

    let pid = find(&format!("{id}@example.org")).await;
    let m = json(&format!("/api/v1/message/{pid}")).await;
    assert!(m["HTML"].as_str().unwrap().contains("<b>Anna</b>"), "{m}");
    assert!(m["Text"].as_str().unwrap().contains("Hallo Anna"));
    let inline = m["Inline"].as_array().expect("eingebettete Teile");
    assert_eq!(inline.len(), 2, "{m}");
    for part in inline {
        let cid = part["ContentID"].as_str().unwrap();
        assert!(m["HTML"].as_str().unwrap().contains(&format!("cid:{cid}")));
    }
    let source = get(&format!("/api/v1/message/{pid}/raw")).await;
    let text = String::from_utf8_lossy(&source);
    let top = text.split("\r\n\r\n").next().unwrap().to_ascii_lowercase();
    assert!(top.contains("content-type: multipart/alternative"), "{top}");
    assert!(text.contains("multipart/related"));
    let parsed = parse(&source);
    let sizes: Vec<(u32, u32)> = parsed
        .attachments
        .iter()
        .filter(|a| a.inline)
        .map(|a| {
            let img = image::load_from_memory(&a.data).unwrap();
            (img.width(), img.height())
        })
        .collect();
    assert_eq!(sizes, [(400, 200), (200, 200)]);
}
