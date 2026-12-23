//! Abruf externer Inhalte einer HTML-Mail (Bilder, Stylesheets, Schriften) – nur nach der
//! Bilder-Regel und nur über diesen Client (Konzept „Bilder und externe Inhalte“):
//!
//! - keine Cookies (reqwest ohne Cookie-Speicher), kein `Referer`, kein `User-Agent`;
//! - nur `http` und `https`, höchstens fünf Weiterleitungen;
//! - Zeitlimit je Abruf und Größenlimit je Antwort.
//!
//! Derselbe Client spricht mit dem Token-Endpunkt von OAuth2 ([`Fetcher::api`],
//! [`Fetcher::post_form`]); dort folgt er keinen Weiterleitungen, damit Code und Tokens nirgends
//! anders hingehen.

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
        Self::build(timeout, limit, reqwest::redirect::Policy::limited(5))
    }

    /// Client für Schnittstellen (OAuth2-Token-Endpunkt): keine Weiterleitungen, 64 KiB.
    pub fn api(timeout: Duration) -> Result<Self, FetchError> {
        Self::build(timeout, 64 * 1024, reqwest::redirect::Policy::none())
    }

    fn build(
        timeout: Duration,
        limit: usize,
        redirect: reqwest::redirect::Policy,
    ) -> Result<Self, FetchError> {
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
            .redirect(redirect)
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
        let response = self.client.get(parsed).send().await.map_err(failed)?;
        if !response.status().is_success() {
            return Err(FetchError::Status(response.status().as_u16()));
        }
        self.body(response).await
    }

    /// Wie [`Fetcher::get`], aber mit `User-Agent` (Schnittstellen wie die GitHub-API verlangen
    /// einen). Externe Inhalte (Bilder) laden weiter ohne, um weniger preiszugeben.
    pub async fn get_with_agent(
        &self,
        url: &str,
        agent: &'static str,
    ) -> Result<Vec<u8>, FetchError> {
        use reqwest::header::{ACCEPT, HeaderValue, USER_AGENT};
        let parsed = reqwest::Url::parse(url).map_err(|_| FetchError::Scheme)?;
        if parsed.scheme() != "https" {
            return Err(FetchError::Scheme);
        }
        let response = self
            .client
            .get(parsed)
            .header(USER_AGENT, HeaderValue::from_static(agent))
            .header(ACCEPT, HeaderValue::from_static("application/json"))
            .send()
            .await
            .map_err(failed)?;
        if !response.status().is_success() {
            return Err(FetchError::Status(response.status().as_u16()));
        }
        self.body(response).await
    }

    /// Sendet ein Formular (`application/x-www-form-urlencoded`) und liefert Status und Inhalt –
    /// auch bei Fehlerstatus, denn OAuth2 erklärt Fehler im JSON-Inhalt (RFC 6749, 5.2).
    pub async fn post_form(&self, url: &str, form: String) -> Result<(u16, Vec<u8>), FetchError> {
        use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderValue};
        let parsed = reqwest::Url::parse(url).map_err(|_| FetchError::Scheme)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(FetchError::Scheme);
        }
        let response = self
            .client
            .post(parsed)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_static("application/x-www-form-urlencoded"),
            )
            .header(ACCEPT, HeaderValue::from_static("application/json"))
            .body(form)
            .send()
            .await
            .map_err(failed)?;
        let status = response.status().as_u16();
        Ok((status, self.body(response).await?))
    }

    /// Sendet JSON und liefert Status und Inhalt (auch bei Fehlerstatus: Schlüsselserver
    /// erklären Fehler im Inhalt).
    pub async fn post_json(&self, url: &str, json: String) -> Result<(u16, Vec<u8>), FetchError> {
        use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderValue};
        let parsed = reqwest::Url::parse(url).map_err(|_| FetchError::Scheme)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(FetchError::Scheme);
        }
        let response = self
            .client
            .post(parsed)
            .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
            .header(ACCEPT, HeaderValue::from_static("application/json"))
            .body(json)
            .send()
            .await
            .map_err(failed)?;
        let status = response.status().as_u16();
        Ok((status, self.body(response).await?))
    }

    async fn body(&self, mut response: reqwest::Response) -> Result<Vec<u8>, FetchError> {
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
    async fn form_post_for_token_endpoints() {
        let server = HttpServer::start().await;
        server.put("/token", br#"{"access_token":"A"}"#.to_vec());
        let api = Fetcher::api(Duration::from_secs(5)).unwrap();
        let (status, body) = api
            .post_form(&server.url("/token"), "grant_type=x".into())
            .await
            .unwrap();
        assert_eq!(
            (status, body.as_slice()),
            (200, br#"{"access_token":"A"}"#.as_slice())
        );
        let head = server.requests()[0].head.to_ascii_lowercase();
        assert!(head.starts_with("post /token "), "{head}");
        assert!(
            head.contains("content-type: application/x-www-form-urlencoded"),
            "{head}"
        );
        // Fehlerstatus kommt mit Inhalt zurück, Weiterleitungen werden nicht verfolgt.
        let (status, _) = api
            .post_form(&server.url("/fehlt"), String::new())
            .await
            .unwrap();
        assert_eq!(status, 404);
        let (status, _) = api
            .post_form(&server.url("/weiter"), String::new())
            .await
            .unwrap();
        assert_eq!(status, 302);
        assert_eq!(server.count(), 3, "kein Abruf von /ziel");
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
