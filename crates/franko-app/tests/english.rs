//! Englische Oberfläche (ADR 0013): Jedes Fenster und jede Seite einmal auf Englisch zeichnen.
//! Kein Text darf im Katalog fehlen (`i18n::missing`), und kein sichtbarer Text darf deutsch
//! aussehen. Die Testdaten (Konto, Ordner, Mails) sind deshalb englisch.
//!
//! Eigene Test-Binary: Die Sprache gilt für den ganzen Prozess.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use common::{Harness, PASSWORD, now, secrets_with};
use franko_app::app::{ActionMsg, BootConfig, Franko, Message, Pane, ReaderMsg, WindowKind};
use franko_app::reader::Source;
use franko_app::sync::CacheLocation;
use franko_app::theme::Tokens;
use franko_app::ui::settings_window::Page;
use franko_core::i18n;
use franko_core::settings::Settings;
use franko_imap::testing::{Mailstore, MockConfig, MockServer, sample_mail};
use iced::window;
use iced_test::Simulator;
use iced_test::selector::Candidate;

/// Wörter, die nur in deutschen Texten vorkommen (ganze Wörter, Groß-/Kleinschreibung egal).
const GERMAN: &[&str] = &[
    "und",
    "oder",
    "der",
    "die",
    "das",
    "den",
    "dem",
    "des",
    "ein",
    "eine",
    "einen",
    "nicht",
    "nie",
    "wird",
    "werden",
    "wurde",
    "ist",
    "sind",
    "mit",
    "für",
    "von",
    "vom",
    "zum",
    "zur",
    "auf",
    "aus",
    "bei",
    "nach",
    "noch",
    "schon",
    "alle",
    "alles",
    "keine",
    "kein",
    "neu",
    "neue",
    "neuen",
    "ordner",
    "mails",
    "nachricht",
    "nachrichten",
    "einstellungen",
    "konto",
    "konten",
    "antworten",
    "weiterleiten",
    "löschen",
    "gelesen",
    "ungelesen",
    "markieren",
    "markiert",
    "suche",
    "suchen",
    "posteingang",
    "entwürfe",
    "gesendet",
    "papierkorb",
    "archivieren",
    "betreff",
    "absender",
    "datum",
    "größe",
    "anhang",
    "anhänge",
    "schließen",
    "abbrechen",
    "speichern",
    "darstellung",
    "lesen",
    "schreiben",
    "sprache",
    "hell",
    "dunkel",
    "senden",
    "öffnen",
    "anzeigen",
    "ausblenden",
    "fenster",
    "verbinde",
    "zuordnen",
    "knopf",
    "knöpfe",
    "verschieben",
    "sekunden",
    "aus",
    "an",
    "heute",
    "gestern",
    "aktuell",
    "stand",
    "mo",
    "di",
    "mi",
    "do",
    "fr",
    "sa",
    "so",
];

/// Sichtbare Texte, die deutsch aussehen.
fn german_looking(texts: &[String]) -> Vec<String> {
    texts
        .iter()
        .filter(|t| {
            t.chars().any(|c| "äöüÄÖÜß".contains(c))
                || t.split(|c: char| !c.is_alphanumeric())
                    .any(|w| GERMAN.contains(&w.to_lowercase().as_str()))
        })
        .cloned()
        .collect()
}

/// Alle sichtbaren Texte eines Fensters.
fn texts(app: &Franko, window: window::Id, size: (f32, f32)) -> Vec<String> {
    let tokens = Tokens::bundled().unwrap();
    let mut ui = Simulator::with_size(franko_app::iced_settings(&tokens), size, app.view(window));
    let mut out = Vec::new();
    let _ = ui.find(|c: Candidate<'_>| {
        if let Candidate::Text { content, .. } = c
            && !content.trim().is_empty()
        {
            out.push(content.to_owned());
        }
        None::<()>
    });
    if let Some(dir) = std::env::var_os("FRANKO_SNAPSHOT_DIR") {
        let snapshot = ui.snapshot(&app.ui().p.iced_theme()).unwrap();
        let name = format!("en-{}", app.title(window).replace([' ', '/', '–'], "_"));
        let _ = snapshot.matches_image(std::path::Path::new(&dir).join(format!("{name}.png")));
    }
    out
}

struct Check {
    seen: Vec<(String, Vec<String>)>,
}

/// Texte aus der Lizenzliste (Namen, SPDX-Ausdrücke, Lizenztexte) sind Daten wie Mailinhalte;
/// „MIT“ ist ein Lizenzname, kein deutsches Wort.
fn license_data(text: &str) -> bool {
    use franko_app::about::Licenses;
    let list = Licenses::embedded();
    list.texts
        .iter()
        .any(|t| t.text == text || t.name == text || franko_app::about::reflow(&t.text) == text)
        || list
            .components
            .iter()
            .any(|c| c.license == text || c.label() == text || text.starts_with(&c.label()))
        || list
            .summary()
            .iter()
            .any(|(id, n)| text == format!("{id} · {n}"))
        || text.starts_with("MIT License")
}

impl Check {
    fn screen(&mut self, name: &str, app: &Franko, window: window::Id, size: (f32, f32)) {
        self.seen.push((name.to_owned(), texts(app, window, size)));
    }

    /// Wie `screen`, ohne Texte aus der Lizenzliste.
    fn licenses(&mut self, name: &str, app: &Franko, window: window::Id, size: (f32, f32)) {
        let texts = texts(app, window, size)
            .into_iter()
            .filter(|t| !license_data(t))
            .map(|t| t.replace("MIT", ""))
            .collect();
        self.seen.push((name.to_owned(), texts));
    }

    fn finish(self) {
        let missing = i18n::missing();
        let mut problems = Vec::new();
        for (name, texts) in &self.seen {
            for t in german_looking(texts) {
                problems.push(format!("{name}: {t}"));
            }
        }
        assert!(
            missing.is_empty() && problems.is_empty(),
            "Im Katalog fehlt ({}):\n{}\n\nDeutsch aussehende Texte ({}):\n{}",
            missing.len(),
            missing.join("\n"),
            problems.len(),
            problems.join("\n")
        );
    }
}

fn english_server(rt: &tokio::runtime::Runtime) -> MockServer {
    // Ordnernamen kommen vom Server; ein englischer Server hat englische.
    let server = rt.block_on(MockServer::start_with(
        MockConfig::default(),
        Mailstore::english(),
    ));
    let t = now();
    for (folder, subject, from, flags) in [
        (
            "INBOX",
            "Quarterly report",
            "Anna Smith <anna@example.org>",
            &["\\Seen"][..],
        ),
        (
            "INBOX",
            "Lunch on Friday?",
            "Bob Jones <bob@example.org>",
            &[],
        ),
        (
            "INBOX",
            "Re: Lunch on Friday?",
            "Carol White <carol@example.org>",
            &["\\Flagged"],
        ),
        (
            "Projects/Franko",
            "Kickoff notes",
            "Dave Brown <dave@example.org>",
            &[],
        ),
    ] {
        server.append(
            folder,
            &sample_mail(subject, from, "Hello, see attached."),
            flags,
            t,
        );
    }
    server
}

fn english_app(
    account: &franko_core::account::Account,
    secrets: &Arc<franko_secrets::MemoryStore>,
) -> Franko {
    let mut settings = Settings::default();
    settings.upsert_account(account.clone());
    Franko::new(BootConfig {
        tokens: Tokens::bundled().unwrap(),
        settings,
        settings_path: None,
        started: Instant::now(),
        startup_probe: false,
        locale: Some("en-GB".into()),
        secrets: Some(secrets.clone()),
        cache: CacheLocation::Memory,
    })
    .unwrap()
}

#[test]
fn every_window_speaks_english() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = english_server(&rt);
    let mut account = common::account(server.port);
    account.display_name = "Work".into();
    let secrets = secrets_with(&account, PASSWORD);
    let app = english_app(&account, &secrets);
    assert_eq!(i18n::current(), i18n::Lang::En, "System en-GB → Englisch");
    let mut h = Harness::boot(app, rt);
    let id = account.id.clone();
    h.until("synchronisiert", |app| {
        app.folders
            .get(&id)
            .is_some_and(|f| f.iter().any(|f| f.info.name == "Projects"))
            && !app.list.ids.is_empty()
    });
    let mut check = Check { seen: Vec::new() };
    let main = window::Id::unique();
    h.send(Message::WindowOpened(main, WindowKind::Main));

    // Hauptfenster mit Liste, Vorschau, Statusleiste und dem „…“-Menü im Mailkopf.
    h.until("Liste geladen", |app| {
        app.list.ids.iter().any(|id| {
            app.list
                .rows
                .get(id)
                .is_some_and(|r| r.subject_text == "Quarterly report")
        })
    });
    let first = h
        .app
        .list
        .ids
        .iter()
        .copied()
        .find(|id| {
            h.app
                .list
                .rows
                .get(id)
                .is_some_and(|r| r.subject_text == "Quarterly report")
        })
        .unwrap();
    h.send(Message::SelectMessage(first));
    h.until("Vorschau geladen", |app| {
        app.reader(Pane::Preview)
            .is_some_and(|r| r.loaded().is_some())
    });
    check.screen("Hauptfenster", &h.app, main, (1440.0, 900.0));
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Menu(true)));
    check.screen("Mailkopf-Menü", &h.app, main, (1440.0, 900.0));
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Menu(false)));
    h.send(Message::Action(ActionMsg::RowMenu(Some(first))));
    check.screen("Zeilenmenü", &h.app, main, (1440.0, 900.0));
    h.send(Message::Action(ActionMsg::RowMenu(None)));
    h.send(Message::Action(ActionMsg::Overflow(true)));
    check.screen("Menü „…“ der Aktionsleiste", &h.app, main, (800.0, 900.0));
    h.send(Message::Action(ActionMsg::Overflow(false)));
    h.send(Message::Thread(franko_app::app::ThreadMsg::Menu(Some(
        Source::Role(0, franko_app::folders::Role::Inbox),
    ))));
    check.screen("Ordnermenü", &h.app, main, (1440.0, 900.0));
    h.send(Message::Thread(franko_app::app::ThreadMsg::Menu(None)));
    h.send(Message::Search(franko_app::app::SearchMsg::Input(
        "report".into(),
    )));
    check.screen("Suche", &h.app, main, (1440.0, 900.0));
    h.send(Message::Search(franko_app::app::SearchMsg::Clear));

    // Layout-Varianten (M14): einzeilig mit Spalten und deren Menü, ohne Ordnerleiste mit „…“.
    {
        use franko_app::app::LayoutMsg;
        use franko_core::layout::{Column, FolderPane, ReadingPane};
        h.send(Message::Layout(LayoutMsg::ReadingPane(ReadingPane::Below)));
        h.send(Message::Layout(LayoutMsg::ToggleColumn(Column::Folder)));
        h.send(Message::Layout(LayoutMsg::ToggleColumn(Column::Size)));
        h.send(Message::Layout(LayoutMsg::ColumnMenu(true)));
        check.screen("Spalten", &h.app, main, (1440.0, 900.0));
        h.send(Message::Layout(LayoutMsg::ColumnMenu(false)));
        h.send(Message::Layout(LayoutMsg::FolderPane(FolderPane::Hidden)));
        h.send(Message::Action(ActionMsg::Overflow(true)));
        check.screen("Ohne Ordnerleiste", &h.app, main, (1440.0, 900.0));
        h.send(Message::Action(ActionMsg::Overflow(false)));
        h.send(Message::Layout(LayoutMsg::FolderPane(FolderPane::Left)));
        h.send(Message::Layout(LayoutMsg::ReadingPane(ReadingPane::Beside)));
    }

    // Mail im eigenen Fenster.
    h.send(Message::OpenWindow(first));
    let mail = *h.app.mail_windows.keys().next().expect("Mail-Fenster");
    h.send(Message::WindowOpened(mail, WindowKind::Mail));
    h.until("Fenster geladen", |app| {
        app.reader(Pane::Window(mail))
            .is_some_and(|r| r.loaded().is_some())
    });
    check.screen("Mail-Fenster", &h.app, mail, (900.0, 800.0));

    // Einstellungen, jede Seite.
    let settings = window::Id::unique();
    h.send(Message::WindowOpened(settings, WindowKind::Settings));
    for page in [
        Page::General,
        Page::Appearance,
        Page::Reading,
        Page::Writing,
        Page::Toolbar,
        Page::Shortcuts,
        Page::Advanced,
        Page::Account(0),
        Page::Folders(0),
        Page::Signatures,
        Page::Contacts,
    ] {
        h.send(Message::SettingsPage(page));
        // Leere Seiten und Editor: je ein Eintrag zum Bearbeiten.
        match page {
            Page::Signatures => {
                check.screen("Signaturen leer", &h.app, settings, (900.0, 900.0));
                h.send(Message::Signatures(
                    franko_app::app::signatures::SignatureMsg::Add,
                ));
            }
            Page::Contacts => {
                check.screen("Kontakte leer", &h.app, settings, (900.0, 900.0));
                h.send(Message::Contacts(
                    franko_app::app::contacts::ContactsMsg::Add,
                ));
            }
            Page::Account(0) => {
                // „Konto entfernen“ fragt in der Seite nach.
                use franko_app::app::SystemMsg;
                let id = h.app.settings.accounts[0].id.clone();
                h.send(Message::System(SystemMsg::RemoveAccount(id, false)));
                check.screen("Konto entfernen", &h.app, settings, (900.0, 900.0));
                h.send(Message::System(SystemMsg::CancelRemove));
            }
            Page::Shortcuts => {
                // Aufnahme läuft, und ein doppelt belegtes Kürzel zeigt die Warnung.
                use franko_app::app::SystemMsg;
                use franko_core::keys::Command;
                h.send(Message::System(SystemMsg::Capture(Some(Command::Reply))));
                check.screen("Kürzel aufnehmen", &h.app, settings, (900.0, 1600.0));
                h.send(Message::System(SystemMsg::Capture(None)));
            }
            _ => {}
        }
        check.screen(
            &format!("Einstellungen {page:?}"),
            &h.app,
            settings,
            (900.0, 900.0),
        );
    }

    // Über Franko: Info und Lizenzen mit gewählter Komponente und Filter.
    {
        use franko_app::app::{AboutMsg, AboutTab};
        let about = window::Id::unique();
        h.send(Message::WindowOpened(about, WindowKind::About));
        check.licenses("Über Franko", &h.app, about, (1000.0, 760.0));
        h.send(Message::About(AboutMsg::Tab(AboutTab::Licenses)));
        check.licenses("Lizenzen", &h.app, about, (1000.0, 760.0));
        h.send(Message::About(AboutMsg::Query("inter".into())));
        h.send(Message::About(AboutMsg::Select(0)));
        check.licenses("Lizenz gewählt", &h.app, about, (1000.0, 760.0));
        h.send(Message::About(AboutMsg::Filter(Some("OFL-1.1".into()))));
        check.licenses("Lizenzfilter", &h.app, about, (1000.0, 760.0));
    }

    // Konto hinzufügen: Start, Suche, Vorschlag (unsicher, mit OAuth2-Hinweis), nichts gefunden,
    // Client-Zertifikat und OAuth2; danach „Server ändern“.
    {
        use franko_app::wizard::{Field, SignIn, Step, WizardMessage};
        use franko_core::account::{AuthMethod, Protocol, Security};
        h.send(Message::OpenAccountWizard);
        let wizard = window::Id::unique();
        h.send(Message::WindowOpened(wizard, WindowKind::AccountWizard));
        check.screen("Konto hinzufügen", &h.app, wizard, (760.0, 1400.0));
        h.app.wizard.as_mut().unwrap().step = Step::Searching;
        check.screen("Suche", &h.app, wizard, (760.0, 1400.0));
        let server = |host: &str, auth| franko_discovery::Server {
            host: host.into(),
            port: 143,
            security: Security::None,
            auth,
            username: "tim@example.org".into(),
        };
        let found = franko_discovery::Proposal {
            source: franko_discovery::Source::Provider { secure: false },
            display_name: None,
            imap: server("imap.example.org", franko_discovery::Auth::OAuth2),
            smtp: Some(server("smtp.example.org", franko_discovery::Auth::Password)),
        };
        h.send(Message::Wizard(WizardMessage::Discovered(Some(Box::new(
            found,
        )))));
        check.screen("Vorschlag", &h.app, wizard, (760.0, 1800.0));
        for source in [
            franko_discovery::Source::Provider { secure: true },
            franko_discovery::Source::Ispdb,
            franko_discovery::Source::Mx {
                hoster: "example.net".into(),
            },
            franko_discovery::Source::Srv,
            franko_discovery::Source::Guess,
        ] {
            let mut w = h.app.wizard.take().unwrap();
            w.found = Some((source.label(), false));
            h.app.wizard = Some(w);
            check.screen("Quelle", &h.app, wizard, (760.0, 1800.0));
        }
        h.app.wizard.as_mut().unwrap().step = Step::Searching;
        h.send(Message::Wizard(WizardMessage::Discovered(None)));
        h.send(Message::Wizard(WizardMessage::UseCert(
            Protocol::Imap,
            true,
        )));
        h.send(Message::Wizard(WizardMessage::Auth(
            Protocol::Smtp,
            AuthMethod::OAuth2,
        )));
        check.screen("Zertifikat und OAuth2", &h.app, wizard, (760.0, 2600.0));
        h.send(Message::Wizard(WizardMessage::Finish));
        check.screen("Assistent Fehler", &h.app, wizard, (760.0, 2600.0));
        for state in [SignIn::Waiting, SignIn::Done, SignIn::Failed("x".into())] {
            h.app.wizard.as_mut().unwrap().sign_in = state;
            check.screen("Anmeldung", &h.app, wizard, (760.0, 2600.0));
        }
        h.send(Message::Wizard(WizardMessage::Edit(
            Field::OAuthAuthUrl,
            "http://example.org".into(),
        )));
        h.send(Message::Wizard(WizardMessage::SignIn));
        check.screen("Anmeldung unsicher", &h.app, wizard, (760.0, 2600.0));
        h.send(Message::Wizard(WizardMessage::Cancel));
        h.send(Message::WindowClosed(wizard));

        let id = h.app.settings.accounts[0].id.clone();
        h.send(Message::System(franko_app::app::SystemMsg::EditServers(id)));
        let edit = window::Id::unique();
        h.send(Message::WindowOpened(edit, WindowKind::AccountWizard));
        h.send(Message::Wizard(WizardMessage::UseCert(
            Protocol::Imap,
            true,
        )));
        check.screen("Server ändern", &h.app, edit, (760.0, 2000.0));
        h.send(Message::Wizard(WizardMessage::Cancel));
        h.send(Message::WindowClosed(edit));
    }

    // Verfassen.
    h.send(Message::NewMail);
    let compose = *h.app.composers.keys().next().expect("Verfassen-Fenster");
    h.send(Message::WindowOpened(compose, WindowKind::Compose));
    check.screen("Verfassen", &h.app, compose, (900.0, 800.0));

    check.finish();
    drop(server);
}

/// Auf Deutsch bleibt alles beim Alten, und „Wie das System“ folgt dem System.
#[test]
fn language_setting() {
    use franko_core::i18n::{Lang, Language};
    assert_eq!(Language::System.resolve(Some("de-AT")), Lang::De);
    assert_eq!(Language::System.resolve(Some("en-US")), Lang::En);
    assert_eq!(Language::System.resolve(Some("fr-FR")), Lang::En);
}
