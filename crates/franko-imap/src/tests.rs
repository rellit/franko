//! Sitzungstests gegen den Mock-Server (Feature `testing`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use franko_core::account::{AuthMethod, Security};
use franko_core::sasl::{Mechanism, SelectError};
use franko_core::secret::Secret;
use franko_net::testing::{cert, trust_test_ca};
use franko_net::{NetError, Stage, Timeouts, Trust, fingerprint};

use crate::testing::{MockConfig, MockServer, MockTls};
use crate::{ImapConfig, ImapError, Session, test_connection};

const PW: &str = "franko-test";

fn cfg(port: u16, security: Security) -> ImapConfig {
    ImapConfig {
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

async fn mock(config: MockConfig) -> MockServer {
    MockServer::start(config).await
}

fn auth_commands(server: &MockServer) -> Vec<String> {
    server
        .commands()
        .into_iter()
        .filter(|c| c.starts_with("AUTHENTICATE") || c == "LOGIN")
        .collect()
}

#[tokio::test]
async fn implicit_tls_prefers_scram_sha256() {
    let server = mock(MockConfig::default()).await;
    let report = test_connection(&cfg(server.port, Security::Tls), &Secret::new(PW))
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::ScramSha256));
    assert_eq!(report.tls_version, Some("TLS 1.3"));
    assert!(report.features.contains(&"IDLE"));
    assert_eq!(auth_commands(&server), vec!["AUTHENTICATE SCRAM-SHA-256"]);
    assert_eq!(server.commands().last().unwrap(), "LOGOUT");
}

#[tokio::test]
async fn scram_plus_is_used_with_tls13_channel_binding() {
    let server = mock(MockConfig {
        mechanisms: vec!["SCRAM-SHA-256", "SCRAM-SHA-256-PLUS", "PLAIN"],
        ..MockConfig::default()
    })
    .await;
    let report = test_connection(&cfg(server.port, Security::Tls), &Secret::new(PW))
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::ScramSha256Plus));
}

#[tokio::test]
async fn rejected_channel_binding_falls_back_to_scram_without_plus() {
    let server = mock(MockConfig {
        mechanisms: vec!["SCRAM-SHA-256", "SCRAM-SHA-256-PLUS"],
        reject_channel_binding: true,
        ..MockConfig::default()
    })
    .await;
    let report = test_connection(&cfg(server.port, Security::Tls), &Secret::new(PW))
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::ScramSha256));
    assert_eq!(
        auth_commands(&server),
        vec![
            "AUTHENTICATE SCRAM-SHA-256-PLUS",
            "AUTHENTICATE SCRAM-SHA-256"
        ]
    );
}

#[tokio::test]
async fn plain_when_no_scram_and_without_sasl_ir() {
    let server = mock(MockConfig {
        mechanisms: vec!["PLAIN", "LOGIN"],
        sasl_ir: false,
        capability_in_greeting: false,
        ..MockConfig::default()
    })
    .await;
    let report = test_connection(&cfg(server.port, Security::Tls), &Secret::new(PW))
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::Plain));
    assert_eq!(server.commands()[0], "CAPABILITY");
}

#[tokio::test]
async fn every_mechanism_can_be_chosen_by_hand() {
    for (choice, expected) in [
        (AuthMethod::Login, "AUTHENTICATE LOGIN"),
        (AuthMethod::CramMd5, "AUTHENTICATE CRAM-MD5"),
        (AuthMethod::ScramSha1, "AUTHENTICATE SCRAM-SHA-1"),
        (AuthMethod::Plain, "AUTHENTICATE PLAIN"),
        (AuthMethod::ImapLogin, "LOGIN"),
    ] {
        let server = mock(MockConfig {
            mechanisms: vec!["SCRAM-SHA-256", "SCRAM-SHA-1", "PLAIN", "LOGIN", "CRAM-MD5"],
            sasl_ir: false,
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::Tls);
        c.auth = choice;
        test_connection(&c, &Secret::new(PW))
            .await
            .unwrap_or_else(|e| panic!("{choice:?}: {e}"));
        assert_eq!(auth_commands(&server), vec![expected], "{choice:?}");
    }
}

#[tokio::test]
async fn imap_login_with_literal_password() {
    let password = "pä\"ss wort";
    let server = mock(MockConfig {
        mechanisms: vec![],
        literal_plus: false,
        password: password.into(),
        ..MockConfig::default()
    })
    .await;
    let report = test_connection(&cfg(server.port, Security::Tls), &Secret::new(password))
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::ImapLogin));
}

#[tokio::test]
async fn starttls_upgrades_and_then_offers_mechanisms() {
    let server = mock(MockConfig {
        tls: MockTls::StartTls,
        ..MockConfig::default()
    })
    .await;
    let report = test_connection(&cfg(server.port, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap();
    assert_eq!(report.tls_version, Some("TLS 1.3"));
    assert_eq!(report.mechanism, Some(Mechanism::ScramSha256));
    let cmds = server.commands();
    assert_eq!(&cmds[..2], ["STARTTLS", "CAPABILITY"]);
}

#[tokio::test]
async fn missing_starttls_aborts_before_any_login() {
    let server = mock(MockConfig {
        tls: MockTls::Plain,
        login_disabled_without_tls: false,
        ..MockConfig::default()
    })
    .await;
    let err = test_connection(&cfg(server.port, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap_err();
    assert!(matches!(err, ImapError::StartTlsUnavailable), "{err}");
    assert!(err.to_string().contains("STARTTLS"));
    assert!(auth_commands(&server).is_empty());
}

#[tokio::test]
async fn data_injected_after_starttls_is_refused() {
    let server = mock(MockConfig {
        tls: MockTls::StartTls,
        inject_after_starttls: true,
        ..MockConfig::default()
    })
    .await;
    let err = test_connection(&cfg(server.port, Security::StartTls), &Secret::new(PW))
        .await
        .unwrap_err();
    assert!(matches!(err, ImapError::Protocol(_)), "{err}");
    assert!(auth_commands(&server).is_empty());
}

#[tokio::test]
async fn plaintext_needs_confirmation() {
    let server = mock(MockConfig {
        tls: MockTls::Plain,
        login_disabled_without_tls: false,
        mechanisms: vec!["PLAIN"],
        ..MockConfig::default()
    })
    .await;
    let mut c = cfg(server.port, Security::None);
    let err = test_connection(&c, &Secret::new(PW)).await.unwrap_err();
    assert!(
        matches!(err, ImapError::NoMechanism(SelectError::NothingSuitable)),
        "{err}"
    );
    assert!(auth_commands(&server).is_empty());
    c.plaintext_confirmed = true;
    let report = test_connection(&c, &Secret::new(PW)).await.unwrap();
    assert_eq!(report.tls_version, None);
    assert_eq!(report.mechanism, Some(Mechanism::Plain));
}

#[tokio::test]
async fn certificate_dialog_pinning_and_other_certificate() {
    let a = mock(MockConfig::default()).await;
    let b = mock(MockConfig {
        cert: "server-b",
        ..MockConfig::default()
    })
    .await;
    let mut c = cfg(a.port, Security::Tls);
    c.trust = Trust::default();
    let info = match test_connection(&c, &Secret::new(PW)).await {
        Err(ImapError::Net(NetError::Untrusted(info))) => info,
        other => panic!("{other:?}"),
    };
    assert_eq!(info.fingerprint, fingerprint(&cert("server-a")));
    // „Diesem Zertifikat vertrauen“
    c.trust.pinned.push(info.fingerprint.clone());
    test_connection(&c, &Secret::new(PW)).await.unwrap();
    // Anderes Zertifikat → erneut fragen
    c.port = b.port;
    match test_connection(&c, &Secret::new(PW)).await {
        Err(ImapError::Net(NetError::Untrusted(info))) => {
            assert_eq!(info.fingerprint, fingerprint(&cert("server-b")));
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn greeting_timeout_is_reported() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (_tcp, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let mut c = cfg(port, Security::StartTls);
    c.timeouts.response = Duration::from_millis(200);
    match Session::connect(&c).await {
        Err(ImapError::Net(NetError::Timeout(Stage::Response))) => {}
        other => panic!("{other:?}"),
    }
}

// ------------------------------------------------------------------------------------------------
// M13: OAuth2 und Client-Zertifikate

#[tokio::test]
async fn oauth2_uses_oauthbearer_and_falls_back_to_xoauth2() {
    for (mechanisms, sasl_ir, expected) in [
        (
            vec!["OAUTHBEARER", "XOAUTH2", "PLAIN"],
            true,
            Mechanism::OAuthBearer,
        ),
        (vec!["OAUTHBEARER", "PLAIN"], false, Mechanism::OAuthBearer),
        (vec!["XOAUTH2", "PLAIN"], true, Mechanism::XOAuth2),
        (vec!["XOAUTH2"], false, Mechanism::XOAuth2),
    ] {
        let server = mock(MockConfig {
            mechanisms: mechanisms.clone(),
            sasl_ir,
            oauth_token: Some("token-1".into()),
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::Tls);
        c.auth = AuthMethod::OAuth2;
        let report = test_connection(&c, &Secret::new("token-1"))
            .await
            .unwrap_or_else(|e| panic!("{mechanisms:?}: {e}"));
        assert_eq!(report.mechanism, Some(expected), "{mechanisms:?}");
        assert_eq!(
            auth_commands(&server),
            vec![format!("AUTHENTICATE {}", expected.sasl_name())]
        );
    }
}

#[tokio::test]
async fn rejected_oauth2_token_reports_the_server_status() {
    for (mech, status, sasl_ir) in [
        ("OAUTHBEARER", "invalid_token", true),
        ("OAUTHBEARER", "invalid_token", false),
        ("XOAUTH2", "401", true),
    ] {
        let server = mock(MockConfig {
            mechanisms: vec![mech],
            sasl_ir,
            oauth_token: Some("neu".into()),
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::Tls);
        c.auth = AuthMethod::OAuth2;
        match test_connection(&c, &Secret::new("abgelaufen")).await {
            Err(ImapError::AuthRejected(text)) => {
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
async fn oauth2_needs_the_server_to_offer_it() {
    let server = mock(MockConfig::default()).await;
    let mut c = cfg(server.port, Security::Tls);
    c.auth = AuthMethod::OAuth2;
    assert!(matches!(
        test_connection(&c, &Secret::new("t")).await,
        Err(ImapError::NoMechanism(SelectError::OAuth2NotOffered))
    ));
}

#[tokio::test]
async fn external_logs_in_with_the_client_certificate() {
    use crate::testing::ClientAuth;
    for sasl_ir in [true, false] {
        let server = mock(MockConfig {
            mechanisms: vec!["EXTERNAL", "PLAIN"],
            sasl_ir,
            client_auth: ClientAuth::Required,
            username: "franko-client".into(),
            ..MockConfig::default()
        })
        .await;
        let mut c = cfg(server.port, Security::Tls);
        c.auth = AuthMethod::External;
        c.username = "franko-client".into();
        c.trust.client = Some(franko_net::testing::client_identity());
        let report = test_connection(&c, &Secret::default()).await.unwrap();
        assert_eq!(report.mechanism, Some(Mechanism::External));
        assert_eq!(auth_commands(&server), vec!["AUTHENTICATE EXTERNAL"]);
    }
}

#[tokio::test]
async fn client_certificate_problems_are_named() {
    use crate::testing::ClientAuth;
    let server = mock(MockConfig {
        mechanisms: vec!["EXTERNAL", "PLAIN"],
        client_auth: ClientAuth::Required,
        ..MockConfig::default()
    })
    .await;
    // Ohne Zertifikat: der Server bricht die Verbindung mit einer TLS-Warnung ab.
    let mut c = cfg(server.port, Security::Tls);
    c.auth = AuthMethod::External;
    assert!(matches!(
        test_connection(&c, &Secret::default()).await,
        Err(ImapError::Net(NetError::ClientCertRequired))
    ));
    // EXTERNAL gewählt, aber für diesen Server kein Zertifikat hinterlegt.
    let optional = mock(MockConfig {
        mechanisms: vec!["EXTERNAL", "PLAIN"],
        client_auth: ClientAuth::Optional,
        ..MockConfig::default()
    })
    .await;
    let mut c = cfg(optional.port, Security::Tls);
    c.auth = AuthMethod::External;
    assert!(matches!(
        test_connection(&c, &Secret::default()).await,
        Err(ImapError::NoMechanism(SelectError::NoClientCert))
    ));
    // Zertifikat und Passwort zusammen: TLS mit Zertifikat, Anmeldung per Passwort.
    let mut c = cfg(server.port, Security::Tls);
    c.trust.client = Some(franko_net::testing::client_identity());
    let report = test_connection(&c, &Secret::new(PW)).await.unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::Plain));
}
