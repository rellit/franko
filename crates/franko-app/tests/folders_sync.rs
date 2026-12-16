//! M03 in der Oberfläche: Engine je Konto, Ordner mit Ungelesen-Zählern aus dem Cache,
//! Offline-Hinweis, „Anmeldung abgelehnt“ mit neuer Passworteingabe. Gegen den Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Harness, PASSWORD, account, app, now, save_snapshot, secrets_with};
use franko_app::app::{Franko, Message};
use franko_app::sync::{CacheLocation, SyncStatus};
use franko_app::theme::Tokens;
use franko_app::ui::{main_window, passwords_window};
use franko_core::account::{Account, AccountId, Protocol};
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use iced_test::{Simulator, selector};

fn seeded_server(rt: &tokio::runtime::Runtime) -> MockServer {
    let server = rt.block_on(MockServer::start(MockConfig::default()));
    let t = now();
    for (folder, subject, flags) in [
        ("INBOX", "Hallo", &["\\Seen"][..]),
        ("INBOX", "Neu 1", &[]),
        ("INBOX", "Neu 2", &[]),
        ("Archiv/2025", "Alt", &[]),
    ] {
        server.append(
            folder,
            &sample_mail(subject, "anna@example.org", "x"),
            flags,
            t,
        );
    }
    server
}

fn setup(password: &str) -> (Harness, MockServer, Account, Arc<MemoryStore>) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = seeded_server(&rt);
    let account = account(server.port);
    let secrets = secrets_with(&account, password);
    let app = app(&account, &secrets, CacheLocation::Memory);
    (Harness::boot(app, rt), server, account, secrets)
}

fn inbox_unseen(app: &Franko, id: &AccountId) -> Option<u32> {
    app.folders
        .get(id)?
        .iter()
        .find(|f| f.info.name == "INBOX")
        .map(|f| f.unseen)
}

#[test]
fn folders_with_counters_then_offline_note() {
    let (mut h, server, account, _) = setup(PASSWORD);
    let id = account.id.clone();
    h.until("Ordner mit Zählern", |app| {
        inbox_unseen(app, &id) == Some(2)
            && app.folders.get(&id).is_some_and(|f| {
                f.iter()
                    .any(|f| f.info.name == "Archiv/2025" && f.unseen == 1)
            })
            && matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
    });
    {
        let mut ui = h.main_ui();
        for label in [
            "Privat",
            "Posteingang",
            "Gesendet",
            "Entwürfe",
            "Papierkorb",
            "Archiv",
            "2025",
            "Franko",
        ] {
            ui.find(label).unwrap_or_else(|_| panic!("{label} fehlt"));
        }
        assert!(ui.find("Alt").is_err(), "nicht abonniert");
        // Zähler: 2 im Posteingang (Konto und „Gemeinsam“), 1 in Archiv/2025.
        ui.find("2").unwrap();
        ui.find("1").unwrap();
        assert!(ui.find("Verbinde …").is_err());
        save_snapshot(&h.app, &mut ui, "ordnerleiste");
    }

    // Neue Mail per Push: Zähler steigt ohne Zutun.
    server.append(
        "INBOX",
        &sample_mail("Neu 3", "bob@example.org", "x"),
        &[],
        now(),
    );
    h.until("Zähler 3", |app| inbox_unseen(app, &id) == Some(3));

    // Netz weg: Hinweis in der Ordnerleiste, Ordner bleiben sichtbar.
    server.set_reachable(false);
    h.until("offline", |app| {
        matches!(app.sync_status.get(&id), Some(SyncStatus::Offline { .. }))
    });
    {
        let mut ui = h.main_ui();
        ui.find("Offline – Franko versucht es weiter").unwrap();
        ui.find("2025").unwrap();
        save_snapshot(&h.app, &mut ui, "ordnerleiste-offline");
    }
    server.set_reachable(true);
    h.until("wieder online", |app| {
        matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
    });
}

#[test]
fn rejected_password_can_be_entered_again() {
    let (mut h, _server, account, secrets) = setup("veraltet");
    let id = account.id.clone();
    h.until("abgelehnt", |app| {
        matches!(app.sync_status.get(&id), Some(SyncStatus::AuthRejected))
    });
    let messages: Vec<Message> = {
        let mut ui = h.main_ui();
        ui.find("Anmeldung abgelehnt").unwrap();
        save_snapshot(&h.app, &mut ui, "ordnerleiste-abgelehnt");
        ui.click(main_window::ENTER_PASSWORD).unwrap();
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
    let messages: Vec<Message> = {
        let prompt = h.app.passwords.as_ref().expect("Passwortabfrage");
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (560.0, 440.0),
            passwords_window::view(h.app.ui(), prompt),
        );
        ui.find(passwords_window::REJECTED_TITLE).unwrap();
        save_snapshot(&h.app, &mut ui, "passwort-abgelehnt");
        ui.click(selector::id("passwort-0")).unwrap();
        ui.typewrite(PASSWORD);
        ui.click(passwords_window::SUBMIT_BUTTON).unwrap();
        ui.into_messages().collect()
    };
    for m in messages {
        h.send(m);
    }
    h.until("verbunden mit neuem Passwort", |app| {
        inbox_unseen(app, &id) == Some(2)
            && matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
    });
    // Nur das IMAP-Passwort wurde ersetzt.
    let imap = secrets
        .get(&SecretKey::new(id.clone(), Protocol::Imap))
        .unwrap()
        .unwrap();
    assert_eq!(imap.expose(), PASSWORD);
    assert!(
        secrets
            .get(&SecretKey::new(id, Protocol::Smtp))
            .unwrap()
            .is_none()
    );
}

#[test]
fn restart_without_network_shows_cached_folders_at_once() {
    let root = std::env::temp_dir().join(format!("franko-app-offline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cache = CacheLocation::Disk {
        data: root.join("data"),
        cache: root.join("cache"),
    };
    // Der Server lebt in einer eigenen Laufzeit über beide „Programmstarts“ hinweg.
    let server_rt = tokio::runtime::Runtime::new().unwrap();
    let server = seeded_server(&server_rt);
    let account = account(server.port);
    let secrets = secrets_with(&account, PASSWORD);
    let id = account.id.clone();
    {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut h = Harness::boot(app(&account, &secrets, cache.clone()), rt);
        h.until("erster Abgleich", |app| inbox_unseen(app, &id) == Some(2));
    }

    server.set_reachable(false);
    let started = Instant::now();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut h = Harness::boot(app(&account, &secrets, cache), rt);
    h.until("Ordner aus dem Cache", |app| {
        inbox_unseen(app, &id) == Some(2)
    });
    let took = started.elapsed();
    eprintln!("Ordner aus dem Cache nach {took:?}");
    assert!(took < Duration::from_millis(500), "{took:?}");
    h.until("offline", |app| {
        matches!(app.sync_status.get(&id), Some(SyncStatus::Offline { .. }))
    });
    h.main_ui().find("2025").unwrap();

    // Netz zurück: Franko gleicht nach, auch was in der Zwischenzeit kam.
    server.append(
        "INBOX",
        &sample_mail("Neu 3", "bob@example.org", "x"),
        &[],
        now(),
    );
    server.set_reachable(true);
    h.until("nachsynchronisiert", |app| {
        inbox_unseen(app, &id) == Some(3)
    });
    drop(h);
    let _ = std::fs::remove_dir_all(&root);
}

/// Statusleiste: was gerade läuft, je Konto mit Ordner und Fortschritt; das Konto heißt
/// „Synchronisiere …“, solange der erste Abgleich läuft; danach „Alles aktuell · Stand …“.
#[test]
fn status_bar_shows_what_runs_per_folder() {
    use franko_app::sync::SyncUpdate;
    use franko_imap::sync::{Activity, Event, PushMode};
    use iced_test::selector::Candidate;

    let (mut h, _server, account, _) = setup(PASSWORD);
    let id = account.id.clone();
    h.until("online und fertig", |app| {
        inbox_unseen(app, &id) == Some(2)
            && matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
            && app.activity.is_empty()
    });
    let inbox = h.app.folders[&id]
        .iter()
        .find(|f| f.info.name == "INBOX")
        .unwrap()
        .id;
    let event = |e: Event| Message::Sync(id.clone(), SyncUpdate::Event(e));

    // Neue Verbindung, dann holt die Engine Köpfe im Posteingang.
    h.send(event(Event::Connecting));
    h.send(event(Event::Activity(Activity::Folder {
        folder: inbox,
        fetched: 1500,
        expected: 4200,
    })));
    assert_eq!(h.app.sync_status.get(&id), Some(&SyncStatus::Syncing));
    {
        let mut ui = h.main_ui();
        ui.find("Synchronisiere …").expect("Kontozeile");
        assert!(ui.find("Verbinde …").is_err());
        ui.find("Privat: Posteingang: 1.500 von 4.200 neuen Mails")
            .expect("Statusleiste");
        save_snapshot(&h.app, &mut ui, "statusleiste-sync");
    }

    // Eine geöffnete Mail geht vor, danach lädt die Engine Inhalte vor.
    h.send(event(Event::Activity(Activity::Body(inbox))));
    {
        let mut ui = h.main_ui();
        ui.find("Privat: Posteingang: Mail wird geladen …").unwrap();
    }
    h.send(event(Event::Online(PushMode::Idle)));
    h.send(event(Event::Activity(Activity::Prefetch {
        folder: inbox,
        done: 20,
        total: 50,
    })));
    {
        let mut ui = h.main_ui();
        assert!(ui.find("Synchronisiere …").is_err(), "online");
        ui.find("Privat: Posteingang: Inhalte 20 von 50 werden geladen")
            .unwrap();
    }

    // Fertig: nichts läuft mehr.
    h.send(event(Event::Idle));
    h.send(event(Event::Activity(Activity::Waiting)));
    let mut ui = h.main_ui();
    ui.find(|c: Candidate<'_>| match c {
        Candidate::Text { content, .. } if content.starts_with("Alles aktuell · Stand ") => {
            Some(())
        }
        _ => None,
    })
    .expect("Alles aktuell · Stand …");
    save_snapshot(&h.app, &mut ui, "statusleiste-ruhig");
}
