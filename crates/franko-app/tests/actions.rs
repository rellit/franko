//! M08 in der Oberfläche: Verschiebe-Knöpfe über Konten hinweg, Tastenkürzel samt Umbelegung,
//! Drag & Drop auf Rollen und Ordner, Mehrfachauswahl, Rückgängig, Rückfrage, Kontextmenüs und
//! Ordneraktionen. Gegen zwei Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use common::{Harness, PASSWORD, account, now, secrets_with};
use franko_app::actions::Verb;
use franko_app::app::{
    ActionMsg, BootConfig, CONFIRM_DELETE, DragMsg, FolderVerb, Franko, Message, Origin, Pane,
    RoleMsg, ThreadMsg, WindowKind,
};
use franko_app::folders::Role;
use franko_app::reader::Source;
use franko_app::settings_file;
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_app::ui::main_window;
use franko_core::account::{AccountId, Protocol};
use franko_core::buttons::{ButtonTarget, MoveButton};
use franko_core::keys::{Command, Shortcut};
use franko_core::roles::SpecialRole;
use franko_core::secret::Secret;
use franko_core::settings::Settings;
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use franko_secrets::{SecretKey, SecretStore};
use franko_store::FolderId;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::window;
use iced_test::Simulator;

struct Setup {
    h: Harness,
    a: MockServer,
    b: MockServer,
    main: window::Id,
    first: AccountId,
    /// Zuletzt freigegeben (nach Laufzeit und Servern).
    _serial: std::sync::MutexGuard<'static, ()>,
}

/// Die Tests dieser Datei laufen nacheinander: Jeder startet zwei Mock-Server und zwei
/// Sync-Engines; parallel überlasteten sie die CI-Runner (Zeitüberschreitungen).
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Zwei Konten („Privat“ mit zwei Mails, „Projekte“ mit einer), beide mit Spam-Ordner.
fn setup(buttons: Vec<MoveButton>, settings_path: Option<std::path::PathBuf>) -> Setup {
    // Ein vorher fehlgeschlagener Test vergiftet die Sperre; das ist hier egal.
    let serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let a = rt.block_on(MockServer::start(MockConfig::default()));
    let b = rt.block_on(MockServer::start(MockConfig::default()));
    let t = now();
    for (server, subject, age) in [
        (&a, "A eins", 300),
        (&a, "A zwei", 200),
        (&b, "B eins", 100),
    ] {
        server.append(
            "INBOX",
            &sample_mail(subject, "x@example.org", "Hallo"),
            &[],
            t - age,
        );
    }
    for s in [&a, &b] {
        s.create_folder("Spam", Some("\\Junk"), true);
    }
    a.append(
        "Spam",
        &sample_mail("Werbung", "spam@example.com", "x"),
        &[],
        t,
    );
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
    let first_id = first.id.clone();
    settings.upsert_account(first);
    settings.upsert_account(second);
    settings.toolbar.buttons = buttons;
    // Ohne die eigenen Fensterknöpfe: Die Tests zählen auf Platz für alle Verschiebe-Knöpfe.
    settings.appearance.system_titlebar = true;
    let franko = Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path,
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: Some(Arc::<franko_secrets::MemoryStore>::clone(&secrets)),
        cache: CacheLocation::Memory,
    })
    .unwrap();
    let mut h = Harness::boot(franko, rt);
    let main = window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));
    h.until("drei Mails aus zwei Konten, Spam-Rolle", |app| {
        subjects(app).len() == 3
            && app
                .roles
                .values()
                .filter(|r| r.target(Role::Junk).is_some())
                .count()
                == 2
    });
    Setup {
        h,
        a,
        b,
        main,
        first: first_id,
        _serial: serial,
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

fn folder_id(app: &Franko, account: &AccountId, name: &str) -> FolderId {
    app.folders[account]
        .iter()
        .find(|f| f.info.name == name)
        .unwrap()
        .id
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// Taste aus einem Kürzel in der Schreibweise der Hilfe.
fn key_of(text: &str) -> (Key, Modifiers) {
    let s = Shortcut::parse(text).unwrap();
    let mut m = Modifiers::empty();
    if s.command {
        m |= Modifiers::COMMAND;
    }
    if s.shift {
        m |= Modifiers::SHIFT;
    }
    if s.alt {
        m |= Modifiers::ALT;
    }
    let key = match s.key.as_str() {
        "Entf" => Key::Named(Named::Delete),
        "Enter" => Key::Named(Named::Enter),
        "Esc" => Key::Named(Named::Escape),
        "↑" => Key::Named(Named::ArrowUp),
        "↓" => Key::Named(Named::ArrowDown),
        k => Key::Character(k.to_lowercase().into()),
    };
    (key, m)
}

impl Setup {
    fn press(&mut self, shortcut: &str) {
        let (key, m) = key_of(shortcut);
        self.h.send(Message::Key(self.main, key, m));
    }

    fn press_named(&mut self, key: Named, modifiers: Modifiers) {
        self.h
            .send(Message::Key(self.main, Key::Named(key), modifiers));
    }

    fn select(&mut self, subject: &str) {
        let id = id_of(&self.h.app, subject);
        self.h.send(Message::SelectMessage(id));
    }

    fn server_has(&mut self, what: &str, check: impl Fn(&MockServer, &MockServer) -> bool) {
        let (a, b) = (&self.a, &self.b);
        self.h.eventually(what, |_| check(a, b));
    }
}

/// B4: Beim Löschen verschwindet die Mail im selben Schritt, in dem die nächste gewählt wird –
/// nicht erst, wenn der Cache das Löschen bestätigt hat. Rückgängig bringt sie zurück.
#[test]
fn deleting_moves_on_only_when_the_mail_is_gone() {
    let mut s = setup(Vec::new(), None);
    assert_eq!(subjects(&s.h.app), ["B eins", "A zwei", "A eins"]);
    s.select("A zwei");
    let middle = id_of(&s.h.app, "A zwei");
    let next = id_of(&s.h.app, "A eins");
    s.h.until("ausgewählt", |app| app.list.selected == Some(middle));

    s.h.send(Message::Action(ActionMsg::Run(Verb::Delete)));
    s.h.until("Auswahl weitergerückt", |app| {
        app.list.selected != Some(middle)
    });
    assert_eq!(s.h.app.list.selected, Some(next), "die folgende Mail");
    assert!(
        !s.h.app.list.ids.contains(&middle),
        "die gelöschte Mail ist im selben Schritt verschwunden"
    );
    assert_eq!(subjects(&s.h.app), ["B eins", "A eins"]);
    assert!(s.h.app.toast.is_some(), "Hinweisleiste mit Rückgängig");

    s.server_has("im Papierkorb", |a, _| {
        a.subjects("Papierkorb") == ["A zwei"]
    });
    s.h.until("neu geladen ohne sie", |app| {
        app.list.loaded && !app.list.loading && subjects(app) == ["B eins", "A eins"]
    });
    assert_eq!(s.h.app.list.selected, Some(next));

    let step = s.h.app.toast.as_ref().unwrap().undo.unwrap();
    s.h.send(Message::Action(ActionMsg::Undo(Some(step))));
    s.h.until("wieder da", |app| {
        subjects(app) == ["B eins", "A zwei", "A eins"]
    });
}

/// Sind alle Mails des Ordners am Server gelesen?
fn all_seen(server: &MockServer, folder: &str) -> bool {
    server.uids(folder).iter().all(|u| {
        server
            .flags(folder, *u)
            .unwrap()
            .contains(&"\\Seen".to_owned())
    })
}

/// Ist keine Mail des Ordners am Server gelesen?
fn none_seen(server: &MockServer, folder: &str) -> bool {
    server.uids(folder).iter().all(|u| {
        !server
            .flags(folder, *u)
            .unwrap()
            .contains(&"\\Seen".to_owned())
    })
}

/// F1: Rechtsklick auf ein Konto → „Alle als gelesen markieren“ wirkt auf alle Ordner des Kontos
/// (hier Posteingang und Spam), nicht auf andere Konten; Rückgängig macht genau diese Mails
/// wieder ungelesen.
#[test]
fn account_menu_marks_all_folders_read() {
    let mut s = setup(Vec::new(), None);
    let first = s.first.clone();
    s.h.until("Ungelesene in Posteingang und Spam", |app| {
        let unseen = |name: &str| {
            app.folders[&first]
                .iter()
                .find(|f| f.info.name == name)
                .map_or(0, |f| f.unseen)
        };
        unseen("INBOX") == 2 && unseen("Spam") == 1
    });

    s.h.send(Message::Roles(RoleMsg::Menu(Some(0))));
    let message = {
        let mut ui = s.h.main_ui();
        ui.find(main_window::MENU_SPECIAL_FOLDERS).unwrap();
        ui.click(main_window::MENU_ALL_SEEN).unwrap();
        ui.into_messages()
            .find(|m| matches!(m, Message::Action(ActionMsg::AccountSeen(_))))
            .expect("Eintrag im Kontomenü")
    };
    s.h.send(message);
    assert!(s.h.app.account_menu.is_none(), "Menü zu");
    s.server_has(
        "Posteingang und Spam gelesen, anderes Konto nicht",
        |a, b| all_seen(a, "INBOX") && all_seen(a, "Spam") && none_seen(b, "INBOX"),
    );
    s.h.until("Hinweisleiste mit Rückgängig", |app| {
        app.toast.as_ref().is_some_and(|t| t.undo.is_some())
    });
    assert_eq!(
        s.h.app.toast.as_ref().unwrap().text,
        "3 Nachrichten als gelesen markiert"
    );

    let step = s.h.app.toast.as_ref().unwrap().undo.unwrap();
    s.h.send(Message::Action(ActionMsg::Undo(Some(step))));
    s.server_has("wieder ungelesen", |a, _| {
        none_seen(a, "INBOX") && none_seen(a, "Spam")
    });
}

fn role_button(label: &str, role: SpecialRole) -> MoveButton {
    MoveButton {
        label: label.into(),
        icon: "archive".into(),
        target: ButtonTarget::Role { role },
        show_label: true,
        ..MoveButton::default()
    }
}

/// Kriterium 4: Ein Verschiebe-Knopf mit Ziel-Rolle wirkt über Konten hinweg (jede Mail ins
/// Standardziel ihres Kontos, Rückgängig holt alle zurück); mit konkretem Ordner ist er für Mails
/// anderer Konten ausgegraut und wirkt erst, wenn nur Mails seines Kontos ausgewählt sind.
#[test]
fn move_buttons_role_across_accounts_folder_only_in_its_own() {
    let first = account(0).id;
    let folder_button = MoveButton {
        label: "Projekt".into(),
        icon: "folder".into(),
        target: ButtonTarget::Folder {
            account: first,
            folder: "Projekte/Franko".into(),
        },
        show_label: true,
        ..MoveButton::default()
    };
    let mut s = setup(
        vec![role_button("Ablegen", SpecialRole::Archive), folder_button],
        None,
    );

    // Alles auswählen: die Vorschau zeigt die Zahl, der Ordner-Knopf ist ausgegraut.
    s.press("Strg+A");
    assert_eq!(s.h.app.selected_count(), 3);
    {
        let mut ui = s.h.main_ui();
        ui.find(main_window::selected_label(3).as_str()).unwrap();
        common::save_snapshot(&s.h.app, &mut ui, "m08-auswahl");
        ui.click("Projekt").unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            !messages
                .iter()
                .any(|m| matches!(m, Message::Action(ActionMsg::Button(_)))),
            "ausgegraut: kein Klick"
        );
    }
    let buttons = s.h.app.settings.toolbar.buttons.clone();
    assert_eq!(
        s.h.app.button_state(&buttons[1]),
        Err("Wirkt nur auf Mails von Privat".to_owned())
    );
    assert_eq!(s.h.app.button_state(&buttons[0]), Ok(()));

    // Rollen-Knopf (Alt+1): jede Mail ins Archiv ihres Kontos.
    s.press("Alt+1");
    s.h.until("Hinweisleiste", |app| app.toast.is_some());
    assert_eq!(
        s.h.app.toast.as_ref().unwrap().text,
        "3 Nachrichten nach Archiv verschoben"
    );
    {
        let mut ui = s.h.main_ui();
        ui.find(franko_app::app::UNDO).unwrap();
        common::save_snapshot(&s.h.app, &mut ui, "m08-hinweisleiste");
    }
    s.server_has("beide Archive", |a, b| {
        sorted(a.subjects("Archiv")) == ["A eins", "A zwei"] && b.subjects("Archiv") == ["B eins"]
    });
    s.h.until("Liste leer", |app| {
        app.list.loaded && app.list.ids.is_empty()
    });

    // Rückgängig über den Knopf der Hinweisleiste.
    let step = s.h.app.toast.as_ref().unwrap().undo.unwrap();
    s.h.send(Message::Action(ActionMsg::Undo(Some(step))));
    s.server_has("zurück in beiden Posteingängen", |a, b| {
        a.subjects("Archiv").is_empty()
            && b.subjects("Archiv").is_empty()
            && a.subjects("INBOX").len() == 2
            && b.subjects("INBOX") == ["B eins"]
    });
    s.h.until("wieder drei", |app| subjects(app).len() == 3);

    // Nur Mails aus „Privat“: der Ordner-Knopf wirkt.
    s.select("A eins");
    assert_eq!(s.h.app.button_state(&buttons[1]), Ok(()));
    let message = {
        let mut ui = s.h.main_ui();
        ui.click("Projekt").unwrap();
        ui.into_messages()
            .find(|m| matches!(m, Message::Action(ActionMsg::Button(1))))
            .expect("Knopf aktiv")
    };
    s.h.send(message);
    s.server_has("im Projektordner", |a, _| {
        a.subjects("Projekte/Franko") == ["A eins"]
    });
}

/// Bedienoberfläche eines Mail-Fensters in der Größe `size`.
fn window_ui(app: &Franko, window: window::Id, size: (f32, f32)) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(franko_app::iced_settings(&tokens), size, app.view(window))
}

/// B9: Ein Mail-Fenster hat dieselbe Leiste wie das Hauptfenster, mit den eigenen
/// Verschiebe-Knöpfen. Sie wirken auf die Mail im Fenster, nicht auf die Auswahl der Liste – per
/// Klick und per Alt+1…9 –, danach zeigt das Fenster die nächste Mail. Ein Knopf mit dem Ordner
/// eines anderen Kontos ist im Fenster ausgegraut. Im schmalen Fenster wandern Knöpfe ins „…“.
#[test]
fn mail_window_has_the_move_buttons() {
    let first = account(0).id;
    let folder_button = MoveButton {
        label: "Projekt".into(),
        icon: "folder".into(),
        target: ButtonTarget::Folder {
            account: first,
            folder: "Projekte/Franko".into(),
        },
        show_label: true,
        ..MoveButton::default()
    };
    let mut s = setup(
        vec![role_button("Ablegen", SpecialRole::Archive), folder_button],
        None,
    );
    // Liste (neueste zuerst): B eins (Projekte), A zwei, A eins (beide Privat).
    let (b_eins, a_zwei) = (id_of(&s.h.app, "B eins"), id_of(&s.h.app, "A zwei"));
    s.select("A eins");
    s.h.send(Message::OpenWindow(b_eins));
    let window = *s.h.app.mail_windows.keys().next().unwrap();
    s.h.send(Message::WindowOpened(window, WindowKind::Mail));
    s.h.until("Fenster kennt seine Mail", |app| {
        app.reader(Pane::Window(window))
            .is_some_and(|r| r.summary.is_some())
    });

    // Die Leiste des Fensters hat die eigenen Knöpfe samt Beschriftung. Der Ordner-Knopf
    // (Konto Privat) ist für die Mail von „Projekte“ ausgegraut – obwohl die Auswahl der Liste
    // aus Privat stammt.
    {
        let mut ui = window_ui(&s.h.app, window, (900.0, 820.0));
        ui.find("Ablegen")
            .expect("Rollen-Knopf in der Fensterleiste");
        common::save_snapshot(&s.h.app, &mut ui, "b9-mail-fenster");
        ui.click("Projekt").unwrap();
        assert!(
            !ui.into_messages()
                .any(|m| matches!(m, Message::Action(ActionMsg::ButtonOn(..)))),
            "ausgegraut: kein Klick"
        );
    }

    // Alt+1 im Fenster: die Mail des Fensters ins Archiv ihres Kontos; das Fenster rückt weiter,
    // die Auswahl der Liste bleibt, wo sie war.
    let (key, m) = key_of("Alt+1");
    s.h.send(Message::Key(window, key, m));
    s.server_has("B eins im Archiv von Projekte", |a, b| {
        b.subjects("Archiv") == ["B eins"] && a.subjects("Archiv").is_empty()
    });
    assert_eq!(s.h.app.mail_windows[&window].reader.id, a_zwei);
    assert_eq!(s.h.app.list.selection(), [id_of(&s.h.app, "A eins")]);

    // Klick auf den Ordner-Knopf: jetzt aktiv (A zwei ist aus Privat).
    s.h.until("Fenster kennt A zwei", |app| {
        app.reader(Pane::Window(window))
            .is_some_and(|r| r.summary.is_some())
    });
    let message = {
        let mut ui = window_ui(&s.h.app, window, (900.0, 820.0));
        ui.click("Projekt").unwrap();
        ui.into_messages()
            .find(|m| {
                matches!(
                    m,
                    Message::Action(ActionMsg::ButtonOn(1, ids, Origin::Window(w)))
                        if ids == &[a_zwei] && *w == window
                )
            })
            .expect("Knopf wirkt auf die Mail im Fenster")
    };
    s.h.send(message);
    s.server_has("A zwei im Projektordner, A eins bleibt", |a, _| {
        a.subjects("Projekte/Franko") == ["A zwei"] && a.subjects("INBOX") == ["A eins"]
    });

    // Schmales Fenster: Was nicht passt, steht im „…“-Menü, dort auch „Endgültig löschen“.
    s.h.send(Message::Resized(window, iced::Size::new(520.0, 820.0)));
    {
        let mut ui = window_ui(&s.h.app, window, (520.0, 820.0));
        assert!(ui.find("Projekt").is_err(), "„Projekt“ passt nicht mehr");
    }
    s.h.send(Message::Action(ActionMsg::WindowOverflow(window, true)));
    {
        let mut ui = window_ui(&s.h.app, window, (520.0, 820.0));
        ui.find("Projekt").expect("im „…“-Menü");
        ui.find(
            main_window::with_key(
                main_window::DELETE_FOREVER,
                &s.h.app.keymap,
                Command::DeleteForever,
            )
            .as_str(),
        )
        .expect("Endgültig löschen im Menü");
    }
    // Esc schließt zuerst das Menü, nicht das Fenster.
    s.h.send(Message::Key(
        window,
        Key::Named(Named::Escape),
        Modifiers::empty(),
    ));
    assert!(!s.h.app.mail_windows[&window].overflow);
}

/// Kriterium 6: Alle Standard-Kürzel lösen den richtigen Befehl aus und wirken; eine Umbelegung
/// wird gespeichert und gilt nach dem Neustart.
#[test]
fn default_shortcuts_work_and_rebinding_survives_restart() {
    let dir = std::env::temp_dir().join(format!("franko-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    let mut s = setup(
        vec![role_button("Ablegen", SpecialRole::Archive)],
        Some(path.clone()),
    );

    // Jedes Standard-Kürzel ergibt seinen Befehl.
    for command in Command::ALL {
        let text = command.default_shortcut().to_string();
        let (key, m) = key_of(&text);
        assert_eq!(s.h.app.command_for(&key, m), Some(command), "{text}");
    }

    // M (gelesen) und S (markieren) auf eine Mail, Strg+Z nimmt das Markieren zurück.
    s.select("B eins");
    s.press("M");
    s.server_has("gelesen", |_, b| {
        b.flags("INBOX", b.uids("INBOX")[0])
            .unwrap()
            .contains(&"\\Seen".to_owned())
    });
    s.press("S");
    s.server_has("markiert", |_, b| {
        b.flags("INBOX", b.uids("INBOX")[0])
            .unwrap()
            .contains(&"\\Flagged".to_owned())
    });
    s.press("Strg+Z");
    s.server_has("Markierung zurück", |_, b| {
        !b.flags("INBOX", b.uids("INBOX")[0])
            .unwrap()
            .contains(&"\\Flagged".to_owned())
    });

    // J: Spam mit `$Junk`; in der Spam-Ansicht macht J bzw. Shift+J „Kein Spam“.
    s.press("J");
    s.server_has("im Spam", |_, b| {
        b.subjects("Spam") == ["B eins"]
            && b.flags("Spam", b.uids("Spam")[0])
                .unwrap()
                .contains(&"$Junk".to_owned())
    });
    s.h.send(Message::SelectSource(Source::Shared(Role::Junk)));
    s.h.until("Spam-Ansicht", |app| {
        app.list.loaded && subjects(app).contains(&"B eins".to_owned())
    });
    assert!(s.h.app.viewing_junk());
    s.select("B eins");
    s.press("Shift+J");
    s.server_has("zurück mit $NotJunk", |_, b| {
        b.subjects("INBOX") == ["B eins"]
            && b.flags("INBOX", b.uids("INBOX")[0])
                .unwrap()
                .contains(&"$NotJunk".to_owned())
    });
    s.h.send(Message::SelectSource(Source::Shared(Role::Inbox)));
    s.h.until("Posteingang", |app| subjects(app).len() == 3);

    // A archiviert, Alt+1 legt per Knopf ab, Entf löscht in den Papierkorb.
    s.select("A eins");
    s.press("A");
    s.server_has("archiviert", |a, _| a.subjects("Archiv") == ["A eins"]);
    s.h.until("zwei", |app| subjects(app).len() == 2);
    s.select("A zwei");
    s.press("Entf");
    s.server_has("Papierkorb", |a, _| a.subjects("Papierkorb") == ["A zwei"]);
    s.h.until("eine", |app| subjects(app) == ["B eins"]);
    s.select("B eins");
    s.press("Alt+1");
    s.server_has("abgelegt", |_, b| b.subjects("Archiv") == ["B eins"]);

    // Shift+Entf fragt nach; Enter bestätigt.
    s.h.send(Message::SelectSource(Source::Shared(Role::Archive)));
    s.h.until("Archiv", |app| app.list.loaded && subjects(app).len() == 2);
    s.select("A eins");
    s.press("Shift+Entf");
    s.h.until("Rückfrage", |app| app.confirm.is_some());
    let confirm = s.h.app.confirm.clone().expect("Rückfrage");
    {
        let mut ui = s.h.main_ui();
        ui.find(CONFIRM_DELETE).unwrap();
        common::save_snapshot(&s.h.app, &mut ui, "m08-rueckfrage");
    }
    assert_eq!(confirm.button, CONFIRM_DELETE);
    assert!(confirm.text.starts_with("1 Nachricht endgültig löschen?"));
    s.press("Enter");
    assert!(s.h.app.confirm.is_none());
    s.server_has("endgültig weg", |a, _| a.subjects("Archiv").is_empty());

    // Umbelegen: Archivieren auf E. A wirkt nicht mehr, E schon; nach dem Neustart ebenso.
    s.h.send(Message::Action(ActionMsg::Rebind(
        Command::Archive,
        "E".into(),
    )));
    let (e, none) = key_of("E");
    assert_eq!(s.h.app.command_for(&e, none), Some(Command::Archive));
    let (a, none) = key_of("A");
    assert_eq!(s.h.app.command_for(&a, none), None);
    let saved = settings_file::load(&path).settings;
    assert_eq!(
        saved.keys.get(&Command::Archive).map(String::as_str),
        Some("E")
    );
    let restarted = Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings: saved,
        settings_path: Some(path),
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: None,
        cache: CacheLocation::Off,
    })
    .unwrap();
    assert_eq!(restarted.command_for(&e, none), Some(Command::Archive));
    assert_eq!(restarted.command_for(&a, none), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ziehen einer Zeile (über die Schwelle) und Ablegen auf `target`; `copy`: Strg während des
/// Ziehens gedrückt.
fn drag_row(s: &mut Setup, subject: &str, target: Source, copy: bool) {
    let id = id_of(&s.h.app, subject);
    let drag = |s: &mut Setup, m| s.h.send(Message::Action(ActionMsg::Drag(m)));
    // Das Drag-Abbild ändert die Wurzel des Fensters nicht: Sonst verlören Liste und Ordnerleiste
    // ihren Zustand (Bildlauf) mitten im Ziehen.
    let root = |s: &Setup| s.h.app.main_view().as_widget().tag();
    let before = root(s);
    drag(s, DragMsg::PressRow(id));
    drag(s, DragMsg::Moved(300.0, 200.0));
    drag(s, DragMsg::Moved(300.0, 260.0));
    assert!(s.h.app.drag.active, "Ziehen ab 4 px");
    assert_eq!(root(s), before, "Wurzel bleibt");
    if copy {
        // Kopieren beim Ablegen: Strg, auf dem Mac Alt.
        let copy = if cfg!(target_os = "macos") {
            Modifiers::ALT
        } else {
            Modifiers::CTRL
        };
        s.h.send(Message::Modifiers(copy));
    }
    drag(s, DragMsg::Enter(target));
    drag(s, DragMsg::Released);
    s.h.send(Message::Modifiers(Modifiers::empty()));
}

/// B1/B2: Beim Ziehen liegt das Drag-Abbild unter dem Zeiger (Zeiger links auf der Pille,
/// senkrecht mittig) und lässt Ziele darunter durch: Der Ordner unter dem Zeiger meldet sich als
/// Ziel und bekommt einen Rand von 2 px in Akzentfarbe.
#[test]
fn drag_ghost_sits_under_the_pointer_and_the_target_stands_out() {
    let mut s = setup(Vec::new(), None);
    let id = id_of(&s.h.app, "A eins");
    let drag = |s: &mut Setup, m| s.h.send(Message::Action(ActionMsg::Drag(m)));
    drag(&mut s, DragMsg::PressRow(id));
    drag(&mut s, DragMsg::Moved(300.0, 200.0));
    drag(&mut s, DragMsg::Moved(300.0, 260.0));
    assert!(s.h.app.drag.active);
    let target = {
        let mut ui = s.h.main_ui();
        ui.find("Papierkorb")
            .unwrap()
            .visible_bounds()
            .unwrap()
            .center()
    };
    drag(&mut s, DragMsg::Moved(target.x, target.y));
    let messages: Vec<Message> = {
        let mut ui = s.h.main_ui();
        let ghost = ui.find("1 Nachricht").unwrap().visible_bounds().unwrap();
        assert!(
            ghost.x > target.x && ghost.x - target.x < 48.0,
            "Zeiger links auf der Pille: {ghost:?} / {target:?}"
        );
        assert!(
            (ghost.center().y - target.y).abs() < 3.0,
            "senkrecht mittig: {ghost:?} / {target:?}"
        );
        ui.point_at(target);
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: target,
        })]);
        ui.into_messages().collect()
    };
    let entered = messages
        .iter()
        .find_map(|m| match m {
            Message::Action(ActionMsg::Drag(DragMsg::Enter(source))) => Some(*source),
            _ => None,
        })
        .expect("der Ordner unter dem Abbild erkennt den Zeiger");
    drag(&mut s, DragMsg::Enter(entered));
    assert!(s.h.app.drag.highlights(entered));

    assert_drop_frame(&mut s, "Papierkorb", entered, "Ordner");

    // B8: auch der gerade gewählte Ordner (Gemeinsam → Posteingang), der zugeklappte Kontoname
    // und das dunkle Schema.
    assert_drop_frame(
        &mut s,
        "Posteingang",
        Source::Shared(Role::Inbox),
        "gewählter Ordner",
    );
    let first = s.first.clone();
    s.h.send(Message::ToggleAccount(first.clone()));
    assert_drop_frame(&mut s, "Privat", Source::Role(0, Role::Inbox), "Kontoname");
    s.h.send(Message::ToggleAccount(first));
    s.h.send(Message::ColorSchemeSelected(
        franko_core::settings::ColorScheme::Dark,
    ));
    assert_drop_frame(&mut s, "Papierkorb", entered, "dunkel");
}

/// Bild des Hauptfensters mit dem Zeiger an `at`: Beim echten Ziehen liegt der Zeiger über dem
/// Ziel, dessen Knopf ist also „überfahren“ (B8 – vorher übermalte der Hover den Rahmen).
fn shot_with_pointer(s: &Setup, at: iced::Point, stem: &str) -> (u32, Vec<u8>, f32) {
    let palette = s.h.app.ui().p;
    let snapshot = {
        let mut ui = s.h.main_ui();
        ui.point_at(at);
        let _ = ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: at,
        })]);
        common::save_snapshot(&s.h.app, &mut ui, &format!("b8-ziel-{stem}"));
        ui.snapshot(&palette.iced_theme()).unwrap()
    };
    let dir = std::env::temp_dir().join(format!("franko-drop-{}-{stem}", std::process::id()));
    let path = common::write_png(&snapshot, &dir, "ziel");
    let (w, _, rgba) = common::image_rgba(&path);
    let _ = std::fs::remove_dir_all(dir);
    (w, rgba, w as f32 / 1440.0)
}

/// Zieht über den Eintrag `label` der Ordnerleiste, meldet ihn als Ziel und prüft im Bild mit
/// Zeiger: links neben der Beschriftung ein Rand von 2 px in Akzentfarbe, dahinter die
/// Auswahlfläche.
fn assert_drop_frame(s: &mut Setup, label: &str, target: Source, what: &str) {
    let bounds = {
        let mut ui = s.h.main_ui();
        ui.find(label).unwrap().visible_bounds().unwrap()
    };
    assert!(bounds.x < 300.0, "{what}: {label} in der Ordnerleiste");
    let at = bounds.center();
    for m in [DragMsg::Moved(at.x, at.y), DragMsg::Enter(target)] {
        s.h.send(Message::Action(ActionMsg::Drag(m)));
    }
    assert!(s.h.app.drag.highlights(target), "{what}: Ziel erkannt");

    let palette = s.h.app.ui().p;
    let rgb = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    let (accent, selection) = (rgb(palette.accent), rgb(palette.selection));
    let (w, rgba, scale) = shot_with_pointer(s, at, what);
    let y = (at.y * scale) as u32;
    let px = |x: u32| {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    let label_x = (bounds.x * scale) as u32;
    let left = (0..label_x)
        .find(|x| px(*x) == accent)
        .unwrap_or_else(|| panic!("{what}: Rand in Akzentfarbe links vom Ziel"));
    let width = (left..label_x).take_while(|x| px(*x) == accent).count() as u32;
    assert_eq!(
        width as f32,
        (franko_app::ui::style::DROP_BORDER * scale).round(),
        "{what}: Randbreite"
    );
    assert_eq!(
        px(left + width + 1),
        selection,
        "{what}: Auswahlfläche im Rahmen"
    );
}

/// B8: Die Bildlaufleiste der Ordnerleiste sitzt neben den Einträgen, nicht über ihnen. Solange
/// die Leiste scrollt, enden Auswahlfläche und Text vor dem Griff – auch bei einem Namen, der in
/// der schmalsten Leiste nicht in die Zeile passt. Ohne Bildlauf bleibt die volle Breite.
#[test]
fn folder_pane_rows_end_before_the_scrollbar() {
    let mut s = setup(Vec::new(), None);
    let first = s.first.clone();
    let parent = folder_id(&s.h.app, &first, "Projekte/Franko");
    let long = "Ein sehr langer Ordnername, der nie in die Leiste passt";
    s.h.send(Message::Action(ActionMsg::Folder(
        parent,
        FolderVerb::NewSubfolder,
    )));
    s.h.send(Message::Action(ActionMsg::FormName(long.into())));
    s.h.send(Message::Action(ActionMsg::FormSubmit));
    let name = format!("Projekte/Franko/{long}");
    s.h.until("langer Ordner in der Leiste", |app| {
        app.folders[&first].iter().any(|f| f.info.name == name)
    });
    let id = folder_id(&s.h.app, &first, &name);
    s.h.send(Message::SelectSource(Source::Folder(id)));
    let pane = franko_app::ui::resizable::FOLDERS_MIN;
    s.h.send(Message::PaneWidth(
        franko_app::ui::resizable::PaneEdge::Folders,
        pane,
    ));
    s.h.send(Message::PaneWidthDone);

    let palette = s.h.app.ui().p;
    let rgb = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    };
    let (grip, sidebar, selection) = (
        rgb(palette.border),
        rgb(palette.sidebar),
        rgb(palette.selection),
    );
    let shot = |s: &mut Setup, stem: &str| {
        let snapshot = {
            let mut ui = s.h.main_ui();
            common::save_snapshot(&s.h.app, &mut ui, &format!("b8-ordnerleiste-{stem}"));
            ui.snapshot(&palette.iced_theme()).unwrap()
        };
        let dir = std::env::temp_dir().join(format!("franko-griff-{}-{stem}", std::process::id()));
        let path = common::write_png(&snapshot, &dir, stem);
        let (w, _, rgba) = common::image_rgba(&path);
        let _ = std::fs::remove_dir_all(dir);
        (w, rgba, w as f32 / 1440.0)
    };

    // Zeile des langen Ordners: rechts vom Griffanfang nur noch Griff und Leistengrund.
    let row_y = {
        let mut ui = s.h.main_ui();
        let icon_row = ui.find(long).unwrap().bounds();
        icon_row.center().y
    };
    let (w, rgba, scale) = shot(&mut s, "lang");
    let y = (row_y * scale) as u32;
    let px = |x: u32| {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    let right = (pane * scale) as u32;
    let grip_left = (right / 2..right)
        .find(|x| px(*x) == grip)
        .expect("Griff der Bildlaufleiste auf Höhe des Ordners");
    assert!(
        (0..grip_left).any(|x| px(x) == selection),
        "Auswahlfläche vor dem Griff"
    );
    for x in grip_left..right {
        assert!(
            px(x) == grip || px(x) == sidebar,
            "bei x = {} liegt die Zeile unter oder neben dem Griff: {:?}",
            x as f32 / scale,
            px(x)
        );
    }

    // Ohne Bildlauf (beide Konten zugeklappt) reicht die Auswahl wie bisher fast bis zum Rand.
    let second = s.h.app.settings.accounts[1].id.clone();
    s.h.send(Message::SelectSource(Source::Shared(Role::Inbox)));
    s.h.send(Message::ToggleAccount(first));
    s.h.send(Message::ToggleAccount(second));
    let row_y = {
        let mut ui = s.h.main_ui();
        ui.find("Posteingang").unwrap().bounds().center().y
    };
    let (w, rgba, scale) = shot(&mut s, "kurz");
    let y = (row_y * scale) as u32;
    let px = |x: u32| {
        let i = ((y * w + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    let last = (0..right)
        .rev()
        .find(|x| px(*x) == selection)
        .expect("ausgewählter Posteingang");
    assert!(
        (right - last) as f32 / scale <= 14.0,
        "ohne Bildlauf volle Breite: endet {} px vor dem Rand",
        (right - last) as f32 / scale
    );
}

/// Kriterium 7 (UI): Ablegen auf eine Rolle schreibt ins Standardziel, auch wenn die Rolle zwei
/// Quellordner hat; mit Strg wird kopiert; zwischen Konten erst nach Rückfrage; Ordner lassen
/// sich im Baum umhängen.
#[test]
fn drag_and_drop_on_roles_folders_and_across_accounts() {
    let mut s = setup(Vec::new(), None);
    // Archiv bekommt eine zweite Quelle; Standardziel bleibt „Archiv“.
    let first = s.first.clone();
    s.h.send(Message::Roles(franko_app::app::RoleMsg::Source(
        0,
        SpecialRole::Archive,
        "Archiv/2025".into(),
        true,
    )));
    s.h.until("zwei Quellen", |app| {
        app.roles[&first].sources(Role::Archive).len() == 2
    });

    // Auf die Rolle des Kontos.
    drag_row(&mut s, "A eins", Source::Role(0, Role::Archive), false);
    s.server_has("im Standardziel", |a, _| {
        a.subjects("Archiv") == ["A eins"] && a.subjects("Archiv/2025").is_empty()
    });
    assert!(!s.h.app.drag.active);

    // Auf die gemeinsame Rolle mit Strg: kopieren.
    s.h.until("zwei übrig", |app| subjects(app).len() == 2);
    drag_row(&mut s, "B eins", Source::Shared(Role::Archive), true);
    s.server_has("kopiert", |_, b| {
        b.subjects("Archiv") == ["B eins"] && b.subjects("INBOX") == ["B eins"]
    });

    // In ein Ordner des anderen Kontos: Rückfrage, dann dort angehängt, Original im Papierkorb.
    let second = s.h.app.settings.accounts[1].id.clone();
    let target = folder_id(&s.h.app, &second, "Projekte/Franko");
    drag_row(&mut s, "A zwei", Source::Folder(target), false);
    s.h.until("Rückfrage", |app| app.confirm.is_some());
    assert_eq!(s.h.app.confirm.as_ref().unwrap().button, "Verschieben");
    s.h.send(Message::Action(ActionMsg::Confirm(true)));
    s.server_has("im anderen Konto", |a, b| {
        b.subjects("Projekte/Franko") == ["A zwei"] && a.subjects("Papierkorb") == ["A zwei"]
    });

    // Ordner umhängen: „Alt“ ist nicht abonniert; „Archiv/2025“ unter „Projekte/Franko“.
    let source = folder_id(&s.h.app, &first, "Archiv/2025");
    let parent = folder_id(&s.h.app, &first, "Projekte/Franko");
    for m in [
        DragMsg::Enter(Source::Folder(source)),
        DragMsg::Pressed,
        DragMsg::Moved(40.0, 300.0),
        DragMsg::Exit(Source::Folder(source)),
        DragMsg::Moved(40.0, 340.0),
        DragMsg::Enter(Source::Folder(parent)),
        DragMsg::Released,
    ] {
        s.h.send(Message::Action(ActionMsg::Drag(m)));
    }
    s.server_has("umgehängt", |a, _| {
        a.folder_state("Projekte/Franko/2025").is_some() && a.folder_state("Archiv/2025").is_none()
    });

    // Ein zugeklapptes Konto nimmt Mails über seinen Namen an (für seinen Posteingang).
    s.h.send(Message::ToggleAccount(first.clone()));
    let messages: Vec<Message> = {
        let mut ui = s.h.main_ui();
        let at = ui
            .find("Privat")
            .unwrap()
            .visible_bounds()
            .unwrap()
            .center();
        ui.point_at(at);
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: at,
        })]);
        ui.into_messages().collect()
    };
    assert!(
        messages.iter().any(|m| matches!(
            m,
            Message::Action(ActionMsg::Drag(DragMsg::Enter(Source::Role(
                0,
                Role::Inbox
            ))))
        )),
        "Kontoname als Ziel"
    );
}

/// Echte Mausereignisse auf einer gewöhnlichen Zeile (keine Konversation): Drücken beginnt Auswahl
/// und Drag & Drop, Rechtsklick öffnet ihr Kontextmenü. Bis f27ea92 wählte eine solche Zeile nur
/// aus – Ziehen, Strg/Shift-Klick und Kontextmenü gingen in der App nicht, obwohl die Tests mit
/// direkt gesendeten Nachrichten grün waren.
#[test]
fn plain_rows_start_drag_and_open_their_menu() {
    use iced::mouse::{Button, Event as Mouse};
    let s = setup(Vec::new(), None);
    let first = s.h.app.list.ids[0];
    assert!(!franko_app::reader::is_thread(first), "gewöhnliche Zeile");
    let row_height = Tokens::bundled().unwrap().size.list_row_two_line;
    let messages = |button: Button| -> Vec<Message> {
        let mut ui = s.h.main_ui();
        let list = ui
            .find(iced::widget::Id::new(main_window::ids::LIST_SCROLL))
            .unwrap()
            .bounds();
        let at = iced::Point::new(list.x + list.width / 2.0, list.y + row_height / 2.0);
        ui.point_at(at);
        ui.simulate([
            iced::Event::Mouse(Mouse::CursorMoved { position: at }),
            iced::Event::Mouse(Mouse::ButtonPressed(button)),
        ]);
        ui.into_messages().collect()
    };
    assert!(
        messages(Button::Left).iter().any(|m| matches!(
            m,
            Message::Action(ActionMsg::Drag(DragMsg::PressRow(id))) if *id == first
        )),
        "Drücken beginnt Auswahl und Ziehen"
    );
    assert!(
        messages(Button::Right).iter().any(|m| matches!(
            m,
            Message::Action(ActionMsg::RowMenu(Some(id))) if *id == first
        )),
        "Rechtsklick: Kontextmenü"
    );
}

/// Mehrfachauswahl mit Strg- und Shift-Klick und Shift+↓, Kontextmenü einer Zeile, Rückfrage
/// beim Löschen im Papierkorb, Ordneraktionen aus dem Kontextmenü.
#[test]
fn selection_context_menus_and_folder_actions() {
    let mut s = setup(Vec::new(), None);
    let ids = s.h.app.list.ids.clone();
    // Strg+Klick und Shift+Klick (Zeilen gedrückt, Umschalttasten gemeldet).
    let press = |s: &mut Setup, id: i64, m: Modifiers| {
        s.h.send(Message::Modifiers(m));
        s.h.send(Message::Action(ActionMsg::Drag(DragMsg::PressRow(id))));
        s.h.send(Message::Action(ActionMsg::Drag(DragMsg::Released)));
        s.h.send(Message::Modifiers(Modifiers::empty()));
    };
    press(&mut s, ids[0], Modifiers::empty());
    // Strg+Klick, auf dem Mac Cmd+Klick.
    press(&mut s, ids[2], Modifiers::COMMAND);
    assert_eq!(s.h.app.list.selection(), [ids[0], ids[2]]);
    press(&mut s, ids[1], Modifiers::SHIFT);
    assert_eq!(
        s.h.app.list.selection(),
        [ids[1], ids[2]],
        "Bereich ab dem letzten Klick"
    );
    press(&mut s, ids[2], Modifiers::empty());
    assert_eq!(
        s.h.app.list.selection(),
        [ids[2]],
        "Klick ohne Taste: nur diese"
    );
    s.h.send(Message::SelectMessage(ids[0]));
    s.press("Shift+↓");
    assert_eq!(s.h.app.list.selection(), [ids[0], ids[1]]);
    {
        let mut ui = s.h.main_ui();
        ui.find(main_window::selected_label(2).as_str()).unwrap();
    }

    // Kontextmenü auf einer Zeile: „Markieren“ wirkt auf die Auswahl.
    s.h.send(Message::Action(ActionMsg::RowMenu(Some(ids[0]))));
    let message = {
        let mut ui = s.h.main_ui();
        common::save_snapshot(&s.h.app, &mut ui, "m08-kontextmenue");
        ui.click("Markieren (S)").unwrap();
        ui.into_messages()
            .find(|m| matches!(m, Message::Action(ActionMsg::Run(Verb::ToggleFlag))))
            .expect("Menüeintrag")
    };
    s.h.send(message);
    assert!(s.h.app.row_menu.is_none());

    // Dasselbe ohne Maus: Menütaste öffnet, ↓ wählt, Enter führt aus, sonst geschieht nichts.
    s.press_named(Named::ContextMenu, Modifiers::empty());
    assert_eq!(s.h.app.row_menu, s.h.app.list.selected);
    let message = {
        let mut ui = s.h.main_ui();
        ui.tap_key(Named::Enter);
        for _ in 0..5 {
            ui.tap_key(Named::ArrowDown);
        }
        common::save_snapshot(&s.h.app, &mut ui, "menue-tastatur");
        ui.tap_key(Named::Enter);
        let mut messages: Vec<Message> = ui.into_messages().collect();
        assert_eq!(messages.len(), 1, "{messages:?}");
        messages.remove(0)
    };
    assert!(
        matches!(message, Message::Action(ActionMsg::Run(Verb::ToggleFlag))),
        "{message:?}"
    );
    s.h.send(message);
    assert!(s.h.app.row_menu.is_none());

    // Ordnerleiste: erst das Menü des Ordners, beim zweiten Druck das des Kontos.
    s.h.app.focus = franko_app::app::Area::Folders;
    let source = std::mem::replace(&mut s.h.app.list.source, Source::Role(0, Role::Inbox));
    s.press_named(Named::F10, Modifiers::SHIFT);
    assert_eq!(s.h.app.folder_menu, Some(s.h.app.list.source));
    s.press_named(Named::F10, Modifiers::SHIFT);
    assert_eq!((s.h.app.folder_menu, s.h.app.account_menu), (None, Some(0)));
    {
        let mut ui = s.h.main_ui();
        ui.find(main_window::MENU_SPECIAL_FOLDERS).unwrap();
    }
    s.press_named(Named::Escape, Modifiers::empty());
    assert_eq!(s.h.app.account_menu, None);
    s.h.app.list.source = source;
    // Vorschau: das „…“ der Mail; F10 das der Aktionsleiste. Es ist immer nur ein Menü offen.
    s.h.app.focus = franko_app::app::Area::Preview;
    s.press_named(Named::ContextMenu, Modifiers::empty());
    let views = |s: &Setup| s.h.app.reader(franko_app::app::Pane::Preview).unwrap().menu;
    assert!(views(&s));
    s.press_named(Named::F10, Modifiers::empty());
    assert!(!views(&s) && s.h.app.overflow);
    s.press_named(Named::Escape, Modifiers::empty());
    assert!(!s.h.app.overflow);
    s.h.app.focus = franko_app::app::Area::List;

    // Ein Klick neben ein Kontextmenü schließt es nur: Er wählt keinen Ordner und keine Zeile,
    // auch mit der rechten Taste nicht.
    s.h.send(Message::Action(ActionMsg::RowMenu(Some(ids[0]))));
    let only_closes = |messages: Vec<Message>| {
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, Message::Action(ActionMsg::CloseMenus))),
            "schließt"
        );
        assert!(
            !messages.iter().any(|m| matches!(
                m,
                Message::SelectSource(_)
                    | Message::NewMail
                    | Message::Thread(_)
                    | Message::Action(ActionMsg::Drag(_) | ActionMsg::RowMenu(_))
            )),
            "verschluckt"
        );
    };
    {
        let mut ui = s.h.main_ui();
        ui.click("Entwürfe").unwrap();
        only_closes(ui.into_messages().collect());
    }
    {
        let mut ui = s.h.main_ui();
        let at = ui
            .find("Entwürfe")
            .unwrap()
            .visible_bounds()
            .unwrap()
            .center();
        ui.point_at(at);
        ui.simulate([
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
                iced::mouse::Button::Right,
            )),
            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                iced::mouse::Button::Right,
            )),
        ]);
        only_closes(ui.into_messages().collect());
    }
    s.h.send(Message::Action(ActionMsg::CloseMenus));
    assert!(s.h.app.row_menu.is_none());
    // Ebenso das Menü eines Ordners: Ein Klick auf „Neu“ öffnet kein Fenster.
    s.h.send(Message::Thread(ThreadMsg::Menu(Some(Source::Shared(
        Role::Drafts,
    )))));
    {
        let mut ui = s.h.main_ui();
        ui.click(main_window::NEW_MAIL).unwrap();
        only_closes(ui.into_messages().collect());
    }
    s.h.send(Message::Action(ActionMsg::CloseMenus));
    assert!(s.h.app.folder_menu.is_none());
    s.h.until("zwei markiert", |app| {
        app.toast
            .as_ref()
            .is_some_and(|t| t.text == "2 Nachrichten markiert")
    });

    // Löschen im Papierkorb ist endgültig und fragt nach.
    s.h.send(Message::SelectMessage(ids[0]));
    s.press("Entf");
    s.h.send(Message::SelectSource(Source::Shared(Role::Trash)));
    s.h.until("Papierkorb", |app| {
        app.list.loaded && subjects(app).len() == 1
    });
    let id = s.h.app.list.ids[0];
    s.h.send(Message::SelectMessage(id));
    s.press("Entf");
    s.h.until("Rückfrage", |app| app.confirm.is_some());
    s.press("Esc");
    assert!(s.h.app.confirm.is_none(), "Esc bricht ab");

    // Ordneraktionen: neuer Unterordner, umbenennen, abbestellen, alle gelesen, Spam leeren.
    let first = s.first.clone();
    let franko = folder_id(&s.h.app, &first, "Projekte/Franko");
    s.h.send(Message::Thread(ThreadMsg::Menu(Some(Source::Folder(
        franko,
    )))));
    {
        let mut ui = s.h.main_ui();
        ui.find(main_window::MENU_NEW_SUBFOLDER).unwrap();
        ui.find(main_window::MENU_UNSUBSCRIBE).unwrap();
        common::save_snapshot(&s.h.app, &mut ui, "m08-ordnermenue");
    }
    s.h.send(Message::Action(ActionMsg::Folder(
        franko,
        FolderVerb::NewSubfolder,
    )));
    s.h.send(Message::Action(ActionMsg::FormName("Größer".into())));
    s.h.send(Message::Action(ActionMsg::FormSubmit));
    s.server_has("angelegt (mUTF-7)", |a, _| {
        a.folder_state("Projekte/Franko/Gr&APYA3w-er") == Some(true)
    });
    s.h.send(Message::Action(ActionMsg::Folder(
        franko,
        FolderVerb::Rename,
    )));
    s.h.send(Message::Action(ActionMsg::FormName("Neu".into())));
    s.h.send(Message::Action(ActionMsg::FormSubmit));
    s.server_has("umbenannt samt Unterordner", |a, _| {
        a.folder_state("Projekte/Neu").is_some()
            && a.folder_state("Projekte/Neu/Gr&APYA3w-er").is_some()
    });
    let inbox = folder_id(&s.h.app, &first, "INBOX");
    s.h.send(Message::Action(ActionMsg::Folder(
        inbox,
        FolderVerb::MarkAllSeen,
    )));
    s.server_has("alles gelesen", |a, _| {
        a.uids("INBOX")
            .iter()
            .all(|u| a.flags("INBOX", *u).unwrap().contains(&"\\Seen".to_owned()))
    });
    let spam = folder_id(&s.h.app, &first, "Spam");
    assert_eq!(s.a.subjects("Spam"), ["Werbung"]);
    s.h.send(Message::Action(ActionMsg::Folder(spam, FolderVerb::Empty)));
    assert!(s.h.app.confirm.is_some(), "Leeren fragt nach");
    s.h.send(Message::Action(ActionMsg::Confirm(true)));
    s.server_has("Spam geleert", |a, _| a.subjects("Spam").is_empty());
    s.h.send(Message::Action(ActionMsg::Folder(
        folder_id(&s.h.app, &first, "Archiv/2025"),
        FolderVerb::Subscribe(false),
    )));
    s.server_has("abbestellt", |a, _| {
        a.folder_state("Archiv/2025") == Some(false)
    });
}

fn render_settings(app: &Franko) -> iced_test::Simulator<'_, Message> {
    use franko_app::ui::settings_window::{self, Page};
    use franko_app::ui::toolbar_page;
    let tokens = Tokens::bundled().unwrap();
    iced_test::Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (900.0, 1000.0),
        settings_window::view(
            app.ui(),
            &app.settings,
            Page::Toolbar,
            franko_app::ui::roles_page::Context {
                toolbar: Some(toolbar_page::Context {
                    folders: &app.folders,
                    open: app.toolbar_open,
                    icon_search: &app.icon_search,
                }),
                ..Default::default()
            },
        ),
    )
}

/// Einstellungen → Aktionsleiste: Knopf anlegen, bearbeiten (Bezeichnung, Ziel, Icon-Suche,
/// Kopieren, gelesen), sortieren, ausblenden; Alt+n folgt den sichtbaren Knöpfen.
#[test]
fn toolbar_settings_page_edits_buttons() {
    use franko_app::ui::settings_window::Page;
    use franko_app::ui::toolbar_page::{self, ToolbarMsg};
    let mut s = setup(vec![role_button("Ablegen", SpecialRole::Archive)], None);
    let t = |m: ToolbarMsg| Message::Action(ActionMsg::Toolbar(m));
    s.h.send(Message::SettingsPage(Page::Toolbar));
    s.h.send(t(ToolbarMsg::Add));
    s.h.send(t(ToolbarMsg::Open(Some(1))));
    s.h.send(t(ToolbarMsg::Label(1, "Später".into())));
    s.h.send(t(ToolbarMsg::IconSearch("clo".into())));
    let message = {
        let mut ui = render_settings(&s.h.app);
        ui.find(toolbar_page::COPY).unwrap();
        common::save_snapshot(&s.h.app, &mut ui, "m08-einstellungen-aktionsleiste");
        ui.click(toolbar_page::COPY).unwrap();
        ui.into_messages().next().expect("Ankreuzfeld")
    };
    s.h.send(message);
    let choices = toolbar_page::targets(&s.h.app.settings.accounts, &s.h.app.folders);
    let projekt = choices
        .iter()
        .find(|c| c.1 == "Privat · Projekte/Franko")
        .unwrap()
        .clone();
    s.h.send(t(ToolbarMsg::Target(1, projekt)));
    s.h.send(t(ToolbarMsg::Icon(1, franko_app::icons::Icon::Clock)));
    s.h.send(t(ToolbarMsg::MarkRead(1, true)));
    s.h.send(t(ToolbarMsg::Up(1)));
    let b = &s.h.app.settings.toolbar.buttons[0];
    assert_eq!(
        (b.label.as_str(), b.icon.as_str(), b.copy, b.mark_read),
        ("Später", "clock", true, true)
    );
    assert!(
        matches!(&b.target, ButtonTarget::Folder { folder, .. } if folder == "Projekte/Franko")
    );
    // Ausgeblendet: Alt+1 gehört jetzt dem zweiten Knopf („Ablegen“).
    s.h.send(t(ToolbarMsg::Hidden(0, true)));
    s.select("B eins");
    s.press("Alt+1");
    s.server_has("abgelegt", |_, b| b.subjects("Archiv") == ["B eins"]);
    s.h.send(t(ToolbarMsg::Remove(0)));
    assert_eq!(s.h.app.settings.toolbar.buttons.len(), 1);
}
