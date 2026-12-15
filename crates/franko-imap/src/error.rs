//! Fehler der IMAP-Sitzung. Die Texte sind für Menschen geschrieben (Verbindungstest, Statuszeile).

use franko_core::sasl::{SaslError, ScramError, SelectError};
use franko_net::NetError;

use crate::framing::FrameError;

#[derive(Debug, Clone, thiserror::Error)]
pub enum ImapError {
    #[error(transparent)]
    Net(#[from] NetError),
    #[error(
        "Der Server bietet kein STARTTLS an. Franko sendet die Anmeldung nicht unverschlüsselt – \
         wähle „TLS“ (meist Port 993)."
    )]
    StartTlsUnavailable,
    #[error("Der Server hat STARTTLS abgelehnt ({0})")]
    StartTlsRejected(String),
    #[error(
        "Der Server hat die Verbindung ohne Verschlüsselung vorab angemeldet (PREAUTH); \
         STARTTLS ist so nicht möglich"
    )]
    PreauthWithoutTls,
    #[error("Der Server hat die Verbindung beendet: {0}")]
    Bye(String),
    #[error("Anmeldung abgelehnt{}", detail(.0))]
    AuthRejected(String),
    #[error("{0}")]
    NoMechanism(#[from] SelectError),
    #[error("Anmeldung fehlgeschlagen: {0}")]
    Scram(#[from] ScramError),
    #[error("Befehl {command} fehlgeschlagen: {text}")]
    Command { command: String, text: String },
    #[error("Unerwartete Antwort des Servers ({0})")]
    Protocol(String),
    #[error("Der Server hat die Verbindung unerwartet geschlossen")]
    Closed,
}

fn detail(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        String::new()
    } else {
        format!(" – der Server meldet: {text}")
    }
}

impl From<SaslError> for ImapError {
    fn from(e: SaslError) -> Self {
        match e {
            SaslError::Scram(e) => ImapError::Scram(e),
            other => ImapError::Protocol(other.to_string()),
        }
    }
}

impl From<FrameError> for ImapError {
    fn from(e: FrameError) -> Self {
        ImapError::Protocol(e.to_string())
    }
}

impl ImapError {
    /// Fehler, bei denen ein erneuter Versuch später helfen kann (Netz), im Gegensatz zu
    /// Konfigurations- oder Anmeldefehlern.
    pub fn is_transient(&self) -> bool {
        match self {
            ImapError::Net(e) => !matches!(e, NetError::Untrusted(_) | NetError::Dns { .. }),
            ImapError::Closed | ImapError::Bye(_) => true,
            _ => false,
        }
    }
}
