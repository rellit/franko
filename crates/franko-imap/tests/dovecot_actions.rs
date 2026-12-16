//! M08 gegen Dovecot: jede Aktion einzeln und als Mehrfachauswahl, mit MOVE („full“) und ohne
//! („basic“: COPY + `\Deleted` + `UID EXPUNGE`), Rückgängig, Spam im gemeinsamen Posteingang über
//! zwei Konten, Offline-Warteschlange genau einmal, Verschieben auf eine Rolle ins Standardziel.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-imap --features it --test dovecot_actions -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{Engine, PW, account, eventually, folder, now, scope};
use franko_core::account::{AuthMethod, Security};
use franko_core::action::Action;
use franko_core::roles::{FolderRef, FolderSettings, SpecialRole, resolve};
use franko_core::secret::Secret;
use franko_imap::sync::EngineCommand;
use franko_imap::testing::sample_mail;
use franko_imap::{Command, ImapConfig, Session};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_store::{ListQuery, Store};

fn user() -> String {
    use rand::RngCore as _;
    format!("it-act-{:08x}", rand::thread_rng().next_u32())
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

/// Betreffzeilen (sortiert) und Flags je Betreff, wie ein anderes Programm sie sieht.
async fn server_state(s: &mut Session, folder: &str) -> Vec<(String, String)> {
    s.run_ok(Command::new("EXAMINE").astring(folder))
        .await
        .unwrap();
    let done = s
        .run(Command::new("UID FETCH").raw("1:* (FLAGS BODY.PEEK[HEADER.FIELDS (SUBJECT)])"))
        .await
        .unwrap();
    let mut out: Vec<(String, String)> = done
        .untagged
        .iter()
        .filter_map(|r| {
            let text = String::from_utf8_lossy(r.bytes()).into_owned();
            let subject = text
                .split("Subject: ")
                .nth(1)?
                .lines()
                .next()?
                .trim()
                .to_owned();
            let flags = text.split("FLAGS (").nth(1)?.split(')').next()?.to_owned();
            Some((subject, flags))
        })
        .collect();
    out.sort();
    out
}

async fn server_subjects(s: &mut Session, folder: &str) -> Vec<String> {
    server_state(s, folder)
        .await
        .into_iter()
        .map(|(s, _)| s)
        .collect()
}

fn row(store: &Store, name: &str, subject: &str) -> i64 {
    let f = folder(store, name);
    let ids = store.message_ids(&[f.id], ListQuery::default()).unwrap();
    store
        .summaries(&ids)
        .unwrap()
        .into_iter()
        .find(|m| m.subject_text == subject)
        .unwrap_or_else(|| panic!("{subject} fehlt in {name}"))
        .id
}

/// Standardziel einer Rolle, wie die Oberfläche es auflöst.
fn role_target(store: &Store, role: SpecialRole, settings: &FolderSettings) -> String {
    let folders = store.folders(&account()).unwrap();
    let refs: Vec<FolderRef<'_>> = folders
        .iter()
        .map(|f| FolderRef {
            name: &f.info.name,
            delimiter: f.info.delimiter,
            special_use: f.info.special_use.as_deref(),
            selectable: f.info.selectable,
        })
        .collect();
    resolve(&refs, settings)
        .into_iter()
        .find(|r| r.role == role)
        .and_then(|r| r.target)
        .unwrap()
}

async fn replay(engine: &Engine, store: &Store) {
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(10, || store.queued(&account()).unwrap().is_empty()).await;
}

/// Kriterien 1 und 3: alle Aktionen einzeln und als Mehrfachauswahl, mit und ohne MOVE;
/// Rückgängig nach Verschieben, Löschen und Spam stellt den Zustand am Server wieder her.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_every_action_with_and_without_move() {
    for make in [full as fn(&str) -> ImapConfig, basic] {
        let user = user();
        let cfg = make(&user);
        let mut other = client(&cfg).await;
        for subject in ["Eins", "Zwei", "Drei", "Vier", "Fuenf"] {
            append(&mut other, "INBOX", subject, "").await;
        }
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 3600));
        engine.synced().await;
        let a = account();
        let id = |name: &str| folder(&store, name).id;
        let settings = FolderSettings::default();
        let archive = id(&role_target(&store, SpecialRole::Archive, &settings));
        let junk = id(&role_target(&store, SpecialRole::Junk, &settings));
        let trash = id(&role_target(&store, SpecialRole::Trash, &settings));
        let inbox = id("INBOX");
        let r = |subject: &str| row(&store, "INBOX", subject);

        // Archivieren: eine Mail, dann zwei auf einmal.
        let (eins, zwei, drei, vier, fuenf) =
            (r("Eins"), r("Zwei"), r("Drei"), r("Vier"), r("Fuenf"));
        store
            .queue_move(&a, eins, archive, &[], &[], now())
            .unwrap();
        replay(&engine, &store).await;
        for m in [zwei, drei] {
            store.queue_move(&a, m, archive, &[], &[], now()).unwrap();
        }
        replay(&engine, &store).await;
        assert_eq!(
            server_subjects(&mut other, "Archive").await,
            ["Drei", "Eins", "Zwei"]
        );
        assert_eq!(
            server_subjects(&mut other, "INBOX").await,
            ["Fuenf", "Vier"]
        );
        // Rückgängig (Verschieben, Mehrfachauswahl): zurück in den Posteingang.
        for m in [zwei, drei] {
            store.queue_move(&a, m, inbox, &[], &[], now()).unwrap();
        }
        replay(&engine, &store).await;
        assert_eq!(server_subjects(&mut other, "Archive").await, ["Eins"]);
        assert_eq!(
            server_subjects(&mut other, "INBOX").await,
            ["Drei", "Fuenf", "Vier", "Zwei"]
        );

        // Spam: verschiebt in den Spam und setzt `$Junk`; Rückgängig entfernt beides.
        for m in [vier, fuenf] {
            store
                .queue_move(&a, m, junk, &["$Junk".into()], &["$NotJunk".into()], now())
                .unwrap();
        }
        replay(&engine, &store).await;
        let spam = server_state(&mut other, "Junk").await;
        assert_eq!(spam.len(), 2);
        assert!(spam.iter().all(|(_, f)| f.contains("$Junk")), "{spam:?}");
        for m in [vier, fuenf] {
            store
                .queue_move(&a, m, inbox, &[], &["$Junk".into()], now())
                .unwrap();
        }
        replay(&engine, &store).await;
        assert!(server_subjects(&mut other, "Junk").await.is_empty());
        let inbox_state = server_state(&mut other, "INBOX").await;
        assert!(
            inbox_state.iter().all(|(_, f)| !f.contains("$Junk")),
            "{inbox_state:?}"
        );
        // Kein Spam: zurück mit `$NotJunk`.
        store
            .queue_move(&a, vier, junk, &["$Junk".into()], &[], now())
            .unwrap();
        replay(&engine, &store).await;
        store
            .queue_move(
                &a,
                vier,
                inbox,
                &["$NotJunk".into()],
                &["$Junk".into()],
                now(),
            )
            .unwrap();
        replay(&engine, &store).await;
        assert!(
            server_state(&mut other, "INBOX")
                .await
                .iter()
                .any(|(s, f)| s == "Vier" && f.contains("$NotJunk"))
        );

        // Löschen = in den Papierkorb; Rückgängig holt die Mail zurück.
        store.queue_move(&a, zwei, trash, &[], &[], now()).unwrap();
        replay(&engine, &store).await;
        assert_eq!(server_subjects(&mut other, "Trash").await, ["Zwei"]);
        store.queue_move(&a, zwei, inbox, &[], &[], now()).unwrap();
        replay(&engine, &store).await;
        assert!(server_subjects(&mut other, "Trash").await.is_empty());

        // Gelesen und Markieren (einzeln und mehrere).
        for (m, add) in [(drei, "\\Seen"), (vier, "\\Flagged"), (fuenf, "\\Flagged")] {
            let s = store.summary(m).unwrap().unwrap();
            let (name, validity) = {
                let f = store
                    .folders(&a)
                    .unwrap()
                    .into_iter()
                    .find(|f| f.id == s.folder)
                    .unwrap();
                (f.info.name, f.state.uidvalidity.unwrap())
            };
            store
                .set_flags_local(s.folder, s.uid, &[add.to_owned()], &[])
                .unwrap();
            store
                .enqueue(
                    &a,
                    &Action::SetFlags {
                        folder: name,
                        uidvalidity: validity,
                        uid: s.uid,
                        add: vec![add.to_owned()],
                        remove: vec![],
                    },
                    now(),
                )
                .unwrap();
        }
        replay(&engine, &store).await;
        let state = server_state(&mut other, "INBOX").await;
        assert!(
            state
                .iter()
                .any(|(s, f)| s == "Drei" && f.contains("\\Seen"))
        );
        assert_eq!(
            state
                .iter()
                .filter(|(_, f)| f.contains("\\Flagged"))
                .count(),
            2,
            "{state:?}"
        );

        // Kopieren (zwei auf einmal) und endgültig löschen.
        for m in [drei, vier] {
            store.queue_copy(&a, m, archive, now()).unwrap();
        }
        replay(&engine, &store).await;
        assert_eq!(
            server_subjects(&mut other, "Archive").await,
            ["Drei", "Eins", "Vier"]
        );
        for m in [drei, vier] {
            store.queue_expunge(&a, m, now()).unwrap();
        }
        replay(&engine, &store).await;
        assert_eq!(
            server_subjects(&mut other, "INBOX").await,
            ["Fuenf", "Zwei"]
        );
        assert_eq!(
            server_subjects(&mut other, "Archive").await,
            ["Drei", "Eins", "Vier"]
        );

        other.logout().await;
        engine.stop().await;
    }
}

/// Kriterium 2: Spam im gemeinsamen Posteingang verschiebt jede Mail in den Spam ihres Kontos
/// und setzt `$Junk`.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_spam_in_shared_inbox_goes_to_each_accounts_junk() {
    let (u1, u2) = (user(), user());
    let (c1, c2) = (full(&u1), basic(&u2));
    let mut s1 = client(&c1).await;
    let mut s2 = client(&c2).await;
    append(&mut s1, "INBOX", "Werbung A", "").await;
    append(&mut s2, "INBOX", "Werbung B", "").await;
    // Konto 2 hat einen zweiten, nur per Name erkannten Spam-Ordner: das Standardziel bleibt Junk.
    s2.run_ok(Command::new("CREATE").astring("Spam"))
        .await
        .unwrap();
    let st1 = Arc::new(Store::open_in_memory().unwrap());
    let st2 = Arc::new(Store::open_in_memory().unwrap());
    let mut e1 = Engine::spawn(c1, PW, &st1, scope(2, 3600));
    let mut e2 = Engine::spawn(c2, PW, &st2, scope(2, 3600));
    e1.synced().await;
    e2.synced().await;

    // Die gemeinsame Ansicht: beide Posteingänge; jede Mail ins Spam-Ziel ihres Kontos.
    for (store, subject) in [(&st1, "Werbung A"), (&st2, "Werbung B")] {
        let target = role_target(store, SpecialRole::Junk, &FolderSettings::default());
        assert_eq!(target, "Junk");
        let target = folder(store, &target).id;
        store
            .queue_move(
                &account(),
                row(store, "INBOX", subject),
                target,
                &["$Junk".into()],
                &["$NotJunk".into()],
                now(),
            )
            .unwrap();
    }
    replay(&e1, &st1).await;
    replay(&e2, &st2).await;
    for (s, subject) in [(&mut s1, "Werbung A"), (&mut s2, "Werbung B")] {
        let junk = server_state(s, "Junk").await;
        assert_eq!(junk.len(), 1);
        assert_eq!(junk[0].0, subject);
        assert!(junk[0].1.contains("$Junk"));
        assert!(server_subjects(s, "INBOX").await.is_empty());
    }
    assert!(server_subjects(&mut s2, "Spam").await.is_empty());
    e1.stop().await;
    e2.stop().await;
}

/// Kriterium 5: offline ausgeführte Aktionen laufen nach dem Verbinden genau einmal.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_offline_actions_run_exactly_once() {
    let user = user();
    let cfg = full(&user);
    let mut other = client(&cfg).await;
    for subject in ["Eins", "Zwei"] {
        append(&mut other, "INBOX", subject, "").await;
    }
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 3600));
    engine.synced().await;
    engine.stop().await;

    let a = account();
    let archive = folder(&store, "Archive").id;
    store
        .queue_copy(&a, row(&store, "INBOX", "Eins"), archive, now())
        .unwrap();
    store
        .queue_move(
            &a,
            row(&store, "INBOX", "Zwei"),
            archive,
            &["\\Seen".into()],
            &[],
            now(),
        )
        .unwrap();

    for _ in 0..2 {
        let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 3600));
        engine.synced().await;
        assert!(store.queued(&a).unwrap().is_empty());
        engine.stop().await;
    }
    assert_eq!(
        server_subjects(&mut other, "Archive").await,
        ["Eins", "Zwei"]
    );
    assert_eq!(server_subjects(&mut other, "INBOX").await, ["Eins"]);
    assert!(
        server_state(&mut other, "Archive")
            .await
            .iter()
            .any(|(s, f)| s == "Zwei" && f.contains("\\Seen"))
    );
}

/// Kriterium 7 (Integration): Ablegen auf eine Rolle mit zwei Quellordnern schreibt ins
/// Standardziel.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_drop_on_role_writes_to_default_target() {
    let user = user();
    let cfg = full(&user);
    let mut other = client(&cfg).await;
    other
        .run_ok(Command::new("CREATE").astring("Archiv"))
        .await
        .unwrap();
    append(&mut other, "INBOX", "Ablegen", "").await;
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::spawn(cfg, PW, &store, scope(2, 3600));
    engine.synced().await;

    // „Archiv“ ist angehakt (zweite Quelle), Standardziel bleibt „Archive“ vom Server.
    let mut settings = FolderSettings::default();
    settings.archive.added.push("Archiv".into());
    let target = role_target(&store, SpecialRole::Archive, &settings);
    assert_eq!(target, "Archive");
    store
        .queue_move(
            &account(),
            row(&store, "INBOX", "Ablegen"),
            folder(&store, &target).id,
            &[],
            &[],
            now(),
        )
        .unwrap();
    replay(&engine, &store).await;
    assert_eq!(server_subjects(&mut other, "Archive").await, ["Ablegen"]);
    assert!(server_subjects(&mut other, "Archiv").await.is_empty());
    engine.stop().await;
}
