//! Sync-Engine gegen Dovecot aus `tests/docker-compose.yml` („full“ mit QRESYNC/NOTIFY,
//! „basic“ ohne CONDSTORE/QRESYNC). Jeder Test nimmt ein frisches Postfach.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-imap --features it --test dovecot_sync -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{Engine, PW, eventually, find_folder, folder, scope, subjects};
use franko_core::account::{AuthMethod, Security};
use franko_core::secret::Secret;
use franko_imap::sync::EngineCommand;
use franko_imap::testing::sample_mail;
use franko_imap::{Command, ImapConfig, Session};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_store::Store;

fn user() -> String {
    use rand::RngCore as _;
    format!("it-sync-{:08x}", rand::thread_rng().next_u32())
}

fn full(user: &str) -> ImapConfig {
    ImapConfig {
        host: "localhost".into(),
        port: 10993,
        security: Security::Tls,
        auth: AuthMethod::Automatic,
        username: user.into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

fn basic(user: &str) -> ImapConfig {
    ImapConfig {
        port: 11143,
        security: Security::None,
        plaintext_confirmed: true,
        ..full(user)
    }
}

async fn client(cfg: &ImapConfig) -> Session {
    let mut s = Session::connect(cfg).await.unwrap();
    s.login(
        &cfg.username,
        &Secret::new(PW),
        cfg.auth,
        cfg.plaintext_confirmed,
    )
    .await
    .unwrap();
    s
}

async fn append(s: &mut Session, folder: &str, subject: &str, flags: &str) {
    let raw = sample_mail(subject, "Anna <anna@example.org>", "Hallo aus Dovecot");
    s.run_ok(
        Command::new("APPEND")
            .astring(folder)
            .raw(&format!("({flags})"))
            .string(&raw),
    )
    .await
    .unwrap();
}

async fn seed(s: &mut Session) {
    append(s, "INBOX", "Eins", "\\Seen").await;
    append(s, "INBOX", "Zwei", "").await;
    append(s, "INBOX", "Drei", "").await;
    for cmd in ["CREATE", "SUBSCRIBE"] {
        s.run_ok(Command::new(cmd).astring("Projekte/Franko"))
            .await
            .unwrap();
    }
    append(s, "Projekte/Franko", "Tief", "").await;
}

/// Erstabgleich, neue Mail und Flag-Änderung eines anderen Programms, Löschung.
async fn common_flow(cfg: ImapConfig) -> (Arc<Store>, Engine, Session) {
    let mut other = client(&cfg).await;
    seed(&mut other).await;
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 2));
    engine.synced().await;

    let inbox = folder(&store, "INBOX");
    assert_eq!((inbox.total, inbox.unseen), (3, 2));
    assert_eq!(subjects(&store, "INBOX"), vec!["Drei", "Eins", "Zwei"]);
    assert_eq!(subjects(&store, "Projekte/Franko"), vec!["Tief"]);
    for name in ["Drafts", "Sent", "Trash", "Archive"] {
        folder(&store, name);
    }

    // Neue Mail per IDLE.
    append(&mut other, "INBOX", "Neu", "").await;
    let took = eventually(5, || subjects(&store, "INBOX").contains(&"Neu".to_string())).await;
    eprintln!("Dovecot {}: neue Mail nach {took:?}", cfg.port);

    // Flags von außen.
    other
        .run_ok(Command::new("SELECT").astring("INBOX"))
        .await
        .unwrap();
    other
        .run_ok(Command::new("UID STORE").raw("2 +FLAGS (\\Flagged)"))
        .await
        .unwrap();
    eventually(5, || {
        store
            .flags(inbox.id, 2)
            .unwrap()
            .is_some_and(|f| f.contains(&"\\Flagged".to_string()))
    })
    .await;

    // Löschen von außen.
    other
        .run_ok(Command::new("UID STORE").raw("1 +FLAGS.SILENT (\\Deleted)"))
        .await
        .unwrap();
    other.run_ok(Command::new("EXPUNGE")).await.unwrap();
    eventually(5, || store.flags(inbox.id, 1).unwrap().is_none()).await;
    (store, engine, other)
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_full_sync_push_and_uidvalidity() {
    let user = user();
    let cfg = full(&user);
    let (store, engine, mut other) = common_flow(cfg).await;

    // NOTIFY: ein anderer Ordner ohne Abfrage (Intervall 2 s, also höchstens kurz danach).
    append(&mut other, "Projekte/Franko", "Per NOTIFY", "").await;
    eventually(5, || {
        subjects(&store, "Projekte/Franko").contains(&"Per NOTIFY".to_string())
    })
    .await;

    // UIDVALIDITY: Ordner löschen und neu anlegen. Der Cache kennt „Temp“ erst nach dem nächsten
    // Abgleich und verliert ihn kurz, wenn er auf dem Server fehlt – daher `find_folder`.
    for cmd in ["CREATE", "SUBSCRIBE"] {
        other
            .run_ok(Command::new(cmd).astring("Temp"))
            .await
            .unwrap();
    }
    append(&mut other, "Temp", "Weg 1", "").await;
    append(&mut other, "Temp", "Weg 2", "").await;
    engine.handle.send(EngineCommand::SyncNow);
    eventually(5, || {
        find_folder(&store, "Temp").is_some() && subjects(&store, "Temp").len() == 2
    })
    .await;
    let before = folder(&store, "Temp").state.uidvalidity;
    other.run_ok(Command::new("UNSELECT")).await.unwrap();
    other
        .run_ok(Command::new("DELETE").astring("Temp"))
        .await
        .unwrap();
    for cmd in ["CREATE", "SUBSCRIBE"] {
        other
            .run_ok(Command::new(cmd).astring("Temp"))
            .await
            .unwrap();
    }
    append(&mut other, "Temp", "Neu angelegt", "").await;
    engine.handle.send(EngineCommand::SyncNow);
    eventually(5, || {
        find_folder(&store, "Temp").is_some_and(|f| f.state.uidvalidity != before)
            && subjects(&store, "Temp") == vec!["Neu angelegt".to_string()]
    })
    .await;
    other.logout().await;
    engine.stop().await;
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_basic_sync_without_condstore_and_qresync() {
    let user = user();
    let cfg = basic(&user);
    let (store, engine, other) = common_flow(cfg.clone()).await;
    engine.stop().await;
    other.logout().await;

    // Neustart mit vollem Cache: Abgleich über UIDs und Flags.
    let mut other = client(&cfg).await;
    append(&mut other, "INBOX", "Nach Neustart", "").await;
    let mut engine = Engine::spawn(cfg, PW, &store, scope(2, 3600));
    engine.synced().await;
    assert_eq!(
        subjects(&store, "INBOX"),
        vec!["Drei", "Nach Neustart", "Neu", "Zwei"]
    );
    other.logout().await;
    engine.stop().await;
}

/// Flags einer Mail, wie ein anderes Programm sie sieht.
async fn server_flags(s: &mut Session, folder: &str, uid: u32) -> String {
    s.run_ok(Command::new("EXAMINE").astring(folder))
        .await
        .unwrap();
    let done = s
        .run(Command::new("UID FETCH").raw(&format!("{uid} (FLAGS)")))
        .await
        .unwrap();
    done.untagged
        .iter()
        .map(|r| String::from_utf8_lossy(r.bytes()).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// M04: Lesen setzt `\Seen` über die Warteschlange am Server, „ungelesen“ entfernt es wieder;
/// Inhalte außerhalb des Vorab-Zeitraums holt die Engine beim Öffnen.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_seen_sync_and_body_on_demand() {
    use franko_core::action::Action;
    let user = user();
    let cfg = full(&user);
    let mut other = client(&cfg).await;
    append(&mut other, "INBOX", "Ungelesen", "").await;
    let old = sample_mail("Alt", "Anna <anna@example.org>", "Alter Inhalt");
    other
        .run_ok(
            Command::new("APPEND")
                .astring("INBOX")
                .raw("() \"01-Jan-2020 10:00:00 +0000\"")
                .string(&old),
        )
        .await
        .unwrap();
    let store = Arc::new(Store::open_in_memory().unwrap());
    let account = common::account();
    let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 300));
    engine.synced().await;
    let inbox = folder(&store, "INBOX");
    let uidvalidity = inbox.state.uidvalidity.unwrap();

    // Gelesen: wie die Oberfläche – Cache sofort, Server über die Warteschlange.
    for (add, remove, expect) in [
        (vec!["\\Seen".to_owned()], vec![], true),
        (vec![], vec!["\\Seen".to_owned()], false),
    ] {
        store.set_flags_local(inbox.id, 1, &add, &remove).unwrap();
        store
            .enqueue(
                &account,
                &Action::SetFlags {
                    folder: "INBOX".into(),
                    uidvalidity,
                    uid: 1,
                    add,
                    remove,
                },
                0,
            )
            .unwrap();
        engine.handle.send(EngineCommand::QueueChanged);
        let mut seen = None;
        for _ in 0..50 {
            let flags = server_flags(&mut other, "INBOX", 1).await;
            if flags.contains("\\Seen") == expect {
                seen = Some(expect);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(seen, Some(expect), "\\Seen am Server");
    }
    eventually(5, || store.queued(&account).unwrap().is_empty()).await;

    // Älter als 30 Tage: kein Inhalt im Cache, bis die Oberfläche ihn anfordert.
    assert_eq!(store.body(inbox.id, 2).unwrap(), None);
    engine.handle.send(EngineCommand::FetchBody(inbox.id, 2));
    eventually(5, || store.body(inbox.id, 2).unwrap().is_some()).await;
    let body = store.body(inbox.id, 2).unwrap().unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Alter Inhalt"));
    other.logout().await;
    engine.stop().await;
}

fn threaded_mail(subject: &str, msgid: &str, references: &[&str]) -> Vec<u8> {
    let mut head = format!(
        "From: Markus <markus@example.org>\r\nTo: Tim <tim@example.org>\r\nSubject: {subject}\r\n\
         Date: Mon, 14 Dec 2026 10:00:00 +0100\r\nMessage-ID: <{msgid}>\r\n"
    );
    if let Some(last) = references.last() {
        head.push_str(&format!("In-Reply-To: <{last}>\r\n"));
        let refs: Vec<String> = references.iter().map(|r| format!("<{r}>")).collect();
        head.push_str(&format!("References: {}\r\n", refs.join("\r\n ")));
    }
    format!("{head}MIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nText\r\n").into_bytes()
}

async fn append_raw(s: &mut Session, folder: &str, raw: &[u8]) {
    s.run_ok(Command::new("APPEND").astring(folder).raw("()").string(raw))
        .await
        .unwrap();
}

/// M06: `References` kommen beim Abgleich mit; eine neue Antwort per APPEND – auch eine, deren
/// direkte Elternmail fehlt – hängt sich in den bestehenden Thread, eine eigene Antwort aus Sent
/// gehört dazu.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_append_reply_joins_thread() {
    use franko_core::thread::{ThreadInput, build};
    let user = user();
    let cfg = full(&user);
    let mut other = client(&cfg).await;
    append_raw(&mut other, "INBOX", &threaded_mail("Angebot", "a@x", &[])).await;
    append_raw(
        &mut other,
        "Sent",
        &threaded_mail("Re: Angebot", "s@x", &["a@x"]),
    )
    .await;
    append_raw(&mut other, "INBOX", &threaded_mail("Anderes", "o@x", &[])).await;
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 300));
    engine.synced().await;
    let inbox = folder(&store, "INBOX");
    let sent = folder(&store, "Sent");

    let trees = || {
        let rows = store.thread_rows(&[inbox.id, sent.id]).unwrap();
        let inputs: Vec<ThreadInput> = rows
            .iter()
            .map(|r| ThreadInput {
                id: r.id,
                message_id: r.message_id.clone(),
                in_reply_to: r.in_reply_to.clone(),
                references: r.references.clone(),
                subject: r.subject_text.clone(),
                date: r.internal_date.unwrap_or(0),
            })
            .collect();
        let subjects: std::collections::HashMap<i64, String> = rows
            .iter()
            .map(|r| (r.id, r.subject_text.clone()))
            .collect();
        let mut out: Vec<Vec<String>> = build(&inputs)
            .iter()
            .map(|t| {
                let mut s: Vec<String> = t.ids().iter().map(|id| subjects[id].clone()).collect();
                s.sort();
                s
            })
            .collect();
        out.sort();
        out
    };
    assert_eq!(
        trees(),
        vec![
            vec!["Anderes".to_owned()],
            vec!["Angebot".to_owned(), "Re: Angebot".to_owned()]
        ]
    );

    // Antwort auf die eigene Antwort; References nennt die Kette, gefaltet.
    append_raw(
        &mut other,
        "INBOX",
        &threaded_mail("AW: Re: Angebot", "b@x", &["a@x", "s@x"]),
    )
    .await;
    eventually(5, || {
        subjects(&store, "INBOX").contains(&"AW: Re: Angebot".to_string())
    })
    .await;
    // Gruppen sind nach ihrem Inhalt sortiert: „AW: …“ vor „Anderes“ (Byte-Reihenfolge).
    assert_eq!(
        trees(),
        vec![
            vec![
                "AW: Re: Angebot".to_owned(),
                "Angebot".to_owned(),
                "Re: Angebot".to_owned()
            ],
            vec!["Anderes".to_owned()],
        ]
    );
    other.logout().await;
    engine.stop().await;
}

/// Rollen aus dem echten Server-Zustand: Name- und Special-Use-Angaben wie geliefert.
fn roles_of(
    store: &Store,
    settings: &franko_core::roles::FolderSettings,
) -> Vec<franko_core::roles::Resolved> {
    let folders = store.folders(&common::account()).unwrap();
    let refs: Vec<franko_core::roles::FolderRef<'_>> = folders
        .iter()
        .map(|f| franko_core::roles::FolderRef {
            name: &f.info.name,
            delimiter: f.info.delimiter,
            special_use: f.info.special_use.as_deref(),
            selectable: f.info.selectable,
        })
        .collect();
    franko_core::roles::resolve(&refs, settings)
}

/// M07, Kriterium 1 (und 3, vorbereitet für M08): `Sent` trägt `\Sent`, `Gesendet` ist nur ein
/// Name. `Sent` ist Quelle und Standardziel, `Gesendet` Vorschlag; nach dem Anhaken zeigt die
/// Rolle Mails aus beiden, das Ziel bleibt `Sent`.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_sent_and_gesendet_form_one_role() {
    use franko_core::roles::{FolderSettings, Origin, SpecialRole};

    let user = user();
    let cfg = full(&user);
    let mut other = client(&cfg).await;
    for cmd in ["CREATE", "SUBSCRIBE"] {
        other
            .run_ok(Command::new(cmd).astring("Gesendet"))
            .await
            .unwrap();
    }
    append(&mut other, "Sent", "Aus Franko", "\\Seen").await;
    append(&mut other, "Gesendet", "Vom Handy", "").await;

    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 2));
    engine.synced().await;
    assert_eq!(subjects(&store, "Gesendet"), vec!["Vom Handy"]);
    assert_eq!(
        folder(&store, "Sent").info.special_use.as_deref(),
        Some("\\Sent")
    );

    let mut settings = FolderSettings::default();
    let roles = roles_of(&store, &settings);
    let sent = roles.iter().find(|r| r.role == SpecialRole::Sent).unwrap();
    assert_eq!(sent.sources().collect::<Vec<_>>(), ["Sent"]);
    assert_eq!(
        sent.target.as_deref(),
        Some("Sent"),
        "Server-Ordner ist Standardziel"
    );
    let gesendet = sent
        .candidates
        .iter()
        .find(|c| c.name == "Gesendet")
        .unwrap();
    assert_eq!(
        (gesendet.origin, gesendet.source),
        (Origin::Suggestion, false)
    );

    // Anhaken: beide Ordner sind Quelle, das Ziel bleibt der Server-Ordner.
    settings.set_source(sent, "Gesendet", true);
    let roles = roles_of(&store, &settings);
    let sent = roles.iter().find(|r| r.role == SpecialRole::Sent).unwrap();
    assert_eq!(sent.sources().collect::<Vec<_>>(), ["Sent", "Gesendet"]);
    assert_eq!(sent.target.as_deref(), Some("Sent"));
    let mut mails: Vec<String> = sent.sources().flat_map(|f| subjects(&store, f)).collect();
    mails.sort();
    assert_eq!(
        mails,
        ["Aus Franko", "Vom Handy"],
        "Rolle zeigt Mails aus beiden"
    );

    // Die übrigen Rollen kommen aus den Server-Attributen der Testinstanz.
    for (role, name) in [
        (SpecialRole::Drafts, "Drafts"),
        (SpecialRole::Archive, "Archive"),
        (SpecialRole::Junk, "Junk"),
        (SpecialRole::Trash, "Trash"),
    ] {
        let r = roles.iter().find(|r| r.role == role).unwrap();
        assert_eq!(r.target.as_deref(), Some(name), "{role:?}");
    }
    engine.stop().await;
}
