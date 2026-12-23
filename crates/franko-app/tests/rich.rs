//! M16 in der Oberfläche (ADR 0021): Bild per Knopf einfügen, am Griff vergrößern, über das
//! Menü auf „Klein“ und zurück; Rechtschreibfehler mit Wellenlinie und Vorschlägen; Antwort auf
//! eine HTML-Mail mit Tabelle; zwei Bilder als `multipart/related`. Gegen Mock-IMAP und
//! Mock-SMTP.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{Harness, PASSWORD, account, image_rgba, now, save_snapshot, secrets_with, write_png};
use franko_app::app::compose_rich::RichMsg;
use franko_app::app::signatures::SignatureMsg;
use franko_app::app::spell::{Shared, SpellMsg};
use franko_app::app::{ComposeMsg, Franko, Message, Pane, WindowKind, compose_ids as ids};
use franko_app::clipboard::Pasted;
use franko_app::compose::{Format, Kind};
use franko_app::folders::Role;
use franko_app::sync::{CacheLocation, SyncStatus};
use franko_app::theme::Tokens;
use franko_app::ui::rich_editor::Action;
use franko_app::ui::settings_window::Page;
use franko_app::ui::signatures_page;
use franko_core::account::{AccountId, Protocol, Security, ServerConfig};
use franko_core::richtext::{Content, ImageSize, Kind as RichKind, Pos};
use franko_core::secret::Secret;
use franko_imap::testing::{MockConfig as ImapConfig, MockServer as Imap};
use franko_net::fingerprint;
use franko_net::testing::cert;
use franko_secrets::{SecretKey, SecretStore};
use franko_smtp::testing::{MockConfig as SmtpConfig, MockServer as Smtp};
use iced::{Color, Event, Point, Rectangle, mouse, window};
use iced_test::{Simulator, selector};

/// 1×1-PNG für das Bild im Original.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn html_parent() -> String {
    format!(
        "From: Shop <shop@example.org>\r\nTo: Tim <tim@example.org>\r\nSubject: Rechnung\r\n\
Date: Tue, 15 Dec 2026 09:00:00 +0100\r\nMessage-ID: <rechnung-1@example.org>\r\n\
MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=\"b1\"\r\n\r\n--b1\r\n\
Content-Type: text/html; charset=utf-8\r\n\r\n\
<html><head><style>td{{color:red}}</style></head><body><p>Ihre Rechnung</p>\
<table border=\"1\"><tr><td>Artikel</td><td>9,90 EUR</td></tr><tr><td>Versand</td>\
<td>0,00 EUR</td></tr></table><img src=\"cid:logo@shop\"><script>alert(1)</script>\
</body></html>\r\n--b1\r\nContent-Type: image/png\r\nContent-ID: <logo@shop>\r\n\
Content-Transfer-Encoding: base64\r\n\r\n{PIXEL}\r\n--b1--\r\n"
    )
}

struct Setup {
    h: Harness,
    smtp: Smtp,
    _imap: Imap,
    _id: AccountId,
}

fn setup() -> Setup {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let imap = rt.block_on(Imap::start(ImapConfig::default()));
    imap.append("INBOX", html_parent().as_bytes(), &[], now() - 60);
    let smtp = rt.block_on(Smtp::start(SmtpConfig::default()));
    let mut account = account(imap.port);
    let mut out = ServerConfig::new(Protocol::Smtp);
    out.host = "localhost".into();
    out.port = smtp.port;
    out.security = Security::Tls;
    out.username = "tim@example.org".into();
    out.trusted_certs = vec![fingerprint(&cert("server-a"))];
    account.smtp = out;
    let secrets = secrets_with(&account, PASSWORD);
    secrets
        .set(
            &SecretKey::new(account.id.clone(), Protocol::Smtp),
            "Privat",
            &Secret::new(PASSWORD),
        )
        .unwrap();
    let id = account.id.clone();
    let mut h = Harness::boot(common::app(&account, &secrets, CacheLocation::Memory), rt);
    h.send(Message::WindowOpened(
        window::Id::unique(),
        WindowKind::Main,
    ));
    h.until("Liste, Rollen und online", |app| {
        !app.list.ids.is_empty()
            && app
                .roles
                .values()
                .any(|r| r.target(Role::Sent).is_some() && r.target(Role::Drafts).is_some())
            && matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
    });
    Setup {
        h,
        smtp,
        _imap: imap,
        _id: id,
    }
}

fn composer(app: &Franko) -> window::Id {
    *app.composers
        .keys()
        .next()
        .expect("Verfassen-Fenster offen")
}

fn ui(app: &Franko, w: window::Id) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (920.0, 860.0),
        app.view(w),
    )
}

fn rich(h: &mut Harness, w: window::Id, action: Action) {
    h.send(Message::Compose(w, ComposeMsg::Rich(RichMsg::Edit(action))));
}

fn send_all(h: &mut Harness, messages: Vec<Message>) {
    for m in messages {
        h.send(m);
    }
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("franko-rich-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// PNG mit einer Farbe.
fn png_file(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    let data: Vec<u8> = (0..width * height).flat_map(|_| [40u8, 120, 200]).collect();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();
    path
}

/// Bildschirmfoto des Fensters (Breite 920 logische Pixel) als RGBA mit seinem Maßstab.
struct Shot {
    width: u32,
    scale: f32,
    rgba: Vec<u8>,
}

fn pixels(app: &Franko, ui: &mut Simulator<'_, Message>, stem: &str) -> Shot {
    let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
    let path = write_png(&snapshot, &dir(stem), stem);
    let (width, _, rgba) = image_rgba(&path);
    Shot {
        width,
        scale: width as f32 / 920.0,
        rgba,
    }
}

/// Pixel der Farbe `color` in `area` (logische Pixel): umschließendes Rechteck (logisch) und
/// Anzahl.
fn find_color(shot: &Shot, area: Rectangle, color: Color) -> Option<(Rectangle, usize)> {
    let Shot { width, scale, rgba } = shot;
    let area = Rectangle::new(
        Point::new(area.x * scale, area.y * scale),
        iced::Size::new(area.width * scale, area.height * scale),
    );
    let want = color.into_rgba8();
    let (mut min, mut max, mut count) = ((f32::MAX, f32::MAX), (0.0f32, 0.0f32), 0);
    for (i, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let (x, y) = ((i as u32 % width) as f32, (i as u32 / width) as f32);
        if !area.contains(Point::new(x, y)) {
            continue;
        }
        if px[..3]
            .iter()
            .zip(&want[..3])
            .all(|(a, b)| a.abs_diff(*b) <= 12)
        {
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
            count += 1;
        }
    }
    (count > 0).then(|| {
        (
            Rectangle::new(
                Point::new(min.0 / scale, min.1 / scale),
                iced::Size::new((max.0 - min.0 + 1.0) / scale, (max.1 - min.1 + 1.0) / scale),
            ),
            count,
        )
    })
}

fn editor_bounds(ui: &mut Simulator<'_, Message>) -> Rectangle {
    ui.find(selector::id(ids::EDITOR)).unwrap().bounds()
}

fn image_block(app: &Franko, w: window::Id, image: i64) -> usize {
    app.composers[&w]
        .rich
        .doc()
        .blocks
        .iter()
        .position(|b| matches!(b.content, Content::Image { image: i, .. } if i == image))
        .expect("Bild im Text")
}

#[test]
fn image_by_button_resized_at_the_handle_set_small_from_the_menu_and_undone() {
    let Setup { mut h, .. } = setup();
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);

    // Knopf „Bild einfügen“: öffnet die Dateiauswahl; deren Ergebnis kommt als `Images`.
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        ui.click(selector::id(ids::IMAGE)).unwrap();
        ui.into_messages().collect()
    };
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Compose(_, ComposeMsg::Format(Format::Image)))),
        "Knopf meldet „Bild einfügen“"
    );
    let files = dir("knopf");
    let photo = png_file(&files, "Foto.png", 800, 600);
    h.send(Message::Compose(
        w,
        ComposeMsg::Rich(RichMsg::Images(vec![photo])),
    ));
    h.until("Bild im Text", |app| {
        let c = &app.composers[&w];
        !c.rich.doc().images().is_empty() && !c.images.is_empty()
    });
    let image = h.app.composers[&w].rich.doc().images()[0];
    let b = image_block(&h.app, w, image);
    assert_eq!(h.app.composers[&w].rich.doc().image_width(b), Some(480));
    {
        let c = &h.app.composers[&w];
        let f = c.draft.files.iter().find(|f| f.file == image).unwrap();
        assert!(f.inline, "Bild im Text, kein Anhang");
        assert_eq!(c.draft.attachments().count(), 0);
    }

    // Am Griff (Akzentfarbe unten rechts am gewählten Bild) 100 px nach rechts ziehen.
    let accent = h.app.ui().p.accent;
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        let editor = editor_bounds(&mut ui);
        let shot = pixels(&h.app, &mut ui, "griff");
        save_snapshot(&h.app, &mut ui, "m16-bild-gewaehlt");
        let (frame, _) = find_color(&shot, editor, accent).expect("Rahmen und Griff");
        // Der Griff sitzt auf der Ecke unten rechts und ragt etwas heraus.
        let grip = Point::new(frame.x + frame.width - 4.0, frame.y + frame.height - 4.0);
        ui.point_at(grip);
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        for dx in [40.0, 100.0] {
            let to = Point::new(grip.x + dx, grip.y + dx / 2.0);
            ui.point_at(to);
            ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: to })]);
        }
        ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
        ui.into_messages().collect()
    };
    assert!(
        messages.iter().any(|m| matches!(
            m,
            Message::Compose(
                _,
                ComposeMsg::Rich(RichMsg::Edit(Action::Resize(_, _, true)))
            )
        )),
        "Ziehen am Griff"
    );
    send_all(&mut h, messages);
    assert_eq!(h.app.composers[&w].rich.doc().image_width(b), Some(580));

    // Menütaste am gewählten Bild: dasselbe Menü ohne Maus.
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        let at = editor_bounds(&mut ui);
        ui.point_at(Point::new(at.x + 100.0, at.y + 100.0));
        ui.simulate(iced_test::simulator::click());
        ui.tap_key(iced::keyboard::key::Named::ContextMenu);
        ui.into_messages().collect()
    };
    send_all(&mut h, messages);
    assert_eq!(
        h.app.composers[&w].rich_menu.clone().expect("Menü").image,
        Some(b)
    );
    h.send(Message::Compose(w, ComposeMsg::Rich(RichMsg::CloseMenu)));

    // Rechtsklick ins Bild: Menü mit den Größen; „Klein“ setzt 240 px.
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        let editor = editor_bounds(&mut ui);
        let inside = Point::new(editor.x + 100.0, editor.y + 100.0);
        ui.point_at(inside);
        ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
        ]);
        ui.into_messages().collect()
    };
    send_all(&mut h, messages);
    let menu = h.app.composers[&w].rich_menu.clone().expect("Menü offen");
    assert_eq!(menu.image, Some(b));
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        save_snapshot(&h.app, &mut ui, "m16-bildmenue");
        // „Klein“ gibt es in der Leiste und im Menü; das Menü liegt weiter unten.
        let mut found = Vec::new();
        let _ = ui.find(|c: selector::Candidate<'_>| {
            if let selector::Candidate::Text {
                content,
                visible_bounds: Some(bounds),
                ..
            } = c
                && content == "Klein"
            {
                found.push(bounds);
            }
            None::<()>
        });
        assert_eq!(found.len(), 2, "Leiste und Menü");
        let entry = found.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
        ui.point_at(entry.center());
        ui.simulate(iced_test::simulator::click());
        ui.into_messages().collect()
    };
    assert!(
        messages.iter().any(|m| matches!(
            m,
            Message::Compose(_, ComposeMsg::Rich(RichMsg::ImageSize(ImageSize::Small)))
        )),
        "Menüeintrag Klein"
    );
    send_all(&mut h, messages);
    assert_eq!(h.app.composers[&w].rich.doc().image_width(b), Some(240));
    assert!(h.app.composers[&w].rich_menu.is_none(), "Menü zu");

    // Rückgängig: erst die Größe aus dem Menü, dann die vom Griff.
    rich(&mut h, w, Action::Undo);
    assert_eq!(h.app.composers[&w].rich.doc().image_width(b), Some(580));
    rich(&mut h, w, Action::Undo);
    assert_eq!(h.app.composers[&w].rich.doc().image_width(b), Some(480));
    let _ = std::fs::remove_dir_all(files);
}

/// Prüfung mit festen Fehlern und Vorschlägen.
struct Words;

impl franko_spell::SpellChecker for Words {
    fn languages(&self) -> Vec<String> {
        vec!["de-DE".into()]
    }
    fn check_word(&mut self, _lang: &str, word: &str) -> bool {
        word != "Feher"
    }
    fn suggest(&mut self, _lang: &str, word: &str) -> Vec<String> {
        if word == "Feher" {
            vec!["Fehler".into(), "Feder".into()]
        } else {
            Vec::new()
        }
    }
}

#[test]
fn misspelled_words_get_a_wave_and_suggestions_on_right_click() {
    let Setup { mut h, .. } = setup();
    h.until("Prüfung geladen", |app| app.spell.ready);
    let words: Box<dyn franko_spell::SpellChecker> = Box::new(Words);
    h.send(Message::Spell(SpellMsg::Ready(
        Shared(Arc::new(Mutex::new(words))),
        vec!["de-DE".into()],
        None,
    )));
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    rich(&mut h, w, Action::Move(Pos::new(0, 0), false));
    rich(&mut h, w, Action::Type("Ein Feher im Text".into()));
    h.until("Fehler gefunden", |app| {
        app.composers[&w].spell.misspelled.contains("Feher")
    });

    // Wellenlinie in der Fehlerfarbe unter dem Wort, nur dort.
    let danger = h.app.ui().p.danger;
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        save_snapshot(&h.app, &mut ui, "m16-rechtschreibung");
        let editor = editor_bounds(&mut ui);
        let shot = pixels(&h.app, &mut ui, "welle");
        let (wave, count) = find_color(&shot, editor, danger).expect("Wellenlinie");
        assert!(count > 20, "Welle aus {count} Pixeln");
        assert!(wave.height <= 5.0, "eine Linie: {wave:?}");
        assert!(
            (25.0..80.0).contains(&wave.width),
            "so breit wie „Feher“: {wave:?}"
        );
        // Rechtsklick auf das Wort darüber.
        ui.point_at(Point::new(wave.center_x(), wave.y - 8.0));
        ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
        ]);
        ui.into_messages().collect()
    };
    send_all(&mut h, messages);
    h.until("Vorschläge da", |app| {
        app.composers[&w]
            .spell
            .menu
            .as_ref()
            .is_some_and(|m| m.word == "Feher" && m.suggestions.is_some())
    });
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        save_snapshot(&h.app, &mut ui, "m16-vorschlaege");
        ui.find("Feder").unwrap();
        ui.find("Ignorieren").unwrap();
        ui.find("Ausschneiden").unwrap();
        ui.click("Fehler").unwrap();
        ui.into_messages().collect()
    };
    send_all(&mut h, messages);
    let c = &h.app.composers[&w];
    assert_eq!(c.rich.doc().text(0), "Ein Fehler im Text");
    assert!(c.spell.menu.is_none() && c.rich_menu.is_none());
    assert_eq!(c.draft.text, "Ein Fehler im Text");
}

#[test]
fn reply_to_an_html_mail_keeps_the_table_in_the_sent_quote() {
    let Setup { mut h, smtp, .. } = setup();
    let mail = h.app.list.ids[0];
    h.send(Message::SelectMessage(mail));
    h.until("Vorschau geladen", |app| {
        app.preview.as_ref().is_some_and(|r| r.loaded().is_some())
    });
    h.send(Message::Respond(Kind::Reply, Pane::Preview));
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    {
        let c = &h.app.composers[&w];
        let doc = c.rich.doc();
        let original = doc
            .blocks
            .iter()
            .position(|b| matches!(b.content, Content::Original { .. }))
            .expect("Original im Zitat");
        assert!(doc.is_atomic(original), "unveränderbar");
        assert_eq!(c.draft.files.iter().filter(|f| f.inline).count(), 1);
        assert_eq!(c.draft.attachments().count(), 0);
    }

    // Das Widget meldet seine Breite; Blitz zeichnet das Original.
    let messages: Vec<Message> = {
        let mut ui = ui(&h.app, w);
        ui.simulate([Event::Window(window::Event::RedrawRequested(
            std::time::Instant::now(),
        ))]);
        ui.into_messages().collect()
    };
    assert!(
        messages.iter().any(|m| matches!(
            m,
            Message::Compose(_, ComposeMsg::Rich(RichMsg::Edit(Action::Width(_))))
        )),
        "Breite gemeldet"
    );
    send_all(&mut h, messages);
    h.until("Original gezeichnet", |app| {
        app.composers[&w]
            .originals
            .values()
            .any(|v| v.height > 0.0 && !v.tiles.is_empty())
    });
    {
        let mut ui = ui(&h.app, w);
        save_snapshot(&h.app, &mut ui, "m16-antwort-html");
    }

    rich(&mut h, w, Action::Move(Pos::new(0, 0), false));
    rich(&mut h, w, Action::Type("Danke, ist bezahlt.".into()));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.until("Fenster zu", |app| app.composers.is_empty());
    h.eventually("beim Server", |_| smtp.messages().len() == 1);

    let parsed = franko_mime::parse(&smtp.messages()[0].data);
    let html = parsed.html.as_deref().expect("HTML-Teil");
    assert!(
        html.contains("<table border=\"1\"><tbody><tr><td>Artikel</td><td>9,90 EUR</td></tr>"),
        "Tabelle unverändert im Zitat: {html}"
    );
    assert!(html.contains("<td>Versand</td><td>0,00 EUR</td>"));
    assert!(html.contains("Danke, ist bezahlt."));
    for gone in ["<script", "alert(1)", "<style"] {
        assert!(!html.contains(gone), "{gone} im Zitat");
    }
    let logo = parsed
        .attachments
        .iter()
        .find(|a| a.inline)
        .expect("Bild des Originals eingebettet");
    let cid = logo.content_id.as_deref().unwrap();
    assert!(html.contains(&format!("src=\"cid:{cid}\"")), "{html}");
    assert!(
        parsed
            .text
            .iter()
            .any(|l| l.text.contains("Artikel") && l.depth > 0),
        "Textfassung zitiert die Tabelle"
    );
}

#[test]
fn two_images_go_out_as_related_parts_scaled_to_twice_their_width() {
    let Setup { mut h, smtp, .. } = setup();
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    h.send(Message::Compose(
        w,
        ComposeMsg::Input(franko_app::compose::Field::To, "anna@example.org,".into()),
    ));
    h.send(Message::Compose(
        w,
        ComposeMsg::Subject("Zwei Bilder".into()),
    ));
    rich(&mut h, w, Action::Move(Pos::new(0, 0), false));
    rich(&mut h, w, Action::Type("Hallo Anna, zwei Bilder:".into()));
    let files = dir("zwei");
    // Drag & Drop: Bilder kommen in den Text, das PDF wird angehängt.
    let pdf = files.join("Plan.pdf");
    std::fs::write(&pdf, b"%PDF-1.4").unwrap();
    for path in [
        png_file(&files, "Gross.png", 2000, 1000),
        png_file(&files, "Klein.png", 600, 600),
        pdf,
    ] {
        h.send(Message::FileDropped(w, path));
    }
    h.until("zwei Bilder und ein Anhang", |app| {
        let c = &app.composers[&w];
        c.rich.doc().images().len() == 2 && c.draft.attachments().count() == 1
    });
    let small = h.app.composers[&w]
        .draft
        .files
        .iter()
        .find(|f| f.name == "Klein.png")
        .unwrap()
        .file;
    let b = image_block(&h.app, w, small);
    rich(&mut h, w, Action::Select(Pos::new(b, 0), Pos::new(b, 1)));
    h.send(Message::Compose(
        w,
        ComposeMsg::Rich(RichMsg::ImageSize(ImageSize::Small)),
    ));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.until("Fenster zu", |app| app.composers.is_empty());
    h.eventually("beim Server", |_| smtp.messages().len() == 1);

    let raw = smtp.messages()[0].data.clone();
    let text = String::from_utf8_lossy(&raw);
    let types: Vec<String> = text
        .split("\r\n")
        .filter_map(|l| l.strip_prefix("Content-Type: "))
        .map(|t| t.split(';').next().unwrap().to_ascii_lowercase())
        .collect();
    assert_eq!(
        types,
        [
            "multipart/mixed",
            "multipart/alternative",
            "text/plain",
            "multipart/related",
            "text/html",
            "image/png",
            "image/png",
            "application/pdf"
        ],
        "{text}"
    );
    let parsed = franko_mime::parse(&raw);
    let html = parsed.html.as_deref().unwrap();
    let images: Vec<_> = parsed.attachments.iter().filter(|a| a.inline).collect();
    assert_eq!(images.len(), 2);
    let mut sizes: Vec<(u32, u32)> = images
        .iter()
        .map(|a| {
            assert!(
                html.contains(&format!("cid:{}", a.content_id.as_deref().unwrap())),
                "{html}"
            );
            franko_mime::pictures::probe(&a.data).unwrap().1
        })
        .collect();
    // Mittel (480) × 2 = 960 breit; Klein (240) × 2 = 480 breit.
    sizes.sort_unstable();
    assert_eq!(sizes, [(480, 480), (960, 480)]);
    let _ = std::fs::remove_dir_all(files);
}

#[test]
fn pasting_html_keeps_the_formatting_and_pictures_become_images() {
    let Setup { mut h, .. } = setup();
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    rich(&mut h, w, Action::Move(Pos::new(0, 0), false));
    rich(&mut h, w, Action::Type("Vorher ".into()));
    let pasted = Pasted {
        html: Some(
            "<meta charset=utf-8><style>b{color:red}</style><script>alert(1)</script>\
             <p style=\"font-family:Comic Sans MS\">Hallo <b>fett</b> <i>kursiv</i> \
             <a href=\"https://example.org\">Link</a></p><ul><li>eins</li><li>zwei</li></ul>"
                .into(),
        ),
        text: Some("Hallo fett kursiv Link\neins\nzwei".into()),
        image: None,
    };
    h.send(Message::Compose(
        w,
        ComposeMsg::Rich(RichMsg::Pasted(pasted)),
    ));
    {
        let doc = h.app.composers[&w].rich.doc();
        let first = doc.blocks[0].runs().unwrap();
        assert_eq!(doc.text(0), "Vorher Hallo fett kursiv Link");
        assert!(first.iter().any(|r| r.text == "fett" && r.style.bold));
        assert!(first.iter().any(|r| r.text == "kursiv" && r.style.italic));
        assert!(first.iter().any(|r| r.text == "Link"
            && r.style.link.as_deref() == Some("https://example.org")));
        assert_eq!(doc.blocks[1].kind(), Some(RichKind::Bullet));
        assert_eq!(doc.text(1), "eins");
        assert_eq!(doc.text(2), "zwei");
        let all = doc.to_plain();
        for gone in ["alert", "Comic", "color"] {
            assert!(!all.contains(gone), "{gone} eingefügt");
        }
    }

    // Nur ein Bild in der Zwischenablage (Bildschirmfoto): kommt als Bild in den Text.
    let rgba: Vec<u8> = (0..300 * 200).flat_map(|_| [200u8, 60, 60, 255]).collect();
    let png = franko_mime::pictures::png(300, 200, &rgba).unwrap();
    h.send(Message::Compose(
        w,
        ComposeMsg::Rich(RichMsg::Pasted(Pasted {
            image: Some(png),
            ..Pasted::default()
        })),
    ));
    h.until("Bild eingefügt", |app| {
        let c = &app.composers[&w];
        c.rich.doc().images().len() == 1 && !c.images.is_empty()
    });
    let c = &h.app.composers[&w];
    let image = c.rich.doc().images()[0];
    let f = c.draft.files.iter().find(|f| f.file == image).unwrap();
    assert!(f.inline && f.mime == "image/png", "{f:?}");
    let b = image_block(&h.app, w, image);
    assert_eq!(
        c.rich.doc().image_width(b),
        Some(300),
        "kleiner als Mittel: natürliche Breite"
    );
}

#[test]
fn a_signature_with_a_picture_from_the_settings_goes_into_new_mails() {
    let Setup { mut h, smtp, .. } = setup();
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::Signatures));
    let sig = |m: SignatureMsg| Message::Signatures(m);
    h.send(sig(SignatureMsg::Add));
    h.send(sig(SignatureMsg::Formatted(true)));
    let id = h.app.signature_editor.editing.clone().unwrap();
    let edit = |a: Action| sig(SignatureMsg::Rich(RichMsg::Edit(a)));
    h.send(edit(Action::Move(Pos::new(0, 0), false)));
    h.send(edit(Action::Toggle(franko_core::richtext::Mark::Bold)));
    h.send(edit(Action::Type("Tim Haller".into())));
    h.send(edit(Action::Toggle(franko_core::richtext::Mark::Bold)));
    h.send(edit(Action::Enter));

    // Knopf „Bild einfügen“ auf der Seite; die Auswahl kommt als `Images`.
    let messages: Vec<Message> = {
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 900.0),
            h.app.view(settings),
        );
        ui.click(selector::id(signatures_page::ids::IMAGE)).unwrap();
        ui.into_messages().collect()
    };
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Signatures(SignatureMsg::Format(Format::Image)))),
        "Knopf meldet „Bild einfügen“"
    );
    let files = dir("signatur");
    let logo = png_file(&files, "Logo.png", 300, 100);
    h.send(sig(SignatureMsg::Rich(RichMsg::Images(vec![logo]))));
    h.until("Bild in der Signatur", |app| {
        app.settings.signatures.list[0].html.contains("cid:")
    });
    {
        let s = &h.app.settings.signatures.list[0];
        assert!(s.formatted);
        assert!(s.html.contains("<b>Tim Haller</b>"), "{}", s.html);
        assert!(s.text.starts_with("Tim Haller"), "{:?}", s.text);
        assert_eq!(h.app.signature_images.len(), 1);
        assert_eq!(h.app.signature_editor.images.len(), 1, "Vorschau");
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 900.0),
            h.app.view(settings),
        );
        save_snapshot(&h.app, &mut ui, "m16-signatur");
    }
    h.send(sig(SignatureMsg::Edit(None)));

    // Die Identität nutzt sie für neue Mails.
    for i in &mut h.app.settings.accounts[0].identities {
        i.signature_new = Some(id.clone());
        i.editor = franko_core::account::EditorMode::Formatted;
    }
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = composer(&h.app);
    h.until("Vorschau der Signatur", |app| {
        !app.composers[&w].images.is_empty()
    });
    {
        let c = &h.app.composers[&w];
        let doc = c.rich.doc();
        let image = doc.images()[0];
        let b = image_block(&h.app, w, image);
        assert_eq!(doc.blocks[b].role, franko_core::richtext::Role::Signature);
        assert_eq!(doc.image_width(b), Some(300));
        assert!(c.inline.contains_key(&image));
        assert!(c.draft.files.iter().any(|f| f.file == image && f.inline));
        assert_eq!(c.draft.attachments().count(), 0);
        let mut ui = ui(&h.app, w);
        save_snapshot(&h.app, &mut ui, "m16-signatur-mail");
    }

    h.send(Message::Compose(
        w,
        ComposeMsg::Input(franko_app::compose::Field::To, "anna@example.org,".into()),
    ));
    h.send(Message::Compose(w, ComposeMsg::Subject("Gruß".into())));
    rich(&mut h, w, Action::Move(Pos::new(0, 0), false));
    rich(&mut h, w, Action::Type("Hallo Anna".into()));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.until("Fenster zu", |app| app.composers.is_empty());
    h.eventually("beim Server", |_| smtp.messages().len() == 1);
    let parsed = franko_mime::parse(&smtp.messages()[0].data);
    let html = parsed.html.as_deref().unwrap();
    assert!(html.contains("<b>Tim Haller</b>"), "{html}");
    let images: Vec<_> = parsed.attachments.iter().filter(|a| a.inline).collect();
    assert_eq!(images.len(), 1, "Logo eingebettet");
    let cid = images[0].content_id.as_deref().unwrap();
    assert!(html.contains(&format!("cid:{cid}")), "{html}");
    assert!(
        parsed.text.iter().any(|l| l.text == "Tim Haller"),
        "Textfassung mit Signatur"
    );
    let _ = std::fs::remove_dir_all(files);
}
