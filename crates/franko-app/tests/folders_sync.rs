//! M03 in der Oberfläche: Engine je Konto, Ordner mit Ungelesen-Zählern aus dem Cache,
//! Offline-Hinweis, „Anmeldung abgelehnt“ mit neuer Passworteingabe. Gegen den Mock-IMAP-Server.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use franko_app::app::{BootConfig, Franko, Message};
use franko_app::sync::{CacheLocation, SyncStatus};
use franko_app::theme::Tokens;
use franko_app::ui::{main_window, passwords_window};
use franko_core::account::{Account, AccountId, Identity, Protocol, Security, ServerConfig};
use franko_core::secret::Secret;
use franko_core::settings::Settings;
use franko_imap::testing::{MockConfig, MockServer, sample_mail};
use franko_net::fingerprint;
use franko_net::testing::cert;
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use futures::StreamExt as _;
use iced::Task;
use iced_test::{Simulator, selector};
use tokio::sync::mpsc;

const PASSWORD: &str = "franko-test";

/// Führt Tasks nebenläufig aus (Engines liefern endlos Ereignisse) und reicht ihre Nachrichten
/// an die App weiter.
struct Harness {
    rt: tokio::runtime::Runtime,
    app: Franko,
    tx: mpsc::UnboundedSender<Message>,
    rx: mpsc::UnboundedReceiver<Message>,
}

impl Harness {
    fn boot(app: Franko, rt: tokio::runtime::Runtime) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let (app, task) = app.boot();
        let h = Self { rt, app, tx, rx };
        h.spawn(task);
        h
    }

    fn spawn(&self, task: Task<Message>) {
        let Some(mut stream) = iced_runtime::task::into_stream(task) else {
            return;
        };
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            while let Some(action) = stream.next().await {
                if let iced_runtime::Action::Output(m) = action {
                    let _ = tx.send(m);
                }
            }
        });
    }

    fn send(&mut self, message: Message) {
        let task = self.app.update(message);
        self.spawn(task);
    }

    /// Arbeitet Nachrichten ab, bis `done` stimmt.
    fn until(&mut self, what: &str, done: impl Fn(&Franko) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done(&self.app) {
            let left = deadline.saturating_duration_since(Instant::now());
            let rx = &mut self.rx;
            let m = self
                .rt
                .block_on(async { tokio::time::timeout(left, rx.recv()).await })
                .unwrap_or_else(|_| panic!("Zeitüberschreitung: {what}"))
                .expect("Kanal offen");
            self.send(m);
        }
    }

    fn main_ui(&self) -> Simulator<'_, Message> {
        let tokens = Tokens::bundled().unwrap();
        Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (1440.0, 900.0),
            self.app.main_view(),
        )
    }
}

fn save_snapshot(app: &Franko, ui: &mut Simulator<'_, Message>, name: &str) {
    let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") else {
        return;
    };
    let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
    let _ = snapshot.matches_image(std::path::Path::new(&dir).join(format!("{name}.png")));
}

fn account(port: u16) -> Account {
    let mut imap = ServerConfig::new(Protocol::Imap);
    imap.host = "localhost".into();
    imap.port = port;
    imap.security = Security::Tls;
    imap.username = "tim@example.org".into();
    // Wie nach „Diesem Zertifikat vertrauen“ im Assistenten.
    imap.trusted_certs = vec![fingerprint(&cert("server-a"))];
    let mut a = Account {
        id: AccountId::from_random([9; 8]),
        display_name: "Privat".into(),
        imap,
        ..Account::default()
    };
    a.identities.push(Identity {
        name: "Tim".into(),
        address: "tim@example.org".into(),
        reply_to: None,
    });
    a
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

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

fn app(account: &Account, secrets: &Arc<MemoryStore>, cache: CacheLocation) -> Franko {
    let mut settings = Settings::default();
    settings.upsert_account(account.clone());
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: None,
        started: Instant::now(),
        startup_probe: false,
        secrets: Some(secrets.clone()),
        cache,
    })
    .unwrap()
}

fn secrets_with(account: &Account, password: &str) -> Arc<MemoryStore> {
    let secrets = Arc::new(MemoryStore::default());
    secrets
        .set(
            &SecretKey::new(account.id.clone(), Protocol::Imap),
            "Privat",
            &Secret::new(password),
        )
        .unwrap();
    secrets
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
