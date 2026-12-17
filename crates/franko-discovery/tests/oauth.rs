//! OAuth2 von Anfang bis Ende (M13): Anmeldung im „Browser“, Loopback-Weiterleitung,
//! Code-Tausch mit PKCE, Tokens im Speicher, IMAP- und SMTP-Anmeldung mit OAUTHBEARER bzw.
//! XOAUTH2, Erneuerung.
//!
//! Echt: der Loopback-Empfänger, der HTTP-Client für den Token-Endpunkt, die SASL-Anmeldung über
//! TLS. Nachgebildet: der Anmeldeserver (ein kleiner HTTP-Server in diesem Test, der PKCE prüft
//! und Tokens ausgibt), der Browser (der Test folgt der Weiterleitung selbst), der Schlüsselbund
//! (`MemoryStore`) und IMAP/SMTP (Mock-Server mit festem Token).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use franko_core::account::{AccountId, AuthMethod, Security};
use franko_core::credentials::{TokenError, TokenSource};
use franko_core::sasl::Mechanism;
use franko_core::secret::Secret;
use franko_discovery::oauth::{self, OAuthClient, Provider, Tokens, start_authorization};
use franko_discovery::tokens::TokenStore;
use franko_net::Timeouts;
use franko_net::testing::trust_test_ca;
use franko_secrets::{MemoryStore, SecretKey, SecretKind, SecretStore};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const CLIENT_ID: &str = "franko-test";

/// Anmeldeserver: `/authorize` leitet sofort mit Code weiter (der Nutzer „stimmt zu“),
/// `/token` tauscht Codes (mit PKCE-Prüfung) und erneuert Tokens.
#[derive(Default)]
struct AuthServer {
    port: u16,
    /// Code → (code_challenge, redirect_uri)
    codes: Mutex<HashMap<String, (String, String)>>,
    /// Gültige Refresh-Tokens.
    refresh: Mutex<Vec<String>>,
    issued: AtomicUsize,
    token_requests: AtomicUsize,
    /// Gibt beim Erneuern ein neues Refresh-Token aus (Rotation).
    rotate: AtomicBool,
    /// Läuft das Zugangs-Token nach so vielen Sekunden ab.
    expires_in: AtomicUsize,
    /// Letzte Formulare an `/token` (zum Prüfen).
    forms: Mutex<Vec<HashMap<String, String>>>,
}

impl AuthServer {
    async fn start() -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server = Arc::new(Self {
            port: listener.local_addr().unwrap().port(),
            expires_in: AtomicUsize::new(3600),
            ..Self::default()
        });
        let s = server.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let s = s.clone();
                tokio::spawn(async move {
                    let _ = s.serve(tcp).await;
                });
            }
        });
        server
    }

    fn provider(&self) -> Provider {
        Provider {
            auth_url: format!("http://127.0.0.1:{}/authorize", self.port),
            token_url: format!("http://127.0.0.1:{}/token", self.port),
            client_id: CLIENT_ID.into(),
            client_secret: None,
            scopes: vec!["mail".into(), "offline_access".into()],
        }
    }

    fn access(&self) -> String {
        format!("access-{}", self.issued.load(Ordering::SeqCst))
    }

    fn revoke_all(&self) {
        self.refresh.lock().unwrap().clear();
    }

    async fn serve(&self, mut tcp: TcpStream) -> std::io::Result<()> {
        let (head, body) = read_request(&mut tcp).await?;
        let line = head.lines().next().unwrap_or_default().to_owned();
        let target = line.split(' ').nth(1).unwrap_or("/");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let (status, extra, body) = match (line.split(' ').next(), path) {
            (Some("GET"), "/authorize") => self.authorize(&parse_form(query)),
            (Some("POST"), "/token") => self.token(parse_form(&body)),
            _ => ("404 Not Found", String::new(), String::new()),
        };
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n{body}",
            body.len()
        );
        tcp.write_all(response.as_bytes()).await?;
        tcp.shutdown().await
    }

    fn authorize(&self, q: &HashMap<String, String>) -> (&'static str, String, String) {
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["client_id"], CLIENT_ID);
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["scope"], "mail offline_access");
        assert_eq!(q["login_hint"], "tim@example.org");
        let redirect = q["redirect_uri"].clone();
        assert!(redirect.starts_with("http://127.0.0.1:"), "{redirect}");
        let code = format!("code-{}", self.codes.lock().unwrap().len() + 1);
        self.codes.lock().unwrap().insert(
            code.clone(),
            (q["code_challenge"].clone(), redirect.clone()),
        );
        let location = format!("{redirect}?code={code}&state={}", q["state"]);
        (
            "302 Found",
            format!("Location: {location}\r\n"),
            String::new(),
        )
    }

    fn token(&self, f: HashMap<String, String>) -> (&'static str, String, String) {
        self.token_requests.fetch_add(1, Ordering::SeqCst);
        self.forms.lock().unwrap().push(f.clone());
        let invalid = || {
            (
                "400 Bad Request",
                String::new(),
                r#"{"error":"invalid_grant","error_description":"abgelaufen"}"#.to_string(),
            )
        };
        if f.get("client_id").map(String::as_str) != Some(CLIENT_ID) {
            return invalid();
        }
        let new_refresh = match f.get("grant_type").map(String::as_str) {
            Some("authorization_code") => {
                let Some((challenge, redirect)) = self.codes.lock().unwrap().remove(&f["code"])
                else {
                    return invalid();
                };
                let verifier = &f["code_verifier"];
                let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
                if challenge != expected || f["redirect_uri"] != redirect {
                    return invalid();
                }
                true
            }
            Some("refresh_token") => {
                if !self.refresh.lock().unwrap().contains(&f["refresh_token"]) {
                    return invalid();
                }
                self.rotate.load(Ordering::SeqCst)
            }
            _ => return invalid(),
        };
        let n = self.issued.fetch_add(1, Ordering::SeqCst) + 1;
        let mut json = serde_json::json!({
            "access_token": format!("access-{n}"),
            "token_type": "Bearer",
            "expires_in": self.expires_in.load(Ordering::SeqCst),
        });
        if new_refresh {
            let r = format!("refresh-{n}");
            let mut valid = self.refresh.lock().unwrap();
            if self.rotate.load(Ordering::SeqCst) {
                valid.clear();
            }
            valid.push(r.clone());
            json["refresh_token"] = r.into();
        }
        ("200 OK", String::new(), json.to_string())
    }
}

async fn read_request(tcp: &mut TcpStream) -> std::io::Result<(String, String)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..end]).into_owned();
            let len: usize = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length")
                        .then(|| v.trim().parse().ok())?
                })
                .unwrap_or(0);
            while buf.len() < end + 4 + len {
                let n = tcp.read(&mut chunk).await?;
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            let body = String::from_utf8_lossy(&buf[end + 4..]).into_owned();
            return Ok((head, body));
        }
        let n = tcp.read(&mut chunk).await?;
        if n == 0 {
            return Ok((String::from_utf8_lossy(&buf).into_owned(), String::new()));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn parse_form(s: &str) -> HashMap<String, String> {
    s.split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect()
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// Der „Browser“: ruft die Anmeldeseite auf und folgt der Weiterleitung zu Franko.
async fn browser(url: String) -> String {
    let (status, headers, _) = http_get(&url).await;
    assert_eq!(status, 302);
    let location = headers
        .lines()
        .find_map(|l| l.strip_prefix("Location: "))
        .unwrap()
        .to_owned();
    let (status, _, page) = http_get(&location).await;
    assert_eq!(status, 200);
    page
}

async fn http_get(url: &str) -> (u16, String, String) {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_once('/').unwrap();
    let mut tcp = TcpStream::connect(host).await.unwrap();
    tcp.write_all(
        format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut raw = Vec::new();
    tcp.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_owned(), body.to_owned())
}

fn account() -> AccountId {
    AccountId::from_random([3; 8])
}

/// Anmeldung im Browser bis zu den Tokens.
async fn sign_in(server: &AuthServer) -> Tokens {
    let provider = server.provider();
    let auth = start_authorization(&provider, Some("tim@example.org"))
        .await
        .unwrap();
    assert!(auth.url().starts_with(&provider.auth_url));
    assert!(auth.redirect_uri().starts_with("http://127.0.0.1:"));
    let page = tokio::spawn(browser(auth.url().to_owned()));
    let tokens = auth
        .finish(
            &OAuthClient::new().unwrap(),
            &provider,
            Duration::from_secs(10),
        )
        .await
        .unwrap();
    assert!(page.await.unwrap().contains("Franko"));
    tokens
}

fn imap_cfg(port: u16) -> franko_imap::ImapConfig {
    franko_imap::ImapConfig {
        host: "localhost".into(),
        port,
        security: Security::Tls,
        auth: AuthMethod::OAuth2,
        username: "tim@example.org".into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    }
}

#[tokio::test]
async fn browser_sign_in_then_imap_and_smtp_with_oauthbearer() {
    let server = AuthServer::start().await;
    let tokens = sign_in(&server).await;
    assert_eq!(tokens.access.expose(), "access-1");
    assert_eq!(
        tokens.refresh.as_ref().map(Secret::expose),
        Some("refresh-1")
    );
    // Der Code-Tausch trug Verifier und Weiterleitung, aber kein Client-Secret.
    let form = server.forms.lock().unwrap()[0].clone();
    assert_eq!(form["grant_type"], "authorization_code");
    assert!(form.contains_key("code_verifier") && !form.contains_key("client_secret"));

    let secrets: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let store = TokenStore::new(account(), "Test", server.provider(), secrets.clone()).unwrap();
    store.save(tokens).await.unwrap();
    // Im Schlüsselbund: Refresh-Token und der Zwischenspeicher, nirgends sonst.
    let refresh = secrets
        .get(&SecretKey::oauth2(account(), SecretKind::OAuth2Refresh))
        .unwrap();
    assert_eq!(refresh.as_ref().map(Secret::expose), Some("refresh-1"));
    assert!(
        secrets
            .get(&SecretKey::oauth2(account(), SecretKind::OAuth2Access))
            .unwrap()
            .unwrap()
            .expose()
            .contains("access-1")
    );

    let imap = franko_imap::testing::MockServer::start(franko_imap::testing::MockConfig {
        mechanisms: vec!["OAUTHBEARER", "XOAUTH2", "PLAIN"],
        oauth_token: Some("access-1".into()),
        ..Default::default()
    })
    .await;
    let token = store.access_token(false).await.unwrap();
    let report = franko_imap::test_connection(&imap_cfg(imap.port), &token)
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::OAuthBearer));

    let smtp = franko_smtp::testing::MockServer::start(franko_smtp::testing::MockConfig {
        mechanisms: vec!["XOAUTH2", "PLAIN"],
        oauth_token: Some("access-1".into()),
        ..Default::default()
    })
    .await;
    let smtp_cfg = franko_smtp::SmtpConfig {
        host: "localhost".into(),
        port: smtp.port,
        security: Security::Tls,
        auth: AuthMethod::OAuth2,
        username: "tim@example.org".into(),
        trust: trust_test_ca(),
        timeouts: Timeouts::default(),
        plaintext_confirmed: false,
    };
    let report = franko_smtp::test_connection(&smtp_cfg, &token)
        .await
        .unwrap();
    assert_eq!(report.mechanism, Some(Mechanism::XOAuth2));
    // Gültiges Token: kein weiterer Abruf beim Anbieter.
    assert_eq!(server.token_requests.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn expired_or_rejected_tokens_are_refreshed() {
    let server = AuthServer::start().await;
    // Läuft in 60 s ab – innerhalb der Erneuerungsspanne, gilt also schon als abgelaufen.
    server.expires_in.store(60, Ordering::SeqCst);
    let tokens = sign_in(&server).await;
    server.expires_in.store(3600, Ordering::SeqCst);
    let secrets: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let store = TokenStore::new(account(), "Test", server.provider(), secrets.clone()).unwrap();
    store.save(tokens).await.unwrap();

    let imap = franko_imap::testing::MockServer::start(franko_imap::testing::MockConfig {
        mechanisms: vec!["OAUTHBEARER"],
        oauth_token: Some("access-2".into()),
        ..Default::default()
    })
    .await;
    // Vor der Anmeldung erneuert, weil bald abgelaufen.
    let token = store.access_token(false).await.unwrap();
    assert_eq!(token.expose(), "access-2");
    let form = server.forms.lock().unwrap().last().cloned().unwrap();
    assert_eq!(
        (form["grant_type"].as_str(), form["refresh_token"].as_str()),
        ("refresh_token", "refresh-1")
    );
    franko_imap::test_connection(&imap_cfg(imap.port), &token)
        .await
        .unwrap();

    // Der Server widerruft das Token vorzeitig: Anmeldung scheitert mit dem Status aus dem
    // Fehler-JSON, die erzwungene Erneuerung hilft – mit Rotation des Refresh-Tokens.
    server.rotate.store(true, Ordering::SeqCst);
    imap.set_oauth_token(Some("access-3"));
    let stale = store.access_token(false).await.unwrap();
    assert_eq!(stale.expose(), "access-2", "noch nicht abgelaufen");
    match franko_imap::test_connection(&imap_cfg(imap.port), &stale).await {
        Err(franko_imap::ImapError::AuthRejected(text)) => {
            assert!(text.contains("invalid_token"), "{text}");
        }
        other => panic!("{other:?}"),
    }
    let fresh = store.access_token(true).await.unwrap();
    assert_eq!(fresh.expose(), "access-3");
    franko_imap::test_connection(&imap_cfg(imap.port), &fresh)
        .await
        .unwrap();
    assert_eq!(
        secrets
            .get(&SecretKey::oauth2(account(), SecretKind::OAuth2Refresh))
            .unwrap()
            .map(|s| s.expose().to_owned()),
        Some("refresh-3".into()),
        "neues Refresh-Token gespeichert"
    );

    // Ein neuer Start liest den Zwischenspeicher und fragt den Anbieter nicht.
    let requests = server.token_requests.load(Ordering::SeqCst);
    let restarted = TokenStore::new(account(), "Test", server.provider(), secrets.clone()).unwrap();
    assert_eq!(
        restarted.access_token(false).await.unwrap().expose(),
        "access-3"
    );
    assert_eq!(server.token_requests.load(Ordering::SeqCst), requests);
    assert_eq!(server.access(), "access-3");

    // Freigabe widerrufen: nur eine neue Anmeldung im Browser hilft.
    server.revoke_all();
    match restarted.access_token(true).await {
        Err(e @ TokenError::Reauthorize(_)) => {
            assert!(e.needs_user());
            assert!(e.to_string().contains("invalid_grant"), "{e}");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn without_refresh_token_the_user_signs_in_again() {
    let server = AuthServer::start().await;
    let secrets: Arc<dyn SecretStore> = Arc::new(MemoryStore::default());
    let store = TokenStore::new(account(), "Test", server.provider(), secrets).unwrap();
    assert!(!store.has_refresh_token().await.unwrap());
    assert!(matches!(
        store.access_token(false).await,
        Err(TokenError::Reauthorize(_))
    ));
    store
        .save(Tokens {
            access: Secret::new("kurz"),
            refresh: None,
            expires_at: Some(oauth::now() + 3600),
        })
        .await
        .unwrap();
    assert_eq!(store.access_token(false).await.unwrap().expose(), "kurz");
    assert!(matches!(
        store.access_token(true).await,
        Err(TokenError::Reauthorize(_))
    ));
    store.forget().await.unwrap();
    assert!(store.access_token(false).await.is_err());
}

#[tokio::test]
async fn browser_errors_and_timeouts() {
    let server = AuthServer::start().await;
    let provider = server.provider();
    // Der Nutzer lehnt ab: der Anbieter leitet mit `error` weiter.
    for (answer, expected) in [
        (
            "error=access_denied&state={state}",
            oauth::Error::Denied("access_denied".into()),
        ),
        // Fremde Weiterleitung (CSRF): falsches `state`.
        ("code=fremd&state=falsch", oauth::Error::State),
    ] {
        let auth = start_authorization(&provider, None).await.unwrap();
        let query = parse_form(auth.url().split_once('?').unwrap().1);
        let answer = answer.replace("{state}", &query["state"]);
        let redirect = auth.redirect_uri().to_owned();
        let page = tokio::spawn(async move { http_get(&format!("{redirect}?{answer}")).await });
        let err = auth
            .finish(
                &OAuthClient::new().unwrap(),
                &provider,
                Duration::from_secs(5),
            )
            .await
            .unwrap_err();
        assert_eq!(err, expected);
        assert!(page.await.unwrap().2.contains("nicht abgeschlossen"));
    }
    assert_eq!(server.token_requests.load(Ordering::SeqCst), 0);
    // Niemand meldet sich an.
    let auth = start_authorization(&provider, None).await.unwrap();
    assert_eq!(
        auth.wait_for_code(Duration::from_millis(200))
            .await
            .unwrap_err(),
        oauth::Error::Timeout
    );
    // Unsichere Endpunkte werden gar nicht erst geöffnet.
    let mut insecure = provider.clone();
    insecure.auth_url = "http://login.example/authorize".into();
    assert_eq!(
        start_authorization(&insecure, None).await.unwrap_err(),
        oauth::Error::InsecureEndpoint
    );
}
