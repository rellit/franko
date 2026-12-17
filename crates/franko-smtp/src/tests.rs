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

// ------------------------------------------------------------------------------------------------
// Versand (M10)

const MAIL: &[u8] = b"From: tim@example.org\r\nTo: anna@example.org\r\nSubject: Test\r\n\r\n\
Hallo\r\n.\r\n..zwei Punkte\r\nEnde\r\n";

fn rcpts(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn dot_stuffing_and_line_endings() {
    assert_eq!(
        crate::dot_stuffed(b"a\r\n.b\r\n..\r\nc"),
        b"a\r\n..b\r\n...\r\nc\r\n.\r\n"
    );
    assert_eq!(crate::dot_stuffed(b"a\nb\n"), b"a\r\nb\r\n.\r\n");
    assert_eq!(crate::dot_stuffed(b""), b".\r\n");
}

#[tokio::test]
async fn submit_delivers_with_size_and_dot_stuffing() {
    let server = MockServer::start(MockConfig::default()).await;
    crate::submit(
        &cfg(server.port, Security::Tls),
        &Secret::new(PW),
        "tim@example.org",
        &rcpts(&["anna@example.org", "bernd@example.org"]),
        MAIL,
    )
    .await
    .unwrap();
    let got = server.messages();
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].from,
        format!("<tim@example.org> SIZE={}", MAIL.len())
    );
    assert_eq!(got[0].rcpts, ["anna@example.org", "bernd@example.org"]);
    assert_eq!(got[0].data, MAIL, "Punkte kommen unverändert an");
    assert_eq!(
        server.commands(),
        [
            "EHLO",
            "AUTH SCRAM-SHA-256",
            "MAIL",
            "RCPT",
            "RCPT",
            "DATA",
            "QUIT"
        ]
    );
}

#[tokio::test]
async fn rejected_recipient_sends_nothing() {
    let server = MockServer::start(MockConfig {
        reject: vec!["weg@example.org".into()],
        ..MockConfig::default()
    })
    .await;
    let err = crate::submit(
        &cfg(server.port, Security::Tls),
        &Secret::new(PW),
        "tim@example.org",
        &rcpts(&["anna@example.org", "weg@example.org"]),
        MAIL,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            &err,
            SmtpError::Rejected {
                stage: "RCPT TO",
                code: 550,
                ..
            }
        ),
        "{err:?}"
    );
    assert!(err.is_permanent());
    assert!(err.to_string().contains("Unbekannter Empfänger"), "{err}");
    assert!(server.messages().is_empty());
    assert!(server.commands().contains(&"RSET".to_owned()));
}

#[tokio::test]
async fn too_large_and_utf8_are_refused_before_sending() {
    let server = MockServer::start(MockConfig {
        size: 100,
        ..MockConfig::default()
    })
    .await;
    let big = vec![b'x'; 200];
    let err = crate::submit(
        &cfg(server.port, Security::Tls),
        &Secret::new(PW),
        "tim@example.org",
        &rcpts(&["anna@example.org"]),
        &big,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(
            err,
            SmtpError::TooLarge {
                size: 200,
                limit: 100
            }
        ),
        "{err:?}"
    );
    assert!(err.is_permanent());
    assert_eq!(
        crate::probe_size(&cfg(server.port, Security::Tls))
            .await
            .unwrap(),
        Some(100)
    );

    let err = crate::submit(
        &cfg(server.port, Security::Tls),
        &Secret::new(PW),
        "tim@example.org",
        &rcpts(&["jürgen@example.org"]),
        b"x\r\n",
    )
    .await
    .unwrap_err();
    assert!(matches!(err, SmtpError::Utf8Unsupported), "{err:?}");
    assert!(server.messages().is_empty());
}

#[tokio::test]
async fn offline_is_transient_missing_confirmation_is_not() {
    let server = MockServer::start(MockConfig::default()).await;
    server.set_offline(true);
    let err = crate::submit(
        &cfg(server.port, Security::Tls),
        &Secret::new(PW),
        "tim@example.org",
        &rcpts(&["anna@example.org"]),
        MAIL,
    )
    .await
    .unwrap_err();
    assert!(!err.is_permanent(), "{err:?}");
    assert!(server.messages().is_empty());

    let dropping = MockServer::start(MockConfig {
        drop_after_data: true,
        ..MockConfig::default()
    })
    .await;
    let err = crate::submit(
        &cfg(dropping.port, Security::Tls),
        &Secret::new(PW),
        "tim@example.org",
        &rcpts(&["anna@example.org"]),
        MAIL,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, SmtpError::Unconfirmed), "{err:?}");
    assert!(err.is_permanent(), "nicht von selbst erneut senden");
    assert_eq!(dropping.messages().len(), 1);
}

#[test]
fn megabytes_with_the_decimal_mark_of_the_language() {
    use franko_core::i18n::Lang;
    assert_eq!(crate::megabytes_in(Lang::De, 2_500_000), "2,5");
    assert_eq!(crate::megabytes_in(Lang::En, 2_500_000), "2.5");
    assert_eq!(crate::megabytes_in(Lang::En, 25_000_000), "25");
}

// ------------------------------------------------------------------------------------------------
// M13: OAuth2 und Client-Zertifikate

#[tokio::test]
async fn oauth2_with_oauthbearer_or_xoauth2() {
    for (mechanisms, expected) in [
        (
            vec!["XOAUTH2", "OAUTHBEARER", "PLAIN"],
            Mechanism::OAuthBearer,
        ),
        (vec!["XOAUTH2", "PLAIN"], Mechanism::XOAuth2),
    ] {
        let server = MockServer::start(MockConfig {
            mechanisms,
            oauth_token: Some("token-1".into()),
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::Tls);
        c.auth = AuthMethod::OAuth2;
        let report = test_connection(&c, &Secret::new("token-1")).await.unwrap();
        assert_eq!(report.mechanism, Some(expected));
        assert!(
            server
                .commands()
                .contains(&format!("AUTH {}", expected.sasl_name()))
        );
    }
}

#[tokio::test]
async fn rejected_oauth2_token_is_acknowledged_and_reported() {
    for (mech, status) in [("OAUTHBEARER", "invalid_token"), ("XOAUTH2", "401")] {
        let server = MockServer::start(MockConfig {
            mechanisms: vec![mech],
            oauth_token: Some("neu".into()),
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::Tls);
        c.auth = AuthMethod::OAuth2;
        match test_connection(&c, &Secret::new("alt")).await {
            Err(SmtpError::AuthRejected(text)) => {
                assert!(
                    text.contains(&format!("OAuth2: {status}")),
                    "{mech}: {text}"
                );
            }
            other => panic!("{mech}: {other:?}"),
        }
    }
}

#[tokio::test]
async fn external_with_client_certificate() {
    use crate::testing::ClientAuth;
    let server = MockServer::start(MockConfig {
        mechanisms: vec!["EXTERNAL", "PLAIN"],
        client_auth: ClientAuth::Required,
        username: "franko-client".into(),
        ..MockConfig::default()
    })
    .await;
    let mut c = cfg(server.port, Security::Tls);
    c.auth = AuthMethod::External;
    c.trust.client = Some(franko_net::testing::client_identity());
    let report = test_connection(&c, &Secret::default()).await.unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::External));
    // Ohne Zertifikat lehnt der Server schon die TLS-Verbindung ab.
    c.trust.client = None;
    assert!(matches!(
        test_connection(&c, &Secret::default()).await,
        Err(SmtpError::Net(
            NetError::ClientCertRequired | NetError::ClientCertRejected(_)
        ))
    ));
}
