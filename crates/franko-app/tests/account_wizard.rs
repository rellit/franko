//! M02: Konto über den Assistenten anlegen – Verbindungstest gegen Mock-Server, Zertifikatsdialog,
//! Speichern ohne Passwort in der Datei, Neustart mit Passwort aus dem Speicher.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Instant;

use franko_app::app::{BootConfig, Franko, Message, SecretsReady};
use franko_app::theme::Tokens;
use franko_app::ui::{account_window, main_window, passwords_window};
use franko_app::wizard::{Field, TestStatus, WizardMessage};
use franko_core::account::{Protocol, Security};
use franko_core::settings::Settings;
use franko_net::fingerprint;
use franko_net::testing::cert;
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use futures::StreamExt as _;
use iced::Task;
use iced_test::{Simulator, selector};

const PASSWORD: &str = "franko-test";
const ADDRESS: &str = "tim@example.org";

struct Harness {
    rt: tokio::runtime::Runtime,
    app: Franko,
    store: Arc<MemoryStore>,
    path: std::path::PathBuf,
}

fn temp_settings(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("franko-wizard-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("settings.toml")
}

fn franko(settings: Settings, path: std::path::PathBuf, store: Arc<MemoryStore>) -> Franko {
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: Some(path),
        started: Instant::now(),
        startup_probe: false,
        locale: Some("de-DE".into()),
        secrets: Some(store),
        cache: franko_app::sync::CacheLocation::Off,
    })
    .unwrap()
}

impl Harness {
    fn new(name: &str) -> Self {
        let path = temp_settings(name);
        let store = Arc::new(MemoryStore::default());
        Self {
            rt: tokio::runtime::Runtime::new().unwrap(),
            app: franko(Settings::default(), path.clone(), store.clone()),
            store,
            path,
        }
    }

    /// Führt eine Nachricht aus, samt aller Tasks und der Nachrichten, die daraus entstehen.
    fn send(&mut self, message: Message) {
        let mut queue = vec![message];
        while let Some(m) = queue.pop() {
            let task = self.app.update(m);
            queue.extend(self.run(task));
        }
    }

    fn run(&self, task: Task<Message>) -> Vec<Message> {
        let Some(stream) = iced_runtime::task::into_stream(task) else {
            return Vec::new();
        };
        self.rt.block_on(
            stream
                .filter_map(|action| async move {
                    match action {
                        iced_runtime::Action::Output(m) => Some(m),
                        _ => None,
                    }
                })
                .collect(),
        )
    }

    /// Bedient das Assistentenfenster headless und liefert die erzeugten Nachrichten.
    fn wizard_ui(&self, interact: impl FnOnce(&mut Simulator<'_, Message>)) -> Vec<Message> {
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (760.0, 1400.0),
            account_window::view(self.app.ui(), self.app.wizard.as_ref().unwrap()),
        );
        interact(&mut ui);
        ui.into_messages().collect()
    }

    fn type_into(&mut self, id: &'static str, text: &str) {
        let messages = self.wizard_ui(|ui| {
            ui.click(selector::id(id))
                .unwrap_or_else(|_| panic!("Feld {id}"));
            ui.typewrite(text);
        });
        assert!(!messages.is_empty(), "Feld {id} meldet keine Eingabe");
        for m in messages {
            self.send(m);
        }
    }

    fn click(&mut self, label: &str) {
        let label = label.to_owned();
        let messages = self.wizard_ui(|ui| {
            ui.click(label.as_str())
                .unwrap_or_else(|_| panic!("Knopf {label}"));
        });
        for m in messages {
            self.send(m);
        }
    }
}

/// Zum Ansehen: `FRANKO_SNAPSHOT_DIR=… cargo test -p franko-app --test account_wizard`.
fn save_snapshot(app: &Franko, ui: &mut Simulator<'_, Message>, name: &str) {
    let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") else {
        return;
    };
    let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
    let _ = snapshot.matches_image(std::path::Path::new(&dir).join(format!("{name}.png")));
}

impl Harness {
    fn snapshot(&self, name: &str) {
        let app = &self.app;
        let tokens = Tokens::bundled().unwrap();
        let mut ui = Simulator::with_size(
            franko_app::iced_settings(&tokens),
            (760.0, 1400.0),
            account_window::view(app.ui(), app.wizard.as_ref().unwrap()),
        );
        save_snapshot(app, &mut ui, name);
    }
}

#[test]
fn wizard_creates_account_after_certificate_trust_and_survives_restart() {
    let mut h = Harness::new("create");
    let imap = h.rt.block_on(franko_imap::testing::MockServer::start(
        franko_imap::testing::MockConfig::default(),
    ));
    let smtp = h.rt.block_on(franko_smtp::testing::MockServer::start(
        franko_smtp::testing::MockConfig::default(),
    ));

    h.send(Message::OpenAccountWizard);
    assert!(h.app.wizard.is_some());

    h.type_into(account_window::ids::NAME, "Tim Beispiel");
    h.type_into(account_window::ids::ADDRESS, ADDRESS);
    h.type_into(account_window::ids::PASSWORD, PASSWORD);
    h.type_into(account_window::ids::IMAP_HOST, "localhost");
    h.type_into(account_window::ids::SMTP_HOST, "localhost");
    h.send(Message::Wizard(WizardMessage::Edit(
        Field::Port(Protocol::Imap),
        imap.port.to_string(),
    )));
    h.send(Message::Wizard(WizardMessage::Edit(
        Field::Port(Protocol::Smtp),
        smtp.port.to_string(),
    )));
    let w = h.app.wizard.as_ref().unwrap();
    assert_eq!(w.imap.username, ADDRESS, "Benutzername folgt der Adresse");
    assert_eq!(w.password, PASSWORD);

    // Test: Die Test-CA kennt das System nicht → Zertifikatsdialog.
    h.click(account_window::TEST_BUTTON);
    let w = h.app.wizard.as_ref().unwrap();
    let (_, info) = w.current_certificate().expect("Zertifikatsdialog");
    assert_eq!(info.fingerprint, fingerprint(&cert("server-a")));
    let shown = h.wizard_ui(|ui| {
        ui.find(account_window::CERT_TITLE).unwrap();
        // Fingerabdruck in zwei Zeilen zu je 16 Bytes.
        let grouped = info.fingerprint.grouped();
        ui.find(format!("{}\n{}", &grouped[..47], &grouped[48..]).as_str())
            .unwrap();
    });
    assert!(shown.is_empty());
    h.snapshot("assistent-zertifikat");

    // „Diesem Zertifikat vertrauen“ pinnt für IMAP und SMTP (gleiches Zertifikat) und testet neu.
    h.click(account_window::TRUST_BUTTON);
    let w = h.app.wizard.as_ref().unwrap();
    assert!(w.current_certificate().is_none());
    for status in [&w.imap.status, &w.smtp.status] {
        match status {
            TestStatus::Ok(text) => assert!(text.contains("SCRAM-SHA-256"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    h.snapshot("assistent-getestet");
    h.click(account_window::FINISH_BUTTON);
    assert!(
        h.app.wizard.is_none(),
        "Assistent schließt nach dem Speichern"
    );
    assert_eq!(h.app.settings.accounts.len(), 1);
    let account = h.app.settings.accounts[0].clone();
    assert_eq!(account.display_name, "Tim Beispiel");
    assert_eq!(account.imap.trusted_certs.len(), 1);

    // Datei: Konto ja, Passwort nein.
    let text = std::fs::read_to_string(&h.path).unwrap();
    assert!(text.contains("[[account]]"), "{text}");
    assert!(
        text.contains(account.imap.trusted_certs[0].as_hex()),
        "{text}"
    );
    assert!(
        !text.contains(PASSWORD),
        "Passwort in der Einstellungsdatei:\n{text}"
    );
    // Speicher: Passwort für IMAP und SMTP.
    for protocol in [Protocol::Imap, Protocol::Smtp] {
        let secret = h
            .store
            .get(&SecretKey::new(account.id.clone(), protocol))
            .unwrap()
            .unwrap();
        assert_eq!(secret.expose(), PASSWORD);
    }

    // Neustart mit derselben Datei: Konto in der Ordnerleiste, Passwort aus dem Speicher.
    let loaded = franko_app::settings_file::load(&h.path);
    let restarted = franko(loaded.settings, h.path.clone(), h.store.clone());
    assert_eq!(restarted.settings.accounts, vec![account.clone()]);
    let tokens = Tokens::bundled().unwrap();
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1440.0, 900.0),
        restarted.main_view(),
    );
    ui.find("Tim Beispiel").expect("Konto in der Ordnerleiste");
    save_snapshot(&restarted, &mut ui, "hauptfenster-konto");
    ui.find(main_window::ADD_ACCOUNT).ok();
    assert!(
        restarted
            .secrets()
            .unwrap()
            .get(&SecretKey::new(account.id, Protocol::Imap))
            .unwrap()
            .is_some()
    );
}

#[test]
fn wrong_password_and_missing_fields_are_reported() {
    let mut h = Harness::new("errors");
    let imap = h.rt.block_on(franko_imap::testing::MockServer::start(
        franko_imap::testing::MockConfig::default(),
    ));
    h.send(Message::OpenAccountWizard);
    h.click(account_window::TEST_BUTTON);
    let problems = h.app.wizard.as_ref().unwrap().problems.clone();
    assert!(
        problems.iter().any(|p| p.contains("Passwort")),
        "{problems:?}"
    );
    assert!(
        h.wizard_ui(|ui| {
            ui.find("Bitte gib dein Passwort ein.").unwrap();
        })
        .is_empty()
    );

    for (field, value) in [
        (Field::Address, ADDRESS.to_string()),
        (Field::Password, "falsch".to_string()),
        (Field::Host(Protocol::Imap), "localhost".to_string()),
        (Field::Port(Protocol::Imap), imap.port.to_string()),
        (Field::Host(Protocol::Smtp), "localhost".to_string()),
        // Port, an dem niemand lauscht.
        (Field::Port(Protocol::Smtp), "1".to_string()),
    ] {
        h.send(Message::Wizard(WizardMessage::Edit(field, value)));
    }
    let fp = fingerprint(&cert("server-a"));
    h.app.wizard.as_mut().unwrap().imap.trusted.push(fp);
    h.click(account_window::TEST_BUTTON);
    let w = h.app.wizard.as_ref().unwrap();
    match &w.imap.status {
        TestStatus::Failed(text) => assert!(text.starts_with("Anmeldung abgelehnt"), "{text}"),
        other => panic!("{other:?}"),
    }
    match &w.smtp.status {
        TestStatus::Failed(text) => assert!(text.contains("Keine Verbindung"), "{text}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn plaintext_needs_acknowledged_warning() {
    let mut h = Harness::new("plaintext");
    h.send(Message::OpenAccountWizard);
    h.send(Message::Wizard(WizardMessage::Security(
        Protocol::Imap,
        Security::None,
    )));
    assert_eq!(h.app.wizard.as_ref().unwrap().imap.port, "143");
    h.wizard_ui(|ui| {
        ui.find("Verbindung ohne Verschlüsselung").unwrap();
        ui.find(account_window::PLAINTEXT_ACK).unwrap();
    });
    h.click(account_window::FINISH_BUTTON);
    h.snapshot("assistent-unverschluesselt");
    let problems = &h.app.wizard.as_ref().unwrap().problems;
    assert!(
        problems.iter().any(|p| p.contains("Warnung")),
        "{problems:?}"
    );
    h.click(account_window::PLAINTEXT_ACK);
    assert!(h.app.wizard.as_ref().unwrap().plaintext_ack);
}

#[test]
fn without_keyring_passwords_are_asked_at_start() {
    let path = temp_settings("nokeyring");
    let mut settings = Settings::default();
    let mut account = franko_core::account::Account {
        display_name: "Arbeit".into(),
        ..Default::default()
    };
    account.identities.push(franko_core::account::Identity {
        name: "Tim".into(),
        address: ADDRESS.into(),
        reply_to: None,
        ..Default::default()
    });
    settings.upsert_account(account.clone());
    let store = Arc::new(MemoryStore::default());
    let mut app = franko(settings, path, store.clone());
    let _ = app.update(Message::SecretsReady(SecretsReady {
        store: store.clone(),
        problem: Some("kein Dienst".into()),
    }));
    let prompt = app.passwords.as_ref().expect("Passwortabfrage");
    assert_eq!(prompt.entries.len(), 1);
    let tokens = Tokens::bundled().unwrap();
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (560.0, 440.0),
        passwords_window::view(app.ui(), prompt),
    );
    ui.find("Kein Schlüsselbund verfügbar").unwrap();
    save_snapshot(&app, &mut ui, "passwoerter");
    ui.click(selector::id("passwort-0")).unwrap();
    ui.typewrite("geheim");
    ui.click(passwords_window::SUBMIT_BUTTON).unwrap();
    let messages: Vec<Message> = ui.into_messages().collect();
    for m in messages {
        let _ = app.update(m);
    }
    assert!(app.passwords.is_none());
    for protocol in [Protocol::Imap, Protocol::Smtp] {
        let s = store
            .get(&SecretKey::new(account.id.clone(), protocol))
            .unwrap()
            .unwrap();
        assert_eq!(s.expose(), "geheim");
    }
    // Hinweis in der Ordnerleiste.
    let mut ui = Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1440.0, 900.0),
        app.main_view(),
    );
    ui.find("Kein Schlüsselbund – Passwörter gelten nur bis zum Beenden.")
        .unwrap();
}

/// Tab und Umschalt+Tab wechseln die Eingabefelder (hier im Assistenten, ebenso in den
/// Einstellungen und anderen Fenstern): das Feld verschluckt die Taste nicht, und die App macht
/// daraus einen Fokuswechsel im selben Fenster – vorwärts, rückwärts und ringsum.
#[test]
fn tab_moves_between_fields() {
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::operation::{self, Operation, Outcome, focusable};
    use iced::keyboard::{Key, Modifiers, key::Named};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut h = Harness::new("tab");
    h.send(Message::OpenAccountWizard);
    let window = iced::window::Id::unique();
    h.send(Message::WindowOpened(
        window,
        franko_app::app::WindowKind::AccountWizard,
    ));

    // Das Feld nimmt Tab nicht an; die Taste kommt bei der App an.
    let messages = h.wizard_ui(|ui| {
        ui.click(selector::id(account_window::ids::NAME)).unwrap();
        let status = ui.tap_key(Key::Named(Named::Tab));
        assert_eq!(status, iced::event::Status::Ignored);
    });
    assert!(messages.is_empty(), "kein Tabulator im Feld: {messages:?}");

    // Die Fokuswechsel der App am echten Widget-Baum des Fensters ausführen.
    let tokens = Tokens::bundled().unwrap();
    let settings = franko_app::iced_settings(&tokens);
    let backend = std::env::var("ICED_TEST_BACKEND").ok();
    let mut renderer = futures::executor::block_on(<iced::Renderer as Headless>::new(
        settings.default_font,
        settings.default_text_size,
        backend.as_deref(),
    ))
    .unwrap();
    let size = iced::Size::new(760.0, 1400.0);
    let mut cache = Cache::default();
    let mut press = |h: &mut Harness, shift: bool| -> (Option<usize>, usize) {
        let modifiers = if shift {
            Modifiers::SHIFT
        } else {
            Modifiers::empty()
        };
        let task = h
            .app
            .update(Message::Key(window, Key::Named(Named::Tab), modifiers));
        // Nur die erste Aktion: der Kanal der Operation bleibt offen, solange sie lebt.
        let mut stream = iced_runtime::task::into_stream(task).expect("Fokuswechsel");
        let actions: Vec<_> = h.rt.block_on(stream.next()).into_iter().collect();
        let mut ui = UserInterface::build(
            h.app.view(window),
            size,
            std::mem::take(&mut cache),
            &mut renderer,
        );
        for action in actions {
            let iced_runtime::Action::Widget(mut op) = action else {
                continue;
            };
            loop {
                ui.operate(&renderer, op.as_mut());
                match op.finish() {
                    Outcome::Chain(next) => op = next,
                    _ => break,
                }
            }
        }
        let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
        let sink = seen.clone();
        let mut count = operation::map(focusable::count(), move |c| {
            *sink.lock().unwrap() = Some((c.focused, c.total));
        });
        ui.operate(&renderer, &mut count);
        let _ = count.finish();
        cache = ui.into_cache();
        seen.lock().unwrap().expect("Zählung")
    };
    let (first, total) = press(&mut h, false);
    assert!(total >= 8, "Felder im Assistenten: {total}");
    assert_eq!(first, Some(0), "Tab: erstes Feld");
    assert_eq!(press(&mut h, false).0, Some(1), "Tab: nächstes Feld");
    assert_eq!(press(&mut h, true).0, Some(0), "Umschalt+Tab: zurück");
    assert_eq!(
        press(&mut h, true).0,
        Some(total - 1),
        "Umschalt+Tab am Anfang: letztes Feld"
    );
    assert_eq!(
        press(&mut h, false).0,
        Some(0),
        "Tab am Ende: wieder das erste"
    );
}
