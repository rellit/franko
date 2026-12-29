//! Sync-Engine gegen den Mock-Server: Erstabgleich, Push (IDLE/NOTIFY), Abfrage, Offline,
//! UIDVALIDITY, Server ohne CONDSTORE/QRESYNC, Verbindungsbudget, Offline-Warteschlange.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{Engine, PW, account, config, eventually, find_folder, folder, now, scope, subjects};
use franko_core::account::{AuthMethod, Security, SyncScope};
use franko_core::action::Action;
use franko_core::secret::Secret;
use franko_imap::sync::{Activity, Attention, EngineCommand, Event, PushMode};
use franko_imap::testing::{Mailstore, MockConfig, MockServer, sample_mail};
use franko_imap::{Command, ImapConfig, Session};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_store::Store;

fn imap(port: u16) -> ImapConfig {
    ImapConfig {
        host: "localhost".into(),
        port,
        security: Security::Tls,
        auth: AuthMethod::Automatic,
        username: "tim@example.org".into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

trait Start {
    fn start(server: &MockServer, store: &Arc<Store>, scope: SyncScope) -> Engine;
    fn start_with(server: &MockServer, store: &Arc<Store>, scope: SyncScope, pw: &str) -> Engine;
}

impl Start for Engine {
    fn start(server: &MockServer, store: &Arc<Store>, scope: SyncScope) -> Engine {
        Engine::spawn(imap(server.port), PW, store, scope)
    }

    fn start_with(server: &MockServer, store: &Arc<Store>, scope: SyncScope, pw: &str) -> Engine {
        Engine::spawn(imap(server.port), pw, store, scope)
    }
}

fn seed(server: &MockServer) {
    let t = now();
    server.append(
        "INBOX",
        &sample_mail("Hallo", "Anna <anna@example.org>", "Hi"),
        &["\\Seen"],
        t,
    );
    server.append(
        "INBOX",
        &sample_mail("Rechnung", "shop@example.com", "Bitte zahlen"),
        &[],
        t,
    );
    server.append(
        "INBOX",
        &sample_mail("Alt", "Bob <bob@example.org>", "Lange her"),
        &[],
        t - 90 * 86_400,
    );
    server.append(
        "Archiv",
        &sample_mail("Abgelegt", "anna@example.org", "x"),
        &["\\Seen"],
        t,
    );
    server.append(
        "Alt",
        &sample_mail("Unabonniert", "x@example.org", "x"),
        &[],
        t,
    );
}

/// Eine zweite Sitzung, wie ein anderes Mailprogramm.
async fn other_client(server: &MockServer) -> Session {
    let cfg = imap(server.port);
    let mut s = Session::connect(&cfg).await.unwrap();
    s.login(&cfg.username, &Secret::new(PW), cfg.auth, false)
        .await
        .unwrap();
    s
}

#[tokio::test]
async fn initial_sync_lists_folders_counts_headers_and_bodies() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, SyncScope::default());
    engine.synced().await;

    let folders = store.folders(&account()).unwrap();
    let names: Vec<&str> = folders.iter().map(|f| f.info.name.as_str()).collect();
    assert_eq!(names[0], "INBOX", "Posteingang zuerst");
    for n in [
        "Gesendet",
        "Entw&APw-rfe",
        "Papierkorb",
        "Archiv",
        "Archiv/2025",
        "Projekte",
        "Projekte/Franko",
        "Alt",
    ] {
        assert!(names.contains(&n), "{n} fehlt in {names:?}");
    }
    let inbox = folder(&store, "INBOX");
    assert_eq!((inbox.total, inbox.unseen), (3, 2));
    assert_eq!(inbox.display_name(), "Posteingang");
    let drafts = folder(&store, "Entw&APw-rfe");
    assert_eq!(drafts.display_name(), "Entwürfe");
    assert_eq!(drafts.info.special_use.as_deref(), Some("\\Drafts"));
    assert_eq!(
        folder(&store, "Gesendet").info.special_use.as_deref(),
        Some("\\Sent")
    );
    assert_eq!(folder(&store, "Projekte/Franko").depth(), 1);
    assert!(!folder(&store, "Projekte").info.selectable);
    let archive = folder(&store, "Archiv");
    assert_eq!((archive.total, archive.unseen), (1, 0));
    // Nicht abonniert: bekannt, aber nicht abgeglichen.
    let alt = folder(&store, "Alt");
    assert!(!alt.info.subscribed);
    assert_eq!(alt.total, 0);

    assert_eq!(subjects(&store, "INBOX"), vec!["Alt", "Hallo", "Rechnung"]);
    let list = store.messages(inbox.id, 0, 10).unwrap();
    let hallo = list
        .iter()
        .find(|m| m.subject.as_deref() == Some("Hallo"))
        .unwrap();
    assert!(hallo.seen);
    assert_eq!(hallo.from[0].email().as_deref(), Some("anna@example.org"));
    // Inhalte der letzten 30 Tage sind da, ältere nicht.
    let old = list
        .iter()
        .find(|m| m.subject.as_deref() == Some("Alt"))
        .unwrap();
    assert!(hallo.has_body && !old.has_body);
    let body = store.body(inbox.id, hallo.uid).unwrap().unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Hi"));
    // QRESYNC wurde eingeschaltet, LIST kam mit RETURN (kein LSUB).
    let cmds = server.commands();
    assert!(cmds.contains(&"ENABLE".to_string()));
    assert!(!cmds.contains(&"LSUB".to_string()));
    engine.stop().await;
}

#[tokio::test]
async fn new_mail_arrives_via_idle_within_5s() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    let online = engine.until(10, |e| matches!(e, Event::Online(_))).await;
    assert!(matches!(online, Event::Online(PushMode::Idle)));
    engine.synced().await;

    let mut other = other_client(&server).await;
    let raw = sample_mail("Per APPEND", "carla@example.org", "Neu!");
    other
        .run_ok(Command::new("APPEND").astring("INBOX").string(&raw))
        .await
        .unwrap();
    let took = eventually(5, || {
        subjects(&store, "INBOX").contains(&"Per APPEND".to_string())
    })
    .await;
    eprintln!("APPEND → Cache per IDLE: {took:?}");
    assert!(
        server.connections().max_active <= 3,
        "zwei Verbindungen der Engine + Testclient"
    );
    other.logout().await;
    engine.stop().await;
}

#[tokio::test]
async fn polling_with_a_single_connection() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(1, 1));
    let online = engine.until(10, |e| matches!(e, Event::Online(_))).await;
    assert!(matches!(online, Event::Online(PushMode::Poll)));
    engine.synced().await;
    server.append(
        "INBOX",
        &sample_mail("Abgefragt", "d@example.org", "x"),
        &[],
        now(),
    );
    server.append(
        "Archiv/2025",
        &sample_mail("Tief", "d@example.org", "x"),
        &[],
        now(),
    );
    eventually(5, || {
        subjects(&store, "INBOX").contains(&"Abgefragt".to_string())
            && subjects(&store, "Archiv/2025") == vec!["Tief".to_string()]
    })
    .await;
    assert_eq!(
        server.connections().max_active,
        1,
        "Budget 1: keine Push-Verbindung"
    );
    engine.stop().await;
}

#[tokio::test]
async fn connection_budget_of_two_is_never_exceeded() {
    let server = MockServer::start(MockConfig {
        notify: true,
        ..MockConfig::default()
    })
    .await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 1));
    engine.synced().await;
    // Die Push-Verbindung entsteht erst nach dem Abgleich. Unter Windows dauert ihr Aufbau
    // spürbar (`localhost` wird zuerst als ::1 versucht, der Mock lauscht auf 127.0.0.1).
    eventually(10, || server.connections().active == 2).await;
    for i in 0..5 {
        server.append(
            "INBOX",
            &sample_mail(&format!("Neu {i}"), "e@example.org", "x"),
            &[],
            now(),
        );
        server.append(
            "Archiv",
            &sample_mail(&format!("Archiv {i}"), "e@example.org", "x"),
            &[],
            now(),
        );
        engine.handle.send(EngineCommand::SyncNow);
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    eventually(5, || subjects(&store, "Archiv").len() == 6).await;
    let stats = server.connections();
    assert_eq!(stats.max_active, 2, "{stats:?}");
    assert_eq!(
        stats.total, 2,
        "keine neuen Verbindungen je Abgleich: {stats:?}"
    );
    engine.stop().await;
}

#[tokio::test]
async fn notify_pushes_changes_in_other_folders() {
    let server = MockServer::start(MockConfig {
        notify: true,
        ..MockConfig::default()
    })
    .await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    // Abfrage nur stündlich: was ankommt, kam per NOTIFY.
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    // Warten, bis NOTIFY eingerichtet ist.
    eventually(5, || server.commands().contains(&"IDLE".to_string())).await;
    assert!(server.commands().contains(&"NOTIFY".to_string()));
    server.append(
        "Archiv",
        &sample_mail("Per NOTIFY", "f@example.org", "x"),
        &[],
        now(),
    );
    let took = eventually(5, || {
        subjects(&store, "Archiv").contains(&"Per NOTIFY".to_string())
    })
    .await;
    eprintln!("Archiv-Mail per NOTIFY: {took:?}");
    engine.stop().await;
}

async fn flag_changes_are_picked_up(cfg: MockConfig) {
    let server = MockServer::start(cfg).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 1));
    engine.synced().await;
    let inbox = folder(&store, "INBOX");
    let uid = server.uids("INBOX")[1];
    assert!(
        !store
            .flags(inbox.id, uid)
            .unwrap()
            .unwrap()
            .contains(&"\\Flagged".to_string())
    );

    // Ein anderes Programm markiert per STORE.
    let mut other = other_client(&server).await;
    other
        .run_ok(Command::new("SELECT").astring("INBOX"))
        .await
        .unwrap();
    other
        .run_ok(Command::new("UID STORE").raw(&format!("{uid} +FLAGS (\\Flagged \\Seen)")))
        .await
        .unwrap();
    eventually(5, || {
        let f = store.flags(inbox.id, uid).unwrap().unwrap();
        f.contains(&"\\Flagged".to_string()) && f.contains(&"\\Seen".to_string())
    })
    .await;
    assert_eq!(folder(&store, "INBOX").unseen, 1);

    // Flags weg und eine Mail gelöscht.
    server.set_flags("INBOX", uid, &[]);
    let first = server.uids("INBOX")[0];
    server.expunge("INBOX", first);
    eventually(5, || {
        store.flags(inbox.id, uid).unwrap().unwrap().is_empty()
            && store.flags(inbox.id, first).unwrap().is_none()
    })
    .await;
    // Auch in einem Ordner ohne Push (Abfrage).
    let a = server.uids("Archiv")[0];
    server.set_flags("Archiv", a, &["\\Seen", "$Wichtig"]);
    let archive = folder(&store, "Archiv");
    eventually(5, || {
        store.flags(archive.id, a).unwrap().unwrap()
            == vec!["\\Seen".to_string(), "$Wichtig".to_string()]
    })
    .await;
    other.logout().await;
    engine.stop().await;
}

#[tokio::test]
async fn flag_changes_with_qresync() {
    flag_changes_are_picked_up(MockConfig::default()).await;
}

#[tokio::test]
async fn flag_changes_with_condstore_only() {
    flag_changes_are_picked_up(MockConfig {
        qresync: false,
        ..MockConfig::default()
    })
    .await;
}

#[tokio::test]
async fn flag_changes_without_condstore_and_qresync() {
    flag_changes_are_picked_up(MockConfig::basic()).await;
}

#[tokio::test]
async fn sync_without_extensions_uses_lsub_and_uid_compare() {
    let server = MockServer::start(MockConfig::basic()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    assert_eq!(subjects(&store, "INBOX"), vec!["Alt", "Hallo", "Rechnung"]);
    assert!(
        folder(&store, "Gesendet").info.special_use.is_none(),
        "ohne SPECIAL-USE"
    );
    assert!(!folder(&store, "Alt").info.subscribed, "Abos per LSUB");
    let cmds = server.commands();
    assert!(cmds.contains(&"LSUB".to_string()));
    assert!(!cmds.contains(&"ENABLE".to_string()));
    assert!(!cmds.contains(&"NOTIFY".to_string()));

    // Neustart mit gefülltem Cache: Abgleich über UIDs und Flags.
    engine.stop().await;
    server.expunge("INBOX", server.uids("INBOX")[0]);
    server.append(
        "INBOX",
        &sample_mail("Danach", "g@example.org", "x"),
        &[],
        now(),
    );
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    assert_eq!(subjects(&store, "INBOX"), vec!["Alt", "Danach", "Rechnung"]);
    engine.stop().await;
}

#[tokio::test]
async fn qresync_restart_removes_vanished_mails() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let engine = {
        let mut e = Engine::start(&server, &store, scope(2, 3600));
        e.synced().await;
        e
    };
    engine.stop().await;
    let uids = server.uids("INBOX");
    server.expunge("INBOX", uids[0]);
    server.set_flags("INBOX", uids[2], &["\\Answered"]);
    server.clear_commands();
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    let inbox = folder(&store, "INBOX");
    assert_eq!(store.uids(inbox.id).unwrap(), uids[1..].to_vec());
    assert_eq!(
        store.flags(inbox.id, uids[2]).unwrap().unwrap(),
        vec!["\\Answered"]
    );
    // Mit QRESYNC braucht es dafür weder UID SEARCH noch einen Flag-Vergleich.
    let cmds = server.commands();
    assert!(!cmds.contains(&"UID SEARCH".to_string()), "{cmds:?}");
    engine.stop().await;
}

#[tokio::test]
async fn uidvalidity_change_rebuilds_folder_without_ghosts() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    let inbox = folder(&store, "INBOX");
    let before = inbox.state.uidvalidity;

    // Neue UIDs: aus 1,2,3 werden nach dem Löschen von 1 die UIDs 1,2 – dieselben Zahlen, andere
    // Mails. Ohne Neuaufbau stünde „Hallo“ weiter unter UID 1.
    server.expunge("INBOX", 1);
    server.bump_uidvalidity("INBOX");
    engine.handle.send(EngineCommand::SyncNow);
    eventually(5, || folder(&store, "INBOX").state.uidvalidity != before).await;
    engine.synced().await;
    assert_eq!(subjects(&store, "INBOX"), vec!["Alt", "Rechnung"]);
    let inbox = folder(&store, "INBOX");
    assert_eq!(store.uids(inbox.id).unwrap(), server.uids("INBOX"));
    assert_eq!(inbox.total, 2);
    engine.stop().await;
}

#[tokio::test]
async fn restart_offline_keeps_cache_and_resumes_on_reconnect() {
    let dir = std::env::temp_dir().join(format!("franko-sync-offline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    {
        let store = Arc::new(Store::open(&dir).unwrap());
        let mut engine = Engine::start(&server, &store, scope(2, 3600));
        engine.synced().await;
        engine.stop().await;
    }

    // „Neustart“ ohne Netz: alles kommt aus dem Cache.
    server.set_reachable(false);
    let store = Arc::new(Store::open(&dir).unwrap());
    let inbox = folder(&store, "INBOX");
    assert_eq!((inbox.total, inbox.unseen), (3, 2));
    assert_eq!(subjects(&store, "INBOX"), vec!["Alt", "Hallo", "Rechnung"]);
    assert_eq!(store.folders(&account()).unwrap().len(), 9);

    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    let offline = engine
        .until(5, |e| matches!(e, Event::Offline { .. }))
        .await;
    let Event::Offline { retry_in, .. } = offline else {
        unreachable!()
    };
    assert_eq!(retry_in, Duration::from_millis(100));
    // Weitere Versuche warten länger (bis zur Obergrenze).
    let Event::Offline { retry_in, .. } = engine
        .until(5, |e| matches!(e, Event::Offline { .. }))
        .await
    else {
        unreachable!()
    };
    assert_eq!(retry_in, Duration::from_millis(200));

    // Während der Pause kommt Post; dann ist das Netz zurück.
    server.append(
        "INBOX",
        &sample_mail("Während offline", "h@example.org", "x"),
        &[],
        now(),
    );
    server.set_reachable(true);
    engine.until(5, |e| matches!(e, Event::Online(_))).await;
    engine.synced().await;
    assert!(subjects(&store, "INBOX").contains(&"Während offline".to_string()));

    // Verbindung bricht mitten im Betrieb ab: die Engine verbindet sich neu.
    server.set_reachable(false);
    engine
        .until(5, |e| matches!(e, Event::Offline { .. }))
        .await;
    server.set_reachable(true);
    server.append(
        "INBOX",
        &sample_mail("Nach Abbruch", "h@example.org", "x"),
        &[],
        now(),
    );
    engine.until(5, |e| matches!(e, Event::Online(_))).await;
    engine.synced().await;
    assert!(subjects(&store, "INBOX").contains(&"Nach Abbruch".to_string()));
    engine.stop().await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn offline_queue_is_replayed_or_discarded() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    engine.stop().await;

    let inbox = folder(&store, "INBOX");
    let validity = inbox.state.uidvalidity.unwrap();
    let uid = server.uids("INBOX")[1];
    let set = |folder: &str, uidvalidity: u32, uid: u32, add: &[&str], remove: &[&str]| {
        Action::SetFlags {
            folder: folder.into(),
            uidvalidity,
            uid,
            add: add.iter().map(|s| (*s).to_string()).collect(),
            remove: remove.iter().map(|s| (*s).to_string()).collect(),
        }
    };
    // Offline gelesen und markiert (Cache zuerst, dann Warteschlange).
    store
        .set_flags_local(inbox.id, uid, &["\\Seen".into(), "\\Flagged".into()], &[])
        .unwrap();
    store
        .enqueue(
            &account(),
            &set("INBOX", validity, uid, &["\\Seen", "\\Flagged"], &[]),
            now(),
        )
        .unwrap();
    // Veraltet (Ordner neu aufgebaut), Ordner weg, ungültiges Flag: verwerfen.
    store
        .enqueue(
            &account(),
            &set("INBOX", validity + 7, uid, &["\\Deleted"], &[]),
            now(),
        )
        .unwrap();
    store
        .enqueue(
            &account(),
            &set("Gibt es nicht", 1, 1, &["\\Seen"], &[]),
            now(),
        )
        .unwrap();
    store
        .enqueue(
            &account(),
            &set("INBOX", validity, uid, &["kaputt)"], &[]),
            now(),
        )
        .unwrap();
    assert_eq!(store.queued(&account()).unwrap().len(), 4);

    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    assert!(store.queued(&account()).unwrap().is_empty());
    let flags = server.flags("INBOX", uid).unwrap();
    assert!(flags.contains(&"\\Seen".to_string()) && flags.contains(&"\\Flagged".to_string()));
    assert!(!flags.contains(&"\\Deleted".to_string()));
    // Der Abgleich danach überschreibt die lokale Änderung nicht.
    let local = store.flags(inbox.id, uid).unwrap().unwrap();
    assert!(local.contains(&"\\Flagged".to_string()), "{local:?}");

    // Online: neue Aktion wird sofort abgespielt.
    store
        .set_flags_local(inbox.id, uid, &[], &["\\Flagged".into()])
        .unwrap();
    store
        .enqueue(
            &account(),
            &set("INBOX", validity, uid, &[], &["\\Flagged"]),
            now(),
        )
        .unwrap();
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(5, || {
        !server
            .flags("INBOX", uid)
            .unwrap()
            .contains(&"\\Flagged".to_string())
    })
    .await;
    eventually(5, || store.queued(&account()).unwrap().is_empty()).await;
    engine.stop().await;
}

#[tokio::test]
async fn rejected_password_waits_for_a_new_one() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start_with(&server, &store, scope(2, 3600), "falsch");
    let e = engine
        .until(5, |e| matches!(e, Event::NeedsAttention(_)))
        .await;
    assert!(matches!(
        e,
        Event::NeedsAttention(Attention::AuthRejected(_))
    ));
    // Kein Dauerfeuer auf den Server, solange der Nutzer nichts tut.
    let attempts = server.connections().total;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(server.connections().total, attempts);
    engine
        .handle
        .send(EngineCommand::SetPassword(Secret::new(PW)));
    engine.synced().await;
    assert_eq!(folder(&store, "INBOX").total, 3);
    engine.stop().await;
}

/// 100 000 Mails in einem Ordner: Erstabgleich der Kopfdaten und erneuter Abgleich, jeweils
/// mit und ohne CONDSTORE/QRESYNC; Zeit und Speicher.
/// `cargo test --release -p franko-imap --test sync -- --ignored --nocapture header_sync_100k`
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "Messung, dauert"]
async fn header_sync_100k() {
    for (label, cfg) in [
        ("QRESYNC", MockConfig::default()),
        ("ohne CONDSTORE/QRESYNC", MockConfig::basic()),
    ] {
        measure_100k(label, cfg).await;
    }
}

async fn measure_100k(label: &str, cfg: MockConfig) {
    const N: u32 = 100_000;
    let server = MockServer::start(MockConfig {
        noise: false,
        ..cfg
    })
    .await;
    let t = now() - 400 * 86_400;
    server.append_bulk("Archiv", N, |i| {
        let raw = sample_mail(
            &format!("Nachricht Nummer {i} über etwas Wichtiges"),
            &format!("Absender {i} <absender{i}@example.org>"),
            "Kurzer Text.",
        );
        (raw, t + i64::from(i))
    });
    let dir = std::env::temp_dir().join(format!("franko-sync-100k-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = Arc::new(Store::open(&dir).unwrap());
    let rss_before = proc_status("VmRSS");
    let hwm_before = proc_status("VmHWM");
    let start = Instant::now();
    let mut engine = Engine::start(&server, &store, scope(1, 3600));
    engine.until(600, |e| matches!(e, Event::Idle)).await;
    let first = start.elapsed();
    let hwm_after = proc_status("VmHWM");
    assert_eq!(folder(&store, "Archiv").total, N);
    engine.stop().await;

    // Erneuter Abgleich mit vollem Cache, ein paar Änderungen am Server.
    for uid in [10, 50_000, 99_999] {
        server.set_flags("Archiv", uid, &["\\Seen"]);
    }
    server.expunge("Archiv", 77);
    let start = Instant::now();
    let mut engine = Engine::start(&server, &store, scope(1, 3600));
    engine.until(600, |e| matches!(e, Event::Idle)).await;
    let again = start.elapsed();
    let archive = folder(&store, "Archiv");
    assert_eq!((archive.total, archive.unseen), (N - 1, N - 4));
    engine.stop().await;

    let db: u64 = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok()?.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum();
    eprintln!(
        "100k Kopfdaten ({label}): Erstabgleich {:.1} s, erneuter Abgleich {:.2} s; \
         RSS vorher {} MiB, Spitze danach {} MiB (Zuwachs höchstens {} MiB); Cache {} MiB",
        first.as_secs_f64(),
        again.as_secs_f64(),
        rss_before / 1024,
        hwm_after / 1024,
        hwm_after.saturating_sub(hwm_before.max(rss_before)) / 1024,
        db / (1024 * 1024)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wert aus `/proc/self/status` in KiB (nur Linux; sonst 0).
fn proc_status(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(':').map(str::trim))
        .and_then(|v| v.trim_end_matches(" kB").trim().parse().ok())
        .unwrap_or(0)
}

/// M04: Inhalte außerhalb des Vorab-Zeitraums kommen beim Öffnen – sofort, wenn online, sonst
/// nach dem Verbinden.
#[tokio::test]
async fn bodies_are_fetched_on_demand() {
    let server = MockServer::start(MockConfig::default()).await;
    let old = server.append(
        "INBOX",
        &sample_mail("Alt", "a@example.org", "Alter Inhalt"),
        &[],
        now() - 400 * 86_400,
    );
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 300));
    engine.synced().await;
    let inbox = folder(&store, "INBOX").id;
    assert_eq!(
        store.body(inbox, old).unwrap(),
        None,
        "älter als der Vorab-Zeitraum"
    );

    engine.handle.send(EngineCommand::FetchBody(inbox, old));
    engine
        .until(
            5,
            |e| matches!(e, Event::BodyLoaded(f, u) if *f == inbox && *u == old),
        )
        .await;
    let body = store.body(inbox, old).unwrap().unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Alter Inhalt"));

    // Gibt es die Mail nicht (mehr), sagt die Engine das.
    engine.handle.send(EngineCommand::FetchBody(inbox, 999));
    engine
        .until(5, |e| matches!(e, Event::BodyMissing(_, 999)))
        .await;

    // Offline angefordert: kommt nach dem Wiederverbinden.
    let older = server.append(
        "INBOX",
        &sample_mail("Älter", "b@example.org", "Noch älter"),
        &[],
        now() - 500 * 86_400,
    );
    engine.handle.send(EngineCommand::SyncNow);
    engine.synced().await;
    server.set_reachable(false);
    engine.handle.send(EngineCommand::SyncNow);
    engine
        .until(10, |e| matches!(e, Event::Offline { .. }))
        .await;
    engine.handle.send(EngineCommand::FetchBody(inbox, older));
    server.set_reachable(true);
    engine
        .until(
            10,
            |e| matches!(e, Event::BodyLoaded(f, u) if *f == inbox && *u == older),
        )
        .await;
    assert!(store.body(inbox, older).unwrap().is_some());
    engine.stop().await;
}

/// Eine geöffnete Mail kommt vor dem Rest eines laufenden Abgleichs (nicht erst danach); die
/// Engine meldet, was sie tut: Ordner mit Zahl der neuen Mails, Vorabladen paketweise, Warten.
#[tokio::test]
async fn opened_mail_jumps_the_sync_and_progress_is_reported() {
    let server = MockServer::start(MockConfig::default()).await;
    let old = server.append(
        "INBOX",
        &sample_mail("Alt", "a@example.org", "Alter Inhalt"),
        &[],
        now() - 400 * 86_400,
    );
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(1, 300));
    engine.synced().await;
    let inbox = folder(&store, "INBOX").id;
    let archive = folder(&store, "Archiv").id;
    for i in 0..50 {
        server.append(
            "Archiv",
            &sample_mail(&format!("Neu {i}"), "b@example.org", "Text"),
            &[],
            now(),
        );
    }

    engine.handle.send(EngineCommand::SyncNow);
    engine.handle.send(EngineCommand::FetchBody(inbox, old));
    let mut seen = Vec::new();
    loop {
        let e = engine.until(10, |_| true).await;
        let idle = matches!(e, Event::Idle);
        seen.push(e);
        if idle {
            break;
        }
    }
    let body = seen
        .iter()
        .position(|e| matches!(e, Event::BodyLoaded(f, u) if *f == inbox && *u == old))
        .expect("Inhalt im selben Durchgang geholt");
    let first_prefetch = seen
        .iter()
        .position(|e| matches!(e, Event::Activity(Activity::Prefetch { .. })))
        .expect("Vorabladen gemeldet");
    assert!(
        body < first_prefetch,
        "geöffnete Mail vor dem Vorabladen: {seen:?}"
    );
    assert!(
        seen.iter()
            .any(|e| matches!(e, Event::Activity(Activity::Body(f)) if *f == inbox)),
        "Holen gemeldet"
    );
    assert!(
        seen.iter().any(|e| matches!(
            e,
            Event::Activity(Activity::Folder { folder, fetched: 50, expected: 50 })
                if *folder == archive
        )),
        "Ordner mit Fortschritt: {seen:?}"
    );
    let packets: Vec<(usize, usize)> = seen
        .iter()
        .filter_map(|e| match e {
            Event::Activity(Activity::Prefetch {
                folder,
                done,
                total,
            }) if *folder == archive => Some((*done, *total)),
            _ => None,
        })
        .collect();
    assert_eq!(packets, [(0, 50), (20, 50), (40, 50)]);
    assert_eq!(subjects(&store, "Archiv").len(), 50);
    engine
        .until(5, |e| matches!(e, Event::Activity(Activity::Waiting)))
        .await;
    engine.stop().await;
}

/// M07: Opt-in „Standardziele am Server markieren“ – die Warteschlange setzt
/// `/private/specialuse` per METADATA, die Ordnerliste übernimmt das Attribut. Ohne METADATA
/// geht kein Befehl an den Server.
#[tokio::test]
async fn special_use_is_set_via_metadata_only_when_supported() {
    for metadata in [true, false] {
        let server = MockServer::start(MockConfig {
            metadata,
            ..MockConfig::default()
        })
        .await;
        seed(&server);
        server.create_folder("Gesendete Objekte", None, true);
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut engine = Engine::start(&server, &store, scope(2, 3600));
        let features = engine.until(5, |e| matches!(e, Event::Features(_))).await;
        assert!(matches!(
            features,
            Event::Features(f) if f.mark_special_use == metadata
        ));
        engine.synced().await;
        assert_eq!(folder(&store, "Gesendete Objekte").info.special_use, None);
        server.clear_commands();

        store
            .enqueue(
                &account(),
                &Action::SetSpecialUse {
                    folder: "Gesendete Objekte".into(),
                    attribute: "\\Sent".into(),
                },
                now(),
            )
            .unwrap();
        engine.handle.send(EngineCommand::QueueChanged);
        eventually(5, || store.queued(&account()).unwrap().is_empty()).await;
        let sent = server
            .commands()
            .iter()
            .filter(|c| c.starts_with("SETMETADATA"))
            .count();
        if metadata {
            assert_eq!(sent, 1);
            assert_eq!(
                server.special_use("Gesendete Objekte").as_deref(),
                Some("\\Sent")
            );
            eventually(5, || {
                folder(&store, "Gesendete Objekte")
                    .info
                    .special_use
                    .as_deref()
                    == Some("\\Sent")
            })
            .await;
        } else {
            assert_eq!(sent, 0, "ohne METADATA nichts an den Server");
            assert_eq!(server.special_use("Gesendete Objekte"), None);
        }
        engine.stop().await;
    }
}

/// Zeile im Cache zu einem Betreff in einem Ordner.
fn row(store: &Store, name: &str, subject: &str) -> i64 {
    let f = folder(store, name);
    let ids = store
        .message_ids(&[f.id], franko_store::ListQuery::default())
        .unwrap();
    store
        .summaries(&ids)
        .unwrap()
        .into_iter()
        .find(|m| m.subject_text == subject)
        .unwrap_or_else(|| panic!("{subject} fehlt in {name}"))
        .id
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// M08: Verschieben, Spam (mit `$Junk`), Kopieren, endgültig Löschen und Rückgängig – mit und
/// ohne MOVE. Der Cache zeigt das Ergebnis sofort, der Server nach dem Abspielen.
#[tokio::test]
async fn actions_reach_the_server_with_and_without_move() {
    for move_ in [true, false] {
        let server = MockServer::start(MockConfig {
            move_,
            ..MockConfig::default()
        })
        .await;
        seed(&server);
        server.create_folder("Spam", Some("\\Junk"), true);
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut engine = Engine::start(&server, &store, scope(2, 3600));
        engine.synced().await;
        server.clear_commands();
        let a = account();
        let id = |name: &str| folder(&store, name).id;

        // Verschieben und Spam als Mehrfachauswahl in einem Schritt.
        let hallo = row(&store, "INBOX", "Hallo");
        let rechnung = row(&store, "INBOX", "Rechnung");
        store
            .queue_move(&a, hallo, id("Archiv"), &[], &[], now())
            .unwrap();
        store
            .queue_move(
                &a,
                rechnung,
                id("Spam"),
                &["$Junk".into()],
                &["$NotJunk".into()],
                now(),
            )
            .unwrap();
        assert_eq!(subjects(&store, "INBOX"), ["Alt"], "Cache sofort");
        engine.handle.send(EngineCommand::QueueChanged);
        eventually(5, || store.queued(&a).unwrap().is_empty()).await;
        assert_eq!(server.subjects("INBOX"), ["Alt"]);
        assert_eq!(sorted(server.subjects("Archiv")), ["Abgelegt", "Hallo"]);
        assert_eq!(server.subjects("Spam"), ["Rechnung"]);
        let spam_uid = server.uids("Spam")[0];
        assert!(
            server
                .flags("Spam", spam_uid)
                .unwrap()
                .contains(&"$Junk".to_owned())
        );
        // Die Zeilen tragen jetzt die UIDs des Ziels (COPYUID).
        let m = store.summary(hallo).unwrap().unwrap();
        assert_eq!((m.folder, m.moving_to), (id("Archiv"), None));
        assert!(server.uids("Archiv").contains(&m.uid));
        let commands = server.commands();
        if move_ {
            assert!(
                commands.iter().any(|c| c.starts_with("UID MOVE")),
                "{commands:?}"
            );
        } else {
            assert!(!commands.iter().any(|c| c.starts_with("UID MOVE")));
            assert!(
                commands.iter().any(|c| c.starts_with("UID COPY")),
                "{commands:?}"
            );
            assert!(
                commands.iter().any(|c| c.starts_with("UID EXPUNGE")),
                "{commands:?}"
            );
        }

        // Rückgängig: beide zurück in den Posteingang, `$Junk` wieder weg.
        store
            .queue_move(&a, hallo, id("INBOX"), &[], &[], now())
            .unwrap();
        store
            .queue_move(&a, rechnung, id("INBOX"), &[], &["$Junk".into()], now())
            .unwrap();
        engine.handle.send(EngineCommand::QueueChanged);
        eventually(5, || store.queued(&a).unwrap().is_empty()).await;
        assert_eq!(
            sorted(server.subjects("INBOX")),
            ["Alt", "Hallo", "Rechnung"]
        );
        assert_eq!(server.subjects("Spam"), Vec::<String>::new());
        let back = store.summary(rechnung).unwrap().unwrap();
        assert!(
            !server
                .flags("INBOX", back.uid)
                .unwrap()
                .contains(&"$Junk".to_owned())
        );

        // Kopieren und endgültig Löschen.
        let alt = row(&store, "INBOX", "Alt");
        store.queue_copy(&a, alt, id("Archiv/2025"), now()).unwrap();
        store.queue_expunge(&a, alt, now()).unwrap();
        engine.handle.send(EngineCommand::QueueChanged);
        eventually(5, || store.queued(&a).unwrap().is_empty()).await;
        assert_eq!(server.subjects("Archiv/2025"), ["Alt"]);
        assert_eq!(sorted(server.subjects("INBOX")), ["Hallo", "Rechnung"]);
        eventually(5, || subjects(&store, "Archiv/2025") == ["Alt"]).await;
        engine.stop().await;
    }
}

/// M08: Offline ausgeführte Aktionen laufen nach dem Verbinden genau einmal.
#[tokio::test]
async fn offline_actions_run_exactly_once() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let a = account();
    let engine = Engine::start(&server, &store, scope(2, 3600));
    let mut engine = engine;
    engine.synced().await;
    engine.stop().await;

    // Offline: kopieren, verschieben, als gelesen markieren.
    let archiv = folder(&store, "Archiv").id;
    let rechnung = row(&store, "INBOX", "Rechnung");
    let alt = row(&store, "INBOX", "Alt");
    store.queue_copy(&a, rechnung, archiv, now()).unwrap();
    store
        .queue_move(&a, alt, archiv, &["\\Seen".into()], &[], now())
        .unwrap();
    assert_eq!(store.queued(&a).unwrap().len(), 2);

    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    assert!(store.queued(&a).unwrap().is_empty());
    assert_eq!(
        sorted(server.subjects("Archiv")),
        ["Abgelegt", "Alt", "Rechnung"],
        "genau eine Kopie"
    );
    assert_eq!(sorted(server.subjects("INBOX")), ["Hallo", "Rechnung"]);
    engine.stop().await;
    // Ein weiterer Start spielt nichts doppelt ab.
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    assert_eq!(server.subjects("Archiv").len(), 3);
    assert_eq!(
        sorted(subjects(&store, "Archiv")),
        ["Abgelegt", "Alt", "Rechnung"]
    );
    engine.stop().await;
}

/// M08: Ordner anlegen, umbenennen, abonnieren und löschen; Ordner leeren, alles gelesen.
#[tokio::test]
async fn folder_actions_reach_the_server() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let a = account();
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    for action in [
        Action::CreateFolder {
            name: "Projekte/Neu".into(),
        },
        Action::RenameFolder {
            from: "Projekte/Neu".into(),
            to: "Projekte/Umbenannt".into(),
        },
        Action::Subscribe {
            name: "Alt".into(),
            on: true,
        },
        Action::DeleteFolder {
            name: "Projekte/Franko".into(),
        },
    ] {
        store.enqueue(&a, &action, now()).unwrap();
    }
    store
        .queue_mark_all_seen(&a, folder(&store, "INBOX").id, now())
        .unwrap();
    store
        .queue_empty(&a, folder(&store, "Archiv").id, now())
        .unwrap();
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(5, || store.queued(&a).unwrap().is_empty()).await;
    assert_eq!(server.folder_state("Projekte/Umbenannt"), Some(true));
    assert_eq!(server.folder_state("Projekte/Neu"), None);
    assert_eq!(server.folder_state("Projekte/Franko"), None);
    assert_eq!(server.folder_state("Alt"), Some(true));
    assert!(server.subjects("Archiv").is_empty());
    for uid in server.uids("INBOX") {
        assert!(
            server
                .flags("INBOX", uid)
                .unwrap()
                .contains(&"\\Seen".to_owned())
        );
    }
    eventually(5, || {
        find_folder(&store, "Projekte/Umbenannt").is_some()
            && find_folder(&store, "Projekte/Franko").is_none()
    })
    .await;
    engine.stop().await;
}

/// M09: Die Server-Suche findet eine Mail, deren Text nicht im Cache liegt – mit und ohne
/// ESEARCH; Suchbegriffe (auch Umlaute) stehen nie im Protokoll.
#[tokio::test]
async fn server_search_finds_mails_whose_text_is_not_cached() {
    use franko_store::ListQuery;
    use franko_store::search::Query;
    for esearch in [false, true] {
        let server = MockServer::start(MockConfig {
            esearch,
            ..MockConfig::default()
        })
        .await;
        // Älter als das Vorabladen (30 Tage): nur der Kopf kommt in den Cache.
        let old = now() - 400 * 86_400;
        server.append(
            "INBOX",
            &sample_mail("Angebot", "Anna <anna@example.org>", "Die Größe passt."),
            &[],
            old,
        );
        server.append(
            "INBOX",
            &sample_mail("Gelesen", "Anna <anna@example.org>", "Größe egal"),
            &["\\Seen"],
            old,
        );
        server.append(
            "INBOX",
            &sample_mail("Andere", "Bernd <bernd@example.org>", "Nichts davon"),
            &[],
            old,
        );
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut engine = Engine::start(&server, &store, scope(2, 3600));
        engine.synced().await;
        let inbox = folder(&store, "INBOX").id;
        while store.index_pending(100).unwrap() > 0 {}
        let query = Query::parse("größe from:anna is:unread");
        assert!(
            store
                .search(&[inbox], &query, ListQuery::default())
                .unwrap()
                .is_empty(),
            "lokal nicht zu finden"
        );
        assert_eq!(store.folders_missing_bodies(&[inbox]).unwrap(), [inbox]);

        server.clear_commands();
        let (tx, rx) = tokio::sync::oneshot::channel();
        engine.handle.send(EngineCommand::Search {
            folder: "INBOX".into(),
            criteria: query.imap(),
            reply: tx,
        });
        let uids = rx.await.unwrap().unwrap();
        assert_eq!(
            store.ids_for_uids(inbox, &uids).unwrap(),
            [row(&store, "INBOX", "Angebot")]
        );
        // Befehlszeile samt RETURN/CHARSET prüft `sync::search::tests`; hier zählt, dass beide
        // Antwortformen (SEARCH, ESEARCH) gelesen werden.
        assert!(server.commands().iter().any(|c| c == "UID SEARCH"));
        // An bzw. Cc, Betreff, ohne Treffer.
        for (text, expected) in [
            ("to:tim@example.org subject:angebot", vec!["Angebot"]),
            ("nirgends", vec![]),
        ] {
            let (tx, rx) = tokio::sync::oneshot::channel();
            engine.handle.send(EngineCommand::Search {
                folder: "INBOX".into(),
                criteria: Query::parse(text).imap(),
                reply: tx,
            });
            let ids = store
                .ids_for_uids(inbox, &rx.await.unwrap().unwrap())
                .unwrap();
            let found: Vec<i64> = expected.iter().map(|s| row(&store, "INBOX", s)).collect();
            assert_eq!(ids, found, "{text}");
        }
        engine.stop().await;
    }
}

/// M09: Ohne Verbindung antwortet die Engine sofort, statt die Suche aufzuhalten.
#[tokio::test]
async fn server_search_offline_answers_at_once() {
    let store = Arc::new(Store::open_in_memory().unwrap());
    let engine = Engine::spawn(imap(1), PW, &store, scope(2, 3600));
    let (tx, rx) = tokio::sync::oneshot::channel();
    engine.handle.send(EngineCommand::Search {
        folder: "INBOX".into(),
        criteria: vec![],
        reply: tx,
    });
    let answer = tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .expect("Antwort ohne Verbindung")
        .unwrap();
    assert!(answer.is_err());
    engine.handle.send(EngineCommand::Shutdown);
}

/// M10: Entwürfe gehen per `APPEND` hinauf; ein neuer Stand ersetzt den alten über dessen
/// Message-ID, auch wenn die UID nie bekannt war.
#[tokio::test]
async fn drafts_are_appended_and_replaced_by_message_id() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let a = account();
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    let drafts = "Entw&APw-rfe";
    let draft = |n: u32| {
        format!(
            "From: tim@example.org\r\nSubject: Entwurf {n}\r\nMessage-ID: <d1.{n}@example.org>\r\n\r\nText {n}\r\n"
        )
        .into_bytes()
    };
    let flags = vec!["\\Draft".to_owned(), "\\Seen".to_owned()];
    store
        .queue_append(&a, drafts, &draft(1), &flags, now())
        .unwrap();
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(5, || store.queued(&a).unwrap().is_empty()).await;
    assert_eq!(server.subjects(drafts), ["Entwurf 1"]);
    let uid = server.uids(drafts)[0];
    assert!(
        server
            .flags(drafts, uid)
            .unwrap()
            .contains(&"\\Draft".to_owned())
    );

    store
        .queue_append(&a, drafts, &draft(2), &flags, now())
        .unwrap();
    store
        .enqueue(
            &a,
            &Action::RemoveDraft {
                folder: drafts.into(),
                message_id: "d1.1@example.org".into(),
            },
            now(),
        )
        .unwrap();
    // Schon weg: nichts zu tun, kein Fehler.
    store
        .enqueue(
            &a,
            &Action::RemoveDraft {
                folder: drafts.into(),
                message_id: "gibt-es-nicht@example.org".into(),
            },
            now(),
        )
        .unwrap();
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(5, || store.queued(&a).unwrap().is_empty()).await;
    assert_eq!(server.subjects(drafts), ["Entwurf 2"]);
    engine.stop().await;
}

/// Token-Quelle für die Tests: liefert `alt`, bis erneuert wird, dann `neu` – oder verlangt die
/// Anmeldung im Browser.
#[derive(Debug, Default)]
struct FakeTokens {
    calls: std::sync::Mutex<Vec<bool>>,
    revoked: std::sync::atomic::AtomicBool,
}

impl franko_core::credentials::TokenSource for FakeTokens {
    fn access_token(
        &self,
        force: bool,
    ) -> franko_core::credentials::BoxFuture<'_, Result<Secret, franko_core::credentials::TokenError>>
    {
        self.calls.lock().unwrap().push(force);
        let revoked = self.revoked.load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            match (force, revoked) {
                (_, true) => Err(franko_core::credentials::TokenError::Reauthorize(
                    "invalid_grant".into(),
                )),
                (false, false) => Ok(Secret::new("alt")),
                (true, false) => Ok(Secret::new("neu")),
            }
        })
    }
}

fn oauth_engine(server: &MockServer, store: &Arc<Store>, tokens: Arc<FakeTokens>) -> Engine {
    let mut imap = imap(server.port);
    imap.auth = AuthMethod::OAuth2;
    Engine::spawn_cfg(config(imap, "", store, scope(2, 3600)).with_tokens(tokens))
}

#[tokio::test]
async fn oauth2_token_is_renewed_once_when_rejected() {
    let server = MockServer::start(MockConfig {
        mechanisms: vec!["OAUTHBEARER", "XOAUTH2"],
        oauth_token: Some("neu".into()),
        ..MockConfig::default()
    })
    .await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let tokens = Arc::new(FakeTokens::default());
    let mut engine = oauth_engine(&server, &store, tokens.clone());
    engine.synced().await;
    assert_eq!(folder(&store, "INBOX").total, 3);
    // Erst das gespeicherte Token, nach der Ablehnung genau eine Erneuerung.
    assert_eq!(tokens.calls.lock().unwrap()[..2], [false, true]);
    let auths = || {
        server
            .commands()
            .into_iter()
            .filter(|c| c.starts_with("AUTHENTICATE"))
            .count()
    };
    // Arbeits- und IDLE-Verbindung melden sich mit dem neuen Token an, plus der eine Fehlversuch.
    // Die IDLE-Verbindung kommt nach dem ersten Abgleich; auf langsamen Runnern erst etwas später.
    eventually(10, || auths() >= 3).await;
    assert_eq!(auths(), 3);
    engine.stop().await;
}

#[tokio::test]
async fn revoked_oauth2_grant_asks_the_user() {
    let server = MockServer::start(MockConfig {
        mechanisms: vec!["OAUTHBEARER"],
        oauth_token: Some("neu".into()),
        ..MockConfig::default()
    })
    .await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let tokens = Arc::new(FakeTokens::default());
    tokens
        .revoked
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let mut engine = oauth_engine(&server, &store, tokens.clone());
    let e = engine
        .until(5, |e| matches!(e, Event::NeedsAttention(_)))
        .await;
    let Event::NeedsAttention(Attention::AuthRejected(text)) = e else {
        panic!("{e:?}");
    };
    assert!(text.contains("invalid_grant"), "{text}");
    // Kein Versuch am Server ohne Token, kein Dauerfeuer.
    assert_eq!(server.connections().total, 0);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(tokens.calls.lock().unwrap().len(), 1);
    // Nach der neuen Anmeldung im Browser: „Jetzt abgleichen“ genügt.
    tokens
        .revoked
        .store(false, std::sync::atomic::Ordering::SeqCst);
    engine.handle.send(EngineCommand::SyncNow);
    engine.synced().await;
    engine.stop().await;
}

/// Alles, was neuere Server zusätzlich können.
fn modern() -> MockConfig {
    MockConfig {
        list_status: true,
        compress: true,
        utf8: true,
        id: true,
        esearch: true,
        ..MockConfig::default()
    }
}

/// Mit `COMPRESS`, `UTF8=ACCEPT` und `ID` verhält sich der Abgleich wie ohne – auch in Ordnern
/// mit Umlauten, beim Verschieben, Anlegen und Suchen.
#[tokio::test]
async fn compressed_utf8_session_behaves_the_same() {
    let server = MockServer::start(modern()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(2, 3600));
    engine.synced().await;
    eventually(5, || server.commands().contains(&"IDLE".to_string())).await;
    let cmds = server.commands();
    let count = |what: &str| cmds.iter().filter(|c| *c == what).count();
    assert_eq!(count("COMPRESS"), 2, "beide Verbindungen");
    // Nur Name und Version, nichts über Nutzer oder Rechner.
    let ids: Vec<String> = cmds
        .iter()
        .filter(|c| c.starts_with("ID "))
        .map(|c| c.replace(['"', '(', ')'], "").trim().to_owned())
        .collect();
    let expected = format!("ID name Franko version {}", env!("CARGO_PKG_VERSION"));
    assert_eq!(ids, [expected.clone(), expected]);
    // Im Cache heißt der Ordner wie immer.
    assert_eq!(folder(&store, "Entw&APw-rfe").display_name(), "Entwürfe");
    assert_eq!(subjects(&store, "INBOX"), vec!["Alt", "Hallo", "Rechnung"]);

    // In den Ordner mit Umlaut verschieben und einen neuen anlegen.
    let inbox = folder(&store, "INBOX").id;
    let drafts = folder(&store, "Entw&APw-rfe").id;
    let mail = store
        .messages(inbox, 0, 10)
        .unwrap()
        .into_iter()
        .find(|m| m.subject.as_deref() == Some("Rechnung"))
        .unwrap();
    store
        .queue_move(&account(), mail.id, drafts, &[], &[], now())
        .unwrap();
    store
        .enqueue(
            &account(),
            &Action::CreateFolder {
                name: "B&APw-cher".into(),
            },
            now(),
        )
        .unwrap();
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(5, || {
        server.subjects("Entw&APw-rfe") == ["Rechnung"]
            && server.folder_state("B&APw-cher").is_some()
            && find_folder(&store, "B&APw-cher").is_some()
    })
    .await;

    // Suche mit Umlaut: in der UTF-8-Sitzung ohne CHARSET (der Mock lehnte es ab).
    server.append(
        "INBOX",
        &sample_mail("Maße", "m@example.org", "Größe 42"),
        &[],
        now(),
    );
    eventually(5, || subjects(&store, "INBOX").contains(&"Maße".into())).await;
    let (tx, rx) = tokio::sync::oneshot::channel();
    engine.handle.send(EngineCommand::Search {
        folder: "INBOX".into(),
        criteria: franko_store::search::Query::parse("größe").imap(),
        reply: tx,
    });
    assert_eq!(rx.await.unwrap().unwrap().len(), 1);
    engine.stop().await;
}

/// Mit LIST-STATUS öffnet der Abgleich nur Ordner, in denen sich etwas geändert hat – und
/// übersieht dabei weder neue Mails noch Flags noch Löschungen.
#[tokio::test]
async fn list_status_opens_only_changed_folders() {
    let server = MockServer::start(modern()).await;
    seed(&server);
    server.append(
        "Archiv/2025",
        &sample_mail("Bleibt", "a@example.org", "x"),
        &[],
        now(),
    );
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(1, 3600));
    engine.synced().await;
    let opened = || server.commands().iter().filter(|c| *c == "EXAMINE").count();
    let all = opened();
    assert!(all >= 6, "erster Abgleich öffnet alle Ordner: {all}");

    server.clear_commands();
    engine.handle.send(EngineCommand::SyncNow);
    engine.synced().await;
    assert!(
        opened() <= 1,
        "höchstens den zuletzt geöffneten: {}",
        opened()
    );

    let archive = folder(&store, "Archiv").id;
    let uid = server.uids("Archiv")[0];
    server.set_flags("Archiv", uid, &["\\Flagged"]);
    server.append(
        "INBOX",
        &sample_mail("Neu", "a@example.org", "x"),
        &[],
        now(),
    );
    server.expunge("Archiv/2025", server.uids("Archiv/2025")[0]);
    server.clear_commands();
    engine.handle.send(EngineCommand::SyncNow);
    engine.synced().await;
    assert_eq!(
        store.flags(archive, uid).unwrap().unwrap(),
        ["\\Flagged".to_owned()]
    );
    assert!(subjects(&store, "INBOX").contains(&"Neu".into()));
    assert!(subjects(&store, "Archiv/2025").is_empty());
    assert!(opened() < all, "{} von {all}", opened());
    engine.stop().await;
}

/// Gmail meldet nur `INBOX` und `[Gmail]` als abonniert: Franko zeigt trotzdem alle Labels und
/// gleicht sie samt Sonderordnern ab. Die Sammelansichten kommen erst auf Anforderung.
#[tokio::test]
async fn gmail_labels_are_synced_without_subscription() {
    let cfg = MockConfig {
        gmail: true,
        ..MockConfig::default()
    };
    let server = MockServer::start_with(cfg, Mailstore::gmail()).await;
    for name in [
        "Vereine/Chor",
        "[Gmail]/Gesendet",
        "[Gmail]/Alle Nachrichten",
        "[Gmail]/Wichtig",
    ] {
        server.append(
            name,
            &sample_mail("Probe", "a@example.org", "x"),
            &[],
            now(),
        );
    }
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(1, 3600));
    engine.synced().await;
    assert!(
        store
            .folders(&account())
            .unwrap()
            .iter()
            .all(|f| f.info.subscribed)
    );
    assert_eq!(subjects(&store, "Vereine/Chor"), ["Probe"]);
    assert_eq!(subjects(&store, "[Gmail]/Gesendet"), ["Probe"]);
    for view in ["[Gmail]/Alle Nachrichten", "[Gmail]/Wichtig"] {
        assert!(subjects(&store, view).is_empty(), "{view}");
        assert_eq!(folder(&store, view).synced_at, None, "{view}");
    }

    let all = folder(&store, "[Gmail]/Alle Nachrichten").id;
    engine.handle.send(EngineCommand::SyncFolder(all));
    engine
        .until(5, |e| matches!(e, Event::FolderSynced(f) if *f == all))
        .await;
    assert_eq!(subjects(&store, "[Gmail]/Alle Nachrichten"), ["Probe"]);
    engine.stop().await;
}

/// „Senden und empfangen“: gleicht genau diesen Ordner ab, auch einen nicht abonnierten, und
/// verbindet offline sofort neu.
#[tokio::test]
async fn one_folder_is_synced_on_request() {
    let server = MockServer::start(MockConfig::default()).await;
    seed(&server);
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::start(&server, &store, scope(1, 3600));
    engine.synced().await;
    let old = folder(&store, "Alt").id;
    assert!(subjects(&store, "Alt").is_empty(), "nicht abonniert");
    let mail = |s: &str| sample_mail(s, "a@example.org", "x");
    server.append("Archiv", &mail("Später"), &[], now());
    server.clear_commands();
    engine.handle.send(EngineCommand::SyncFolder(old));
    engine
        .until(5, |e| matches!(e, Event::FolderSynced(f) if *f == old))
        .await;
    assert_eq!(subjects(&store, "Alt"), ["Unabonniert"]);
    assert!(!subjects(&store, "Archiv").contains(&"Später".into()));
    assert_eq!(
        server.commands().iter().filter(|c| *c == "EXAMINE").count(),
        1
    );

    server.set_reachable(false);
    engine.handle.send(EngineCommand::SyncNow);
    engine
        .until(10, |e| matches!(e, Event::Offline { .. }))
        .await;
    server.append("Alt", &mail("Offline gekommen"), &[], now());
    server.set_reachable(true);
    engine.handle.send(EngineCommand::SyncFolder(old));
    engine
        .until(10, |e| matches!(e, Event::FolderSynced(f) if *f == old))
        .await;
    assert!(subjects(&store, "Alt").contains(&"Offline gekommen".into()));
    engine.stop().await;
}
