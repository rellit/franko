//! M07 in der Oberfläche: Rollen mit mehreren Quellordnern, Standardziel, Zähler, Ordnerbaum,
//! gemeinsamer Posteingang über mehrere Konten (mit Hauptschalter und je Konto „gehört dazu“,
//! F5), Einstellungsseiten, Kontextmenü eines Kontos und das Opt-in „Standardziele auch am Server
//! markieren“. Gegen den Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use common::{Harness, PASSWORD, account, app, now, secrets_with};
use franko_app::app::{BootConfig, Franko, Message, RoleMsg};
use franko_app::folders::Role;
use franko_app::reader::Source;
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_app::ui::settings_window::{self, Page};
use franko_app::ui::{main_window, roles_page, system_pages};
use franko_core::account::{AccountId, Protocol};
use franko_core::roles::SpecialRole;
use franko_core::secret::Secret;
use franko_core::settings::Settings;
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use franko_secrets::{SecretKey, SecretStore};
use franko_store::FolderId;

/// Ein Konto: `Gesendet` trägt `\Sent`, `Sent` heißt nur so (Vorschlag). Je eine ungelesene Mail
/// in beiden, zwei im Posteingang.
fn setup(config: MockConfig) -> (Harness, MockServer) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockServer::start(config));
    server.create_folder("Sent", None, true);
    let t = now();
    server.append(
        "INBOX",
        &sample_mail("Hallo", "anna@example.org", "x"),
        &[],
        t - 500,
    );
    server.append(
        "INBOX",
        &sample_mail("Termin", "bob@example.org", "x"),
        &[],
        t - 400,
    );
    server.append(
        "Gesendet",
        &sample_mail("Aus Franko", "tim@example.org", "x"),
        &[],
        t - 300,
    );
    server.append(
        "Sent",
        &sample_mail("Vom Handy", "tim@example.org", "x"),
        &[],
        t - 200,
    );
    let account = account(server.port);
    let secrets = secrets_with(&account, PASSWORD);
    let franko = app(&account, &secrets, CacheLocation::Memory);
    let mut h = Harness::boot(franko, rt);
    h.until("Ordner und Rollen", |app| {
        app.roles
            .values()
            .next()
            .is_some_and(|r| !r.sources(Role::Sent).is_empty())
            && folder_id(app, "Sent").is_some()
    });
    (h, server)
}

fn folder_id(app: &Franko, name: &str) -> Option<FolderId> {
    app.folders
        .values()
        .flatten()
        .find(|f| f.info.name == name)
        .map(|f| f.id)
}

fn sent_sources(app: &Franko) -> Vec<FolderId> {
    app.roles.values().next().unwrap().sources(Role::Sent)
}

fn subjects(app: &Franko) -> Vec<String> {
    app.list
        .ids
        .iter()
        .filter_map(|id| app.list.rows.get(id))
        .map(|r| r.subject_text.clone())
        .collect()
}

/// Kriterium (Oberfläche): Rolle Gesendet zeigt nach dem Anhaken Mails aus beiden Ordnern, das
/// Server-Attribut bleibt Standardziel; der Zähler der Rolle ist die Summe der Quellen; der
/// angehakte Ordner steht nicht noch einmal im Baum; die Liste zeigt das Ordner-Etikett.
#[test]
fn role_with_two_sources_counter_and_tree() {
    let (mut h, _server) = setup(MockConfig::default());
    let gesendet = folder_id(&h.app, "Gesendet").unwrap();
    let sent = folder_id(&h.app, "Sent").unwrap();
    assert_eq!(
        sent_sources(&h.app),
        [gesendet],
        "Vorschlag wirkt nicht von selbst"
    );
    let roles = h.app.roles.values().next().unwrap();
    assert_eq!(roles.target(Role::Sent), Some(gesendet));

    h.send(Message::SelectSource(Source::Role(0, Role::Sent)));
    h.until("eine Mail", |app| {
        app.list.loaded && subjects(app) == ["Aus Franko"]
    });
    assert!(!h.app.list_labels());
    {
        let mut ui = h.main_ui();
        ui.find("Sent").expect("nicht zugeordnet: im Baum");
    }

    h.send(Message::Roles(RoleMsg::Source(
        0,
        SpecialRole::Sent,
        "Sent".into(),
        true,
    )));
    assert_eq!(sent_sources(&h.app), [gesendet, sent]);
    let roles = h.app.roles.values().next().unwrap();
    assert_eq!(
        roles.target(Role::Sent),
        Some(gesendet),
        "Ziel bleibt der Server-Ordner"
    );
    assert_eq!(
        h.app.settings.accounts[0].folders.sent.added,
        ["Sent".to_owned()],
        "gespeichert"
    );
    h.until("beide Ordner", |app| {
        app.list.loaded && subjects(app) == ["Vom Handy", "Aus Franko"]
    });
    assert!(h.app.list_labels(), "Etikett des Quellordners");
    // Die Zähler kommen getrennt von der Liste; auf langsamen Runnern (macOS) erst danach.
    h.until("Zähler beider Quellen", |app| {
        app.folders
            .values()
            .flatten()
            .filter(|f| f.id == gesendet || f.id == sent)
            .map(|f| f.unseen)
            .sum::<u32>()
            == 2
    });
    {
        let mut ui = h.main_ui();
        // Zähler der Rolle: je eine ungelesene Mail in beiden Quellen.
        ui.find("2").expect("Summe der Quellen");
        ui.find(main_window::SEVERAL_SOURCES)
            .expect_err("Tooltip erst beim Überfahren");
        assert!(ui.find("Sent").is_ok(), "Etikett in der Liste");
        common::save_snapshot(&h.app, &mut ui, "rolle-zwei-quellen");
    }
    let tree_entries = h.app.folders.values().next().unwrap();
    let roles = h.app.roles.values().next().unwrap();
    let account = &h.app.settings.accounts[0];
    let items = franko_app::folders::account_tree(tree_entries, roles, &account.folders);
    assert!(
        !items.iter().any(|i| matches!(
            i,
            franko_app::folders::TreeItem::Folder { folder, .. } if folder.info.name == "Sent"
        )),
        "zugeordnet: nicht doppelt"
    );

    // Doppelt zeigen erlauben.
    h.send(Message::Roles(RoleMsg::HideAssigned(0, false)));
    let roles = h.app.roles.values().next().unwrap();
    let items = franko_app::folders::account_tree(
        h.app.folders.values().next().unwrap(),
        roles,
        &h.app.settings.accounts[0].folders,
    );
    assert!(items.iter().any(|i| matches!(
        i,
        franko_app::folders::TreeItem::Folder { folder, .. } if folder.info.name == "Sent"
    )));

    // Ziel umstellen und wieder abwählen.
    h.send(Message::Roles(RoleMsg::Target(
        0,
        SpecialRole::Sent,
        "Sent".into(),
    )));
    assert_eq!(
        h.app.roles.values().next().unwrap().target(Role::Sent),
        Some(sent)
    );
    h.send(Message::Roles(RoleMsg::Source(
        0,
        SpecialRole::Sent,
        "Sent".into(),
        false,
    )));
    assert_eq!(sent_sources(&h.app), [gesendet]);
    assert_eq!(
        h.app.roles.values().next().unwrap().target(Role::Sent),
        Some(gesendet)
    );
}

/// Kriterium (vorbereitet für M08): „In eine Rolle verschieben“ schreibt ins Standardziel.
#[test]
fn move_target_of_a_role_is_the_default() {
    let (mut h, _server) = setup(MockConfig::default());
    h.send(Message::Roles(RoleMsg::Source(
        0,
        SpecialRole::Sent,
        "Sent".into(),
        true,
    )));
    let roles = h.app.roles.values().next().unwrap();
    let gesendet = folder_id(&h.app, "Gesendet").unwrap();
    assert_eq!(roles.target(Role::Sent), Some(gesendet));
    assert_eq!(roles.target(Role::Archive), folder_id(&h.app, "Archiv"));
    assert_eq!(roles.target(Role::Inbox), folder_id(&h.app, "INBOX"));
    // Ein Ordner der Rolle, der nicht Ziel ist, bekommt nichts.
    assert_ne!(roles.target(Role::Sent), folder_id(&h.app, "Sent"));
}

/// Kriterium: Opt-in „am Server markieren“ setzt das Attribut nur bei Zustimmung – geprüft am
/// Zustand des (Mock-)Servers. Ohne METADATA ist die Option gesperrt.
#[test]
fn mark_on_server_only_with_consent() {
    let (mut h, server) = setup(MockConfig {
        metadata: true,
        ..MockConfig::default()
    });
    h.until("Fähigkeiten bekannt", |app| !app.features.is_empty());
    let setmetadata = || {
        server
            .commands()
            .iter()
            .filter(|c| c.starts_with("SETMETADATA"))
            .count()
    };

    // Ziel ohne Attribut wählen – ohne Zustimmung geht nichts an den Server.
    h.send(Message::Roles(RoleMsg::Target(
        0,
        SpecialRole::Sent,
        "Sent".into(),
    )));
    h.send(Message::Roles(RoleMsg::Shared(SpecialRole::Archive, true)));
    std::thread::sleep(std::time::Duration::from_millis(300));
    h.eventually("nichts", |_| true);
    assert_eq!(setmetadata(), 0);
    assert_eq!(server.special_use("Sent"), None);

    // Zustimmung: das Ziel wird am Server markiert, die Ordnerliste übernimmt es.
    {
        let mut ui = settings_ui(&h.app);
        ui.click(roles_page::MARK_ON_SERVER).unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(matches!(
            messages[..],
            [Message::Roles(RoleMsg::MarkOnServer(0, true))]
        ));
    }
    h.send(Message::Roles(RoleMsg::MarkOnServer(0, true)));
    h.eventually("am Server markiert", |_| {
        server.special_use("Sent").as_deref() == Some("\\Sent")
    });
    assert_eq!(setmetadata(), 1, "nur das Ziel ohne Attribut");
    h.until("Cache kennt das Attribut", |app| {
        app.folders
            .values()
            .flatten()
            .any(|f| f.info.name == "Sent" && f.info.special_use.as_deref() == Some("\\Sent"))
    });

    // Ohne METADATA: Option gesperrt, Hinweis.
    let (h2, _server2) = setup(MockConfig::default());
    let mut h2 = h2;
    h2.until("Fähigkeiten bekannt", |app| !app.features.is_empty());
    let mut ui = settings_ui(&h2.app);
    ui.find(roles_page::MARK_UNSUPPORTED).expect("Hinweis");
    ui.click(roles_page::MARK_ON_SERVER).unwrap();
    assert!(ui.into_messages().next().is_none(), "gesperrt");
}

fn settings_ui(app: &Franko) -> iced_test::Simulator<'_, Message> {
    settings_page_ui(app, Page::Folders(0))
}

fn settings_page_ui(app: &Franko, page: Page) -> iced_test::Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    let ctx = roles_page::Context {
        roles: app.roles.values().next(),
        folders: app.folders.values().next().map(Vec::as_slice),
        mark_supported: app.features.values().next().map(|f| f.mark_special_use),
        assign: Some(&app.assign),
        ..roles_page::Context::default()
    };
    iced_test::Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1100.0, 1400.0),
        settings_window::view(app.ui(), &app.settings, page, ctx),
    )
}

/// Einstellungsseite headless: Rollen, Herkunft, Haken, Ziel, „Weiteren Ordner zuordnen“,
/// gemeinsame Ansicht (Auswahl unter „Allgemein“, je Konto nur „gehört dazu“, F5).
#[test]
fn settings_page_shows_and_changes_roles() {
    let (mut h, _server) = setup(MockConfig::default());
    {
        let mut ui = settings_ui(&h.app);
        for text in [
            "Sonderordner · Privat",
            "\\Sent vom Server",
            roles_page::SUGGESTION,
            roles_page::TARGET,
            roles_page::HIDE_ASSIGNED,
            roles_page::MARK_ON_SERVER,
            roles_page::SHARED,
            roles_page::IN_SHARED,
            roles_page::CHOSEN_IN,
            "Spam",
        ] {
            ui.find(text).unwrap_or_else(|_| panic!("{text} fehlt"));
        }
        // „Spam“ hat am Mock-Server keinen Ordner.
        ui.find(roles_page::NONE_FOUND).expect("Rolle ohne Ordner");
        // Die Ordner der gemeinsamen Ansicht stehen nur noch unter „Allgemein“.
        assert!(ui.find(roles_page::SHARED_OFF).is_err());
        common::save_snapshot(&h.app, &mut ui, "einstellungen-sonderordner");
        ui.click("Sent").unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(&messages[..], [Message::Roles(RoleMsg::Source(0, SpecialRole::Sent, name, true))] if name == "Sent"),
            "{messages:?}"
        );
    }
    {
        let mut ui = settings_ui(&h.app);
        ui.click(roles_page::IN_SHARED).unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(messages[..], [Message::Roles(RoleMsg::InShared(0, false))]),
            "{messages:?}"
        );
    }
    {
        // Der Link führt zur Seite „Allgemein“.
        let mut ui = settings_ui(&h.app);
        ui.click(roles_page::GENERAL_LINK).unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(messages[..], [Message::SettingsPage(Page::General)]),
            "{messages:?}"
        );
    }

    // „Allgemein“: Hauptschalter und die Ordner der gemeinsamen Ansicht.
    {
        let mut ui = settings_page_ui(&h.app, Page::General);
        for text in [
            system_pages::SHARED_ON,
            system_pages::SHARED_HINT,
            "Posteingang",
            "Gesendet",
            "Papierkorb",
        ] {
            ui.find(text).unwrap_or_else(|_| panic!("{text} fehlt"));
        }
        ui.click(system_pages::SHARED_ON).unwrap();
        ui.click("Archiv").unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(
                messages[..],
                [
                    Message::Roles(RoleMsg::SharedOn(false)),
                    Message::Roles(RoleMsg::Shared(SpecialRole::Archive, true))
                ]
            ),
            "{messages:?}"
        );
    }

    // Ausgeschaltet: Die Ordner sind gesperrt, die Kontoseite weist auf „Allgemein“ hin.
    h.send(Message::Roles(RoleMsg::SharedOn(false)));
    assert!(!h.app.settings.shared.enabled);
    {
        let mut ui = settings_page_ui(&h.app, Page::General);
        ui.click("Archiv").unwrap();
        assert!(ui.into_messages().next().is_none(), "gesperrt");
    }
    {
        let mut ui = settings_ui(&h.app);
        ui.find(roles_page::SHARED_OFF).expect("Hinweis");
        assert!(ui.find(roles_page::CHOSEN_IN).is_err());
        ui.click(roles_page::IN_SHARED).unwrap();
        assert!(ui.into_messages().next().is_none(), "gesperrt");
        let mut ui = settings_ui(&h.app);
        ui.click(roles_page::TURN_ON).unwrap();
        let messages: Vec<Message> = ui.into_messages().collect();
        assert!(
            matches!(messages[..], [Message::SettingsPage(Page::General)]),
            "{messages:?}"
        );
    }
    h.send(Message::Roles(RoleMsg::SharedOn(true)));

    // Beliebigen Ordner zuordnen.
    h.send(Message::Roles(RoleMsg::PickRole(SpecialRole::Junk)));
    h.send(Message::Roles(RoleMsg::PickFolder(
        "Projekte/Franko".into(),
    )));
    h.send(Message::Roles(RoleMsg::Assign(0)));
    let roles = h.app.roles.values().next().unwrap();
    assert_eq!(
        roles.sources(Role::Junk),
        [folder_id(&h.app, "Projekte/Franko").unwrap()]
    );
    {
        let mut ui = settings_ui(&h.app);
        ui.find(roles_page::ADDED)
            .expect("Herkunft „von dir zugeordnet“");
    }

    // Gemeinsame Ansicht: Archiv dazu, Gesendet weg.
    h.send(Message::Roles(RoleMsg::Shared(SpecialRole::Archive, true)));
    h.send(Message::Roles(RoleMsg::Shared(SpecialRole::Sent, false)));
    assert_eq!(
        h.app.settings.shared.roles,
        [SpecialRole::Drafts, SpecialRole::Archive]
    );
    // Mit nur einem Konto steht „Gemeinsam“ nicht in der Ordnerleiste.
    assert!(h.app.shared_view().is_empty());
    let mut ui = h.main_ui();
    assert!(ui.find("GEMEINSAM").is_err());
    ui.find("Archiv").expect("Archiv im Baum des Kontos");
}

/// Kontextmenü eines Kontos: „Sonderordner …“ öffnet die Seite, „Alle Ordner anzeigen“ zeigt
/// nicht abonnierte Ordner.
#[test]
fn account_menu_opens_page_and_shows_all_folders() {
    let (mut h, _server) = setup(MockConfig::default());
    h.send(Message::Roles(RoleMsg::Menu(Some(0))));
    {
        let mut ui = h.main_ui();
        ui.find(main_window::MENU_SPECIAL_FOLDERS).unwrap();
        ui.find(main_window::MENU_ALL_FOLDERS).unwrap();
        assert!(ui.find("Alt").is_err(), "nicht abonniert");
    }
    h.send(Message::Roles(RoleMsg::ShowAll(0)));
    assert!(h.app.account_menu.is_none());
    assert!(h.app.settings.accounts[0].folders.show_all);
    {
        let mut ui = h.main_ui();
        ui.find("Alt").expect("nicht abonnierter Ordner sichtbar");
    }
    h.send(Message::Roles(RoleMsg::Menu(Some(0))));
    let _ = h.app.update(Message::Roles(RoleMsg::Open(0)));
    assert_eq!(h.app.settings_page, Page::Folders(0));
    assert!(h.app.account_menu.is_none());
}

/// Kriterium: Der gemeinsame Posteingang zeigt Mails aller Konten mit Kontostreifen, nach Datum
/// sortiert.
#[test]
fn shared_inbox_spans_accounts_sorted_by_date() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let a = rt.block_on(MockServer::start(MockConfig::default()));
    let b = rt.block_on(MockServer::start(MockConfig::default()));
    let t = now();
    a.append(
        "INBOX",
        &sample_mail("A alt", "x@example.org", "x"),
        &[],
        t - 900,
    );
    b.append(
        "INBOX",
        &sample_mail("B mittel", "y@example.org", "x"),
        &[],
        t - 600,
    );
    a.append(
        "INBOX",
        &sample_mail("A neu", "x@example.org", "x"),
        &[],
        t - 300,
    );
    b.append(
        "INBOX",
        &sample_mail("B neuest", "y@example.org", "x"),
        &[],
        t - 100,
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
    h.until("vier Mails aus zwei Konten", |app| {
        app.list.source == Source::Shared(Role::Inbox) && subjects(app).len() == 4
    });
    assert_eq!(subjects(&h.app), ["B neuest", "A neu", "B mittel", "A alt"]);
    // Jede Zeile gehört zu ihrem Konto (Kontostreifen in dessen Farbe).
    let accounts: Vec<usize> = h
        .app
        .list
        .ids
        .iter()
        .filter_map(|id| h.app.list.rows.get(id))
        .map(|r| {
            h.app
                .settings
                .accounts
                .iter()
                .position(|acc| {
                    h.app
                        .folders
                        .get(&acc.id)
                        .is_some_and(|l| l.iter().any(|f| f.id == r.folder))
                })
                .unwrap()
        })
        .collect();
    assert_eq!(accounts, [1, 0, 1, 0]);
    {
        let mut ui = h.main_ui();
        ui.find("Projekte").expect("zweites Konto im Baum");
        ui.find("GEMEINSAM").expect("ab zwei Konten: Gemeinsam");
        common::save_snapshot(&h.app, &mut ui, "gemeinsamer-posteingang");
    }

    // Gemeinsamer Posteingang abgeschaltet: Die Liste wechselt zum Posteingang des ersten Kontos,
    // Gesendet und Entwürfe bleiben gemeinsam.
    h.send(Message::Roles(RoleMsg::SharedInbox(false)));
    assert!(!h.app.settings.shared.inbox);
    assert_eq!(h.app.shared_view(), [Role::Sent, Role::Drafts]);
    assert_eq!(h.app.list.source, Source::Role(0, Role::Inbox));
    h.until("Posteingang des ersten Kontos", |app| {
        app.list.loaded && subjects(app) == ["A neu", "A alt"]
    });
    // Ohne gemeinsame Rollen verschwindet der Abschnitt ganz.
    h.send(Message::Roles(RoleMsg::Shared(SpecialRole::Sent, false)));
    h.send(Message::Roles(RoleMsg::Shared(SpecialRole::Drafts, false)));
    assert!(h.app.shared_view().is_empty());
    assert!(h.main_ui().find("GEMEINSAM").is_err());
    // Wieder an: Er ist zurück, die gewählte Ansicht bleibt.
    h.send(Message::Roles(RoleMsg::SharedInbox(true)));
    assert_eq!(h.app.shared_view(), [Role::Inbox]);
    assert_eq!(h.app.list.source, Source::Role(0, Role::Inbox));
}

/// F5: Hauptschalter unter „Allgemein“, je Konto „gehört dazu“. Drei Konten mit je einer
/// ungelesenen Mail im Posteingang.
#[test]
fn shared_view_switch_and_members() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let t = now();
    let names = ["Privat", "Projekte", "Verein"];
    let mut servers = Vec::new();
    let mut settings = Settings::default();
    let mut accounts = Vec::new();
    for (n, name) in names.into_iter().enumerate() {
        let server = rt.block_on(MockServer::start(MockConfig::default()));
        server.append(
            "INBOX",
            &sample_mail(&format!("Mail {name}"), "x@example.org", "x"),
            &[],
            t - 100 * (n as i64 + 1),
        );
        let mut acc = account(server.port);
        if n > 0 {
            acc.id = AccountId::from_random([n as u8 + 20; 8]);
        }
        acc.display_name = name.into();
        acc.color = n;
        accounts.push(acc);
        servers.push(server);
    }
    let secrets = secrets_with(&accounts[0], PASSWORD);
    for acc in &accounts[1..] {
        secrets
            .set(
                &SecretKey::new(acc.id.clone(), Protocol::Imap),
                &acc.display_name,
                &Secret::new(PASSWORD),
            )
            .unwrap();
    }
    for acc in accounts {
        settings.upsert_account(acc);
    }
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
    h.until("drei Mails aus drei Konten", |app| {
        app.list.source == Source::Shared(Role::Inbox) && subjects(app).len() == 3
    });
    h.until("Zähler aller Konten", |app| app.inbox_unread() == 3);
    {
        let mut ui = h.main_ui();
        ui.find("3").expect("Zähler des gemeinsamen Posteingangs");
    }

    // Verein gehört nicht mehr dazu: Seine Mail fehlt, „Gemeinsam“ bleibt mit zwei Konten.
    h.send(Message::Roles(RoleMsg::InShared(2, false)));
    assert!(!h.app.settings.accounts[2].in_shared);
    assert_eq!(h.app.list.source, Source::Shared(Role::Inbox));
    h.until("nur noch zwei Konten", |app| {
        app.list.loaded && subjects(app) == ["Mail Privat", "Mail Projekte"]
    });
    {
        let mut ui = h.main_ui();
        ui.find("GEMEINSAM").expect("zwei Konten gehören dazu");
        ui.find("2").expect("Zähler ohne Verein");
        assert!(ui.find("3").is_err());
        ui.find("Verein").expect("das Konto bleibt im Baum");
    }
    // Der Infobereich zählt weiter alle Konten.
    assert_eq!(h.app.inbox_unread(), 3);

    // Nur noch ein Konto dabei: „Gemeinsam“ verschwindet, die Liste geht zum ersten Konto.
    h.send(Message::Roles(RoleMsg::InShared(1, false)));
    assert!(h.app.shared_view().is_empty());
    assert_eq!(h.app.list.source, Source::Role(0, Role::Inbox));
    assert!(h.main_ui().find("GEMEINSAM").is_err());

    // Wieder dabei, dann Hauptschalter aus: Der Bereich ist weg, die Auswahl bleibt.
    h.send(Message::Roles(RoleMsg::InShared(1, true)));
    assert_eq!(h.app.shared_view(), [Role::Inbox, Role::Sent, Role::Drafts]);
    h.send(Message::SelectSource(Source::Shared(Role::Inbox)));
    h.send(Message::Roles(RoleMsg::SharedOn(false)));
    assert!(!h.app.settings.shared.enabled);
    assert!(h.app.shared_view().is_empty());
    assert_eq!(h.app.list.source, Source::Role(0, Role::Inbox));
    assert!(h.app.settings.shared.inbox);
    assert_eq!(
        h.app.settings.shared.roles,
        [SpecialRole::Sent, SpecialRole::Drafts]
    );
    h.send(Message::Roles(RoleMsg::SharedOn(true)));
    assert_eq!(h.app.shared_view(), [Role::Inbox, Role::Sent, Role::Drafts]);
    drop(servers);
}
