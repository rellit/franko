//! Verbindungsaufbau für IMAP und SMTP: DNS, TCP, TLS – dazu der HTTP-Abruf externer Inhalte
//! ([`http::Fetcher`]).
//!
//! - Zertifikate werden gegen den Trust-Store des Betriebssystems geprüft
//!   (`rustls-platform-verifier`), damit Firmen-CAs ohne Extra-Schritt funktionieren.
//! - Hat der Nutzer einem Zertifikat für dieses Konto ausdrücklich vertraut, gilt genau dieses
//!   Zertifikat (SHA-256 des Server-Zertifikats) – auch wenn es selbstsigniert oder abgelaufen ist.
//! - Schlägt die Prüfung fehl, liefert der Fehler [`NetError::Untrusted`] alles, was der Dialog
//!   zeigt: Grund, Aussteller, Gültigkeit, Fingerabdruck.
//!
//! STARTTLS-Logik (Befehl, Pflicht, kein Downgrade) liegt in den Protokoll-Crates; hier gibt es
//! nur [`Stream::upgrade`].

mod cert;
pub mod client_cert;
pub mod http;
mod stream;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use franko_core::account::CertFingerprint;
use franko_core::i18n::{tr, trf};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use tokio::net::TcpStream;

pub use cert::{CertInfo, CertProblem, fingerprint};
pub use client_cert::{ClientCertError, ClientIdentity, random_passphrase};
pub use stream::Stream;

/// Zeitlimits je Schritt.
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub connect: Duration,
    pub tls: Duration,
    /// Warten auf eine Antwort des Servers.
    pub response: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(10),
            tls: Duration::from_secs(10),
            response: Duration::from_secs(30),
        }
    }
}

/// TLS-Einstellungen eines Zugangs: wem vertraut wird und womit sich Franko ausweist.
#[derive(Debug, Clone, Default)]
pub struct Trust {
    /// Für dieses Konto ausdrücklich vertraute Zertifikate.
    pub pinned: Vec<CertFingerprint>,
    /// Zusätzliche Wurzelzertifikate (Tests mit der Test-CA; keine Oberfläche dafür).
    pub extra_roots: Vec<CertificateDer<'static>>,
    /// Client-Zertifikat, falls der Server eins verlangt (M13). Laden: [`ClientIdentity::load`].
    pub client: Option<ClientIdentity>,
}

/// Schritt, in dem eine Zeitüberschreitung auftrat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Connect,
    Tls,
    Response,
}

impl std::fmt::Display for Stage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(tr(match self {
            Stage::Connect => "Verbindungsaufbau",
            Stage::Tls => "TLS-Handshake",
            Stage::Response => "Warten auf den Server",
        }))
    }
}

/// Fehler beim Verbinden. Die Texte sind für Menschen geschrieben und landen so im Dialog.
#[derive(Debug, Clone, thiserror::Error)]
pub enum NetError {
    #[error("{}", trf(
        "Server „{host}“ nicht gefunden ({detail})",
        &[("host", .host), ("detail", .detail)]
    ))]
    Dns { host: String, detail: String },
    #[error("{}", trf(
        "Keine Verbindung zu {host}, Port {port} ({detail})",
        &[("host", .host), ("port", .port), ("detail", .detail)]
    ))]
    Tcp {
        host: String,
        port: u16,
        detail: String,
    },
    #[error("{}", trf("Zeitüberschreitung beim {stage}", &[("stage", .0)]))]
    Timeout(Stage),
    #[error("{}", trf("TLS-Verbindung fehlgeschlagen ({detail})", &[("detail", .0)]))]
    Tls(String),
    #[error("{}", trf(
        "Zertifikat nicht vertrauenswürdig: {problem}",
        &[("problem", &.0.problem)]
    ))]
    Untrusted(Box<CertInfo>),
    #[error("{}", trf("Verbindung unterbrochen ({detail})", &[("detail", .0)]))]
    Io(String),
    /// Der Server verlangt ein Client-Zertifikat, und es ist keins hinterlegt.
    #[error(
        "{}",
        tr("Der Server verlangt ein Client-Zertifikat – in den Kontoeinstellungen hinterlegen")
    )]
    ClientCertRequired,
    /// Der Server lehnt das gesendete Client-Zertifikat ab (unbekannter Aussteller, abgelaufen …).
    #[error("{}", trf(
        "Der Server hat das Client-Zertifikat abgelehnt ({detail})",
        &[("detail", .0)]
    ))]
    ClientCertRejected(String),
}

impl NetError {
    /// Ordnet einen Lese- oder Schreibfehler ein. Eine TLS-Warnung des Servers zum
    /// Client-Zertifikat (unter TLS 1.3 erst nach dem Handshake) wird erkennbar.
    pub fn io(e: &std::io::Error) -> Self {
        e.get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
            .and_then(client_cert_alert)
            .unwrap_or_else(|| NetError::Io(e.kind().to_string()))
    }
}

/// TLS-Warnungen, mit denen ein Server das Client-Zertifikat ablehnt.
fn client_cert_alert(e: &rustls::Error) -> Option<NetError> {
    use rustls::AlertDescription as A;
    let rustls::Error::AlertReceived(alert) = e else {
        return None;
    };
    match alert {
        A::CertificateRequired => Some(NetError::ClientCertRequired),
        A::BadCertificate
        | A::UnsupportedCertificate
        | A::CertificateRevoked
        | A::CertificateExpired
        | A::CertificateUnknown
        | A::UnknownCA
        | A::AccessDenied => Some(NetError::ClientCertRejected(format!("{alert:?}"))),
        _ => None,
    }
}

/// Löst den Namen auf und verbindet per TCP. DNS- und TCP-Fehler werden unterschieden.
pub async fn connect_tcp(host: &str, port: u16, timeouts: Timeouts) -> Result<TcpStream, NetError> {
    let addrs: Vec<_> =
        match tokio::time::timeout(timeouts.connect, tokio::net::lookup_host((host, port))).await {
            Err(_) => return Err(NetError::Timeout(Stage::Connect)),
            Ok(Err(e)) => {
                return Err(NetError::Dns {
                    host: host.to_owned(),
                    detail: e.kind().to_string(),
                });
            }
            Ok(Ok(addrs)) => addrs.collect(),
        };
    if addrs.is_empty() {
        return Err(NetError::Dns {
            host: host.to_owned(),
            detail: tr("keine Adresse").into(),
        });
    }
    let mut last = None;
    for addr in addrs {
        match tokio::time::timeout(timeouts.connect, TcpStream::connect(addr)).await {
            Ok(Ok(stream)) => {
                let _ = stream.set_nodelay(true);
                tracing::debug!(%addr, "TCP verbunden");
                return Ok(stream);
            }
            Ok(Err(e)) => last = Some(e.kind().to_string()),
            Err(_) => last = Some(tr("Zeitüberschreitung").into()),
        }
    }
    Err(NetError::Tcp {
        host: host.to_owned(),
        port,
        detail: last.unwrap_or_default(),
    })
}

/// Kryptografie-Anbieter für rustls: *ring* (Apache-2.0/ISC, reines Rust + Assembler, kein CMake).
///
/// rustls markiert `ring::default_provider` seit 0.23.48 als veraltet, weil *ring* keinen
/// Post-Quanten-Schlüsseltausch (X25519MLKEM768) kann. Die Alternative `aws-lc-rs` bringt die
/// OpenSSL-Lizenz (nicht auf unserer Liste) und eine C-Toolchain mit. Entscheidung und
/// Wiedervorlage: ADR 0010.
#[allow(deprecated)]
pub fn crypto_provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Baut die TLS-Verbindung über einem bestehenden TCP-Strom auf.
pub(crate) async fn tls_handshake(
    tcp: TcpStream,
    host: &str,
    trust: &Trust,
    timeouts: Timeouts,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, NetError> {
    let provider = crypto_provider();
    let platform = if trust.extra_roots.is_empty() {
        rustls_platform_verifier::Verifier::new(provider.clone())
    } else {
        rustls_platform_verifier::Verifier::new_with_extra_roots(
            trust.extra_roots.iter().cloned(),
            provider.clone(),
        )
    }
    .map_err(|e| NetError::Tls(e.to_string()))?;
    let rejected = Arc::new(Mutex::new(None));
    let verifier = PinningVerifier {
        inner: Arc::new(platform),
        pinned: trust.pinned.clone(),
        rejected: rejected.clone(),
    };
    let builder = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| NetError::Tls(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier));
    let config = match &trust.client {
        Some(identity) => builder.with_client_cert_resolver(identity.resolver()),
        None => builder.with_no_client_auth(),
    };
    let name = ServerName::try_from(host.to_owned())
        .map_err(|_| NetError::Tls(trf("ungültiger Servername „{host}“", &[("host", &host)])))?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
    match tokio::time::timeout(timeouts.tls, connector.connect(name, tcp)).await {
        Err(_) => Err(NetError::Timeout(Stage::Tls)),
        Ok(Ok(tls)) => Ok(tls),
        Ok(Err(e)) => {
            let info = rejected.lock().ok().and_then(|mut slot| slot.take());
            match info {
                Some(info) => Err(NetError::Untrusted(Box::new(info))),
                None => match NetError::io(&e) {
                    cert @ (NetError::ClientCertRequired | NetError::ClientCertRejected(_)) => {
                        Err(cert)
                    }
                    _ => Err(NetError::Tls(e.to_string())),
                },
            }
        }
    }
}

/// Prüft über den Plattform-Verifier und lässt gepinnte Zertifikate zu. Merkt sich bei Ablehnung,
/// welches Zertifikat abgelehnt wurde und warum.
#[derive(Debug)]
struct PinningVerifier {
    inner: Arc<rustls_platform_verifier::Verifier>,
    pinned: Vec<CertFingerprint>,
    rejected: Arc<Mutex<Option<CertInfo>>>,
}

impl ServerCertVerifier for PinningVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fp = fingerprint(end_entity);
        if self.pinned.contains(&fp) {
            tracing::info!(fingerprint = %fp.as_hex(), "Zertifikat vom Nutzer vertraut (gepinnt)");
            return Ok(ServerCertVerified::assertion());
        }
        match self.inner.verify_server_cert(
            end_entity,
            intermediates,
            server_name,
            ocsp_response,
            now,
        ) {
            Ok(ok) => Ok(ok),
            Err(e) => {
                let problem = CertProblem::from_error(&e, end_entity, now);
                tracing::warn!(%problem, "Zertifikat abgelehnt");
                if let Ok(mut slot) = self.rejected.lock() {
                    *slot = Some(CertInfo::parse(end_entity, problem));
                }
                Err(e)
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

#[cfg(test)]
mod tests;
