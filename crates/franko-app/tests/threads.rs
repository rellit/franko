//! M06 in der Oberfläche: Konversationen in der Liste (auf-/zuklappen), eigene Antworten aus
//! Gesendet, Verlauf in der Vorschau, „Gelesen“ auf einer Konversation, neue Antwort per APPEND,
//! Umschalten je Ansicht. Gegen den Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{Harness, PASSWORD, account, app, now, secrets_with};
use franko_app::app::{Franko, Message, ThreadMsg, WindowKind};
use franko_app::folders::Role;
use franko_app::reader::{MailState, Source, ThreadEntry, is_thread};
use franko_app::sync::CacheLocation;
use franko_app::ui::{main_window, settings_window};
use franko_core::settings::MarkRead;
use franko_imap::testing::{MockConfig, MockServer};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::window;

fn mail(from: &str, subject: &str, msgid: &str, references: &[&str], body: &str) -> Vec<u8> {
    let mut head = format!(
        "From: {from}\r\nTo: Tim <tim@example.org>\r\nSubject: {subject}\r\n\
         Date: Mon, 14 Dec 2026 10:00:00 +0100\r\nMessage-ID: <{msgid}>\r\n"
    );
    if let Some(last) = references.last() {
        head.push_str(&format!("In-Reply-To: <{last}>\r\n"));
        let refs: Vec<String> = references.iter().map(|r| format!("<{r}>")).collect();
        // Gefaltet, wie viele Programme es schreiben.
        head.push_str(&format!("References: {}\r\n", refs.join("\r\n ")));
    }
    format!("{head}MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n")
        .into_bytes()
}

const MARKUS: &str = "Markus Brandt <markus@brandt.example>";
const ME_ADDR: &str = "Tim <tim@example.org>";

struct Uids {
    first: u32,
    reply: u32,
    sent: u32,
}

fn setup(mark_read: MarkRead) -> (Harness, MockServer, Uids) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockServer::start(MockConfig::default()));
    let t = now();
    let uids = Uids {
        first: server.append(
            "INBOX",
            &mail(
                MARKUS,
                "Angebot Webseite",
                "a@brandt",
                &[],
                "Anbei das Angebot.",
            ),
            &[],
            t - 3000,
        ),
        // Eigene Antwort, absichtlich ungelesen: Aktionen auf der Konversation dürfen sie nicht
        // anfassen.
        sent: server.append(
            "Gesendet",
            &mail(
                ME_ADDR,
                "Re: Angebot Webseite",
                "s@tim",
                &["a@brandt"],
                "Danke, ich schaue es mir an.",
            ),
            &[],
            t - 2000,
        ),
        reply: server.append(
            "INBOX",
            &mail(
                MARKUS,
                "Re: Angebot Webseite",
                "b@brandt",
                &["a@brandt", "s@tim"],
                "Bleibt es beim Umfang?",
            ),
            &[],
            t - 1000,
        ),
    };
    // Zwei Mails mit gleichem Betreff ohne Bezug: bleiben getrennt.
    for (n, id) in [(1, "r1@x"), (2, "r2@x")] {
        server.append(
            "INBOX",
            &mail(
                "Verwaltung <info@verwaltung.example>",
                "Rechnung",
                id,
                &[],
                "Rechnung",
            ),
            &["\\Seen"],
            t - 600 + n,
        );
    }
    let account = account(server.port);
    let secrets = secrets_with(&account, PASSWORD);
    let mut franko = app(&account, &secrets, CacheLocation::Memory);
    franko.settings.reading.mark_read = mark_read;
    let mut h = Harness::boot(franko, rt);
    h.app.set_clock(franko_app::dates::fixed(t));
    h.until("Konversation mit eigener Antwort", |app| {
        app.list.loaded && thread(app).is_some_and(|e| e.members.len() == 3)
    });
    (h, server, uids)
}

/// Die (einzige) Konversation der Liste.
fn thread(app: &Franko) -> Option<&ThreadEntry> {
    app.list
        .order
        .iter()
        .find(|k| is_thread(**k))
        .and_then(|k| app.list.threads.entries.get(k))
}

fn key_of(app: &Franko) -> i64 {
    thread(app).unwrap().key
}

fn server_seen(server: &MockServer, folder: &str, uid: u32) -> bool {
    server
        .flags(folder, uid)
        .unwrap_or_default()
        .iter()
        .any(|f| f == "\\Seen")
}

/// Kriterium: Eigene Antwort aus „Gesendet“ erscheint im Posteingangs-Thread, wenn die Option an
/// ist, und nicht, wenn sie aus ist. Dazu: gleiche Betreffs ohne Bezug bleiben getrennt.
#[test]
fn own_replies_in_inbox_thread_and_option_off() {
    let (mut h, _server, _uids) = setup(MarkRead::Never);
    let entry = thread(&h.app).unwrap().clone();
    assert_eq!(entry.subject, "Angebot Webseite");
    assert_eq!(entry.participants, ["Markus Brandt", "ich"]);
    assert_eq!(entry.own.len(), 1, "eigene Antwort markiert");
    assert_eq!(entry.unread, 2, "eigene Antwort zählt nicht");
    // Reihenfolge: älteste zuerst; die eigene Antwort in der Mitte.
    assert!(entry.own.contains(&entry.members[1]));
    // Oben: zwei einzelne „Rechnung“ (neuer), dann die Konversation.
    assert_eq!(h.app.list.order.len(), 3, "{:?}", h.app.list.order);
    assert!(!is_thread(h.app.list.order[0]) && !is_thread(h.app.list.order[1]));
    assert_eq!(h.app.list.order[2], entry.key);
    assert_eq!(
        h.app.list.count, 4,
        "eigene Antwort zählt nicht als Mail der Ansicht"
    );
    {
        let mut ui = h.main_ui();
        ui.find("Markus Brandt, ich").expect("Beteiligte");
        ui.find("3").expect("Anzahl");
        ui.find("4 Nachrichten").expect("Zähler");
    }

    h.send(Message::Thread(ThreadMsg::OwnReplies(false)));
    h.until("ohne eigene Antwort", |app| {
        thread(app).is_some_and(|e| e.members.len() == 2 && e.own.is_empty())
    });
    assert_eq!(thread(&h.app).unwrap().participants, ["Markus Brandt"]);
}

/// Auf-/zuklappen per Klick (Pfeil) und mit Pfeil rechts/links; Zeilen darunter einzeilig.
#[test]
fn expand_and_collapse() {
    let (mut h, _server, _uids) = setup(MarkRead::Never);
    let main = window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    let key = key_of(&h.app);
    let members = thread(&h.app).unwrap().members.clone();
    assert_eq!(h.app.list.ids.len(), 3);

    h.send(Message::Thread(ThreadMsg::Toggle(key)));
    assert_eq!(h.app.list.ids.len(), 6);
    assert_eq!(&h.app.list.ids[3..], &members[..]);
    let one = h.app.list.offsets[4] - h.app.list.offsets[3];
    let two = h.app.list.offsets[1] - h.app.list.offsets[0];
    assert!(one < two, "aufgeklappte Mails sind einzeilig");
    h.until("Zeilen geladen", |app| {
        members.iter().all(|id| app.list.rows.contains_key(id))
    });
    {
        let mut ui = h.main_ui();
        ui.find(main_window::SENT_TAG)
            .expect("eigene Antwort markiert");
    }
    h.send(Message::Thread(ThreadMsg::Toggle(key)));
    assert_eq!(h.app.list.ids.len(), 3);

    // Tastatur: Auswahl auf die Konversation, → klappt auf, ↓ in die Mails, ← klappt zu.
    let k = |n: Named| Message::Key(main, Key::Named(n), Modifiers::empty());
    h.send(Message::SelectMessage(key));
    h.send(k(Named::ArrowRight));
    assert!(h.app.list.expanded.contains(&key));
    h.send(k(Named::ArrowDown));
    assert_eq!(h.app.list.selected, Some(members[0]));
    h.send(k(Named::ArrowLeft));
    assert!(!h.app.list.expanded.contains(&key));
    assert_eq!(
        h.app.list.selected,
        Some(key),
        "Auswahl springt auf die Konversation"
    );
    h.send(k(Named::ArrowLeft));
    assert!(!h.app.list.expanded.contains(&key));
}

/// Vorschau einer Konversation: Verlauf untereinander, gelesene eingeklappt, neueste offen.
#[test]
fn preview_shows_the_history() {
    let (mut h, server, uids) = setup(MarkRead::Immediately);
    let key = key_of(&h.app);
    let members = thread(&h.app).unwrap().members.clone();
    h.send(Message::SelectMessage(key));
    assert!(h.app.preview.is_none());
    h.until("Verlauf geladen", |app| {
        app.conversation.as_ref().is_some_and(|c| {
            c.mails
                .values()
                .all(|m| matches!(m.state, MailState::Ready(_)))
        })
    });
    let c = h.app.conversation.as_ref().unwrap();
    // Ungelesene und die neueste offen, die (gelesene) eigene Antwort … ist hier ungelesen, aber
    // eigene Antworten zählen nicht: eingeklappt.
    assert!(c.open.contains(&members[0]), "ungelesen → offen");
    assert!(!c.open.contains(&members[1]), "eigene Antwort eingeklappt");
    assert!(c.open.contains(&members[2]), "neueste offen");
    {
        let mut ui = h.main_ui();
        ui.find("Angebot Webseite").expect("Betreff");
        ui.find("Privat · 3 Nachrichten").expect("Konto und Anzahl");
        ui.find("Bleibt es beim Umfang?")
            .expect("Text der neuesten Mail");
        ui.find("Danke, ich schaue es mir an.")
            .expect("eingeklappte Mail zeigt den Anfang");
    }
    // Sofort als gelesen: die beiden Mails im Posteingang, nicht die eigene Antwort.
    h.eventually("gelesen am Server", |_| {
        server_seen(&server, "INBOX", uids.first) && server_seen(&server, "INBOX", uids.reply)
    });
    assert!(!server_seen(&server, "Gesendet", uids.sent));
    h.until("keine ungelesenen", |app| {
        thread(app).is_some_and(|e| e.unread == 0)
    });

    // Eingeklappte Mail aufklappen und wieder zu.
    h.send(Message::Thread(ThreadMsg::ToggleMail(members[1])));
    assert!(
        h.app
            .conversation
            .as_ref()
            .unwrap()
            .open
            .contains(&members[1])
    );
    h.send(Message::Thread(ThreadMsg::ToggleMail(members[1])));

    // Zum Ansehen (nur mit FRANKO_SNAPSHOT_DIR): aufgeklappte Konversation und Verlauf.
    h.send(Message::Thread(ThreadMsg::Toggle(key)));
    h.until("Zeilen geladen", |app| {
        members.iter().all(|id| app.list.rows.contains_key(id))
    });
    let mut ui = h.main_ui();
    common::save_snapshot(&h.app, &mut ui, "konversation");
}

/// Kriterium: Aktion auf zugeklappter Thread-Zeile (Gelesen) wirkt auf alle Mails des Threads in
/// der Ansicht, nicht auf Mails in Gesendet.
#[test]
fn seen_on_collapsed_thread_spares_sent() {
    let (mut h, server, uids) = setup(MarkRead::Never);
    let key = key_of(&h.app);
    h.send(Message::SelectMessage(key));
    h.send(Message::ToggleSeen);
    h.eventually("gelesen am Server", |_| {
        server_seen(&server, "INBOX", uids.first) && server_seen(&server, "INBOX", uids.reply)
    });
    // Eine Liste, die vor dem Schreiben in den Cache geladen wurde, darf den Stand nicht
    // dauerhaft überschreiben.
    h.until("keine ungelesenen", |app| {
        thread(app).is_some_and(|e| e.unread == 0)
    });
    assert!(
        !server_seen(&server, "Gesendet", uids.sent),
        "Gesendet unberührt"
    );

    // Noch einmal: alle wieder ungelesen – Gesendet weiter unberührt.
    h.send(Message::ToggleSeen);
    h.eventually("ungelesen am Server", |_| {
        !server_seen(&server, "INBOX", uids.first) && !server_seen(&server, "INBOX", uids.reply)
    });
    h.until("zwei ungelesene", |app| {
        thread(app).is_some_and(|e| e.unread == 2)
    });
    assert!(!server_seen(&server, "Gesendet", uids.sent));
}

/// Kriterium: Neue Antwort per APPEND hängt sich in den bestehenden Thread.
#[test]
fn appended_reply_joins_the_thread() {
    let (mut h, server, _uids) = setup(MarkRead::Never);
    let key = key_of(&h.app);
    h.send(Message::SelectMessage(key));
    h.until("Verlauf", |app| app.conversation.is_some());
    server.append(
        "INBOX",
        &mail(
            MARKUS,
            "Re: Angebot Webseite",
            "c@brandt",
            &["a@brandt", "s@tim", "b@brandt"],
            "Noch eine Frage.",
        ),
        &[],
        now(),
    );
    h.until("vier Mails in der Konversation", |app| {
        thread(app).is_some_and(|e| e.members.len() == 4 && e.unread == 3)
    });
    assert_eq!(h.app.list.order.len(), 3, "keine neue Zeile");
    assert_eq!(h.app.list.order[0], key, "Konversation rückt nach oben");
    h.until("Verlauf nachgeführt", |app| {
        app.conversation
            .as_ref()
            .is_some_and(|c| c.entry.members.len() == 4)
    });
}

/// Konversationen je Ansicht abschalten (Kontextmenü) und als Vorgabe (Einstellungen).
#[test]
fn switch_threads_per_view_and_default() {
    let (mut h, _server, _uids) = setup(MarkRead::Never);
    // Mit einem Konto ist dessen Posteingang die Startansicht (kein „Gemeinsam“).
    let inbox = h.app.list.source;
    assert!(matches!(inbox, Source::Role(0, Role::Inbox)), "{inbox:?}");
    h.send(Message::Thread(ThreadMsg::Menu(Some(inbox))));
    {
        let mut ui = h.main_ui();
        ui.find(main_window::MENU_THREADS).expect("Kontextmenü");
    }
    h.send(Message::Thread(ThreadMsg::ToggleSource(inbox)));
    assert!(h.app.folder_menu.is_none());
    assert!(
        h.app
            .settings
            .reading
            .thread_exceptions
            .iter()
            .any(|k| k.ends_with(":rolle:inbox"))
    );
    h.until("einzelne Mails", |app| {
        app.list.loaded
            && app.list.order.len() == 4
            && app.list.order.iter().all(|k| !is_thread(*k))
    });
    assert!(!h.app.threads_on(inbox));

    // Wieder an.
    h.send(Message::Thread(ThreadMsg::ToggleSource(inbox)));
    h.until("Konversation", |app| thread(app).is_some());

    // Vorgabe aus: auch hier aus (keine Ausnahme mehr).
    h.send(Message::Thread(ThreadMsg::Default(false)));
    h.until("einzelne Mails", |app| {
        app.list.loaded && app.list.order.iter().all(|k| !is_thread(*k))
    });
    let tokens = franko_app::theme::Tokens::bundled().unwrap();
    let mut ui = iced_test::Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (760.0, 900.0),
        settings_window::view(
            h.app.ui(),
            &h.app.settings,
            settings_window::Page::Reading,
            Default::default(),
        ),
    );
    ui.find(settings_window::THREADS_DEFAULT)
        .expect("Einstellung sichtbar");
    ui.find(settings_window::OWN_REPLIES)
        .expect("Einstellung sichtbar");
    ui.click(settings_window::OWN_REPLIES).unwrap();
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>()[..],
        [Message::Thread(ThreadMsg::OwnReplies(false))]
    ));
}
