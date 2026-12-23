//! Eigene OpenPGP-Schlüssel veröffentlichen (ADR 0023 §5).
//!
//! - **keys.openpgp.org** (VKS): `POST /vks/v1/upload` mit dem Schlüssel, dann
//!   `POST /vks/v1/request-verify` für die Adressen; der Server schickt je Adresse eine Mail mit
//!   Bestätigungslink.
//! - **keys.mailvelope.com:** `POST /api/v1/key`, Bestätigung ebenfalls per Mail.
//! - **HKP** (keyserver.ubuntu.com): `POST /pks/add`, ohne Bestätigung und nicht mehr löschbar.
//! - **Web Key Service:** Franko sucht die Submission-Adresse des Anbieters
//!   (`/.well-known/openpgpkey/…/submission-address`) und deren Schlüssel im WKD; die Mails baut
//!   `franko_crypto::wks`, verschickt wird über SMTP.
//!
//! Wie bei der Suche: Client aus `franko-net` ohne Cookies, Referrer und User-Agent, mit Zeit-
//! und Größengrenze.

use std::future::Future;

use franko_core::settings::KeyDirectory;

use crate::keys::{Endpoints, KeyNet};

/// Netzzugang zum Hochladen: zusätzlich zu den Abrufen der Suche `POST`-Anfragen.
pub trait PublishNet: KeyNet {
    /// `POST` mit JSON-Inhalt; Status und Antwort. `None`: nicht erreichbar.
    fn post_json(
        &self,
        url: &str,
        body: String,
    ) -> impl Future<Output = Option<(u16, Vec<u8>)>> + Send;
    /// `POST` als Formular (`application/x-www-form-urlencoded`).
    fn post_form(
        &self,
        url: &str,
        body: String,
    ) -> impl Future<Output = Option<(u16, Vec<u8>)>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PublishError {
    #[error("Server nicht erreichbar")]
    Unreachable,
    /// Der Server lehnt ab (Status, Meldung des Servers gekürzt).
    #[error("abgelehnt ({0}): {1}")]
    Rejected(u16, String),
    #[error("unerwartete Antwort")]
    Invalid,
}

/// Stand einer Adresse bei keys.openpgp.org.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VksStatus {
    Unpublished,
    Pending,
    Published,
    Revoked,
}

/// Antwort von keys.openpgp.org auf `upload` bzw. `request-verify`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VksUpload {
    pub token: String,
    /// Adresse (klein) → Stand.
    pub status: Vec<(String, VksStatus)>,
}

/// Web Key Service eines Anbieters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WksService {
    pub submission: String,
    /// Schlüssel der Submission-Adresse (aus dem WKD).
    pub key: Vec<u8>,
}

fn json_string(s: &str) -> String {
    serde_json::Value::String(s.to_owned()).to_string()
}

fn reason(body: &[u8]) -> String {
    let text = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
        .unwrap_or_else(|| String::from_utf8_lossy(body).into_owned());
    text.chars().take(200).collect()
}

fn check(response: Option<(u16, Vec<u8>)>) -> Result<Vec<u8>, PublishError> {
    match response {
        None => Err(PublishError::Unreachable),
        Some((status, body)) if (200..300).contains(&status) => Ok(body),
        Some((status, body)) => Err(PublishError::Rejected(status, reason(&body))),
    }
}

fn vks_answer(body: &[u8]) -> Result<VksUpload, PublishError> {
    let value: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| PublishError::Invalid)?;
    let token = value
        .get("token")
        .and_then(|t| t.as_str())
        .ok_or(PublishError::Invalid)?
        .to_owned();
    let mut status = Vec::new();
    if let Some(map) = value.get("status").and_then(|s| s.as_object()) {
        for (addr, state) in map {
            let state = match state.as_str() {
                Some("published") => VksStatus::Published,
                Some("pending") => VksStatus::Pending,
                Some("revoked") => VksStatus::Revoked,
                _ => VksStatus::Unpublished,
            };
            status.push((addr.trim().to_ascii_lowercase(), state));
        }
    }
    status.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(VksUpload { token, status })
}

/// Lädt den Schlüssel (ASCII-Armor) zu keys.openpgp.org hoch.
pub async fn vks_upload<N: PublishNet>(
    net: &N,
    endpoints: &Endpoints,
    armored: &str,
) -> Result<VksUpload, PublishError> {
    let url = format!("{}/vks/v1/upload", endpoints.keys_openpgp_org);
    let body = format!("{{\"keytext\":{}}}", json_string(armored));
    vks_answer(&check(net.post_json(&url, body).await)?)
}

/// Bittet keys.openpgp.org, Bestätigungsmails an `addresses` zu schicken (`locale` etwa
/// `de_DE`).
pub async fn vks_request_verify<N: PublishNet>(
    net: &N,
    endpoints: &Endpoints,
    token: &str,
    addresses: &[String],
    locale: &str,
) -> Result<VksUpload, PublishError> {
    let url = format!("{}/vks/v1/request-verify", endpoints.keys_openpgp_org);
    let list: Vec<String> = addresses.iter().map(|a| json_string(a)).collect();
    let body = format!(
        "{{\"token\":{},\"addresses\":[{}],\"locale\":[{}]}}",
        json_string(token),
        list.join(","),
        json_string(locale)
    );
    vks_answer(&check(net.post_json(&url, body).await)?)
}

/// Lädt den Schlüssel zu keys.mailvelope.com hoch; der Server bestätigt `emails` per Mail.
pub async fn mailvelope_upload<N: PublishNet>(
    net: &N,
    endpoints: &Endpoints,
    armored: &str,
    emails: &[String],
) -> Result<(), PublishError> {
    let url = format!("{}/api/v1/key", endpoints.mailvelope);
    let list: Vec<String> = emails.iter().map(|a| json_string(a)).collect();
    let body = format!(
        "{{\"publicKeyArmored\":{},\"emails\":[{}]}}",
        json_string(armored),
        list.join(",")
    );
    check(net.post_json(&url, body).await).map(|_| ())
}

/// Lädt den Schlüssel zu einem HKP-Server hoch (`/pks/add`).
pub async fn hkp_upload<N: PublishNet>(
    net: &N,
    endpoints: &Endpoints,
    armored: &str,
) -> Result<(), PublishError> {
    let url = format!("{}/pks/add", endpoints.hkp);
    let body = format!("keytext={}", crate::urlencode(armored));
    check(net.post_form(&url, body).await).map(|_| ())
}

/// Bietet der Anbieter von `email` einen Web Key Service an? Submission-Adresse (erweiterte,
/// dann direkte Methode) und deren Schlüssel aus dem WKD.
pub async fn wks_service<N: PublishNet>(
    net: &N,
    endpoints: &Endpoints,
    email: &str,
) -> Option<WksService> {
    let (_, domain) = email.trim().rsplit_once('@')?;
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() || !domain.is_ascii() || domain.contains(['/', ' ', '?', '#']) {
        return None;
    }
    let urls = [
        format!("https://openpgpkey.{domain}/.well-known/openpgpkey/{domain}/submission-address"),
        format!("https://{domain}/.well-known/openpgpkey/submission-address"),
    ];
    for url in urls {
        let Some(body) = net.fetch(&endpoints.wkd(url)).await else {
            continue;
        };
        let text = String::from_utf8_lossy(&body);
        let Some(submission) = text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(str::to_ascii_lowercase)
        else {
            continue;
        };
        if !submission.contains('@') || submission.contains([' ', '<', '>']) {
            continue;
        }
        let hit =
            crate::keys::by_address(net, endpoints, &submission, &[KeyDirectory::Wkd]).await?;
        return Some(WksService {
            submission,
            key: hit.data,
        });
    }
    None
}
