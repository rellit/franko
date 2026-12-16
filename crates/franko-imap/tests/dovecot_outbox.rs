//! M10 gegen Dovecot: was nach dem Versand am Server passiert – Kopie in Gesendet (`\Seen`),
//! `\Answered` am Original, die Fassung in Entwürfe wird ersetzt und nach dem Senden entfernt.
//! Der SMTP-Teil steht in `franko-smtp/tests/mailpit_send.rs`.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-imap --features it --test dovecot_outbox -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::sync::Arc;

use common::{Engine, PW, account, eventually, now, scope};
use franko_core::account::{AuthMethod, Security};
use franko_core::action::Action;
use franko_core::secret::Secret;
use franko_imap::sync::EngineCommand;
use franko_imap::{Command, ImapConfig, Session};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_store::{NewOutgoing, Store};

fn user() -> String {
    use rand::RngCore as _;
    format!("it-out-{:08x}", rand::thread_rng().next_u32())
}

fn cfg(user: &str) -> ImapConfig {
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

fn mail(subject: &str, message_id: &str) -> Vec<u8> {
    format!(
        "From: Tim <tim@example.org>\r\nTo: Anna <anna@example.org>\r\nSubject: {subject}\r\n\
         Date: Wed, 16 Dec 2026 10:00:00 +0100\r\nMessage-ID: <{message_id}>\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nText\r\n"
    )
    .into_bytes()
}

/// Betreff und Flags je Mail eines Ordners, wie ein anderes Programm sie sieht.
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

async fn replay(engine: &Engine, store: &Store) {
    engine.handle.send(EngineCommand::QueueChanged);
    eventually(10, || store.queued(&account()).unwrap().is_empty()).await;
}

/// Ordnername nach `SPECIAL-USE`.
fn special(store: &Store, attribute: &str) -> String {
    store
        .folders(&account())
        .unwrap()
        .into_iter()
        .find(|f| f.info.special_use.as_deref() == Some(attribute))
        .unwrap_or_else(|| panic!("kein Ordner {attribute}"))
        .info
        .name
}

/// Kriterien „Antwort setzt `\Answered` am Original“ und „Kopie liegt im Gesendet-Default-Ordner“
/// sowie Entwürfe auf dem Server.
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn dovecot_after_sending_copy_answered_and_draft_removed() {
    let user = user();
    let cfg = cfg(&user);
    let mut other = client(&cfg).await;
    other
        .run_ok(
            Command::new("APPEND")
                .astring("INBOX")
                .raw("()")
                .string(&mail("Angebot", "angebot@example.org")),
        )
        .await
        .unwrap();
    let store = Arc::new(Store::open_in_memory().unwrap());
    let mut engine = Engine::spawn(cfg.clone(), PW, &store, scope(2, 3600));
    engine.synced().await;
    let a = account();
    let sent = special(&store, "\\Sent");
    let drafts = special(&store, "\\Drafts");
    let inbox = store
        .folders(&a)
        .unwrap()
        .into_iter()
        .find(|f| f.info.name == "INBOX")
        .unwrap();

    // Entwurf zweimal gesichert: die zweite Fassung ersetzt die erste.
    for (n, text) in [(1, "Re: Angebot (1)"), (2, "Re: Angebot (2)")] {
        store
            .queue_append(
                &a,
                &drafts,
                &mail(text, &format!("d.{n}@example.org")),
                &["\\Draft".to_owned(), "\\Seen".to_owned()],
                now(),
            )
            .unwrap();
        if n == 2 {
            store
                .enqueue(
                    &a,
                    &Action::RemoveDraft {
                        folder: drafts.clone(),
                        message_id: "d.1@example.org".into(),
                    },
                    now(),
                )
                .unwrap();
        }
        replay(&engine, &store).await;
    }
    let state = server_state(&mut other, &drafts).await;
    assert_eq!(state.len(), 1, "{state:?}");
    assert_eq!(state[0].0, "Re: Angebot (2)");
    assert!(state[0].1.contains("\\Draft"), "{state:?}");

    // Versand (wie der Postausgang nach dem `250` des SMTP-Servers).
    let uid = store
        .summaries(
            &store
                .message_ids(&[inbox.id], franko_store::ListQuery::default())
                .unwrap(),
        )
        .unwrap()[0]
        .uid;
    let raw = mail("Re: Angebot", "antwort@example.org");
    let after = [
        Action::SetFlags {
            folder: "INBOX".into(),
            uidvalidity: inbox.state.uidvalidity.unwrap(),
            uid,
            add: vec!["\\Answered".into()],
            remove: Vec::new(),
        },
        Action::RemoveDraft {
            folder: drafts.clone(),
            message_id: "d.2@example.org".into(),
        },
    ];
    let id = store
        .outbox_add(&NewOutgoing {
            account: Some(&a),
            sender: "tim@example.org",
            recipients: &["anna@example.org".to_owned()],
            raw: &raw,
            copy: Some((&raw, &sent)),
            after: &after,
            subject: "Re: Angebot",
            recipients_text: "Anna",
            now: now(),
            not_before: now(),
            ..NewOutgoing::default()
        })
        .unwrap();
    assert_eq!(store.outbox_claim(&a, now()).unwrap().len(), 1);
    store.outbox_sent(id, now()).unwrap();
    replay(&engine, &store).await;

    let copy = server_state(&mut other, &sent).await;
    assert_eq!(copy.len(), 1, "{copy:?}");
    assert_eq!(copy[0].0, "Re: Angebot");
    assert!(copy[0].1.contains("\\Seen"), "{copy:?}");
    let original = server_state(&mut other, "INBOX").await;
    assert!(original[0].1.contains("\\Answered"), "{original:?}");
    assert!(server_state(&mut other, &drafts).await.is_empty());

    other.logout().await;
    engine.stop().await;
}
