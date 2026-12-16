//! Fehler der IMAP-Sitzung. Die Texte sind für Menschen geschrieben (Verbindungstest, Statuszeile).

use franko_core::i18n::{tr, trf};
use franko_core::sasl::{SaslError, ScramError, SelectError};
use franko_net::NetError;

use crate::framing::FrameError;

#[derive(Debug, Clone, thiserror::Error)]
pub enum ImapError {
    #[error(transparent)]
    Net(#[from] NetError),
    /// Derselbe Text wie bei SMTP, nur mit Port 993.
    #[error("{}", trf(
        "Der Server bietet kein STARTTLS an. Franko sendet die Anmeldung nicht unverschlüsselt – \
         wähle „TLS“ (meist Port {port}).",
        &[("port", &993)]
    ))]
    StartTlsUnavailable,
    #[error("{}", trf("Der Server hat STARTTLS abgelehnt ({detail})", &[("detail", .0)]))]
    StartTlsRejected(String),
    #[error(
        "{}",
        tr(
            "Der Server hat die Verbindung ohne Verschlüsselung vorab angemeldet (PREAUTH); \
             STARTTLS ist so nicht möglich"
        )
    )]
    PreauthWithoutTls,
    #[error("{}", trf("Der Server hat die Verbindung beendet: {text}", &[("text", .0)]))]
    Bye(String),
    #[error("{}", auth_rejected(.0))]
    AuthRejected(String),
    #[error("{0}")]
    NoMechanism(#[from] SelectError),
    #[error("{}", trf("Anmeldung fehlgeschlagen: {error}", &[("error", .0)]))]
    Scram(#[from] ScramError),
    #[error("{}", trf(
        "Befehl {command} fehlgeschlagen: {text}",
        &[("command", .command), ("text", .text)]
    ))]
    Command { command: String, text: String },
    #[error("{}", trf("Unerwartete Antwort des Servers ({detail})", &[("detail", .0)]))]
    Protocol(String),
    #[error("{}", tr("Der Server hat die Verbindung unerwartet geschlossen"))]
    Closed,
}

/// „Anmeldung abgelehnt“, dazu der Text des Servers, falls er einen schickt.
fn auth_rejected(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        tr("Anmeldung abgelehnt").to_owned()
    } else {
        trf(
            "Anmeldung abgelehnt – der Server meldet: {text}",
            &[("text", &text)],
        )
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
