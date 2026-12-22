//! M05 in der Oberfläche: HTML-Fassung, externe Inhalte nach der Bilder-Regel (gezählt am
//! Test-HTTP-Server), Freigaben aus der Hinweisleiste, Spam, `cid:`-Bilder, Umschalter HTML/Text
//! und Linkziel in der Statuszeile, Text markieren und kopieren (B11). Gegen den Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::{Duration, Instant};

use common::{Harness, PASSWORD, account, app, now, secrets_with};
use franko_app::app::{Franko, HtmlMsg, Message, Pane, ReaderMsg, Release, WindowKind};
use franko_app::folders::Role;
use franko_app::reader::{Format, MailState, Source};
use franko_app::sync::CacheLocation;
use franko_app::ui::mail_view;
use franko_core::external::ExternalContent;
use franko_core::settings::Preferred;
use franko_imap::testing::{MockConfig, MockServer};
use franko_net::testing::HttpServer;

const NEWS: &str = "news@laden.example";

/// Farben des Griffs in Widget-Tests.
const GRIP: franko_app::ui::scroll_grip::Colors = franko_app::ui::scroll_grip::Colors {
    grip: iced::Color::BLACK,
    active: iced::Color::BLACK,
};

/// Mail mit Text- und HTML-Fassung.
fn html_mail(subject: &str, from: &str, html: &str) -> Vec<u8> {
    let id: String = subject
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    format!(
        "From: {from}\r\nTo: ich@example.org\r\nSubject: {subject}\r\n\
         Date: Mon, 14 Dec 2026 10:00:00 +0100\r\nMessage-ID: <{id}@test>\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/alternative; boundary=\"grenze\"\r\n\r\n\
         --grenze\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nTextfassung {subject}\r\n\
         --grenze\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n--grenze--\r\n"
    )
    .into_bytes()
}

/// HTML-Mail mit eingebettetem Bild (`multipart/related`).
fn related_mail() -> Vec<u8> {
    // 1×1-PNG, rot.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
    format!(
        "From: Firma <info@firma.example>\r\nTo: ich@example.org\r\nSubject: Mit Logo\r\n\
         Date: Mon, 14 Dec 2026 10:00:00 +0100\r\nMessage-ID: <logo@test>\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=\"rel\"\r\n\r\n\
         --rel\r\nContent-Type: text/html; charset=utf-8\r\n\r\n\
         <p>Hallo</p><img src=\"cid:logo@firma\" width=\"40\" height=\"40\">\r\n\
         --rel\r\nContent-Type: image/png; name=\"logo.png\"\r\nContent-Transfer-Encoding: base64\r\n\
         Content-ID: <logo@firma>\r\nContent-Disposition: inline; filename=\"logo.png\"\r\n\r\n\
         {png}\r\n--rel--\r\n"
    )
    .into_bytes()
}

fn newsletter(http: &HttpServer, n: u32) -> String {
    format!(
        "<body style=\"margin:0\"><a href=\"https://example.org/ziel\" \
         style=\"display:block;height:100px\">Zum Angebot</a>\
         <p>Ausgabe {n}</p><img src=\"{}\" width=\"1\" height=\"1\"></body>",
        http.url(&format!("/pixel/{n}.gif"))
    )
}

struct Setup {
    h: Harness,
    http: HttpServer,
    /// Hält den IMAP-Server am Leben.
    _server: MockServer,
}

fn setup(prepare: impl FnOnce(&MockServer, &HttpServer)) -> Setup {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockServer::start(MockConfig::default()));
    let http = rt.block_on(HttpServer::start());
    server.create_folder("Spam", Some("\\Junk"), true);
    prepare(&server, &http);
    let account = account(server.port);
    let secrets = secrets_with(&account, PASSWORD);
    let app = app(&account, &secrets, CacheLocation::Memory);
    let mut h = Harness::boot(app, rt);
    h.app.set_clock(franko_app::dates::fixed(now()));
    h.until("Posteingang geladen", |app| {
        app.list.loaded
            && !app.list.ids.is_empty()
            && app.list.ids.iter().all(|id| app.list.rows.contains_key(id))
    });
    Setup {
        h,
        http,
        _server: server,
    }
}

fn id_by_subject(app: &Franko, subject: &str) -> i64 {
    app.list
        .ids
        .iter()
        .copied()
        .find(|id| app.list.rows[id].subject_text == subject)
        .unwrap_or_else(|| panic!("keine Mail „{subject}“"))
}

/// Mail in der Vorschau öffnen und warten, bis die HTML-Fassung gelayoutet ist.
fn open(h: &mut Harness, subject: &str) {
    let id = id_by_subject(&h.app, subject);
    h.send(Message::SelectMessage(id));
    h.until("HTML gelayoutet", move |app| {
        app.reader(Pane::Preview).is_some_and(|r| {
            r.id == id && matches!(r.state, MailState::Ready(_)) && r.html.layout.is_some()
        })
    });
}

/// Nachrichten eine Weile abarbeiten (z. B. um sicherzugehen, dass nichts mehr kommt).
fn settle(h: &mut Harness, ms: u64) {
    let end = Instant::now() + Duration::from_millis(ms);
    h.eventually("Ruhe", move |_| Instant::now() >= end);
}

fn blocked(app: &Franko) -> bool {
    app.reader(Pane::Preview).is_some_and(|r| r.html.blocked())
}

fn loaded_external(app: &Franko) -> usize {
    app.reader(Pane::Preview)
        .map_or(0, |r| r.html.fetched.len())
}

fn requests_for(http: &HttpServer, n: u32) -> usize {
    let path = format!("/pixel/{n}.gif");
    http.requests().iter().filter(|r| r.path == path).count()
}

fn three_newsletters(server: &MockServer, http: &HttpServer) {
    let t = now();
    for n in 1..=3 {
        server.append(
            "INBOX",
            &html_mail(
                &format!("Newsletter {n}"),
                &format!("Laden <{NEWS}>"),
                &newsletter(http, n),
            ),
            &[],
            t - i64::from(n) * 100,
        );
    }
}

/// Kriterium: Bei Regel „Nie“ erreicht kein einziger Request den Test-HTTP-Server.
#[test]
fn rule_never_sends_no_request() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(three_newsletters);
    assert_eq!(h.app.settings.reading.external, ExternalContent::Never);
    for n in 1..=3 {
        open(&mut h, &format!("Newsletter {n}"));
        let r = h.app.reader(Pane::Preview).unwrap();
        assert_eq!(r.format, Format::Html, "HTML ist die Vorgabe");
        assert_eq!(
            r.html.layout.as_ref().unwrap().external,
            [http.url(&format!("/pixel/{n}.gif"))],
            "die Engine meldet den externen Inhalt"
        );
        assert!(blocked(&h.app));
    }
    settle(&mut h, 500);
    assert_eq!(http.count(), 0, "kein Request bei „Nie“");
    let mut ui = h.main_ui();
    ui.find(mail_view::BLOCKED).expect("Hinweisleiste");
    ui.find(mail_view::LOAD_ONCE).expect("Einmal laden");
    ui.find(mail_view::ALWAYS_SENDER)
        .expect("Immer für diesen Absender");
    ui.find(mail_view::ALWAYS_DOMAIN)
        .expect("Immer für diese Domain");
}

/// Kriterium: „Einmal laden“ lädt nur für diese Mail; „Immer für diesen Absender“ wirkt auf die
/// nächste Mail desselben Absenders. Dazu: Requests ohne Cookie, Referrer und User-Agent.
#[test]
fn load_once_and_always_for_sender() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(three_newsletters);

    open(&mut h, "Newsletter 1");
    h.send(Message::Html(
        Pane::Preview,
        HtmlMsg::Release(Release::Once),
    ));
    h.until("externer Inhalt geladen", |app| loaded_external(app) == 1);
    h.until("neu gelayoutet", |app| {
        app.reader(Pane::Preview).is_some_and(|r| {
            !r.html.fetching
                && r.html
                    .layout
                    .as_ref()
                    .is_some_and(|l| l.external.is_empty())
        })
    });
    assert!(!blocked(&h.app), "Leiste weg");
    assert_eq!(requests_for(&http, 1), 1);
    assert!(
        h.app.settings.reading.approved.senders.is_empty(),
        "„Einmal laden“ merkt sich nichts"
    );
    for request in http.requests() {
        let head = request.head.to_ascii_lowercase();
        assert!(!head.contains("\ncookie:"), "Cookie gesendet: {head}");
        assert!(!head.contains("\nreferer:"), "Referrer gesendet: {head}");
        assert!(
            !head.contains("\nuser-agent:"),
            "User-Agent gesendet: {head}"
        );
    }

    // Nächste Mail desselben Absenders: wieder blockiert.
    open(&mut h, "Newsletter 2");
    assert!(blocked(&h.app), "„Einmal laden“ gilt nur für die eine Mail");
    settle(&mut h, 300);
    assert_eq!(requests_for(&http, 2), 0);

    // „Immer für diesen Absender“ …
    h.send(Message::Html(
        Pane::Preview,
        HtmlMsg::Release(Release::Sender),
    ));
    h.until("geladen", |app| loaded_external(app) == 1);
    assert_eq!(h.app.settings.reading.approved.senders, [NEWS]);
    assert_eq!(requests_for(&http, 2), 1);

    // … wirkt auf die nächste Mail dieses Absenders, ohne Leiste.
    open(&mut h, "Newsletter 3");
    h.until("automatisch geladen", |app| loaded_external(app) == 1);
    assert_eq!(requests_for(&http, 3), 1);
    h.until("neu gelayoutet", |app| !blocked(app));
    let mut ui = h.main_ui();
    assert!(ui.find(mail_view::BLOCKED).is_err(), "keine Leiste");
}

/// „Immer für diese Domain“ gibt alle Absender der Domain frei; die Freigabe lässt sich in den
/// Einstellungen wieder entfernen.
#[test]
fn always_for_domain_and_removal() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(|server, http| {
        let t = now();
        server.append(
            "INBOX",
            &html_mail("Von Anna", "anna@verein.example", &newsletter(http, 1)),
            &[],
            t - 100,
        );
        server.append(
            "INBOX",
            &html_mail("Von Bernd", "bernd@verein.example", &newsletter(http, 2)),
            &[],
            t - 200,
        );
    });
    open(&mut h, "Von Anna");
    h.send(Message::Html(
        Pane::Preview,
        HtmlMsg::Release(Release::Domain),
    ));
    h.until("geladen", |app| loaded_external(app) == 1);
    assert_eq!(h.app.settings.reading.approved.domains, ["verein.example"]);
    open(&mut h, "Von Bernd");
    h.until("automatisch geladen", |app| loaded_external(app) == 1);
    assert_eq!(requests_for(&http, 2), 1);

    h.send(Message::ApprovalRemoved("verein.example".into()));
    assert!(h.app.settings.reading.approved.domains.is_empty());
    open(&mut h, "Von Anna");
    assert!(blocked(&h.app), "nach dem Entfernen wieder blockiert");
}

/// Im Spam wird nie automatisch geladen – auch nicht bei Regel „Immer“ oder freigegebenem
/// Absender.
#[test]
fn spam_never_loads_automatically() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(|server, http| {
        server.append(
            "Spam",
            &html_mail("Gewinn", &format!("Laden <{NEWS}>"), &newsletter(http, 1)),
            &[],
            now() - 100,
        );
        server.append(
            "INBOX",
            &html_mail("Normal", "jemand@anders.example", &newsletter(http, 2)),
            &[],
            now() - 100,
        );
    });
    h.app.settings.reading.external = ExternalContent::Always;
    h.app.settings.reading.approved.add_sender(NEWS);

    // Im Posteingang lädt „Immer“ automatisch.
    open(&mut h, "Normal");
    h.until("automatisch geladen", |app| loaded_external(app) == 1);
    assert_eq!(requests_for(&http, 2), 1);

    h.send(Message::SelectSource(Source::Shared(Role::Junk)));
    h.until("Spam geladen", |app| {
        app.list.loaded
            && app.list.ids.len() == 1
            && app.list.ids.iter().all(|id| app.list.rows.contains_key(id))
    });
    open(&mut h, "Gewinn");
    assert!(blocked(&h.app), "Spam: Leiste statt Laden");
    settle(&mut h, 500);
    assert_eq!(requests_for(&http, 1), 0, "kein Request aus dem Spam");

    // Von Hand geht es.
    h.send(Message::Html(
        Pane::Preview,
        HtmlMsg::Release(Release::Once),
    ));
    h.until("geladen", |app| loaded_external(app) == 1);
    assert_eq!(requests_for(&http, 1), 1);
}

/// „Vertrauenswürdige Absender“: Adressen, an die man selbst geschrieben hat.
#[test]
fn trusted_senders_include_people_you_wrote_to() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(|server, http| {
        let t = now();
        server.append(
            "Gesendet",
            b"From: ich@example.org\r\nTo: Freundin <freundin@example.net>\r\n\
              Subject: Hallo\r\nDate: Mon, 14 Dec 2026 09:00:00 +0100\r\n\r\nHallo!\r\n",
            &["\\Seen"],
            t - 1000,
        );
        server.append(
            "INBOX",
            &html_mail("Antwort", "freundin@example.net", &newsletter(http, 1)),
            &[],
            t - 100,
        );
        server.append(
            "INBOX",
            &html_mail("Fremd", "fremd@example.net", &newsletter(http, 2)),
            &[],
            t - 200,
        );
    });
    h.app.settings.reading.external = ExternalContent::TrustedSenders;
    // Gesendet muss im Cache sein, bevor die Antwort geöffnet wird.
    h.send(Message::SelectSource(Source::Shared(Role::Sent)));
    h.until("Gesendet geladen", |app| {
        app.list.loaded && app.list.ids.len() == 1
    });
    h.send(Message::SelectSource(Source::Shared(Role::Inbox)));
    h.until("Posteingang", |app| {
        app.list.loaded
            && app.list.ids.len() == 2
            && app.list.ids.iter().all(|id| app.list.rows.contains_key(id))
    });

    open(&mut h, "Antwort");
    h.until("automatisch geladen", |app| loaded_external(app) == 1);
    open(&mut h, "Fremd");
    assert!(blocked(&h.app));
    settle(&mut h, 300);
    assert_eq!(requests_for(&http, 2), 0);
}

/// `cid:`-Bilder kommen aus der Mail (kein Netz, keine Leiste) und stehen in der HTML-Fassung
/// nicht noch einmal als Anhang.
#[test]
fn cid_images_without_network() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(|server, _| {
        server.append("INBOX", &related_mail(), &[], now() - 100);
    });
    open(&mut h, "Mit Logo");
    let r = h.app.reader(Pane::Preview).unwrap();
    assert!(r.html.layout.as_ref().unwrap().external.is_empty());
    assert!(!r.html.blocked());
    assert!(r.loaded().unwrap().is_embedded_image(0));
    h.until("Kachel gezeichnet", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.html.tiles.contains_key(&0))
    });
    let mut ui = h.main_ui();
    assert!(
        ui.find("logo.png").is_err(),
        "eingebettetes Bild nicht als Anhang"
    );
    drop(ui);

    // In der Textfassung ist es ein normaler Anhang.
    h.send(Message::Html(Pane::Preview, HtmlMsg::Format(Format::Text)));
    let mut ui = h.main_ui();
    ui.find("logo.png").expect("Anhang in der Textfassung");
    assert_eq!(http.count(), 0);
}

/// „Als Text anzeigen“ im „…“-Menü des Mailkopfs; Vorgabe in den Einstellungen; Linkziel in
/// der Statuszeile.
#[test]
fn html_text_toggle_preference_and_link_target() {
    let Setup {
        mut h,
        http,
        _server,
    } = setup(three_newsletters);
    open(&mut h, "Newsletter 1");

    // Zeiger über dem Link (oberste 100 px): Ziel in der Statuszeile.
    h.send(Message::Html(
        Pane::Preview,
        HtmlMsg::Pointer(Some(iced::Point::new(20.0, 20.0))),
    ));
    h.until("Linkziel", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.hover.as_deref() == Some("https://example.org/ziel"))
    });
    {
        let mut ui = h.main_ui();
        ui.find("https://example.org/ziel").expect("Statuszeile");
        // Im Kopf stehen keine Umschalter mehr, nur das unauffällige „…“.
        assert!(ui.find(mail_view::SHOW_TEXT).is_err(), "Menü zu");
    }
    h.send(Message::Html(Pane::Preview, HtmlMsg::Pointer(None)));
    assert_eq!(h.app.reader(Pane::Preview).unwrap().hover, None);

    // Ein Klick auf „…“ öffnet das Menü.
    let menu = iced::widget::Id::from(mail_view::menu_id(Pane::Preview));
    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        ui.click(menu.clone()).expect("„…“ im Kopf");
        ui.into_messages().collect()
    };
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Reader(Pane::Preview, ReaderMsg::Menu(true))]
        ),
        "{messages:?}"
    );
    for m in messages {
        h.send(m);
    }
    assert!(h.app.reader(Pane::Preview).unwrap().menu);
    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        ui.find(mail_view::SHOW_DETAILS).expect("Details");
        ui.find(mail_view::SHOW_SOURCE).expect("Quelltext");
        ui.find(mail_view::OPEN_IN_WINDOW).expect("Eigenes Fenster");
        ui.click(mail_view::SHOW_TEXT).expect("Als Text anzeigen");
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
    let r = h.app.reader(Pane::Preview).unwrap();
    assert_eq!(r.format, Format::Text);
    assert!(!r.menu, "die Wahl schließt das Menü");

    // Esc schließt es auch, ohne sonst etwas zu tun.
    let main = iced::window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Menu(true)));
    {
        let mut ui = h.main_ui();
        ui.find(mail_view::SHOW_HTML)
            .expect("jetzt „Als HTML anzeigen“");
    }
    h.send(Message::Key(
        main,
        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
        iced::keyboard::Modifiers::empty(),
    ));
    assert!(!h.app.reader(Pane::Preview).unwrap().menu);
    assert!(h.app.list.selected.is_some(), "Auswahl bleibt");
    {
        let mut ui = h.main_ui();
        ui.find("Textfassung Newsletter 1").expect("Textfassung");
        assert!(
            ui.find(mail_view::BLOCKED).is_err(),
            "keine Leiste in der Textfassung"
        );
    }

    // Vorgabe „Nur Text“ gilt für die nächste Mail.
    h.send(Message::PreferSelected(Preferred::Text));
    let id = id_by_subject(&h.app, "Newsletter 2");
    h.send(Message::SelectMessage(id));
    h.until("Mail geladen", move |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.id == id && matches!(r.state, MailState::Ready(_)))
    });
    assert_eq!(h.app.reader(Pane::Preview).unwrap().format, Format::Text);
    // Zurück auf HTML für diese Mail.
    h.send(Message::Html(Pane::Preview, HtmlMsg::Format(Format::Html)));
    h.until("HTML gelayoutet", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.format == Format::Html && r.html.layout.is_some())
    });
    settle(&mut h, 200);
    assert_eq!(http.count(), 0);
}

/// Bild der Vorschau mit einer Newsletter-Mail aus dem Korpus (blockierte externe Inhalte) –
/// nur mit `FRANKO_SNAPSHOT_DIR`, zum Ansehen.
#[test]
fn preview_snapshot_with_corpus_newsletter() {
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/html");
    let html = std::fs::read_to_string(dir.join("15-hintergrundbilder-externe.html")).unwrap();
    let Setup {
        mut h,
        http,
        _server,
    } = setup(|server, _| {
        server.append(
            "INBOX",
            &html_mail("Herbstangebote", "Laden <news@laden.example>", &html),
            &[],
            now() - 100,
        );
    });
    open(&mut h, "Herbstangebote");
    assert!(blocked(&h.app));
    h.until("Kacheln gezeichnet", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.html.tiles.contains_key(&0) && r.html.pending.is_empty())
    });
    let mut ui = h.main_ui();
    ui.find(mail_view::BLOCKED).expect("Hinweisleiste");
    common::save_snapshot(&h.app, &mut ui, "html-vorschau");
    assert_eq!(http.count(), 0);
}

/// Lange HTML-Mail: mehrere Kacheln hoch.
fn long_mail(server: &MockServer, _: &HttpServer) {
    server.append(
        "INBOX",
        &html_mail(
            "Lang",
            "Laden <news@laden.example>",
            "<body style=\"margin:0\"><div style=\"height:2400px;background:#eeeeee\">Anfang</div>\
             <p>Ende</p></body>",
        ),
        &[],
        now() - 100,
    );
}

/// Zeichnet ein Fenster wie beim echten Bild (mit `RedrawRequested`) und liefert, was die
/// Widgets dabei melden.
fn redraw(app: &Franko, window: iced::window::Id, size: (f32, f32)) -> Vec<Message> {
    let tokens = franko_app::theme::Tokens::bundled().unwrap();
    let mut ui =
        iced_test::Simulator::with_size(franko_app::iced_settings(&tokens), size, app.view(window));
    ui.snapshot(&app.ui().p.iced_theme()).unwrap();
    ui.into_messages().collect()
}

/// Meldungen der Vorschau im Hauptfenster (Breite, sichtbare Kacheln).
fn preview_reports(messages: &[Message]) -> usize {
    messages
        .iter()
        .filter(|m| {
            matches!(
                m,
                Message::Html(Pane::Preview, HtmlMsg::Width(_) | HtmlMsg::Visible(_, _))
            )
        })
        .count()
}

/// Layoutbreite und sichtbarer Bereich der Vorschau.
fn preview_state(app: &Franko) -> (f32, Option<(u32, u32)>) {
    let r = app.reader(Pane::Preview).unwrap();
    (r.html.layout.as_ref().unwrap().width, r.html.range)
}

/// Hauptfenster zeichnen und die Meldungen der Vorschau abarbeiten, bis sie in ihrer Breite
/// gelayoutet ist, alle sichtbaren Kacheln da sind und sie nichts mehr meldet.
fn show_main(h: &mut Harness, main: iced::window::Id) {
    for _ in 0..10 {
        h.until("Vorschau gelayoutet und gekachelt", |app| {
            app.reader(Pane::Preview).is_some_and(|r| {
                let html = &r.html;
                let Some(layout) = html.layout.as_ref() else {
                    return false;
                };
                let laid = html.width.is_none_or(|w| (layout.width - w).abs() < 0.5);
                let (first, last) = html.range.unwrap_or((0, 1));
                let last = last.min(layout.tiles().saturating_sub(1));
                laid && html.pending.is_empty()
                    && (first..=last).all(|i| html.tiles.contains_key(&i))
            })
        });
        let messages = redraw(&h.app, main, (1440.0, 900.0));
        if preview_reports(&messages) == 0 {
            return;
        }
        for m in messages {
            h.send(m);
        }
    }
    panic!("die Vorschau kommt nicht zur Ruhe");
}

/// B6: Ein neues Fenster (hier die Einstellungen) zeichnet von Anfang an seinen eigenen Inhalt,
/// auch bevor sein Öffnen gemeldet ist. Früher zeichnete es bis dahin die Hauptansicht; deren
/// zweite Vorschau meldete ihre schmale Breite und nur die erste Kachel, und die HTML-Mail im
/// Hauptfenster blieb als schmaler, abgeschnittener Streifen stehen.
#[test]
fn opening_a_window_leaves_the_preview_alone() {
    let Setup {
        mut h,
        http: _http,
        _server,
    } = setup(long_mail);
    let main = iced::window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    open(&mut h, "Lang");
    show_main(&mut h, main);
    let before = preview_state(&h.app);
    assert!(
        before.1.is_some_and(|(_, last)| last >= 1),
        "mehr als eine Kachel sichtbar: {before:?}"
    );

    h.send(Message::OpenSettings);
    let settings = h
        .app
        .opening_window(WindowKind::Settings)
        .expect("Einstellungen gehen auf");
    assert_eq!(h.app.window_kind(settings), Some(WindowKind::Settings));
    let messages = redraw(&h.app, settings, (1000.0, 700.0));
    assert_eq!(
        preview_reports(&messages),
        0,
        "das neue Fenster meldet nichts für die Vorschau"
    );
    for m in messages {
        h.send(m);
    }
    settle(&mut h, 200);
    assert_eq!(preview_state(&h.app), before, "Vorschau unverändert");

    // Gemeldet: Die Einstellungen sind ein ganz normales Fenster.
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    assert_eq!(h.app.opening_window(WindowKind::Settings), None);
    assert_eq!(h.app.window_kind(settings), Some(WindowKind::Settings));

    // Ein Fenster, das Franko nicht kennt, zeichnet nichts.
    let unknown = redraw(&h.app, iced::window::Id::unique(), (1000.0, 700.0));
    assert_eq!(preview_reports(&unknown), 0);
}

/// B6, Absicherung: Kommt doch einmal eine fremde Meldung für die Vorschau (schmale Breite, nur
/// die erste Kachel), holt sich die Vorschau beim nächsten Bild Breite und Kacheln zurück.
#[test]
fn preview_heals_after_a_foreign_report() {
    let Setup {
        mut h,
        http: _http,
        _server,
    } = setup(long_mail);
    let main = iced::window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    open(&mut h, "Lang");
    show_main(&mut h, main);
    let before = preview_state(&h.app);

    h.send(Message::Html(Pane::Preview, HtmlMsg::Width(171.0)));
    h.send(Message::Html(Pane::Preview, HtmlMsg::Visible(0, 0)));
    h.until("schmal gelayoutet", |app| {
        app.reader(Pane::Preview)
            .and_then(|r| r.html.layout.as_ref())
            .is_some_and(|l| (l.width - 171.0).abs() < 0.5)
    });

    show_main(&mut h, main);
    assert_eq!(preview_state(&h.app), before, "Breite und Bereich zurück");
}

/// Wie viele Bildpunkte einer Kachel die Markierungsfarbe von Blitz haben.
fn highlighted(app: &Franko) -> usize {
    let Some(iced::widget::image::Handle::Rgba { pixels, .. }) =
        app.reader(Pane::Preview).and_then(|r| r.html.tiles.get(&0))
    else {
        return 0;
    };
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[0].abs_diff(180) < 6 && px[1].abs_diff(213) < 6 && px[2].abs_diff(255) < 6)
        .count()
}

fn tiles_settled(app: &Franko) -> bool {
    app.reader(Pane::Preview).is_some_and(|r| {
        r.html.tiles.contains_key(&0)
            && r.html.pending.is_empty()
            && r.html.dirty.is_empty()
            && !r.html.select_busy
            && r.html.select_queue.is_empty()
    })
}

fn pick(h: &mut Harness, pick: franko_app::ui::html_view::Pick) {
    h.send(Message::Html(Pane::Preview, HtmlMsg::Pick(pick)));
}

/// B11: Text der HTML-Fassung markieren – Auswahl im Render-Thread, betroffene Kachel neu
/// gezeichnet, Menü „Kopieren“ mit dem markierten Text, Aufheben.
#[test]
fn html_text_selection() {
    use franko_app::ui::html_view::Pick;
    use franko_html::Select;

    let Setup {
        mut h,
        http: _http,
        _server,
    } = setup(three_newsletters);
    open(&mut h, "Newsletter 1");
    h.until("Kachel", tiles_settled);
    assert_eq!(highlighted(&h.app), 0, "noch nichts markiert");

    // Doppelklick auf „Zum“ (der Link oben).
    pick(&mut h, Pick::Select(Select::Word(12.0, 8.0)));
    pick(&mut h, Pick::Done);
    h.until("Auswahl", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.html.selected.as_deref() == Some("Zum"))
    });
    h.until("Kachel neu gezeichnet", tiles_settled);
    assert!(highlighted(&h.app) > 20, "Markierung in der Kachel");

    // Ziehen: viele Erweiterungen, nur die letzte zählt; alles bis ans Ende.
    pick(&mut h, Pick::Select(Select::Start(1.0, 8.0)));
    for y in [20.0, 60.0, 90.0, 130.0, 400.0] {
        pick(&mut h, Pick::Select(Select::Extend(300.0, y)));
    }
    pick(&mut h, Pick::Done);
    h.until("Auswahl über beide Absätze", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| !r.html.select_busy && r.html.select_queue.is_empty())
    });
    assert_eq!(
        h.app
            .reader(Pane::Preview)
            .unwrap()
            .html
            .selected
            .as_deref(),
        Some("Zum Angebot\nAusgabe 1")
    );

    // Rechtsklick: Menü „Kopieren“ mit dem Text; ein Klick darauf kopiert.
    pick(&mut h, Pick::Menu(iced::Point::new(40.0, 10.0)));
    let menu = h.app.text_menu.clone().expect("Menü");
    assert_eq!(menu.part, mail_view::Part::Html);
    assert_eq!(menu.text, "Zum Angebot\nAusgabe 1");
    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        ui.click(franko_core::i18n::tr(mail_view::COPY))
            .expect("Menü „Kopieren“");
        ui.into_messages()
            .filter(|m| {
                !matches!(
                    m,
                    Message::Html(Pane::Preview, HtmlMsg::Width(_) | HtmlMsg::Visible(_, _))
                )
            })
            .collect()
    };
    assert!(
        matches!(messages.as_slice(), [Message::Copy(t)] if t == "Zum Angebot\nAusgabe 1"),
        "{messages:?}"
    );
    for m in messages {
        h.send(m);
    }
    assert!(h.app.text_menu.is_none());

    // Klick daneben hebt auf; die Kachel ist wieder ohne Markierung.
    pick(&mut h, Pick::Select(Select::Clear));
    h.until("aufgehoben", |app| {
        tiles_settled(app)
            && app
                .reader(Pane::Preview)
                .is_some_and(|r| r.html.selected.is_none())
    });
    assert_eq!(highlighted(&h.app), 0);
}

/// B11: Die HTML-Anzeige meldet Gesten der Textauswahl.
#[test]
fn html_view_reports_selection_gestures() {
    use franko_app::ui::html_view::{HtmlView, Known, Pick};
    use franko_html::Select;
    use iced::widget::{Space, column};

    let tiles = std::collections::BTreeMap::new();
    let gestures = |selected: bool, events: &dyn Fn(&mut iced_test::Simulator<'_, Message>)| {
        let view = HtmlView::new(
            300.0,
            400.0,
            1,
            Known {
                width: Some(400.0),
                range: Some((0, 0)),
            },
            &tiles,
            false,
            selected,
            iced::Color::WHITE,
            iced::Color::BLACK,
            GRIP,
            |w| Message::Html(Pane::Preview, HtmlMsg::Width(w)),
            |a, b| Message::Html(Pane::Preview, HtmlMsg::Visible(a, b)),
            |at| Message::Html(Pane::Preview, HtmlMsg::Pointer(at)),
            |at| Message::Html(Pane::Preview, HtmlMsg::Click(at)),
            |pick| Message::Html(Pane::Preview, HtmlMsg::Pick(pick)),
        );
        let view: iced::Element<'_, Message> =
            column![view, Space::new().width(iced::Length::Fill).height(100)].into();
        let tokens = franko_app::theme::Tokens::bundled().unwrap();
        let mut ui = iced_test::Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (400.0, 400.0),
            view,
        );
        events(&mut ui);
        ui.into_messages()
            .filter_map(|m| match m {
                Message::Html(_, HtmlMsg::Pick(p)) => Some(p),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let at = |ui: &mut iced_test::Simulator<'_, Message>, x: f32, y: f32| {
        let p = iced::Point::new(x, y);
        ui.point_at(p);
        p
    };
    let mouse = |e| iced::Event::Mouse(e);
    let left = iced::mouse::Button::Left;
    let command = |c: &str| {
        use iced::keyboard::{self, key};
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Character(c.into()),
            modified_key: keyboard::Key::Character(c.into()),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::COMMAND,
            text: None,
            repeat: false,
        })
    };

    // Ziehen, auch über den Rand hinaus (an den Rand des Dokuments geklemmt), Strg+C.
    let picks = gestures(false, &|ui| {
        at(ui, 10.0, 10.0);
        ui.simulate([mouse(iced::mouse::Event::ButtonPressed(left))]);
        let p = at(ui, 120.0, 40.0);
        ui.simulate([mouse(iced::mouse::Event::CursorMoved { position: p })]);
        let p = at(ui, 500.0, 380.0);
        ui.simulate([mouse(iced::mouse::Event::CursorMoved { position: p })]);
        ui.simulate([mouse(iced::mouse::Event::ButtonReleased(left))]);
    });
    assert_eq!(
        picks,
        [
            Pick::Select(Select::Start(10.0, 10.0)),
            Pick::Select(Select::Extend(120.0, 40.0)),
            Pick::Select(Select::Extend(400.0, 300.0)),
            Pick::Done,
        ]
    );

    // Mit Auswahl: Strg+C, Rechtsklick, Klick daneben hebt auf; Doppelklick wählt ein Wort.
    let picks = gestures(true, &|ui| {
        at(ui, 50.0, 50.0);
        ui.simulate([mouse(iced::mouse::Event::ButtonPressed(left))]);
        ui.simulate([mouse(iced::mouse::Event::ButtonReleased(left))]);
        ui.simulate([command("c"), command("a")]);
        at(ui, 60.0, 70.0);
        ui.simulate([mouse(iced::mouse::Event::ButtonPressed(
            iced::mouse::Button::Right,
        ))]);
        at(ui, 200.0, 350.0);
        ui.simulate([mouse(iced::mouse::Event::ButtonPressed(left))]);
        ui.simulate([mouse(iced::mouse::Event::ButtonReleased(left))]);
        at(ui, 100.0, 100.0);
        ui.simulate([
            mouse(iced::mouse::Event::ButtonPressed(left)),
            mouse(iced::mouse::Event::ButtonReleased(left)),
            mouse(iced::mouse::Event::ButtonPressed(left)),
            mouse(iced::mouse::Event::ButtonReleased(left)),
        ]);
    });
    assert_eq!(
        picks,
        [
            Pick::Select(Select::Start(50.0, 50.0)),
            Pick::Done,
            Pick::Copy,
            Pick::Select(Select::All),
            Pick::Menu(iced::Point::new(60.0, 70.0)),
            Pick::Select(Select::Clear),
            Pick::Select(Select::Start(100.0, 100.0)),
            Pick::Done,
            Pick::Select(Select::Word(100.0, 100.0)),
            Pick::Done,
        ]
    );
}

/// Breiter als die Anzeige: Die HTML-Anzeige scrollt waagerecht – Griff ziehen, wischen.
/// Gemeldet werden Punkte im Dokument; als Breite fürs Layout meldet sie ihre eigene.
#[test]
fn html_view_scrolls_sideways() {
    use franko_app::ui::html_view::{BAR, HtmlView, Known, Pick};
    use franko_html::Select;
    use iced::widget::{Space, column};

    let tiles = std::collections::BTreeMap::new();
    let run = |events: &dyn Fn(&mut iced_test::Simulator<'_, Message>)| {
        let view = HtmlView::new(
            300.0,
            700.0,
            1,
            Known::default(),
            &tiles,
            false,
            false,
            iced::Color::WHITE,
            iced::Color::BLACK,
            GRIP,
            |w| Message::Html(Pane::Preview, HtmlMsg::Width(w)),
            |a, b| Message::Html(Pane::Preview, HtmlMsg::Visible(a, b)),
            |at| Message::Html(Pane::Preview, HtmlMsg::Pointer(at)),
            |at| Message::Html(Pane::Preview, HtmlMsg::Click(at)),
            |pick| Message::Html(Pane::Preview, HtmlMsg::Pick(pick)),
        );
        let view: iced::Element<'_, Message> =
            column![view, Space::new().width(iced::Length::Fill).height(100)].into();
        let tokens = franko_app::theme::Tokens::bundled().unwrap();
        let mut ui = iced_test::Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (400.0, 450.0),
            view,
        );
        events(&mut ui);
        let mut widths = Vec::new();
        let mut picks = Vec::new();
        for m in ui.into_messages() {
            match m {
                Message::Html(_, HtmlMsg::Width(w)) => widths.push(w),
                Message::Html(_, HtmlMsg::Pick(p)) => picks.push(p),
                _ => {}
            }
        }
        (widths, picks)
    };
    let at = |ui: &mut iced_test::Simulator<'_, Message>, x: f32, y: f32| {
        let p = iced::Point::new(x, y);
        ui.point_at(p);
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: p,
        })]);
    };
    let mouse = |e| iced::Event::Mouse(e);
    let left = iced::mouse::Button::Left;
    let click = |ui: &mut iced_test::Simulator<'_, Message>, x: f32, y: f32| {
        at(ui, x, y);
        ui.simulate([
            mouse(iced::mouse::Event::ButtonPressed(left)),
            mouse(iced::mouse::Event::ButtonReleased(left)),
        ]);
    };
    // Die Leiste liegt unter dem Dokument (300 hoch); ihr Griff ist 400 · 400/700 breit.
    let bar = 300.0 + BAR / 2.0;

    // Griff von links bis ganz nach rechts ziehen: 300 px verschoben. Das Ziehen an der Leiste
    // markiert nichts; danach markiert ein Klick dort, wo er im Dokument liegt.
    let (widths, picks) = run(&|ui| {
        ui.simulate([iced::Event::Window(iced::window::Event::RedrawRequested(
            iced::time::Instant::now(),
        ))]);
        at(ui, 100.0, bar);
        ui.simulate([mouse(iced::mouse::Event::ButtonPressed(left))]);
        at(ui, 390.0, bar);
        ui.simulate([mouse(iced::mouse::Event::ButtonReleased(left))]);
        click(ui, 10.0, 10.0);
    });
    assert_eq!(widths, [400.0], "Layout in der Breite der Anzeige");
    assert_eq!(
        picks,
        [Pick::Select(Select::Start(310.0, 10.0)), Pick::Done],
        "Leiste markiert nichts"
    );

    // Waagerecht wischen (60 px nach rechts), dann über den rechten Rand hinaus markieren: an
    // den Rand des Dokuments geklemmt.
    let (_, picks) = run(&|ui| {
        at(ui, 200.0, 100.0);
        ui.simulate([mouse(iced::mouse::Event::WheelScrolled {
            delta: iced::mouse::ScrollDelta::Pixels { x: -60.0, y: 0.0 },
        })]);
        click(ui, 10.0, 10.0);
        at(ui, 20.0, 20.0);
        ui.simulate([mouse(iced::mouse::Event::ButtonPressed(left))]);
        at(ui, 1000.0, 40.0);
        ui.simulate([mouse(iced::mouse::Event::ButtonReleased(left))]);
    });
    assert_eq!(
        picks,
        [
            Pick::Select(Select::Start(70.0, 10.0)),
            Pick::Done,
            Pick::Select(Select::Start(80.0, 20.0)),
            Pick::Select(Select::Extend(700.0, 40.0)),
            Pick::Done,
        ]
    );
}
