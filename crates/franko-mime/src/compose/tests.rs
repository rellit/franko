#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::parse;
use crate::text::unflow;

fn mb(name: Option<&str>, email: &str) -> Mailbox {
    Mailbox::new(name, Some(email))
}

fn sample() -> Outgoing {
    Outgoing {
        from: mb(Some("Tim Müller"), "tim@example.org"),
        reply_to: None,
        to: vec![mb(Some("Anna Groß"), "anna@example.org")],
        cc: vec![mb(None, "bernd@example.org")],
        bcc: vec![mb(None, "geheim@example.org")],
        subject: "Grüße aus Köln".into(),
        text: "Hallo Anna,\n\nhier der Text.\n\nViele Grüße\nTim".into(),
        kind: BodyKind::Plain,
        html: String::new(),
        related: Vec::new(),
        attachments: Vec::new(),
        message_id: message_id("tim@example.org", "abc123"),
        date: 1_765_000_000,
        in_reply_to: None,
        references: Vec::new(),
    }
}

fn header<'a>(raw: &'a str, name: &str) -> Option<&'a str> {
    let head = raw.split("\r\n\r\n").next().unwrap();
    head.split("\r\n")
        .find(|l| {
            l.split_once(':')
                .is_some_and(|(n, _)| n.eq_ignore_ascii_case(name))
        })
        .map(|l| l.split_once(':').unwrap().1.trim())
}

#[test]
fn plain_mail_is_flowed_text_with_all_headers() {
    let mail = sample();
    let raw = build(&mail, Purpose::Send).unwrap();
    assert!(raw.is_ascii(), "nur 7-Bit-Zeichen");
    let text = String::from_utf8(raw.clone()).unwrap();
    assert!(text.contains("\r\n"), "CRLF");
    assert_eq!(header(&text, "Message-ID"), Some("<abc123@example.org>"));
    assert!(header(&text, "Date").unwrap().contains("2025"));
    assert!(header(&text, "Bcc").is_none(), "Bcc nicht im Versand");
    let ct = header(&text, "Content-Type").unwrap().to_ascii_lowercase();
    assert!(ct.starts_with("text/plain"), "{ct}");
    assert!(ct.contains("format=flowed"), "{ct}");

    let p = parse(&raw);
    assert_eq!(p.subject.as_deref(), Some("Grüße aus Köln"));
    assert_eq!(p.from, vec![mb(Some("Tim Müller"), "tim@example.org")]);
    assert_eq!(p.to, vec![mb(Some("Anna Groß"), "anna@example.org")]);
    assert_eq!(p.cc, vec![mb(None, "bernd@example.org")]);
    assert_eq!(p.message_id.as_deref(), Some("abc123@example.org"));
    assert_eq!(p.date, Some(1_765_000_000));
    assert!(p.html.is_none());
    let lines: Vec<&str> = p.text.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        lines.join("\n").trim_end(),
        "Hallo Anna,\n\nhier der Text.\n\nViele Grüße\nTim"
    );

    let copy = String::from_utf8(build(&mail, Purpose::Copy).unwrap()).unwrap();
    assert_eq!(header(&copy, "Bcc"), Some("geheim@example.org"));

    let (from, rcpts) = envelope(&mail).unwrap();
    assert_eq!(from, "tim@example.org");
    assert_eq!(
        rcpts,
        [
            "anna@example.org",
            "bernd@example.org",
            "geheim@example.org"
        ]
    );
}

#[test]
fn markdown_goes_out_as_text_and_html_without_external_material() {
    let mut mail = sample();
    mail.kind = BodyKind::Markdown;
    mail.text = "Hallo **Anna**,\n\n- eins\n- zwei\n\n![Logo](https://tracker.example/x.png)\n\
                 <img src=\"https://tracker.example/y.png\"><script>alert(1)</script>\n\
                 <link rel=\"stylesheet\" href=\"https://cdn.example/s.css\">\n\n\
                 [klick](javascript:alert(2)) und [Seite](https://example.org/seite)\n\
                 Siehe https://example.org/info\nZweite Zeile"
        .into();
    let raw = build(&mail, Purpose::Send).unwrap();
    let text = String::from_utf8(raw.clone()).unwrap();
    assert!(
        header(&text, "Content-Type")
            .unwrap()
            .starts_with("multipart/alternative")
    );
    let p = parse(&raw);
    let html = p.html.clone().unwrap().replace("\r\n", "\n");
    assert!(html.contains("<strong>Anna</strong>"), "{html}");
    assert!(html.contains("<li>eins</li>"), "{html}");
    assert!(html.contains("<a href=\"https://example.org/seite\">Seite</a>"));
    assert!(html.contains("<a href=\"https://example.org/info\">https://example.org/info</a>"));
    // Bild als Link, nichts wird geladen.
    assert!(html.contains("<a href=\"https://tracker.example/x.png\">Logo</a>"));
    assert_only_harmless_tags(&html);
    // HTML aus dem Text bleibt als Text sichtbar.
    assert!(html.contains("&lt;script&gt;"), "{html}");
    // Ein einfacher Umbruch bleibt ein Umbruch.
    assert!(html.contains("<br />\nZweite Zeile"), "{html}");
    // Der Textteil ist der Markdown-Text.
    let plain: Vec<&str> = p.text.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(plain[0], "Hallo **Anna**,");
}

/// Jedes Tag im HTML ist harmlos: keine Elemente, die etwas laden, keine Attribute außer `href`
/// (nur http, https, mailto) und `charset`.
fn assert_only_harmless_tags(html: &str) {
    const ALLOWED: [&str; 26] = [
        "!doctype",
        "html",
        "head",
        "meta",
        "style",
        "body",
        "p",
        "br",
        "strong",
        "em",
        "del",
        "a",
        "ul",
        "ol",
        "li",
        "code",
        "pre",
        "blockquote",
        "h1",
        "h2",
        "h3",
        "hr",
        "table",
        "thead",
        "tr",
        "td",
    ];
    let lower = html.to_ascii_lowercase();
    for tag in lower.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap();
        let tag = tag.trim_start_matches('/');
        let name = tag.split([' ', '/']).next().unwrap();
        assert!(ALLOWED.contains(&name), "Element {name} in {html}");
        for attr in tag.split(' ').skip(1).filter(|a| a.contains('=')) {
            let (key, value) = attr.split_once('=').unwrap();
            match key {
                "href" => assert!(
                    ["\"http://", "\"https://", "\"mailto:"]
                        .iter()
                        .any(|s| value.starts_with(s)),
                    "{attr}"
                ),
                "charset" => {}
                _ => panic!("Attribut {attr} in {html}"),
            }
        }
    }
    let style = lower
        .split("<style>")
        .nth(1)
        .unwrap()
        .split("</style>")
        .next()
        .unwrap();
    assert!(
        !style.contains("url(") && !style.contains("@import"),
        "{style}"
    );
}

#[test]
fn markdown_html_extras() {
    let html = markdown_html(
        "~~weg~~ `code` [mail](mailto:a@b.de)\n\n> zitiert\n\n# Titel\n\n```\nlet x = <y>;\n```",
    );
    assert!(html.contains("<del>weg</del>"));
    assert!(html.contains("<code>code</code>"));
    assert!(html.contains("<a href=\"mailto:a@b.de\">mail</a>"));
    assert!(html.contains("<blockquote>"));
    assert!(html.contains("<h1>Titel</h1>"));
    assert!(html.contains("let x = &lt;y&gt;;"));
    assert_only_harmless_tags(&html);
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    // Kein Autolink im Code.
    let code = markdown_html("`https://example.org`");
    assert!(!code.contains("<a "), "{code}");
}

#[test]
fn attachments_with_umlauts_use_rfc2231() {
    let mut mail = sample();
    mail.attachments = vec![
        OutAttachment {
            name: "Übersicht März.pdf".into(),
            mime: "application/pdf".into(),
            data: b"%PDF-1.4 \x00\x01\x02 binary".to_vec(),
        },
        OutAttachment {
            name: "notiz.txt".into(),
            mime: String::new(),
            data: b"hallo".to_vec(),
        },
    ];
    let raw = build(&mail, Purpose::Send).unwrap();
    assert!(raw.is_ascii());
    let text = String::from_utf8(raw.clone()).unwrap();
    assert!(
        text.contains("utf-8''%C3%9Cbersicht%20M%C3%A4rz.pdf"),
        "RFC 2231: {text}"
    );
    assert!(
        header(&text, "Content-Type")
            .unwrap()
            .starts_with("multipart/mixed")
    );
    let p = parse(&raw);
    assert_eq!(p.attachments.len(), 2);
    assert_eq!(p.attachments[0].name, "Übersicht März.pdf");
    assert_eq!(p.attachments[0].mime, "application/pdf");
    assert_eq!(p.attachments[0].data, mail.attachments[0].data);
    assert_eq!(p.attachments[1].mime, "application/octet-stream");
    assert_eq!(p.text[0].text, "Hallo Anna,");
}

#[test]
fn forwarded_mail_is_an_embedded_message() {
    let original =
        b"From: Anna <anna@example.org>\r\nSubject: Original\r\nMessage-ID: <o@x>\r\n\r\nInhalt\r\n";
    let mut mail = sample();
    mail.subject = forward_subject(Some("Original"));
    mail.attachments = vec![OutAttachment {
        name: "Original.eml".into(),
        mime: "message/rfc822".into(),
        data: original.to_vec(),
    }];
    let raw = build(&mail, Purpose::Send).unwrap();
    let text = String::from_utf8(raw.clone()).unwrap();
    assert!(text.contains("Content-Type: message/rfc822"), "{text}");
    assert!(text.contains("Content-Transfer-Encoding: 7bit"), "{text}");
    let p = parse(&raw);
    assert_eq!(p.subject.as_deref(), Some("Fwd: Original"));
    assert_eq!(p.embedded.len(), 1);
    assert_eq!(p.embedded[0].mail.subject.as_deref(), Some("Original"));
}

#[test]
fn reply_headers_and_trimmed_references() {
    let parent = parse(
        b"From: Anna <anna@example.org>\r\nTo: Tim <tim@example.org>\r\nSubject: AW: Re: Angebot\r\n\
          Message-ID: <p3@x>\r\nReferences: <p1@x> <p2@x>\r\nIn-Reply-To: <p2@x>\r\n\r\nText\r\n",
    );
    let (in_reply_to, refs) = reply_ids(&parent);
    assert_eq!(in_reply_to.as_deref(), Some("p3@x"));
    assert_eq!(refs, ["p1@x", "p2@x", "p3@x"]);
    assert_eq!(reply_subject(parent.subject.as_deref()), "Re: Angebot");
    assert_eq!(forward_subject(Some("Re: Angebot")), "Fwd: Angebot");

    let mut mail = sample();
    mail.in_reply_to = in_reply_to;
    mail.references = refs;
    let raw = build(&mail, Purpose::Send).unwrap();
    let text = String::from_utf8(raw.clone()).unwrap();
    assert_eq!(header(&text, "In-Reply-To"), Some("<p3@x>"));
    let p = parse(&raw);
    assert_eq!(p.in_reply_to, ["p3@x"]);
    assert_eq!(p.references, ["p1@x", "p2@x", "p3@x"]);

    // Nur In-Reply-To beim Original: daraus wird der Verweis.
    let lone = parse(b"From: a@x\r\nMessage-ID: <b@x>\r\nIn-Reply-To: <a@x>\r\n\r\n.\r\n");
    assert_eq!(reply_ids(&lone).1, ["a@x", "b@x"]);

    let many: Vec<String> = (0..30).map(|i| format!("r{i}@x")).collect();
    let t = trimmed_references(&many);
    assert_eq!(t.len(), 20);
    assert_eq!(t[0], "r0@x");
    assert_eq!(t[1], "r11@x");
    assert_eq!(t[19], "r29@x");
}

#[test]
fn drafts_may_lack_recipients_mails_may_not() {
    let mut mail = sample();
    mail.to.clear();
    mail.cc.clear();
    mail.bcc.clear();
    assert_eq!(build(&mail, Purpose::Send), Err(ComposeError::NoRecipient));
    assert_eq!(envelope(&mail), Err(ComposeError::NoRecipient));
    let draft = build(&mail, Purpose::Draft).unwrap();
    assert_eq!(parse(&draft).subject.as_deref(), Some("Grüße aus Köln"));

    mail.to = vec![mb(None, "kein-at-zeichen")];
    assert_eq!(
        build(&mail, Purpose::Send),
        Err(ComposeError::Address("kein-at-zeichen".into()))
    );
}

#[test]
fn flowed_wraps_long_lines_and_round_trips() {
    let long = "Das ist ein ziemlich langer Absatz, der weit über die übliche Zeilenbreite \
                hinausgeht und deshalb beim Versand umbrochen werden muss, damit alte Programme \
                ihn noch lesen können. From hier an > geht es weiter.";
    let text = format!(
        "{long}\nkurz   \n From mit Leerzeichen\n> zitiert bleibt\n-- \nSignatur\n\n{}",
        "x".repeat(100)
    );
    let out = flowed(&text);
    for line in out.lines() {
        assert!(
            line.chars().count() <= 78 || !line.contains(' '),
            "zu lang: {line:?}"
        );
    }
    assert!(
        out.contains("\nkurz\n"),
        "harte Umbrüche ohne Leerzeichen: {out}"
    );
    assert!(out.contains("\n  From mit Leerzeichen\n"), "{out}");
    assert!(out.contains("\n> zitiert bleibt\n"));
    assert!(out.contains("\n-- \nSignatur\n"));
    let back: Vec<String> = unflow(&out, false)
        .into_iter()
        .map(|l| {
            if l.depth > 0 {
                format!("> {}", l.text)
            } else {
                l.text
            }
        })
        .collect();
    assert_eq!(back[0], long);
    assert_eq!(back[1], "kurz");
    assert_eq!(back[2], " From mit Leerzeichen");
    assert_eq!(back[3], "> zitiert bleibt");
    assert_eq!(back[4], "-- ");
    assert_eq!(back[7], "x".repeat(100));
}

#[test]
fn attachment_words_outside_quotes_and_signature() {
    assert!(mentions_attachment("Im Anhang findest du das Angebot."));
    assert!(mentions_attachment("Ich habe es angehängt."));
    assert!(mentions_attachment("ANBEI die Rechnung"));
    assert!(mentions_attachment("Please see the attached file."));
    assert!(mentions_attachment("Dateianhang folgt"));
    assert!(!mentions_attachment("Hallo,\nkein Hinweis hier."));
    assert!(!mentions_attachment("Danke!\n> Im Anhang das Angebot"));
    assert!(!mentions_attachment("Gruß\n-- \nAnhang: siehe Webseite"));
}

#[test]
fn reply_recipients_skip_own_addresses() {
    let parent = parse(
        b"From: Anna <anna@example.org>\r\nTo: Tim <tim@example.org>, Bernd <bernd@example.org>\r\n\
          Cc: carla@example.org, TIM@example.org\r\nDelivered-To: tim@example.org\r\n\r\nText\r\n",
    );
    let own = vec!["tim@example.org".to_owned(), "info@example.org".to_owned()];
    let (to, cc) = reply_recipients(&parent, &own, false);
    assert_eq!(to, vec![mb(Some("Anna"), "anna@example.org")]);
    assert!(cc.is_empty());
    let (to, cc) = reply_recipients(&parent, &own, true);
    assert_eq!(to, vec![mb(Some("Anna"), "anna@example.org")]);
    assert_eq!(
        cc,
        vec![
            mb(Some("Bernd"), "bernd@example.org"),
            mb(None, "carla@example.org")
        ]
    );

    let with_reply_to = parse(
        b"From: Liste <liste@example.org>\r\nReply-To: antwort@example.org\r\nTo: tim@example.org\r\n\r\n.\r\n",
    );
    let (to, _) = reply_recipients(&with_reply_to, &own, false);
    assert_eq!(to, vec![mb(None, "antwort@example.org")]);

    let mine = parse(
        b"From: tim@example.org\r\nTo: Anna <anna@example.org>\r\nCc: bernd@example.org\r\n\r\n.\r\n",
    );
    let (to, cc) = reply_recipients(&mine, &own, true);
    assert_eq!(to, vec![mb(Some("Anna"), "anna@example.org")]);
    assert_eq!(cc, vec![mb(None, "bernd@example.org")]);
}

#[test]
fn identity_follows_the_address_the_mail_went_to() {
    let ids = vec!["tim@example.org".to_owned(), "info@example.org".to_owned()];
    let to_info = parse(b"From: a@x\r\nTo: Info <INFO@example.org>\r\n\r\n.\r\n");
    assert_eq!(pick_identity(&to_info, &ids), Some(1));
    let delivered = parse(
        b"From: a@x\r\nTo: liste@lists.example\r\nDelivered-To: <info@example.org>\r\n\r\n.\r\n",
    );
    assert_eq!(pick_identity(&delivered, &ids), Some(1));
    let none = parse(b"From: a@x\r\nTo: liste@lists.example\r\n\r\n.\r\n");
    assert_eq!(pick_identity(&none, &ids), None);
}

#[test]
fn quotes_go_one_level_deeper() {
    let lines = vec![
        Line::new(0, "Hallo Tim,"),
        Line::new(0, ""),
        Line::new(1, "frühere Frage"),
        Line::new(0, "Antwort"),
        Line::new(0, ""),
    ];
    assert_eq!(
        quote(&lines),
        "> Hallo Tim,\n>\n>> frühere Frage\n> Antwort\n"
    );
    assert_eq!(
        plain_lines(&lines),
        "Hallo Tim,\n\n> frühere Frage\nAntwort\n\n"
    );
}

#[test]
fn recipients_from_input() {
    assert_eq!(
        parse_recipient(" Anna Groß <anna@example.org>, "),
        Ok(mb(Some("Anna Groß"), "anna@example.org"))
    );
    assert_eq!(
        parse_recipient("\"Bernd B.\" <bernd@example.org>"),
        Ok(mb(Some("Bernd B."), "bernd@example.org"))
    );
    assert_eq!(
        parse_recipient("carla@example.org;"),
        Ok(mb(None, "carla@example.org"))
    );
    assert_eq!(parse_recipient("anna"), Err("anna".into()));
    assert_eq!(parse_recipient("  "), Err(String::new()));
}

#[test]
fn message_ids_use_the_sender_domain() {
    assert_eq!(message_id("a@example.org", "x1"), "<x1@example.org>");
    assert_eq!(message_id("kaputt", "x1"), "<x1@franko.invalid>");
}

// ------------------------------------------------------------------------------------------------
// Formatiert mit Bildern (M16)

/// JPEG `w × h`, Ausrichtung 6 (90° gedreht) und GPS-Eintrag im EXIF.
fn photo(w: u32, h: u32) -> Vec<u8> {
    use std::io::Cursor;
    let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        w,
        h,
        image::Rgb([10, 120, 200]),
    ));
    let mut jpeg = Cursor::new(Vec::new());
    img.write_to(&mut jpeg, image::ImageFormat::Jpeg).unwrap();
    let jpeg = jpeg.into_inner();
    let mut tiff: Vec<u8> = b"MM\0\x2a\0\0\0\x08\0\x02".to_vec();
    tiff.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
    tiff.extend([0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38, 0, 0, 0, 0]);
    tiff.extend([0, 1, 0, 1, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0, 0, 0, 0, 0]);
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let len = u16::try_from(app1.len() + 2).unwrap().to_be_bytes();
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1, len[0], len[1]]);
    out.extend(app1);
    out.extend(&jpeg[2..]);
    out
}

fn rich_sample() -> (Outgoing, Vec<u8>) {
    use franko_core::richtext::{Block, Document};
    let photo = photo(1200, 800);
    let doc = Document::new(vec![
        Block::paragraph("Hallo Anna, zwei Bilder:"),
        Block::image(1, (800, 1200), 200),
        Block::image(2, (800, 1200), 100),
        Block::paragraph("Gruß"),
    ]);
    let files = |i: i64| (i == 1 || i == 2).then(|| photo.clone());
    let body = rich_body(&doc, &files, "abc123").unwrap();
    let mut mail = sample();
    mail.kind = BodyKind::Html;
    mail.text = body.text;
    mail.html = body.html;
    mail.related = body.related;
    (mail, photo)
}

#[test]
fn formatted_mail_with_two_images_is_alternative_with_related_parts() {
    let (mail, _) = rich_sample();
    let raw = build(&mail, Purpose::Send).unwrap();
    let text = String::from_utf8(raw.clone()).unwrap();
    let types: Vec<String> = text
        .split("\r\n")
        .filter_map(|l| l.strip_prefix("Content-Type: "))
        .map(|t| t.split(';').next().unwrap().to_ascii_lowercase())
        .collect();
    assert_eq!(
        types,
        [
            "multipart/alternative",
            "text/plain",
            "multipart/related",
            "text/html",
            "image/jpeg",
            "image/jpeg"
        ],
        "{text}"
    );
    let p = parse(&raw);
    assert_eq!(
        p.text.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
        ["Hallo Anna, zwei Bilder:", "", "", "Gruß"]
    );
    let html = p.html.unwrap();
    let images: Vec<_> = p.attachments.iter().filter(|a| a.inline).collect();
    assert_eq!(images.len(), 2);
    for (a, width) in images.iter().zip([200u32, 100]) {
        let cid = a.content_id.as_deref().unwrap();
        assert!(
            html.contains(&format!("src=\"cid:{cid}\"")),
            "{cid} fehlt im HTML"
        );
        let img = image::load_from_memory(&a.data).unwrap();
        assert_eq!(
            (img.width(), img.height()),
            (width * 2, width * 3),
            "auf die doppelte Breite verkleinert und nach EXIF gedreht"
        );
        assert!(!a.data.windows(4).any(|w| w == b"Exif"), "ohne EXIF/GPS");
    }
}

#[test]
fn images_of_an_original_go_out_unchanged_with_their_own_content_id() {
    use franko_core::richtext::{Block, Document};
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(4, 2)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let mut doc = Document::new(vec![
        Block::paragraph("Antwort"),
        crate::rich::original_block(
            "<div><table><tr><td><img src=\"cid:logo@shop\"></td><td>Preis</td></tr></table>\
             <img src=\"cid:unbekannt@shop\"></div>"
                .to_owned(),
        ),
    ]);
    crate::rich::adopt_original_images(&mut doc, &mut |cid| (cid == "logo@shop").then_some(12));
    assert_eq!(crate::rich::original_images(&doc), vec![12]);
    let body = rich_body(&doc, &|id| (id == 12).then(|| png.clone()), "u1").unwrap();
    assert_eq!(body.related.len(), 1);
    let r = &body.related[0];
    assert_eq!(r.content_id, "o12.u1@franko");
    assert_eq!(r.mime, "image/png");
    assert_eq!(r.data, png, "unverändert");
    assert!(
        body.html.contains("src=\"cid:o12.u1@franko\""),
        "{}",
        body.html
    );
    assert!(body.html.contains("src=\"cid:unbekannt@shop\""));
    assert!(body.html.contains("<td>Preis</td>"));
    assert!(crate::rich::is_own_html(&body.html));
}

#[test]
fn images_missing_from_the_draft_are_left_out() {
    use franko_core::richtext::{Block, Document};
    let doc = Document::new(vec![Block::image(9, (10, 10), 10)]);
    let body = rich_body(&doc, &|_| None, "x").unwrap();
    assert!(body.related.is_empty());
    assert!(!body.html.contains("<img"));
}
