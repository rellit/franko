//! M12 in der Oberfläche: verschlüsselte Mail lesen (Klartext nur im Speicher – weder Cache noch
//! Protokoll), fehlender Empfängerschlüssel sperrt „Verschlüsseln“ (kein Klartext-Versand),
//! verschlüsselt senden mit lesbarer Kopie in Gesendet. M17: mitgeschickte Schlüssel übernehmen
//! oder ablehnen, `Autocrypt:`/`OpenPGP:` beim Versand, geschützter Betreff. Gegen Mock-IMAP und
//! Mock-SMTP.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::{Harness, PASSWORD, account, now};
use franko_app::app::identities::{IdentityMsg, PgpOption};
use franko_app::app::{ComposeMsg, Franko, Message, Pane, WindowKind};
use franko_app::compose::{Field, Kind};
use franko_app::crypto::{Crypt, Crypto};
use franko_app::folders::Role;
use franko_app::reader::Loaded;
use franko_app::sync::{CacheLocation, SyncStatus};
use franko_app::theme::Tokens;
use franko_app::ui::{compose_window, crypto_view};
use franko_core::account::{Protocol, Security, ServerConfig};
use franko_core::secret::Secret;
use franko_core::settings::KeyOffers;
use franko_crypto::{KeyInfo, Method, Seal, TrustAnchors};
use franko_imap::testing::{MockConfig as ImapConfig, MockServer as Imap};
use franko_net::fingerprint;
use franko_net::testing::cert;
use franko_secrets::{MemoryStore, SecretKey, SecretStore};
use franko_smtp::testing::{MockConfig as SmtpConfig, MockServer as Smtp};
use iced::window;
use iced_test::Simulator;

/// Steht nur im verschlüsselten Inhalt – darf nirgends auf der Platte oder im Protokoll landen.
const SECRET: &str = "Kontonummer-Geheimnis-7Q4Z";

// ------------------------------------------------------------------------------------------------
// Protokoll mitschneiden

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Alles, was `tracing` in diesem Testprozess schreibt (bis TRACE).
fn log() -> &'static Capture {
    static LOG: OnceLock<Capture> = OnceLock::new();
    LOG.get_or_init(|| {
        let capture = Capture::default();
        let writer = capture.clone();
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .try_init();
        capture
    })
}

// ------------------------------------------------------------------------------------------------
// Aufbau

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("franko-m12-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Eine Schlüsselablage mit eigenem OpenPGP-Schlüssel (Passphrase im Speicher-Schlüsselbund).
fn person(dir: &Path, name: &str, email: &str, secrets: &dyn SecretStore) -> (Crypto, KeyInfo) {
    let crypto = Crypto::open_for_tests(dir.to_path_buf(), TrustAnchors::empty()).unwrap();
    let key = crypto
        .generate(name, email, Some(&Secret::new("geheim")), Some(secrets))
        .unwrap();
    (crypto, key)
}

fn exchange(from: &Crypto, key: &KeyInfo, to: &Crypto) {
    let public = from.export_public(&key.key).unwrap();
    to.import(public.as_bytes(), None, None, None).unwrap();
}

struct Setup {
    h: Harness,
    imap: Imap,
    smtp: Smtp,
    crypto: Crypto,
    own: KeyInfo,
    /// Anna: eigene Ablage, kennt Tims öffentlichen Schlüssel.
    anna: (Crypto, KeyInfo, Arc<MemoryStore>),
}

/// Tim mit eigenem Schlüssel; Anna mit Schlüssel, den Tim kennt. `inbox`: Mails, die vorher im
/// Posteingang liegen (gebaut mit Annas Ablage).
fn setup(
    name: &str,
    cache: CacheLocation,
    inbox: impl FnOnce(&Crypto, &KeyInfo, &Arc<MemoryStore>) -> Vec<Vec<u8>>,
) -> Setup {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let root = temp(name);
    let mut account = account(0);
    let secrets = Arc::new(MemoryStore::default());
    let (crypto, own) = person(&root.join("tim-keys"), "Tim", "tim@example.org", &*secrets);
    let anna_secrets = Arc::new(MemoryStore::default());
    let (anna, anna_key) = person(
        &root.join("anna-keys"),
        "Anna",
        "anna@example.org",
        &*anna_secrets,
    );
    exchange(&anna, &anna_key, &crypto);
    exchange(&crypto, &own, &anna);

    let imap = rt.block_on(Imap::start(ImapConfig::default()));
    for raw in inbox(&anna, &anna_key, &anna_secrets) {
        imap.append("INBOX", &raw, &[], now() - 60);
    }
    let smtp = rt.block_on(Smtp::start(SmtpConfig::default()));
    account.imap.port = imap.port;
    let mut out = ServerConfig::new(Protocol::Smtp);
    out.host = "localhost".into();
    out.port = smtp.port;
    out.security = Security::Tls;
    out.username = "tim@example.org".into();
    out.trusted_certs = vec![fingerprint(&cert("server-a"))];
    account.smtp = out;
    for proto in [Protocol::Imap, Protocol::Smtp] {
        secrets
            .set(
                &SecretKey::new(account.id.clone(), proto),
                "Privat",
                &Secret::new(PASSWORD),
            )
            .unwrap();
    }
    let id = account.id.clone();
    let app = common::app(&account, &secrets, cache).with_crypto(crypto.clone());
    let mut h = Harness::boot(app, rt);
    h.send(Message::WindowOpened(
        window::Id::unique(),
        WindowKind::Main,
    ));
    h.until("Rollen und online", |app| {
        app.roles
            .values()
            .any(|r| r.target(Role::Sent).is_some() && r.target(Role::Drafts).is_some())
            && matches!(app.sync_status.get(&id), Some(SyncStatus::Online(_)))
    });
    Setup {
        h,
        imap,
        smtp,
        crypto,
        own,
        anna: (anna, anna_key, anna_secrets),
    }
}

fn mail(from: &str, to: &str, subject: &str, body: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nDate: Tue, 15 Dec 2026 09:00:00 +0100\r\n\
         Message-ID: <{}@example.org>\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\n{body}\r\n",
        subject.replace(' ', "-")
    )
    .into_bytes()
}

/// Signierte Mail von `key` an Tim, mit der `Autocrypt:`-Kopfzeile des Absenders (ADR 0023).
fn with_autocrypt(from: &Crypto, key: &KeyInfo, secrets: &MemoryStore, subject: &str) -> Vec<u8> {
    let email = key.emails[0].clone();
    let raw = mail(
        &format!("Bernd <{email}>"),
        "Tim <tim@example.org>",
        subject,
        "Hallo Tim, mein Schlüssel kommt mit.",
    );
    let signed = from
        .protect(
            &raw,
            Method::OpenPgp,
            Some(&key.key),
            None,
            Some(&key.key),
            Some(secrets),
        )
        .unwrap();
    let announced = from.announce(&key.key, &email, true).unwrap();
    let mut out = format!("Autocrypt: {}\r\n", announced.autocrypt).into_bytes();
    out.extend_from_slice(&signed);
    out
}

fn loaded(app: &Franko) -> Option<&Loaded> {
    app.preview.as_ref().and_then(|r| r.loaded()).map(|l| &**l)
}

/// Klickt im Hauptfenster auf `label` und arbeitet die Nachrichten ab.
fn click_main(h: &mut Harness, label: &str) {
    let clicked: Vec<Message> = {
        let mut ui = h.main_ui();
        ui.click(label).unwrap_or_else(|_| panic!("{label}"));
        ui.into_messages().collect()
    };
    for m in clicked {
        h.send(m);
    }
}

fn id_of(app: &Franko, subject: &str) -> Option<i64> {
    app.list.ids.iter().copied().find(|id| {
        app.list
            .rows
            .get(id)
            .is_some_and(|r| r.subject_text == subject)
    })
}

fn settle(h: &mut Harness, ms: u64) {
    let start = Instant::now();
    h.eventually("warten", |_| start.elapsed() > Duration::from_millis(ms));
}

fn compose_ui(app: &Franko, w: window::Id) -> Simulator<'_, Message> {
    let tokens = Tokens::bundled().unwrap();
    Simulator::with_size(
        franko_app::iced_settings(&tokens),
        (1100.0, 860.0),
        app.view(w),
    )
}

fn new_mail(h: &mut Harness, to: &str, subject: &str, text: &str) -> window::Id {
    h.send(Message::NewMail);
    h.until("Fenster offen", |app| app.composers.len() == 1);
    let w = *h.app.composers.keys().next().unwrap();
    h.send(Message::Compose(
        w,
        ComposeMsg::Input(Field::To, format!("{to},")),
    ));
    h.send(Message::Compose(w, ComposeMsg::Subject(subject.into())));
    // Modus Formatiert (Vorgabe): getippt im WYSIWYG-Editor.
    h.send(Message::Compose(
        w,
        ComposeMsg::Rich(franko_app::app::compose_rich::RichMsg::Edit(
            franko_app::ui::rich_editor::Action::Type(text.to_owned()),
        )),
    ));
    w
}

/// Alle Dateien unter `dir` (rekursiv), die `needle` enthalten.
fn files_containing(dir: &Path, needle: &[u8]) -> Vec<PathBuf> {
    let mut hits = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return hits;
    };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            hits.extend(files_containing(&path, needle));
        } else if std::fs::read(&path)
            .is_ok_and(|data| data.windows(needle.len()).any(|w| w == needle))
        {
            hits.push(path);
        }
    }
    hits
}

// ------------------------------------------------------------------------------------------------
// Lesen

#[test]
fn decrypted_text_is_shown_but_never_cached_indexed_or_logged() {
    let log = log();
    let root = temp("lesen-cache");
    let cache = CacheLocation::Disk {
        data: root.join("data"),
        cache: root.join("cache"),
    };
    let Setup {
        mut h, imap: _imap, ..
    } = setup("lesen", cache, |anna, key, secrets| {
        let raw = mail(
            "Anna <anna@example.org>",
            "Tim <tim@example.org>",
            "Vertraulich",
            &format!("Hallo Tim,\r\n\r\n{SECRET}\r\n"),
        );
        let protected = anna
            .protect(
                &raw,
                Method::OpenPgp,
                Some(&key.key),
                Some(&["tim@example.org".to_owned()]),
                Some(&key.key),
                Some(&**secrets),
            )
            .unwrap();
        assert!(!String::from_utf8_lossy(&protected).contains(SECRET));
        vec![protected]
    });
    h.until("Mail in der Liste", |app| {
        id_of(app, "Vertraulich").is_some()
    });
    let id = id_of(&h.app, "Vertraulich").unwrap();
    h.send(Message::SelectMessage(id));
    h.until("entschlüsselt", |app| {
        app.preview
            .as_ref()
            .and_then(|r| r.loaded())
            .is_some_and(|l| matches!(l.crypt, Crypt::Opened(_)))
    });
    {
        let l = h.app.preview.as_ref().unwrap().loaded().unwrap().clone();
        let Crypt::Opened(status) = &l.crypt else {
            unreachable!()
        };
        assert!(status.encrypted.is_some(), "Schloss");
        assert_eq!(status.signatures.len(), 1, "signiert und verschlüsselt");
        assert_ne!(status.seal(), Some(Seal::Red));
        let text: String = l
            .body
            .iter()
            .flat_map(|b| b.spans.iter().map(|(t, _)| t.as_str()))
            .collect();
        assert!(text.contains(SECRET), "Klartext angezeigt: {text}");
    }
    // Der Mailkopf zeigt Schloss und Siegel.
    assert!(h.main_ui().find("Verschlüsselt · OpenPGP").is_ok());

    // Die Antwort zitiert den Klartext: Ihr Entwurf liegt nur versiegelt ab (ADR 0020).
    h.send(Message::Respond(Kind::Reply, Pane::Preview));
    h.until("Antwort offen", |app| app.composers.len() == 1);
    let w = *h.app.composers.keys().next().unwrap();
    let draft_id = {
        let c = &h.app.composers[&w];
        assert!(c.draft.text.contains(SECRET), "Zitat");
        assert!(
            c.draft.confidential && c.draft.encrypt,
            "verschlüsselt vorbelegt"
        );
        c.draft.id.clone()
    };
    // Das neue Fenster sichert seinen Entwurf sofort.
    let store = h.app.store().unwrap().clone();
    h.until("Entwurf gesichert", |_| {
        store.draft(&draft_id).unwrap().is_some()
    });
    let json = store.draft(&draft_id).unwrap().unwrap();
    assert!(json.contains("sealed") && !json.contains(SECRET), "{json}");

    // Volltextindex arbeiten lassen, dann Platte und Protokoll durchsuchen.
    settle(&mut h, 1500);
    while store.index_pending(100).unwrap() > 0 {}
    drop(store);
    let hits = files_containing(&root, SECRET.as_bytes());
    assert!(hits.is_empty(), "Klartext auf der Platte: {hits:?}");
    let logged = String::from_utf8_lossy(&log.0.lock().unwrap()).into_owned();
    assert!(!logged.is_empty(), "Protokoll wurde mitgeschnitten");
    assert!(!logged.contains(SECRET), "Klartext im Protokoll");
}

// ------------------------------------------------------------------------------------------------
// Schreiben

#[test]
fn missing_recipient_key_marks_the_chip_and_never_sends_plaintext() {
    let _ = log();
    let Setup {
        mut h, smtp, own, ..
    } = setup("fehlt", CacheLocation::Memory, |_, _, _| Vec::new());
    let w = new_mail(
        &mut h,
        "Bernd <bernd@example.org>",
        "Ohne Schlüssel",
        "Hallo Bernd",
    );
    h.send(Message::Compose(w, ComposeMsg::ToggleEncrypt));
    let draft = h.app.composers[&w].draft.clone();
    assert!(draft.encrypt);
    let plan = h.app.crypto_plan(&draft);
    assert_eq!(plan.own.as_ref().map(|k| &k.key), Some(&own.key));
    assert!(plan.lacks("bernd@example.org"), "Chip markiert");
    {
        let mut ui = compose_ui(&h.app, w);
        ui.find(compose_window::LOOKUP_BUTTON).unwrap();
        ui.find(compose_window::SIGN_ONLY).unwrap();
    }

    // Senden mit „Verschlüsseln“ geht nicht – nichts im Postausgang, nichts beim Server.
    h.send(Message::Compose(w, ComposeMsg::Send));
    settle(&mut h, 300);
    assert!(h.app.composers.contains_key(&w), "Fenster bleibt offen");
    let problem = h.app.composers[&w].problem.clone().unwrap_or_default();
    assert!(problem.contains("bernd@example.org"), "{problem}");
    assert!(h.app.store().unwrap().outbox_list().unwrap().is_empty());
    assert!(smtp.messages().is_empty());

    // „Nur signieren“: geht signiert hinaus, nicht verschlüsselt.
    h.send(Message::Compose(w, ComposeMsg::SignOnly));
    {
        let d = &h.app.composers[&w].draft;
        assert!(!d.encrypt && d.sign);
    }
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("versendet", |_| !smtp.messages().is_empty());
    let sent = String::from_utf8_lossy(&smtp.messages()[0].data).into_owned();
    assert!(sent.contains("multipart/signed"), "{sent}");
    assert!(sent.contains("application/pgp-signature"));
    assert!(!sent.contains("multipart/encrypted"));
}

#[test]
fn encrypted_mail_goes_out_encrypted_and_the_sent_copy_opens_with_the_own_key() {
    let _ = log();
    let Setup {
        mut h,
        imap,
        smtp,
        crypto,
        anna: (anna, _, anna_secrets),
        ..
    } = setup("senden", CacheLocation::Memory, |_, _, _| Vec::new());
    let w = new_mail(&mut h, "Anna <anna@example.org>", "Geheim", SECRET);
    // Alle Schlüssel da: Franko schlägt Verschlüsseln vor.
    assert!(compose_ui(&h.app, w).find(compose_window::NOT_NOW).is_ok());
    h.send(Message::Compose(w, ComposeMsg::SuggestEncrypt(true)));
    h.send(Message::Compose(w, ComposeMsg::ToggleSign));
    {
        let d = &h.app.composers[&w].draft;
        assert!(d.encrypt && d.sign);
    }
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("versendet", |_| !smtp.messages().is_empty());
    let sent = smtp.messages()[0].data.clone();
    let text = String::from_utf8_lossy(&sent).into_owned();
    assert!(text.contains("multipart/encrypted"), "{text}");
    assert!(!text.contains(SECRET), "Klartext auf der Leitung");
    // Anna kann lesen.
    let opened = anna
        .open_message(&sent, Some(&*anna_secrets), KeyOffers::Ask)
        .unwrap();
    assert!(String::from_utf8_lossy(&opened.message).contains(SECRET));
    assert_eq!(opened.status.signatures.len(), 1, "signiert");
    assert_ne!(opened.status.seal(), Some(Seal::Red));

    // Kopie in Gesendet: verschlüsselt, mit dem eigenen Schlüssel lesbar.
    h.eventually("Kopie in Gesendet", |_| {
        !imap.subjects("Gesendet").is_empty()
    });
    let copy = imap.with_mailstore(|m| m.folder("Gesendet").unwrap().messages[0].raw.to_vec());
    assert!(!String::from_utf8_lossy(&copy).contains(SECRET));
    let secrets = h.app.secrets().cloned();
    let mine = crypto
        .open_message(&copy, secrets.as_deref(), KeyOffers::Ask)
        .unwrap();
    assert!(String::from_utf8_lossy(&mine.message).contains(SECRET));
    assert!(mine.status.encrypted.is_some());
}

// ------------------------------------------------------------------------------------------------
// Mitgeschickte Schlüssel (M17)

/// Bernd: eigene Ablage, Tim kennt ihn noch nicht.
fn bernd(name: &str) -> (Crypto, KeyInfo, MemoryStore) {
    let secrets = MemoryStore::default();
    let (crypto, key) = person(&temp(name), "Bernd", "bernd@example.org", &secrets);
    (crypto, key, secrets)
}

#[test]
fn key_sent_along_is_offered_and_after_accepting_used_to_encrypt() {
    let _ = log();
    let (bernd, bernd_key, bernd_secrets) = bernd("angebot-bernd");
    let offered = with_autocrypt(&bernd, &bernd_key, &bernd_secrets, "Mit Schluessel");
    let Setup {
        mut h,
        imap: _imap,
        smtp,
        crypto,
        ..
    } = setup("angebot", CacheLocation::Memory, |_, _, _| vec![offered]);
    h.until("Mail in der Liste", |app| {
        id_of(app, "Mit Schluessel").is_some()
    });
    let id = id_of(&h.app, "Mit Schluessel").unwrap();
    h.send(Message::SelectMessage(id));
    h.until("geprüft", |app| {
        loaded(app).is_some_and(|l| matches!(l.crypt, Crypt::Opened(_)))
    });
    {
        let l = loaded(&h.app).unwrap();
        let Crypt::Opened(status) = &l.crypt else {
            unreachable!()
        };
        assert_eq!(status.seal(), Some(Seal::Yellow), "gelb bis zum Übernehmen");
        let offer = l.offer.as_ref().expect("Angebot im Mailkopf");
        assert_eq!(offer.fingerprint, bernd_key.key.fingerprint);
        assert!(!l.offer_changes);
    }
    {
        let mut ui = h.main_ui();
        ui.find("Bernd hat einen OpenPGP-Schlüssel mitgeschickt.")
            .unwrap();
        ui.find(crypto_view::OFFER_REJECT).unwrap();
    }
    assert!(!crypto.has_accepted("bernd@example.org"));

    // Antwort mit „Verschlüsseln“: Chip markiert, der Hinweis bietet den Schlüssel an.
    let w = new_mail(&mut h, "Bernd <bernd@example.org>", "Geheim", SECRET);
    h.send(Message::Compose(w, ComposeMsg::ToggleEncrypt));
    let plan = h.app.crypto_plan(&h.app.composers[&w].draft);
    assert!(plan.lacks("bernd@example.org"), "Chip markiert");
    assert_eq!(
        plan.offered_for("bernd@example.org"),
        Some(bernd_key.key.fingerprint.as_str())
    );
    compose_ui(&h.app, w)
        .find(compose_window::OFFER_ACCEPT)
        .unwrap();
    h.send(Message::Compose(w, ComposeMsg::Send));
    settle(&mut h, 300);
    assert!(smtp.messages().is_empty(), "nichts unverschlüsselt hinaus");

    // Übernehmen im Mailkopf: Siegel grün, Leiste weg, die Mail geht verschlüsselt hinaus.
    click_main(&mut h, crypto_view::OFFER_ACCEPT);
    h.until("übernommen", |app| {
        loaded(app).is_some_and(|l| {
            l.offer.is_none()
                && matches!(&l.crypt, Crypt::Opened(s) if s.seal() == Some(Seal::Green))
        })
    });
    assert!(crypto.has_accepted("bernd@example.org"));
    let plan = h.app.crypto_plan(&h.app.composers[&w].draft);
    assert!(!plan.lacks("bernd@example.org") && plan.offered.is_empty());
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("versendet", |_| !smtp.messages().is_empty());
    let sent = smtp.messages()[0].data.clone();
    let text = String::from_utf8_lossy(&sent).into_owned();
    assert!(text.contains("multipart/encrypted"), "{text}");
    assert!(!text.contains(SECRET));
    let opened = bernd
        .open_message(&sent, Some(&bernd_secrets), KeyOffers::Ask)
        .unwrap();
    assert!(String::from_utf8_lossy(&opened.message).contains(SECRET));
}

#[test]
fn rejected_key_stays_away_until_undo_and_can_be_taken_while_composing() {
    let _ = log();
    let (bernd, bernd_key, bernd_secrets) = bernd("ablehnen-bernd");
    let first = with_autocrypt(&bernd, &bernd_key, &bernd_secrets, "Erste");
    let second = with_autocrypt(&bernd, &bernd_key, &bernd_secrets, "Zweite");
    let Setup {
        mut h,
        imap: _imap,
        crypto,
        ..
    } = setup("ablehnen", CacheLocation::Memory, |_, _, _| {
        vec![first, second]
    });
    h.until("Mails in der Liste", |app| {
        id_of(app, "Erste").is_some() && id_of(app, "Zweite").is_some()
    });
    let open = |h: &mut Harness, subject: &str| {
        let id = id_of(&h.app, subject).unwrap();
        h.send(Message::SelectMessage(id));
        h.until("geprüft", |app| {
            app.preview.as_ref().is_some_and(|r| {
                r.id == id
                    && r.loaded()
                        .is_some_and(|l| matches!(l.crypt, Crypt::Opened(_)))
            })
        });
    };
    open(&mut h, "Erste");
    assert!(loaded(&h.app).unwrap().offer.is_some());
    let rejected = |app: &Franko| {
        app.preview
            .as_ref()
            .is_some_and(|r| r.seal.rejected.is_some())
            && loaded(app).is_some_and(|l| l.offer.is_none())
    };

    // „Nicht übernehmen“: Leiste weg, „Rückgängig“ holt das Angebot zurück.
    click_main(&mut h, crypto_view::OFFER_REJECT);
    h.until("abgelehnt", rejected);
    assert!(h.main_ui().find(crypto_view::OFFER_REJECTED).is_ok());
    assert!(crypto.offers().is_empty());
    click_main(&mut h, crypto_view::UNDO);
    h.until("wieder angeboten", |app| {
        loaded(app).is_some_and(|l| l.offer.is_some())
    });
    assert_eq!(crypto.offers().len(), 1);

    // Noch einmal abgelehnt: Auch die zweite Mail mit demselben Schlüssel bietet nichts an.
    click_main(&mut h, crypto_view::OFFER_REJECT);
    h.until("abgelehnt", rejected);
    open(&mut h, "Zweite");
    assert!(loaded(&h.app).unwrap().offer.is_none(), "nicht erneut");
    assert!(crypto.offers().is_empty());
    assert!(!crypto.has_accepted("bernd@example.org"));

    let email = "bernd@example.org".to_owned();
    let fpr = bernd_key.key.fingerprint.clone();
    crypto.restore_offer(&email, &fpr).unwrap();

    // Übernehmen im Verfassen-Fenster.
    let w = new_mail(&mut h, "Bernd <bernd@example.org>", "Hallo", "Hallo Bernd");
    h.send(Message::Compose(w, ComposeMsg::ToggleEncrypt));
    h.send(Message::Compose(w, ComposeMsg::AcceptOffer(email, fpr)));
    h.until("übernommen", |app| {
        !app.crypto_plan(&app.composers[&w].draft)
            .lacks("bernd@example.org")
    });
    assert!(crypto.has_accepted("bernd@example.org"));
    assert!(crypto.offers().is_empty());
}

#[test]
fn sent_mails_carry_the_own_key_as_the_identity_says() {
    let _ = log();
    let Setup {
        mut h,
        imap,
        smtp,
        own,
        anna: (anna, _, anna_secrets),
        ..
    } = setup("kopf", CacheLocation::Memory, |_, _, _| Vec::new());
    let header = |raw: &[u8], name: &str| -> Option<String> {
        let text = String::from_utf8_lossy(raw);
        let (head, _) = text.split_once("\r\n\r\n")?;
        let unfolded = head.replace("\r\n ", " ").replace("\r\n\t", " ");
        unfolded
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name}: ")).map(str::to_owned))
    };

    // Vorgabe: unsigniert an Bernd (ohne Schlüssel) – Autocrypt ja, OpenPGP-Kopfzeile nein.
    let w = new_mail(&mut h, "Bernd <bernd@example.org>", "Offen", "Hallo Bernd");
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("versendet", |_| smtp.messages().len() == 1);
    let first = smtp.messages()[0].data.clone();
    let autocrypt = header(&first, "Autocrypt").expect("Autocrypt-Kopfzeile");
    assert!(
        autocrypt.starts_with("addr=tim@example.org; keydata="),
        "{autocrypt}"
    );
    assert!(header(&first, "OpenPGP").is_none());
    let parsed = franko_crypto::Autocrypt::parse(&autocrypt).unwrap();
    assert!(!parsed.prefer_encrypt);

    // Identität: kein Autocrypt, Verschlüsselung bevorzugen, Schlüssel anhängen; signiert.
    let account = h.app.settings.accounts[0].id.clone();
    for (option, on) in [
        (PgpOption::Autocrypt, false),
        (PgpOption::PreferEncrypt, true),
        (PgpOption::AttachKey, true),
    ] {
        h.send(Message::Identity(IdentityMsg::OpenPgp(
            account.clone(),
            0,
            option,
            on,
        )));
    }
    {
        let identity = &h.app.settings.accounts[0].identities[0];
        assert!(!identity.autocrypt && identity.prefer_encrypt && identity.attach_key);
    }
    let w = new_mail(
        &mut h,
        "Bernd <bernd@example.org>",
        "Signiert",
        "Hallo Bernd",
    );
    h.send(Message::Compose(w, ComposeMsg::ToggleSign));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("versendet", |_| smtp.messages().len() == 2);
    let second = smtp.messages()[1].data.clone();
    let text = String::from_utf8_lossy(&second).into_owned();
    assert!(header(&second, "Autocrypt").is_none(), "abgeschaltet");
    assert_eq!(
        header(&second, "OpenPGP").as_deref(),
        Some(format!("id={}; preference=signencrypt", own.key.fingerprint).as_str())
    );
    assert!(text.contains("application/pgp-keys"), "{text}");
    assert!(text.contains("OpenPGP_0x"), "Dateiname");

    // Verschlüsselt an Anna: außen „[...]“, innen der echte Betreff; in Gesendet ebenso.
    let w = new_mail(&mut h, "Anna <anna@example.org>", "Vertraulich", SECRET);
    h.send(Message::Compose(w, ComposeMsg::SuggestEncrypt(true)));
    h.send(Message::Compose(w, ComposeMsg::Send));
    h.eventually("versendet", |_| smtp.messages().len() == 3);
    let third = smtp.messages()[2].data.clone();
    assert_eq!(header(&third, "Subject").as_deref(), Some("[...]"));
    let opened = anna
        .open_message(&third, Some(&*anna_secrets), KeyOffers::Ask)
        .unwrap();
    let inner = String::from_utf8_lossy(&opened.message).into_owned();
    assert!(inner.contains("Subject: Vertraulich"), "{inner}");
    h.eventually("Kopie in Gesendet", |_| {
        imap.subjects("Gesendet").len() == 3
    });
    assert!(
        imap.subjects("Gesendet").iter().any(|s| s == "[...]"),
        "{:?}",
        imap.subjects("Gesendet")
    );
}

// ------------------------------------------------------------------------------------------------
// Schlüsselverzeichnisse (M17 Teil B)

/// Jemand mit eigener Ablage und Schlüssel.
fn stranger(dir: &str, name: &str, email: &str) -> (Crypto, KeyInfo, MemoryStore) {
    let secrets = MemoryStore::default();
    let (crypto, key) = person(&temp(dir), name, email, &secrets);
    (crypto, key, secrets)
}

#[test]
fn keys_from_directories_while_composing_and_in_the_seal() {
    use franko_app::app::ReaderMsg;
    use franko_discovery::keys::Endpoints;
    let _ = log();
    let (bernd, bernd_key, _) = stranger("verz-bernd", "Bernd", "bernd@example.org");
    let (dora, dora_key, dora_secrets) = stranger("verz-dora", "Dora", "dora@example.org");
    // Dora signiert, Tim kennt ihren Schlüssel nicht (keine Autocrypt-Kopfzeile).
    let signed = dora
        .protect(
            &mail(
                "Dora <dora@example.org>",
                "Tim <tim@example.org>",
                "Von Dora",
                "Hallo",
            ),
            Method::OpenPgp,
            Some(&dora_key.key),
            None,
            Some(&dora_key.key),
            Some(&dora_secrets),
        )
        .unwrap();
    let inbox = signed.clone();
    let Setup { mut h, crypto, .. } =
        setup("verzeichnisse", CacheLocation::Memory, move |_, _, _| {
            vec![inbox]
        });
    let signer_id = crypto
        .open_message(&signed, None, KeyOffers::Ask)
        .unwrap()
        .status
        .signatures[0]
        .signer_id
        .clone();

    let server = h.rt.block_on(franko_net::testing::HttpServer::start());
    server.put(
        "/vks/vks/v1/by-email/bernd%40example.org",
        bernd.export_public(&bernd_key.key).unwrap().into_bytes(),
    );
    server.put(
        &format!("/vks/vks/v1/by-fingerprint/{signer_id}"),
        dora.export_public(&dora_key.key).unwrap().into_bytes(),
    );
    crypto.use_key_servers(Endpoints::local(&server.url("")));

    // Verfassen: Bernd hat keinen Schlüssel – Franko sucht von selbst und nimmt den Treffer an.
    let w = new_mail(&mut h, "Bernd <bernd@example.org>", "Hallo", "Text");
    h.eventually("Bernds Schlüssel gefunden", |app| {
        !app.crypto_plan(&app.composers[&w].draft)
            .lacks("bernd@example.org")
    });
    let record = crypto.accepted_for("bernd@example.org").unwrap();
    assert_eq!(record.fingerprint, bernd_key.key.fingerprint);
    assert_eq!(record.source, franko_crypto::KeySource::KeysOpenpgpOrg);
    let paths: Vec<String> = server.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(
        paths.len(),
        3,
        "WKD erweitert, direkt, keys.openpgp.org: {paths:?}"
    );
    assert!(paths[0].starts_with("/openpgpkey.example.org/.well-known/openpgpkey/"));
    assert!(paths[1].starts_with("/example.org/.well-known/openpgpkey/hu/"));
    for r in server.requests() {
        let head = r.head.to_ascii_lowercase();
        assert!(
            !head.contains("\r\ncookie:") && !head.contains("\r\nreferer:"),
            "{head}"
        );
    }
    h.send(Message::Compose(
        w,
        ComposeMsg::Close(franko_app::app::CloseChoice::Discard),
    ));

    // Von Hand: **Schlüssel suchen** für Carol – nichts da; Mailvelope und HKP sind nicht
    // gewählt und werden nie gefragt.
    h.until("Fenster zu", |app| app.composers.is_empty());
    let w = new_mail(&mut h, "Carol <carol@example.org>", "Hallo", "Text");
    h.send(Message::Compose(w, ComposeMsg::LookupKeys));
    h.eventually("Suche fertig", |app| {
        app.composers[&w].lookup_note.is_some() && !app.composers[&w].lookup_busy
    });
    assert_eq!(
        h.app.composers[&w].lookup_note.as_deref(),
        Some("Kein Schlüssel gefunden.")
    );
    assert!(
        server
            .requests()
            .iter()
            .all(|r| !r.path.starts_with("/mv") && !r.path.starts_with("/hkp")),
        "abgeschaltete Verzeichnisse"
    );

    // Siegel: Doras Schlüssel fehlt – **Schlüssel suchen** findet ihn nach Fingerabdruck, er
    // ist nur angeboten, das Siegel bleibt gelb.
    h.until("Mail in der Liste", |app| id_of(app, "Von Dora").is_some());
    h.send(Message::SelectMessage(id_of(&h.app, "Von Dora").unwrap()));
    h.until("geprüft", |app| {
        loaded(app).is_some_and(|l| matches!(l.crypt, Crypt::Opened(_)))
    });
    h.send(Message::Reader(Pane::Preview, ReaderMsg::Seal));
    h.main_ui().find(crypto_view::LOOKUP_SIGNER).unwrap();
    h.send(Message::Reader(
        Pane::Preview,
        ReaderMsg::LookupSigner(signer_id.clone(), Some("dora@example.org".into())),
    ));
    h.until("neu geprüft", |app| {
        loaded(app).is_some_and(|l| {
            matches!(&l.crypt, Crypt::Opened(s)
                if s.signatures[0].verdict == franko_crypto::Verdict::ValidUnknown)
        })
    });
    let offer = crypto.offer_for("dora@example.org").expect("angeboten");
    assert_eq!(offer.fingerprint, dora_key.key.fingerprint);
    assert!(crypto.accepted_for("dora@example.org").is_none());
    {
        let Crypt::Opened(status) = &loaded(&h.app).unwrap().crypt else {
            unreachable!()
        };
        assert!(status.signatures[0].notes.not_accepted);
        assert_eq!(status.seal(), Some(Seal::Yellow));
    }
}
