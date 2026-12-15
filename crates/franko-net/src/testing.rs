//! Hilfen für Tests: TLS-Server mit den Test-Zertifikaten aus `tests/fixtures/tls`.
//!
//! Nur mit `cfg(test)` oder Feature `testing`; nie im ausgelieferten Programm.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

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
