//! Ordnerleiste: Reihenfolge der Konten ändern, Konten und Ordner auf- und zuklappen – beides
//! überlebt den Neustart.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use common::{Harness, PASSWORD, account, secrets_with};
use franko_app::app::{Area, BootConfig, Franko, Message, RoleMsg, SystemMsg, WindowKind};
use franko_app::folders::Role;
use franko_app::reader::Source;
use franko_app::settings_file;
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_app::ui::main_window;
use franko_app::ui::settings_window::Page;
use franko_core::account::{Account, AccountId, Protocol};
use franko_core::secret::Secret;
use franko_core::settings::Settings;
use franko_imap::testing::{MockConfig, MockServer};
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced_test::selector;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn boot(settings: Settings, path: &Path, secrets: &Arc<MemoryStore>) -> Harness {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let franko = Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: Some(path.to_owned()),
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: Some(Arc::<MemoryStore>::clone(secrets)),
        cache: CacheLocation::Memory,
    })
    .unwrap();
    let mut h = Harness::boot(franko, rt);
    h.until("Ordner beider Konten", |app| {
        app.roles.len() == 2 && app.folders.values().all(|f| f.len() > 3)
    });
    h
}

fn names(app: &Franko) -> Vec<&str> {
    app.settings
        .accounts
        .iter()
        .map(|a| a.display_name.as_str())
        .collect()
}

/// Klickt in der Hauptansicht und reicht die Nachrichten weiter.
fn click<S>(h: &mut Harness, target: S)
where
    S: iced_test::Selector + Send,
    S::Output: selector::Bounded + Clone + Send + Sync + 'static,
{
    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        assert!(ui.click(target).is_ok(), "Ziel nicht sichtbar");
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
}

#[test]
fn account_order_and_collapsed_entries_survive_a_restart() {
    let servers = tokio::runtime::Runtime::new().unwrap();
    let dir = Dir(std::env::temp_dir().join(format!("franko-leiste-{}", std::process::id())));
    let path = dir.0.join("settings.toml");
    let mut accounts: Vec<Account> = Vec::new();
    let mut running = Vec::new();
    for (n, name) in ["Privat", "Verein"].into_iter().enumerate() {
        let server = servers.block_on(MockServer::start(MockConfig::default()));
        server.create_folder("Projekte", None, true);
        server.create_folder("Projekte/Franko", None, true);
        let mut a = account(server.port);
        a.id = AccountId::from_random([n as u8 + 40; 8]);
        a.display_name = name.into();
        accounts.push(a);
        running.push(server);
    }
    let secrets = secrets_with(&accounts[0], PASSWORD);
    secrets
        .set(
            &SecretKey::new(accounts[1].id.clone(), Protocol::Imap),
            "Verein",
            &Secret::new(PASSWORD),
        )
        .unwrap();
    let (first, second) = (accounts[0].id.clone(), accounts[1].id.clone());
    let mut settings = Settings::default();
    settings.shared.enabled = false;
    settings.accounts = accounts;
    let mut h = boot(settings, &path, &secrets);

    // Reihenfolge: Ansicht und Einstellungsseite bleiben beim selben Konto.
    h.send(Message::SelectSource(Source::Role(1, Role::Inbox)));
    h.app.settings_page = Page::Account(1);
    h.send(Message::Roles(RoleMsg::Menu(Some(1))));
    {
        let mut ui = h.main_ui();
        assert!(ui.find(main_window::MOVE_DOWN).is_err(), "schon das letzte");
    }
    {
        let mut ui = h.main_ui();
        common::save_snapshot(&h.app, &mut ui, "leiste-kontomenue");
    }
    click(&mut h, main_window::MOVE_UP);
    assert_eq!(names(&h.app), ["Verein", "Privat"]);
    assert_eq!(h.app.list.source, Source::Role(0, Role::Inbox));
    assert_eq!(h.app.settings_page, Page::Account(0));
    assert!(h.app.account_menu.is_none());
    // Am Rand geschieht nichts.
    h.send(Message::System(SystemMsg::MoveAccount(
        second.clone(),
        true,
    )));
    h.send(Message::System(SystemMsg::MoveAccount(
        first.clone(),
        false,
    )));
    assert_eq!(names(&h.app), ["Verein", "Privat"]);

    // Pfeil am Ordner: klappt, ohne den Ordner zu wählen.
    h.main_ui().find("Franko").expect("Unterordner sichtbar");
    click(
        &mut h,
        selector::id(main_window::fold_id(&second, "Projekte")),
    );
    assert!(
        h.app.settings.accounts[0]
            .folders
            .collapsed
            .contains("Projekte")
    );
    assert_eq!(h.app.list.source, Source::Role(0, Role::Inbox));
    {
        let mut ui = h.main_ui();
        common::save_snapshot(&h.app, &mut ui, "leiste-ordner-zu");
    }
    // Konto zuklappen.
    click(&mut h, "Privat");
    assert!(h.app.settings.accounts[1].collapsed);
    let shown = |h: &Harness, text: &str| h.main_ui().find(text).is_ok();
    assert!(shown(&h, "Projekte"));
    drop(h);

    let loaded = settings_file::load(&path).settings;
    let mut h = boot(loaded, &path, &secrets);
    assert_eq!(names(&h.app), ["Verein", "Privat"]);
    assert!(h.app.settings.accounts[1].collapsed);
    assert!(shown(&h, "Projekte"));
    let count = |h: &Harness| {
        let a = &h.app.settings.accounts[0];
        franko_app::folders::open_tree(&h.app.folders[&a.id], &h.app.roles[&a.id], &a.folders).len()
    };
    let shut = count(&h);

    // Tastatur: → klappt den gewählten Ordner auf, ← wieder zu.
    let projects = h.app.folders[&second]
        .iter()
        .find(|f| f.info.name == "Projekte")
        .unwrap()
        .id;
    h.send(Message::SelectSource(Source::Folder(projects)));
    let window = iced::window::Id::unique();
    h.send(Message::WindowOpened(window, WindowKind::Main));
    h.app.focus = Area::Folders;
    let mut press = |n| {
        h.send(Message::Key(window, Key::Named(n), Modifiers::empty()));
        count(&h)
    };
    assert_eq!(press(Named::ArrowLeft), shut, "schon zu");
    assert_eq!(press(Named::ArrowRight), shut + 1);
    assert_eq!(press(Named::ArrowLeft), shut);
    assert_eq!(press(Named::ArrowRight), shut + 1);
    let stored = settings_file::load(&path).settings;
    assert!(stored.accounts[0].folders.collapsed.is_empty());
}
