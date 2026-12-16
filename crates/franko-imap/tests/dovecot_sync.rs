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
