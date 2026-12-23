//! M12 in der Oberfläche: verschlüsselte Mail lesen (Klartext nur im Speicher – weder Cache noch
//! Protokoll), fehlender Empfängerschlüssel sperrt „Verschlüsseln“ (kein Klartext-Versand),
//! verschlüsselt senden mit lesbarer Kopie in Gesendet. Gegen Mock-IMAP und Mock-SMTP.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use common::{Harness, PASSWORD, account, now};
use franko_app::app::{ComposeMsg, Franko, Message, Pane, WindowKind};
use franko_app::compose::{Field, Kind};
use franko_app::crypto::{Crypt, Crypto};
use franko_app::folders::Role;
use franko_app::sync::{CacheLocation, SyncStatus};
use franko_app::theme::Tokens;
use franko_app::ui::compose_window;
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
        ui.find(compose_window::WKD_BUTTON).unwrap();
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
