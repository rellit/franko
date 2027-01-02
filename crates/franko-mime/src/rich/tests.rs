use franko_core::richtext::{Block, Content, Document, Kind, Run, Style};

use super::*;

fn style(f: impl FnOnce(&mut Style)) -> Style {
    let mut s = Style::default();
    f(&mut s);
    s
}

fn cid(i: i64) -> Option<String> {
    Some(format!("bild{i}@franko"))
}

fn no_images(_: &str) -> Option<ImageRef> {
    None
}

fn kinds(doc: &Document) -> Vec<(Option<Kind>, u8, String)> {
    doc.blocks
        .iter()
        .map(|b| (b.kind(), b.level(), b.plain()))
        .collect()
}

/// Ein Dokument mit allen Blockarten und Formatierungen.
fn everything() -> Document {
    Document::new(vec![
        Block::text(Kind::Heading, vec![Run::new("Titel", Style::default())]),
        Block::text(
            Kind::Paragraph,
            vec![
                Run::new("Hallo ", Style::default()),
                Run::new("fett", style(|s| s.bold = true)),
                Run::new(" und ", Style::default()),
                Run::new("kursiv", style(|s| s.italic = true)),
                Run::new(", ", Style::default()),
                Run::new("unter", style(|s| s.underline = true)),
                Run::new(", ", Style::default()),
                Run::new("durch", style(|s| s.strike = true)),
                Run::new(" ", Style::default()),
                Run::new(
                    "Link",
                    style(|s| {
                        s.link = Some("https://example.org/?a=1&b=2".into());
                        s.bold = true;
                    }),
                ),
            ],
        ),
        Block::paragraph(""),
        Block::paragraph("  zwei  Leerzeichen <tags> & \"Zeichen\" "),
        Block::text(Kind::Bullet, vec![Run::new("Eins", Style::default())]),
        Block::text(Kind::Bullet, vec![Run::new("Unterpunkt", Style::default())]).with_level(1),
        Block::text(Kind::Bullet, vec![Run::new("Zwei", Style::default())]),
        Block::text(Kind::Number, vec![Run::new("Erstens", Style::default())]),
        Block::text(Kind::Number, vec![Run::new("Zweitens", Style::default())]),
        Block::text(Kind::Quote, vec![Run::new("Zitat eins", Style::default())]),
        Block::text(Kind::Quote, vec![Run::new("", Style::default())]),
        Block::text(Kind::Quote, vec![Run::new("> tiefer", Style::default())]),
        Block::image(3, (800, 600), 400),
        Block::paragraph("-- ").signed(),
        Block::text(
            Kind::Paragraph,
            vec![Run::new("Tim", style(|s| s.italic = true))],
        )
        .signed(),
        Block::paragraph("Am 1. Mai schrieb Anna:").cited(),
        original_block("<table><tr><td>Zelle</td></tr></table>".into()),
    ])
}

fn images(src: &str) -> Option<ImageRef> {
    let id = src.strip_prefix("cid:bild")?.strip_suffix("@franko")?;
    Some(ImageRef {
        image: id.parse().ok()?,
        natural: (800, 600),
    })
}

#[test]
fn html_round_trip_is_stable() {
    let doc = everything();
    let html = to_html(&doc, &cid);
    let back = from_html(&html, &mut images);
    assert_eq!(back, doc, "Einlesen ergibt das Modell\n{html}");
    assert_eq!(to_html(&back, &cid), html);
}

#[test]
fn html_uses_simple_tags_and_inline_styles() {
    let html = to_html(&everything(), &cid);
    for needle in [
        "<h2",
        "<b>fett</b>",
        "<i>kursiv</i>",
        "<u>unter</u>",
        "<s>durch</s>",
        "<a href=\"https://example.org/?a=1&amp;b=2\"><b>Link</b></a>",
        "<div><br></div>",
        "&nbsp;zwei &nbsp;Leerzeichen &lt;tags&gt; &amp; &quot;Zeichen&quot;&nbsp;",
        "<ul style=",
        "<li>Eins<ul style=",
        "<li>Unterpunkt</li></ul></li><li>Zwei</li></ul>",
        "<ol style=",
        "<blockquote style=",
        "<img src=\"cid:bild3@franko\" width=\"400\" height=\"300\"",
        "<table><tr><td>Zelle</td></tr></table>",
    ] {
        assert!(html.contains(needle), "{needle} fehlt in\n{html}");
    }
    assert!(
        !html.contains("<p>"),
        "Absätze als <div>, damit Leerzeilen sichtbar bleiben"
    );
}

#[test]
fn plain_urls_become_links_once() {
    let doc = Document::new(vec![Block::paragraph("Siehe https://example.org/x.")]);
    let html = to_html(&doc, &cid);
    assert!(html.contains("<a href=\"https://example.org/x\">https://example.org/x</a>."));
    let back = from_html(&html, &mut no_images);
    assert_eq!(to_html(&back, &cid), html);
}

#[test]
fn pasted_html_keeps_formatting_and_drops_the_rest() {
    let html = r#"<html><head><style>p{color:red}</style><script>alert(1)</script></head>
        <body><p style="font-family:Comic Sans MS;color:red">Hallo <strong>fett</strong>
        <span style="font-style:italic">kursiv</span> <a href="https://example.org">Link</a>
        <a href="javascript:alert(1)">böse</a></p>
        <ul><li>Eins</li><li>Zwei<ol><li>Unter</li></ol></li></ul>
        <font face="Arial" size="7">groß</font>
        <img src="https://tracker.example/pixel.gif" alt="">
        <table><tr><td>A</td><td>B</td></tr></table>
        </body></html>"#;
    let doc = from_html(html, &mut no_images);
    assert_eq!(
        kinds(&doc),
        [
            (
                Some(Kind::Paragraph),
                0,
                "Hallo fett kursiv Link böse".to_owned()
            ),
            (Some(Kind::Bullet), 0, "Eins".to_owned()),
            (Some(Kind::Bullet), 0, "Zwei".to_owned()),
            (Some(Kind::Number), 1, "Unter".to_owned()),
            (Some(Kind::Paragraph), 0, "groß".to_owned()),
            (Some(Kind::Paragraph), 0, "A B".to_owned()),
        ]
    );
    let runs = doc.blocks[0].runs().unwrap();
    assert!(runs.iter().any(|r| r.text == "fett" && r.style.bold));
    assert!(runs.iter().any(|r| r.text == "kursiv" && r.style.italic));
    assert!(
        runs.iter()
            .any(|r| r.text == "Link" && r.style.link.as_deref() == Some("https://example.org"))
    );
    assert!(
        runs.iter()
            .all(|r| r.style.link.as_deref() != Some("javascript:alert(1)")),
        "keine Skript-Links"
    );
    let out = to_html(&doc, &cid);
    for gone in [
        "script", "alert", "Comic", "color", "font", "tracker", "<style",
    ] {
        assert!(!out.contains(gone), "{gone} hätte wegfallen müssen:\n{out}");
    }
}

#[test]
fn paragraphs_get_a_blank_line_between_them() {
    let doc = from_html("<p>Hallo,</p><p>Text<br>zweite Zeile</p>", &mut no_images);
    assert_eq!(doc.to_plain(), "Hallo,\n\nText\nzweite Zeile");
}

#[test]
fn data_images_reach_the_callback() {
    let mut seen = Vec::new();
    let doc = from_html(
        "<div>a<img src=\"data:image/png;base64,AAAA\" width=\"120\">b</div>",
        &mut |src: &str| {
            seen.push(src.to_owned());
            Some(ImageRef {
                image: 5,
                natural: (300, 200),
            })
        },
    );
    assert_eq!(seen, ["data:image/png;base64,AAAA"]);
    assert_eq!(doc.blocks.len(), 3);
    assert_eq!(doc.image_width(1), Some(120));
    assert_eq!(doc.text(0), "a");
    assert_eq!(doc.text(2), "b");
}

#[test]
fn markdown_drafts_of_0_9_open_formatted() {
    let md = "# Plan\n\nHallo **Anna**, *bitte* lesen: [Entwurf](https://example.org/e)\n\
              - Brot\n  - Vollkorn\n1. Erstens\n> Zitat mit `Code`\n\nGruß ~~alt~~";
    let doc = from_markdown(md);
    assert_eq!(
        kinds(&doc),
        [
            (Some(Kind::Heading), 0, "Plan".to_owned()),
            (Some(Kind::Paragraph), 0, String::new()),
            (
                Some(Kind::Paragraph),
                0,
                "Hallo Anna, bitte lesen: Entwurf".to_owned()
            ),
            (Some(Kind::Bullet), 0, "Brot".to_owned()),
            (Some(Kind::Bullet), 1, "Vollkorn".to_owned()),
            (Some(Kind::Number), 0, "Erstens".to_owned()),
            (Some(Kind::Quote), 0, "Zitat mit Code".to_owned()),
            (Some(Kind::Paragraph), 0, String::new()),
            (Some(Kind::Paragraph), 0, "Gruß alt".to_owned()),
        ]
    );
    let runs = doc.blocks[2].runs().unwrap();
    assert!(runs.iter().any(|r| r.text == "Anna" && r.style.bold));
    assert!(runs.iter().any(|r| r.text == "bitte" && r.style.italic));
    assert!(
        runs.iter().any(
            |r| r.text == "Entwurf" && r.style.link.as_deref() == Some("https://example.org/e")
        )
    );
    assert!(doc.blocks[8].runs().unwrap().iter().any(|r| r.style.strike));
    // Was 0.9 formatiert verschickt hätte, geht weiter formatiert hinaus.
    let html = to_html(&doc, &cid);
    for needle in [
        "<h2",
        "<b>Anna</b>",
        "<i>bitte</i>",
        "href=\"https://example.org/e\"",
        "<s>alt</s>",
    ] {
        assert!(html.contains(needle), "{needle} fehlt");
    }
}

#[test]
fn originals_keep_their_html_and_text() {
    let doc = Document::new(vec![
        Block::paragraph("Antwort"),
        Block::original("<p>Alt <b>fett</b></p>".into(), "Alt fett".into()),
    ]);
    let html = to_html(&doc, &cid);
    let back = from_html(&html, &mut no_images);
    match &back.blocks[1].content {
        Content::Original { html, text } => {
            assert_eq!(html, "<p>Alt <b>fett</b></p>");
            assert_eq!(text.trim(), "Alt fett");
        }
        other => panic!("kein Original: {other:?}"),
    }
}

#[test]
fn text_version_for_sending() {
    let doc = from_markdown("Siehe [hier](https://example.org) und https://x.org\n- Punkt");
    assert_eq!(
        doc.to_text(),
        "Siehe hier <https://example.org> und https://x.org\n- Punkt"
    );
}

/// RUSTSEC-2026-0756: Tief verschachteltes CSS im `style`-Attribut ließ ammonia vor 4.2.9 abstürzen.
#[test]
fn deeply_nested_css_does_not_panic() {
    let css = format!("font-weight: {}x{}", "a(".repeat(200), ")".repeat(200));
    let doc = from_html(&format!("<p style=\"{css}\">Hallo</p>"), &mut no_images);
    assert_eq!(
        kinds(&doc),
        [(Some(Kind::Paragraph), 0, "Hallo".to_owned())]
    );
}
