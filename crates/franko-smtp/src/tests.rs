#![allow(clippy::unwrap_used, clippy::expect_used)]

use franko_core::account::{AuthMethod, Security};
use franko_core::sasl::Mechanism;
use franko_core::secret::Secret;
use franko_net::testing::{cert, trust_test_ca};
use franko_net::{NetError, Timeouts, Trust, fingerprint};

use crate::testing::{MockConfig, MockServer, MockTls};
use crate::{SmtpConfig, SmtpError, test_connection};

const PW: &str = "franko-test";

fn cfg(port: u16, security: Security) -> SmtpConfig {
    SmtpConfig {
        host: "localhost".into(),
        port,
        security,
        auth: AuthMethod::Automatic,
        username: "tim@example.org".into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

#[tokio::test]
async fn implicit_tls_with_scram() {
    let server = MockServer::start(MockConfig::default()).await;
    let report = test_connection(&cfg(server.port, Security::Tls), &Secret::new(PW))
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::ScramSha256));
    assert_eq!(report.tls_version, Some("TLS 1.3"));
    assert!(report.features.contains(&"8BITMIME"));
    assert_eq!(
        server.commands(),
        vec!["EHLO", "AUTH SCRAM-SHA-256", "QUIT"]
    );
}

#[tokio::test]
async fn starttls_then_plain_login_and_cram() {
    for (mechs, choice, expected) in [
        (
            vec!["PLAIN", "LOGIN"],
            AuthMethod::Automatic,
            Mechanism::Plain,
        ),
        (vec!["LOGIN"], AuthMethod::Automatic, Mechanism::Login),
        (
            vec!["CRAM-MD5", "PLAIN"],
            AuthMethod::CramMd5,
            Mechanism::CramMd5,
        ),
        (
            vec!["SCRAM-SHA-256", "SCRAM-SHA-256-PLUS"],
            AuthMethod::Automatic,
            Mechanism::ScramSha256Plus,
        ),
    ] {
        let server = MockServer::start(MockConfig {
            tls: MockTls::StartTls,
            mechanisms: mechs,
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::StartTls);
        c.auth = choice;
        let report = test_connection(&c, &Secret::new(PW)).await.unwrap();
        assert_eq!(report.mechanism, Some(expected));
        assert_eq!(&server.commands()[..3], ["EHLO", "STARTTLS", "EHLO"]);
    }
}

#[tokio::test]
async fn missing_starttls_aborts_without_auth() {
    let server = MockServer::start(MockConfig {
        tls: MockTls::Plain,
        auth_without_tls: true,
        ..MockConfig::default()
    })
    .await;
    let err = test_connection(&cfg(server.port, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap_err();
    assert!(matches!(err, SmtpError::StartTlsUnavailable), "{err}");
    assert!(!server.commands().iter().any(|c| c.starts_with("AUTH")));
}

#[tokio::test]
async fn injected_data_after_starttls_is_refused() {
    let server = MockServer::start(MockConfig {
        tls: MockTls::StartTls,
        inject_after_starttls: true,
        ..MockConfig::default()
    })
    .await;
    let err = test_connection(&cfg(server.port, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap_err();
    assert!(matches!(err, SmtpError::Protocol(_)), "{err}");
}

#[tokio::test]
async fn wrong_password_is_rejected() {
    let server = MockServer::start(MockConfig::default()).await;
    let err = test_connection(&cfg(server.port, Security::Tls), &Secret::new("falsch"))
        .await
        .unwrap_err();
    assert!(matches!(err, SmtpError::AuthRejected(_)), "{err}");
    assert!(err.to_string().starts_with("Anmeldung abgelehnt"));
}

#[tokio::test]
async fn untrusted_certificate_and_pinning() {
    let server = MockServer::start(MockConfig::default()).await;
    let mut c = cfg(server.port, Security::Tls);
    c.trust = Trust::default();
    let info = match test_connection(&c, &Secret::new(PW)).await {
        Err(SmtpError::Net(NetError::Untrusted(info))) => info,
        other => panic!("{other:?}"),
    };
    assert_eq!(info.fingerprint, fingerprint(&cert("server-a")));
    c.trust.pinned.push(info.fingerprint);
    test_connection(&c, &Secret::new(PW)).await.unwrap();
}

#[tokio::test]
async fn plaintext_only_when_confirmed() {
    let server = MockServer::start(MockConfig {
        tls: MockTls::Plain,
        auth_without_tls: true,
        mechanisms: vec!["PLAIN"],
        ..MockConfig::default()
    })
    .await;
    let mut c = cfg(server.port, Security::None);
    assert!(matches!(
        test_connection(&c, &Secret::new(PW)).await,
        Err(SmtpError::NoMechanism(_))
    ));
    c.plaintext_confirmed = true;
    let report = test_connection(&c, &Secret::new(PW)).await.unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::Plain));
}
