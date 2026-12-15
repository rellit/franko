//! Hilfen für Tests: TLS-Server mit den Test-Zertifikaten aus `tests/fixtures/tls`.
//!
//! Nur mit `cfg(test)` oder Feature `testing`; nie im ausgelieferten Programm.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;

/// Ordner `tests/fixtures/tls` im Workspace.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/tls")
}

/// Zertifikat `<name>.crt` (DER).
pub fn cert(name: &str) -> CertificateDer<'static> {
    CertificateDer::from_pem_file(fixtures_dir().join(format!("{name}.crt"))).unwrap()
}

/// Die Test-CA als zusätzliche Wurzel.
pub fn test_ca() -> CertificateDer<'static> {
    cert("ca")
}

/// `Trust` mit der Test-CA als Wurzel.
pub fn trust_test_ca() -> crate::Trust {
    crate::Trust {
        pinned: Vec::new(),
        extra_roots: vec![test_ca()],
    }
}

/// TLS-Acceptor für `server-a`, `server-b`, `expired`, `wrong-host` oder `self-signed`.
pub fn acceptor(name: &str) -> tokio_rustls::TlsAcceptor {
    let dir = fixtures_dir();
    let chain = vec![cert(name)];
    let key = PrivateKeyDer::from_pem_file(dir.join(format!("{name}.key"))).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(crate::crypto_provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .unwrap();
    tokio_rustls::TlsAcceptor::from(Arc::new(config))
}

/// Server-Seite einer Testverbindung: Klartext, TLS oder nach STARTTLS umgeschaltet.
pub enum TestStream {
    Plain(TcpStream),
    Tls(Box<tokio_rustls::server::TlsStream<TcpStream>>),
    Gone,
}

impl TestStream {
    pub fn is_tls(&self) -> bool {
        matches!(self, TestStream::Tls(_))
    }

    /// `tls-exporter` der Server-Seite (RFC 9266).
    pub fn channel_binding(&self) -> Option<Vec<u8>> {
        let TestStream::Tls(tls) = self else {
            return None;
        };
        let mut out = vec![0u8; 32];
        tls.get_ref()
            .1
            .export_keying_material(&mut out, b"EXPORTER-Channel-Binding", None)
            .ok()?;
        Some(out)
    }

    /// Schaltet nach STARTTLS auf TLS um.
    pub async fn upgrade(self, acceptor: &tokio_rustls::TlsAcceptor) -> std::io::Result<Self> {
        match self {
            TestStream::Plain(tcp) => Ok(TestStream::Tls(Box::new(acceptor.accept(tcp).await?))),
            other => Ok(other),
        }
    }
}

impl AsyncRead for TestStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            TestStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            TestStream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
            TestStream::Gone => Poll::Ready(Ok(())),
        }
    }
}

impl AsyncWrite for TestStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            TestStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            TestStream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
            TestStream::Gone => Poll::Ready(Ok(0)),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            TestStream::Plain(s) => Pin::new(s).poll_flush(cx),
            TestStream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
            TestStream::Gone => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            TestStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            TestStream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
            TestStream::Gone => Poll::Ready(Ok(())),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use x509_cert::Certificate;
    use x509_cert::der::Decode;

    use super::cert;

    /// Server-Zertifikate der Tests: höchstens 825 Tage lang (sonst lehnt macOS sie ab, auch von
    /// eigenen CAs) und noch mindestens 60 Tage gültig.
    #[test]
    fn fixture_certificates_are_valid() {
        const DAY: u64 = 86_400;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        for name in ["server-a", "server-b", "wrong-host", "self-signed"] {
            let c = Certificate::from_der(cert(name).as_ref()).unwrap();
            let validity = &c.tbs_certificate.validity;
            let from = validity.not_before.to_unix_duration().as_secs();
            let to = validity.not_after.to_unix_duration().as_secs();
            assert!(
                to - from <= 825 * DAY,
                "{name}: gilt länger als 825 Tage – macOS lehnt es ab (tests/fixtures/tls/generate.sh)"
            );
            assert!(
                to > now + 60 * DAY,
                "{name}: läuft in weniger als 60 Tagen ab – tests/fixtures/tls/generate.sh ausführen"
            );
        }
    }
}
