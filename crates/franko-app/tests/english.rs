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
            // Die Sprachcodes der installierten Wörterbücher sind Daten des Systems; unter macOS
            // stehen dort Dutzende, darunter „fr“ wie die Abkürzung für Freitag.
            let t = t
                .split_once("Dictionaries: ")
                .map_or(t.as_str(), |(head, _)| head);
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
        if std::env::var_os("FRANKO_SNAPSHOT_DIR").is_some() {
            let tokens = Tokens::bundled().unwrap();
            let mut ui =
                Simulator::with_size(franko_app::iced_settings(&tokens), size, app.view(window));
            common::save_snapshot(app, &mut ui, &format!("en-{name}"));
        }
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

/// Schlüssel für die M12-Ansichten: Tims Ablage (eigener Schlüssel gesperrt, Passphrase „pw“ nicht
/// im Schlüsselbund) kennt Annas Schlüssel; dazu signierte, manipulierte und verschlüsselte Mails.
fn english_crypto(server: &MockServer) -> (franko_app::crypto::Crypto, franko_crypto::KeyInfo) {
    use franko_app::crypto::Crypto;
    use franko_core::secret::Secret;
    use franko_crypto::{Method, TrustAnchors};
    let root = std::env::temp_dir().join(format!("franko-english-keys-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let anna_secrets = franko_secrets::MemoryStore::default();
    let anna = Crypto::open_for_tests(root.join("anna"), TrustAnchors::empty()).unwrap();
    let anna_key = anna
        .generate(
            "Anna Smith",
            "anna@example.org",
            Some(&Secret::new("pw")),
            Some(&anna_secrets),
        )
        .unwrap();
    let tim_dir = root.join("tim");
    // Vor fast drei Jahren erzeugt, läuft in zehn Tagen ab (Hinweise, M17 Teil C); bei
    // keys.openpgp.org wartet die Adresse auf Bestätigung, keyserver.ubuntu.com hat ihn.
    let tim_key = {
        use franko_crypto::{PublishState, PublishTarget};
        let mut store =
            franko_crypto::KeyStore::open_with(&tim_dir, franko_crypto::KdfStrength::Weak).unwrap();
        let info = store
            .generate_openpgp_at(
                "Tim",
                "tim@example.org",
                &Secret::new("pw"),
                Some(now() - 3 * 365 * 86_400 + 10 * 86_400),
            )
            .unwrap();
        store
            .set_publication(
                &info.key,
                PublishTarget::KeysOpenpgpOrg,
                "tim@example.org",
                PublishState::Pending,
            )
            .unwrap();
        store
            .set_publication(&info.key, PublishTarget::Hkp, "", PublishState::Published)
            .unwrap();
        info
    };
    let tim = Crypto::open_for_tests(tim_dir.clone(), TrustAnchors::empty()).unwrap();
    tim.import(
        anna.export_public(&anna_key.key).unwrap().as_bytes(),
        None,
        None,
        None,
    )
    .unwrap();
    anna.import(
        tim.export_public(&tim_key.key).unwrap().as_bytes(),
        None,
        None,
        None,
    )
    .unwrap();
    let mail = |subject: &str| {
        format!(
            "From: Anna Smith <anna@example.org>\r\nTo: Tim <tim@example.org>\r\n\
             Subject: {subject}\r\nDate: Tue, 15 Dec 2026 09:00:00 +0100\r\n\
             Message-ID: <{}@example.org>\r\nMIME-Version: 1.0\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\r\nHello Tim, here are the figures.\r\n",
            subject.replace(' ', "-")
        )
        .into_bytes()
    };
    let protect = |raw: &[u8], encrypt: bool| {
        anna.protect(
            raw,
            Method::OpenPgp,
            Some(&anna_key.key),
            encrypt
                .then(|| vec!["tim@example.org".to_owned()])
                .as_deref(),
            Some(&anna_key.key),
            Some(&anna_secrets),
        )
        .unwrap()
    };
    let t = now();
    server.append("INBOX", &protect(&mail("Signed note"), false), &[], t);
    let tampered = String::from_utf8(protect(&mail("Changed note"), false))
        .unwrap()
        .replace("the figures", "new figures")
        .into_bytes();
    server.append("INBOX", &tampered, &[], t);
    server.append("INBOX", &protect(&mail("Secret plan"), true), &[], t);
    // Bernd (unbekannt) schickt seinen Schlüssel per Autocrypt mit (M17).
    let bernd = Crypto::open_for_tests(root.join("bernd"), TrustAnchors::empty()).unwrap();
    let bernd_key = bernd
        .generate(
            "Bernd Miller",
            "bernd@example.org",
            Some(&Secret::new("pw")),
            Some(&anna_secrets),
        )
        .unwrap();
    let along = "From: Bernd Miller <bernd@example.org>\r\nTo: Tim <tim@example.org>\r\n\
         Subject: Key along\r\nDate: Tue, 15 Dec 2026 09:00:00 +0100\r\n\
         Message-ID: <key-along@example.org>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nHello Tim, my key comes along.\r\n";
    let signed = bernd
        .protect(
            along.as_bytes(),
            Method::OpenPgp,
            Some(&bernd_key.key),
            None,
            Some(&bernd_key.key),
            Some(&anna_secrets),
        )
        .unwrap();
    let announced = bernd
        .announce(&bernd_key.key, "bernd@example.org", true)
        .unwrap();
    let mut with_key = format!("Autocrypt: {}\r\n", announced.autocrypt).into_bytes();
    with_key.extend_from_slice(&signed);
    server.append("INBOX", &with_key, &[], t);
    // Carol (unbekannt) signiert ohne mitgeschickten Schlüssel: Siegel mit **Schlüssel suchen**.
    let carol = Crypto::open_for_tests(root.join("carol"), TrustAnchors::empty()).unwrap();
    let carol_key = carol
        .generate(
            "Carol Jones",
            "carol@example.org",
            Some(&Secret::new("pw")),
            Some(&anna_secrets),
        )
        .unwrap();
    let unknown = "From: Carol Jones <carol@example.org>\r\nTo: Tim <tim@example.org>\r\n\
         Subject: Unknown signer\r\nDate: Tue, 15 Dec 2026 09:00:00 +0100\r\n\
         Message-ID: <unknown-signer@example.org>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nHello Tim.\r\n";
    let signed = carol
        .protect(
            unknown.as_bytes(),
            Method::OpenPgp,
            Some(&carol_key.key),
            None,
            Some(&carol_key.key),
            Some(&anna_secrets),
        )
        .unwrap();
    server.append("INBOX", &signed, &[], t);
    // Neu geöffnet: Tims Schlüssel ist gesperrt.
    drop(tim);
    let tim = Crypto::open_for_tests(tim_dir, TrustAnchors::empty()).unwrap();
    (tim, tim_key)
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
    let (crypto, own_key) = english_crypto(&server);
    let app = english_app(&account, &secrets).with_crypto(crypto);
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
    // Hinweis auf eine neue Version (M15).
    h.send(Message::UpdateChecked(Some(franko_app::updates::Release {
        version: "1.0.1".into(),
        url: "https://github.com/rellit/franko/releases/tag/v1.0.1".into(),
    })));
    check.screen("Update-Hinweis", &h.app, main, (1440.0, 900.0));
    h.app = h.app.with_package_manager(true);
    check.screen("Update-Hinweis (Paket)", &h.app, main, (1440.0, 900.0));
    h.send(Message::DismissUpdate);
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Menu(true)));
    check.screen("Mailkopf-Menü", &h.app, main, (1440.0, 900.0));
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Menu(false)));
    // Menü „Kopieren“ über markiertem Text (B11).
    h.send(Message::TextMenu(Some(
        franko_app::ui::mail_view::TextMenu {
            pane: Pane::Preview,
            mail: first,
            part: franko_app::ui::mail_view::Part::Body,
            at: iced::Point::new(40.0, 10.0),
            text: "Text".into(),
        },
    )));
    check.screen("Menü „Kopieren“", &h.app, main, (1440.0, 900.0));
    h.send(Message::TextMenu(None));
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

    // Signiert, verändert, verschlüsselt (M12): Siegel, Details, Entsperren.
    {
        use franko_app::crypto::Crypt;
        let pick = |h: &mut Harness, subject: &str| {
            let id = h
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
                        .is_some_and(|r| r.subject_text == subject)
                })
                .unwrap_or_else(|| panic!("{subject}"));
            h.send(Message::SelectMessage(id));
            h.until("Vorschau geladen", |app| {
                app.reader(Pane::Preview).is_some_and(|r| {
                    r.loaded()
                        .is_some_and(|l| !matches!(l.crypt, Crypt::None | Crypt::Unavailable))
                })
            });
        };
        h.until("Krypto-Mails", |app| {
            app.list
                .rows
                .values()
                .any(|r| r.subject_text == "Secret plan")
        });
        pick(&mut h, "Signed note");
        check.screen("Signiert", &h.app, main, (1440.0, 900.0));
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Seal));
        check.screen("Signatur-Details", &h.app, main, (1440.0, 1200.0));
        pick(&mut h, "Changed note");
        check.screen("Verändert", &h.app, main, (1440.0, 900.0));
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Seal));
        check.screen("Verändert, Details", &h.app, main, (1440.0, 1200.0));
        pick(&mut h, "Secret plan");
        check.screen("Gesperrt", &h.app, main, (1440.0, 900.0));
        h.send(Message::Reader(
            Pane::Preview,
            ReaderMsg::Passphrase("wrong".into()),
        ));
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Unlock));
        h.until("falsche Passphrase", |app| {
            app.reader(Pane::Preview)
                .is_some_and(|r| r.seal.error.is_some())
        });
        check.screen("Falsche Passphrase", &h.app, main, (1440.0, 900.0));
        h.send(Message::Reader(
            Pane::Preview,
            ReaderMsg::Passphrase("pw".into()),
        ));
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Unlock));
        h.until("entschlüsselt", |app| {
            app.reader(Pane::Preview).is_some_and(|r| {
                r.loaded()
                    .is_some_and(|l| matches!(l.crypt, Crypt::Opened(_)))
            })
        });
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Seal));
        check.screen("Entschlüsselt", &h.app, main, (1440.0, 1200.0));

        // Leisten zu eigenen Schlüsseln (M17 Teil C), auf einer beliebigen Mail.
        {
            use franko_app::app::own_keys::KeyMailMsg;
            use franko_app::crypto::KeyMail;
            use franko_app::reader::MailState;
            use franko_crypto::PublishTarget;
            use franko_crypto::wks::WksRequest;
            let set = |h: &mut Harness, km: Option<KeyMail>| {
                let r = h.app.preview.as_mut().unwrap();
                let MailState::Ready(l) = &mut r.state else {
                    panic!("Mail geladen")
                };
                Arc::get_mut(l).expect("einzige Referenz").key_mail = km;
            };
            let show = |h: &mut Harness, km: KeyMail| set(h, Some(km));
            show(
                &mut h,
                KeyMail::Verify {
                    target: PublishTarget::KeysOpenpgpOrg,
                    key: own_key.key.clone(),
                    email: "tim@example.org".into(),
                    link: "https://keys.openpgp.org/verify/abc".into(),
                },
            );
            check.screen("Adresse bestätigen", &h.app, main, (1440.0, 900.0));
            show(
                &mut h,
                KeyMail::Wks {
                    key: own_key.key.clone(),
                    request: WksRequest {
                        sender: "key-submission@example.org".into(),
                        address: "tim@example.org".into(),
                        fingerprint: own_key.key.fingerprint.clone(),
                        nonce: "n0nce".into(),
                    },
                },
            );
            check.screen("Veröffentlichung bestätigen", &h.app, main, (1440.0, 900.0));
            h.app.preview.as_mut().unwrap().seal.key_note = Some(
                i18n::tr(
                    "Bestätigung gesendet. Dein Anbieter veröffentlicht den Schlüssel gleich.",
                )
                .into(),
            );
            check.screen("Veröffentlichung bestätigt", &h.app, main, (1440.0, 900.0));
            h.app.preview.as_mut().unwrap().seal.key_note = None;
            show(
                &mut h,
                KeyMail::Setup {
                    payload: String::new(),
                    begin: Some("12".into()),
                    known: false,
                    needs_passphrase: true,
                },
            );
            check.screen("Schlüssel einrichten", &h.app, main, (1440.0, 900.0));
            h.send(Message::Reader(
                Pane::Preview,
                ReaderMsg::KeyMail(KeyMailMsg::SetupCode("1".repeat(36))),
            ));
            h.app.preview.as_mut().unwrap().seal.key_error =
                Some(i18n::tr("Der Setup-Code stimmt nicht.").into());
            check.screen("Setup-Code falsch", &h.app, main, (1440.0, 900.0));
            h.app.preview.as_mut().unwrap().seal.key_error = None;
            show(
                &mut h,
                KeyMail::Setup {
                    payload: String::new(),
                    begin: None,
                    known: true,
                    needs_passphrase: true,
                },
            );
            check.screen("Schlüssel schon da", &h.app, main, (1440.0, 900.0));
            set(&mut h, None);
        }

        // Mitgeschickter Schlüssel (M17): Leiste, Details, abgelehnt mit Rückgängig.
        pick(&mut h, "Key along");
        check.screen("Schlüssel angeboten", &h.app, main, (1440.0, 900.0));
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Seal));
        check.screen("Angebot, Details", &h.app, main, (1440.0, 1200.0));
        let offer = h
            .app
            .reader(Pane::Preview)
            .and_then(|r| r.loaded())
            .and_then(|l| l.offer.clone())
            .expect("Angebot");
        h.send(Message::Reader(
            Pane::Preview,
            ReaderMsg::RejectOffer(offer.email.clone(), offer.fingerprint.clone()),
        ));
        h.until("abgelehnt", |app| {
            app.reader(Pane::Preview).is_some_and(|r| {
                r.seal.rejected.is_some() && r.loaded().is_some_and(|l| l.offer.is_none())
            })
        });
        check.screen("Schlüssel abgelehnt", &h.app, main, (1440.0, 900.0));
        h.send(Message::Reader(
            Pane::Preview,
            ReaderMsg::RestoreOffer(offer.email, offer.fingerprint),
        ));
        h.until("wieder angeboten", |app| {
            app.reader(Pane::Preview)
                .and_then(|r| r.loaded())
                .is_some_and(|l| l.offer.is_some())
        });

        // Schlüssel des Unterzeichners fehlt (M17): **Schlüssel suchen**, dann das Ergebnis.
        pick(&mut h, "Unknown signer");
        h.send(Message::Reader(Pane::Preview, ReaderMsg::Seal));
        check.screen("Schlüssel suchen (Siegel)", &h.app, main, (1440.0, 1200.0));
        let signer = h
            .app
            .reader(Pane::Preview)
            .and_then(|r| r.loaded())
            .and_then(|l| match &l.crypt {
                Crypt::Opened(s) => Some(s.signatures[0].signer_id.clone()),
                _ => None,
            })
            .expect("Signatur");
        h.send(Message::Reader(
            Pane::Preview,
            ReaderMsg::LookupSigner(signer, Some("carol@example.org".into())),
        ));
        h.until("Suche fertig", |app| {
            app.reader(Pane::Preview)
                .is_some_and(|r| !r.seal.lookup_busy && r.seal.lookup_note.is_some())
        });
        check.screen(
            "Kein Schlüssel gefunden (Siegel)",
            &h.app,
            main,
            (1440.0, 1200.0),
        );

        h.send(Message::SelectMessage(first));
        h.until("Vorschau geladen", |app| {
            app.reader(Pane::Preview)
                .is_some_and(|r| r.loaded().is_some())
        });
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
        Page::Keys,
    ] {
        h.send(Message::SettingsPage(page));
        // Leere Seiten und Editor: je ein Eintrag zum Bearbeiten.
        match page {
            Page::Signatures => {
                check.screen("Signaturen leer", &h.app, settings, (900.0, 900.0));
                use franko_app::app::signatures::SignatureMsg;
                h.send(Message::Signatures(SignatureMsg::Add));
                check.screen("Signatur Text", &h.app, settings, (900.0, 900.0));
                // Formatiert: Formatleiste und Linkleiste.
                h.send(Message::Signatures(SignatureMsg::Formatted(true)));
                h.send(Message::Signatures(SignatureMsg::Format(
                    franko_app::compose::Format::Link,
                )));
            }
            Page::Contacts => {
                use franko_app::app::contacts::ContactsMsg;
                check.screen("Kontakte leer", &h.app, settings, (900.0, 900.0));
                h.app = h.app.with_flatpak(true);
                h.send(Message::Contacts(ContactsMsg::SystemLoaded(
                    Default::default(),
                )));
                check.screen("Kontakte (Flatpak)", &h.app, settings, (900.0, 900.0));
                h.app = h.app.with_flatpak(false);
                // Kontakt mit Schlüssel (M17): angenommen, fehlt in der Ablage, entfernt.
                let mut anna =
                    franko_core::contacts::Contact::new("Anna Smith", "anna@example.org");
                anna.keys = vec!["AB".repeat(20)];
                let uid = anna.uid.clone();
                h.app.contacts.book.contacts.push(anna);
                h.send(Message::Contacts(ContactsMsg::Edit(Some(uid))));
                h.app.contacts_sync_keys();
                check.screen("Kontakt mit Schlüssel", &h.app, settings, (900.0, 1400.0));
                let fpr = h.app.contacts.book.contacts[0].keys[0].clone();
                h.send(Message::Contacts(ContactsMsg::RemoveKey(fpr)));
                h.until("entfernt", |app| app.contacts.unlinked.is_some());
                check.screen(
                    "Kontaktschlüssel entfernt",
                    &h.app,
                    settings,
                    (900.0, 1400.0),
                );
                h.send(Message::Contacts(ContactsMsg::RestoreKey));
                h.send(Message::Contacts(ContactsMsg::Edit(None)));
                h.app.contacts.book.contacts.clear();
                h.send(Message::Contacts(ContactsMsg::Add));
            }
            Page::Account(0) => {
                // Name ändern: Feld mit Platzhalter (F6).
                use franko_app::app::SystemMsg;
                let id = h.app.settings.accounts[0].id.clone();
                h.send(Message::System(SystemMsg::RenameStart(id.clone())));
                h.send(Message::System(SystemMsg::RenameInput(String::new())));
                check.screen("Konto umbenennen", &h.app, settings, (900.0, 900.0));
                h.send(Message::System(SystemMsg::RenameCancel));
                // Hinweis auf nicht abonnierte Ordner, wenn es alle sind (sonst: „Alt“).
                let folders = h.app.folders.clone();
                for f in h.app.folders.values_mut().flatten() {
                    f.info.subscribed = false;
                }
                check.screen("Nichts abonniert", &h.app, settings, (900.0, 900.0));
                h.app.folders = folders;
                // „Konto entfernen“ fragt in der Seite nach.
                h.send(Message::System(SystemMsg::RemoveAccount(id, false)));
                check.screen("Konto entfernen", &h.app, settings, (900.0, 900.0));
                h.send(Message::System(SystemMsg::CancelRemove));
            }
            Page::Keys => {
                // Löschen bestätigen, Sicherung mit Passphrase, Import mit Passphrase.
                use franko_app::app::keys::KeysMsg;
                h.send(Message::Keys(KeysMsg::Delete(own_key.key.clone())));
                check.screen("Schlüssel löschen", &h.app, settings, (900.0, 1400.0));
                h.send(Message::Keys(KeysMsg::DeleteCancel));
                h.send(Message::Keys(KeysMsg::ExportPrivate(own_key.key.clone())));
                check.screen("Schlüssel sichern", &h.app, settings, (900.0, 1400.0));
                h.send(Message::Keys(KeysMsg::ExportCancel));
                h.app.keys.pending = Some(("backup.asc".into(), Default::default()));
                h.app.keys.error = Some(franko_core::i18n::tr("Die Passphrase ist falsch").into());
                check.screen("Schlüssel importieren", &h.app, settings, (900.0, 1400.0));
                h.send(Message::Keys(KeysMsg::ImportCancel));
                h.app.keys.error = None;
                // Schlüssel aus Mails (M17): jede Wahl mit ihrem Hinweis.
                use franko_core::settings::KeyOffers;
                for (name, value) in [
                    ("Schlüssel aus Mails: automatisch", KeyOffers::Accept),
                    ("Schlüssel aus Mails: nie", KeyOffers::Never),
                ] {
                    h.send(Message::Keys(KeysMsg::KeyOffers(value)));
                    check.screen(name, &h.app, settings, (900.0, 1600.0));
                }
                h.send(Message::Keys(KeysMsg::KeyOffers(KeyOffers::Ask)));

                // Eigener Schlüssel (M17 Teil C): Stand der Veröffentlichung, Ablauf in zehn
                // Tagen, fehlende Adresse einer zweiten Identität, Panels.
                use franko_app::app::own_keys::{OwnKeyMsg, PublishPanel};
                use franko_crypto::{PublishTarget, RevocationReason};
                let own = |m: OwnKeyMsg| Message::Keys(KeysMsg::Own(m));
                let k = own_key.key.clone();
                h.app.settings.accounts[0]
                    .identities
                    .push(franko_core::account::Identity {
                        name: "Tim".into(),
                        address: "tim@work.example".into(),
                        ..Default::default()
                    });
                h.app.keys.note = Some(i18n::trf(
                    "Schlüssel erzeugt: {key}",
                    &[("key", &k.to_string())],
                ));
                h.app.keys.own.suggest_publish = Some(k.clone());
                check.screen("Eigener Schlüssel", &h.app, settings, (900.0, 1600.0));
                h.app.keys.note = None;
                h.app.keys.own.suggest_publish = None;
                for (name, wks) in [
                    ("Veröffentlichen, WKS wird geprüft", None),
                    ("Veröffentlichen ohne WKS", Some(false)),
                    ("Veröffentlichen mit WKS", Some(true)),
                ] {
                    h.app.keys.own.publish = Some(PublishPanel {
                        key: k.clone(),
                        targets: vec![PublishTarget::KeysOpenpgpOrg],
                        wks,
                    });
                    check.screen(name, &h.app, settings, (900.0, 1800.0));
                }
                h.send(own(OwnKeyMsg::PublishCancel));
                h.send(own(OwnKeyMsg::Extend(k.clone())));
                check.screen("Gültigkeit verlängern", &h.app, settings, (900.0, 1600.0));
                h.send(own(OwnKeyMsg::ExtendCancel));
                h.send(own(OwnKeyMsg::Revoke(k.clone())));
                h.send(own(OwnKeyMsg::RevokeReason(RevocationReason::Compromised)));
                check.screen("Widerrufen", &h.app, settings, (900.0, 1600.0));
                h.send(own(OwnKeyMsg::RevokeCancel));
                h.app.keys.own.setup_code = Some((
                    k.clone(),
                    franko_core::secret::Secret::new(
                        "1234-5678-9012-3456-7890-1234-5678-9012-3456",
                    ),
                ));
                h.app.keys.own.busy = Some(k.clone());
                check.screen("Setup-Code", &h.app, settings, (900.0, 1600.0));
                h.send(own(OwnKeyMsg::TransferDone));
                h.app.keys.own.busy = None;
                h.app.settings.accounts[0].identities.pop();
            }
            Page::Writing => {
                // Rechtschreibung: Befehl für ein bekanntes System, Hilfe-Verweis für ein
                // unbekanntes, gefundene Wörterbücher.
                use franko_app::app::spell::{Shared, SpellMsg};
                use std::sync::Mutex;
                h.until("Prüfung geladen", |app| app.spell.ready);
                let before = h.app.spell.languages.clone();
                let ready = |languages: Vec<String>, hint| {
                    let none: Box<dyn franko_spell::SpellChecker> =
                        Box::new(franko_spell::NoChecker);
                    Message::Spell(SpellMsg::Ready(
                        Shared(Arc::new(Mutex::new(none))),
                        languages,
                        hint,
                    ))
                };
                let arch = franko_spell::setup::system("NAME=\"Arch Linux\"\nID=arch\n");
                let hint = arch.and_then(|s| {
                    franko_spell::setup::hint(
                        &s,
                        franko_spell::setup::Missing {
                            library: true,
                            dictionaries: true,
                        },
                    )
                });
                h.send(ready(Vec::new(), hint));
                h.send(Message::Spell(SpellMsg::CopyCommand));
                check.screen(
                    "Rechtschreibung einrichten",
                    &h.app,
                    settings,
                    (900.0, 1400.0),
                );
                h.send(ready(Vec::new(), None));
                check.screen("Rechtschreibung Hilfe", &h.app, settings, (900.0, 1400.0));
                h.send(ready(vec!["de-DE".into(), "en-US".into()], None));
                check.screen(
                    "Rechtschreibung gefunden",
                    &h.app,
                    settings,
                    (900.0, 1400.0),
                );
                h.send(ready(before, None));
            }
            Page::Folders(0) => {
                // Gemeinsame Ansicht ausgeschaltet: Hinweis und Link zu „Allgemein“ (F5).
                use franko_app::app::RoleMsg;
                h.send(Message::Roles(RoleMsg::SharedOn(false)));
                check.screen("Gemeinsam aus", &h.app, settings, (900.0, 900.0));
                h.send(Message::Roles(RoleMsg::SharedOn(true)));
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
        // Google: Hinweis auf das App-Passwort.
        h.send(Message::Wizard(WizardMessage::Edit(
            Field::Address,
            "tim@gmail.com".into(),
        )));
        check.screen("App-Passwort", &h.app, wizard, (760.0, 1400.0));
        h.send(Message::Wizard(WizardMessage::Edit(
            Field::Address,
            "tim@example.org".into(),
        )));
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

    // Formatiert (M16): Bild gewählt (Größen in der Leiste), Bildmenü, Linkleiste.
    {
        use franko_app::app::ComposeMsg;
        use franko_app::app::compose_rich::{NewImage, RichMsg};
        use franko_app::compose::Format;
        use franko_app::ui::rich_editor::Action;
        use franko_core::richtext::Pos;
        let rich = |m: RichMsg| Message::Compose(compose, ComposeMsg::Rich(m));
        h.send(rich(RichMsg::ImagesRead(Ok(vec![NewImage {
            file: franko_store::DraftFile {
                file: 90,
                name: "photo.png".into(),
                mime: "image/png".into(),
                data: Vec::new(),
            },
            natural: (800, 600),
            preview: Some(franko_mime::pictures::Preview {
                width: 8,
                height: 6,
                rgba: vec![128; 8 * 6 * 4],
            }),
        }]))));
        let image = h.app.composers[&compose]
            .rich
            .doc()
            .blocks
            .iter()
            .position(|b| b.runs().is_none())
            .expect("Bild im Text");
        check.screen("Bild gewählt", &h.app, compose, (1100.0, 800.0));
        h.send(rich(RichMsg::Edit(Action::Context(
            Pos::new(image, 0),
            iced::Point::new(120.0, 80.0),
        ))));
        check.screen("Bildmenü", &h.app, compose, (1100.0, 800.0));
        h.send(rich(RichMsg::CloseMenu));
        h.send(rich(RichMsg::Edit(Action::Move(Pos::new(0, 0), false))));
        h.send(Message::Compose(compose, ComposeMsg::Format(Format::Link)));
        check.screen("Link", &h.app, compose, (1100.0, 800.0));
        h.send(rich(RichMsg::LinkCancel));
    }

    // Verschlüsseln (M12): Vorschlag bei vorhandenen Schlüsseln, fehlender Schlüssel, Entsperren.
    {
        use franko_app::app::ComposeMsg;
        use franko_app::compose::Field;
        h.send(Message::Compose(
            compose,
            ComposeMsg::Input(Field::To, "Anna Smith <anna@example.org>,".into()),
        ));
        check.screen(
            "Verschlüsseln vorgeschlagen",
            &h.app,
            compose,
            (1100.0, 800.0),
        );
        h.send(Message::Compose(compose, ComposeMsg::SuggestEncrypt(true)));
        h.send(Message::Compose(compose, ComposeMsg::ToggleSign));
        check.screen("Verschlüsselt", &h.app, compose, (1100.0, 800.0));
        // Tims Schlüssel läuft in zehn Tagen ab; ein Ergebnis der Schlüsselsuche verdrängt den
        // Hinweis nicht.
        let note = "Key found for bob@example.org.";
        h.app.composers.get_mut(&compose).unwrap().lookup_note = Some(note.into());
        let shown = texts(&h.app, compose, (1100.0, 800.0));
        assert!(
            shown.iter().any(|t| t.starts_with("Your key expires on")),
            "{shown:?}"
        );
        assert!(shown.iter().any(|t| t == note), "{shown:?}");
        h.app.composers.get_mut(&compose).unwrap().lookup_note = None;
        h.send(Message::Compose(
            compose,
            ComposeMsg::Input(Field::To, "bob@example.org,".into()),
        ));
        check.screen("Schlüssel fehlt", &h.app, compose, (1100.0, 800.0));
        h.send(Message::Compose(
            compose,
            ComposeMsg::Input(Field::To, "Bernd Miller <bernd@example.org>,".into()),
        ));
        check.screen(
            "Schlüssel angeboten (Verfassen)",
            &h.app,
            compose,
            (1100.0, 800.0),
        );
        h.send(Message::Compose(compose, ComposeMsg::Send));
        h.send(Message::Compose(
            compose,
            ComposeMsg::Locked(own_key.key.clone()),
        ));
        check.screen(
            "Signaturschlüssel entsperren",
            &h.app,
            compose,
            (1100.0, 800.0),
        );
    }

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
