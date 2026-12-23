//! M04 in der Oberfläche: Liste aus dem Cache, Vorschau, Gelesen-Status zum Server, Anhänge und
//! Rohmail byte-genau speichern, eingebettete Mails, Inhalte auf Anforderung, Mail im eigenen
//! Fenster mit Vor/Zurück, Tastatur, Sortierung und Schnellfilter. Gegen den Mock-IMAP-Server.
//! Dazu B11: Text markieren und kopieren.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{Harness, PASSWORD, account, app, image_rgba, now, secrets_with, write_png};
use franko_app::app::{Franko, Message, Pane, ReaderMsg, SaveWhat, WindowKind};
use franko_app::reader::{MailState, ReadView};
use franko_app::sync::CacheLocation;
use franko_app::ui::{mail_view, main_window};
use franko_core::settings::MarkRead;
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use franko_store::SortKey;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::window;
use iced_test::selector;

fn fixture(name: &str) -> Vec<u8> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/mails");
    std::fs::read(dir.join(format!("{name}.eml"))).unwrap()
}

/// Wie `generate.py` den Binäranhang schreibt.
fn binary_payload() -> Vec<u8> {
    let mut v: Vec<u8> = (0..=255u8).collect::<Vec<_>>().repeat(40);
    v.extend_from_slice(b"\x00\r\n\r\n.\r\nEnde");
    v
}

struct Uids {
    quotes: u32,
    flowed: u32,
    attachment: u32,
    forwarded: u32,
    old: u32,
}

fn setup() -> (Harness, MockServer, Uids) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockServer::start(MockConfig::default()));
    let t = now();
    let uids = Uids {
        quotes: server.append("INBOX", &fixture("quotes"), &[], t - 100),
        flowed: server.append("INBOX", &fixture("flowed"), &[], t - 200),
        attachment: server.append("INBOX", &fixture("attachment"), &[], t - 300),
        forwarded: server.append("INBOX", &fixture("forwarded"), &["\\Seen"], t - 400),
        // Älter als der Vorab-Zeitraum: Inhalt kommt erst beim Öffnen.
        old: server.append(
            "INBOX",
            &sample_mail("Alt", "alt@example.org", "Alter Inhalt"),
            &["\\Seen"],
            t - 400 * 86_400,
        ),
    };
    let account = account(server.port);
    let secrets = secrets_with(&account, PASSWORD);
    let app = app(&account, &secrets, CacheLocation::Memory);
    let mut h = Harness::boot(app, rt);
    h.app.set_clock(franko_app::dates::fixed(t));
    h.until("Liste mit allen Zeilen", |app| {
        app.list.loaded
            && app.list.ids.len() == 5
            && app.list.ids.iter().all(|id| app.list.rows.contains_key(id))
    });
    (h, server, uids)
}

fn id_of(app: &Franko, uid: u32) -> i64 {
    app.list
        .ids
        .iter()
        .copied()
        .find(|id| app.list.rows[id].uid == uid)
        .unwrap()
}

fn subjects(app: &Franko) -> Vec<String> {
    app.list
        .ids
        .iter()
        .map(|id| app.list.rows[id].subject_text.clone())
        .collect()
}

fn ready(app: &Franko, pane: Pane) -> bool {
    app.reader(pane)
        .is_some_and(|r| matches!(r.state, MailState::Ready(_)))
}

fn server_seen(server: &MockServer, uid: u32) -> bool {
    server
        .flags("INBOX", uid)
        .unwrap_or_default()
        .iter()
        .any(|f| f == "\\Seen")
}

/// Gelesen erreicht den Server auch, wenn die Ordnerliste der Oberfläche noch keine UIDVALIDITY
/// kennt (Stand vor dem ersten Abgleich; auf langsamen Rechnern kam „M“ sonst nie am Server an).
#[test]
fn seen_reaches_the_server_with_a_stale_folder_list() {
    let (mut h, server, uids) = setup();
    for folders in h.app.folders.values_mut() {
        for f in folders.iter_mut() {
            f.state.uidvalidity = None;
        }
    }
    let quotes = id_of(&h.app, uids.quotes);
    h.send(Message::SelectMessage(quotes));
    h.until("Vorschau", |app| ready(app, Pane::Preview));
    assert!(h.app.list.rows[&quotes].seen);
    h.eventually("\\Seen am Server", |_| server_seen(&server, uids.quotes));
}

#[test]
fn list_preview_and_seen_sync() {
    let (mut h, server, uids) = setup();
    assert_eq!(
        subjects(&h.app),
        [
            "Re: Re: Zitate",
            "Flowed",
            "Anhang",
            "Fwd: Die eigentliche Nachricht",
            "Alt"
        ],
        "neueste zuerst"
    );
    assert_eq!(h.app.list_title(), "Posteingang");

    // Lesen setzt \Seen – im Cache und über die Warteschlange am Server.
    let quotes = id_of(&h.app, uids.quotes);
    h.send(Message::SelectMessage(quotes));
    h.until("Vorschau", |app| ready(app, Pane::Preview));
    assert!(h.app.list.rows[&quotes].seen, "sofort in der Liste");
    h.eventually("\\Seen am Server", |_| server_seen(&server, uids.quotes));
    // Eine Liste, die vor dem Schreiben in den Cache geladen wurde, kann die Zeile kurz wieder
    // als ungelesen zeigen, bis `FlagsWritten` neu lädt. M richtet sich nach der Zeile; drückt
    // der Test es in dieser Lücke, schaltet es auf gelesen (CI unter Windows und macOS).
    h.until("Liste zeigt gelesen", |app| {
        !app.list.loading && app.list.rows.get(&quotes).is_some_and(|r| r.seen)
    });

    // M schaltet zurück.
    h.send(Message::ToggleSeen);
    assert!(!h.app.list.rows[&quotes].seen);
    h.eventually("\\Seen am Server entfernt", |_| {
        !server_seen(&server, uids.quotes)
    });

    // Verzögerung: erst nach der eingestellten Zeit gelesen.
    h.send(Message::MarkReadSelected(MarkRead::AfterSeconds(1)));
    let flowed = id_of(&h.app, uids.flowed);
    h.send(Message::SelectMessage(flowed));
    h.until("Flowed", |app| ready(app, Pane::Preview));
    assert!(!h.app.list.rows[&flowed].seen, "noch nicht gelesen");
    h.until("nach 1 s gelesen", |app| app.list.rows[&flowed].seen);
    h.eventually("\\Seen am Server", |_| server_seen(&server, uids.flowed));

    // Nie automatisch.
    h.send(Message::MarkReadSelected(MarkRead::Never));
    let attachment = id_of(&h.app, uids.attachment);
    h.send(Message::SelectMessage(attachment));
    h.until("Anhang", |app| ready(app, Pane::Preview));
    assert!(!h.app.list.rows[&attachment].seen);
}

/// Zitatebenen 1–3 erscheinen in ihren Token-Farben; `format=flowed` ist zu Absätzen gefügt.
#[test]
fn quote_levels_are_colored_and_flowed_text_is_joined() {
    let (mut h, _server, uids) = setup();
    let quotes = id_of(&h.app, uids.quotes);
    h.send(Message::SelectMessage(quotes));
    h.until("Vorschau", |app| ready(app, Pane::Preview));

    let tokens = franko_app::theme::Tokens::bundled().unwrap();
    let levels: Vec<[u8; 3]> = tokens
        .color
        .quote_levels
        .light
        .iter()
        .map(|hex| {
            let [r, g, b, _] = franko_app::theme::parse_hex("q", hex).unwrap().into_rgba8();
            [r, g, b]
        })
        .collect();
    let palette = h.app.ui().p;
    let snapshot = h.main_ui().snapshot(&palette.iced_theme()).unwrap();
    if let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
        write_png(&snapshot, std::path::Path::new(&dir), "lesen-zitate");
    }
    let dir = std::env::temp_dir().join(format!("franko-quotes-{}", std::process::id()));
    let path = write_png(&snapshot, &dir, "zitate");
    let (_, _, rgba) = image_rgba(&path);
    for (level, color) in levels.iter().enumerate() {
        let found = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[0] == color[0] && px[1] == color[1] && px[2] == color[2]);
        assert!(found, "Zitatebene {} nicht in ihrer Farbe", level + 1);
    }
    let _ = std::fs::remove_dir_all(&dir);

    // format=flowed: weiche Umbrüche sind zusammengefügt, harte bleiben.
    let flowed = id_of(&h.app, uids.flowed);
    h.send(Message::SelectMessage(flowed));
    h.until("Flowed", |app| ready(app, Pane::Preview));
    let loaded = h.app.preview.as_ref().unwrap().loaded().unwrap().clone();
    let text: Vec<(u8, String)> = loaded
        .body
        .iter()
        .map(|b| (b.depth, b.spans.iter().map(|(t, _)| t.as_str()).collect()))
        .collect();
    assert_eq!(
        text[0],
        (0, "Ein Absatz, derweich umbrochenist.".to_owned())
    );
    assert!(text.iter().any(|(d, t)| *d == 3 && t == "Ebene drei."));
    if let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
        let mut ui = h.main_ui();
        let snapshot = ui.snapshot(&palette.iced_theme()).unwrap();
        write_png(&snapshot, std::path::Path::new(&dir), "lesen-flowed");
    }
}

#[test]
fn attachments_and_source_are_saved_byte_exact() {
    let (mut h, _server, uids) = setup();
    let attachment = id_of(&h.app, uids.attachment);
    h.send(Message::SelectMessage(attachment));
    h.until("Anhang", |app| ready(app, Pane::Preview));
    let loaded = h.app.preview.as_ref().unwrap().loaded().unwrap().clone();
    assert_eq!(loaded.mail.attachments[0].name, "Prüfbericht Ü.bin");

    let dir = std::env::temp_dir().join(format!("franko-anhang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let target = dir.join("bericht.bin");
    h.send(Message::WriteFiles(
        Pane::Preview,
        loaded.clone(),
        SaveWhat::Attachment(0),
        target.clone(),
    ));
    h.until("gespeichert", |app| {
        app.preview.as_ref().unwrap().note.is_some()
    });
    assert_eq!(std::fs::read(&target).unwrap(), binary_payload());

    // Alle speichern: beide Anhänge, Namen aus der Mail.
    h.send(Message::WriteFiles(
        Pane::Preview,
        loaded.clone(),
        SaveWhat::All,
        dir.join("alle"),
    ));
    h.until("alle gespeichert", |app| {
        app.preview
            .as_ref()
            .unwrap()
            .note
            .as_deref()
            .is_some_and(|n| n.starts_with("2 Anhänge"))
    });
    assert_eq!(
        std::fs::read(dir.join("alle").join("Prüfbericht Ü.bin")).unwrap(),
        binary_payload()
    );
    assert!(dir.join("alle").join("notiz.txt").exists());

    // Quelltext: die Rohmail unverändert (Anzeige nur mit LF, Datei byte-genau).
    let raw = fixture("attachment");
    assert_eq!(loaded.raw, raw);
    assert_eq!(
        loaded.source,
        String::from_utf8(raw.clone())
            .unwrap()
            .replace("\r\n", "\n")
    );
    h.send(Message::Reader(
        Pane::Preview,
        ReaderMsg::View(ReadView::Source),
    ));
    {
        let mut ui = h.main_ui();
        ui.find(mail_view::SAVE_SOURCE).expect("Quelltext-Ansicht");
    }
    let eml = dir.join("roh.eml");
    h.send(Message::WriteFiles(
        Pane::Preview,
        loaded,
        SaveWhat::Source,
        eml.clone(),
    ));
    h.eventually("Rohmail gespeichert", |_| eml.exists());
    h.eventually("Rohmail vollständig", |_| {
        std::fs::read(&eml).is_ok_and(|b| b == raw)
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Bild-Anhänge zeigen eine kleine Vorschau; kaputte und riesige bleiben ein Symbol.
#[test]
fn image_attachments_show_a_preview() {
    use base64::Engine as _;
    let (mut h, server, uids) = setup();
    let part = |name: &str, data: &[u8]| {
        format!(
            "--g\r\nContent-Type: image/png\r\nContent-Disposition: attachment; \
             filename=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n",
            base64::engine::general_purpose::STANDARD.encode(data)
        )
    };
    let rgba: Vec<u8> = [200u8, 90, 40, 255].repeat(600 * 300);
    let photo = franko_mime::pictures::png(600, 300, &rgba).unwrap();
    // Kündigt 60 000 × 60 000 Pixel an (IHDR), enthält aber nur 600 × 300.
    let mut bomb = photo.clone();
    bomb[16..24].copy_from_slice(&[0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]);
    let raw = format!(
        "From: Eva <eva@example.org>\r\nTo: a@example.org\r\nSubject: Fotos\r\n\
         Message-ID: <fotos@example.org>\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=g\r\n\r\n--g\r\n\
         Content-Type: text/plain\r\n\r\nHallo\r\n{}{}{}--g--\r\n",
        part("Sonnenuntergang über dem Hafen von Bergen.png", &photo),
        part("kaputt.png", b"kein Bild"),
        part("riesig.png", &bomb),
    );
    let uid = server.append("INBOX", raw.as_bytes(), &[], now());
    h.until("Mail da", |app| {
        app.list.ids.len() == 6 && app.list.ids.iter().all(|id| app.list.rows.contains_key(id))
    });
    let id = id_of(&h.app, uid);
    h.send(Message::SelectMessage(id));
    h.until("Vorschau", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| !r.thumbs.is_empty())
    });
    let r = h.app.reader(Pane::Preview).unwrap();
    assert_eq!(r.thumbs.keys().copied().collect::<Vec<_>>(), [0]);
    let iced::widget::image::Handle::Rgba { width, height, .. } = r.thumbs[&0] else {
        panic!("Pixel erwartet");
    };
    assert_eq!((width, height), (132, 66), "Seitenverhältnis bleibt");
    // Drei Anhänge: zusammengefasst zum Aufklappen.
    {
        let mut ui = h.main_ui();
        common::save_snapshot(&h.app, &mut ui, "anhang-zu");
        assert!(ui.find("kaputt.png").is_err());
        ui.find("3 Anhänge").expect("Anzahl");
        ui.find(mail_view::SAVE_ALL).expect("Alle speichern");
        ui.click(selector::id(mail_view::ATTACHMENTS_BUTTON))
            .unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(
                messages[..],
                [Message::Reader(Pane::Preview, ReaderMsg::Files(true))]
            ),
            "{messages:?}"
        );
    }
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Files(true)));
    {
        let mut ui = h.main_ui();
        common::save_snapshot(&h.app, &mut ui, "anhang-liste");
        // ↓ ↓ Enter wählt den zweiten Anhang.
        for key in [Named::ArrowDown, Named::ArrowDown, Named::Enter] {
            ui.tap_key(key);
        }
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            messages.iter().any(|m| matches!(
                m,
                Message::Reader(Pane::Preview, ReaderMsg::OpenAttachment(1))
            )),
            "{messages:?}"
        );
    }
    // Esc klappt zu, die Mail bleibt.
    let main = window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    h.send(Message::Key(
        main,
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    let r = h.app.reader(Pane::Preview).unwrap();
    assert!(!r.files && r.id == id);

    // Zwei Anhänge bleiben nebeneinander.
    let two = id_of(&h.app, uids.attachment);
    h.send(Message::SelectMessage(two));
    h.until("zwei Anhänge", |app| ready(app, Pane::Preview));
    let mut ui = h.main_ui();
    ui.find("notiz.txt").expect("nebeneinander");
    assert!(
        ui.find(selector::id(mail_view::ATTACHMENTS_BUTTON))
            .is_err()
    );
}

#[test]
fn embedded_mail_and_on_demand_body() {
    let (mut h, _server, uids) = setup();
    let forwarded = id_of(&h.app, uids.forwarded);
    h.send(Message::SelectMessage(forwarded));
    h.until("weitergeleitet", |app| ready(app, Pane::Preview));
    h.send(Message::Reader(Pane::Preview, ReaderMsg::ToggleEmbedded(0)));
    let r = h.app.preview.as_ref().unwrap();
    assert!(r.expanded.contains(&0));
    let inner = &r.loaded().unwrap().embedded[0];
    assert!(
        inner
            .iter()
            .any(|b| b.spans.iter().any(|(t, _)| t.contains("Innerer Text.")))
    );

    // Älter als der Vorab-Zeitraum: Inhalt kommt vom Server.
    let old = id_of(&h.app, uids.old);
    assert!(!h.app.list.rows[&old].has_body);
    h.send(Message::SelectMessage(old));
    h.until("vom Server geladen", |app| ready(app, Pane::Preview));
    let text = &h.app.preview.as_ref().unwrap().loaded().unwrap().body;
    assert!(text[0].spans[0].0.contains("Alter Inhalt"));

    // Linkziel in der Statuszeile.
    h.send(Message::Reader(
        Pane::Preview,
        ReaderMsg::Hover(Some("https://example.org/".into())),
    ));
    let mut ui = h.main_ui();
    ui.find("https://example.org/").expect("Statuszeile");
}

#[test]
fn mail_window_follows_list_order() {
    let (mut h, _server, uids) = setup();
    let ids = h.app.list.ids.clone();
    let flowed = id_of(&h.app, uids.flowed);
    h.send(Message::OpenWindow(flowed));
    let window = *h.app.mail_windows.keys().next().unwrap();
    let pane = Pane::Window(window);
    h.until("Fenster", |app| ready(app, pane));
    let current = |app: &Franko| app.mail_windows[&window].reader.id;

    h.send(Message::Reader(pane, ReaderMsg::Next));
    assert_eq!(current(&h.app), ids[2]);
    h.until("nächste geladen", |app| ready(app, pane));
    h.send(Message::Reader(pane, ReaderMsg::Previous));
    h.send(Message::Reader(pane, ReaderMsg::Previous));
    assert_eq!(current(&h.app), ids[0]);
    h.send(Message::Reader(pane, ReaderMsg::Previous));
    assert_eq!(current(&h.app), ids[0], "am Anfang bleibt es");

    // Tastatur im Fenster: ↓ nächste, ↑ vorige.
    h.send(Message::WindowOpened(window, WindowKind::Mail));
    h.send(Message::Key(
        window,
        Key::Named(Named::ArrowDown),
        Modifiers::empty(),
    ));
    assert_eq!(current(&h.app), ids[1]);
    h.send(Message::Key(
        window,
        Key::Named(Named::ArrowUp),
        Modifiers::empty(),
    ));
    assert_eq!(current(&h.app), ids[0]);
    h.until("geladen", |app| ready(app, pane));
    assert!(h.app.title(window).starts_with("Re: Re: Zitate"));
    h.send(Message::WindowClosed(window));
    assert!(h.app.mail_windows.is_empty());
}

#[test]
fn keyboard_sort_and_filters() {
    let (mut h, _server, _uids) = setup();
    let main = window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    let ids = h.app.list.ids.clone();
    let key = |k: Named| Message::Key(main, Key::Named(k), Modifiers::empty());

    // ↓/↑ in der Liste, Enter öffnet ein Fenster.
    h.send(key(Named::ArrowDown));
    assert_eq!(h.app.list.selected, Some(ids[0]));
    h.send(key(Named::ArrowDown));
    h.send(key(Named::ArrowDown));
    assert_eq!(h.app.list.selected, Some(ids[2]));
    h.send(key(Named::ArrowUp));
    assert_eq!(h.app.list.selected, Some(ids[1]));
    assert_eq!(h.app.preview.as_ref().unwrap().id, ids[1]);
    h.send(key(Named::End));
    assert_eq!(h.app.list.selected, Some(ids[4]));
    h.send(key(Named::Enter));
    assert_eq!(h.app.mail_windows.len(), 1);

    // Tab wechselt den Bereich; in der Ordnerleiste wählt ↓ den nächsten Eintrag.
    h.send(key(Named::Tab));
    h.send(key(Named::Tab));
    assert_eq!(h.app.focus, franko_app::app::Area::Folders);
    h.send(key(Named::ArrowDown));
    // Ein Konto: nach seinem Posteingang folgt der nächste Ordner des Kontos.
    assert_eq!(h.app.list_title(), "Entwürfe");
    h.send(key(Named::ArrowUp));
    h.until("Posteingang wieder geladen", |app| {
        app.list.loaded && app.list.ids.len() == 5
    });

    // Sortierung nach Betreff (ohne „Re:“/„Fwd:“, ohne Groß-/Kleinschreibung).
    h.send(Message::SetSort(SortKey::Subject));
    h.until("nach Betreff", |app| {
        app.list.loaded
            && !app.list.loading
            && app.list.ids.iter().all(|id| app.list.rows.contains_key(id))
    });
    assert_eq!(
        subjects(&h.app),
        [
            "Alt",
            "Anhang",
            "Fwd: Die eigentliche Nachricht",
            "Flowed",
            "Re: Re: Zitate"
        ]
    );

    // Schnellfilter über die Oberfläche: „Ungelesen“.
    let clicked = {
        let mut ui = h.main_ui();
        ui.click(main_window::FILTER_UNREAD).unwrap();
        ui.into_messages().collect::<Vec<_>>()
    };
    for m in clicked {
        h.send(m);
    }
    h.until("nur ungelesene", |app| {
        app.list.loaded && !app.list.loading && app.list.ids.len() == 3
    });
    assert!(h.app.list.query.unread);
    h.send(Message::ClearFilters);
    h.until("alle", |app| app.list.loaded && app.list.ids.len() == 5);
}

/// Benchmark (Release): 100 000 Mails im Ordner – Ordnerwechsel aus dem Cache < 100 ms, Scrollen
/// (sichtbare Zeilen nachladen und Ansicht bauen) < 16 ms, Mail anzeigen < 50 ms, als
/// Konversationen (je vier Mails per References verbunden) < 100 ms.
/// `cargo test --release -p franko-app --test reading -- --ignored --nocapture list_100k`
#[test]
#[ignore = "Messung, im Release-Build"]
fn list_100k() {
    use franko_store::{Address, Envelope, FolderInfo, ListQuery, MessageHeader, Store};
    use std::time::Instant;

    let dir = std::env::temp_dir().join(format!("franko-100k-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Arc::new(Store::open(&dir).unwrap());
    let account = franko_core::account::AccountId::from_random([3; 8]);
    store
        .sync_folder_list(
            &account,
            &[FolderInfo {
                name: "INBOX".into(),
                delimiter: Some('/'),
                attributes: vec![],
                special_use: None,
                subscribed: true,
                selectable: true,
            }],
        )
        .unwrap();
    let folder = store.folder_id(&account, "INBOX").unwrap().unwrap();
    let t = now();
    let start = Instant::now();
    for chunk in (1..=100_000u32).collect::<Vec<_>>().chunks(5_000) {
        let headers: Vec<MessageHeader> = chunk
            .iter()
            .map(|uid| MessageHeader {
                uid: *uid,
                modseq: 1,
                flags: if uid.is_multiple_of(3) {
                    vec!["\\Seen".into()]
                } else {
                    vec![]
                },
                internal_date: Some(t - i64::from(*uid) * 60),
                size: 1000 + uid,
                envelope: Envelope {
                    subject: Some(format!("=?UTF-8?Q?Betreff_Nr=2E_{uid}_=C3=A4?=")),
                    from: vec![Address {
                        name: Some(format!("Absender {}", uid % 500)),
                        mailbox: Some("a".into()),
                        host: Some("example.org".into()),
                    }],
                    message_id: Some(format!("<{uid}@bench>")),
                    in_reply_to: (uid % 4 != 1).then(|| format!("<{}@bench>", uid - 1)),
                    ..Envelope::default()
                },
                structure: None,
                references: (uid - (uid - 1) % 4..*uid)
                    .map(|r| format!("{r}@bench"))
                    .collect(),
            })
            .collect();
        store.upsert_headers(folder, &headers).unwrap();
    }
    println!("Kopfdaten schreiben: {:?}", start.elapsed());
    let raw = fixture("attachment");
    store.set_body(folder, 50_000, &raw).unwrap();

    let mut switch = Vec::new();
    for query in [
        ListQuery::default(),
        ListQuery {
            sort: SortKey::From,
            ..ListQuery::default()
        },
        ListQuery {
            sort: SortKey::Subject,
            unread: true,
            ..ListQuery::default()
        },
    ] {
        let start = Instant::now();
        let page = franko_app::reader::load_list(&store, &[folder], query, 0..60).unwrap();
        switch.push(start.elapsed());
        assert!(page.ids.len() >= 66_000);
    }
    println!("Ordnerwechsel: {switch:?}");
    assert!(switch.iter().all(|d| d.as_millis() < 100), "{switch:?}");

    // M06: dieselbe Ansicht als Konversationen (Cache lesen, JWZ, gruppieren).
    let start = Instant::now();
    let page =
        franko_app::reader::load_threaded(&store, &[folder], &[], ListQuery::default(), 0..60)
            .unwrap();
    let threaded = start.elapsed();
    println!("Als Konversationen: {threaded:?}");
    if std::env::var_os("FRANKO_PROFILE").is_some() {
        let t0 = Instant::now();
        let ids = store.message_ids(&[folder], ListQuery::default()).unwrap();
        let t1 = Instant::now();
        let rows = store.thread_marks(&[folder]).unwrap();
        let t2 = Instant::now();
        let (order, _) = franko_app::reader::group(&ids, &rows, &[]);
        let t3 = Instant::now();
        println!(
            "ids {:?} rows {:?} group {:?} ({})",
            t1 - t0,
            t2 - t1,
            t3 - t2,
            order.len()
        );
    }
    assert_eq!(page.ids.len(), 25_000);
    assert_eq!(page.count, 100_000);
    assert!(threaded.as_millis() < 100, "{threaded:?}");

    let page =
        franko_app::reader::load_list(&store, &[folder], ListQuery::default(), 0..60).unwrap();
    let mut state = franko_app::reader::ListState {
        ids: page.ids,
        height: 840.0,
        loaded: true,
        ..Default::default()
    };
    let mut scroll = Vec::new();
    let mut x: u64 = 7;
    for _ in 0..200 {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        state.offset = (x % 100_000) as f32 * 62.0;
        let start = Instant::now();
        let missing = state.missing(62.0);
        let rows = franko_app::reader::load_rows(&store, &missing).unwrap();
        state.add_rows(rows.mails, 62.0);
        scroll.push(start.elapsed());
    }
    scroll.sort();
    let p95 = scroll[scroll.len() * 95 / 100];
    println!("Scrollen (Zeilen nachladen) p95: {p95:?}");
    assert!(p95.as_millis() < 16, "{p95:?}");

    let id = store.message_ids(&[folder], ListQuery::default()).unwrap()[49_999];
    let start = Instant::now();
    let fetched = franko_app::reader::fetch(&store, id, &[], None).unwrap();
    let show = start.elapsed();
    println!("Mail anzeigen: {show:?}");
    assert!(fetched.mail.is_some());
    assert!(show.as_millis() < 50, "{show:?}");
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Einstellungen → Lesen: „Als gelesen markieren“ und „Schrift für Textmails“.
#[test]
fn reading_settings_page() {
    use franko_app::ui::settings_window::{self, Page};
    let app = franko_app::app::Franko::new(franko_app::app::BootConfig {
        tokens: franko_app::theme::Tokens::bundled().unwrap(),
        settings: franko_core::settings::Settings::default(),
        settings_path: None,
        started: std::time::Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: None,
        cache: CacheLocation::Off,
    })
    .unwrap();
    let tokens = franko_app::theme::Tokens::bundled().unwrap();
    let clicks = |page: Page, label: &str| -> Vec<Message> {
        let mut ui = iced_test::Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (760.0, 520.0),
            settings_window::view(app.ui(), &app.settings, page, Default::default()),
        );
        ui.click(label).unwrap();
        ui.into_messages().collect()
    };
    assert!(matches!(
        clicks(Page::Appearance, "Lesen")[..],
        [Message::SettingsPage(Page::Reading)]
    ));
    assert!(matches!(
        clicks(Page::Reading, "Nie automatisch")[..],
        [Message::MarkReadSelected(MarkRead::Never)]
    ));
    assert!(matches!(
        clicks(Page::Reading, "Nach 2 Sekunden")[..],
        [Message::MarkReadSelected(MarkRead::AfterSeconds(2))]
    ));
    assert!(matches!(
        clicks(Page::Reading, "Feste Zeichenbreite")[..],
        [Message::MonospaceSelected(true)]
    ));
}

/// Strg+<Taste> (macOS: Cmd).
fn command(c: &str) -> iced::Event {
    use iced::keyboard::{self, key};
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character(c.into()),
        modified_key: Key::Character(c.into()),
        physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: Modifiers::COMMAND,
        text: None,
        repeat: false,
    })
}

fn press(button: iced::mouse::Button) -> iced::Event {
    iced::Event::Mouse(iced::mouse::Event::ButtonPressed(button))
}

fn release() -> iced::Event {
    iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
        iced::mouse::Button::Left,
    ))
}

fn moved(at: iced::Point) -> iced::Event {
    iced::Event::Mouse(iced::mouse::Event::CursorMoved { position: at })
}

/// Ziehen von `from` nach `to` mit der linken Maustaste.
fn drag(ui: &mut iced_test::Simulator<'_, Message>, from: iced::Point, to: iced::Point) {
    ui.point_at(from);
    ui.simulate([press(iced::mouse::Button::Left)]);
    let mid = iced::Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    for at in [mid, to] {
        ui.point_at(at);
        ui.simulate([moved(at)]);
    }
    ui.simulate([release()]);
}

/// Bereich eines markierbaren Blocks (über seinen Text gefunden).
fn bounds_of(ui: &mut iced_test::Simulator<'_, Message>, text: &str) -> iced::Rectangle {
    ui.find(text)
        .unwrap_or_else(|_| panic!("„{text}“ nicht gefunden"))
        .bounds()
}

/// B11: Ziehen markiert über Blöcke hinweg, Strg+C kopiert, ein Klick ohne Ziehen öffnet weiter
/// den Link, ein Klick daneben hebt die Auswahl auf, Strg+A wirkt nur nach einem Klick hinein,
/// Doppelklick wählt ein Wort.
#[test]
fn mail_text_selects_and_copies() {
    use franko_app::ui::mail_text::MailText;
    use iced::widget::{Space, column};

    const URL: &str = "https://example.org/ziel";
    let a = vec![
        ("Link".to_owned(), Some(URL.to_owned())),
        (" am Anfang".to_owned(), None),
    ];
    let b = vec![("Zweiter Absatz".to_owned(), None)];
    let c = vec![("Dritter Absatz".to_owned(), None)];
    let text = MailText::new(
        16.0,
        iced::Font::DEFAULT,
        iced::Color::BLACK,
        iced::Color::from_rgb8(180, 213, 255),
        Message::Copy,
    )
    .spacing(12.0)
    .links(Message::OpenLink, |_| Message::Noop)
    .on_select(Message::CopyPrimary)
    .linked(&a)
    .linked(&b)
    .linked(&c);
    let view: iced::Element<'_, Message> =
        column![text, Space::new().width(iced::Length::Fill).height(200)].into();
    let tokens = franko_app::theme::Tokens::bundled().unwrap();
    let mut ui =
        iced_test::Simulator::with_size(franko_app::iced_settings(&tokens), (600.0, 400.0), view);
    let first = bounds_of(&mut ui, "Link am Anfang");
    let second = bounds_of(&mut ui, "Zweiter Absatz");
    let third = bounds_of(&mut ui, "Dritter Absatz");
    let y = |r: iced::Rectangle| r.center_y();

    // Klick auf den Link ohne Ziehen: öffnet ihn, markiert nichts.
    let link = iced::Point::new(first.x + 6.0, y(first));
    ui.point_at(link);
    ui.simulate([press(iced::mouse::Button::Left), release()]);

    // Vom Anfang des ersten bis ans Ende des zweiten Blocks ziehen (auch über den Link).
    drag(
        &mut ui,
        iced::Point::new(first.x + 0.5, y(first)),
        iced::Point::new(second.x + second.width - 2.0, y(second)),
    );
    let copied = ui.simulate([command("c")]);
    assert_eq!(copied, [iced::event::Status::Captured]);

    // Klick daneben: Auswahl weg, Strg+C und Strg+A gehen an die App (Liste).
    ui.point_at(iced::Point::new(300.0, 380.0));
    ui.simulate([press(iced::mouse::Button::Left), release()]);
    let ignored = ui.simulate([command("c"), command("a")]);
    assert_eq!(
        ignored,
        [iced::event::Status::Ignored, iced::event::Status::Ignored]
    );

    // Klick hinein, dann Strg+A: alles; Strg+C kopiert es.
    ui.point_at(iced::Point::new(third.x + 60.0, y(third)));
    ui.simulate([press(iced::mouse::Button::Left), release()]);
    let all = ui.simulate([command("a"), command("c")]);
    assert_eq!(
        all,
        [iced::event::Status::Captured, iced::event::Status::Captured]
    );

    // Doppelklick auf „Zweiter“.
    ui.point_at(iced::Point::new(second.x + 20.0, y(second)));
    ui.simulate([
        press(iced::mouse::Button::Left),
        release(),
        press(iced::mouse::Button::Left),
        release(),
    ]);

    let messages: Vec<Message> = ui
        .into_messages()
        .filter(|m| !matches!(m, Message::Noop))
        .collect();
    let both = "Link am Anfang\nZweiter Absatz";
    let everything = "Link am Anfang\nZweiter Absatz\nDritter Absatz";
    let expected = [
        format!("OpenLink({URL:?})"),
        format!("CopyPrimary({both:?})"),
        format!("Copy({both:?})"),
        format!("CopyPrimary({everything:?})"),
        format!("Copy({everything:?})"),
        format!("CopyPrimary({:?})", "Zweiter"),
    ];
    let got: Vec<String> = messages.iter().map(|m| format!("{m:?}")).collect();
    assert_eq!(got, expected);
}

/// B11 in der Vorschau: Zitate werden als schlichter Text kopiert (ohne „> “), ein Rechtsklick
/// auf die Auswahl öffnet „Kopieren“.
#[test]
fn quoted_text_copies_plain_and_context_menu() {
    let (mut h, _server, uids) = setup();
    let quotes = id_of(&h.app, uids.quotes);
    h.send(Message::SelectMessage(quotes));
    h.until("Vorschau", |app| ready(app, Pane::Preview));

    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        let first = bounds_of(&mut ui, "Antwort.");
        let last = bounds_of(&mut ui, "Dritte Ebene");
        drag(
            &mut ui,
            iced::Point::new(first.x + 0.5, first.center_y()),
            iced::Point::new(last.x + last.width - 2.0, last.center_y()),
        );
        common::save_snapshot(&h.app, &mut ui, "lesen-markiert");
        ui.point_at(iced::Point::new(first.x + 20.0, first.center_y()));
        ui.simulate([press(iced::mouse::Button::Right)]);
        ui.into_messages().collect()
    };
    let text = "Antwort.\nErste Ebene\nZweite Ebene\nDritte Ebene";
    let menu = messages
        .iter()
        .find_map(|m| match m {
            Message::TextMenu(Some(menu)) => Some(menu.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("kein Menü: {messages:?}"));
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::CopyPrimary(t) if t == text)),
        "{messages:?}"
    );
    assert_eq!(menu.text, text);
    assert_eq!(menu.part, mail_view::Part::Body);
    h.send(Message::TextMenu(Some(menu)));

    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        common::save_snapshot(&h.app, &mut ui, "lesen-kopieren-menue");
        ui.click(franko_core::i18n::tr(mail_view::COPY))
            .expect("Menü „Kopieren“");
        ui.into_messages().collect()
    };
    assert!(
        matches!(messages.as_slice(), [Message::Copy(t)] if t == text),
        "{messages:?}"
    );
    for m in messages {
        h.send(m);
    }
    assert!(h.app.text_menu.is_none(), "Kopieren schließt das Menü");

    // Eine Taste schließt es auch.
    h.send(Message::TextMenu(Some(mail_view::TextMenu {
        pane: Pane::Preview,
        mail: quotes,
        part: mail_view::Part::Subject,
        at: iced::Point::ORIGIN,
        text: "Re: Re: Zitate".into(),
    })));
    h.send(Message::Key(
        window::Id::unique(),
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert!(h.app.text_menu.is_none());
}
