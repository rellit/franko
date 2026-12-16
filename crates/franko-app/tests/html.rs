//! M05 in der Oberfläche: HTML-Fassung, externe Inhalte nach der Bilder-Regel (gezählt am
//! Test-HTTP-Server), Freigaben aus der Hinweisleiste, Spam, `cid:`-Bilder, Umschalter HTML/Text
//! und Linkziel in der Statuszeile. Gegen den Mock-IMAP-Server.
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
