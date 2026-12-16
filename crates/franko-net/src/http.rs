//! Abruf externer Inhalte einer HTML-Mail (Bilder, Stylesheets, Schriften) – nur nach der
//! Bilder-Regel und nur über diesen Client (Konzept „Bilder und externe Inhalte“):
//!
//! - keine Cookies (reqwest ohne Cookie-Speicher), kein `Referer`, kein `User-Agent`;
//! - nur `http` und `https`, höchstens fünf Weiterleitungen;
//! - Zeitlimit je Abruf und Größenlimit je Antwort.

use std::sync::Arc;
use std::time::Duration;

use crate::crypto_provider;

/// Größte Antwort, die angenommen wird.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FetchError {
    #[error("Adresse nicht erlaubt")]
    Scheme,
    #[error("Antwort größer als {} MB", MAX_BYTES / 1024 / 1024)]
    TooLarge,
    #[error("Server antwortet mit {0}")]
    Status(u16),
    #[error("Abruf fehlgeschlagen ({0})")]
    Failed(String),
    #[error("Zeitüberschreitung")]
    Timeout,
}

/// HTTP-Client für externe Inhalte. Klonbar (teilt den Verbindungspool).
#[derive(Debug, Clone)]
pub struct Fetcher {
    client: reqwest::Client,
    limit: usize,
}

impl Fetcher {
    pub fn new(timeout: Duration) -> Result<Self, FetchError> {
        Self::with_limit(timeout, MAX_BYTES)
    }

    pub fn with_limit(timeout: Duration, limit: usize) -> Result<Self, FetchError> {
        let provider = crypto_provider();
        let verifier = rustls_platform_verifier::Verifier::new(provider.clone())
            .map_err(|e| FetchError::Failed(e.to_string()))?;
        let mut tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| FetchError::Failed(e.to_string()))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .referer(false)
            .redirect(reqwest::redirect::Policy::limited(5))
            .connect_timeout(timeout)
            .timeout(timeout)
            .build()
            .map_err(|e| FetchError::Failed(e.to_string()))?;
        Ok(Self { client, limit })
    }

    /// Lädt eine Adresse vollständig (höchstens `limit` Bytes).
    pub async fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let parsed = reqwest::Url::parse(url).map_err(|_| FetchError::Scheme)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(FetchError::Scheme);
        }
        let mut response = self.client.get(parsed).send().await.map_err(failed)?;
        if !response.status().is_success() {
            return Err(FetchError::Status(response.status().as_u16()));
        }
        if response
            .content_length()
            .is_some_and(|n| n > self.limit as u64)
        {
            return Err(FetchError::TooLarge);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(failed)? {
            if body.len() + chunk.len() > self.limit {
                return Err(FetchError::TooLarge);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

fn failed(e: reqwest::Error) -> FetchError {
    if e.is_timeout() {
        FetchError::Timeout
    } else {
        // Ohne Adresse: die steht schon im Aufruf, und Fehlermeldungen landen im Log.
        FetchError::Failed(e.without_url().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::HttpServer;

    #[tokio::test]
    async fn no_cookies_no_referrer_no_agent() {
        let server = HttpServer::start().await;
        let fetcher = Fetcher::new(Duration::from_secs(5)).unwrap();
        let first = fetcher.get(&server.url("/bild.png")).await.unwrap();
        assert_eq!(first, b"bild:/bild.png");
        // Der Server setzt ein Cookie und leitet weiter; beides darf nichts mitschicken.
        fetcher.get(&server.url("/weiter")).await.unwrap();
        let requests = server.requests();
        assert_eq!(requests.len(), 3, "{requests:#?}");
        for r in &requests {
            let lower = r.head.to_ascii_lowercase();
            assert!(!lower.contains("\r\ncookie:"), "{}", r.head);
            assert!(!lower.contains("\r\nreferer:"), "{}", r.head);
            assert!(!lower.contains("\r\nuser-agent:"), "{}", r.head);
        }
    }

    #[tokio::test]
    async fn limits_and_errors() {
        let server = HttpServer::start().await;
        let small = Fetcher::with_limit(Duration::from_secs(5), 10).unwrap();
        assert_eq!(
            small.get(&server.url("/gross")).await,
            Err(FetchError::TooLarge)
        );
        let fetcher = Fetcher::new(Duration::from_secs(5)).unwrap();
        assert_eq!(
            fetcher.get(&server.url("/fehlt")).await,
            Err(FetchError::Status(404))
        );
        assert_eq!(
            fetcher.get("file:///etc/passwd").await,
            Err(FetchError::Scheme)
        );
        assert_eq!(fetcher.get("kaputt").await, Err(FetchError::Scheme));
        let slow = Fetcher::new(Duration::from_millis(200)).unwrap();
        assert_eq!(
            slow.get(&server.url("/langsam")).await,
            Err(FetchError::Timeout)
        );
    }
}
