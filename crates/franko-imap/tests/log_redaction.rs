//! Ein fehlgeschlagener Login darf weder Passwort noch Adresse noch Inhalte ins Log schreiben.
//! Eigene Test-Binärdatei mit globalem Subscriber, damit parallel laufende Tests das Ergebnis nicht
//! verfälschen.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use franko_core::account::{AuthMethod, Security};
use franko_core::secret::Secret;
use franko_imap::testing::{MockConfig, MockServer};
use franko_imap::{ImapConfig, ImapError, test_connection};
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn wrong_password_is_rejected_and_never_logged() {
    let logs = LogBuffer::default();
    let writer = logs.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .init();

    let wrong = "falsch-geheim-4711";
    for (mechanisms, auth) in [
        (vec!["SCRAM-SHA-256"], AuthMethod::Automatic),
        (vec!["PLAIN"], AuthMethod::Automatic),
        (vec!["LOGIN"], AuthMethod::Login),
        (vec![], AuthMethod::ImapLogin),
    ] {
        let server = MockServer::start(MockConfig {
            mechanisms,
            sasl_ir: false,
            ..MockConfig::default()
        })
        .await;
        let cfg = ImapConfig {
            host: "localhost".into(),
            port: server.port,
            security: Security::Tls,
            auth,
            username: "tim@example.org".into(),
            trust: trust_test_ca(),
            timeouts: Timeouts::default(),
            plaintext_confirmed: false,
        };
        let err = test_connection(&cfg, &Secret::new(wrong))
            .await
            .unwrap_err();
        assert!(matches!(err, ImapError::AuthRejected(_)), "{auth:?}: {err}");
        assert!(err.to_string().starts_with("Anmeldung abgelehnt"), "{err}");
    }
    let text = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(text.contains("Anmeldung abgelehnt"), "{text}");
    assert!(text.contains("AUTHENTICATE PLAIN"), "{text}");
    assert!(text.contains("LOGIN ***"), "{text}");
    assert!(text.contains("* XUNKNOWN"), "{text}");
    assert!(!text.contains(wrong), "Passwort im Log:\n{text}");
    assert!(!text.contains("tim@example.org"), "Adresse im Log:\n{text}");
    assert!(!text.contains("vendor-data"), "Inhalt im Log:\n{text}");
}
