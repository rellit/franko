//! M02/M13: Konto über den Assistenten anlegen – Verbindungstest gegen Mock-Server,
//! Zertifikatsdialog, Speichern ohne Passwort in der Datei, Neustart mit Passwort aus dem Speicher;
//! Vorschlag der Suche, OAuth2, Client-Zertifikat, „Server ändern“ und „Konto entfernen“.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::Instant;

use franko_app::app::{BootConfig, Franko, Message, SecretsReady};
use franko_app::theme::Tokens;
use franko_app::ui::{account_window, main_window, passwords_window};
use franko_app::wizard::{Field, Step, TestOutcome, TestStatus, WizardMessage};
use franko_core::account::{AuthMethod, Protocol, Security};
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
    h.snapshot("assistent-start");
    h.click(account_window::MANUAL_BUTTON);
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
    // „Weiter“ ohne Adresse sucht nicht.
    h.click(account_window::NEXT_BUTTON);
    let w = h.app.wizard.as_ref().unwrap();
    assert_eq!(w.step, Step::Start);
    assert!(w.problems.iter().any(|p| p.contains("E-Mail-Adresse")));
    h.click(account_window::MANUAL_BUTTON);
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
    h.send(Message::Wizard(WizardMessage::Manual));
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
    h.send(Message::Wizard(WizardMessage::Manual));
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

/// Konto mit Passwort im Speicher (für „Server ändern“ und „Konto entfernen“).
fn existing_account(h: &mut Harness) -> franko_core::account::Account {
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
    for (protocol, host) in [
        (Protocol::Imap, "imap.example.org"),
        (Protocol::Smtp, "smtp.example.org"),
    ] {
        let s = account.server_mut(protocol);
        s.host = host.into();
        s.username = ADDRESS.into();
        s.trusted_certs.push(fingerprint(&cert("server-a")));
        h.store
            .set(
                &SecretKey::new(account.id.clone(), protocol),
                "Arbeit",
                &franko_core::secret::Secret::new(PASSWORD),
            )
            .unwrap();
    }
    h.app.settings.upsert_account(account.clone());
    account
}

fn proposal(security: Security, source: franko_discovery::Source) -> franko_discovery::Proposal {
    let server = |host: &str, port| franko_discovery::Server {
        host: host.into(),
        port,
        security,
        auth: franko_discovery::Auth::Password,
        username: ADDRESS.into(),
    };
    franko_discovery::Proposal {
        source,
        display_name: Some("Beispiel-Mail".into()),
        imap: server(
            "imap.example.org",
            if security == Security::None { 143 } else { 993 },
        ),
        smtp: Some(server(
            "smtp.example.org",
            if security == Security::None { 25 } else { 465 },
        )),
    }
}

/// „Weiter“ sucht; der Vorschlag landet editierbar im Formular (die Suche selbst prüfen die
/// Integrationstests von `franko-discovery` gegen lokale HTTP- und DNS-Server).
#[test]
fn discovered_settings_fill_the_form() {
    let mut h = Harness::new("discovered");
    h.send(Message::OpenAccountWizard);
    h.type_into(account_window::ids::ADDRESS, ADDRESS);
    // Wie nach „Weiter“, ohne ins Netz zu gehen.
    h.app.wizard.as_mut().unwrap().step = Step::Searching;
    h.wizard_ui(|ui| {
        ui.find("Suche die Einstellungen deines Anbieters …")
            .unwrap();
    });
    let found = proposal(
        Security::Tls,
        franko_discovery::Source::Provider { secure: true },
    );
    h.send(Message::Wizard(WizardMessage::Discovered(Some(Box::new(
        found,
    )))));
    let w = h.app.wizard.as_ref().unwrap();
    assert_eq!(w.step, Step::Servers);
    assert_eq!(w.imap.host, "imap.example.org");
    assert_eq!(w.imap.port, "993");
    assert_eq!(w.smtp.host, "smtp.example.org");
    assert_eq!(w.smtp.port, "465");
    assert!(!w.plaintext_chosen());
    h.wizard_ui(|ui| {
        ui.find("Gefunden: Einstellungen des Anbieters").unwrap();
    });
    h.snapshot("assistent-gefunden");
    // Editierbar.
    h.type_into(account_window::ids::IMAP_HOST, "2");
    assert_eq!(
        h.app.wizard.as_ref().unwrap().imap.host,
        "imap.example.org2"
    );

    // Nichts gefunden: leeres Formular mit Hinweis.
    let mut h = Harness::new("nothing");
    h.send(Message::OpenAccountWizard);
    h.app.wizard.as_mut().unwrap().step = Step::Searching;
    h.send(Message::Wizard(WizardMessage::Discovered(None)));
    assert!(h.app.wizard.as_ref().unwrap().nothing_found);
    h.wizard_ui(|ui| {
        ui.find("Franko hat keine Einstellungen gefunden. Trage die Angaben deines Anbieters ein.")
            .unwrap();
    });

    // Ergebnis nach „Manuell einrichten“: das Formular bleibt.
    let mut h = Harness::new("late");
    h.send(Message::OpenAccountWizard);
    h.send(Message::Wizard(WizardMessage::Manual));
    let found = proposal(Security::Tls, franko_discovery::Source::Guess);
    h.send(Message::Wizard(WizardMessage::Discovered(Some(Box::new(
        found,
    )))));
    assert!(h.app.wizard.as_ref().unwrap().imap.host.is_empty());
}

/// Ein unverschlüsselter Vorschlag (bzw. einer, der per HTTP kam) wird nur nach der
/// ausdrücklichen Bestätigung übernommen.
#[test]
fn unencrypted_proposal_needs_confirmation() {
    let mut h = Harness::new("insecure");
    h.send(Message::OpenAccountWizard);
    h.type_into(account_window::ids::ADDRESS, ADDRESS);
    h.type_into(account_window::ids::PASSWORD, PASSWORD);
    h.app.wizard.as_mut().unwrap().step = Step::Searching;
    let found = proposal(
        Security::None,
        franko_discovery::Source::Provider { secure: false },
    );
    assert!(found.unencrypted());
    h.send(Message::Wizard(WizardMessage::Discovered(Some(Box::new(
        found,
    )))));
    let w = h.app.wizard.as_ref().unwrap();
    assert!(w.plaintext_chosen());
    assert!(!w.plaintext_ack);
    h.wizard_ui(|ui| {
        ui.find("Verbindung ohne Verschlüsselung").unwrap();
    });
    let text = h.wizard_ui(|ui| {
        ui.find(
            "Diese Einstellungen kamen unverschlüsselt (HTTP) und könnten unterwegs verändert \
             worden sein. Prüfe Server und Ports, bevor du sie verwendest.",
        )
        .unwrap();
    });
    assert!(text.is_empty());
    h.snapshot("assistent-unsicher");
    h.click(account_window::FINISH_BUTTON);
    assert!(
        h.app.settings.accounts.is_empty(),
        "ohne Bestätigung nicht gespeichert"
    );
    assert!(
        h.app
            .wizard
            .as_ref()
            .unwrap()
            .problems
            .iter()
            .any(|p| p.contains("Warnung")),
    );
    h.click(account_window::PLAINTEXT_ACK);
    h.click(account_window::FINISH_BUTTON);
    assert_eq!(h.app.settings.accounts.len(), 1);
    assert_eq!(h.app.settings.accounts[0].imap.security, Security::None);
}

/// OAuth2: kein Passwort, aber Anmeldung im Browser vor dem Speichern; Tokens in den Schlüsselbund.
#[test]
fn oauth2_needs_sign_in_and_stores_tokens() {
    let mut h = Harness::new("oauth");
    h.send(Message::OpenAccountWizard);
    h.type_into(account_window::ids::ADDRESS, ADDRESS);
    h.send(Message::Wizard(WizardMessage::Manual));
    for (protocol, host) in [
        (Protocol::Imap, "imap.example.org"),
        (Protocol::Smtp, "smtp.example.org"),
    ] {
        h.send(Message::Wizard(WizardMessage::Edit(
            Field::Host(protocol),
            host.into(),
        )));
        h.send(Message::Wizard(WizardMessage::Auth(
            protocol,
            AuthMethod::OAuth2,
        )));
    }
    h.wizard_ui(|ui| {
        ui.find("ANMELDUNG IM BROWSER (OAUTH2)").unwrap();
        ui.find(account_window::SIGN_IN_BUTTON).unwrap();
    });
    // Unvollständig: kein Start im Browser, Fehler beim Speichern.
    h.click(account_window::SIGN_IN_BUTTON);
    assert!(matches!(
        h.app.wizard.as_ref().unwrap().sign_in,
        franko_app::wizard::SignIn::Failed(_)
    ));
    h.click(account_window::FINISH_BUTTON);
    assert!(h.app.settings.accounts.is_empty());

    h.type_into(
        account_window::ids::OAUTH_AUTH_URL,
        "https://login.example.org/authorize",
    );
    h.type_into(
        account_window::ids::OAUTH_TOKEN_URL,
        "https://login.example.org/token",
    );
    h.type_into(account_window::ids::OAUTH_CLIENT_ID, "franko-test");
    h.type_into(account_window::ids::OAUTH_SCOPES, "mail offline");
    h.snapshot("assistent-oauth");
    h.click(account_window::FINISH_BUTTON);
    let problems = &h.app.wizard.as_ref().unwrap().problems;
    assert_eq!(
        problems,
        &vec!["Bitte melde dich im Browser an.".to_string()]
    );

    // Wie nach der Anmeldung im Browser.
    let tokens = franko_discovery::oauth::Tokens {
        access: franko_core::secret::Secret::new("zugang"),
        refresh: Some(franko_core::secret::Secret::new("erneuern")),
        expires_at: Some(4_000_000_000),
    };
    h.send(Message::Wizard(WizardMessage::SignedIn(Ok(Box::new(
        tokens,
    )))));
    h.wizard_ui(|ui| {
        ui.find("Angemeldet.").unwrap();
    });
    h.click(account_window::FINISH_BUTTON);
    assert!(
        h.app.wizard.is_none(),
        "{:?}",
        h.app.wizard.as_ref().map(|w| &w.problems)
    );
    let account = h.app.settings.accounts[0].clone();
    let oauth = account.oauth2.clone().unwrap();
    assert_eq!(oauth.client_id, "franko-test");
    assert_eq!(oauth.scopes, vec!["mail".to_string(), "offline".into()]);
    assert!(!oauth.client_secret);
    let refresh = h
        .store
        .get(&SecretKey::oauth2(
            account.id.clone(),
            franko_secrets::SecretKind::OAuth2Refresh,
        ))
        .unwrap()
        .unwrap();
    assert_eq!(refresh.expose(), "erneuern");
    assert!(
        h.store
            .get(&SecretKey::new(account.id.clone(), Protocol::Imap))
            .unwrap()
            .is_none()
    );
    let text = std::fs::read_to_string(&h.path).unwrap();
    assert!(
        !text.contains("erneuern") && !text.contains("zugang"),
        "{text}"
    );
}

/// Geschütztes Client-Zertifikat: Pfad bleibt, die Passphrase kommt in den Schlüsselbund.
#[test]
fn client_certificate_passphrase_goes_to_the_keyring() {
    let mut h = Harness::new("cert");
    let p12 = franko_net::testing::fixtures_dir().join("client.p12");
    h.send(Message::OpenAccountWizard);
    h.type_into(account_window::ids::ADDRESS, ADDRESS);
    h.type_into(account_window::ids::PASSWORD, PASSWORD);
    h.send(Message::Wizard(WizardMessage::Manual));
    for (protocol, host) in [
        (Protocol::Imap, "imap.example.org"),
        (Protocol::Smtp, "smtp.example.org"),
    ] {
        h.send(Message::Wizard(WizardMessage::Edit(
            Field::Host(protocol),
            host.into(),
        )));
    }
    h.click(account_window::USE_CERT);
    assert!(h.app.wizard.as_ref().unwrap().imap.use_cert);
    h.wizard_ui(|ui| {
        ui.find(account_window::CHOOSE_FILE).unwrap();
    });
    h.click(account_window::FINISH_BUTTON);
    let problems = h.app.wizard.as_ref().unwrap().problems.clone();
    assert!(
        problems.iter().any(|p| p.contains("Client-Zertifikat")),
        "{problems:?}"
    );
    h.send(Message::Wizard(WizardMessage::FileChosen(
        Protocol::Imap,
        false,
        Some(p12.clone()),
    )));
    h.type_into(account_window::ids::IMAP_CERT_PASS, "franko-test");
    h.snapshot("assistent-zertifikat-client");
    h.click(account_window::FINISH_BUTTON);
    assert!(
        h.app.wizard.is_none(),
        "{:?}",
        h.app.wizard.as_ref().map(|w| &w.problems)
    );
    let account = h.app.settings.accounts[0].clone();
    assert_eq!(account.imap.client_cert.as_ref().unwrap().path, p12);
    assert!(account.smtp.client_cert.is_none());
    let pass = h
        .store
        .get(&SecretKey::client_cert(account.id.clone(), Protocol::Imap))
        .unwrap()
        .unwrap();
    assert_eq!(pass.expose(), "franko-test");
    let text = std::fs::read_to_string(&h.path).unwrap();
    assert!(
        !text.contains("franko-test\""),
        "Passphrase in der Datei:\n{text}"
    );

    // Falsche Passphrase: Hinweis statt Speichern.
    let mut h = Harness::new("cert-wrong");
    h.send(Message::OpenAccountWizard);
    h.type_into(account_window::ids::ADDRESS, ADDRESS);
    h.type_into(account_window::ids::PASSWORD, PASSWORD);
    h.send(Message::Wizard(WizardMessage::Manual));
    for (protocol, host) in [
        (Protocol::Imap, "imap.example.org"),
        (Protocol::Smtp, "smtp.example.org"),
    ] {
        h.send(Message::Wizard(WizardMessage::Edit(
            Field::Host(protocol),
            host.into(),
        )));
    }
    h.send(Message::Wizard(WizardMessage::UseCert(
        Protocol::Smtp,
        true,
    )));
    h.send(Message::Wizard(WizardMessage::Edit(
        Field::CertPath(Protocol::Smtp),
        p12.display().to_string(),
    )));
    h.send(Message::Wizard(WizardMessage::Edit(
        Field::CertPassphrase(Protocol::Smtp),
        "falsch".into(),
    )));
    h.click(account_window::FINISH_BUTTON);
    let w = h.app.wizard.as_ref().expect("Assistent bleibt offen");
    assert!(
        w.problems
            .iter()
            .any(|p| p.contains("Client-Zertifikat nicht lesbar")),
        "{:?}",
        w.problems
    );
    assert!(h.app.settings.accounts.is_empty());
}

/// „Server ändern …“: Formular mit den Angaben des Kontos; ein leeres Passwort behält das
/// gespeicherte, alles andere am Konto bleibt.
#[test]
fn edit_servers_keeps_stored_password() {
    let mut h = Harness::new("edit");
    let account = existing_account(&mut h);
    h.send(Message::System(franko_app::app::SystemMsg::EditServers(
        account.id.clone(),
    )));
    let w = h.app.wizard.as_ref().expect("Assistent");
    assert_eq!(w.step, Step::Servers);
    assert_eq!(w.imap.host, "imap.example.org");
    assert!(w.password.is_empty());
    h.wizard_ui(|ui| {
        ui.find("Server ändern").unwrap();
        ui.find("Tim <tim@example.org>").unwrap();
    });
    h.snapshot("server-aendern");
    h.send(Message::Wizard(WizardMessage::Edit(
        Field::Host(Protocol::Imap),
        "mail.example.org".into(),
    )));
    // Gemerktes Zertifikat des IMAP-Servers vergessen (der erste „Entfernen“-Knopf).
    h.click("Entfernen");
    assert!(h.app.wizard.as_ref().unwrap().imap.trusted.is_empty());
    h.click(account_window::FINISH_BUTTON);
    assert!(
        h.app.wizard.is_none(),
        "{:?}",
        h.app.wizard.as_ref().map(|w| &w.problems)
    );
    assert_eq!(h.app.settings.accounts.len(), 1);
    let saved = &h.app.settings.accounts[0];
    assert_eq!(saved.id, account.id);
    assert_eq!(saved.display_name, "Arbeit");
    assert_eq!(saved.imap.host, "mail.example.org");
    assert_eq!(saved.identities, account.identities);
    assert!(saved.imap.trusted_certs.is_empty());
    assert_eq!(saved.smtp.trusted_certs, account.smtp.trusted_certs);
    let pw = h
        .store
        .get(&SecretKey::new(account.id.clone(), Protocol::Imap))
        .unwrap()
        .unwrap();
    assert_eq!(pw.expose(), PASSWORD);
}

/// „Konto entfernen“ fragt in der Seite nach; danach sind Konto und Geheimnisse weg.
#[test]
fn remove_account_forgets_settings_and_secrets() {
    use franko_app::app::SystemMsg;
    let mut h = Harness::new("remove");
    let account = existing_account(&mut h);
    h.send(Message::System(SystemMsg::RemoveAccount(
        account.id.clone(),
        false,
    )));
    assert_eq!(h.app.settings.accounts.len(), 1, "erst nachfragen");
    h.send(Message::System(SystemMsg::CancelRemove));
    assert_eq!(h.app.settings.accounts.len(), 1);
    h.send(Message::System(SystemMsg::RemoveAccount(
        account.id.clone(),
        false,
    )));
    h.send(Message::System(SystemMsg::RemoveAccount(
        account.id.clone(),
        true,
    )));
    assert!(h.app.settings.accounts.is_empty());
    for protocol in [Protocol::Imap, Protocol::Smtp] {
        assert!(
            h.store
                .get(&SecretKey::new(account.id.clone(), protocol))
                .unwrap()
                .is_none()
        );
    }
    let text = std::fs::read_to_string(&h.path).unwrap();
    assert!(!text.contains("[[account]]"), "{text}");
}

/// Erster Start: Der Assistent geht erst auf, wenn das Hauptfenster steht. Gingen beide
/// zugleich auf, läge das Hauptfenster je nach Reihenfolge darüber.
#[test]
fn first_start_opens_the_wizard_after_the_main_window() {
    use franko_app::app::WindowKind;
    let app = franko(
        Settings::default(),
        temp_settings("welcome"),
        Arc::new(MemoryStore::default()),
    );
    let (mut app, _task) = app.boot();
    assert!(app.opening_window(WindowKind::Main).is_some());
    assert!(app.opening_window(WindowKind::AccountWizard).is_none());

    let _task = app.update(Message::Frame);
    let wizard = app.opening_window(WindowKind::AccountWizard);
    assert!(wizard.is_some() && app.wizard.is_some());

    // Nur beim ersten Bild, nicht bei jedem.
    let _task = app.update(Message::Frame);
    assert_eq!(app.opening_window(WindowKind::AccountWizard), wizard);
}

/// „+“ holt den offenen Assistenten nach vorn. Unter Wayland geht das nur mit einem neuen
/// Fenster; die Eingaben bleiben, auch wenn das alte erst danach als geschlossen gemeldet wird.
#[test]
fn raising_the_wizard_keeps_its_input() {
    use franko_app::app::WindowKind;
    for reopen in [true, false] {
        let app = franko(
            Settings::default(),
            temp_settings(&format!("raise-{reopen}")),
            Arc::new(MemoryStore::default()),
        );
        let mut app = app.with_reopen_to_raise(reopen);
        let _task = app.update(Message::OpenAccountWizard);
        let old = app.opening_window(WindowKind::AccountWizard).unwrap();
        let _task = app.update(Message::WindowOpened(old, WindowKind::AccountWizard));
        app.wizard.as_mut().unwrap().address = ADDRESS.into();

        let _task = app.update(Message::OpenAccountWizard);
        let new = app.opening_window(WindowKind::AccountWizard);
        assert_eq!(new.is_some(), reopen);
        let last = if let Some(new) = new {
            // Ein zweiter Klick öffnet kein drittes Fenster.
            let _task = app.update(Message::OpenAccountWizard);
            assert_eq!(app.opening_window(WindowKind::AccountWizard), Some(new));
            let _task = app.update(Message::WindowClosed(old));
            assert_eq!(app.wizard.as_ref().unwrap().address, ADDRESS);
            let _task = app.update(Message::WindowOpened(new, WindowKind::AccountWizard));
            new
        } else {
            old
        };
        assert_eq!(app.wizard.as_ref().unwrap().address, ADDRESS);

        // Wirklich geschlossen: Der nächste Assistent beginnt leer.
        let _task = app.update(Message::WindowClosed(last));
        assert!(app.wizard.is_none());
    }
}

/// Abbrechen leert den Assistenten sofort, sein Fenster schließt etwas später. „+“ genau
/// dazwischen öffnet unter Wayland ein neues Fenster und braucht dafür einen neuen Inhalt.
#[test]
fn plus_right_after_cancel_shows_a_fresh_wizard() {
    use franko_app::app::WindowKind;
    let app = franko(
        Settings::default(),
        temp_settings("raise-cancel"),
        Arc::new(MemoryStore::default()),
    );
    let mut app = app.with_reopen_to_raise(true);
    let _task = app.update(Message::OpenAccountWizard);
    let old = app.opening_window(WindowKind::AccountWizard).unwrap();
    let _task = app.update(Message::WindowOpened(old, WindowKind::AccountWizard));
    app.wizard.as_mut().unwrap().address = ADDRESS.into();

    let _task = app.update(Message::Wizard(WizardMessage::Cancel));
    assert!(app.wizard.is_none());
    let _task = app.update(Message::OpenAccountWizard);
    let _task = app.update(Message::WindowClosed(old));
    assert!(app.opening_window(WindowKind::AccountWizard).is_some());
    assert_eq!(app.wizard.as_ref().unwrap().address, "");
}

/// Google verlangt ein App-Passwort: Der Assistent sagt es schon bei der Adresse, noch einmal am
/// abgelehnten Server und bei der späteren Passwortabfrage – jeweils mit dem Weg dorthin.
#[test]
fn google_accounts_get_the_way_to_an_app_password() {
    use franko_app::ui::APP_PASSWORD_BUTTON;
    use franko_core::account::GOOGLE_APP_PASSWORDS;
    let shown = |h: &Harness| {
        h.wizard_ui(|ui| {
            let _ = ui.find(APP_PASSWORD_BUTTON).unwrap();
        })
    };
    let mut h = Harness::new("google");
    h.send(Message::OpenAccountWizard);
    h.type_into(account_window::ids::ADDRESS, "tim@example.org");
    h.wizard_ui(|ui| assert!(ui.find(APP_PASSWORD_BUTTON).is_err()));
    h.send(Message::Wizard(WizardMessage::Edit(
        Field::Address,
        "tim@gmail.com".into(),
    )));
    shown(&h);
    let messages = h.wizard_ui(|ui| {
        ui.click(APP_PASSWORD_BUTTON).unwrap();
    });
    assert!(
        matches!(&messages[..], [Message::OpenLink(url)] if url == GOOGLE_APP_PASSWORDS),
        "{messages:?}"
    );
    h.snapshot("assistent-google-start");

    // Eigene Domain bei Google: erkannt am Server.
    h.click(account_window::MANUAL_BUTTON);
    for (field, value) in [
        (Field::Address, "tim@firma.example"),
        (Field::Host(Protocol::Imap), "imap.gmail.com"),
        (Field::Host(Protocol::Smtp), "smtp.gmail.com"),
    ] {
        h.send(Message::Wizard(WizardMessage::Edit(field, value.into())));
    }
    let w = h.app.wizard.as_mut().unwrap();
    assert_eq!(w.rejected_app_password(Protocol::Imap), None);
    w.apply_outcome(
        Protocol::Imap,
        TestOutcome::Failed(
            "Anmeldung abgelehnt – der Server meldet: Application-specific password required"
                .into(),
        ),
    );
    w.apply_outcome(
        Protocol::Smtp,
        TestOutcome::Failed("Keine Verbindung".into()),
    );
    assert_eq!(
        w.rejected_app_password(Protocol::Imap),
        Some(GOOGLE_APP_PASSWORDS)
    );
    assert_eq!(w.rejected_app_password(Protocol::Smtp), None);
    shown(&h);
    h.snapshot("assistent-google-abgelehnt");
}
