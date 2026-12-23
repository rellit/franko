//! IMAP für Franko.
//!
//! Eigene, schlanke Sitzungsschicht über tokio (ADR 0003): [`framing`] rahmt Antworten samt
//! Literalen, [`command`] schreibt Befehle mit korrektem Quoting, [`response`] ordnet Antworten
//! ein, `imap-proto` parst Datenantworten bei Bedarf – unbekannte Antworten werden übersprungen.
//! [`Session`] verbindet (TLS, STARTTLS ohne Downgrade) und meldet per SASL an.
//!
//! Logs enthalten nur Befehlsnamen und Antwort-Arten, nie Argumente, Inhalte oder Zugangsdaten.

pub mod command;
mod deflate;
pub mod error;
pub mod framing;
mod proto;
pub mod response;
pub mod session;
pub mod sync;
#[cfg(feature = "testing")]
pub mod testing;

pub use command::Command;
pub use error::ImapError;
pub use response::{Capabilities, Response, Status, StatusLine};
pub use session::{Completion, ImapConfig, Session};

use franko_core::sasl::Mechanism;
use franko_core::secret::Secret;

/// Ergebnis von „Verbindung testen“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionReport {
    /// z. B. „TLS 1.3“; `None` bei unverschlüsselter Verbindung.
    pub tls_version: Option<&'static str>,
    /// Benutztes Verfahren (`None`, wenn der Server vorab angemeldet hat).
    pub mechanism: Option<Mechanism>,
    /// Für Franko wichtige Fähigkeiten, die der Server hat.
    pub features: Vec<&'static str>,
}

/// Fähigkeiten, die der Verbindungstest nennt.
const NOTABLE: [&str; 12] = [
    "IMAP4REV2",
    "IDLE",
    "CONDSTORE",
    "QRESYNC",
    "NOTIFY",
    "MOVE",
    "SPECIAL-USE",
    "UIDPLUS",
    "LIST-STATUS",
    "COMPRESS=DEFLATE",
    "UTF8=ACCEPT",
    "ID",
];

/// Verbindet, meldet an, liest die Fähigkeiten und meldet ab.
pub async fn test_connection(
    cfg: &ImapConfig,
    password: &Secret,
) -> Result<ConnectionReport, ImapError> {
    let mut session = Session::connect(cfg).await?;
    let mechanism = session
        .login(&cfg.username, password, cfg.auth, cfg.plaintext_confirmed)
        .await?;
    let caps = session.capabilities();
    let features = NOTABLE.into_iter().filter(|c| caps.has(c)).collect();
    let report = ConnectionReport {
        tls_version: session.tls_version(),
        mechanism,
        features,
    };
    session.logout().await;
    Ok(report)
}

#[cfg(test)]
mod tests;
