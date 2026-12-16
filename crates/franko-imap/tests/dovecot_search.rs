//! M09 gegen Dovecot: Die Server-Suche findet eine Mail, deren Text nicht im Cache liegt – mit
//! ESEARCH („full“) und auf dem schlichten Server („basic“), auch mit Umlauten.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-imap --features it --test dovecot_search -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{Engine, PW, folder, scope};
use franko_core::account::{AuthMethod, Security};
use franko_core::secret::Secret;
use franko_imap::sync::EngineCommand;
use franko_imap::testing::sample_mail;
use franko_imap::{Command, ImapConfig, Session};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_store::search::Query;
use franko_store::{ListQuery, Store};

fn user() -> String {
    use rand::RngCore as _;
    format!("it-search-{:08x}", rand::thread_rng().next_u32())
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

/// Legt eine Mail mit altem Eingangsdatum an: Sie liegt außerhalb des Vorabladens.
async fn append_old(cfg: &ImapConfig, subject: &str, from: &str, body: &str) {
    let mut s = Session::connect(cfg).await.unwrap();
    s.login(
        &cfg.username,
        &Secret::new(PW),
        cfg.auth,
        cfg.plaintext_confirmed,
    )
    .await
    .unwrap();
    s.run_ok(
        Command::new("APPEND")
            .astring("INBOX")
            .raw("() \"01-Jan-2020 10:00:00 +0000\"")
            .string(&sample_mail(subject, from, body)),
    )
    .await
    .unwrap();
    s.logout().await;
}

async fn server_search(engine: &Engine, text: &str) -> Vec<u32> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    engine.handle.send(EngineCommand::Search {
        folder: "INBOX".into(),
        criteria: Query::parse(text).imap(),
        reply: tx,
    });
    rx.await.unwrap().unwrap()
}

#[tokio::test]
#[ignore = "braucht den Dovecot-Testserver"]
async fn dovecot_server_search_finds_text_that_is_not_cached() {
    for make in [full, basic] {
        let user = user();
        let cfg = make(&user);
        append_old(
            &cfg,
            "Angebot",
            "Anna <anna@example.org>",
            "Die Größe der Lieferung passt.",
        )
        .await;
        append_old(&cfg, "Andere", "Bernd <bernd@example.org>", "Nichts davon").await;
        let store = Arc::new(Store::open_in_memory().unwrap());
        let mut engine = Engine::spawn(cfg, PW, &store, scope(2, 3600));
        engine.synced().await;
        let inbox = folder(&store, "INBOX").id;
        while store.index_pending(100).unwrap() > 0 {}
        assert!(
            store
                .search(&[inbox], &Query::parse("lieferung"), ListQuery::default())
                .unwrap()
                .is_empty(),
            "Text liegt nicht im Cache"
        );
        assert_eq!(store.folders_missing_bodies(&[inbox]).unwrap(), [inbox]);

        let angebot = store
            .search(
                &[inbox],
                &Query::parse("subject:angebot"),
                ListQuery::default(),
            )
            .unwrap();
        assert_eq!(angebot.len(), 1, "Kopf ist lokal");
        // Wie der Server Groß/klein und „ß“/„ss“ vergleicht, ist seine Sache; Umlaute gehen als
        // UTF-8 hinaus.
        for text in [
            "lieferung",
            "größe from:anna",
            "LIEFERUNG",
            "to:tim@example.org lieferung",
        ] {
            let uids = server_search(&engine, text).await;
            assert_eq!(store.ids_for_uids(inbox, &uids).unwrap(), angebot, "{text}");
        }
        assert!(server_search(&engine, "nirgendwo").await.is_empty());
        engine.handle.send(EngineCommand::Shutdown);
    }
}
