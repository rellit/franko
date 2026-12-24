//! M14 in der Oberfläche: Benachrichtigung bei neuer Mail im Posteingang (nicht beim ersten Abgleich,
//! abschaltbar je Konto), Zahl der Ungelesenen für das Symbol im Infobereich, Einstellungen
//! „Allgemein“, „Tastenkürzel“ und „Erweitert“. Gegen den Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::time::Duration;

use common::{Harness, PASSWORD, account, app, now, secrets_with};
use franko_app::app::{Franko, Message, SystemMsg, WindowKind};
use franko_app::sync::CacheLocation;
use franko_app::ui::settings_window::Page;
use franko_core::account::AccountId;
use franko_core::keys::{Command, Shortcut};
use franko_core::settings::LogLevel;
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::window;

fn setup() -> (Harness, MockServer, AccountId) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockServer::start(MockConfig::default()));
    let t = now();
    server.append(
        "INBOX",
        &sample_mail("Alt", "alice@example.org", "x"),
        &[],
        t - 3600,
    );
    server.append(
        "INBOX",
        &sample_mail("Gelesen", "alice@example.org", "x"),
        &["\\Seen"],
        t - 7200,
    );
    let account = account(server.port);
    let secrets = secrets_with(&account, PASSWORD);
    let app = app(&account, &secrets, CacheLocation::Memory);
    let id = account.id.clone();
    (Harness::boot(app, rt), server, id)
}

fn inbox_unseen(app: &Franko, id: &AccountId) -> Option<u32> {
    app.folders
        .get(id)?
        .iter()
        .find(|f| f.info.name == "INBOX")
        .map(|f| f.unseen)
}

/// Wartet, bis die Benachrichtigungslogik einen Abgleich verarbeitet hat.
fn settle(h: &mut Harness, ms: u64) {
    let until = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < until {
        h.until("weiter", |_| true);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn new_mail_in_the_inbox_notifies_once() {
    let (mut h, server, id) = setup();
    h.until("Posteingang abgeglichen", |app| {
        inbox_unseen(app, &id) == Some(1)
    });
    assert_eq!(
        h.app.inbox_unread(),
        1,
        "Zahl für das Symbol im Infobereich"
    );
    settle(&mut h, 300);
    assert!(
        h.app.notices.is_empty(),
        "kein Hinweis beim ersten Abgleich: {:?}",
        h.app.notices
    );

    // Neue ungelesene Mail: genau ein Hinweis mit Absender und Betreff, Klick öffnet sie.
    let uid = server.append(
        "INBOX",
        &sample_mail("Neu", "Bob Example <bob@example.org>", "x"),
        &[],
        now(),
    );
    h.until("Hinweis", |app| !app.notices.is_empty());
    let shown = &h.app.notices[0];
    assert_eq!(shown.body, "Neu");
    assert!(shown.title.contains("Bob"), "{}", shown.title);
    assert!(shown.open.is_some());
    h.until("Zähler 2", |app| app.inbox_unread() == 2);

    // Gelesen: Der Hinweis verschwindet wieder, sonst zählt ihn die Taskleiste weiter mit.
    assert!(!h.app.notices[0].closed);
    server.set_flags("INBOX", uid, &["\\Seen"]);
    h.until("Hinweis zurückgenommen", |app| app.notices[0].closed);
    server.set_flags("INBOX", uid, &[]);
    h.until("wieder ungelesen", |app| app.inbox_unread() == 2);

    // Schon gelesene neue Mail: kein Hinweis.
    server.append(
        "INBOX",
        &sample_mail("Woanders gelesen", "carla@example.org", "x"),
        &["\\Seen"],
        now(),
    );
    h.until("Gelesene da", |app| {
        app.list
            .rows
            .values()
            .any(|r| r.subject_text == "Woanders gelesen")
    });
    settle(&mut h, 300);
    assert_eq!(h.app.notices.len(), 1);

    // Benachrichtigungen für das Konto aus: keine Hinweise mehr.
    h.send(Message::System(SystemMsg::Notify(id.clone(), false)));
    assert!(!h.app.settings.accounts[0].notify);
    server.append(
        "INBOX",
        &sample_mail("Still", "dora@example.org", "x"),
        &[],
        now(),
    );
    h.until("Zähler 3", |app| app.inbox_unread() == 3);
    settle(&mut h, 300);
    assert_eq!(h.app.notices.len(), 1, "{:?}", h.app.notices);
}

#[test]
fn general_writing_and_advanced_settings_are_stored() {
    let (mut h, _server, _id) = setup();
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::General));

    h.send(Message::System(SystemMsg::CloseToTray(true)));
    assert!(h.app.settings.general.close_to_tray);
    h.send(Message::System(SystemMsg::CheckSubject(false)));
    h.send(Message::System(SystemMsg::CheckAttachment(false)));
    assert!(!h.app.settings.writing.check_subject);
    assert!(!h.app.settings.writing.check_attachment);
    h.send(Message::System(SystemMsg::LogLevel(LogLevel::Verbose)));
    assert_eq!(h.app.settings.advanced.log_level, LogLevel::Verbose);
}

#[test]
fn shortcuts_can_be_changed_cleared_and_reset() {
    let (mut h, _server, _id) = setup();
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::Shortcuts));
    let default = Command::Reply.default_shortcut();

    // Aufnehmen: Umschalttasten allein ändern nichts, die erste echte Taste wird das Kürzel.
    h.send(Message::System(SystemMsg::Capture(Some(Command::Reply))));
    h.send(Message::Key(
        settings,
        Key::Named(Named::Shift),
        Modifiers::SHIFT,
    ));
    h.send(Message::Key(
        settings,
        Key::Character("j".into()),
        Modifiers::COMMAND | Modifiers::SHIFT,
    ));
    let changed = Shortcut::parse("Strg+Umschalt+J").unwrap();
    assert_eq!(h.app.keymap.shortcut(Command::Reply), Some(&changed));
    assert!(h.app.settings.keys.contains_key(&Command::Reply));

    // Esc bricht die Aufnahme ab und lässt das Kürzel stehen.
    h.send(Message::System(SystemMsg::Capture(Some(Command::Reply))));
    h.send(Message::Key(
        settings,
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert_eq!(h.app.keymap.shortcut(Command::Reply), Some(&changed));

    // Kein Kürzel, dann zurücksetzen.
    h.send(Message::System(SystemMsg::ClearShortcut(Command::Reply)));
    assert_eq!(h.app.keymap.shortcut(Command::Reply), None);
    h.send(Message::System(SystemMsg::ResetShortcut(Command::Reply)));
    assert_eq!(h.app.keymap.shortcut(Command::Reply), Some(&default));
    assert!(h.app.settings.keys.is_empty());

    // Alle zurücksetzen.
    h.send(Message::System(SystemMsg::ClearShortcut(Command::Archive)));
    h.send(Message::System(SystemMsg::ResetShortcuts));
    assert!(h.app.settings.keys.is_empty());
    assert_eq!(
        h.app.keymap.shortcut(Command::Archive),
        Some(&Command::Archive.default_shortcut())
    );
}

/// M15: Hinweis auf eine neue Version in der Statusleiste – ausblendbar, abschaltbar; ohne
/// `with_update_check` fragt Franko nie im Netz (Tests).
#[test]
fn update_notice_shows_hides_and_respects_the_setting() {
    use franko_app::ui::main_window::{UPDATE_AVAILABLE, UPDATE_PACKAGED};
    use franko_app::updates::Release;
    let (mut h, _server, _id) = setup();
    h.send(Message::WindowOpened(
        window::Id::unique(),
        WindowKind::Main,
    ));
    let text = UPDATE_AVAILABLE.replace("{version}", "9.0.0");
    assert!(
        h.main_ui().find(text.as_str()).is_err(),
        "kein Hinweis ohne Prüfung"
    );
    let release = Release {
        version: "9.0.0".into(),
        url: "https://github.com/rellit/franko/releases/tag/v9.0.0".into(),
    };
    h.send(Message::UpdateChecked(Some(release.clone())));
    assert!(h.main_ui().find(text.as_str()).is_ok(), "Hinweis sichtbar");
    // Als deb oder rpm installiert: Der Hinweis nennt die Paketverwaltung.
    h.app = h.app.with_package_manager(true);
    let packaged = UPDATE_PACKAGED.replace("{version}", "9.0.0");
    assert!(h.main_ui().find(packaged.as_str()).is_ok());
    assert!(h.main_ui().find(text.as_str()).is_err());
    h.app = h.app.with_package_manager(false);
    h.send(Message::DismissUpdate);
    assert!(h.main_ui().find(text.as_str()).is_err(), "ausgeblendet");

    // Abgeschaltet: Ergebnis wird verworfen, ein vorhandener Hinweis verschwindet.
    h.send(Message::UpdateChecked(Some(release.clone())));
    h.send(Message::System(SystemMsg::CheckUpdates(false)));
    assert!(!h.app.settings.general.check_updates);
    assert!(h.app.update.is_none());
    h.send(Message::UpdateChecked(Some(release)));
    assert!(h.app.update.is_none(), "nichts zeigen, wenn abgeschaltet");
}

/// Als Flatpak: Statt des Schalters für die Update-Prüfung steht dort, woher Updates kommen.
#[test]
fn flatpak_replaces_the_update_switch() {
    use franko_app::ui::system_pages::{CHECK_UPDATES, FLATPAK_UPDATES};
    let (mut h, _server, _id) = setup();
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    h.send(Message::SettingsPage(Page::General));
    let shows = |app: &Franko, text: &str| {
        let tokens = franko_app::theme::Tokens::bundled().unwrap();
        iced_test::Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (900.0, 1400.0),
            app.view(settings),
        )
        .find(text)
        .is_ok()
    };
    assert!(shows(&h.app, CHECK_UPDATES) && !shows(&h.app, FLATPAK_UPDATES));
    h.app = h.app.with_flatpak(true);
    assert!(!shows(&h.app, CHECK_UPDATES) && shows(&h.app, FLATPAK_UPDATES));
}
