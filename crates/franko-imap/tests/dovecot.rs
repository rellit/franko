//! Integrationstests gegen Dovecot aus `tests/docker-compose.yml`.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-imap --features it -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use franko_core::account::{AuthMethod, Security};
use franko_core::sasl::Mechanism;
use franko_core::secret::Secret;
use franko_imap::{ImapConfig, ImapError, test_connection};
use franko_net::testing::{cert, trust_test_ca};
use franko_net::{NetError, Timeouts, Trust, fingerprint};

const PW: &str = "franko-test";

fn user() -> String {
    use rand::RngCore as _;
    format!("it-{:08x}", rand::thread_rng().next_u32())
}

fn cfg(port: u16, security: Security) -> ImapConfig {
    ImapConfig {
        host: "localhost".into(),
        port,
        security,
        auth: AuthMethod::Automatic,
        username: user(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

fn is_scram(m: Option<Mechanism>) -> bool {
    matches!(m, Some(Mechanism::ScramSha256 | Mechanism::ScramSha256Plus))
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn implicit_tls_chooses_scram() {
    let report = test_connection(&cfg(10993, Security::Tls), &Secret::new(PW))
        .await
        .unwrap();
    assert!(is_scram(report.mechanism), "{report:?}");
    assert!(report.features.contains(&"QRESYNC"), "{report:?}");
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn starttls_chooses_scram() {
    let report = test_connection(&cfg(10143, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap();
    assert!(report.tls_version.is_some());
    assert!(is_scram(report.mechanism), "{report:?}");
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn basic_server_plain_and_missing_starttls() {
    let err = test_connection(&cfg(11143, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap_err();
    assert!(matches!(err, ImapError::StartTlsUnavailable), "{err}");
    let mut c = cfg(11143, Security::None);
    c.plaintext_confirmed = true;
    let report = test_connection(&c, &Secret::new(PW)).await.unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::Plain));
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn wrong_password_is_rejected() {
    let err = test_connection(&cfg(10993, Security::Tls), &Secret::new("falsch"))
        .await
        .unwrap_err();
    assert!(matches!(err, ImapError::AuthRejected(_)), "{err}");
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn certificate_dialog_pinning_and_other_certificate() {
    let mut c = cfg(10993, Security::Tls);
    c.trust = Trust::default();
    let info = match test_connection(&c, &Secret::new(PW)).await {
        Err(ImapError::Net(NetError::Untrusted(info))) => info,
        other => panic!("{other:?}"),
    };
    assert_eq!(info.fingerprint, fingerprint(&cert("server-a")));
    c.trust.pinned.push(info.fingerprint);
    test_connection(&c, &Secret::new(PW)).await.unwrap();
    c.port = 12993;
    match test_connection(&c, &Secret::new(PW)).await {
        Err(ImapError::Net(NetError::Untrusted(info))) => {
            assert_eq!(info.fingerprint, fingerprint(&cert("server-b")));
        }
        other => panic!("{other:?}"),
    }
}

/// M13: Client-Zertifikat der Test-CA, Anmeldung mit SASL EXTERNAL (Dovecot „cert“, 13993).
#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn client_certificate_with_external() {
    let mut c = cfg(13993, Security::Tls);
    c.auth = AuthMethod::External;
    c.username = "franko-client".into();
    c.trust.client = Some(franko_net::testing::client_identity());
    let report = test_connection(&c, &Secret::default()).await.unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::External));

    // Ohne Zertifikat kommt keine Anmeldung zustande.
    let mut c = cfg(13993, Security::Tls);
    c.auth = AuthMethod::External;
    assert!(test_connection(&c, &Secret::default()).await.is_err());

    // Ein Zertifikat ohne Test-CA lehnt der Server ab.
    let dir = franko_net::testing::fixtures_dir();
    let foreign = franko_net::ClientIdentity::from_pem(
        &std::fs::read(dir.join("client-foreign.crt")).unwrap(),
        Some(&std::fs::read(dir.join("client-foreign.key")).unwrap()),
        None,
    )
    .unwrap();
    let mut c = cfg(13993, Security::Tls);
    c.auth = AuthMethod::External;
    c.username = "franko-client".into();
    c.trust.client = Some(foreign);
    assert!(test_connection(&c, &Secret::default()).await.is_err());
}
