//! Zugangsdaten, die sich mit der Zeit ändern (M13): OAuth2-Zugangs-Tokens laufen nach etwa einer
//! Stunde ab. Wer lange verbunden bleibt (Sync-Engine), holt sich vor jeder Anmeldung ein frisches
//! Token über eine [`TokenSource`]; die Erneuerung selbst (HTTP, Schlüsselbund) liegt außerhalb
//! von `franko-core` (`franko_discovery::tokens`).

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use crate::i18n::trf;
use crate::secret::Secret;

/// Zukunft ohne Abhängigkeit auf eine Async-Bibliothek.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Liefert ein gültiges OAuth2-Zugangs-Token und erneuert es bei Bedarf.
pub trait TokenSource: Send + Sync + fmt::Debug {
    /// `force`: Der Server hat das bisherige Token abgelehnt – auf jeden Fall erneuern, auch wenn
    /// es laut Ablaufzeit noch gilt.
    fn access_token(&self, force: bool) -> BoxFuture<'_, Result<Secret, TokenError>>;
}

/// Warum es kein Token gibt.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    /// Token-Endpunkt oder Schlüsselbund gerade nicht erreichbar – später erneut versuchen.
    #[error("{}", trf("Token-Erneuerung gerade nicht möglich ({detail})", &[("detail", .0)]))]
    Unavailable(String),
    /// Kein Refresh-Token mehr oder die Erneuerung wurde abgelehnt: Der Nutzer muss sich im
    /// Browser neu anmelden.
    #[error("{}", trf(
        "Anmeldung im Browser nötig – die Freigabe ist abgelaufen oder wurde widerrufen ({detail})",
        &[("detail", .0)]
    ))]
    Reauthorize(String),
}

impl TokenError {
    /// Braucht es den Nutzer (Anmeldung im Browser)?
    pub fn needs_user(&self) -> bool {
        matches!(self, TokenError::Reauthorize(_))
    }
}
