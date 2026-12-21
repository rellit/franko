#![allow(clippy::unwrap_used)]

use super::*;

fn known(name: Option<&str>, email: &str, count: i64) -> KnownAddress {
    KnownAddress {
        name: name.map(str::to_owned),
        email: email.into(),
        count,
    }
}

fn identity(address: &str) -> Identity {
    Identity {
        name: "Tim".into(),
        address: address.into(),
        ..Identity::default()
    }
}

fn berlin() -> TimeZone {
    TimeZone::get("Europe/Berlin").unwrap()
}

#[test]
fn input_becomes_chips_at_commas_but_not_inside_names() {
    assert_eq!(
        split_input("anna@example.org, \"Groß, Bernd\" <b@x.de>; car"),
        (
            vec![
                "anna@example.org".to_owned(),
                "\"Groß, Bernd\" <b@x.de>".to_owned()
            ],
            "car".to_owned()
        )
    );
    assert_eq!(split_input("  "), (Vec::new(), String::new()));
    assert_eq!(
        split_input(",,a@b.de,"),
        (vec!["a@b.de".to_owned()], String::new())
    );
    assert!(is_valid("Anna <anna@example.org>"));
    assert!(!is_valid("anna"));
    assert_eq!(
        chip_parts("Anna Groß <anna@example.org>"),
        ("Anna Groß".to_owned(), Some("anna@example.org".to_owned()))
    );
    assert_eq!(chip_parts("a@b.de"), ("a@b.de".to_owned(), None));
    assert_eq!(chip_parts("kaputt"), ("kaputt".to_owned(), None));
}

#[test]
fn suggestions_match_names_and_addresses() {
    let list = vec![
        known(Some("Anna Groß"), "anna@example.org", 9),
        known(Some("Bernd Ängstlich"), "bernd@example.org", 5),
        known(None, "info@anna-shop.example", 3),
        known(Some("Carla"), "carla@example.org", 1),
    ];
    let emails = |v: Vec<KnownAddress>| v.into_iter().map(|k| k.email).collect::<Vec<_>>();
    assert_eq!(
        emails(suggest(&list, "an", &[], 6)),
        [
            "anna@example.org",
            "bernd@example.org",
            "info@anna-shop.example"
        ],
        "Name, Wort im Namen (ohne Umlaut), dann mitten in der Adresse"
    );
    assert_eq!(
        emails(suggest(&list, "GROSS", &[], 6)),
        ["anna@example.org"]
    );
    assert_eq!(
        emails(suggest(&list, "an", &["Anna <ANNA@example.org>".into()], 6)),
        ["bernd@example.org", "info@anna-shop.example"]
    );
    assert!(
        suggest(&list, "a", &[], 6).is_empty(),
        "erst ab zwei Zeichen"
    );
    assert_eq!(suggest(&list, "an", &[], 1).len(), 1);
    assert_eq!(known_chip(&list[0]), "Anna Groß <anna@example.org>");
    assert_eq!(
        known_chip(&known(Some("Groß, Anna"), "a@x.de", 1)),
        "\"Groß, Anna\" <a@x.de>"
    );
    assert_eq!(known_chip(&list[2]), "info@anna-shop.example");
}

#[test]
fn warnings_before_sending() {
    let mut d = Draft::new("d".into(), None, 0, EditorMode::Formatted);
    d.text = "Im Anhang das Angebot.".into();
    assert_eq!(
        warnings(&d, None),
        [Warning::EmptySubject, Warning::MissingAttachment]
    );
    d.subject = "Angebot".into();
    d.files.push(FileRef {
        file: 1,
        name: "a.pdf".into(),
        mime: "application/pdf".into(),
        size: 9_000_000,
        inline: false,
    });
    assert_eq!(
        warnings(&d, Some(10_000_000)),
        [Warning::TooLarge {
            size: 12_000_044,
            limit: 10_000_000
        }]
    );
    assert!(warnings(&d, Some(20_000_000)).is_empty());
    assert!(warnings(&d, None).is_empty());
    assert!(
        Warning::TooLarge {
            size: 12_000_044,
            limit: 10_000_000
        }
        .text()
        .contains("12,0 MB")
    );
    assert_eq!(human_size(312_000), "312 KB");
    assert_eq!(human_size(999), "999 B");
}

#[test]
fn outgoing_needs_valid_recipients_unless_draft() {
    let mut d = Draft::new("d".into(), None, 0, EditorMode::Plain);
    d.subject = " Hallo ".into();
    d.text = "Text".into();
    let id = identity("tim@example.org");
    assert_eq!(
        outgoing(&d, &id, Vec::new(), 5, "u1", false),
        Err(Problem::NoRecipient)
    );
    d.recipients[0] = vec!["Anna <anna@example.org>".into(), "kaputt".into()];
    assert_eq!(
        outgoing(&d, &id, Vec::new(), 5, "u1", false),
        Err(Problem::Invalid("kaputt".into()))
    );
    let draft = outgoing(&d, &id, Vec::new(), 5, "u1", true).unwrap();
    assert_eq!(draft.to.len(), 1, "ungültige fallen im Entwurf weg");
    d.recipients[0].pop();
    d.recipients[2] = vec!["geheim@example.org".into()];
    let files = vec![DraftFile {
        file: 1,
        name: "Übersicht.pdf".into(),
        mime: "application/pdf".into(),
        data: b"%PDF".to_vec(),
    }];
    let o = outgoing(&d, &id, files, 5, "u1", false).unwrap();
    assert_eq!(o.subject, "Hallo");
    assert_eq!(o.kind, BodyKind::Plain);
    assert_eq!(o.message_id, "<u1@example.org>");
    assert_eq!(o.bcc[0].email.as_deref(), Some("geheim@example.org"));
    assert_eq!(o.attachments[0].name, "Übersicht.pdf");
    assert_eq!(o.from.name.as_deref(), Some("Tim"));
    assert_eq!(
        outgoing(&d, &identity(""), Vec::new(), 5, "u1", false),
        Err(Problem::NoIdentity)
    );
    assert_eq!(recipients_text(&d), "Anna, geheim@example.org");
}

const PARENT: &[u8] = b"From: Anna <anna@example.org>\r\nTo: Tim <tim@example.org>\r\n\
Cc: Bernd <bernd@example.org>, info@example.org\r\nSubject: Angebot\r\n\
Date: Tue, 15 Dec 2026 09:00:00 +0100\r\nMessage-ID: <p1@example.org>\r\n\r\n\
Hallo Tim,\r\n\r\nwie besprochen.\r\n> alte Frage\r\n";

fn starting(kind: Kind, below: bool) -> Draft {
    starting_with(PARENT, kind, below, EditorMode::Formatted)
}

fn starting_with(raw: &[u8], kind: Kind, below: bool, editor: EditorMode) -> Draft {
    let parent = franko_mime::parse(raw);
    let own = vec!["tim@example.org".to_owned(), "info@example.org".to_owned()];
    let mut ident = identity("tim@example.org");
    ident.reply_below = below;
    ident.editor = editor;
    start(
        &Start {
            parent: &parent,
            kind,
            own: &own,
            account: AccountId::new("a1"),
            identity: &ident,
            identity_index: 0,
            origin: Some(Origin {
                account: AccountId::new("a1"),
                folder: "INBOX".into(),
                uidvalidity: 3,
                uid: 7,
                flag: String::new(),
            }),
            tz: &berlin(),
        },
        "d1".into(),
    )
}

#[test]
fn reply_quotes_and_points_to_the_original() {
    let d = starting(Kind::Reply, false);
    assert_eq!(d.recipients[0], ["Anna <anna@example.org>"]);
    assert!(d.recipients[1].is_empty());
    assert_eq!(d.subject, "Re: Angebot");
    assert_eq!(d.in_reply_to.as_deref(), Some("p1@example.org"));
    assert_eq!(d.references, ["p1@example.org"]);
    assert_eq!(
        d.text,
        "\n\nAm Di, 15.12.2026 um 09:00 schrieb Anna <anna@example.org>:\n\
         > Hallo Tim,\n>\n> wie besprochen.\n>> alte Frage\n"
    );
    assert_eq!(d.origin.as_ref().unwrap().flag, "\\Answered");
    assert_eq!(d.mode, EditorMode::Formatted);

    let below = starting(Kind::Reply, true);
    assert!(below.text.starts_with("Am Di"));
    assert!(below.text.ends_with(">> alte Frage\n\n"));

    let all = starting(Kind::ReplyAll, false);
    assert_eq!(all.recipients[1], ["Bernd <bernd@example.org>"]);
    assert!(all.show_cc);
}

#[test]
fn forward_inline_or_as_attachment() {
    let d = starting(Kind::Forward, false);
    assert_eq!(d.subject, "Fwd: Angebot");
    assert!(d.recipients.iter().all(Vec::is_empty));
    assert!(
        d.text
            .contains("-------- Weitergeleitete Nachricht --------\nBetreff: Angebot\n")
    );
    assert!(d.text.contains("Datum: Di, 15.12.2026 um 09:00\n"));
    assert!(
        d.text
            .contains("Von: Anna <anna@example.org>\nAn: Tim <tim@example.org>\n")
    );
    assert!(
        d.text
            .contains("\nHallo Tim,\n\nwie besprochen.\n> alte Frage\n")
    );
    assert_eq!(d.origin.as_ref().unwrap().flag, "$Forwarded");
    assert!(d.in_reply_to.is_none());
    let a = starting(Kind::ForwardAttached, false);
    assert!(a.text.is_empty());
}

#[test]
fn english_quote_header_and_forward_block() {
    let parent = franko_mime::parse(PARENT);
    let tz = berlin();
    assert_eq!(
        quote_header_in(Lang::En, &parent, &tz),
        "On Tue, 15 Dec 2026 at 09:00, Anna <anna@example.org> wrote:"
    );
    assert_eq!(
        quote_header_in(Lang::De, &parent, &tz),
        "Am Di, 15.12.2026 um 09:00 schrieb Anna <anna@example.org>:"
    );
    let anonymous = franko_mime::parse(b"Subject: x\r\n\r\nText\r\n");
    assert_eq!(quote_header_in(Lang::En, &anonymous, &tz), "someone wrote:");
    let block = forward_block_in(Lang::En, &parent, &tz);
    assert!(block.starts_with("-------- Forwarded message --------\nSubject: Angebot\n"));
    assert!(block.contains("Date: Tue, 15 Dec 2026 at 09:00\n"));
    assert!(block.contains("From: Anna <anna@example.org>\nTo: Tim <tim@example.org>\n"));
    assert!(block.contains("Cc: Bernd <bernd@example.org>, info@example.org\n"));
}

#[test]
fn own_text_before_a_forward_in_either_language() {
    assert_eq!(
        before_forward("Hallo\n\n-------- Weitergeleitete Nachricht --------\nx"),
        "Hallo\n\n"
    );
    assert_eq!(
        before_forward("Hi\n\n-------- Forwarded message --------\nx"),
        "Hi\n\n"
    );
    assert_eq!(before_forward("nur eigener Text"), "nur eigener Text");
}

#[test]
fn english_sizes_use_a_decimal_point() {
    assert_eq!(human_size_in(Lang::En, 4_200_000), "4.2 MB");
    assert_eq!(human_size_in(Lang::De, 4_200_000), "4,2 MB");
    assert_eq!(human_size_in(Lang::En, 312_000), "312 KB");
}

#[test]
fn reopening_a_server_draft() {
    let raw = b"From: tim@example.org\r\nTo: Anna <anna@example.org>\r\n\
Bcc: geheim@example.org, \"B, C\" <bc@example.org>\r\nSubject: Entwurf\r\n\
Message-ID: <d.1@example.org>\r\nIn-Reply-To: <p@x>\r\nReferences: <o@x> <p@x>\r\n\
Content-Type: text/plain; charset=utf-8\r\n\r\nNoch nicht fertig\r\n";
    let mail = franko_mime::parse(raw);
    let (d, files) = reopen(
        &mail,
        AccountId::new("a1"),
        0,
        "Drafts".into(),
        "neu".into(),
    );
    assert!(files.is_empty());
    assert_eq!(d.rich, None);
    assert_eq!(d.recipients[0], ["Anna <anna@example.org>"]);
    assert_eq!(
        d.recipients[2],
        ["geheim@example.org", "\"B, C\" <bc@example.org>"]
    );
    assert!(d.show_cc);
    assert_eq!(d.subject, "Entwurf");
    assert_eq!(d.text, "Noch nicht fertig");
    assert_eq!(d.mode, EditorMode::Plain);
    assert_eq!(d.in_reply_to.as_deref(), Some("p@x"));
    assert_eq!(d.references, ["o@x", "p@x"]);
    assert_eq!(
        d.server,
        Some(ServerCopy {
            account: AccountId::new("a1"),
            folder: "Drafts".into(),
            message_id: "d.1@example.org".into()
        })
    );
}

#[test]
fn drafts_round_trip_as_json() {
    let mut d = starting(Kind::ReplyAll, false);
    d.files.push(FileRef {
        file: 1,
        name: "x.pdf".into(),
        mime: "application/pdf".into(),
        size: 3,
        inline: true,
    });
    let json = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Draft>(&json).unwrap(), d);
    // Leerer Entwurf (Datei vor dem ersten Sichern) lässt sich lesen.
    let empty: Draft = serde_json::from_str("{}").unwrap();
    assert!(empty.is_empty());
    assert!(!d.is_empty());
    assert_eq!(identities(&[]), Vec::<(usize, usize)>::new());
}

// ------------------------------------------------------------------------------------------------
// Formatierter Text (M16)

/// 1×1-PNG.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, width, height);
    encoder.set_color(::png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&vec![200; (width * height * 3) as usize])
        .unwrap();
    writer.finish().unwrap();
    out
}

fn html_parent() -> Vec<u8> {
    format!(
        "From: Shop <shop@example.org>\r\nTo: Tim <tim@example.org>\r\nSubject: Rechnung\r\n\
Date: Tue, 15 Dec 2026 09:00:00 +0100\r\nMessage-ID: <h1@example.org>\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/related; boundary=\"b1\"\r\n\r\n--b1\r\n\
Content-Type: text/html; charset=utf-8\r\n\r\n\
<html><head><style>td{{color:red}}</style></head><body><table><tr><td>Artikel</td>\
<td>9,90 EUR</td></tr></table><img src=\"cid:logo@shop\"><script>alert(1)</script></body></html>\r\n\
--b1\r\nContent-Type: image/png\r\nContent-ID: <logo@shop>\r\n\
Content-Transfer-Encoding: base64\r\n\r\n{PIXEL}\r\n--b1--\r\n"
    )
    .into_bytes()
}

#[test]
fn formatted_reply_to_a_text_mail_quotes_editably() {
    let d = starting(Kind::Reply, false);
    let doc = d.rich.as_ref().unwrap();
    assert_eq!((doc.text(0).as_str(), doc.text(1).as_str()), ("", ""));
    assert_eq!(
        doc.text(2),
        "Am Di, 15.12.2026 um 09:00 schrieb Anna <anna@example.org>:"
    );
    assert_eq!(
        roles(doc),
        [
            Role::Own,
            Role::Own,
            Role::Citation,
            Role::Citation,
            Role::Citation,
            Role::Citation,
            Role::Citation
        ]
    );
    assert!(
        doc.blocks[3..]
            .iter()
            .all(|b| b.kind() == Some(richtext::Kind::Quote))
    );
    assert_eq!(doc.text(3), "Hallo Tim,");
    assert_eq!(doc.text(6), "> alte Frage");

    let below = starting(Kind::Reply, true);
    let doc = below.rich.as_ref().unwrap();
    assert_eq!(doc.blocks[0].role, Role::Citation);
    assert_eq!(doc.blocks.last().unwrap().role, Role::Own);

    let plain = starting_with(PARENT, Kind::Reply, false, EditorMode::Plain);
    assert_eq!(plain.rich, None);
}

#[test]
fn formatted_reply_to_an_html_mail_keeps_the_original_and_its_images() {
    let raw = html_parent();
    let mut d = starting_with(&raw, Kind::Reply, false, EditorMode::Formatted);
    let parent = franko_mime::parse(&raw);
    let files = adopt_images(&mut d, &parent.attachments);
    assert_eq!(files.len(), 1);
    assert!(d.files[0].inline);
    assert_eq!(d.attachments().count(), 0);
    let doc = d.rich.as_ref().unwrap();
    assert!(doc.is_original(3));
    let richtext::Content::Original { html, text } = &doc.blocks[3].content else {
        unreachable!()
    };
    assert!(html.contains("<td>9,90 EUR</td>"), "{html}");
    for gone in ["script", "alert", "<style", "<body", "<html"] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
    assert!(html.contains(&format!("cid:franko-file-{}", files[0].file)));
    assert!(text.contains("Artikel"));

    // Gesendet: Tabelle unverändert im Zitat, Bild als eingebetteter Teil.
    d.recipients[0] = vec!["shop@example.org".into()];
    let mail = outgoing(&d, &identity("tim@example.org"), files, 5, "u1", false).unwrap();
    assert_eq!(mail.kind, BodyKind::Html);
    assert!(mail.html.contains("<td>Artikel</td><td>9,90 EUR</td>"));
    assert_eq!(mail.related.len(), 1);
    assert!(
        mail.html
            .contains(&format!("src=\"cid:{}\"", mail.related[0].content_id))
    );
    assert!(mail.attachments.is_empty(), "das Bild ist kein Anhang");
    assert!(mail.text.contains("Am Di, 15.12.2026"));
}

#[test]
fn formatted_forward_and_own_text_before_it() {
    let d = starting(Kind::Forward, false);
    let doc = d.rich.as_ref().unwrap();
    assert_eq!(doc.text(2), FORWARD_MARK);
    assert!(doc.blocks[2..].iter().all(|b| b.role == Role::Citation));
    assert!(before_forward_rich(doc).is_empty());
    let mut own = doc.clone();
    own.blocks[0] = Block::paragraph("Zur Info");
    assert_eq!(
        before_forward_rich(&own),
        vec![Block::paragraph("Zur Info")]
    );

    let attached = starting(Kind::ForwardAttached, false);
    assert_eq!(attached.rich, Some(Document::default()));
}

#[test]
fn own_html_drafts_reopen_without_loss() {
    use franko_core::richtext::{Kind as K, Run, Style};
    let mut d = Draft::new(
        "d".into(),
        Some(AccountId::new("a1")),
        0,
        EditorMode::Formatted,
    );
    let data = png(400, 200);
    let img = d.add_file(
        "bild.png".into(),
        "image/png".into(),
        data.len() as u64,
        true,
    );
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    let doc = Document::new(vec![
        Block::text(K::Heading, vec![Run::new("Plan", Style::default())]),
        Block::text(
            K::Paragraph,
            vec![Run::new("Hallo ", Style::default()), Run::new("Anna", bold)],
        ),
        Block::image(img, (400, 200), 240),
        Block::text(K::Bullet, vec![Run::new("Brot", Style::default())]),
        Block::paragraph(""),
        Block::paragraph("Gruß").signed(),
    ]);
    d.rich = Some(doc.clone());
    d.subject = "Entwurf".into();
    let files = vec![DraftFile {
        file: img,
        name: "bild.png".into(),
        mime: "image/png".into(),
        data,
    }];
    let mail = outgoing(&d, &identity("tim@example.org"), files, 5, "u1", true).unwrap();
    let raw = mime::build(&mail, mime::Purpose::Draft).unwrap();
    let parsed = franko_mime::parse(&raw);
    let (back, files) = reopen(
        &parsed,
        AccountId::new("a1"),
        0,
        "Drafts".into(),
        "neu".into(),
    );
    assert_eq!(back.mode, EditorMode::Formatted);
    assert_eq!(files.len(), 1);
    assert!(back.files[0].inline, "{:?}", back.files);
    assert_eq!(files[0].mime, "image/png");
    let mut expected = doc;
    expected.blocks[2] = Block::image(back.files[0].file, (400, 200), 240);
    assert_eq!(back.rich.unwrap(), expected);
}

#[test]
fn markdown_drafts_of_0_9_open_formatted_and_go_out_unchanged() {
    // Ein Entwurf aus 0.9: Modus Formatiert, Markdown im Text, HTML daraus erzeugt.
    let mut d = Draft::new(
        "d".into(),
        Some(AccountId::new("a1")),
        0,
        EditorMode::Formatted,
    );
    d.subject = "Alt".into();
    d.text = "Hallo **Anna**,\n\n- Brot\n- [Liste](https://example.org/l)\n\n> Zitat".into();
    let old = outgoing(&d, &identity("tim@example.org"), Vec::new(), 5, "u1", true).unwrap();
    assert_eq!(old.kind, BodyKind::Markdown);
    let raw = mime::build(&old, mime::Purpose::Draft).unwrap();
    let (mut back, _) = reopen(
        &franko_mime::parse(&raw),
        AccountId::new("a1"),
        0,
        "Drafts".into(),
        "neu".into(),
    );
    assert_eq!(back.mode, EditorMode::Formatted);
    let doc = back.rich.clone().unwrap();
    assert_eq!(doc.text(0), "Hallo Anna,");
    assert!(doc.blocks[0].runs().unwrap()[1].style.bold);
    // Wieder versendet: dieselben Inhalte, jetzt als HTML aus dem Dokument.
    back.recipients[0] = vec!["anna@example.org".into()];
    let new = outgoing(
        &back,
        &identity("tim@example.org"),
        Vec::new(),
        5,
        "u2",
        false,
    )
    .unwrap();
    assert_eq!(new.kind, BodyKind::Html);
    for part in [
        "<b>Anna</b>",
        "<a href=\"https://example.org/l\">Liste</a>",
        "<li>Brot</li>",
        "<blockquote",
    ] {
        assert!(new.html.contains(part), "{part}: {}", new.html);
    }
    assert!(new.text.contains("Hallo Anna,"));
    assert!(new.text.contains("Liste <https://example.org/l>"));
}

#[test]
fn a_signature_in_old_text_becomes_signature_blocks() {
    let doc = rich_from_text("Hallo\n\n-- \nTim", Some("-- \nTim"), true);
    assert_eq!(
        doc.blocks.iter().map(|b| b.plain()).collect::<Vec<_>>(),
        ["Hallo", "", "-- ", "Tim"]
    );
    assert_eq!(
        roles(&doc),
        [Role::Own, Role::Own, Role::Signature, Role::Signature]
    );
    let fresh = rich_from_text("\n\n-- \nTim", Some("-- \nTim"), true);
    assert_eq!(roles(&fresh)[..2], [Role::Own, Role::Own]);
    assert_eq!(fresh.signature_text().as_deref(), Some("-- \nTim"));
    // Aus reinem Text bleibt Markdown stehen.
    let plain = rich_from_text("**nicht fett**", None, false);
    assert_eq!(plain.text(0), "**nicht fett**");
}

#[test]
fn formatted_signatures_with_images_become_signature_blocks() {
    let sig = franko_core::signature::Signature {
        id: "sig-1".into(),
        name: "Büro".into(),
        text: "Tim\nBeispiel GmbH".into(),
        formatted: true,
        html: "<p><b>Tim</b></p><p><img src=\"cid:sig-1-1.png\" width=\"120\" height=\"60\">\
               </p><p>Beispiel GmbH</p>"
            .into(),
    };
    let mut asked = Vec::new();
    let blocks = signature_rich(&sig, &mut |src| {
        asked.push(src.to_owned());
        Some(franko_mime::rich::ImageRef {
            image: 7,
            natural: (240, 120),
        })
    });
    assert_eq!(asked, ["cid:sig-1-1.png"]);
    assert!(blocks.iter().all(|b| b.role == Role::Signature));
    assert!(blocks[0].runs().unwrap()[0].style.bold);
    assert!(
        blocks.iter().any(|b| matches!(
            b.content,
            richtext::Content::Image {
                image: 7,
                width: 120,
                ..
            }
        )),
        "{blocks:?}"
    );
    assert_eq!(blocks.last().unwrap().plain(), "Beispiel GmbH");

    // Formatiert aus 0.9 (Markdown) und reiner Text.
    let old = franko_core::signature::Signature {
        text: "**Tim**".into(),
        html: String::new(),
        ..sig.clone()
    };
    let blocks = signature_rich(&old, &mut |_| None);
    assert!(blocks[0].runs().unwrap()[0].style.bold);
    let plain = franko_core::signature::Signature {
        formatted: false,
        ..old
    };
    assert_eq!(signature_rich(&plain, &mut |_| None)[0].plain(), "**Tim**");
}

#[test]
fn signatures_go_into_new_formatted_mails_and_above_a_quote() {
    let sig = signature_blocks("-- \nTim", false);
    let new = sign_rich(None, sig.clone());
    assert_eq!(
        new.blocks.iter().map(|b| b.plain()).collect::<Vec<_>>(),
        ["", "-- ", "Tim"]
    );
    let reply = starting(Kind::Reply, false);
    let signed = sign_rich(reply.rich, sig);
    assert_eq!(
        roles(&signed)[..5],
        [
            Role::Own,
            Role::Own,
            Role::Signature,
            Role::Signature,
            Role::Own
        ]
    );
    assert_eq!(signed.blocks[5].role, Role::Citation);
}
