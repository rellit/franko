//! M09 in der Oberfläche: Suchfeld, Treffer statt der Liste, Bereich und Chips, Treffer der
//! Server-Suche (gekennzeichnet), Hervorhebung, Esc stellt die vorige Liste samt Auswahl her.
//! Gegen zwei Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use common::{Harness, PASSWORD, account, now, save_snapshot, secrets_with};
use franko_app::app::{
    ActionMsg, BootConfig, DragMsg, Franko, Message, Period, Scope, SearchMsg, WindowKind,
};
use franko_app::reader::{Filter, MailState, Source};
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_app::ui::main_window;
use franko_core::account::{AccountId, Protocol};
use franko_core::keys::Command;
use franko_core::secret::Secret;
use franko_core::settings::Settings;
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use franko_secrets::{SecretKey, SecretStore};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::window;

struct Setup {
    h: Harness,
    main: window::Id,
    _a: MockServer,
    _b: MockServer,
}

/// Konto A: vier Mails im Posteingang (eine alt, Inhalt nicht im Cache), eine im Archiv;
/// Konto B „Projekte“: eine Mail.
fn setup() -> Setup {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let a = rt.block_on(MockServer::start(MockConfig::default()));
    let b = rt.block_on(MockServer::start(MockConfig {
        esearch: true,
        ..MockConfig::default()
    }));
    let t = now();
    for (server, folder, subject, from, body, flags, age) in [
        (
            &a,
            "INBOX",
            "Rechnung März",
            "Anna <anna@example.org>",
            "Die Größe passt.",
            &[][..],
            100,
        ),
        (
            &a,
            "INBOX",
            "Angebot",
            "Bernd <bernd@example.org>",
            "Die Rechnung kommt anbei.",
            &["\\Seen"][..],
            200,
        ),
        (
            &a,
            "INBOX",
            "Urlaub",
            "Carla <carla@example.org>",
            "Bin weg.",
            &["\\Seen"][..],
            300,
        ),
        (
            &a,
            "INBOX",
            "Altes Protokoll",
            "Dieter <dieter@example.org>",
            "Projektgeheimnis aus Zürich",
            &["\\Seen"][..],
            400 * 86_400,
        ),
        (
            &a,
            "Archiv",
            "Rechnung Archiv",
            "Anna <anna@example.org>",
            "Abgelegt.",
            &["\\Seen"][..],
            500,
        ),
        (
            &b,
            "INBOX",
            "Rechnung B",
            "Eva <eva@example.org>",
            "Von Projekte.",
            &[][..],
            50,
        ),
    ] {
        server.append(folder, &sample_mail(subject, from, body), flags, t - age);
    }
    let first = account(a.port);
    let mut second = account(b.port);
    second.id = AccountId::from_random([4; 8]);
    second.display_name = "Projekte".into();
    second.color = 1;
    let secrets = secrets_with(&first, PASSWORD);
    secrets
        .set(
            &SecretKey::new(second.id.clone(), Protocol::Imap),
            "Projekte",
            &Secret::new(PASSWORD),
        )
        .unwrap();
    let mut settings = Settings::default();
    settings.upsert_account(first);
    settings.upsert_account(second);
    let franko = Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: None,
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: Some(Arc::<franko_secrets::MemoryStore>::clone(&secrets)),
        cache: CacheLocation::Memory,
    })
    .unwrap();
    let mut h = Harness::boot(franko, rt);
    h.app.set_clock(franko_app::dates::fixed(t));
    let main = window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    h.until(
        "fünf Mails im gemeinsamen Posteingang, alles indexiert",
        |app| subjects(app).len() == 5 && app.folders.len() == 2 && !app.indexing,
    );
    Setup {
        h,
        main,
        _a: a,
        _b: b,
    }
}

fn subjects(app: &Franko) -> Vec<String> {
    app.list
        .ids
        .iter()
        .filter_map(|id| app.list.rows.get(id))
        .map(|r| r.subject_text.clone())
        .collect()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

fn id_of(app: &Franko, subject: &str) -> i64 {
    app.list
        .ids
        .iter()
        .copied()
        .find(|id| {
            app.list
                .rows
                .get(id)
                .is_some_and(|r| r.subject_text == subject)
        })
        .unwrap_or_else(|| panic!("{subject} nicht in der Liste"))
}

impl Setup {
    fn search(&mut self, text: &str) {
        self.h
            .send(Message::Search(SearchMsg::Input(text.to_owned())));
    }

    /// Wartet, bis die Treffer genau diese Betreffzeilen sind.
    fn hits(&mut self, expected: &[&str]) {
        let mut want: Vec<String> = expected.iter().map(|s| (*s).to_owned()).collect();
        want.sort();
        self.h.until(&format!("Treffer {expected:?}"), |app| {
            !app.list.loading && sorted(subjects(app)) == want
        });
    }

    fn click(&mut self, id: i64, m: Modifiers) {
        self.h.send(Message::Modifiers(m));
        self.h
            .send(Message::Action(ActionMsg::Drag(DragMsg::PressRow(id))));
        self.h
            .send(Message::Action(ActionMsg::Drag(DragMsg::Released)));
        self.h.send(Message::Modifiers(Modifiers::empty()));
    }

    fn escape(&mut self) {
        self.h.send(Message::Key(
            self.main,
            Key::Named(Named::Escape),
            Modifiers::empty(),
        ));
    }
}

/// Abnahme: Esc leert die Suche und stellt die vorherige Liste mit Auswahl wieder her.
#[test]
fn escape_restores_the_previous_list_and_selection() {
    let mut s = setup();
    let before = s.h.app.list.ids.clone();
    let urlaub = id_of(&s.h.app, "Urlaub");
    let rechnung_b = id_of(&s.h.app, "Rechnung B");
    s.click(urlaub, Modifiers::empty());
    s.click(rechnung_b, Modifiers::COMMAND);
    let selection = s.h.app.list.selection();
    assert_eq!(selection.len(), 2);

    // Strg+F springt ins Feld; das erste Zeichen schaltet auf Treffer.
    let shortcut = s.h.app.keymap.shortcut(Command::Search).unwrap().clone();
    assert_eq!(shortcut.to_string(), "Strg+F");
    s.h.send(Message::Search(SearchMsg::Focus));
    s.search("rechnung");
    assert!(s.h.app.search.active());
    assert!(s.h.app.list.selection().is_empty(), "Treffer ohne Auswahl");
    // Wortanfang in Betreff oder Text, beide Posteingänge („Dieser Ordner“ = gemeinsame Ansicht).
    s.hits(&["Rechnung März", "Angebot", "Rechnung B"]);
    assert_eq!(s.h.app.search.needles, ["rechnung"]);
    let angebot = id_of(&s.h.app, "Angebot");
    s.h.send(Message::SelectMessage(angebot));
    s.h.until("Treffer in der Vorschau", |app| {
        app.preview
            .as_ref()
            .is_some_and(|r| r.id == angebot && matches!(r.state, MailState::Ready(_)))
    });

    // Esc: Liste, Auswahl und Vorschau wie vorher.
    s.escape();
    assert!(!s.h.app.search.active());
    assert!(s.h.app.search.text.is_empty(), "Feld geleert");
    assert_eq!(s.h.app.list.ids, before, "sofort die alte Liste");
    assert_eq!(s.h.app.list.selection(), selection);
    assert_eq!(s.h.app.list.selected, Some(rechnung_b));
    s.h.until("neu geladen, Auswahl bleibt", |app| {
        !app.list.loading && app.list.ids == before
    });
    assert_eq!(s.h.app.list.selection(), selection);
    assert!(
        s.h.app.preview.as_ref().is_none_or(|r| r.id != angebot),
        "Treffer nicht mehr in der Vorschau"
    );

    // Leeres Feld ohne Suche: nichts passiert; Esc ohne Suche lässt die Liste stehen.
    s.search("");
    assert!(!s.h.app.search.active());
    s.escape();
    assert_eq!(s.h.app.list.selection(), selection);

    // Ein anderer Ordner beendet die Suche ohne Rückkehr.
    s.search("urlaub");
    s.hits(&["Urlaub"]);
    let first = s.h.app.settings.accounts[0].id.clone();
    let archive = s.h.app.folders[&first]
        .iter()
        .find(|f| f.info.name == "Archiv")
        .unwrap()
        .id;
    s.h.send(Message::SelectSource(Source::Folder(archive)));
    assert!(!s.h.app.search.active());
    s.h.until("Archiv", |app| subjects(app) == ["Rechnung Archiv"]);
}

/// Bereich, Chips, Kurzsyntax, Treffer der Server-Suche und Hervorhebung.
#[test]
fn scope_chips_and_server_hits() {
    let mut s = setup();
    s.search("rechnung");
    s.hits(&["Rechnung März", "Angebot", "Rechnung B"]);

    // Bereich: alle Konten (mit Archiv), dieses Konto (das der Auswahl bzw. das erste).
    s.h.send(Message::Search(SearchMsg::Scope(Scope::All)));
    s.hits(&["Rechnung März", "Angebot", "Rechnung B", "Rechnung Archiv"]);
    s.h.send(Message::Search(SearchMsg::Scope(Scope::Account)));
    s.hits(&["Rechnung März", "Angebot", "Rechnung Archiv"]);
    // Konto-Chip: nur „Projekte“.
    s.h.send(Message::Search(SearchMsg::Scope(Scope::All)));
    s.h.send(Message::Search(SearchMsg::Account(Some(1))));
    s.hits(&["Rechnung B"]);
    s.h.send(Message::Search(SearchMsg::Account(None)));
    s.hits(&["Rechnung März", "Angebot", "Rechnung B", "Rechnung Archiv"]);

    // Chips und Kurzsyntax.
    s.h.send(Message::ToggleFilter(Filter::Unread));
    s.hits(&["Rechnung März", "Rechnung B"]);
    s.h.send(Message::ToggleFilter(Filter::Unread));
    s.search("rechnung from:anna");
    s.hits(&["Rechnung März", "Rechnung Archiv"]);
    s.search("subject:rechnung is:unread");
    s.hits(&["Rechnung März", "Rechnung B"]);
    s.search("\"größe passt\"");
    s.hits(&["Rechnung März"]);
    s.search("protokoll");
    s.hits(&["Altes Protokoll"]);
    s.h.send(Message::Search(SearchMsg::Period(Period::Year)));
    s.hits(&[]);
    s.h.send(Message::Search(SearchMsg::Period(Period::Any)));
    s.hits(&["Altes Protokoll"]);

    // Nur am Server: Der Text der alten Mail liegt nicht im Cache.
    s.search("projektgeheimnis");
    s.hits(&[]);
    s.h.until("Treffer vom Server, gekennzeichnet", |app| {
        subjects(app) == ["Altes Protokoll"] && app.list.server.len() == 1
    });
    let old = id_of(&s.h.app, "Altes Protokoll");
    assert!(s.h.app.list.server.contains(&old));
    // Enter fragt sofort; eine neue Eingabe verwirft alte Server-Treffer.
    s.search("projektgeheimnis zürich");
    assert!(s.h.app.list.server.is_empty() || s.h.app.list.loading);
    s.h.send(Message::Search(SearchMsg::Submit));
    s.h.until("wieder vom Server", |app| {
        subjects(app) == ["Altes Protokoll"] && app.list.server.contains(&old)
    });

    // Hervorhebung in Liste und Vorschau; Bild zur Ansicht.
    s.search("größe");
    s.hits(&["Rechnung März"]);
    let marz = id_of(&s.h.app, "Rechnung März");
    s.h.send(Message::SelectMessage(marz));
    s.h.until("Vorschau", |app| {
        app.preview
            .as_ref()
            .is_some_and(|r| matches!(r.state, MailState::Ready(_)))
    });
    // Gefaltet wie der Index; die Hervorhebung bildet auf den Originaltext zurück.
    assert_eq!(s.h.app.search.needles, ["grosse"]);
    let mut ui = s.h.main_ui();
    assert!(ui.find(main_window::SEARCH_TITLE).is_ok());
    assert!(ui.find(main_window::FILTER_WITH_ATTACHMENTS).is_ok());
    save_snapshot(&s.h.app, &mut ui, "m09-suche");
}
