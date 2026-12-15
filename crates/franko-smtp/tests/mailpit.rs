//! Integrationstests gegen Mailpit aus `tests/docker-compose.yml`.
//!
//! ```sh
//! docker compose -f tests/docker-compose.yml up -d
//! cargo test -p franko-smtp --features it -- --ignored
//! ```
#![cfg(feature = "it")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use franko_core::account::{AuthMethod, Security};
use franko_core::secret::Secret;
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_smtp::{SmtpConfig, test_connection};

fn cfg(port: u16, security: Security) -> SmtpConfig {
    SmtpConfig {
        host: "localhost".into(),
        port,
        security,
        auth: AuthMethod::Automatic,
        username: "it-smtp".into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn starttls_submission() {
    let report = test_connection(&cfg(11587, Security::StartTls), &Secret::new("franko-test"))
        .await
        .unwrap();
    assert!(report.tls_version.is_some());
    assert!(report.mechanism.is_some(), "{report:?}");
}

#[tokio::test]
#[ignore = "braucht docker compose (tests/docker-compose.yml)"]
async fn implicit_tls_submission() {
    let report = test_connection(&cfg(11465, Security::Tls), &Secret::new("franko-test"))
        .await
        .unwrap();
    assert!(report.tls_version.is_some());
}
