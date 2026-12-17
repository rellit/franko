//! OAuth2 für IMAP/SMTP (M13): Authorization Code mit PKCE (RFC 7636) über den Browser des
//! Systems und eine Loopback-Weiterleitung (RFC 8252), Token-Erneuerung (RFC 6749 §6).
//!
//! Generisch: Endpunkte, Client-ID und Scopes stehen in [`Provider`]. Vorkonfigurierte Anbieter
//! folgen erst, wenn Franko dort registriert ist (M13, Offene Punkte). Tokens gehören in den
//! Schlüsselbund ([`crate::tokens::TokenStore`]), nie ins Log – [`Tokens`] zeigt sie in `Debug`
//! nicht.
//!
//! Ablauf für den Assistenten:
//!
//! 1. [`start_authorization`] öffnet den Loopback-Empfänger und liefert die Adresse für den
//!    Browser ([`Authorization::url`]); die Oberfläche öffnet sie im System-Browser.
//! 2. [`Authorization::finish`] wartet auf die Weiterleitung und tauscht den Code gegen Tokens
//!    (oder getrennt: [`Authorization::wait_for_code`], dann [`OAuthClient::exchange_code`]).
//!    Abbrechen heißt: die Zukunft fallen lassen – der Empfänger schließt dann.
//! 3. Tokens speichern: [`crate::tokens::TokenStore::save`]. Danach erneuert
//!    [`crate::tokens::TokenStore`] sie selbst ([`OAuthClient::refresh`]).

use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use franko_core::account::{OAuth2Settings, endpoint_ok};
use franko_core::i18n::{tr, trf};
use franko_core::secret::Secret;
use franko_net::http::{FetchError, Fetcher};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

/// Zeitlimit je Anfrage an den Token-Endpunkt.
pub const TOKEN_TIMEOUT: Duration = Duration::from_secs(20);
/// So lange wartet der Empfänger auf die Anmeldung im Browser (Vorschlag für die Oberfläche).
pub const BROWSER_WAIT: Duration = Duration::from_secs(5 * 60);

/// Endpunkte und Kennung eines Anbieters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    /// Bei „öffentlichen“ Clients oft leer; manche Anbieter verlangen trotzdem einen.
    pub client_secret: Option<Secret>,
    pub scopes: Vec<String>,
}

impl Provider {
    /// Aus den Kontoeinstellungen; das Client-Secret kommt aus dem Schlüsselbund.
    pub fn from_settings(settings: &OAuth2Settings, client_secret: Option<Secret>) -> Self {
        Self {
            auth_url: settings.auth_url.trim().to_owned(),
            token_url: settings.token_url.trim().to_owned(),
            client_id: settings.client_id.trim().to_owned(),
            client_secret: client_secret.filter(|s| !s.is_empty()),
            scopes: settings.scopes.clone(),
        }
    }

    /// Endpunkte per HTTPS (HTTP nur zu Loopback-Adressen) und Client-ID vorhanden?
    pub fn check(&self) -> Result<(), Error> {
        if !endpoint_ok(&self.auth_url) || !endpoint_ok(&self.token_url) {
            return Err(Error::InsecureEndpoint);
        }
        if self.client_id.is_empty() {
            return Err(Error::MissingClientId);
        }
        Ok(())
    }
}

/// Zugangsdaten nach der Anmeldung. `Debug` zeigt keine Tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: Secret,
    pub refresh: Option<Secret>,
    /// Ablauf als Unix-Zeit in Sekunden.
    pub expires_at: Option<u64>,
}

impl Tokens {
    /// Läuft das Zugangs-Token in den nächsten `margin` ab (dann vorher erneuern)?
    pub fn expiring(&self, now: u64, margin: Duration) -> bool {
        self.expires_at
            .is_some_and(|t| t <= now.saturating_add(margin.as_secs()))
    }
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// Der Nutzer oder der Anbieter hat abgelehnt (`access_denied`, `invalid_grant` …).
    #[error("{}", trf("Anmeldung abgebrochen oder abgelehnt ({detail})", &[("detail", .0)]))]
    Denied(String),
    #[error("{}", tr("Antwort des Browsers passt nicht zur Anfrage"))]
    State,
    #[error("{}", tr("Anmeldung nicht abgeschlossen (Zeitüberschreitung)"))]
    Timeout,
    #[error("{}", tr("Antwort des Anbieters unverständlich"))]
    BadResponse,
    #[error("{}", trf("Netzwerkfehler: {detail}", &[("detail", .0)]))]
    Net(String),
    #[error("{}", tr("OAuth2-Adressen müssen mit https:// beginnen"))]
    InsecureEndpoint,
    #[error("{}", tr("OAuth2: Client-ID fehlt"))]
    MissingClientId,
    /// Kein Refresh-Token: Erneuern geht nicht, nur eine neue Anmeldung im Browser.
    #[error("{}", tr("Keine Erneuerung möglich – bitte im Browser neu anmelden"))]
    NoRefreshToken,
}

impl Error {
    /// Hilft nur eine neue Anmeldung im Browser (statt später erneut zu versuchen)?
    pub fn needs_user(&self) -> bool {
        matches!(
            self,
            Error::Denied(_)
                | Error::NoRefreshToken
                | Error::InsecureEndpoint
                | Error::MissingClientId
        )
    }
}

/// Zufallswert für `code_verifier` und `state`: 32 Byte, Base64url (43 Zeichen).
pub fn random_token(bytes: [u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// `code_challenge` zu einem `code_verifier` (Methode S256).
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b));
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                Ok(v) => {
                    out.push(v);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `a=b&c=d` als Formular-Text.
pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Anmelde-Adresse für den Browser.
pub fn authorize_url(
    provider: &Provider,
    redirect: &str,
    state: &str,
    verifier: &str,
    login_hint: Option<&str>,
) -> String {
    let scope = provider.scopes.join(" ");
    let challenge = challenge(verifier);
    let mut pairs = vec![
        ("response_type", "code"),
        ("client_id", provider.client_id.as_str()),
        ("redirect_uri", redirect),
        ("scope", scope.as_str()),
        ("state", state),
        ("code_challenge", challenge.as_str()),
        ("code_challenge_method", "S256"),
    ];
    if let Some(hint) = login_hint {
        pairs.push(("login_hint", hint));
    }
    let sep = if provider.auth_url.contains('?') {
        '&'
    } else {
        '?'
    };
    format!("{}{sep}{}", provider.auth_url, form(&pairs))
}

/// Liest die Anfragezeile der Weiterleitung (`GET /?code=…&state=… HTTP/1.1`).
pub fn parse_redirect(request_line: &str, state: &str) -> Result<String, Error> {
    let target = request_line
        .split_whitespace()
        .nth(1)
        .ok_or(Error::BadResponse)?;
    let query = target.split_once('?').map_or("", |(_, q)| q);
    let params: HashMap<String, String> = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect();
    if let Some(error) = params.get("error") {
        return Err(Error::Denied(error.clone()));
    }
    if params.get("state").map(String::as_str) != Some(state) {
        return Err(Error::State);
    }
    params.get("code").cloned().ok_or(Error::BadResponse)
}

/// Liest die JSON-Antwort des Token-Endpunkts. `old_refresh` bleibt, wenn der Anbieter beim
/// Erneuern kein neues Refresh-Token schickt.
pub fn parse_tokens(json: &str, now: u64, old_refresh: Option<&Secret>) -> Result<Tokens, Error> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| Error::BadResponse)?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return Err(Error::Denied(e.to_owned()));
    }
    let access = Secret::new(
        v.get("access_token")
            .and_then(|a| a.as_str())
            .filter(|a| !a.is_empty())
            .ok_or(Error::BadResponse)?,
    );
    let refresh = v
        .get("refresh_token")
        .and_then(|r| r.as_str())
        .filter(|r| !r.is_empty())
        .map(Secret::new)
        .or_else(|| old_refresh.cloned());
    let expires_at = v
        .get("expires_in")
        .and_then(|e| e.as_u64().or_else(|| e.as_str()?.parse().ok()))
        .map(|s| now + s);
    Ok(Tokens {
        access,
        refresh,
        expires_at,
    })
}

/// Formular für den Tausch Code → Token.
pub fn code_form(provider: &Provider, code: &str, redirect: &str, verifier: &str) -> String {
    let mut pairs = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect),
        ("client_id", provider.client_id.as_str()),
        ("code_verifier", verifier),
    ];
    if let Some(secret) = &provider.client_secret {
        pairs.push(("client_secret", secret.expose()));
    }
    form(&pairs)
}

/// Formular für die Erneuerung.
pub fn refresh_form(provider: &Provider, refresh: &str) -> String {
    let mut pairs = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh),
        ("client_id", provider.client_id.as_str()),
    ];
    if let Some(secret) = &provider.client_secret {
        pairs.push(("client_secret", secret.expose()));
    }
    form(&pairs)
}

/// Unix-Zeit jetzt.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Seite, die der Browser nach der Anmeldung zeigt (zweisprachig: der Browser kennt die
/// Oberflächensprache von Franko nicht).
const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Franko</title>\
<body style=\"font-family:sans-serif;margin:4em\"><h1>Franko</h1><p>Fertig – du kannst dieses \
Fenster schließen. / Done – you can close this window.</p>";
/// Seite bei Abbruch oder Fehler.
const FAILED_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Franko</title>\
<body style=\"font-family:sans-serif;margin:4em\"><h1>Franko</h1><p>Anmeldung nicht \
abgeschlossen – zurück zu Franko. / Sign-in not completed – please return to Franko.</p>";

/// Lauscht auf `127.0.0.1` (freier Port). Liefert den Listener und die Weiterleitungsadresse.
pub async fn loopback() -> Result<(TcpListener, String), Error> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|e| Error::Net(e.kind().to_string()))?;
    let port = listener
        .local_addr()
        .map_err(|e| Error::Net(e.kind().to_string()))?
        .port();
    Ok((listener, format!("http://127.0.0.1:{port}/")))
}

/// Wartet auf die Weiterleitung des Browsers und liefert den Code.
pub async fn receive_code(
    listener: TcpListener,
    state: &str,
    wait: Duration,
) -> Result<String, Error> {
    let accept = async {
        loop {
            let (mut socket, _) = listener
                .accept()
                .await
                .map_err(|e| Error::Net(e.kind().to_string()))?;
            let mut buf = vec![0u8; 8192];
            let n = socket
                .read(&mut buf)
                .await
                .map_err(|e| Error::Net(e.kind().to_string()))?;
            let head = String::from_utf8_lossy(&buf[..n]);
            let line = head.lines().next().unwrap_or_default().to_owned();
            // Browser fragen gern nach /favicon.ico; das ist nicht die Weiterleitung.
            if !line.contains('?') {
                let _ = socket
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                continue;
            }
            let result = parse_redirect(&line, state);
            let page = if result.is_ok() {
                DONE_PAGE
            } else {
                FAILED_PAGE
            };
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{page}",
                page.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.shutdown().await;
            return result;
        }
    };
    tokio::time::timeout(wait, accept)
        .await
        .map_err(|_| Error::Timeout)?
}

/// Zufälliger Wert für `state` bzw. `code_verifier` (32 Byte).
fn fresh_token() -> String {
    use rand::RngCore as _;
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    random_token(raw)
}

/// Eine laufende Anmeldung im Browser: Der Loopback-Empfänger lauscht schon.
pub struct Authorization {
    url: String,
    redirect: String,
    state: String,
    verifier: Secret,
    listener: TcpListener,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authorization")
            .field("redirect", &self.redirect)
            .finish_non_exhaustive()
    }
}

/// Code aus der Weiterleitung, bereit zum Tausch gegen Tokens.
#[derive(Debug, Clone)]
pub struct AuthorizationCode {
    code: Secret,
    verifier: Secret,
    redirect: String,
}

/// Startet die Anmeldung: öffnet den Empfänger auf `127.0.0.1` und baut die Adresse für den
/// Browser (PKCE S256, zufälliges `state`). `login_hint`: die Mailadresse, falls der Anbieter
/// sie vorbelegen soll.
pub async fn start_authorization(
    provider: &Provider,
    login_hint: Option<&str>,
) -> Result<Authorization, Error> {
    provider.check()?;
    let (listener, redirect) = loopback().await?;
    let state = fresh_token();
    let verifier = Secret::new(fresh_token());
    let url = authorize_url(provider, &redirect, &state, verifier.expose(), login_hint);
    tracing::info!("OAuth2-Anmeldung im Browser gestartet");
    Ok(Authorization {
        url,
        redirect,
        state,
        verifier,
        listener,
    })
}

impl Authorization {
    /// Adresse für den System-Browser.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// Weiterleitungsadresse (`http://127.0.0.1:<port>/`).
    pub fn redirect_uri(&self) -> &str {
        &self.redirect
    }

    /// Wartet höchstens `wait` auf die Weiterleitung des Browsers.
    pub async fn wait_for_code(self, wait: Duration) -> Result<AuthorizationCode, Error> {
        let code = receive_code(self.listener, &self.state, wait).await?;
        Ok(AuthorizationCode {
            code: Secret::new(code),
            verifier: self.verifier,
            redirect: self.redirect,
        })
    }

    /// Wartet auf die Weiterleitung und tauscht den Code gegen Tokens.
    pub async fn finish(
        self,
        client: &OAuthClient,
        provider: &Provider,
        wait: Duration,
    ) -> Result<Tokens, Error> {
        let code = self.wait_for_code(wait).await?;
        client.exchange_code(provider, &code).await
    }
}

/// Spricht mit dem Token-Endpunkt (ohne Weiterleitungen, Zeitlimit [`TOKEN_TIMEOUT`]).
#[derive(Debug, Clone)]
pub struct OAuthClient {
    http: Fetcher,
}

impl OAuthClient {
    pub fn new() -> Result<Self, Error> {
        Ok(Self {
            http: Fetcher::api(TOKEN_TIMEOUT).map_err(|e| Error::Net(e.to_string()))?,
        })
    }

    /// Tauscht den Code aus der Weiterleitung gegen Tokens (RFC 6749, 4.1.3; RFC 7636).
    pub async fn exchange_code(
        &self,
        provider: &Provider,
        code: &AuthorizationCode,
    ) -> Result<Tokens, Error> {
        provider.check()?;
        let body = code_form(
            provider,
            code.code.expose(),
            &code.redirect,
            code.verifier.expose(),
        );
        let tokens = self.post(provider, body, None).await?;
        tracing::info!(refresh = tokens.refresh.is_some(), "OAuth2-Tokens erhalten");
        Ok(tokens)
    }

    /// Erneuert das Zugangs-Token (RFC 6749, 6). Schickt der Anbieter kein neues
    /// Refresh-Token, bleibt das alte.
    pub async fn refresh(&self, provider: &Provider, refresh: &Secret) -> Result<Tokens, Error> {
        provider.check()?;
        let body = refresh_form(provider, refresh.expose());
        let tokens = self.post(provider, body, Some(refresh)).await?;
        tracing::info!("OAuth2-Zugangs-Token erneuert");
        Ok(tokens)
    }

    async fn post(
        &self,
        provider: &Provider,
        body: String,
        old_refresh: Option<&Secret>,
    ) -> Result<Tokens, Error> {
        let body = zeroize::Zeroizing::new(body);
        let (status, answer) = self
            .http
            .post_form(&provider.token_url, body.to_string())
            .await
            .map_err(|e| match e {
                FetchError::Timeout => Error::Net(tr("Zeitüberschreitung").into()),
                other => Error::Net(other.to_string()),
            })?;
        let answer = zeroize::Zeroizing::new(answer);
        let text = std::str::from_utf8(&answer).map_err(|_| Error::BadResponse)?;
        match status {
            200..=299 => parse_tokens(text, now(), old_refresh),
            // RFC 6749, 5.2: Fehler als JSON mit `error`.
            400 | 401 => match parse_tokens(text, now(), None) {
                Err(e @ Error::Denied(_)) => Err(e),
                _ => Err(Error::Denied(format!("HTTP {status}"))),
            },
            other => Err(Error::Net(format!("HTTP {other}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> Provider {
        Provider {
            auth_url: "https://login.example/authorize".into(),
            token_url: "https://login.example/token".into(),
            client_id: "franko-test".into(),
            client_secret: None,
            scopes: vec!["imap".into(), "smtp send".into()],
        }
    }

    #[test]
    fn pkce_challenge_matches_rfc_7636_example() {
        // RFC 7636, Anhang B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(random_token([0; 32]).len(), 43);
    }

    #[test]
    fn authorize_url_carries_everything() {
        let url = authorize_url(
            &provider(),
            "http://127.0.0.1:4711/",
            "st",
            "ver",
            Some("a@b.de"),
        );
        assert!(url.starts_with(
            "https://login.example/authorize?response_type=code&client_id=franko-test"
        ));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A4711%2F"));
        assert!(url.contains("scope=imap%20smtp%20send"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("login_hint=a%40b.de"));
    }

    #[test]
    fn redirect_checks_state_and_errors() {
        assert_eq!(
            parse_redirect("GET /?code=abc%2F1&state=st HTTP/1.1", "st"),
            Ok("abc/1".into())
        );
        assert_eq!(
            parse_redirect("GET /?code=abc&state=other HTTP/1.1", "st"),
            Err(Error::State)
        );
        assert_eq!(
            parse_redirect("GET /?error=access_denied&state=st HTTP/1.1", "st"),
            Err(Error::Denied("access_denied".into()))
        );
    }

    #[test]
    fn token_responses() {
        let t = parse_tokens(
            r#"{"access_token":"A","refresh_token":"R","expires_in":3600}"#,
            1000,
            None,
        )
        .unwrap();
        assert_eq!(
            (
                t.access.expose(),
                t.refresh.as_ref().map(Secret::expose),
                t.expires_at
            ),
            ("A", Some("R"), Some(4600))
        );
        assert!(t.expiring(4400, Duration::from_secs(300)));
        assert!(!t.expiring(4000, Duration::from_secs(300)));
        let renewed = parse_tokens(
            r#"{"access_token":"B","expires_in":"60"}"#,
            0,
            Some(&Secret::new("R")),
        )
        .unwrap();
        assert_eq!(
            renewed.refresh.as_ref().map(Secret::expose),
            Some("R"),
            "altes Refresh-Token bleibt"
        );
        assert_eq!(
            parse_tokens(r#"{"error":"invalid_grant"}"#, 0, None),
            Err(Error::Denied("invalid_grant".into()))
        );
        assert!(
            !format!("{t:?}").contains("\"A\""),
            "kein Token im Debug-Text"
        );
        assert!(!format!("{t:?}").contains('R'), "kein Token im Debug-Text");
    }

    #[test]
    fn endpoints_must_be_secure() {
        assert_eq!(provider().check(), Ok(()));
        let mut p = provider();
        p.token_url = "http://login.example/token".into();
        assert_eq!(p.check(), Err(Error::InsecureEndpoint));
        p.token_url = "http://127.0.0.1:9/token".into();
        assert_eq!(p.check(), Ok(()));
        p.client_id.clear();
        assert_eq!(p.check(), Err(Error::MissingClientId));
        let from = Provider::from_settings(
            &OAuth2Settings {
                auth_url: " https://a.example/auth ".into(),
                token_url: "https://a.example/token".into(),
                client_id: "id".into(),
                scopes: vec!["s".into()],
                client_secret: true,
            },
            Some(Secret::new("")),
        );
        assert_eq!(from.auth_url, "https://a.example/auth");
        assert_eq!(from.client_secret, None, "leeres Secret zählt nicht");
    }

    #[test]
    fn forms() {
        let f = code_form(&provider(), "c d", "http://127.0.0.1:1/", "v");
        assert_eq!(
            f,
            "grant_type=authorization_code&code=c%20d&redirect_uri=http%3A%2F%2F127.0.0.1%3A1%2F&client_id=franko-test&code_verifier=v"
        );
        assert!(
            refresh_form(&provider(), "R").starts_with("grant_type=refresh_token&refresh_token=R")
        );
    }

    #[tokio::test]
    async fn loopback_receives_the_code() {
        let (listener, redirect) = loopback().await.unwrap();
        let port: u16 = redirect
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let waiter = tokio::spawn(receive_code(listener, "st", Duration::from_secs(5)));
        // Erst ein Favicon-Abruf, dann die Weiterleitung.
        for path in ["/favicon.ico", "/?code=xyz&state=st"] {
            let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .unwrap();
            s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                .await
                .unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).await.unwrap();
            assert!(answer.starts_with("HTTP/1.1"));
        }
        assert_eq!(waiter.await.unwrap(), Ok("xyz".into()));
    }
}
