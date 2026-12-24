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
        client: None,
    }
}

/// TLS-Acceptor für `server-a`, `server-b`, `expired`, `wrong-host` oder `self-signed`.
pub fn acceptor(name: &str) -> tokio_rustls::TlsAcceptor {
    acceptor_with(name, ClientAuth::None, None)
}

/// Verlangt der Test-Server ein Client-Zertifikat?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientAuth {
    None,
    /// Zertifikat der Test-CA ist Pflicht.
    Required,
    /// Wird erbeten, aber nicht verlangt.
    Optional,
}

/// TLS-Acceptor wie [`acceptor`], mit Client-Zertifikaten der Test-CA und wählbarer TLS-Version
/// (`None`: 1.2 und 1.3).
pub fn acceptor_with(
    name: &str,
    client_auth: ClientAuth,
    version: Option<&'static rustls::SupportedProtocolVersion>,
) -> tokio_rustls::TlsAcceptor {
    let dir = fixtures_dir();
    let chain = vec![cert(name)];
    let key = PrivateKeyDer::from_pem_file(dir.join(format!("{name}.key"))).unwrap();
    let builder = rustls::ServerConfig::builder_with_provider(crate::crypto_provider());
    let builder = match version {
        Some(v) => builder.with_protocol_versions(&[v]),
        None => builder.with_safe_default_protocol_versions(),
    }
    .unwrap();
    let builder = match client_auth {
        ClientAuth::None => builder.with_no_client_auth(),
        ClientAuth::Required | ClientAuth::Optional => {
            let mut roots = rustls::RootCertStore::empty();
            roots.add(test_ca()).unwrap();
            let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
                Arc::new(roots),
                crate::crypto_provider(),
            );
            let verifier = if client_auth == ClientAuth::Optional {
                verifier.allow_unauthenticated()
            } else {
                verifier
            };
            builder.with_client_cert_verifier(verifier.build().unwrap())
        }
    };
    let config = builder.with_single_cert(chain, key).unwrap();
    tokio_rustls::TlsAcceptor::from(Arc::new(config))
}

/// Client-Zertifikat aus `tests/fixtures/tls` (`client.p12`, Passphrase „franko-test“).
pub fn client_identity() -> crate::ClientIdentity {
    let data = std::fs::read(fixtures_dir().join("client.p12")).unwrap();
    crate::ClientIdentity::from_pkcs12(&data, &franko_core::secret::Secret::new("franko-test"))
        .unwrap()
}

/// `commonName` aus einem Namen wie `CN=franko-client,O=Franko Tests`.
pub fn common_name(subject: &str) -> Option<String> {
    subject
        .split(',')
        .find_map(|part| part.trim().strip_prefix("CN="))
        .map(str::to_owned)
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

    /// `commonName` des Client-Zertifikats, falls der Client eins vorgelegt hat (SASL EXTERNAL).
    pub fn peer_common_name(&self) -> Option<String> {
        let TestStream::Tls(tls) = self else {
            return None;
        };
        let peer = tls.get_ref().1.peer_certificates()?.first()?;
        let info = crate::CertInfo::parse(peer, crate::CertProblem::Other(String::new()));
        common_name(&info.subject)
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

/// Eine Anfrage an den [`HttpServer`].
#[derive(Debug, Clone)]
pub struct HttpRequest {
    /// `GET`, `POST` …
    pub method: String,
    pub path: String,
    /// Anfragezeile und Kopfzeilen, wie gesendet.
    pub head: String,
    /// Inhalt (nach `Content-Length`).
    pub body: Vec<u8>,
}

/// Kleiner HTTP/1.1-Server für Tests externer Inhalte: zählt Anfragen, zeichnet Kopfzeilen auf,
/// setzt bei jeder Antwort ein Cookie.
///
/// Pfade: eigene Inhalte über [`HttpServer::put`] (für jede Methode); sonst `/weiter` (302 nach
/// `/ziel`), `/gross` (1000 Bytes), `/fehlt` (404), `/langsam` (antwortet nach 2 s), alles
/// andere `bild:<pfad>`. Inhalte von `POST`-Anfragen werden mit aufgezeichnet.
pub struct HttpServer {
    port: u16,
    requests: Arc<std::sync::Mutex<Vec<HttpRequest>>>,
    bodies: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>>,
}

impl HttpServer {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let bodies = Arc::new(std::sync::Mutex::new(std::collections::HashMap::new()));
        let (log, content) = (requests.clone(), bodies.clone());
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (log, content) = (log.clone(), content.clone());
                tokio::spawn(async move {
                    let _ = serve(stream, log, content).await;
                });
            }
        });
        Self {
            port,
            requests,
            bodies,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// Liefert unter `path` künftig `body`.
    pub fn put(&self, path: &str, body: Vec<u8>) {
        self.bodies.lock().unwrap().insert(path.to_owned(), body);
    }

    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.requests.lock().unwrap().len()
    }
}

async fn serve(
    mut stream: TcpStream,
    log: Arc<std::sync::Mutex<Vec<HttpRequest>>>,
    bodies: Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>>,
) -> std::io::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let end = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(buf.len(), |p| p + 4);
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut body_in = buf[end..].to_vec();
    let length = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .and_then(|v| v.trim().parse::<usize>().ok())
        })
        .unwrap_or(0)
        .min(4 * 1024 * 1024);
    while body_in.len() < length {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        body_in.extend_from_slice(&chunk[..n]);
    }
    let method = head.split_whitespace().next().unwrap_or("GET").to_owned();
    let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
    log.lock().unwrap().push(HttpRequest {
        method,
        path: path.clone(),
        head: head.clone(),
        body: body_in,
    });
    let stored = bodies.lock().unwrap().get(&path).cloned();
    let (status, extra, body): (&str, String, Vec<u8>) = match (stored, path.as_str()) {
        (Some(body), _) => ("200 OK", String::new(), body),
        (None, "/weiter") => ("302 Found", "Location: /ziel\r\n".into(), Vec::new()),
        (None, "/gross") => ("200 OK", String::new(), vec![b'x'; 1000]),
        (None, "/fehlt") => ("404 Not Found", String::new(), Vec::new()),
        (None, "/langsam") => {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            ("200 OK", String::new(), b"spaet".to_vec())
        }
        (None, other) => (
            "200 OK",
            String::new(),
            format!("bild:{other}").into_bytes(),
        ),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nSet-Cookie: sitzung=geheim; Path=/\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(response.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.shutdown().await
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
        for name in [
            "server-a",
            "server-b",
            "wrong-host",
            "self-signed",
            "client",
            "client-rsa",
            "client-foreign",
        ] {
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
