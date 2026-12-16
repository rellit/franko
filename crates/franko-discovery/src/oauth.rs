//! OAuth2 für IMAP/SMTP (M13): Authorization Code mit PKCE (RFC 7636) über den Browser des
//! Systems und eine Loopback-Weiterleitung (RFC 8252), Token-Erneuerung (RFC 6749 §6).
//!
//! Generisch: Endpunkte, Client-ID und Scopes stehen in [`Provider`]. Vorkonfigurierte Anbieter
//! folgen erst, wenn Franko dort registriert ist (M13, Offene Punkte). Tokens gehören in den
//! Schlüsselbund, nie ins Log – [`Tokens`] zeigt sie in `Debug` nicht.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

/// Endpunkte und Kennung eines Anbieters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    pub auth_url: String,
    pub token_url: String,
    pub client_id: String,
    /// Bei „öffentlichen“ Clients oft leer; manche Anbieter verlangen trotzdem einen.
    pub client_secret: Option<String>,
    pub scopes: Vec<String>,
}

/// Zugangsdaten nach der Anmeldung.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Ablauf als Unix-Zeit in Sekunden.
    pub expires_at: Option<u64>,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens")
            .field("access", &"…")
            .field("refresh", &self.refresh.as_ref().map(|_| "…"))
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl Tokens {
    /// Läuft das Zugangs-Token in den nächsten `margin` ab (dann vorher erneuern)?
    pub fn expiring(&self, now: u64, margin: Duration) -> bool {
        self.expires_at
            .is_some_and(|t| t <= now.saturating_add(margin.as_secs()))
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("Anmeldung abgebrochen oder abgelehnt ({0})")]
    Denied(String),
    #[error("Antwort des Browsers passt nicht zur Anfrage")]
    State,
    #[error("Anmeldung nicht abgeschlossen (Zeitüberschreitung)")]
    Timeout,
    #[error("Token-Antwort unverständlich")]
    BadResponse,
    #[error("Netzwerkfehler: {0}")]
    Net(String),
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
pub fn parse_tokens(json: &str, now: u64, old_refresh: Option<&str>) -> Result<Tokens, Error> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| Error::BadResponse)?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return Err(Error::Denied(e.to_owned()));
    }
    let access = v
        .get("access_token")
        .and_then(|a| a.as_str())
        .filter(|a| !a.is_empty())
        .ok_or(Error::BadResponse)?
        .to_owned();
    let refresh = v
        .get("refresh_token")
        .and_then(|r| r.as_str())
        .map(str::to_owned)
        .or_else(|| old_refresh.map(str::to_owned));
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
        pairs.push(("client_secret", secret.as_str()));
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
        pairs.push(("client_secret", secret.as_str()));
    }
    form(&pairs)
}

/// Unix-Zeit jetzt.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Seite, die der Browser nach der Anmeldung zeigt.
const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>Franko</title>\
<body style=\"font-family:sans-serif;margin:4em\"><h1>Franko</h1><p>Fertig – du kannst dieses \
Fenster schließen. / Done – you can close this window.</p>";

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
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{DONE_PAGE}",
                DONE_PAGE.len()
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
            (t.access.as_str(), t.refresh.as_deref(), t.expires_at),
            ("A", Some("R"), Some(4600))
        );
        assert!(t.expiring(4400, Duration::from_secs(300)));
        assert!(!t.expiring(4000, Duration::from_secs(300)));
        let renewed =
            parse_tokens(r#"{"access_token":"B","expires_in":"60"}"#, 0, Some("R")).unwrap();
        assert_eq!(
            renewed.refresh.as_deref(),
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
